//! The TuxForge in-game addon: shows the build chosen in the app and
//! what to take next. The app writes it to the AddOns folder when turned
//! on, rewrites its plan when the chosen build changes, and removes it when
//! turned off. It only ever touches a folder it made itself.
use std::collections::BTreeMap;
use super::*;

pub const FOLDER: &str = "TuxForge";
/// Marks the folder as ours, so a user's own folder of that name is never
/// overwritten or removed.
pub const MARKER: &str = ".tuxforge-managed";
const CODE: &str = include_str!("../addon/TuxForge.lua");
/// The TuxForge window, opened with /tux or the minimap button.
const UI: &str = include_str!("../addon/UI.lua");
/// The addon's code files, in the order the game loads them after Build.lua.
const FILES: [(&str, &str); 2] = [("TuxForge.lua", CODE), ("UI.lua", UI)];
/// Pictures for the window, as TGA, which WoW can load from an addon: the
/// penguin on the anvil (64×64) and the tabs' icons (32×32, white on clear,
/// drawn from the Lucide icons the app uses, ISC licence).
const IMAGES: [(&str, &[u8]); 9] = [
    ("Logo.tga", include_bytes!("../addon/Logo.tga")),
    ("Tab-overview.tga", include_bytes!("../addon/Tab-overview.tga")),
    ("Tab-characters.tga", include_bytes!("../addon/Tab-characters.tga")),
    ("Tab-items.tga", include_bytes!("../addon/Tab-items.tga")),
    ("Tab-professions.tga", include_bytes!("../addon/Tab-professions.tga")),
    ("Tab-lockouts.tga", include_bytes!("../addon/Tab-lockouts.tga")),
    ("Tab-session.tga", include_bytes!("../addon/Tab-session.tga")),
    ("Tab-talents.tga", include_bytes!("../addon/Tab-talents.tga")),
    ("Tab-settings.tga", include_bytes!("../addon/Tab-settings.tga")),
];

fn toc() -> String {
    let files: Vec<&str> = FILES.iter().map(|(name, _)| *name).collect();
    format!(
        "## Interface: {}\n## Title: TuxForge\n## Notes: Your characters, items, lockouts, sessions and talent build. /tux opens it.\n## Author: TuxForge\n## Version: {}\n## SavedVariables: TuxForgeDB\n\nBuild.lua\n{}\n",
        game::current().interface(),
        selfupdate::current(),
        files.join("\n")
    )
}
/// The addon under the app's earlier names, newest first: its folder, the
/// marker this app left in it, and the variables of its plans and saved
/// data. The saved data is still read, so characters and sessions carry
/// over. Each old name is also a popular CurseForge addon's, so a folder is
/// only ever touched when it has this app's marker.
struct Old {
    folder: &'static str,
    marker: &'static str,
    builds: &'static str,
    db: &'static str,
}
const OLD: [Old; 2] = [
    Old { folder: "ForeverAnvil", marker: ".foreveranvil-managed", builds: "ForeverAnvilBuilds", db: "ForeverAnvilDB" },
    Old { folder: "ForeverForge", marker: ".foreverforge-managed", builds: "ForeverForgeBuilds", db: "ForeverForgeDB" },
];

/// Whether `dir` is the addon this app writes.
pub fn managed(dir: &Path) -> bool {
    dir.join(MARKER).is_file()
}

/// A Lua string literal.
fn lua(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn text(v: &Value, max: usize) -> Result<String> {
    let s = v.as_str().context("Missing text")?;
    ensure!(s.chars().count() <= max, "Text too long");
    Ok(s.to_string())
}

/// A build id from the app: short, letters and digits only.
fn build_id(v: &Value) -> Result<String> {
    let id = text(v, 40)?;
    ensure!(!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()), "Bad build id");
    Ok(id)
}

/// `{ "1": id, "2": id }`, which build each spec follows, as Lua.
fn specs(v: &Value) -> Result<String> {
    let mut out = String::from("{ ");
    for spec in ["1", "2"] {
        if let Some(id) = v.get(spec).filter(|i| !i.is_null()) {
            out.push_str(&format!("[{spec}] = {}, ", lua(&build_id(id)?)));
        }
    }
    out.push('}');
    Ok(out)
}

