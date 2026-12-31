//! Desktop notifications, such as "3 addon updates", through the
//! freedesktop notification service over D-Bus. Clicking one shows the
//! window.
use super::*;
use std::collections::HashMap;
use zbus::zvariant;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

pub fn send(app: &tauri::AppHandle, title: &str, body: &str) -> Result<()> {
    let conn = zbus::blocking::Connection::session().context("No desktop session bus")?;
    // The desktop takes the icon from the menu entry Gear Lever made, or
    // the one install-user.sh made.
    let mut hints: HashMap<&str, zvariant::Value> = HashMap::new();
    hints.insert("desktop-entry", zvariant::Value::from("tuxforge"));
    let actions = vec!["default", "Open TuxForge"];
    let reply = conn
        .call_method(
            Some(NAME),
            PATH,
            Some(NAME),
            "Notify",
            &("TuxForge", 0u32, "tuxforge", title, body, actions, hints, -1i32),
        )
        .context("The desktop has no notification service")?;
    let id: u32 = reply.body().deserialize()?;
    // Wait, in the background, for a click on this notification, until it
    // closes.
    let app = app.clone();
    std::thread::spawn(move || {
        let Ok(rule) = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(NAME)
            .and_then(|r| r.path(PATH))
            .map(|r| r.build())
        else {
            return;
        };
        let Ok(messages) = zbus::blocking::MessageIterator::for_match_rule(rule, &conn, Some(8)) else {
            return;
        };
        for msg in messages.flatten() {
            let header = msg.header();
            match header.member().map(|m| m.as_str()) {
                Some("ActionInvoked") => {
                    if let Ok((n, _key)) = msg.body().deserialize::<(u32, String)>() {
                        if n == id {
                            tray::show(&app);
                            return;
                        }
                    }
                }
                Some("NotificationClosed") => {
                    if let Ok((n, _reason)) = msg.body().deserialize::<(u32, u32)>() {
                        if n == id {
                            return;
                        }
                    }
                }
                _ => {}
            }
        }
    });
    Ok(())
}
