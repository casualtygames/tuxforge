use super::*;
use std::sync::Mutex;

const URL: &str =
    "https://raw.githubusercontent.com/layday/instawow-data/data/base-catalogue-v8.compact.json";
#[derive(serde::Deserialize)]
struct Index {
    version: u32,
    entries: Vec<Entry>,
}
#[derive(serde::Deserialize)]
struct Entry {
    source: String,
    id: String,
    name: String,
    slug: String,
    download_count: u64,
    game_flavours: Vec<String>,
    folders: Vec<Vec<String>>,
}
#[derive(Clone, Serialize)]
struct Project {
    id: u64,
    name: String,
    slug: String,
    downloads: u64,
    folder: Option<String>,
}
static CATALOGUE: Mutex<Vec<Project>> = Mutex::new(Vec::new());

fn parse(reader: impl Read) -> Result<Vec<Project>> {
    let data: Index = serde_json::from_reader(reader)?;
    ensure!(data.version == 8, "Unknown catalogue format");
    let mut projects: Vec<_> = data
        .entries
        .into_iter()
        .filter(|e| e.source == "curse" && e.game_flavours.iter().any(|s| s == "forever_classic"))
        .filter_map(|e| {
            let id = e.id.parse().ok()?;
            let folder = e
                .folders
                .into_iter()
                .find(|f| f.len() == 1 && safe(&f[0]))
                .and_then(|mut f| f.pop());
            Some(Project {
                id,
                name: e.name,
                slug: e.slug,
                downloads: e.download_count,
                folder,
            })
        })
        .collect();
    ensure!(!projects.is_empty(), "No Forever projects in catalogue");
    projects.sort_by_key(|p| std::cmp::Reverse(p.downloads));
    Ok(projects)
}
pub fn load() -> Result<Value> {
    let response = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?
        .get(URL)
        .send()?
        .error_for_status()?;
    let projects = parse(response.take(24 << 20))?;
    let result = serde_json::to_value(&projects)?;
    *CATALOGUE.lock().unwrap() = projects;
    Ok(result)
}

/// Adds live CurseForge matches to the catalogue so Review can find them.
pub fn lookup(args: &Value) -> Result<Value> {
    let query = args["query"].as_str().context("Missing search")?;
    let found: Vec<Project> = api::search(query, args["official"] != true)?
        .into_iter()
        .filter_map(|v| {
            Some(Project {
                id: v["id"].as_u64()?,
                name: v["name"].as_str()?.into(),
                slug: v["slug"].as_str()?.into(),
                downloads: v["downloads"].as_u64().unwrap_or(0),
                folder: None,
            })
        })
        .collect();
    let mut catalogue = CATALOGUE.lock().unwrap();
    for p in &found {
        if !catalogue.iter().any(|e| e.id == p.id) {
            catalogue.push(p.clone())
        }
    }
    Ok(serde_json::to_value(found)?)
}
fn check_target(base: &Path, name: &str, id: u64) -> Result<()> {
    ensure!(safe(name), "Invalid folder");
    for entry in base.read_dir()? {
        ensure!(
            !entry?
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(name),
            "Folder already exists. Rescan My addons."
        )
    }
    ensure!(
        !scan(base)?.iter().any(|a| a.project == Some(id)),
        "Project already installed"
    );
    Ok(())
}
fn move_new(base: &Path, stage: &Path, name: &str) -> Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    let from = CString::new(stage.join(name).as_os_str().as_bytes())?;
    let to = CString::new(base.join(name).as_os_str().as_bytes())?;
    // Atomic even if a different process creates the target during review.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
fn publish(base: &Path, stage: &Path, names: &[String], id: u64) -> Result<()> {
    let _lock = acquire(base)?;
    for n in names {
        check_target(base, n, id)?;
    }
    for (i, n) in names.iter().enumerate() {
        if let Err(err) = move_new(base, stage, n) {
            for prior in names[..i].iter().rev() {
                move_new(stage, base, prior).context("Could not undo partial installation")?
            }
            return Err(err);
        }
    }
    Ok(())
}

