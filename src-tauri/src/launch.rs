//! Opening Battle.net on WoW Forever, ready to press Play.
//!
//! WoW Forever runs from Battle.net inside a Steam Proton prefix (a
//! non-Steam shortcut). Battle.net takes `--exec="launch_uid <uid>"`: a
//! second Battle.net.exe started in the same prefix hands that to the one
//! already open, which selects the game and brings its window up. It
//! doesn't start the game: Battle.net only starts games from links that
//! carry a token, account and timestamp from Blizzard's site, so pressing
//! Play stays with the player. (`launch <id>` only selects a game family.)
//! So:
//!
//! - Battle.net open: run Battle.net.exe with the exec switch the same way
//!   Steam runs the open one (its Steam Linux Runtime entry point, Proton,
//!   and Steam's compat environment), with the `run` verb.
//! - Not open: start the shortcut through Steam, wait until Battle.net's
//!   log shows the account signed in, then do the above.
//!
//! Nothing here reads or touches the game itself.
use super::*;

/// WoW Forever's install uid in Battle.net.
const UID: &str = "wowf";

struct Prefix {
    /// The shortcut's app ID, also the compatdata folder name.
    id: u64,
    compat: PathBuf,
    battlenet: PathBuf,
    logs: PathBuf,
}
fn prefix(base: &Path) -> Result<Prefix> {
    let not_steam = || anyhow!("Play works when WoW Forever is installed through Battle.net in Steam");
    let drive = base.ancestors().find(|p| p.file_name().is_some_and(|n| n == "drive_c")).ok_or_else(not_steam)?;
    let compat = drive.parent().and_then(Path::parent).ok_or_else(not_steam)?;
    ensure!(
        compat.parent().and_then(Path::file_name).is_some_and(|n| n == "compatdata"),
        not_steam()
    );
    let id: u64 = compat.file_name().and_then(|n| n.to_str()).and_then(|n| n.parse().ok()).ok_or_else(not_steam)?;
    let battlenet = drive.join("Program Files (x86)/Battle.net/Battle.net.exe");
    ensure!(battlenet.is_file(), "Battle.net isn't installed in WoW Forever's Proton prefix");
    let logs = drive.join("users/steamuser/AppData/Local/Battle.net/Logs");
    Ok(Prefix { id, compat: compat.to_path_buf(), battlenet, logs })
}
/// Whether a Battle.net started at or after `since` has signed in: its log
/// (the main instance's, which opens the IPC queue as server) has bound the
/// account to WoW Forever.
fn signed_in(p: &Prefix, since: std::time::SystemTime) -> bool {
    let early = since - std::time::Duration::from_secs(10);
    p.logs.read_dir().into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(meta) = e.metadata() else { return false };
        if !(name.starts_with("battle.net-") && name.ends_with(".log"))
            || meta.len() > 64 << 20
            || meta.modified().map_or(true, |m| m < early)
        {
            return false;
        }
        let text = String::from_utf8_lossy(&fs::read(e.path()).unwrap_or_default()).into_owned();
        text.contains("IPC ShMem mode=server") && text.contains(&format!("Binding account info to available unbound entity. productCode=WoW_{UID}"))
    })
}
/// Whether World of Warcraft itself is running, from the process list.
/// Only process names are read; the game is never touched.
pub fn wow_running() -> bool {
    pids().iter().any(|pid| {
        args_of(pid).first().is_some_and(|a| {
            let exe = a.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
            exe == "wow.exe" || exe == "wowclassic.exe"
        })
    })
}
fn args_of(pid: &str) -> Vec<String> {
    fs::read(format!("/proc/{pid}/cmdline"))
        .map(|b| {
            b.split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect()
        })
        .unwrap_or_default()
}
fn pids() -> Vec<String> {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
        .collect()
}
/// How Steam started the open Battle.net: the process whose command runs
/// Proton on a program in this prefix. Returns its command up to and
/// including the proton script, and its Steam compat environment.
fn running(p: &Prefix) -> Option<(Vec<String>, Vec<(String, String)>)> {
    let marker = format!("compatdata/{}/", p.id);
    // Battle.net itself must be up, not just its launcher on the way out.
    let up = pids().iter().any(|pid| {
        args_of(pid).first().is_some_and(|a| a.ends_with("Battle.net.exe") || a.ends_with("\\Battle.net.exe"))
    });
    if !up {
        return None;
    }
    for pid in pids() {
        let args = args_of(&pid);
        let Some(proton) = args.iter().position(|a| a.ends_with("/proton")) else { continue };
        // The Steam Linux Runtime entry point when there is one, so the
        // program runs in the same container setup as Battle.net.
        let start = args
            .iter()
            .position(|a| a.ends_with("/_v2-entry-point"))
            .filter(|&s| s < proton)
            .unwrap_or(proton);
        if !args[proton + 1..].iter().any(|a| a.contains(&marker)) {
            continue;
        }
        // Prefer the outermost command: skip the python and bwrap layers.
        if !(args[0].ends_with("reaper") || start < proton) {
            continue;
        }
        let mut command: Vec<String> = args[start..=proton].to_vec();
        for a in command.iter_mut() {
            if a.starts_with("--verb=") {
                *a = "--verb=run".into();
            }
        }
        let env = fs::read(format!("/proc/{pid}/environ"))
            .map(|b| {
                b.split(|&c| c == 0)
                    .filter_map(|kv| {
                        let kv = String::from_utf8_lossy(kv);
                        let (k, v) = kv.split_once('=')?;
                        (k.starts_with("STEAM_COMPAT_") || k == "SteamAppId" || k == "SteamGameId")
                            .then(|| (k.to_string(), v.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        return Some((command, env));
    }
    None
}
fn exec(p: &Prefix, command: &[String], env: &[(String, String)]) -> Result<()> {
    let mut c = host_command(&command[0]);
    c.args(&command[1..])
        .arg("run")
        .arg(&p.battlenet)
        .arg(format!("--exec=launch_uid {UID}"))
        .envs(env.iter().cloned())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if !env.iter().any(|(k, _)| k == "STEAM_COMPAT_DATA_PATH") {
        c.env("STEAM_COMPAT_DATA_PATH", &p.compat);
    }
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn().context("Could not start Battle.net")?;
    // Reap it when it exits.
    std::thread::spawn(move || child.wait());
    Ok(())
}
pub fn play(base: &Path) -> Result<Value> {
    let p = prefix(base)?;
    if let Some((command, env)) = running(&p) {
        exec(&p, &command, &env)?;
        return Ok(json!("launched"));
    }
    // Steam's game ID for a non-Steam shortcut.
    let game = (p.id << 32) | 0x0200_0000;
    let started = std::time::SystemTime::now();
    open_external(format!("steam://rungameid/{game}")).context("Could not ask Steam to start Battle.net")?;
    std::thread::spawn(move || {
        // Up to five minutes, for a sign-in that needs the authenticator.
        for _ in 0..150 {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if signed_in(&p, started) {
                if let Some((command, env)) = running(&p) {
                    // Let the window finish loading first.
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    let _ = exec(&p, &command, &env);
                    return;
                }
            }
        }
    });
    Ok(json!("starting"))
}

#[test]
fn finds_the_prefix() -> Result<()> {
    let root = tempfile::tempdir()?;
    let drive = root.path().join("steamapps/compatdata/2804293554/pfx/drive_c");
    let base = drive.join("Program Files (x86)/World of Warcraft/_forever_/Interface/AddOns");
    fs::create_dir_all(&base)?;
    assert!(prefix(&base).is_err(), "no Battle.net yet");
    let bnet = drive.join("Program Files (x86)/Battle.net");
    fs::create_dir_all(&bnet)?;
    fs::write(bnet.join("Battle.net.exe"), "")?;
    let p = prefix(&base)?;
    assert_eq!(p.id, 2804293554);
    assert_eq!((p.id << 32) | 0x0200_0000, 12044349102847164416);
    assert!(prefix(Path::new("/opt/wow/_forever_/Interface/AddOns")).is_err());
    // Signed in once the main instance's log binds the account to WoW Forever.
    let start = std::time::SystemTime::now();
    fs::create_dir_all(&p.logs)?;
    let log = p.logs.join("battle.net-20261224T205854.845742.log");
    fs::write(&log, "I [Main] Opening IPC shared memory. queueName=User IPC ShMem mode=server\n")?;
    assert!(!signed_in(&p, start));
    fs::write(&log, "I [Main] Opening IPC shared memory. queueName=User IPC ShMem mode=server\nD [GameProvider] {Main} Binding account info to available unbound entity. productCode=WoW_wowf accountInfo=[WoW-WoW:wowf]\n")?;
    assert!(signed_in(&p, start));
    // A second instance that only handed over a command doesn't count.
    fs::write(&log, "I [Main] IPC ShMem mode=client\nproductCode=WoW_wowf\n")?;
    assert!(!signed_in(&p, start));
    Ok(())
}
