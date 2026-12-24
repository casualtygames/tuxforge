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
    /// Every folder any release ships, for matching unmapped addons.
    #[serde(skip)]
    folders: Vec<String>,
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
            let mut folders: Vec<String> = e.folders.iter().flatten().cloned().collect();
            folders.sort();
            folders.dedup();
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
                folders,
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

/// The catalogue project most likely to ship `folder`: one whose only
/// folder it is, else the most downloaded one that includes it. Loads the
/// catalogue if needed.
pub fn provider(folder: &str) -> Option<(u64, String)> {
    if CATALOGUE.lock().unwrap().is_empty() {
        load().ok();
    }
    let catalogue = CATALOGUE.lock().unwrap();
    let ships = |p: &&Project| p.folders.iter().any(|f| f.eq_ignore_ascii_case(folder));
    catalogue
        .iter()
        .filter(ships)
        .find(|p| p.folder.as_deref().is_some_and(|f| f.eq_ignore_ascii_case(folder)))
        .or_else(|| catalogue.iter().find(ships))
        .map(|p| (p.id, p.name.clone()))
}
/// Makes a project known to Review and Install without the catalogue, as
/// for an imported addon list.
pub fn remember(id: u64, name: &str) {
    let mut catalogue = CATALOGUE.lock().unwrap();
    if !catalogue.iter().any(|e| e.id == id) {
        catalogue.push(Project {
            id,
            name: name.into(),
            slug: String::new(),
            downloads: 0,
            folder: None,
            folders: vec![],
        })
    }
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
                folders: vec![],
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
/// Likely CurseForge projects for an unmapped addon folder: catalogue
/// projects that ship a folder of this name (strongest), then a live lookup
/// of the folder name. Nothing is linked until the user picks one.
pub fn suggest(args: &Value) -> Result<Value> {
    let name = args["name"].as_str().context("Missing addon")?;
    ensure!(safe(name), "Invalid addon");
    if CATALOGUE.lock().unwrap().is_empty() {
        // Best effort: live lookup still works without the catalogue.
        load().ok();
    }
    let mut found: Vec<Value> = CATALOGUE
        .lock()
        .unwrap()
        .iter()
        .filter(|p| p.folders.iter().any(|f| f.eq_ignore_ascii_case(name)))
        .take(4)
        .map(|p| json!({"id":p.id,"name":p.name,"slug":p.slug,"downloads":p.downloads,"folderMatch":true}))
        .collect();
    let live = api::search(name, args["official"] != true).unwrap_or_default();
    for v in live.into_iter().take(4) {
        if !found.iter().any(|f| f["id"] == v["id"]) {
            let mut v = v;
            v["folderMatch"] = json!(false);
            found.push(v)
        }
    }
    Ok(json!(found))
}
/// The project ID a link target names: a number, or a URL or slug resolved
/// through the live lookup.
fn resolve(target: &str, public: bool) -> Result<u64> {
    let target = target.trim().trim_start_matches('#');
    if let Ok(id) = target.parse() {
        return Ok(id);
    }
    api::search(target, public)?
        .first()
        .and_then(|v| v["id"].as_u64())
        .context("No CurseForge project with a Forever release found for that link")
}
/// Links an unmapped addon to a CurseForge project after checking that the
/// project's current release contains a compatible folder of the same name.
/// The ID goes in the folder's .foreverforge.json marker, which updates keep.
pub fn link(base: &Path, args: &Value) -> Result<Value> {
    let name = args["name"].as_str().context("Missing addon")?;
    let public = args["official"] != true;
    let id = resolve(args["target"].as_str().context("Missing link")?, public)?;
    let a = inspect(base, name)?;
    ensure!(
        a.project.is_none() && a.bundle.is_none(),
        "{name} is already linked to CurseForge"
    );
    let temp = tempfile::tempdir()?;
    let candidate = Addon {
        project: Some(id),
        ..a.clone()
    };
    let plan = api::preview(&candidate, temp.path(), public, api::channel_of(base, id))
        .with_context(|| format!("CurseForge project #{id} doesn't fit {name}"))?;
    let _lock = acquire(base)?;
    // Re-read under the lock in case the folder changed during the download.
    ensure!(inspect(base, name)? == a, "{name} changed. Try again.");
    let marker = base.join(name).join(".foreverforge.json");
    ensure!(
        marker.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            || marker.symlink_metadata()?.is_file(),
        "Unexpected .foreverforge.json in {name}"
    );
    let tmp = base.join(name).join(".foreverforge.json.tmp");
    fs::write(&tmp, id.to_string())?;
    fs::rename(&tmp, &marker)?;
    Ok(plan)
}
/// Removes a link made with `link`. Mappings from the addon's own TOC or
/// from managed bundles are not links and stay.
pub fn unlink(base: &Path, name: &str) -> Result<()> {
    let a = inspect(base, name)?;
    ensure!(a.linked, "{name} has no CurseForge link to remove");
    let _lock = acquire(base)?;
    fs::remove_file(base.join(name).join(".foreverforge.json"))?;
    Ok(())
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
    // A channel the user picked for this review, else the project's saved one.
    let channel = args["channel"]
        .as_str()
        .and_then(api::Channel::parse)
        .unwrap_or_else(|| api::channel_of(base, id));
    let mut plan = match api::preview(&addon, temp.path(), args["official"] != true, channel) {
        Err(e) if !install && e.is::<api::NeedsChannel>() => {
            let needs = e.downcast_ref::<api::NeedsChannel>().unwrap().0;
            return Ok(json!({"id":id,"needs":needs.name(),"message":format!("{e:#}")}));
        }
        plan => plan?,
    };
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
        // Keep updating on the channel it was installed from.
        if channel != api::channel_of(base, id) {
            api::set_channel(base, id, channel)?;
        }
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
