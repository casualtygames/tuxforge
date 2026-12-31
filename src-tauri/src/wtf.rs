//! Backups of WoW's saved settings: the `_forever_/WTF` folder (UI layouts,
//! keybindings, SavedVariables). They are ZIP files in
//! Interface/.tuxforge/settings/<milliseconds>.zip, separate from addon
//! backups. WoW writes WTF on /reload and logout, so restoring needs the game
//! fully closed.
use super::*;
use std::io::Cursor;

const MAX_TOTAL: u64 = 2 << 30;
const MAX_FILE: u64 = 512 << 20;
const MAX_ENTRIES: usize = 200_000;

/// `_forever_/WTF`, from `_forever_/Interface/AddOns`.
fn wtf(base: &Path) -> Result<PathBuf> {
    Ok(base
        .parent()
        .and_then(Path::parent)
        .context("Unexpected AddOns location")?
        .join("WTF"))
}
fn folder(base: &Path) -> PathBuf {
    history(base).join("settings")
}
fn now() -> Result<String> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis()
        .to_string())
}
fn zip_path(base: &Path, id: &str) -> Result<PathBuf> {
    ensure!(
        !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()),
        "Invalid settings backup"
    );
    let p = folder(base).join(format!("{id}.zip"));
    ensure!(
        p.symlink_metadata().is_ok_and(|m| m.is_file()),
        "Settings backup missing"
    );
    Ok(p)
}