/// The plans as Lua:
/// ```lua
/// TuxForgeBuilds = {
///   plans = { ["<build id>"] = { name, className, points } },
///   classes = { [classID] = { [1] = "<build id>", [2] = "<build id>" } },
///   characters = { ["Name-Realm"] = { [1] = "<build id>", [2] = "<build id>" } },
/// }
/// ```
/// Spec 1 is the game's Primary talents, 2 its Secondary. A character's own
/// choice comes first, then its class's.
fn plans(args: &Value) -> Result<String> {
    let builds = args["plans"].as_array().context("Missing builds")?;
    ensure!(builds.len() <= 60, "Too many builds");
    let mut out = String::from("TuxForgeBuilds = {\n  plans = {\n");
    for b in builds {
        out.push_str(&plan(b)?);
    }
    out.push_str("  },\n  classes = {\n");
    let classes = args["classes"].as_object().map(|m| m.iter().collect::<Vec<_>>()).unwrap_or_default();
    ensure!(classes.len() <= 20, "Too many classes");
    for (class, picks) in classes {
        let class: u32 = class.parse().context("Bad class")?;
        out.push_str(&format!("    [{class}] = {},\n", specs(picks)?));
    }
    out.push_str("  },\n  characters = {\n");
    let characters = args["characters"].as_object().map(|m| m.iter().collect::<Vec<_>>()).unwrap_or_default();
    ensure!(characters.len() <= 200, "Too many characters");
    for (name, picks) in characters {
        ensure!(name.chars().count() <= 80, "Character name too long");
        out.push_str(&format!("    [{}] = {},\n", lua(name), specs(picks)?));
    }
    out.push_str("  },\n}\n");
    Ok(out)
}

fn plan(build: &Value) -> Result<String> {
    let points = build["points"].as_array().context("Missing points")?;
    ensure!(points.len() <= 60, "Too many points");
    let mut out = format!(
        "    [{}] = {{\n      name = {},\n      className = {},\n      points = {{\n",
        lua(&build_id(&build["id"])?),
        lua(&text(&build["name"], 80)?),
        lua(&text(&build["className"], 40)?),
    );
    for p in points {
        out.push_str(&format!(
            "        {{ node = {}, spell = {}, icon = {}, max = {}, name = {}, tree = {} }},\n",
            p["node"].as_u64().context("Missing talent")?,
            p["spell"].as_u64().unwrap_or(0),
            p["icon"].as_u64().unwrap_or(134400),
            p["max"].as_u64().context("Missing ranks")?.min(9),
            lua(&text(&p["name"], 80)?),
            lua(&text(&p["tree"], 40)?),
        ));
    }
    out.push_str("      },\n    },\n");
    Ok(out)
}

fn write_file(path: &Path, data: impl AsRef<[u8]>) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// The addon folders under earlier names that this app wrote, newest first.
fn old_dirs(base: &Path) -> Vec<(&'static Old, std::path::PathBuf)> {
    OLD.iter()
        .map(|o| (o, base.join(o.folder)))
        .filter(|(o, dir)| dir.join(o.marker).is_file())
        .collect()
}

/// Replaces the addon under an earlier name with this one, keeping the
/// builds the newest of them followed.
fn retire_old(base: &Path) -> Result<()> {
    let old = old_dirs(base);
    if let Some((o, dir)) = old.first() {
        if !base.join(FOLDER).exists() {
            let plans = std::fs::read_to_string(dir.join("Build.lua")).unwrap_or_default();
            let plans = match plans.strip_prefix(&format!("{} = {{", o.builds)) {
                Some(rest) => format!("TuxForgeBuilds = {{{rest}"),
                None => "TuxForgeBuilds = { plans = {} }\n".to_string(),
            };
            install(base, &plans)?;
        }
    }
    if installed(base) {
        for (_, dir) in old {
            std::fs::remove_dir_all(dir)?;
        }
    }
    Ok(())
}

/// Installs or updates the addon with the chosen builds (see `plans`).
pub fn write(base: &Path, args: &Value) -> Result<Value> {
    install(base, &plans(args)?)?;
    retire_old(base)?;
    Ok(Value::Null)
}

