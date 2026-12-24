use anyhow::{anyhow, ensure, Context, Result};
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
mod local;
mod selfupdate;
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
    if action == "reveal" {
        // Opens the folder holding an exported addon list.
        let file = PathBuf::from(args.as_str().context("Missing file")?);
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
        ensure!(
            file.is_absolute()
                && name.starts_with("ForeverForge-addons-")
                && name.ends_with(".json")
                && file.is_file(),
            "Not an exported addon list"
        );
        std::process::Command::new("xdg-open")
            .arg(file.parent().context("No folder")?)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("Could not open the folder")?;
        return Ok(Value::Null);
    }
    if action == "version" {
        return Ok(json!(selfupdate::current()));
    }
    if action == "key" {
        api::secret(Some(args.as_str().context("Missing key")?.into()))?;
        return Ok(Value::Null);
    }
    let path = match action {
        "path" => root(args.as_str().context("Missing path")?)?,
        "detect" => detect().context("Forever installation not detected")?,
        _ if config.try_exists()? => serde_json::from_slice::<PathBuf>(&fs::read(&config)?)?,
        _ => match detect() {
            Some(p) => p,
            None => return Ok(json!({"path":"","addons":[],"history":[]})),
        },
    };
    let base = root(path.to_str().context("Invalid path")?)?;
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
        "export" => return addonlist::export(&base),
        "import_preview" => return addonlist::preview(&base, &args, progress),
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
    Ok(json!({"path":base,"addons":scan(&base)?,"history":backups(&base)?,"game":game_info(game),"pruned":pruned,"linked":linked,"imported":imported,"settings":wtf::list(&base)?}))
}
fn game_info(g: game::Game) -> Value {
    json!({"version":g.tag(),"interface":g.interface(),"detected":g.detected})
}
#[tauri::command]
async fn execute(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    action: String,
    args: Value,
    // Long operations report {done, total, name} here; others ignore it.
    progress: tauri::ipc::Channel<Value>,
) -> Result<Value, String> {
    // Only the app's own page may run actions; the CurseForge browser window
    // shows a remote site and must never reach them.
    if webview.label() != "main" {
        return Err("Not allowed".into());
    }
    if action == "cfbrowser" {
        return cfbrowser(app, &args, progress)
            .await
            .map_err(|e| format!("{e:#}"));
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
/// Hosts the CurseForge browser window may navigate to: the site itself and
/// Cloudflare's browser check.
fn curseforge_host(url: &tauri::Url) -> bool {
    url.scheme() == "about"
        || (url.scheme() == "https"
            && url.host_str().is_some_and(|h| {
                h == "curseforge.com" || h.ends_with(".curseforge.com") || h == "challenges.cloudflare.com"
            }))
}
/// The canonical project URL when `url` is an addon page.
fn addon_page(url: &tauri::Url) -> Option<String> {
    if url.host_str() != Some("www.curseforge.com") {
        return None;
    }
    let mut parts = url.path_segments()?;
    let (game, kind, slug) = (parts.next()?, parts.next()?, parts.next()?);
    (game == "wow"
        && kind == "addons"
        && !slug.is_empty()
        && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    .then(|| format!("https://www.curseforge.com/wow/addons/{slug}"))
}
/// Opens (or reuses) a window showing CurseForge's search, which the user
/// browses themselves. Each addon page they open is reported over
/// `progress` as {url}; returns when the window closes. Remote content gets
/// no IPC (see the label check in execute) and can't download files.
async fn cfbrowser(
    app: tauri::AppHandle,
    args: &Value,
    progress: tauri::ipc::Channel<Value>,
) -> Result<Value> {
    const LABEL: &str = "curseforge";
    let query = args["query"].as_str().unwrap_or("").trim();
    ensure!(query.len() <= 200, "Invalid search");
    let url = if query.is_empty() {
        tauri::Url::parse("https://www.curseforge.com/wow/search?class=addons")?
    } else {
        tauri::Url::parse_with_params(
            "https://www.curseforge.com/wow/search",
            &[("class", "addons"), ("sortBy", "relevancy"), ("search", query)],
        )?
    };
    if let Some(w) = app.get_webview_window(LABEL) {
        // Already open: its first caller is still watching it.
        w.navigate(url)?;
        w.set_focus().ok();
        return Ok(Value::Null);
    }
    tauri::WebviewWindowBuilder::new(&app, LABEL, tauri::WebviewUrl::External(url))
        .title("CurseForge · ForeverForge")
        .inner_size(1150.0, 820.0)
        .on_navigation(curseforge_host)
        .on_download(|_, _| false)
        .build()?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = String::new();
        while let Some(w) = app.get_webview_window(LABEL) {
            if let Some(page) = w.url().ok().as_ref().and_then(addon_page) {
                if page != last {
                    let _ = progress.send(json!({ "url": page }));
                    last = page;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    })
    .await?;
    Ok(Value::Null)
}
#[test]
fn curseforge_window_rules() {
    let u = |s: &str| tauri::Url::parse(s).unwrap();
    assert!(curseforge_host(&u("https://www.curseforge.com/wow/search?search=x")));
    assert!(curseforge_host(&u("https://challenges.cloudflare.com/x")));
    assert!(!curseforge_host(&u("http://www.curseforge.com/")));
    assert!(!curseforge_host(&u("https://curseforge.com.evil.example/")));
    assert!(!curseforge_host(&u("https://example.com/")));
    assert_eq!(
        addon_page(&u("https://www.curseforge.com/wow/addons/plater-nameplates/files?x=1")).as_deref(),
        Some("https://www.curseforge.com/wow/addons/plater-nameplates")
    );
    assert_eq!(addon_page(&u("https://www.curseforge.com/wow/search?search=x")), None);
    assert_eq!(addon_page(&u("https://www.curseforge.com/minecraft/mc-mods/jei")), None);
}
fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![execute])
        .run(tauri::generate_context!())
        .expect("ForeverForge failed to start")
}
#[cfg(test)]
mod tests;
