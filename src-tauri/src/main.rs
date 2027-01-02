use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use tauri::Manager;
mod addonlist;
mod api;
mod archive;
mod discover;
mod game;
mod health;
mod icons;
mod ingame;
mod launch;
mod notify;
mod picker;
mod progress;
mod legacy;
mod local;
mod savedvars;
mod blp;
mod builds;
mod casc;
mod selfupdate;
mod spelltext;
mod talents;
mod tray;
mod window;
mod wtf;
use archive::*;
use local::*;
fn run(
    config: PathBuf,
    action: &str,
    args: Value,
    progress: &dyn Fn(usize, usize, &str),
) -> Result<Value> {
    if action == "catalogue" {
        return discover::load();
    }
    if action == "lookup" {
        return discover::lookup(&args);
    }
    if action == "suggest" {
        return discover::suggest(&args);
    }
    if action == "selfcheck" {
        return selfupdate::check();
    }
    if action == "selfupdate" {
        return selfupdate::install();
    }
    if action == "lookup_builds" {
        return builds::lookup(&args);
    }
    if action == "icy_veins_link" {
        return builds::icy_veins_link(&args);
    }
    if action == "open_url" {
        // Opens a WoW Forever build site in the user's browser.
        let url = reqwest::Url::parse(args.as_str().context("Missing link")?)?;
        let host = url.host_str().unwrap_or("").trim_start_matches("www.");
        ensure!(
            url.scheme() == "https"
                && ["icy-veins.com", "forevertalents.net", "forevercalc.com", "talentsforever.com"].contains(&host),
            "Not a build site"
        );
        open_external(url.as_str()).context("Could not open a browser")?;
        return Ok(Value::Null);
    }
    if action == "reveal" {
        // Opens the folder holding an exported addon list.
        let file = PathBuf::from(args.as_str().context("Missing file")?);
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
        ensure!(
            file.is_absolute()
                && name.starts_with("TuxForge-addons-")
                && name.ends_with(".json")
                && file.is_file(),
            "Not an exported addon list"
        );
        open_external(file.parent().context("No folder")?).context("Could not open the folder")?;
        return Ok(Value::Null);
    }
    if action == "pick_folder" {
        // The desktop's folder dialog; the chosen folder, or null.
        return Ok(json!(picker::folder("Choose your World of Warcraft folder")?));
    }
    if action == "version" {
        return Ok(json!(selfupdate::current()));
    }
    if action == "browse" {
        // Opens CurseForge's own site search in the user's browser.
        let query = args.as_str().context("Missing search")?.trim();
        ensure!(!query.is_empty() && query.len() <= 200, "Invalid search");
        let url = reqwest::Url::parse_with_params(
            "https://www.curseforge.com/wow/search",
            &[
                ("class", "addons"),
                ("page", "1"),
                ("pageSize", "20"),
                ("sortBy", "relevancy"),
                ("search", query),
            ],
        )?;
        open_external(url.as_str()).context("Could not open a browser")?;
        return Ok(Value::Null);
    }
    if action == "key" {
        api::secret(Some(args.as_str().context("Missing key")?.into()))?;
        return Ok(Value::Null);
    }
    let path = match action {
        "path" => find_root(args.as_str().context("Missing path")?)?,
        "detect" => detect().context("Forever installation not detected")?,
        _ if config.try_exists()? => serde_json::from_slice::<PathBuf>(&fs::read(&config)?)?,
        _ => match detect() {
            Some(p) => p,
            None => return Ok(json!({"path":"","addons":[],"history":[]})),
        },
    };
    let base = root(path.to_str().context("Invalid path")?)?;
    // The first time this app version runs, bring the in-game addon's code
    // up to date with it: app updates update the addon too.
    static ADDON: std::sync::Once = std::sync::Once::new();
    ADDON.call_once(|| {
        let _ = ingame::refresh(&base);
    });
    // Read the installed client version before any TOC or release check.
    let game = game::refresh(&base);
    let mut pruned = 0;
    let mut linked = Value::Null;
    let mut imported = Value::Null;
    match action {
        "path" | "detect" => {
            let dir = config.parent().unwrap();
            fs::create_dir_all(dir)?;
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer(&mut tmp, &base)?;
            tmp.persist(config)?;
        }
        "preview" => return discover::prepare(&base, &args, false),
        "install" => {
            discover::prepare(&base, &args, true)?;
        }
        "check" => return api::check(&base, args != "official", progress),
        "update" => api::update(&base, serde_json::from_value(args)?)?,
        "restore" => {
            let source = backup_dir(&base, args.as_str().context("Missing backup")?)?;
            if removed(&base, &source)? {
                reinstall(&base, &source)?
            } else {
                commit(&base, &source, false)?
            }
        }
        "link" => {
            linked = discover::link(&base, &args)?;
        }
        "unlink" => discover::unlink(&base, args.as_str().context("Missing addon")?)?,
        "settings_backup" => {
            wtf::create(&base)?;
        }
        "settings_restore" => {
            wtf::restore(&base, args.as_str().context("Missing settings backup")?)?;
        }
        "settings_delete" => wtf::delete(&base, args.as_str().context("Missing settings backup")?)?,
        "channel" => {
            let id = args["project"].as_u64().context("Missing project")?;
            let channel = args["channel"].as_str().and_then(api::Channel::parse).context("Unknown channel")?;
            api::set_channel(&base, id, channel)?;
        }
        "talents" => return talents::load(&base),
        "talents_cached" => return Ok(talents::cached()),
        "ingame_write" => return ingame::write(&base, &args),
        "ingame_remove" => return ingame::remove(&base),
        "ingame_status" => return Ok(json!(ingame::installed(&base))),
        "ingame_characters" => return ingame::characters(&base),
        "icons" => return icons::icons(&base, &args),
        "ingame_items" => return ingame::items(&base),
        "ingame_sessions" => return ingame::sessions(&base),
        "ingame_levelups" => return ingame::level_ups(&base),
        "ingame_errors" => return ingame::errors(&base),
        "settings_auto" => {
            // An automatic settings backup, when the newest is old enough.
            let days = args["days"].as_u64().context("Missing backup interval")?;
            let keep = args["keep"].as_u64().unwrap_or(10) as usize;
            return Ok(json!({"created": wtf::auto(&base, days, keep)?}));
        }
        "play" => return launch::play(&base),
        "health_fix" => health::fix(&base, args.as_str().context("Missing folder")?)?,
        "export" => return addonlist::export(&base),
        "import_preview" => return addonlist::preview(&base, &args, progress),
        "dependencies" => return addonlist::dependencies(&base, &args, progress),
        "import" => imported = addonlist::install(&base, &args, progress)?,
        "uninstall" => uninstall(&base, args.as_str().context("Missing addon")?)?,
        "delete" => delete_backup(&base, args.as_str().context("Missing backup")?)?,
        "prune" => {
            let days = args.as_u64().context("Missing backup age")?;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_millis();
            pruned = prune_backups(&base, days, now)?;
        }
        "scan" => (),
        _ => return Err(anyhow!("Unknown operation")),
    }
    let addons = scan(&base)?;
    let health = health::check(&base, &addons);
    Ok(json!({"path":base,"addons":addons,"health":health,"history":backups(&base)?,"game":game_info(game),"pruned":pruned,"linked":linked,"imported":imported,"settings":wtf::list(&base)?,"folders":folders(&base)?,"channels":api::channels(&base).into_iter().map(|(id, c)| (id.to_string(), c.name())).collect::<BTreeMap<_, _>>()}))
}
fn game_info(g: game::Game) -> Value {
    json!({"version":g.tag(),"interface":g.interface(),"detected":g.detected})
}
/// A command for a program of the host system. Inside the AppImage the
/// environment points at the app's bundled libraries (LD_LIBRARY_PATH and
/// friends); passed on, host programs such as the browser launcher load
/// them and fail, so they are removed.
pub fn host_command(program: &str) -> std::process::Command {
    let mut c = std::process::Command::new(program);
    if let Some(appdir) = std::env::var_os("APPDIR").filter(|_| std::env::var_os("APPIMAGE").is_some()) {
        let appdir = appdir.to_string_lossy().trim_end_matches('/').to_string();
        for var in [
            "LD_LIBRARY_PATH", "LD_PRELOAD", "PYTHONHOME", "PYTHONPATH", "PYTHONDONTWRITEBYTECODE", "PERLLIB",
            "QT_PLUGIN_PATH", "GTK_DATA_PREFIX", "GTK_THEME", "GTK_EXE_PREFIX", "GTK_PATH", "GTK_IM_MODULE_FILE",
            "GDK_PIXBUF_MODULE_FILE", "GIO_MODULE_DIR", "GSETTINGS_SCHEMA_DIR", "GI_TYPELIB_PATH",
            "APPDIR", "APPIMAGE", "ARGV0", "OWD",
        ] {
            c.env_remove(var);
        }
        // Drop the AppImage's own entries from search paths.
        for var in ["PATH", "XDG_DATA_DIRS"] {
            if let Some(v) = std::env::var_os(var) {
                let kept: Vec<_> = std::env::split_paths(&v)
                    .filter(|p| !p.as_os_str().is_empty() && !p.to_string_lossy().starts_with(&appdir))
                    .collect();
                if let Ok(joined) = std::env::join_paths(kept) {
                    c.env(var, joined);
                }
            }
        }
    }
    c
}