fn install(base: &Path, plans: &str) -> Result<()> {
    let dir = base.join(FOLDER);
    if dir.exists() {
        ensure!(
            managed(&dir),
            "An addon folder named {FOLDER} that TuxForge didn't make is already there. Rename or remove it first"
        );
    } else {
        std::fs::create_dir(&dir)?;
        std::fs::write(dir.join(MARKER), "Written by the TuxForge app. Turn it off on the Talents page.\n")?;
    }
    write_file(&dir.join("TuxForge.toc"), &toc())?;
    for (name, code) in FILES {
        write_file(&dir.join(name), code)?;
    }
    for (name, data) in IMAGES {
        write_file(&dir.join(name), data)?;
    }
    write_file(&dir.join("Build.lua"), plans)?;
    Ok(())
}

/// Brings an installed addon's code up to date with this version of the
/// app, keeping its plans. Nothing happens if it isn't installed.
pub fn refresh(base: &Path) -> Result<()> {
    retire_old(base)?;
    if !installed(base) {
        return Ok(());
    }
    let dir = base.join(FOLDER);
    let toc = toc();
    for (name, code) in FILES.iter().copied().chain([("TuxForge.toc", toc.as_str())]) {
        let file = dir.join(name);
        if std::fs::read_to_string(&file).ok().as_deref() != Some(code) {
            write_file(&file, code)?;
        }
    }
    for (name, data) in IMAGES {
        let file = dir.join(name);
        if std::fs::read(&file).ok().as_deref() != Some(data) {
            write_file(&file, data)?;
        }
    }
    Ok(())
}

