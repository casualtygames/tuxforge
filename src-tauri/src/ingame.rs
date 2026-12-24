//! The ForeverForge in-game addon: shows the build chosen in the app and
//! what to take next. The app writes it to the AddOns folder when turned
//! on, rewrites its plan when the chosen build changes, and removes it when
//! turned off. It only ever touches a folder it made itself.
use super::*;

pub const FOLDER: &str = "ForeverForge";
/// Marks the folder as ours, so a user's own folder of that name is never
/// overwritten or removed.
pub const MARKER: &str = ".foreverforge-managed";
const CODE: &str = include_str!("../addon/ForeverForge.lua");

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

/// The plans as Lua: `ForeverForgeBuilds = { [classID] = { name, className, points } }`,
/// one chosen build per class.
fn plans(builds: &Value) -> Result<String> {
    let builds = builds.as_array().context("Missing builds")?;
    ensure!(builds.len() <= 20, "Too many builds");
    let mut out = String::from("ForeverForgeBuilds = {\n");
    for b in builds {
        out.push_str(&plan(b)?);
    }
    out.push_str("}\n");
    Ok(out)
}

fn plan(build: &Value) -> Result<String> {
    let points = build["points"].as_array().context("Missing points")?;
    ensure!(points.len() <= 60, "Too many points");
    let mut out = format!(
        "  [{}] = {{\n    name = {},\n    className = {},\n    points = {{\n",
        build["class"].as_u64().context("Missing class")?,
        lua(&text(&build["name"], 80)?),
        lua(&text(&build["className"], 40)?),
    );
    for p in points {
        out.push_str(&format!(
            "      {{ node = {}, spell = {}, icon = {}, max = {}, name = {}, tree = {} }},\n",
            p["node"].as_u64().context("Missing talent")?,
            p["spell"].as_u64().unwrap_or(0),
            p["icon"].as_u64().unwrap_or(134400),
            p["max"].as_u64().context("Missing ranks")?.min(9),
            lua(&text(&p["name"], 80)?),
            lua(&text(&p["tree"], 40)?),
        ));
    }
    out.push_str("    },\n  },\n");
    Ok(out)
}

fn write_file(path: &Path, data: &str) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Installs or updates the addon with `args.builds`: the chosen build of
/// each class.
pub fn write(base: &Path, args: &Value) -> Result<Value> {
    let dir = base.join(FOLDER);
    if dir.exists() {
        ensure!(
            managed(&dir),
            "An addon folder named {FOLDER} that ForeverForge didn't make is already there. Rename or remove it first"
        );
    } else {
        std::fs::create_dir(&dir)?;
        std::fs::write(dir.join(MARKER), "Written by the ForeverForge app. Turn it off on the Talents page.\n")?;
    }
    let toc = format!(
        "## Interface: {}\n## Title: ForeverForge\n## Notes: Follow your ForeverForge talent build in game. /ff to show or hide.\n## Author: ForeverForge\n## Version: {}\n## SavedVariables: ForeverForgeDB\n\nBuild.lua\nForeverForge.lua\n",
        game::current().interface(),
        selfupdate::current()
    );
    write_file(&dir.join("ForeverForge.toc"), &toc)?;
    write_file(&dir.join("ForeverForge.lua"), CODE)?;
    write_file(&dir.join("Build.lua"), &plans(&args["builds"])?)?;
    Ok(Value::Null)
}

/// Removes the addon, if it's the one this app wrote.
pub fn remove(base: &Path) -> Result<Value> {
    let dir = base.join(FOLDER);
    if dir.exists() {
        ensure!(managed(&dir), "The {FOLDER} addon folder wasn't made by ForeverForge, so it was left alone");
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(Value::Null)
}

/// Whether the addon is installed.
pub fn installed(base: &Path) -> bool {
    managed(&base.join(FOLDER))
}

#[test]
fn writes_and_removes_only_its_own_folder() -> Result<()> {
    let base = std::env::temp_dir().join(format!("ff-ingame-{}", std::process::id()));
    std::fs::create_dir_all(&base)?;
    let build = json!({"builds": [{"name": "Frost \"leveling\"\\", "class": 8, "className": "Mage", "points": [
        {"node": 105958, "spell": 12282, "icon": 132282, "max": 3, "name": "Improved Heroic Strike", "tree": "Arms"}
    ]}]});
    write(&base, &build)?;
    let plan = std::fs::read_to_string(base.join(FOLDER).join("Build.lua"))?;
    assert!(plan.contains(r#"name = "Frost \"leveling\"\\","#), "{plan}");
    assert!(plan.contains("node = 105958"));
    assert!(plan.starts_with("ForeverForgeBuilds = {\n  [8] = {"), "{plan}");
    assert!(installed(&base));
    remove(&base)?;
    assert!(!base.join(FOLDER).exists());
    // A folder the user made is never touched.
    std::fs::create_dir(base.join(FOLDER))?;
    assert!(write(&base, &build).is_err());
    assert!(remove(&base).is_err());
    assert!(base.join(FOLDER).exists());
    std::fs::remove_dir_all(&base)?;
    Ok(())
}
