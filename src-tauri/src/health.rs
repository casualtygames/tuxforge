//! Addon health: problems that keep WoW from loading what is installed,
//! found by reading only. Missing dependencies and out-of-date TOCs are
//! shown on the addon list itself; this adds what the list can't see:
//!
//! - folders WoW skips because no TOC matches the folder name, such as a
//!   download unpacked one level too deep (`Foo-main/Foo/Foo.toc`) or
//!   under the wrong name (`Foo-main/Foo.toc`);
//! - addons turned off on every character, from WTF's AddOns.txt files;
//! - out-of-date addons while "Load out of date AddOns" is off.
//!
//! The first kind can be fixed: `fix` moves the folders into place, keeping
//! anything left over in a backup.
use super::*;
use std::{ffi::CString, os::unix::ffi::OsStrExt};

/// Whether `dir` holds a TOC WoW would load for a folder called `name`:
/// `name.toc`, or `name` followed by `_` or `-` and a flavor. Case is
/// ignored, as under Proton.
fn loadable(dir: &Path, name: &str) -> bool {
    let name = name.to_lowercase();
    dir.read_dir().into_iter().flatten().flatten().any(|e| {
        let file = e.file_name().to_string_lossy().to_lowercase();
        let Some(stem) = file.strip_suffix(".toc") else { return false };
        stem.strip_prefix(&name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['_', '-']))
            && e.path().symlink_metadata().is_ok_and(|m| m.is_file())
    })
}
/// The addon names TOCs directly in `dir` declare, flavor suffixes removed.
fn toc_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = dir
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().symlink_metadata().is_ok_and(|m| m.is_file()))
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let stem = file.strip_suffix(".toc").or_else(|| file.strip_suffix(".TOC"))?;
            let lower = stem.to_lowercase();
            let cut = ["_mainline", "_forever", "-forever", "_camelot", "-camelot", "_vanilla", "_classic", "_cata", "_wrath", "_tbc", "_mists", "-classic", "-mainline"]
                .iter()
                .find_map(|s| lower.strip_suffix(s).map(|r| r.len()))
                .unwrap_or(stem.len());
            Some(stem[..cut].to_string())
        })
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by_key(|n| n.to_lowercase());
    names
}
fn exists_any_case(base: &Path, name: &str) -> bool {
    let name = name.to_lowercase();
    base.read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().to_lowercase() == name)
}
/// Problems with one folder WoW won't load, and how to fix them.
fn folder_problem(base: &Path, folder: &str) -> Option<Value> {
    let dir = base.join(folder);
    if loadable(&dir, folder) {
        return None;
    }
    // A TOC under another name: the folder needs that name.
    let names = toc_names(&dir);
    if let [target] = names.as_slice() {
        let fixable = safe(target) && !exists_any_case(base, target);
        return Some(json!({"kind": "misnamed", "folder": folder, "target": target, "fixable": fixable}));
    }
    // Addons one level down: they need to move up.
    let mut inner: Vec<String> = dir
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().symlink_metadata().is_ok_and(|m| m.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| safe(n) && loadable(&dir.join(n), n))
        .collect();
    inner.sort();
    if !inner.is_empty() && names.is_empty() {
        let fixable = inner.iter().all(|n| !exists_any_case(base, n) || n.eq_ignore_ascii_case(folder));
        return Some(json!({"kind": "nested", "folder": folder, "inner": inner, "fixable": fixable}));
    }
    Some(json!({"kind": "broken", "folder": folder}))
}
/// Every AddOns.txt in WTF: one per character, `Name: enabled|disabled`.
fn addon_states(base: &Path) -> Vec<BTreeMap<String, bool>> {
    let Some(flavor) = base.parent().and_then(Path::parent) else { return vec![] };
    let dirs = |p: &Path| -> Vec<PathBuf> {
        p.read_dir()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| directory(p))
            .collect()
    };
    let mut out = vec![];
    for account in dirs(&flavor.join("WTF/Account")) {
        for realm in dirs(&account) {
            for character in dirs(&realm) {
                let file = character.join("AddOns.txt");
                if !file.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() < 1 << 20) {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&file) else { continue };
                out.push(
                    text.lines()
                        .filter_map(|l| {
                            let (name, state) = l.rsplit_once(':')?;
                            Some((name.trim().to_lowercase(), state.trim() == "enabled"))
                        })
                        .collect(),
                );
            }
        }
    }
    out
}
/// Whether WoW loads out-of-date addons: "Load out of date AddOns" sets the
/// checkAddonVersion setting to 0. It is on (1) unless set.
fn loads_out_of_date(base: &Path) -> bool {
    let Some(flavor) = base.parent().and_then(Path::parent) else { return false };
    let mut files = vec![flavor.join("WTF/Config.wtf")];
    for account in flavor.join("WTF/Account").read_dir().into_iter().flatten().flatten() {
        files.push(account.path().join("config-cache.wtf"));
    }
    files.iter().any(|f| {
        fs::read_to_string(f).is_ok_and(|t| {
            t.lines().any(|l| {
                let l = l.trim();
                l.strip_prefix("SET checkAddonVersion ")
                    .is_some_and(|v| v.trim().trim_matches('"') == "0")
            })
        })
    })
}
pub fn check(base: &Path, addons: &[Addon]) -> Value {
    let mut problems = vec![];
    let mut folders: Vec<String> = base
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().symlink_metadata().is_ok_and(|m| m.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    folders.sort();
    for f in &folders {
        problems.extend(folder_problem(base, f));
    }
    let states = addon_states(base);
    if !states.is_empty() {
        let off: Vec<&str> = addons
            .iter()
            .filter(|a| {
                let key = a.name.to_lowercase();
                states.iter().all(|s| s.get(&key) == Some(&false))
            })
            .map(|a| a.name.as_str())
            .collect();
        if !off.is_empty() {
            problems.push(json!({"kind": "disabled", "addons": off, "characters": states.len()}));
        }
    }
    let old: Vec<&str> = addons
        .iter()
        .filter(|a| a.outdated)
        .map(|a| a.name.as_str())
        .collect();
    if !old.is_empty() && !loads_out_of_date(base) {
        problems.push(json!({"kind": "outOfDateOff", "addons": old}));
    }
    json!(problems)
}
/// Renames `from` to `to`, failing rather than replacing anything.
fn rename_new(from: &Path, to: &Path) -> Result<()> {
    let a = CString::new(from.as_os_str().as_bytes())?;
    let b = CString::new(to.as_os_str().as_bytes())?;
    if unsafe { libc::renameat2(libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_NOREPLACE) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
/// Fixes a misnamed or nested folder. A misnamed folder is renamed. For a
/// nested one, the whole folder moves into a backup and the addons inside
/// move up into AddOns, so whatever else it held stays in the backup.
pub fn fix(base: &Path, folder: &str) -> Result<()> {
    ensure!(safe(folder) && directory(&base.join(folder)), "No such folder");
    let _lock = acquire(base)?;
    let problem = folder_problem(base, folder).context("WoW already loads this folder")?;
    ensure!(problem["fixable"] == true, "An addon folder with that name is already installed");
    match problem["kind"].as_str() {
        Some("misnamed") => {
            let target = problem["target"].as_str().context("No name")?;
            rename_new(&base.join(folder), &base.join(target))
        }
        Some("nested") => {
            let inner: Vec<String> = serde_json::from_value(problem["inner"].clone())?;
            let backup = new_backup(base)?;
            move_new(&backup, base, folder)?;
            let held = backup.join(folder);
            for (i, n) in inner.iter().enumerate() {
                if let Err(error) = move_new(base, &held, n) {
                    for prior in inner[..i].iter().rev() {
                        move_new(&held, base, prior).context("Recovery incomplete. Inspect backup directory")?;
                    }
                    move_new(base, &backup, folder).context("Recovery incomplete. Inspect backup directory")?;
                    fs::remove_dir(&backup).ok();
                    return Err(error);
                }
            }
            Ok(())
        }
        _ => Err(anyhow!("This folder can't be fixed automatically")),
    }
}

#[test]
fn finds_and_fixes_folder_problems() -> Result<()> {
    let root = tempfile::tempdir()?;
    let base = root.path().join("_forever_/Interface/AddOns");
    fs::create_dir_all(&base)?;
    let toc = |p: PathBuf| -> Result<()> {
        fs::create_dir_all(p.parent().unwrap())?;
        Ok(fs::write(p, "## Interface: 16001\n")?)
    };
    toc(base.join("Good/Good_Forever.toc"))?;
    toc(base.join("Pack-main/PackCore/PackCore.toc"))?;
    toc(base.join("Pack-main/PackGUI/PackGUI.toc"))?;
    fs::write(base.join("Pack-main/README.md"), "hi")?;
    toc(base.join("Thing-master/Thing.toc"))?;
    fs::create_dir_all(base.join("Junk"))?;
    let found = check(&base, &[]);
    let kinds: Vec<(String, String)> = found
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["folder"].as_str().unwrap().to_string(), p["kind"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(
        kinds,
        [("Junk", "broken"), ("Pack-main", "nested"), ("Thing-master", "misnamed")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    fix(&base, "Pack-main")?;
    fix(&base, "Thing-master")?;
    assert!(loadable(&base.join("PackCore"), "PackCore") && loadable(&base.join("PackGUI"), "PackGUI"));
    assert!(loadable(&base.join("Thing"), "Thing"));
    assert!(!base.join("Pack-main").exists() && !base.join("Thing-master").exists());
    // The leftovers are kept in a backup.
    let kept = history(&base).read_dir()?.flatten().any(|e| e.path().join("Pack-main/README.md").is_file());
    assert!(kept);
    assert!(fix(&base, "Good").is_err());
    // Turned off on every character, and out-of-date addons not loading.
    let chars = root.path().join("_forever_/WTF/Account/1#1/91");
    fs::create_dir_all(chars.join("A-Realm"))?;
    fs::create_dir_all(chars.join("B-Realm"))?;
    fs::write(chars.join("A-Realm/AddOns.txt"), "Good: disabled\nThing: enabled\n")?;
    fs::write(chars.join("B-Realm/AddOns.txt"), "Good: disabled\nThing: disabled\n")?;
    let good = Addon { name: "Good".into(), toc: "Good_Forever.toc".into(), outdated: true, ..Default::default() };
    let thing = Addon { name: "Thing".into(), toc: "Thing.toc".into(), ..Default::default() };
    let found = check(&base, &[good.clone(), thing.clone()]);
    let list = found.as_array().unwrap();
    assert!(list.iter().any(|p| p["kind"] == "disabled" && p["addons"] == json!(["Good"]) && p["characters"] == 2));
    assert!(list.iter().any(|p| p["kind"] == "outOfDateOff" && p["addons"] == json!(["Good"])));
    fs::write(root.path().join("_forever_/WTF/Config.wtf"), "SET checkAddonVersion \"0\"\n")?;
    let found = check(&base, &[good, thing]);
    assert!(!found.as_array().unwrap().iter().any(|p| p["kind"] == "outOfDateOff"));
    Ok(())
}