/// Removes the addon, if it's the one this app wrote.
pub fn remove(base: &Path) -> Result<Value> {
    let dir = base.join(FOLDER);
    if dir.exists() {
        ensure!(managed(&dir), "The {FOLDER} addon folder wasn't made by TuxForge, so it was left alone");
        std::fs::remove_dir_all(&dir)?;
    }
    for (_, dir) in old_dirs(base) {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(Value::Null)
}

/// Whether the addon is installed.
pub fn installed(base: &Path) -> bool {
    managed(&base.join(FOLDER))
}

/// The addon's saved settings in each WoW account
/// (`_forever_/WTF/Account/*/SavedVariables/TuxForge.lua`, which the
/// game writes on logout and /reload). Read only.
fn saved(base: &Path) -> Result<Vec<Value>> {
    let flavor = base.parent().and_then(Path::parent).context("Unexpected AddOns location")?;
    let accounts = flavor.join("WTF").join("Account");
    let mut out = vec![];
    for account in std::fs::read_dir(&accounts).into_iter().flatten().flatten() {
        let vars = account.path().join("SavedVariables");
        // The oldest first, so newer items win in `items`.
        for o in OLD.iter().rev() {
            if let Some(db) = read_db(&vars.join(format!("{}.lua", o.folder)), o.db) {
                out.push(finished(db));
            }
        }
        if let Some(db) = read_db(&vars.join("TuxForge.lua"), "TuxForgeDB") {
            out.push(db);
        }
    }
    Ok(out)
}

fn read_db(file: &Path, name: &str) -> Option<Value> {
    let meta = std::fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > 16 << 20 {
        return None;
    }
    let mut vars = savedvars::parse(&std::fs::read_to_string(file).ok()?).ok()?;
    Some(vars[name].take()).filter(Value::is_object)
}

/// Saved data under an earlier name. The sessions it had open were never
/// finished in game, so they count as finished ones. Only entries shaped
/// like this addon's are kept: the CurseForge addons with those names may
/// use the same variable names.
fn finished(mut db: Value) -> Value {
    let mut sessions = match db["sessions"].take() {
        Value::Object(m) => m.into_iter().map(|(_, v)| v).collect(),
        Value::Array(a) => a,
        _ => vec![],
    };
    if let Value::Object(open) = db["sessionNow"].take() {
        sessions.extend(open.into_iter().map(|(_, v)| v));
    }
    db["sessions"] = json!(sessions);
    if let Value::Object(chars) = &mut db["characters"] {
        chars.retain(|_, c| c["level"].is_number() && c["classID"].is_number());
    }
    if let Value::Object(items) = &mut db["items"] {
        // Lua lists read as numbered tables.
        items.retain(|_, i| i["lines"].is_object() || i["lines"].is_array());
    }
    db
}

/// The characters the addon has seen, from every account.
pub fn characters(base: &Path) -> Result<Value> {
    let mut found = vec![];
    for db in saved(base)? {
        let Some(chars) = db["characters"].as_object() else { continue };
        for (key, c) in chars {
            if !c.is_object() {
                continue;
            }
            let mut c = c.clone();
            c["key"] = json!(key);
            found.push(c);
        }
    }
    // Most recently played first. A character the old addon also saved is
    // shown once, as the newer save has it.
    found.sort_by(|a, b| b["time"].as_f64().unwrap_or(0.0).total_cmp(&a["time"].as_f64().unwrap_or(0.0)));
    let mut seen = std::collections::HashSet::new();
    found.retain(|c| seen.insert(c["key"].as_str().unwrap_or("").to_string()));
    Ok(json!(found))
}

/// Play sessions from every account, newest first: the finished ones the
/// addon keeps, and each character's latest, which it finishes at the next
/// login.
pub fn sessions(base: &Path) -> Result<Value> {
    Ok(json!(progress::with_history(collect_sessions(saved(base)?))))
}

/// When each character reached each level, and after how long played:
/// `{ "Name-Realm": { "<level>": { time, played } } }`, from every account.
pub fn level_ups(base: &Path) -> Result<Value> {
    let mut out = serde_json::Map::new();
    for db in saved(base)? {
        let Value::Object(chars) = &db["levelUps"] else { continue };
        for (key, levels) in chars {
            let Value::Object(levels) = levels else { continue };
            let mine = out.entry(key.clone()).or_insert_with(|| json!({}));
            for (level, at) in levels {
                if at["time"].is_number() {
                    mine[level] = at.clone();
                }
            }
        }
    }
    Ok(Value::Object(out))
}

fn collect_sessions(dbs: Vec<Value>) -> Vec<Value> {
    fn entries(v: &Value) -> Vec<Value> {
        match v {
            Value::Object(m) => m.values().cloned().collect(),
            Value::Array(a) => a.clone(),
            _ => vec![],
        }
    }
    // Something happened: idle logins (standing in town) aren't worth a card.
    fn eventful(s: &Value) -> bool {
        let n = |k: &str| s[k].as_f64().unwrap_or(0.0);
        let some = |k: &str| !entries(&s[k]).is_empty();
        ["xp", "gained", "spent", "kills", "deaths"].iter().any(|k| n(k) > 0.0)
            || n("level") > n("startLevel").max(0.0) && s["startLevel"].is_number()
            || some("quests")
            || some("loot")
    }
    let mut found = vec![];
    // Quality and icon of items the characters carry, for loot the addon saw
    // before the game had the item's details.
    let mut known = serde_json::Map::new();
    for db in dbs {
        found.extend(entries(&db["sessions"]));
        for mut s in entries(&db["sessionNow"]) {
            s["latest"] = json!(true);
            found.push(s);
        }
        for c in entries(&db["characters"]) {
            for place in ["bags", "bank", "equipped"] {
                if let Value::Object(items) = &c[place] {
                    for (id, item) in items {
                        if item["q"].is_number() {
                            known.entry(id.clone()).or_insert_with(|| item.clone());
                        }
                    }
                }
            }
        }
    }
    found.retain(|s| s["start"].is_number() && eventful(s));
    for s in &mut found {
        if let Value::Object(loot) = &mut s["loot"] {
            for (id, item) in loot.iter_mut() {
                let Some(have) = known.get(id) else { continue };
                for k in ["q", "i"] {
                    if item[k].is_null() && !have[k].is_null() {
                        item[k] = have[k].clone();
                    }
                }
            }
        }
    }
    found.sort_by(|a, b| b["start"].as_f64().unwrap_or(0.0).total_cmp(&a["start"].as_f64().unwrap_or(0.0)));
    found
}

#[test]
fn reads_sessions_newest_first() -> Result<()> {
    let text = r#"TuxForgeDB = {
  ["sessions"] = {
    { ["start"] = 100, ["xp"] = 5, ["key"] = "A-R" },
    { ["start"] = 300, ["xp"] = 7, ["key"] = "B-R" },
    { ["start"] = 400, ["xp"] = 0, ["key"] = "B-R", ["quests"] = {}, ["zones"] = { "Ironforge" } },
  },
  ["sessionNow"] = { ["A-R"] = { ["start"] = 500, ["xp"] = 1, ["key"] = "A-R",
    ["loot"] = { [3604] = { ["n"] = "Bandolier", ["c"] = 1 }, [2592] = { ["n"] = "Wool", ["q"] = 1, ["c"] = 2 } } } },
  ["characters"] = { ["A-R"] = { ["bags"] = { [3604] = { ["n"] = "Bandolier", ["q"] = 2, ["i"] = 133693 } } } },
}"#;
    let mut vars = crate::savedvars::parse(text)?;
    let list = collect_sessions(vec![vars["TuxForgeDB"].take()]);
    let starts: Vec<_> = list.iter().map(|s| s["start"].as_i64().unwrap()).collect();
    assert_eq!(starts, [500, 300, 100]);
    assert_eq!(list[0]["latest"], json!(true));
    assert!(list[1]["latest"].is_null());
    // Loot seen without details takes them from the bags; the rest stays.
    assert_eq!(list[0]["loot"]["3604"]["q"], json!(2));
    assert_eq!(list[0]["loot"]["3604"]["i"], json!(133693));
    assert_eq!(list[0]["loot"]["2592"]["q"], json!(1));
    Ok(())
}

