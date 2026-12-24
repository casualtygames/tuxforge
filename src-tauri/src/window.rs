//! Remembers the main window's size, position and maximized state between
//! runs, in window.json in the app's config folder. Wayland compositors
//! place windows themselves, so there only size and maximized state apply.
use super::*;
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Serialize, serde::Deserialize, Default, Clone, Copy, Debug, PartialEq)]
struct State {
    width: u32,
    height: u32,
    x: Option<i32>,
    y: Option<i32>,
    maximized: bool,
}
fn file(app: &tauri::AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("window.json"))
}
fn load(app: &tauri::AppHandle) -> Option<State> {
    let s: State = serde_json::from_slice(&fs::read(file(app)?).ok()?).ok()?;
    (s.width >= 200 && s.height >= 200 && s.width <= 16384 && s.height <= 16384).then_some(s)
}
/// Applies the saved state before the window is shown.
pub fn restore(window: &WebviewWindow) {
    if let Some(s) = load(window.app_handle()) {
        let _ = window.set_size(PhysicalSize::new(s.width, s.height));
        if let (Some(x), Some(y)) = (s.x, s.y) {
            // Only if the spot is still on a connected monitor.
            let visible = window.available_monitors().unwrap_or_default().iter().any(|m| {
                let (p, z) = (m.position(), m.size());
                x + 50 >= p.x && y >= p.y && x + 50 < p.x + z.width as i32 && y + 50 < p.y + z.height as i32
            });
            if visible {
                let _ = window.set_position(PhysicalPosition::new(x, y));
            }
        }
        if s.maximized {
            let _ = window.maximize();
        }
    }
    let _ = window.show();
}
/// Saves the current state. While maximized, the size and position from
/// before maximizing are kept, so unmaximizing returns to them.
pub fn save(window: &tauri::Window) {
    let Some(path) = file(window.app_handle()) else { return };
    let mut s = load(window.app_handle()).unwrap_or_default();
    s.maximized = window.is_maximized().unwrap_or(false);
    if !s.maximized && !window.is_minimized().unwrap_or(false) {
        if let Ok(size) = window.inner_size() {
            s.width = size.width;
            s.height = size.height;
        }
        // Wayland reports no real position; keep the last known one.
        if let Ok(p) = window.outer_position() {
            if p.x != 0 || p.y != 0 {
                s.x = Some(p.x);
                s.y = Some(p.y);
            }
        }
    }
    if s.width == 0 {
        return;
    }
    if let (Some(dir), Ok(text)) = (path.parent(), serde_json::to_vec(&s)) {
        let _ = fs::create_dir_all(dir);
        if let Ok(tmp) = tempfile::NamedTempFile::new_in(dir) {
            if fs::write(tmp.path(), text).is_ok() {
                let _ = tmp.persist(&path);
            }
        }
    }
}