/// Adds the files under `dir` to the archive, as paths relative to WTF.
/// Symlinks and special files are left out.
fn add(
    zip: &mut zip::ZipWriter<fs::File>,
    dir: &Path,
    rel: &str,
    total: &mut u64,
    count: &mut usize,
) -> Result<()> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    let mut entries: Vec<_> = dir.read_dir()?.collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e
            .file_name()
            .into_string()
            .map_err(|n| anyhow!("Unsupported file name {}", n.to_string_lossy()))?;
        let path = format!("{rel}{name}");
        let meta = e.path().symlink_metadata()?;
        *count += 1;
        ensure!(*count <= MAX_ENTRIES, "WTF has too many files to back up");
        if meta.is_dir() {
            zip.add_directory(format!("{path}/"), options)?;
            add(zip, &e.path(), &format!("{path}/"), total, count)?;
        } else if meta.is_file() {
            *total += meta.len();
            ensure!(*total <= MAX_TOTAL, "WTF is too large to back up");
            zip.start_file(path, options)?;
            std::io::copy(&mut fs::File::open(e.path())?, zip)?;
        }
    }
    Ok(())
}
/// Zips WTF into a new settings backup. The caller holds the lock.
fn create_locked(base: &Path) -> Result<String> {
    let source = wtf(base)?;
    ensure!(directory(&source), "No WTF folder to back up yet");
    let dir = folder(base);
    fs::create_dir_all(&dir)?;
    let id = now()?;
    let tmp = tempfile::Builder::new()
        .prefix(".settings")
        .tempfile_in(&dir)?;
    let mut zip = zip::ZipWriter::new(tmp.reopen()?);
    add(&mut zip, &source, "", &mut 0, &mut 0)?;
    zip.finish()?.sync_all()?;
    tmp.persist_noclobber(dir.join(format!("{id}.zip")))?;
    Ok(id)
}
pub fn create(base: &Path) -> Result<String> {
    let _lock = acquire(base)?;
    create_locked(base)
}
/// The ids of the backups made automatically, listed in settings/.auto.
fn autos(base: &Path) -> Vec<String> {
    fs::read_to_string(folder(base).join(".auto"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()))
        .map(String::from)
        .collect()
}
/// Makes an automatic settings backup when the newest backup, automatic or
/// not, is at least `days` old, then deletes automatic ones beyond the
/// newest `keep`. Backups made by hand are never deleted here. Returns the
/// new backup's id, if one was made.
pub fn auto(base: &Path, days: u64, keep: usize) -> Result<Option<String>> {
    ensure!(days > 0 && keep > 0, "Invalid automatic backup settings");
    if !directory(&wtf(base)?) {
        return Ok(None);
    }
    let _lock = acquire(base)?;
    let now: u128 = now()?.parse()?;
    let newest = list(base)?.first().and_then(|v| v["id"].as_str()?.parse::<u128>().ok());
    if newest.is_some_and(|t| now.saturating_sub(t) < days as u128 * 86_400_000) {
        return Ok(None);
    }
    let id = create_locked(base)?;
    let mut ids = autos(base);
    ids.push(id.clone());
    // Newest first; only ones still there count.
    ids.sort_by_key(|i| std::cmp::Reverse(i.parse::<u128>().unwrap_or(0)));
    ids.dedup();
    ids.retain(|i| folder(base).join(format!("{i}.zip")).is_file());
    for old in ids.split_off(keep.min(ids.len())) {
        fs::remove_file(zip_path(base, &old)?)?;
    }
    let tmp = tempfile::NamedTempFile::new_in(folder(base))?;
    fs::write(tmp.path(), ids.join("\n") + "\n")?;
    tmp.persist(folder(base).join(".auto"))?;
    Ok(Some(id))
}
pub fn list(base: &Path) -> Result<Vec<Value>> {
    let dir = folder(base);
    let auto = autos(base);
    let mut out = vec![];
    if directory(&dir) {
        for e in dir.read_dir()? {
            let e = e?;
            let name = e.file_name().to_string_lossy().to_string();
            let Some(id) = name.strip_suffix(".zip") else { continue };
            let meta = e.path().symlink_metadata()?;
            if meta.is_file() && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                out.push(json!({"id": id, "size": meta.len(), "auto": auto.iter().any(|a| a == id)}));
            }
        }
    }
    out.sort_by_key(|v| std::cmp::Reverse(v["id"].as_str().unwrap_or("").parse::<u128>().unwrap_or(0)));
    Ok(out)
}
pub fn delete(base: &Path, id: &str) -> Result<()> {
    let _lock = acquire(base)?;
    fs::remove_file(zip_path(base, id)?)?;
    Ok(())
}
/// Removes settings backups older than `cutoff`, always keeping the newest.
/// The caller holds the lock.
pub fn prune_locked(base: &Path, cutoff: u128) -> Result<usize> {
    let all = list(base)?;
    let mut removed = 0;
    for v in all.iter().skip(1) {
        let id = v["id"].as_str().unwrap_or("");
        if id.parse::<u128>().is_ok_and(|t| t < cutoff) {
            fs::remove_file(zip_path(base, id)?)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// A safe relative path inside WTF. Unicode is allowed (realm and character
/// names), but not absolute paths, `..`, backslashes or empty parts.
fn safe_entry(name: &str) -> bool {
    let name = name.strip_suffix('/').unwrap_or(name);
    !name.is_empty()
        && name.len() < 1024
        && !name.starts_with('/')
        && !name.contains(['\\', '\0'])
        && name.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}
fn extract(bytes: &[u8], dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    ensure!(zip.len() <= MAX_ENTRIES, "Too many entries in settings backup");
    let mut remaining = MAX_TOTAL;
    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        let name = file.name().to_string();
        ensure!(safe_entry(&name), "Unsafe entry in settings backup: {name}");
        let mode = file.unix_mode().unwrap_or(0) & 0o170000;
        ensure!(
            mode == 0 || mode == 0o040000 || mode == 0o100000,
            "Special file in settings backup"
        );
        let target = dest.join(name.trim_end_matches('/'));
        if file.is_dir() {
            fs::create_dir_all(target)?;
            continue;
        }
        let size = file.size();
        ensure!(size <= MAX_FILE && size <= remaining, "Settings backup too large");
        remaining -= size;
        fs::create_dir_all(target.parent().context("Bad path")?)?;
        let mut out = fs::File::create_new(target)?;
        ensure!(
            std::io::copy(&mut file.take(size + 1), &mut out)? == size,
            "Damaged settings backup"
        );
    }
    Ok(())
}
/// Replaces WTF with a backup's contents. The current WTF is backed up
/// first, so a restore can itself be undone. Returns that backup's ID.
pub fn restore(base: &Path, id: &str) -> Result<Option<String>> {
    let _lock = acquire(base)?;
    let bytes = fs::read(zip_path(base, id)?)?;
    let live = wtf(base)?;
    let safety = if directory(&live) {
        Some(create_locked(base)?)
    } else {
        None
    };
    let parent = live.parent().context("Unexpected WTF location")?;
    let staging = parent.join(format!(".WTF-restore-{}", now()?));
    fs::create_dir(&staging)?;
    if let Err(e) = extract(&bytes, &staging) {
        fs::remove_dir_all(&staging).ok();
        return Err(e);
    }
    if directory(&live) {
        // Atomic swap; the old WTF lands in staging and is already backed up.
        exchange(&live, &staging)?;
        fs::remove_dir_all(&staging)?;
    } else {
        fs::rename(&staging, &live)?;
    }
    Ok(safety)
}

#[test]
fn back_up_and_restore() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let flavor = tmp.path().join("_forever_");
    let base = flavor.join("Interface/AddOns");
    fs::create_dir_all(&base)?;
    let account = flavor.join("WTF/Account/ME/Ráegon/Élise/SavedVariables");
    fs::create_dir_all(&account)?;
    fs::write(account.join("Details.lua"), "v1")?;
    fs::write(flavor.join("WTF/Config.wtf"), "SET a 1")?;
    let outside = tmp.path().join("outside");
    fs::write(&outside, "secret")?;
    std::os::unix::fs::symlink(&outside, flavor.join("WTF/link"))?;
    let first = create(&base)?;
    // Change settings, then restore the first backup.
    fs::write(account.join("Details.lua"), "v2")?;
    fs::write(flavor.join("WTF/new.txt"), "x")?;
    let safety = restore(&base, &first)?.expect("current WTF backed up first");
    assert_eq!(fs::read_to_string(account.join("Details.lua"))?, "v1");
    assert!(!flavor.join("WTF/new.txt").exists());
    // The symlink was never archived.
    assert!(!flavor.join("WTF/link").exists());
    // Undo the restore from the automatic backup.
    restore(&base, &safety)?;
    assert_eq!(fs::read_to_string(account.join("Details.lua"))?, "v2");
    assert!(list(&base)?.len() >= 2);
    assert!(restore(&base, "../x").is_err() && delete(&base, "1").is_err());
    // No staging folders are left behind.
    assert!(!fs::read_dir(&flavor)?.flatten().any(|e| e.file_name().to_string_lossy().starts_with(".WTF-restore")));
    Ok(())
}
#[test]
fn rejects_unsafe_entries() {
    for bad in ["/etc/x", "../x", "a/../b", "a\\b", "", "a//b"] {
        assert!(!safe_entry(bad), "{bad}");
    }
    assert!(safe_entry("Account/ME/Ráegon/SavedVariables/x.lua"));
    assert!(safe_entry("Account/"));
}
#[test]
fn prune_keeps_newest() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("_forever_/Interface/AddOns");
    fs::create_dir_all(&base)?;
    let dir = folder(&base);
    fs::create_dir_all(&dir)?;
    for id in ["1000", "2000"] {
        fs::write(dir.join(format!("{id}.zip")), "")?;
    }
    // Both are older than the cutoff, but the newest stays.
    assert_eq!(prune_locked(&base, 5000)?, 1);
    assert_eq!(list(&base)?, vec![json!({"id":"2000","size":0,"auto":false})]);
    Ok(())
}

