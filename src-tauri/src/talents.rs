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
// Forever's talent trees use the Trait system: nodes on a grid, grouped
// into one node group per talent tab.
const TRAIT_NODE: u32 = 4420297;
const TRAIT_NODE_ENTRY: u32 = 4420298;
const TRAIT_GROUP_X_NODE: u32 = 4420302;
const TRAIT_NODE_X_ENTRY: u32 = 4420304;
const TRAIT_EDGE: u32 = 4420308;
const TRAIT_DEFINITION: u32 = 4420327;
const TRAIT_GROUP_DISPLAY: u32 = 7935808;
// Tooltip text and the numbers it refers to.
const SPELL: u32 = 1140089;
const SPELL_EFFECT: u32 = 1140088;
const SPELL_DURATION: u32 = 1137828;
const SPELL_AURA_OPTIONS: u32 = 1139952;
const SPELL_RADIUS: u32 = 1134584;
const CURVE_POINT: u32 = 892586;
const TRAIT_EFFECT_POINTS: u32 = 4536895;
const TRAIT_LAYOUTS: [(u32, u32); 13] = [
    (SPELL_EFFECT, 0x5362E3D4),
    (SPELL_DURATION, 0x4FDF0951),
    (SPELL_AURA_OPTIONS, 0x95F4D5E1),
    (SPELL_RADIUS, 0xF9A913EE),
    (CURVE_POINT, 0x7D4954A1),
    (TRAIT_EFFECT_POINTS, 0x7E18C372),
    (TRAIT_NODE, 0xA01A518A),
    (TRAIT_NODE_ENTRY, 0x733B015D),
    (TRAIT_GROUP_X_NODE, 0xB9288EB8),
    (TRAIT_NODE_X_ENTRY, 0x802ED455),
    (TRAIT_EDGE, 0x907C9B77),
    (TRAIT_DEFINITION, 0x060A9F4C),
    (TRAIT_GROUP_DISPLAY, 0x75AEB7FD),
];
/// Node positions: columns 600 apart, tabs side by side 4000 apart, tiers
/// 600 apart from the top row.
const GRID: f64 = 600.0;
const TAB_WIDTH: i64 = 4000;
const LEFT: i64 = 1020;
const TOP: i64 = 2130;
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

