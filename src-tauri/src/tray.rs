//! The tray icon, and closing the window to it.
//!
//! With "close to tray" on (the default), closing the window hides it and
//! ForeverAnvil keeps running in the tray: left-click the icon to bring it
//! back, right-click for Show and Quit. The choice is kept in tray.json in
//! the app's config folder. Without a working tray, closing always quits, so
//! the window can't vanish with no way back.
//!
//! The icon talks to the desktop's tray (StatusNotifierItem, over D-Bus)
//! through ksni rather than Tauri's tray, which goes through libappindicator:
//! that never passes clicks to the app, so every click opened the menu.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(true);
static TRAY_READY: AtomicBool = AtomicBool::new(false);

fn file(app: &tauri::AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("tray.json"))
}
pub fn close_to_tray() -> bool {
    CLOSE_TO_TRAY.load(Ordering::Relaxed) && TRAY_READY.load(Ordering::Relaxed)
}
pub fn get() -> Value {
    json!({"closeToTray": CLOSE_TO_TRAY.load(Ordering::Relaxed), "available": TRAY_READY.load(Ordering::Relaxed)})
}
pub fn set(app: &tauri::AppHandle, on: bool) -> Result<Value> {
    CLOSE_TO_TRAY.store(on, Ordering::Relaxed);
    let path = file(app).context("No config folder")?;
    let dir = path.parent().context("No config folder")?;
    fs::create_dir_all(dir)?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(tmp.path(), serde_json::to_vec(&json!({"closeToTray": on}))?)?;
    tmp.persist(&path)?;
    Ok(get())
}
pub fn show(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
pub fn setup(app: &tauri::AppHandle) {
    if let Some(saved) = file(app)
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["closeToTray"].as_bool())
    {
        CLOSE_TO_TRAY.store(saved, Ordering::Relaxed);
    }
    let icon = app
        .default_window_icon()
        .map(|i| {
            // RGBA to the ARGB, big-endian, that the tray expects.
            let data = i.rgba().chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
            ksni::Icon { width: i.width() as i32, height: i.height() as i32, data }
        })
        .into_iter()
        .collect();
    // Fails when the desktop has no tray to show it in.
    let built = ksni::blocking::TrayMethods::spawn(Tray { app: app.clone(), icon });
    TRAY_READY.store(built.is_ok(), Ordering::Relaxed);
}

struct Tray {
    app: tauri::AppHandle,
    icon: Vec<ksni::Icon>,
}
impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "foreveranvil".into()
    }
    fn title(&self) -> String {
        "ForeverAnvil".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: "ForeverAnvil".into(), ..Default::default() }
    }
    // Left click.
    fn activate(&mut self, _x: i32, _y: i32) {
        show(&self.app);
    }
    // Right click.
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: "Show ForeverAnvil".into(),
                activate: Box::new(|t: &mut Self| show(&t.app)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|t: &mut Self| t.app.exit(0)),
                ..Default::default()
            }
            .into(),
        ]
    }
}