/// The tooltips the addon read for the items characters carry, by item ID,
/// from every account.
pub fn items(base: &Path) -> Result<Value> {
    let mut out = serde_json::Map::new();
    for mut db in saved(base)? {
        if let Value::Object(items) = db["items"].take() {
            out.extend(items);
        }
    }
    Ok(Value::Object(out))
}

/// Lua errors the addon saw in game, from every account, the most recent
/// first: `{ message, stack, addon, version, count, first, last }`. The same
/// message from more than one account counts once, with both counts.
pub fn errors(base: &Path) -> Result<Value> {
    let mut by_message: BTreeMap<String, Value> = BTreeMap::new();
    for mut db in saved(base)? {
        let list = match db["errors"].take() {
            Value::Object(m) => m.into_iter().map(|(_, v)| v).collect(),
            Value::Array(a) => a,
            _ => vec![],
        };
        for e in list {
            let Some(message) = e["message"].as_str().map(str::to_string) else { continue };
            let count = e["count"].as_f64().unwrap_or(1.0);
            let (first, last) = (e["first"].as_f64().unwrap_or(0.0), e["last"].as_f64().unwrap_or(0.0));
            match by_message.get_mut(&message) {
                Some(have) => {
                    have["count"] = json!(have["count"].as_f64().unwrap_or(1.0) + count);
                    have["first"] = json!(have["first"].as_f64().unwrap_or(first).min(first));
                    if last > have["last"].as_f64().unwrap_or(0.0) {
                        have["last"] = json!(last);
                        have["version"] = e["version"].clone();
                    }
                }
                None => {
                    by_message.insert(message.clone(), json!({
                        "message": message,
                        "stack": e["stack"].as_str(),
                        "addon": e["addon"].as_str(),
                        "version": e["version"].as_str(),
                        "count": count,
                        "first": first,
                        "last": last,
                    }));
                }
            }
        }
    }
    let mut list: Vec<Value> = by_message.into_values().collect();
    list.sort_by(|a, b| b["last"].as_f64().unwrap_or(0.0).total_cmp(&a["last"].as_f64().unwrap_or(0.0)));
    Ok(json!(list))
}