/// ForeverForge's cache folder (talent trees, item icons).
pub fn cache_dir() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    Some(dir.join("foreverforge"))
}
/// Where the talent trees last read are kept between runs.
fn cache_file() -> Option<std::path::PathBuf> {
    Some(cache_dir()?.join("talents.json"))
}
/// The talent trees last read, saved on disk, without checking the game:
/// shown straight away while `load` checks whether the game changed. Null
/// if there are none yet.
pub fn cached() -> Value {
    cache_file()
        .and_then(|f| fs::read(f).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map_or(Value::Null, |mut v| v["data"].take())
}

/// `_forever_/Interface/AddOns` -> the game's talent trees as JSON. Read
/// again only when the game's build or hotfixes changed since the last read
/// (kept in memory and on disk); `stamp` in the result changes with them.
/// `_forever_/Interface/AddOns` -> (`_forever_`, the World of Warcraft
/// folder that holds the game's storage, the product to read from it).
pub fn locate(base: &Path) -> Result<(&Path, &Path, String)> {
    let flavor = base.parent().and_then(Path::parent).context("Unexpected AddOns location")?;
    let root = flavor.parent().context("Unexpected game location")?;
    let product = fs::read_to_string(flavor.join(".flavor.info"))
        .ok()
        .and_then(|t| t.lines().nth(1).map(|l| l.trim().to_string()))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "wowf".into());
    Ok((flavor, root, product))
}
pub fn load(base: &Path) -> Result<Value> {
    let (flavor, root, product) = locate(base)?;
    let cache_dir = flavor.join("Cache/ADB/enUS");
    let hotfix_file = cache_dir.join("DBCache.bin");
    let stamp = fs::metadata(&hotfix_file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    // What the trees depend on: the installed builds and the hotfix cache.
    // Checked without opening the game's storage, which takes a moment.
    let build_info = fs::read_to_string(root.join(".build.info")).context("No .build.info")?;
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        // Bump FORMAT when the JSON below changes, so saved trees are read again.
        const FORMAT: u32 = 1;
        (root, &product, &build_info, stamp, env!("CARGO_PKG_VERSION"), FORMAT).hash(&mut h);
        format!("{:016x}", h.finish())
    };
    static CACHE: std::sync::Mutex<Option<(String, Value)>> = std::sync::Mutex::new(None);
    if let Some((k, v)) = CACHE.lock().unwrap().as_ref() {
        if *k == key {
            return Ok(v.clone());
        }
    }
    let file = cache_file();
    if let Some(saved) = file.as_ref().and_then(|f| fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        if saved["key"] == key.as_str() && saved["data"].is_object() {
            let v = saved["data"].clone();
            *CACHE.lock().unwrap() = Some((key, v.clone()));
            return Ok(v);
        }
    }
    let mut storage = Storage::open(root, &product)?;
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

    let mut ids = vec![TALENT, TALENT_TAB, SPELL_NAME, CHR_CLASSES, SPELL_MISC];
    ids.extend(TRAIT_LAYOUTS.iter().map(|(id, _)| *id));
    ids.push(SPELL);
    let files = storage.files(&ids)?;
    let trait_table = |id: u32| {
        let layout = TRAIT_LAYOUTS.iter().find(|(f, _)| *f == id).map(|(_, l)| *l);
        table(&files, id, layout)
    };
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
    let book_data = spell_book(&files, &misc, &hotfixes, &trait_table)?;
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
    // The classic Talent table still names each classic talent's tab, which
    // ties Forever's trees to a class, a tab name and its artwork. Its IDs
    // are kept as "legacy" so builds saved with them can be converted.
    let mut classic: HashMap<u32, (u32, u32)> = HashMap::new(); // spell -> (tab, talent)
    for r in &talents.rows {
        if let Some(first) = r.vals[11].iter().find(|s| **s != 0) {
            classic.insert(*first, (r.get(4), r.id));
        }
    }
    let tab_info: HashMap<u32, (String, String, u32)> = tabs
        .rows
        .iter()
        .map(|r| {
            (
                r.id,
                (
                    tabs.string(r, 0).unwrap_or_default(),
                    tabs.string(r, 1).unwrap_or_default(),
                    r.get(5).trailing_zeros() + 1,
                ),
            )
        })
        .collect();
    // TraitNode: ID 0, PosX 2, PosY 3. TraitNodeEntry: ID 0, Definition 1,
    // MaxRanks 2. TraitDefinition: OverrideName 0, ID 3, SpellID 4,
    // OverrideIcon 5. Group x node: group 1, node 2. Node x entry: node 1,
    // entry 2, index 3. Edge: left 2, right 3. Group display: group 0,
    // skill line 1, order 2.
    let nodes = trait_table(TRAIT_NODE)?;
    let entries = trait_table(TRAIT_NODE_ENTRY)?;
    let defs = trait_table(TRAIT_DEFINITION)?;
    let group_nodes = trait_table(TRAIT_GROUP_X_NODE)?;
    let node_entries = trait_table(TRAIT_NODE_X_ENTRY)?;
    let edges = trait_table(TRAIT_EDGE)?;
    let display = trait_table(TRAIT_GROUP_DISPLAY)?;
    let node_pos: HashMap<u32, (i64, i64)> = nodes
        .rows
        .iter()
        .map(|r| (r.get(0), (r.get(2) as i32 as i64, r.get(3) as i32 as i64)))
        .collect();
    let entry_of: HashMap<u32, (u32, u32)> = entries.rows.iter().map(|r| (r.get(0), (r.get(1), r.get(2)))).collect();
    let def_of: HashMap<u32, &casc::Row> = defs.rows.iter().map(|r| (r.get(3), r)).collect();
    let mut first_entry: HashMap<u32, (u32, u32)> = HashMap::new(); // node -> (index, entry)
    for r in &node_entries.rows {
        let (node, entry, index) = (r.get(1), r.get(2), r.get(3));
        if first_entry.get(&node).is_none_or(|(i, _)| index < *i) {
            first_entry.insert(node, (index, entry));
        }
    }
    // Edge types: 0 only drawn, 2 "sufficient" (any one of them unlocks the
    // talent), 3 "required" (all must be met).
    let mut prereqs: HashMap<u32, Vec<(u32, bool)>> = HashMap::new();
    for r in &edges.rows {
        if matches!(r.get(4), 2 | 3) {
            prereqs.entry(r.get(3)).or_default().push((r.get(2), r.get(4) == 2));
        }
    }
    let mut members: HashMap<u32, Vec<u32>> = HashMap::new();
    for r in &group_nodes.rows {
        members.entry(r.get(1)).or_default().push(r.get(2));
    }
    // Max ranks per node, for prerequisites (which must be maxed).
    let max_ranks = |node: u32| -> u32 {
        first_entry.get(&node).and_then(|(_, e)| entry_of.get(e)).map_or(1, |(_, r)| *r)
    };
    let mut trees: Vec<Value> = vec![];
    for d in &display.rows {
        let (group, skill, order) = (d.get(0), d.get(1), d.get(2));
        let mut list = vec![];
        let mut votes: HashMap<u32, usize> = HashMap::new();
        for node in members.get(&group).into_iter().flatten() {
            let (Some((x, y)), Some((_, entry))) = (node_pos.get(node), first_entry.get(node)) else { continue };
            let Some((def_id, ranks)) = entry_of.get(entry) else { continue };
            let Some(def) = def_of.get(def_id) else { continue };
            let spell_id = def.get(4);
            let name = defs
                .string(def, 0)
                .filter(|n| !n.is_empty())
                .or_else(|| spell.get(&spell_id).filter(|n| !n.is_empty()).cloned());
            let icon = Some(def.get(5))
                .filter(|i| *i != 0)
                .or_else(|| icon_of.get(&spell_id).copied())
                .unwrap_or(UNKNOWN_ICON);
            wanted.push(icon);
            let legacy = classic.get(&spell_id).map(|(tab, talent)| {
                *votes.entry(*tab).or_default() += 1;
                *talent
            });
            let book = spelltext::Book { spells: &book_data.0, ranked: &book_data.1 };
            let descriptions: Vec<Option<String>> = (1..=*ranks as usize)
                .map(|r| book.describe(spell_id, r).filter(|d| !d.is_empty()))
                .collect();
            let column = (((x - LEFT).rem_euclid(TAB_WIDTH)) as f64 / GRID).round() as i64;
            let tier = ((y - TOP) as f64 / GRID).round() as i64;
            if !(0..4).contains(&column) || !(0..12).contains(&tier) {
                continue;
            }
            let requires: Vec<Value> = prereqs
                .get(node)
                .into_iter()
                .flatten()
                .map(|(p, any)| json!({"id": p, "rank": max_ranks(*p), "any": any}))
                .collect();
            list.push(json!({
                "id": node,
                "name": name,
                "tier": tier,
                "column": column,
                "ranks": ranks,
                "icon": icon,
                "spells": [spell_id],
                "requires": requires,
                "legacy": legacy,
                "descriptions": descriptions,
            }));
        }
        list.sort_by_key(|t| (t["tier"].as_u64(), t["column"].as_u64()));
        // The classic tab most of this tree's talents come from.
        let Some((tab, _)) = votes.into_iter().max_by_key(|(_, n)| *n) else { continue };
        let Some((name, background, class)) = tab_info.get(&tab) else { continue };
        let tab_icon = tabs.rows.iter().find(|r| r.id == tab).map_or(0, |r| r.get(7));
        trees.push(json!({
            "id": group,
            "skill": skill,
            "name": name,
            "class": class,
            "order": order,
            "icon": tab_icon,
            "background": background,
            "talents": list,
        }));
    }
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
    let result = json!({"build": storage.version, "stamp": key, "classes": class_list, "trees": trees, "icons": icons, "unknown": UNKNOWN_ICON, "backgrounds": backgrounds});
    // Saved for the next run; written whole, so a reader never sees half.
    if let Some(file) = &file {
        let saved = json!({"key": key, "data": result});
        let tmp = file.with_extension("json.tmp");
        let wrote = file.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(&tmp, saved.to_string())).and_then(|_| fs::rename(&tmp, file));
        if wrote.is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
    *CACHE.lock().unwrap() = Some((key, result.clone()));
    Ok(result)
}

