//! The app's own copy of every finished play session, for the Progress
//! page. The addon keeps only the latest 200 sessions of all characters in
//! its saved data, so each time sessions are read the finished ones are
//! added to sessions.json in the app's data folder, and history outlasts
//! that limit.
use super::*;
use std::sync::OnceLock;

static DIR: OnceLock<PathBuf> = OnceLock::new();
/// At most this many sessions are kept: years of play.
const MAX: usize = 5000;

/// Sets the app's data folder, once.
pub fn set_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// The sessions just read from the game, newest first, with the earlier
/// ones the app kept. Unset (in tests) or unwritable, the game's alone.
pub fn with_history(found: Vec<Value>) -> Vec<Value> {
    let Some(dir) = DIR.get() else { return found };
    merge(&dir.join("sessions.json"), found.clone()).unwrap_or(found)
}

fn id(s: &Value) -> Option<String> {
    Some(format!("{}|{}", s["key"].as_str()?, s["start"].as_i64()?))
}

/// Adds the finished sessions in `found` to the file, replacing any it
/// already has, and returns them all, newest first. Each character's latest
/// session is still going on, so it's shown but not kept until finished.
pub fn merge(file: &Path, found: Vec<Value>) -> Result<Vec<Value>> {
    let mut kept: BTreeMap<String, Value> = match fs::read(file) {
        Ok(bytes) => serde_json::from_slice::<Vec<Value>>(&bytes)?
            .into_iter()
            .filter_map(|s| Some((id(&s)?, s)))
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e.into()),
    };
    let mut changed = false;
    let mut latest = vec![];
    for s in found {
        if s["latest"] == true {
            latest.push(s);
            continue;
        }
        let Some(k) = id(&s) else { continue };
        if kept.get(&k) != Some(&s) {
            kept.insert(k, s);
            changed = true;
        }
    }
    // A latest session that was also finished (the same start) is shown once.
    latest.retain(|s| id(s).is_none_or(|k| !kept.contains_key(&k)));
    let mut all: Vec<Value> = kept.into_values().collect();
    all.sort_by(|a, b| b["start"].as_f64().unwrap_or(0.0).total_cmp(&a["start"].as_f64().unwrap_or(0.0)));
    all.truncate(MAX);
    if changed {
        let dir = file.parent().context("No data folder")?;
        fs::create_dir_all(dir)?;
        let tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(tmp.as_file(), &all)?;
        tmp.persist(file)?;
    }
    all.extend(latest);
    all.sort_by(|a, b| b["start"].as_f64().unwrap_or(0.0).total_cmp(&a["start"].as_f64().unwrap_or(0.0)));
    Ok(all)
}

#[test]
fn keeps_sessions_the_game_dropped() -> Result<()> {
    let t = tempfile::tempdir()?;
    let file = t.path().join("data/sessions.json");
    let s = |key: &str, start: i64, xp: i64| json!({"key": key, "start": start, "xp": xp});
    let mut now = s("A", 300, 1);
    now["latest"] = json!(true);
    let first = merge(&file, vec![now.clone(), s("A", 200, 5), s("B", 100, 7)])?;
    assert_eq!(first.iter().map(|s| s["start"].as_i64().unwrap()).collect::<Vec<_>>(), [300, 200, 100]);
    // The game dropped B's session and finished A's latest; a new one began.
    let mut newer = s("A", 400, 2);
    newer["latest"] = json!(true);
    let second = merge(&file, vec![newer, s("A", 300, 9), s("A", 200, 5)])?;
    let got: Vec<_> = second.iter().map(|s| (s["start"].as_i64().unwrap(), s["xp"].as_i64().unwrap())).collect();
    assert_eq!(got, [(400, 2), (300, 9), (200, 5), (100, 7)]);
    // Only finished sessions are kept on disk.
    let disk: Vec<Value> = serde_json::from_slice(&fs::read(&file)?)?;
    assert_eq!(disk.len(), 3);
    assert!(disk.iter().all(|s| s["latest"].is_null()));
    Ok(())
}
