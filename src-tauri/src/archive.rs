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
    base.parent().unwrap().join(".foreverforge")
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
    Ok(removed)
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
                    list.push(json!({"id":id,"addons":addons,"size":size(&e.path())}))
                }
            }
        }
    }
    list.sort_by_key(|v| std::cmp::Reverse(v["id"].as_str().unwrap().to_owned()));
    Ok(list)
}
fn exchange(a: &Path, b: &Path) -> Result<()> {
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