#[test]
fn merges_errors_from_every_account() -> Result<()> {
    let t = tempfile::tempdir()?;
    let base = t.path().join("_forever_/Interface/AddOns");
    std::fs::create_dir_all(&base)?;
    for (account, count, last) in [("ONE", 2, 100), ("TWO", 3, 300)] {
        let vars = t.path().join(format!("_forever_/WTF/Account/{account}/SavedVariables"));
        std::fs::create_dir_all(&vars)?;
        std::fs::write(
            vars.join("TuxForge.lua"),
            format!(
                "TuxForgeDB = {{ [\"errors\"] = {{ {{ [\"message\"] = \"Interface/AddOns/Foo/a.lua:1: oops\", [\"addon\"] = \"Foo\", [\"count\"] = {count}, [\"first\"] = 50, [\"last\"] = {last}, [\"version\"] = \"v{account}\" }}, }}, }}\n"
            ),
        )?;
    }
    let list = errors(&base)?;
    assert_eq!(list.as_array().map(Vec::len), Some(1));
    assert_eq!(list[0]["count"], json!(5.0));
    assert_eq!(list[0]["last"], json!(300.0));
    assert_eq!(list[0]["version"], json!("vTWO"));
    assert_eq!(list[0]["addon"], json!("Foo"));
    Ok(())
}

