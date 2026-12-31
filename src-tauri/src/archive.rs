use super::*;
use std::{ffi::CString, io::Cursor, os::unix::ffi::OsStrExt};
pub const MAX: u64 = 128 << 20;
pub fn extract(bytes: &[u8], dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    ensure!(zip.len() <= 25000, "Too many entries");
    let mut remaining = 512 << 20;
    let mut seen = std::collections::HashSet::new();
    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        let raw = file.name().strip_suffix('/').unwrap_or(file.name());
        ensure!(
            raw.len() < 1024
                && raw.split('/').count() < 40
                && raw.split('/').all(safe)
                && seen.insert(raw.to_ascii_lowercase()),
            "Unsafe or duplicate ZIP entry"
        );
        ensure!(
            file.is_dir() || raw.contains('/'),
            "Unexpected top-level file {raw}"
        );
        let mode = file.unix_mode().unwrap_or(0) & 0o170000;
        ensure!(
            mode == 0 || mode == if file.is_dir() { 0o040000 } else { 0o100000 },
            "Special file rejected"
        );
        let target = dest.join(raw);
        if file.is_dir() {
            fs::create_dir_all(target)?;
            continue;
        }
        let size = file.size();
        ensure!(
            size <= remaining && size <= 64 << 20,
            "Expanded size exceeded"
        );
        remaining -= size;
        fs::create_dir_all(target.parent().unwrap())?;
        let mut out = fs::File::create_new(target)?;
        ensure!(
            std::io::copy(&mut file.take(size + 1), &mut out)? == size,
            "Invalid entry length"
        );
    }
    Ok(())
}
#[cfg(test)]
pub fn unpack(bytes: &[u8], dest: &Path, owner: &str) -> Result<()> {
    extract(bytes, dest)?;
    ensure!(inspect(dest, owner)?.compatible, "Missing primary addon");
    Ok(())
}
pub fn history(base: &Path) -> PathBuf {
    let interface = base.parent().unwrap();
    let h = interface.join(".tuxforge");
    // Backups made under the app's earlier names.
    for old in legacy::OLD_HISTORIES {
        legacy::adopt(&interface.join(old), &h);
    }
    h
}
/// Total bytes of the files under `p`. Symlinks are counted as links, never
/// followed, so a link out of the backup can't inflate or escape the count.
pub fn size(p: &Path) -> u64 {
    let Ok(meta) = p.symlink_metadata() else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    p.read_dir()
        .map(|entries| entries.flatten().map(|e| size(&e.path())).sum())
        .unwrap_or(0)
}
/// The folder of one backup, after checking the ID names a direct child.
pub fn backup_dir(base: &Path, id: &str) -> Result<PathBuf> {
    ensure!(
        !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()),
        "Invalid backup"
    );
    let dir = history(base).join(id);
    ensure!(directory(&dir), "Backup missing");
    Ok(dir)
}
/// Permanently removes one backup. Holds the same lock as updates and
/// restores, so it can't race one that is using this backup.
pub fn delete_backup(base: &Path, id: &str) -> Result<()> {
    let _lock = acquire(base)?;
    let dir = backup_dir(base, id)?;
    // remove_dir_all removes symlinks themselves without following them.
    fs::remove_dir_all(dir)?;
    Ok(())
}
/// Permanently removes backups created more than `days` days before `now_ms`.
/// Backup folders are named by their creation time in milliseconds; names
/// that aren't, and any dated in the future, are left alone.
pub fn prune_backups(base: &Path, days: u64, now_ms: u128) -> Result<usize> {
    ensure!((1..=3650).contains(&days), "Invalid backup age");
    let h = history(base);
    if !directory(&h) {
        return Ok(0);
    }
    let _lock = acquire(base)?;
    let cutoff = now_ms.saturating_sub(days as u128 * 86_400_000);
    let mut removed = 0;
    for entry in h.read_dir()? {
        let e = entry?;
        let name = e.file_name().to_string_lossy().to_string();
        let old = name.bytes().all(|b| b.is_ascii_digit())
            && name.parse::<u128>().is_ok_and(|t| t < cutoff);
        if old && directory(&e.path()) {
            fs::remove_dir_all(e.path())?;
            removed += 1;
        }
    }
    // Saved-settings backups follow the same age, keeping the newest.
    removed += wtf::prune_locked(base, cutoff)?;
    Ok(removed)
}
/// Moves stage/name to base/name, failing rather than replacing anything.
pub fn move_new(base: &Path, stage: &Path, name: &str) -> Result<()> {
    let from = CString::new(stage.join(name).as_os_str().as_bytes())?;
    let to = CString::new(base.join(name).as_os_str().as_bytes())?;
    // Atomic even if a different process creates the target during review.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
/// Folders an installed addon occupies: every member of a managed bundle,
/// otherwise just its own folder.
pub fn addon_folders(base: &Path, name: &str) -> Result<Vec<String>> {
    let a = inspect(base, name)?;
    let Some(b) = &a.bundle else {
        return Ok(vec![name.to_string()]);
    };
    ensure!(b.owner == a.name, "Uninstall {} instead", b.owner);
    for member in &b.folders {
        ensure!(
            inspect(base, member)?.bundle.as_ref() == Some(b),
            "Incomplete bundle at {member}"
        );
    }
    Ok(b.folders.clone())
}
pub fn new_backup(base: &Path) -> Result<PathBuf> {
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis()
        .to_string();
    let backup = history(base).join(id);
    fs::create_dir(&backup).context("Backup exists")?;
    Ok(backup)
}
/// Moves every `names` folder from `from` to `to`, or none: on failure the
/// folders already moved are put back.
fn move_all(from: &Path, to: &Path, names: &[String]) -> Result<()> {
    for (i, n) in names.iter().enumerate() {
        if let Err(error) = move_new(to, from, n) {
            for prior in names[..i].iter().rev() {
                move_new(from, to, prior).context("Recovery incomplete. Inspect backup directory")?
            }
            return Err(error);
        }
    }
    Ok(())
}
/// Moves an addon (a whole bundle for managed bundles) into a new backup,
/// from which it can be reinstalled.
pub fn uninstall(base: &Path, name: &str) -> Result<()> {
    let _lock = acquire(base)?;
    let names = addon_folders(base, name)?;
    let backup = new_backup(base)?;
    if let Err(error) = move_all(base, &backup, &names) {
        fs::remove_dir(&backup).ok();
        return Err(error);
    }
    Ok(())
}
/// Folder names inside a backup.
fn backup_contents(dir: &Path) -> Result<Vec<String>> {
    let mut names = vec![];
    for e in dir.read_dir()? {
        let n = e?.file_name().to_string_lossy().to_string();
        ensure!(safe(&n) && directory(&dir.join(&n)), "Unexpected entry {n} in backup");
        names.push(n);
    }
    names.sort();
    Ok(names)
}
/// True when none of a backup's folders exist in AddOns, as after uninstall.
/// Folder names are compared without case, as WoW does under Proton.
pub fn removed(base: &Path, dir: &Path) -> Result<bool> {
    let live: Vec<String> = base
        .read_dir()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_lowercase())
        .collect();
    let names = backup_contents(dir)?;
    Ok(!names.is_empty() && !names.iter().any(|n| live.contains(&n.to_lowercase())))
}
/// Moves an uninstalled backup's folders back into AddOns and removes the
/// emptied backup. Refuses if any folder has come back since.
pub fn reinstall(base: &Path, dir: &Path) -> Result<()> {
    let _lock = acquire(base)?;
    ensure!(
        removed(base, dir)?,
        "Some of these folders are installed again. Use Restore or uninstall them first."
    );
    let names = backup_contents(dir)?;
    for n in &names {
        inspect(dir, n)?;
    }
    move_all(dir, base, &names)?;
    fs::remove_dir(dir).ok();
    Ok(())
}
pub fn backups(base: &Path) -> Result<Vec<Value>> {
    let h = history(base);
    let mut list = vec![];
    if directory(&h) {
        for entry in h.read_dir()? {
            let e = entry?;
            let id = e.file_name().to_string_lossy().to_string();
            if id.parse::<u128>().is_ok() && directory(&e.path()) {
                let addons = scan(&e.path())?;
                if !addons.is_empty() {
                    list.push(json!({
                        "id": id,
                        "addons": addons,
                        "size": size(&e.path()),
                        "removed": removed(base, &e.path()).unwrap_or(false),
                    }))
                }
            }
        }
    }
    list.sort_by_key(|v| std::cmp::Reverse(v["id"].as_str().unwrap().to_owned()));
    Ok(list)
}
pub fn exchange(a: &Path, b: &Path) -> Result<()> {
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
pub fn acquire(base: &Path) -> Result<fs::File> {
    let h = history(base);
    if !h.try_exists()? {
        fs::create_dir(&h)?
    }
    ensure!(directory(&h), "Invalid backup root");
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW)
        .open(h.join(".lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)?;
    Ok(lock)
}
pub fn commit(base: &Path, source: &Path, upgrade: bool) -> Result<()> {
    let _lock = acquire(base)?;
    let h = history(base);
    let names = validate(base, source, upgrade)?;
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis()
        .to_string();
    let backup = h.join(id);
    ensure!(!backup.try_exists()?, "Backup exists");
    // Move staging out of automatic cleanup before any live files enter it.
    fs::rename(source, &backup)?;
    let swap = |n: &String| exchange(&base.join(n), &backup.join(n));
    for (i, name) in names.iter().enumerate() {
        if let Err(error) = swap(name) {
            for prior in names[..i].iter().rev() {
                swap(prior).context("Recovery incomplete. Inspect backup directory")?
            }
            fs::rename(&backup, source)?;
            return Err(error);
        }
    }
    Ok(())
}