/// Reads the real installed client when FOREVERFORGE_GAME points at its
/// `_forever_/Interface/AddOns` folder.
#[test]
#[ignore]
fn live_talents() -> Result<()> {
    let base = PathBuf::from(std::env::var("FOREVERFORGE_GAME")?);
    let started = std::time::Instant::now();
    let v = load(&base)?;
    println!("first read {:?}", started.elapsed());
    // Saved on disk with its stamp, and a second read is immediate.
    assert_eq!(cached()["stamp"], v["stamp"]);
    let again = std::time::Instant::now();
    assert_eq!(load(&base)?["stamp"], v["stamp"]);
    assert!(again.elapsed() < std::time::Duration::from_millis(500), "second read took {:?}", again.elapsed());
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
    assert!(talents > 450 && unnamed <= 20);
    let all: Vec<&Value> = trees.iter().flat_map(|t| t["talents"].as_array().unwrap()).collect();
    let described = all.iter().filter(|t| t["descriptions"][0].is_string()).count();
    let leftover = all
        .iter()
        .filter_map(|t| t["descriptions"][0].as_str())
        .filter(|d| d.contains('$'))
        .count();
    println!("{described} talents described, {leftover} with unfilled variables");
    for t in all.iter().filter(|t| t["descriptions"][0].is_string()).step_by(37) {
        println!("  {}: {}", t["name"], t["descriptions"]);
    }
    for d in all.iter().filter_map(|t| t["descriptions"][0].as_str()).filter(|d| d.contains('$')).take(12) {
        println!("  unfilled: {d}");
    }
    assert!(described > 440);
    Ok(())
}