/// Opens a link or folder with the desktop's default application.
fn open_external(target: impl AsRef<std::ffi::OsStr>) -> Result<()> {
    host_command("xdg-open")
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(())
}


#[tauri::command]
async fn execute(
    app: tauri::AppHandle,
    action: String,
    args: Value,
    // Long operations report {done, total, name} here; others ignore it.
    progress: tauri::ipc::Channel<Value>,
) -> Result<Value, String> {
    if action == "tray" {
        // Read, or with a boolean set, whether closing goes to the tray.
        return match args.as_bool() {
            Some(on) => tray::set(&app, on).map_err(|e| format!("{e:#}")),
            None => Ok(tray::get()),
        };
    }
    if action == "notify" {
        // A desktop notification; clicking it shows the window.
        let title = args["title"].as_str().unwrap_or("TuxForge");
        let body = args["body"].as_str().unwrap_or("");
        return notify::send(&app, title, body).map(|_| Value::Null).map_err(|e| format!("{e:#}"));
    }
    if action == "wow_running" {
        return Ok(json!(launch::wow_running()));
    }
    if let Ok(dir) = app.path().app_data_dir() {
        progress::set_dir(dir);
    }
    if action == "restart" {
        // Starts the binary now on disk, such as one selfupdate installed.
        app.restart();
    }
    let config = app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("config.json");
    tauri::async_runtime::spawn_blocking(move || {
        let report = |done: usize, total: usize, name: &str| {
            // A closed window just drops the update.
            let _ = progress.send(json!({"done":done,"total":total,"name":name}));
        };
        run(config, &action, args, &report).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
/// Every addon folder present, including bundle members and folders
/// without a readable TOC, for spotting missing dependencies.
fn folders(base: &Path) -> Result<Vec<String>> {
    let mut out = vec![];
    for e in base.read_dir()? {
        let e = e?;
        if e.file_type()?.is_dir() {
            if let Ok(name) = e.file_name().into_string() {
                if !name.starts_with('.') {
                    out.push(name)
                }
            }
        }
    }
    Ok(out)
}
fn main() {
    legacy::home();
    tauri::Builder::default()
        // Opening TuxForge again while it runs (say, hidden in the tray)
        // brings the running window forward instead of starting a second copy.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show(app);
        }))
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                window::restore(&w);
            }
            tray::setup(app.handle());
            Ok(())
        })
        .on_window_event(|w, event| {
            if w.label() == "main"
                && matches!(
                    event,
                    tauri::WindowEvent::CloseRequested { .. }
                        | tauri::WindowEvent::Resized(_)
                        | tauri::WindowEvent::Moved(_)
                )
            {
                window::save(w);
            }
            // Closing hides the window to the tray when that's chosen.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if w.label() == "main" && tray::close_to_tray() {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![execute])
        .run(tauri::generate_context!())
        .expect("TuxForge failed to start")
}
#[cfg(test)]
mod tests;