#[test]
fn writes_and_removes_only_its_own_folder() -> Result<()> {
    let base = std::env::temp_dir().join(format!("ff-ingame-{}", std::process::id()));
    std::fs::create_dir_all(&base)?;
    let build = json!({
        "plans": [{"id": "abc1", "name": "Frost \"leveling\"\\", "className": "Mage", "points": [
            {"node": 105958, "spell": 12282, "icon": 132282, "max": 3, "name": "Improved Heroic Strike", "tree": "Arms"}
        ]}],
        "classes": {"8": {"1": "abc1"}},
        "characters": {"Jaina-Forever \"EU\"": {"1": "abc1", "2": "abc1"}},
    });
    write(&base, &build)?;
    let plan = std::fs::read_to_string(base.join(FOLDER).join("Build.lua"))?;
    assert!(plan.contains(r#"name = "Frost \"leveling\"\\","#), "{plan}");
    assert!(plan.contains("node = 105958"));
    assert!(plan.starts_with("TuxForgeBuilds = {\n  plans = {\n    [\"abc1\"] = {"), "{plan}");
    assert!(plan.contains(r#"[8] = { [1] = "abc1", }"#), "{plan}");
    assert!(plan.contains(r#"["Jaina-Forever \"EU\""] = { [1] = "abc1", [2] = "abc1", }"#), "{plan}");
    // Ids that could break out of the Lua string are refused.
    assert!(write(&base, &json!({"plans": [], "classes": {"8": {"1": "a\"b"}}})).is_err());
    assert!(installed(&base));
    // Old code is brought up to date; the plans stay.
    std::fs::write(base.join(FOLDER).join("TuxForge.lua"), "-- old")?;
    refresh(&base)?;
    assert_eq!(std::fs::read_to_string(base.join(FOLDER).join("TuxForge.lua"))?, CODE);
    // The window came with it, and the game is told to load it.
    assert_eq!(std::fs::read_to_string(base.join(FOLDER).join("UI.lua"))?, UI);
    for (name, data) in IMAGES {
        assert_eq!(std::fs::read(base.join(FOLDER).join(name))?, data);
    }
    assert!(std::fs::read_to_string(base.join(FOLDER).join("TuxForge.toc"))?.ends_with("Build.lua\nTuxForge.lua\nUI.lua\n"));
    assert!(std::fs::read_to_string(base.join(FOLDER).join("Build.lua"))?.contains("node = 105958"));
    remove(&base)?;
    // Not installed: nothing is written.
    refresh(&base)?;
    assert!(!base.join(FOLDER).exists());
    assert!(!base.join(FOLDER).exists());
    // A folder the user made is never touched.
    std::fs::create_dir(base.join(FOLDER))?;
    assert!(write(&base, &build).is_err());
    assert!(remove(&base).is_err());
    assert!(base.join(FOLDER).exists());
    std::fs::remove_dir_all(&base)?;
    Ok(())
}

#[test]
fn replaces_the_addon_under_earlier_names() -> Result<()> {
    let t = tempfile::tempdir()?;
    let base = t.path().join("Interface/AddOns");
    for (folder, marker, builds) in [
        ("ForeverForge", ".foreverforge-managed", "ForeverForgeBuilds = {\n  plans = { x = 1 },\n}\n"),
        ("ForeverAnvil", ".foreveranvil-managed", "ForeverAnvilBuilds = {\n  plans = { y = 2 },\n}\n"),
    ] {
        std::fs::create_dir_all(base.join(folder))?;
        std::fs::write(base.join(folder).join(marker), "")?;
        std::fs::write(base.join(folder).join("Build.lua"), builds)?;
    }
    refresh(&base)?;
    assert!(installed(&base));
    assert!(!base.join("ForeverForge").exists() && !base.join("ForeverAnvil").exists());
    // The newest earlier addon's builds are kept.
    let plans = std::fs::read_to_string(base.join(FOLDER).join("Build.lua"))?;
    assert_eq!(plans, "TuxForgeBuilds = {\n  plans = { y = 2 },\n}\n");
    // Folders of those names this app didn't write, such as the CurseForge
    // addons, stay, even when the addon is turned off.
    for folder in ["ForeverForge", "ForeverAnvil"] {
        std::fs::create_dir_all(base.join(folder))?;
        std::fs::write(base.join(folder).join(format!("{folder}.toc")), "")?;
    }
    refresh(&base)?;
    remove(&base)?;
    assert!(base.join("ForeverForge/ForeverForge.toc").exists());
    assert!(base.join("ForeverAnvil/ForeverAnvil.toc").exists());
    Ok(())
}

#[test]
fn reads_saved_data_from_earlier_names() -> Result<()> {
    let t = tempfile::tempdir()?;
    let base = t.path().join("_forever_/Interface/AddOns");
    std::fs::create_dir_all(&base)?;
    let vars = t.path().join("_forever_/WTF/Account/ONE/SavedVariables");
    std::fs::create_dir_all(&vars)?;
    std::fs::write(
        vars.join("ForeverForge.lua"),
        r#"ForeverForgeDB = {
  ["characters"] = { ["A-R"] = { ["level"] = 10, ["classID"] = 1, ["time"] = 5 },
    ["B-R"] = { ["level"] = 3, ["classID"] = 2, ["time"] = 4 }, ["junk"] = { ["x"] = 1 } },
  ["sessions"] = { { ["start"] = 100, ["xp"] = 5 } },
  ["sessionNow"] = { ["A-R"] = { ["start"] = 200, ["xp"] = 1 } },
  ["items"] = { [1] = { ["lines"] = { "oldest" } }, [2] = { ["lines"] = { "kept" } }, [3] = "not ours" },
}"#,
    )?;
    std::fs::write(
        vars.join("ForeverAnvil.lua"),
        r#"ForeverAnvilDB = {
  ["characters"] = { ["A-R"] = { ["level"] = 11, ["classID"] = 1, ["time"] = 7 } },
  ["sessionNow"] = { ["A-R"] = { ["start"] = 250, ["xp"] = 3 } },
  ["items"] = { [1] = { ["lines"] = { "older" } } },
}"#,
    )?;
    std::fs::write(
        vars.join("TuxForge.lua"),
        r#"TuxForgeDB = {
  ["characters"] = { ["A-R"] = { ["level"] = 12, ["classID"] = 1, ["time"] = 9 } },
  ["sessionNow"] = { ["A-R"] = { ["start"] = 300, ["xp"] = 2 } },
  ["items"] = { [1] = { ["lines"] = { "new" } } },
}"#,
    )?;
    let chars = characters(&base)?;
    let levels: Vec<_> = chars.as_array().unwrap().iter().map(|c| (c["key"].clone(), c["level"].clone())).collect();
    assert_eq!(levels, [(json!("A-R"), json!(12)), (json!("B-R"), json!(3))]);
    let list = sessions(&base)?;
    let starts: Vec<_> = list.as_array().unwrap().iter().map(|s| (s["start"].clone(), s["latest"].clone())).collect();
    assert_eq!(
        starts,
        [(json!(300), json!(true)), (json!(250), Value::Null), (json!(200), Value::Null), (json!(100), Value::Null)]
    );
    assert_eq!(items(&base)?, json!({"1": {"lines": {"1": "new"}}, "2": {"lines": {"1": "kept"}}}));
    Ok(())
}