#[test]
fn automatic_backups_keep_the_newest() -> Result<()> {
    let t = tempfile::tempdir()?;
    let base = t.path().join("_forever_/Interface/AddOns");
    fs::create_dir_all(&base)?;
    fs::create_dir_all(t.path().join("_forever_/WTF"))?;
    fs::write(t.path().join("_forever_/WTF/Config.wtf"), "SET a 1")?;
    let manual = create(&base)?;
    // A backup was just made: nothing new yet.
    assert_eq!(auto(&base, 1, 2)?, None);
    // Make the existing backups look old, as automatic ones are by age.
    let dir = folder(&base);
    let aged = |id: &str, days: u128| -> Result<String> {
        let old = (id.parse::<u128>()? - days * 86_400_000).to_string();
        fs::rename(dir.join(format!("{id}.zip")), dir.join(format!("{old}.zip")))?;
        Ok(old)
    };
    let manual = aged(&manual, 30)?;
    let mut made = vec![];
    for n in 0..3u128 {
        let id = auto(&base, 1, 2)?.expect("a backup is due");
        // Rename it into the past and record that in .auto.
        let old = aged(&id, 10 - n)?;
        let listed = fs::read_to_string(dir.join(".auto"))?.replace(&id, &old);
        fs::write(dir.join(".auto"), listed)?;
        made.push(old);
    }
    let ids: Vec<_> = list(&base)?.iter().map(|v| (v["id"].as_str().unwrap().to_string(), v["auto"] == true)).collect();
    // The two newest automatic ones and the manual one remain.
    assert_eq!(ids, [(made[2].clone(), true), (made[1].clone(), true), (manual, false)]);
    Ok(())
}
