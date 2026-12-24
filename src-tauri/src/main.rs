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
mod api;
mod archive;
mod discover;
mod game;
mod local;
use archive::*;
use local::*;
fn run(config: PathBuf, action: &str, args: Value) -> Result<Value> {
    if action == "catalogue" {
        return discover::load();
    }
    if action == "lookup" {
        return discover::lookup(&args);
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
        std::process::Command::new("xdg-open")
            .arg(url.as_str())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("Could not open a browser")?;
        return Ok(Value::Null);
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
        "check" => return api::check(&base, args != "official"),
        "update" => api::update(&base, serde_json::from_value(args)?)?,
        "restore" => {
            let id = args.as_str().context("Missing backup")?;
            ensure!(
                id.bytes().all(|b| b.is_ascii_digit()) && !id.is_empty(),
                "Invalid backup"
            );
            let source = history(&base).join(id);
            ensure!(directory(&source), "Backup missing");
            commit(&base, &source, false)?;
        }
        "scan" => (),
        _ => return Err(anyhow!("Unknown operation")),
    }
    Ok(json!({"path":base,"addons":scan(&base)?,"history":backups(&base)?,"game":game_info(game)}))
}
fn game_info(g: game::Game) -> Value {
    json!({"version":g.tag(),"interface":g.interface(),"detected":g.detected})
}
#[tauri::command]
async fn execute(app: tauri::AppHandle, action: String, args: Value) -> Result<Value, String> {
    let config = app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("config.json");
    tauri::async_runtime::spawn_blocking(move || {
        run(config, &action, args).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![execute])
        .run(tauri::generate_context!())
        .expect("ForeverForge failed to start")
}
#[cfg(test)]
mod tests;
