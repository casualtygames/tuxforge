//! Item icons for the Characters page, read from the game's own storage
//! (read only, like the talent icons) and kept as PNGs in the cache folder,
//! so the storage is opened only for icons not seen before.
use super::*;
use std::collections::HashSet;
use std::sync::Mutex;

/// At most this many icons in one request.
const MAX: usize = 5000;

/// Icons the storage didn't have this session: not looked for again.
static MISSING: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

/// Icon file IDs -> {id: PNG data URL}. Icons that can't be read are left
/// out; the page shows a placeholder for them.
pub fn icons(base: &Path, args: &Value) -> Result<Value> {
    let mut ids: Vec<u32> = args
        .as_array()
        .context("Expected a list of icons")?
        .iter()
        .filter_map(|v| v.as_u64())
        .filter(|&i| i > 0 && i <= u32::MAX as u64)
        .map(|i| i as u32)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ensure!(ids.len() <= MAX, "Too many icons");
    let dir = talents::cache_dir().context("No cache folder")?.join("icons");
    let mut out = serde_json::Map::new();
    let mut wanted = vec![];
    {
        let missing = MISSING.lock().unwrap();
        for id in ids {
            match fs::read(dir.join(format!("{id}.png"))) {
                Ok(png) => {
                    out.insert(id.to_string(), json!(blp::data_url(&png)));
                }
                Err(_) if missing.as_ref().is_some_and(|m| m.contains(&id)) => {}
                Err(_) => wanted.push(id),
            }
        }
    }
    if wanted.is_empty() {
        return Ok(Value::Object(out));
    }
    let (_, root, product) = talents::locate(base)?;
    let storage = casc::Storage::open(root, &product)?;
    let files = storage.files(&wanted)?;
    fs::create_dir_all(&dir)?;
    let mut missing = MISSING.lock().unwrap();
    for id in wanted {
        let png = files
            .get(&id)
            .and_then(|b| blp::decode(b).ok())
            .and_then(|(w, h, px)| blp::png(w, h, &px).ok());
        let Some(png) = png else {
            missing.get_or_insert_with(HashSet::new).insert(id);
            continue;
        };
        let tmp = tempfile::NamedTempFile::new_in(&dir)?;
        fs::write(tmp.path(), &png)?;
        tmp.persist(dir.join(format!("{id}.png")))?;
        out.insert(id.to_string(), json!(blp::data_url(&png)));
    }
    Ok(Value::Object(out))
}

#[test]
#[ignore]
fn live_icons() -> Result<()> {
    let base = PathBuf::from(std::env::var("FOREVERANVIL_GAME")?);
    let cache = tempfile::tempdir()?;
    std::env::set_var("XDG_CACHE_HOME", cache.path());
    // The question mark, Thorium Bar, Hearthstone; and one that doesn't exist.
    let ids = json!([134400, 133233, 134414, 4294967000u64]);
    let started = std::time::Instant::now();
    let v = icons(&base, &ids)?;
    println!("first read {:?}", started.elapsed());
    for id in ["134400", "133233", "134414"] {
        assert!(v[id].as_str().is_some_and(|u| u.starts_with("data:image/png;base64,")), "{id}");
    }
    assert!(v.get("4294967000").is_none());
    // Saved: the second read doesn't open the storage.
    let again = std::time::Instant::now();
    assert_eq!(icons(&base, &ids)?, v);
    println!("second read {:?}", again.elapsed());
    assert!(again.elapsed() < std::time::Duration::from_millis(200));
    Ok(())
}