pub fn prepare(base: &Path, args: &Value, install: bool) -> Result<Value> {
    let id = args["id"].as_u64().context("Missing project")?;
    let slug = CATALOGUE
        .lock()
        .unwrap()
        .iter()
        .find(|e| e.id == id)
        .context("Refresh the catalogue")?
        .slug
        .clone();
    let temp = if install {
        tempfile::tempdir_in(base.parent().unwrap())?
    } else {
        tempfile::tempdir()?
    };
    let addon = Addon {
        project: Some(id),
        slug,
        ..Default::default()
    };
    let mut plan = api::preview(&addon, temp.path(), args["official"] != true)?;
    let names: Vec<String> = serde_json::from_value(plan["folders"].clone())?;
    let mut errors = vec![];
    for name in &names {
        let new = inspect(temp.path(), name)?;
        if let Err(e) = check_target(base, name, id) {
            errors.push(format!("{name} · {e}"));
        }
        if let Err(e) = validate_requirements(base, temp.path(), &new) {
            errors.push(format!("{name} · {e}"));
        }
        if matches!(name.as_str(), "Questie" | "QuestieDB") {
            let root = |n: &str| {
                if names.iter().any(|x| x == n) {
                    temp.path()
                } else {
                    base
                }
            };
            let both = names.iter().any(|x| x == "Questie") && names.iter().any(|x| x == "QuestieDB");
            let present = directory(&base.join(if name == "Questie" { "QuestieDB" } else { "Questie" }));
            if (both || present) && !questie_compatible(root("Questie"), root("QuestieDB"))? {
                errors.push("Questie and QuestieDB contracts are incompatible".into())
            }
        }
    }
    plan["errors"] = json!(errors);
    if install {
        ensure!(errors.is_empty(), "{}", errors.join(", "));
        ensure!(plan == args["plan"], "Package changed. Review it again.");
        publish(base, temp.path(), &names, id)?;
    }
    Ok(plan)
}
#[test]
fn no_overwrite() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tmp.path().join("stage");
    fs::create_dir_all(stage.join("Demo")).unwrap();
    let base = tmp.path().join("base");
    fs::create_dir(&base).unwrap();
    publish(&base, &stage, &["Demo".into()], 1).unwrap();
    assert!(publish(&base, &stage, &["demo".into()], 1).is_err());
    assert!(publish(&base, &stage, &["Demo".into()], 1).is_err());
}
#[test]
#[ignore = "requires the live catalogue and CurseForge"]
fn live_install() -> Result<()> {
    let list = load()?;
    assert!(list.as_array().unwrap().iter().any(|p| p["id"] == 6124));
    let temp = tempfile::tempdir()?;
    let base = temp.path().join("AddOns");
    fs::create_dir(&base)?;
    let mut args = json!({"id":6124});
    let plan = prepare(&base, &args, false)?;
    println!("{plan}");
    assert_eq!(scan(&base)?.len(), 0);
    args["plan"] = plan;
    prepare(&base, &args, true)?;
    let rows = scan(&base)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].project, Some(6124));
    assert!(rows[0].compatible);
    assert!(prepare(&base, &args, true).is_err());
    Ok(())
}
#[test]
fn catalogue_filters() {
    let mut entry = json!({"source":"curse","name":"Example","slug":"example","id":"42","game_flavours":["forever_classic"],"folders":[["Example"]],"download_count":100});
    let valid = entry.clone();
    entry["source"] = json!("github");
    let mut retail = valid.clone();
    retail["game_flavours"] = json!(["mainline"]);
    let data = json!({"version":8,"entries":[entry,retail,valid]});
    let projects = parse(data.to_string().as_bytes()).unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].folder.as_deref(), Some("Example"));
}

#[test]
fn partial_publish_is_reversed() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let base = temp.path().join("AddOns");
    let stage = temp.path().join("stage");
    fs::create_dir(&base)?;
    fs::create_dir_all(stage.join("First"))?;
    assert!(publish(&base, &stage, &["First".into(), "Missing".into()], 1).is_err());
    assert!(!base.join("First").exists());
    assert!(stage.join("First").exists());
    Ok(())
}

#[test]
#[ignore = "requires live Bagnon release"]
fn live_bundle_install() -> Result<()> {
    load()?;
    let temp = tempfile::tempdir()?;
    let base = temp.path().join("AddOns");
    fs::create_dir(&base)?;
    let mut args = json!({"id":1592});
    let plan = prepare(&base, &args, false)?;
    assert!(plan["errors"].as_array().unwrap().is_empty());
    assert!(plan["modules"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["name"] == "BagBrother" && m["role"] == "Required"));
    args["plan"] = plan;
    prepare(&base, &args, true)?;
    let rows = scan(&base)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Bagnon");
    assert!(base.join("BagBrother").is_dir());
    Ok(())
}
