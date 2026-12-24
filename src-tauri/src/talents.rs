//! Talent trees read from the installed client's own data, so they always
//! match the player's game version. Read-only; see casc.rs.
use super::*;
use casc::{Storage, Table};
use std::collections::HashMap;

// File IDs of the tables, stable across builds.
const TALENT: u32 = 1369062;
const TALENT_TAB: u32 = 2178102;
const SPELL_NAME: u32 = 1990283;
const CHR_CLASSES: u32 = 1361031;
const TACT_KEY: u32 = 1302850;
const TACT_KEY_LOOKUP: u32 = 1302851;
// Column layouts this reader understands (from WoWDBDefs).
const TALENT_LAYOUT: u32 = 0x147B0045;
const TALENT_TAB_LAYOUT: u32 = 0xB436F3C7;
const CHR_CLASSES_LAYOUT: u32 = 0xAFC9B0C2;

fn table(files: &HashMap<u32, Vec<u8>>, id: u32, layout: Option<u32>) -> Result<Table> {
    let t = Table::parse(files.get(&id).with_context(|| format!("Game table {id} missing"))?)?;
    ensure!(
        layout.is_none_or(|l| l == t.layout),
        "This game version's talent data has a new format. Update ForeverForge."
    );
    Ok(t)
}

/// `_forever_/Interface/AddOns` -> the game's talent trees as JSON.
pub fn load(base: &Path) -> Result<Value> {
    let flavor = base.parent().and_then(Path::parent).context("Unexpected AddOns location")?;
    let root = flavor.parent().context("Unexpected game location")?;
    let product = fs::read_to_string(flavor.join(".flavor.info"))
        .ok()
        .and_then(|t| t.lines().nth(1).map(|l| l.trim().to_string()))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "wowf".into());
    let cache_dir = flavor.join("Cache/ADB/enUS");
    let hotfix_file = cache_dir.join("DBCache.bin");
    let stamp = fs::metadata(&hotfix_file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let mut storage = Storage::open(root, &product)?;
    // Memoized per game build and hotfix cache, since reading takes a moment.
    static CACHE: std::sync::Mutex<Option<(String, Value)>> = std::sync::Mutex::new(None);
    let key = format!("{}/{}/{stamp}", root.display(), storage.version);
    if let Some((k, v)) = CACHE.lock().unwrap().as_ref() {
        if *k == key {
            return Ok(v.clone());
        }
    }
    let hotfixes = casc::hotfixes(&hotfix_file);
    // Encryption keys the client has: shipped ones plus hotfixed ones.
    let files = storage.files(&[TACT_KEY, TACT_KEY_LOOKUP])?;
    let keys = table(&files, TACT_KEY, None)?;
    let lookup = table(&files, TACT_KEY_LOOKUP, None)?;
    let mut key_of: HashMap<u32, [u8; 16]> = HashMap::new();
    let mut name_of: HashMap<u32, u64> = HashMap::new();
    for r in &keys.rows {
        if let Ok(k) = r.vals[0].iter().map(|b| *b as u8).collect::<Vec<_>>().try_into() {
            key_of.insert(r.id, k);
        }
    }
    for r in &lookup.rows {
        if let Ok(n) = <[u8; 8]>::try_from(r.vals[0].iter().map(|b| *b as u8).collect::<Vec<_>>()) {
            name_of.insert(r.id, u64::from_le_bytes(n));
        }
    }
    for (t, id, data) in &hotfixes {
        if *t == keys.hash && data.len() == 16 {
            key_of.insert(*id, data[..].try_into()?);
        }
        if *t == lookup.hash && data.len() == 8 {
            name_of.insert(*id, u64::from_le_bytes(data[..].try_into()?));
        }
    }
    storage.keys = key_of
        .into_iter()
        .filter_map(|(id, k)| Some((*name_of.get(&id)?, k)))
        .collect();

    let files = storage.files(&[TALENT, TALENT_TAB, SPELL_NAME, CHR_CLASSES])?;
    let talents = table(&files, TALENT, Some(TALENT_LAYOUT))?;
    let tabs = table(&files, TALENT_TAB, Some(TALENT_TAB_LAYOUT))?;
    let classes = table(&files, CHR_CLASSES, Some(CHR_CLASSES_LAYOUT))?;
    let names = table(&files, SPELL_NAME, None)?;
    let mut spell: HashMap<u32, String> = names
        .rows
        .iter()
        .filter_map(|r| Some((r.id, names.string(r, 0)?)))
        .collect();
    for (t, id, data) in &hotfixes {
        if *t == names.hash {
            let end = data.iter().position(|b| *b == 0).unwrap_or(data.len());
            spell.insert(*id, String::from_utf8_lossy(&data[..end]).into_owned());
        }
    }

    // ChrClasses: Name_lang 0, ID 29, ClassColorR/G/B 37-39.
    let class_list: Vec<Value> = classes
        .rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get(29),
                "name": classes.string(r, 0).unwrap_or_default(),
                "color": format!("#{:02x}{:02x}{:02x}", r.get(37), r.get(38), r.get(39)),
            })
        })
        .collect();
    // Talent: TierID 1, ColumnIndex 3, TabID 4, SpellRank 11,
    // PrereqTalent 12, PrereqRank 13 (zero-based rank).
    let mut by_tab: BTreeMap<u32, Vec<Value>> = BTreeMap::new();
    for r in &talents.rows {
        let ranks: Vec<u32> = r.vals[11].iter().copied().filter(|s| *s != 0).collect();
        if ranks.is_empty() {
            continue;
        }
        let name = ranks.iter().find_map(|s| spell.get(s).filter(|n| !n.is_empty()));
        let requires = r.vals[12]
            .iter()
            .zip(&r.vals[13])
            .filter(|(t, _)| **t != 0)
            .map(|(t, rank)| json!({"id": t, "rank": rank + 1}))
            .collect::<Vec<_>>();
        by_tab.entry(r.get(4)).or_default().push(json!({
            "id": r.id,
            "name": name,
            "tier": r.get(1),
            "column": r.get(3),
            "ranks": ranks.len(),
            "spells": ranks,
            "requires": requires,
        }));
    }
    // TalentTab: Name_lang 0, OrderIndex 3, ClassMask 5.
    let mut trees: Vec<Value> = tabs
        .rows
        .iter()
        .filter(|r| r.get(5) != 0)
        .map(|r| {
            let mut list = by_tab.remove(&r.id).unwrap_or_default();
            list.sort_by_key(|t| (t["tier"].as_u64(), t["column"].as_u64()));
            json!({
                "id": r.id,
                "name": tabs.string(r, 0).unwrap_or_default(),
                "class": r.get(5).trailing_zeros() + 1,
                "order": r.get(3),
                "talents": list,
            })
        })
        .collect();
    trees.sort_by_key(|t| (t["class"].as_u64(), t["order"].as_u64()));
    let result = json!({"build": storage.version, "classes": class_list, "trees": trees});
    *CACHE.lock().unwrap() = Some((key, result.clone()));
    Ok(result)
}

/// Reads the real installed client when FOREVERFORGE_GAME points at its
/// `_forever_/Interface/AddOns` folder.
#[test]
#[ignore]
fn live_talents() -> Result<()> {
    let base = PathBuf::from(std::env::var("FOREVERFORGE_GAME")?);
    let v = load(&base)?;
    let trees = v["trees"].as_array().unwrap();
    assert_eq!(trees.len(), 27);
    let talents: usize = trees.iter().map(|t| t["talents"].as_array().unwrap().len()).sum();
    let unnamed = trees
        .iter()
        .flat_map(|t| t["talents"].as_array().unwrap())
        .filter(|t| t["name"].is_null())
        .count();
    println!("{} trees, {talents} talents, {unnamed} unnamed, build {}", trees.len(), v["build"]);
    assert!(talents > 400 && unnamed <= 13);
    Ok(())
}