type Spells = HashMap<u32, spelltext::Spell>;
type Ranked = HashMap<(u32, u32), Vec<f64>>;
/// Spell texts with their effect values, durations and the like, plus the
/// per-rank values talents set through TraitDefinitionEffectPoints.
fn spell_book(
    files: &HashMap<u32, Vec<u8>>,
    misc: &Table,
    hotfixes: &[(u32, u32, Vec<u8>)],
    trait_table: &dyn Fn(u32) -> Result<Table>,
) -> Result<(Spells, Ranked)> {
    let float = |v: u32| f32::from_bits(v) as f64;
    let (hash, mut texts) = Table::sparse_strings(files.get(&SPELL).context("Game table Spell missing")?)?;
    for (t, id, data) in hotfixes {
        if *t == hash {
            texts.insert(*id, casc::split_strings(data));
        }
    }
    let mut spells: Spells = texts
        .into_iter()
        .map(|(id, t)| {
            // NameSubtext, Description, AuraDescription.
            let spell = spelltext::Spell {
                description: t.get(1).cloned().unwrap_or_default(),
                aura: t.get(2).cloned().unwrap_or_default(),
                ..Default::default()
            };
            (id, spell)
        })
        .collect();
    // SpellRadius: Radius 0. SpellDuration: Duration 0.
    let radius: HashMap<u32, f64> = trait_table(SPELL_RADIUS)?.rows.iter().map(|r| (r.id, float(r.get(0)))).collect();
    let duration: HashMap<u32, f64> = trait_table(SPELL_DURATION)?.rows.iter().map(|r| (r.id, r.get(0) as i32 as f64)).collect();
    // SpellEffect: DifficultyID 1, EffectIndex 2, EffectAuraPeriod 6,
    // EffectBasePointsF 22, EffectRadiusIndex 26; SpellID relation.
    for r in &trait_table(SPELL_EFFECT)?.rows {
        let (Some(spell), 0) = (r.rel, r.get(1)) else { continue };
        // Spells without text of their own are still referred to by others.
        let s = spells.entry(spell).or_default();
        let effect = spelltext::Effect {
            base: float(r.get(22)),
            period: r.get(6) as f64,
            radius: r.vals[26].iter().find_map(|i| radius.get(i).filter(|r| **r > 0.0)).copied().unwrap_or(0.0),
        };
        s.effects.insert(r.get(2), effect);
    }
    // SpellMisc: DifficultyID 1, DurationIndex 3.
    for r in &misc.rows {
        if let (Some(spell), 0) = (r.rel, r.get(1)) {
            if let Some(d) = duration.get(&r.get(3)) {
                spells.entry(spell).or_default().duration = *d;
            }
        }
    }
    // SpellAuraOptions: DifficultyID 0, CumulativeAura 1,
    // ProcCategoryRecovery 2, ProcChance 3, ProcCharges 4.
    for r in &trait_table(SPELL_AURA_OPTIONS)?.rows {
        if let (Some(spell), 0) = (r.rel, r.get(0)) {
            let s = spells.entry(spell).or_default();
            (s.stacks, s.proc_cooldown, s.proc_chance, s.proc_charges) =
                (r.get(1) as f64, r.get(2) as f64, r.get(3) as f64, r.get(4) as f64);
        }
    }
    // CurvePoint: Pos 0 (rank, value), CurveID 3, OrderIndex 4.
    let mut curves: HashMap<u32, Vec<(u32, f64, f64)>> = HashMap::new();
    for r in &trait_table(CURVE_POINT)?.rows {
        let pos = &r.vals[0];
        if pos.len() == 2 {
            curves.entry(r.get(3)).or_default().push((r.get(4), float(pos[0]), float(pos[1])));
        }
    }
    // TraitDefinitionEffectPoints: definition 1, effect index 2, curve 4.
    // TraitDefinition: ID 3, SpellID 4.
    let spell_of: HashMap<u32, u32> = trait_table(TRAIT_DEFINITION)?.rows.iter().map(|r| (r.get(3), r.get(4))).collect();
    let mut ranked: Ranked = HashMap::new();
    for r in &trait_table(TRAIT_EFFECT_POINTS)?.rows {
        let (Some(spell), Some(points)) = (spell_of.get(&r.get(1)), curves.get_mut(&r.get(4))) else { continue };
        points.sort_by_key(|p| p.0);
        // One point per rank: (1, value at rank 1), (2, ...), ...
        let max = points.iter().map(|p| p.1).fold(0.0, f64::max).round() as usize;
        let values = (1..=max.min(10))
            .map(|rank| {
                points.iter().rev().find(|p| p.1 <= rank as f64 + 0.01).or(points.first()).map_or(0.0, |p| p.2)
            })
            .collect();
        ranked.insert((*spell, r.get(2)), values);
    }
    Ok((spells, ranked))
}
