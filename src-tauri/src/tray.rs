//! The tray icon, and closing the window to it.
//!
//! With "close to tray" on (the default), closing the window hides it and
//! ForeverForge keeps running in the tray: click the icon or choose Show to
//! bring it back, Quit to exit. The choice is kept in tray.json in the app's
//! config folder. Without a working tray, closing always quits, so the
//! window can't vanish with no way back.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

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
    // A missing appindicator library panics rather than failing.
    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> tauri::Result<()> {
        let show_item = MenuItem::with_id(app, "show", "Show ForeverForge", true, None::<&str>)?;
        let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&show_item, &quit_item])?;
        let mut tray = TrayIconBuilder::with_id("main")
            .tooltip("ForeverForge")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id.as_ref() {
                "show" => show(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                    show(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            tray = tray.icon(icon.clone());
        }
        tray.build(app)?;
        Ok(())
    }));
    TRAY_READY.store(matches!(built, Ok(Ok(()))), Ordering::Relaxed);
}
