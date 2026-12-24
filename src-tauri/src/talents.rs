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
const SPELL_MISC: u32 = 1003144;
/// INV_Misc_QuestionMark, for talents without a readable icon.
const UNKNOWN_ICON: u32 = 134400;
const SPELL_MISC_LAYOUT: u32 = 0x434B3607;
/// Interface/TalentFrame/<background>-TopLeft, -TopRight, -BottomLeft and
/// -BottomRight textures (file IDs from the community listfile).
const BACKGROUNDS: [(&str, [u32; 4]); 27] = [
    ("DruidBalance", [136878, 136879, 136876, 136877]),
    ("DruidFeralCombat", [136882, 136883, 136880, 136881]),
    ("DruidRestoration", [136886, 136887, 136884, 136885]),
    ("HunterBeastMastery", [136890, 136891, 136888, 136889]),
    ("HunterMarksmanship", [136894, 136895, 136892, 136893]),
    ("HunterSurvival", [136898, 136899, 136896, 136897]),
    ("MageArcane", [136902, 136903, 136900, 136901]),
    ("MageFire", [136906, 136907, 136904, 136905]),
    ("MageFrost", [136910, 136911, 136908, 136909]),
    ("PaladinCombat", [136914, 136915, 136912, 136913]),
    ("PaladinHoly", [136918, 136919, 136916, 136917]),
    ("PaladinProtection", [136922, 136923, 136920, 136921]),
    ("PriestDiscipline", [136926, 136927, 136924, 136925]),
    ("PriestHoly", [136930, 136931, 136928, 136929]),
    ("PriestShadow", [136934, 136935, 136932, 136933]),
    ("RogueAssassination", [136938, 136939, 136936, 136937]),
    ("RogueCombat", [136942, 136943, 136940, 136941]),
    ("RogueSubtlety", [136946, 136947, 136944, 136945]),
    ("ShamanElementalCombat", [136950, 136951, 136948, 136949]),
    ("ShamanEnhancement", [136954, 136955, 136952, 136953]),
    ("ShamanRestoration", [136958, 136959, 136956, 136957]),
    ("WarlockCurses", [136967, 136968, 136965, 136966]),
    ("WarlockDestruction", [136971, 136972, 136969, 136970]),
    ("WarlockSummoning", [136975, 136976, 136973, 136974]),
    ("WarriorArms", [136983, 136984, 136981, 136982]),
    ("WarriorFury", [136987, 136988, 136985, 136986]),
    ("WarriorProtection", [136991, 136992, 136989, 136990]),
];
/// Joins a tree's four background pieces (256x256, 64x256, 256x128, 64x128)
/// into one image.
fn background(files: &HashMap<u32, Vec<u8>>, ids: &[u32; 4]) -> Result<String> {
    let parts = ids
        .iter()
        .map(|id| blp::decode(files.get(id).context("Missing background")?))
        .collect::<Result<Vec<_>>>()?;
    let (w, h) = (parts[0].0 + parts[1].0, parts[0].1 + parts[2].1);
    let mut out = vec![0u8; w * h * 4];
    let at = [(0, 0), (parts[0].0, 0), (0, parts[0].1), (parts[0].0, parts[0].1)];
    for ((pw, ph, px), (x0, y0)) in parts.iter().zip(at) {
        for y in 0..*ph {
            let (dy, row) = (y0 + y, &px[y * pw * 4..(y + 1) * pw * 4]);
            if dy < h && x0 + pw <= w {
                out[(dy * w + x0) * 4..(dy * w + x0 + pw) * 4].copy_from_slice(row);
            }
        }
    }
    Ok(blp::data_url(&blp::png(w, h, &out)?))
}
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

    let files = storage.files(&[TALENT, TALENT_TAB, SPELL_NAME, CHR_CLASSES, SPELL_MISC])?;
    let talents = table(&files, TALENT, Some(TALENT_LAYOUT))?;
    let tabs = table(&files, TALENT_TAB, Some(TALENT_TAB_LAYOUT))?;
    let classes = table(&files, CHR_CLASSES, Some(CHR_CLASSES_LAYOUT))?;
    let names = table(&files, SPELL_NAME, None)?;
    // SpellMisc: SpellIconFileDataID 10, keyed by its SpellID relation.
    let misc = table(&files, SPELL_MISC, Some(SPELL_MISC_LAYOUT))?;
    let icon_of: HashMap<u32, u32> = misc
        .rows
        .iter()
        .filter_map(|r| Some((r.rel?, r.get(10))))
        .filter(|(_, icon)| *icon != 0)
        .collect();
    let mut wanted: Vec<u32> = vec![UNKNOWN_ICON];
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
        let icon = ranks.iter().find_map(|s| icon_of.get(s)).copied().unwrap_or(UNKNOWN_ICON);
        wanted.push(icon);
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
            "icon": icon,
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
                "icon": r.get(7),
                "background": tabs.string(r, 1).unwrap_or_default(),
                "talents": list,
            })
        })
        .collect();
    trees.sort_by_key(|t| (t["class"].as_u64(), t["order"].as_u64()));
    wanted.extend(trees.iter().filter_map(|t| t["icon"].as_u64().map(|i| i as u32)));
    wanted.sort();
    wanted.dedup();
    // Icons as PNG data URLs; unreadable ones fall back in the page.
    let mut icons = serde_json::Map::new();
    for (id, bytes) in storage.files(&wanted)? {
        if let Ok((w, h, px)) = blp::decode(&bytes) {
            icons.insert(id.to_string(), json!(blp::data_url(&blp::png(w, h, &px)?)));
        }
    }
    // Tree backgrounds, keyed by tree.
    let pieces: Vec<u32> = BACKGROUNDS.iter().flat_map(|(_, ids)| *ids).collect();
    let files = storage.files(&pieces)?;
    let mut backgrounds = serde_json::Map::new();
    for t in &trees {
        let name = t["background"].as_str().unwrap_or("");
        if let Some((_, ids)) = BACKGROUNDS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
            if let Ok(url) = background(&files, ids) {
                backgrounds.insert(t["id"].to_string(), json!(url));
            }
        }
    }
    let result = json!({"build": storage.version, "classes": class_list, "trees": trees, "icons": icons, "unknown": UNKNOWN_ICON, "backgrounds": backgrounds});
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
    let icons = v["icons"].as_object().unwrap();
    let missing = trees
        .iter()
        .flat_map(|t| t["talents"].as_array().unwrap())
        .filter(|t| !icons.contains_key(&t["icon"].to_string()) || t["icon"] == UNKNOWN_ICON)
        .count();
    println!(
        "{} trees, {talents} talents, {unnamed} unnamed, {} icons ({} KB), {missing} talents without their icon, {} backgrounds ({} KB), build {}",
        trees.len(),
        icons.len(),
        v["icons"].to_string().len() / 1024,
        v["backgrounds"].as_object().unwrap().len(),
        v["backgrounds"].to_string().len() / 1024,
        v["build"]
    );
    if let Ok(out) = std::env::var("FOREVERFORGE_TALENTS_OUT") {
        std::fs::write(out, v.to_string())?;
    }
    assert!(talents > 400 && unnamed <= 13);
    Ok(())
}
