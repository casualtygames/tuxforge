//! The app was called ForeverForge until 1.8.0 and ForeverAnvil in 1.8.0.
//! This moves what those names kept on disk to the current name the first
//! time TuxForge runs, so nothing is lost: window and tray settings, saved
//! builds and other web storage, the cache, and the backups folder beside
//! AddOns. Each move is a rename that only happens when the new place
//! doesn't exist yet, so it runs once and never overwrites anything. The
//! newer old name is tried first.
//!
//! Other old names are still read where they're used: addon links
//! (`local::link_file`), the in-game addon and its saved data (`ingame`),
//! the CurseForge key in the keyring (`api::secret`) and exported addon
//! lists (`addonlist`).
use super::*;

pub const ID: &str = "io.tuxforge.desktop";
pub const OLD_IDS: [&str; 2] = ["io.foreveranvil.desktop", "io.foreverforge.desktop"];
pub const OLD_CACHES: [&str; 2] = ["foreveranvil", "foreverforge"];
pub const OLD_HISTORIES: [&str; 2] = [".foreveranvil", ".foreverforge"];

/// Renames `old` to `new` if `old` is a real folder and `new` is absent.
pub fn adopt(old: &Path, new: &Path) {
    let folder = old.symlink_metadata().is_ok_and(|m| m.is_dir());
    if folder && new.symlink_metadata().is_err() {
        if let Some(parent) = new.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::rename(old, new);
    }
}

fn xdg(var: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
}

/// Before the window opens: the config, web storage and cache folders.
pub fn home() {
    for (var, fallback) in [("XDG_CONFIG_HOME", ".config"), ("XDG_DATA_HOME", ".local/share")] {
        if let Some(dir) = xdg(var, fallback) {
            for old in OLD_IDS {
                adopt(&dir.join(old), &dir.join(ID));
            }
        }
    }
    if let (Some(dir), Some(new)) = (xdg("XDG_CACHE_HOME", ".cache"), talents::cache_dir()) {
        for old in OLD_CACHES {
            adopt(&dir.join(old), &new);
        }
    }
}

#[test]
fn identifier_matches_config() {
    let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(conf["identifier"], ID);
}
#[test]
fn adopts_once() -> Result<()> {
    let t = tempfile::tempdir()?;
    let (old, new) = (t.path().join("old"), t.path().join("a/new"));
    fs::create_dir(&old)?;
    fs::write(old.join("x"), "1")?;
    adopt(&old, &new);
    assert_eq!(fs::read_to_string(new.join("x"))?, "1");
    assert!(!old.exists());
    // An existing new folder is never replaced.
    fs::create_dir(&old)?;
    fs::write(old.join("x"), "2")?;
    adopt(&old, &new);
    assert_eq!(fs::read_to_string(new.join("x"))?, "1");
    assert!(old.exists());
    Ok(())
}
