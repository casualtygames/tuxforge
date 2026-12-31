//! Exporting the installed addons as a list, and installing from one.
//!
//! The list is JSON: {"format":"tuxforge-addons","version":1,"game":
//! "1.60.1","addons":[{"name","project","folders"}],"unmapped":[names]}.
//! Imports go through the same review and verified install as Discover.
use super::*;

const FORMAT: &str = "tuxforge-addons";
/// Lists exported under the app's earlier names.
const OLD_FORMATS: [&str; 2] = ["foreveranvil-addons", "foreverforge-addons"];

/// The user's Downloads folder, falling back to home.
fn downloads() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    host_command("xdg-user-dir")
        .arg("DOWNLOAD")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.is_absolute() && directory(p) && *p != home)
        .or_else(|| Some(home.join("Downloads")).filter(|p| directory(p)))
        .unwrap_or(home)
}
/// Today's date as YYYY-MM-DD (UTC), without a date library.
fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}
pub fn list(base: &Path) -> Result<Value> {
    let rows = scan(base)?;
    let addons: Vec<Value> = rows
        .iter()
        .filter_map(|a| {
            Some(json!({
                "name": a.name,
                "project": a.project?,
                "folders": a.bundle.as_ref().map_or(vec![a.name.clone()], |b| b.folders.clone()),
            }))
        })
        .collect();
    let unmapped: Vec<&str> = rows
        .iter()
        .filter(|a| a.project.is_none())
        .map(|a| a.name.as_str())
        .collect();
    Ok(json!({
        "format": FORMAT,
        "version": 1,
        "game": game::current().tag(),
        "addons": addons,
        "unmapped": unmapped,
    }))
}
/// Writes the list to Downloads, never replacing a file. Returns its path.
pub fn export(base: &Path) -> Result<Value> {
    let text = serde_json::to_string_pretty(&list(base)?)?;
    let dir = downloads();
    for n in 1..100 {
        let name = match n {
            1 => format!("TuxForge-addons-{}.json", today()),
            _ => format!("TuxForge-addons-{}-{n}.json", today()),
        };
        let path = dir.join(name);
        match fs::File::create_new(&path) {
            Ok(mut f) => {
                f.write_all(text.as_bytes())?;
                return Ok(json!(path));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(anyhow!("Too many exports today in {}", dir.display()))
}
/// Projects from an exported list, checked for shape.
fn parse(text: &str) -> Result<Vec<(u64, String)>> {
    ensure!(text.len() <= 1 << 20, "Addon list too large");
    let v: Value = serde_json::from_str(text).context("Not a TuxForge addon list")?;
    ensure!(v["format"] == FORMAT || OLD_FORMATS.iter().any(|f| v["format"] == *f), "Not a TuxForge addon list");
    ensure!(v["version"] == 1, "This addon list needs a newer TuxForge");
    let mut out: Vec<(u64, String)> = vec![];
    for a in v["addons"].as_array().context("Addon list has no addons")? {
        let id = a["project"].as_u64().context("Addon list entry without a project")?;
        let name = a["name"].as_str().unwrap_or("").chars().take(200).collect();
        if !out.iter().any(|(i, _)| *i == id) {
            out.push((id, name))
        }
    }
    ensure!(out.len() <= 500, "Too many addons in the list");
    Ok(out)
}
pub fn preview(
    base: &Path,
    args: &Value,
    progress: &dyn Fn(usize, usize, &str),
) -> Result<Value> {
    let projects = parse(args["text"].as_str().context("Missing addon list")?)?;
    review(base, projects, &args["official"], progress)
}
/// Finds and reviews the projects providing missing required folders. Each
/// review must actually ship the folder. Returns the reviews and the
/// folders no project was found for.
pub fn dependencies(
    base: &Path,
    args: &Value,
    progress: &dyn Fn(usize, usize, &str),
) -> Result<Value> {
    let folders: Vec<&str> = args["folders"]
        .as_array()
        .context("Missing dependencies")?
        .iter()
        .filter_map(Value::as_str)
        .filter(|f| safe(f))
        .take(50)
        .collect();
    let mut projects: Vec<(u64, String)> = vec![];
    let mut unresolved = vec![];
    for (i, folder) in folders.iter().enumerate() {
        progress(i, folders.len(), folder);
        let live = || {
            api::search(folder, args["official"] != true)
                .ok()?
                .into_iter()
                .find(|v| {
                    v["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(folder))
                        || v["slug"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(folder))
                })
                .and_then(|v| Some((v["id"].as_u64()?, v["name"].as_str()?.to_string())))
        };
        match discover::provider(folder).or_else(live) {
            Some(p) if !projects.iter().any(|(id, _)| *id == p.0) => projects.push(p),
            Some(_) => {}
            None => unresolved.push(*folder),
        }
    }
    let mut reviews = review(base, projects, &args["official"], progress)?;
    // A project that doesn't ship any wanted folder can't help.
    for r in reviews.as_array_mut().into_iter().flatten() {
        let ships: Vec<&str> = r["plan"]["folders"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|f| folders.iter().any(|w| w.eq_ignore_ascii_case(f)))
            .collect();
        if r["status"] == "ready" && ships.is_empty() {
            r["status"] = json!("error");
            r["error"] = json!("Doesn't include a missing folder");
        } else {
            r["provides"] = json!(ships);
        }
    }
    Ok(json!({"reviews": reviews, "unresolved": unresolved}))
}
/// Reviews every project that isn't installed yet, like Discover's Review.
/// Reports progress per project.
fn review(
    base: &Path,
    projects: Vec<(u64, String)>,
    official: &Value,
    progress: &dyn Fn(usize, usize, &str),
) -> Result<Value> {
    let installed: Vec<u64> = scan(base)?.iter().filter_map(|a| a.project).collect();
    let total = projects.len();
    let mut out = vec![];
    for (i, (id, name)) in projects.into_iter().enumerate() {
        progress(i, total, &name);
        if installed.contains(&id) {
            out.push(json!({"id":id,"name":name,"status":"installed"}));
            continue;
        }
        discover::remember(id, &name);
        let plan = discover::prepare(base, &json!({"id":id,"official":official}), false);
        out.push(match plan {
            Ok(plan) if plan["errors"].as_array().is_some_and(|e| e.is_empty()) => {
                json!({"id":id,"name":name,"status":"ready","plan":plan})
            }
            Ok(plan) => json!({"id":id,"name":name,"status":"error",
                "error": plan["errors"].as_array().map(|e| e.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", "))}),
            Err(e) => json!({"id":id,"name":name,"status":"error","error":format!("{e:#}")}),
        });
    }
    progress(total, total, "");
    Ok(json!(out))
}
/// Installs reviewed projects one by one; each is re-verified against its
/// reviewed plan. One failure doesn't stop the rest.
pub fn install(
    base: &Path,
    args: &Value,
    progress: &dyn Fn(usize, usize, &str),
) -> Result<Value> {
    let items = args["items"].as_array().context("Nothing to install")?;
    let total = items.len();
    let mut out = vec![];
    for (i, item) in items.iter().enumerate() {
        let id = item["id"].as_u64().context("Missing project")?;
        let name = item["name"].as_str().unwrap_or("");
        progress(i, total, name);
        let request = json!({"id":id,"official":args["official"],"plan":item["plan"]});
        out.push(match discover::prepare(base, &request, true) {
            Ok(_) => json!({"id":id,"name":name,"ok":true}),
            Err(e) => json!({"id":id,"name":name,"ok":false,"error":format!("{e:#}")}),
        });
    }
    progress(total, total, "");
    Ok(json!(out))
}

#[test]
fn round_trip() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("Interface/AddOns");
    fs::create_dir_all(&base)?;
    local_test_addon(&base, "Tagged", "## X-Curse-Project-ID: 55")?;
    local_test_addon(&base, "Loose", "")?;
    let v = list(&base)?;
    assert_eq!(v["addons"], json!([{"name":"Tagged","project":55,"folders":["Tagged"]}]));
    assert_eq!(v["unmapped"], json!(["Loose"]));
    assert_eq!(parse(&v.to_string())?, vec![(55, "Tagged".to_string())]);
    assert!(parse("{}").is_err());
    for format in OLD_FORMATS {
        let old = format!(r#"{{"format":"{format}","version":1,"addons":[{{"name":"x","project":7}}]}}"#);
        assert_eq!(parse(&old)?, vec![(7, "x".to_string())]);
    }
    assert!(parse(r#"{"format":"tuxforge-addons","version":2,"addons":[]}"#).is_err());
    assert!(parse(r#"{"format":"tuxforge-addons","version":1,"addons":[{"name":"x"}]}"#).is_err());
    Ok(())
}
#[cfg(test)]
fn local_test_addon(base: &Path, n: &str, extra: &str) -> Result<()> {
    fs::create_dir_all(base.join(n))?;
    fs::write(
        base.join(n).join(format!("{n}.toc")),
        format!("## Interface: 16001\n## Version: 1\n{extra}\n"),
    )?;
    Ok(())
}
#[test]
fn dates() {
    let d = today();
    assert_eq!(d.len(), 10);
    assert!(d.starts_with("20"));
}
