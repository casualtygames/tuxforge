//! The desktop's own "choose a folder" dialog, through the freedesktop
//! file chooser portal over D-Bus (GNOME, KDE and most other desktops).
use super::*;
use std::collections::HashMap;
use zbus::zvariant::{OwnedValue, Value as Variant};

const NAME: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";

/// The folder the user picked, or None if they cancelled.
pub fn folder(title: &str) -> Result<Option<PathBuf>> {
    let conn = zbus::blocking::Connection::session().context("No desktop session bus")?;
    // The portal answers on a request object whose path it derives from
    // our bus name and this token; listen there before asking, so the
    // answer can't arrive first.
    let token = format!("tuxforge{}", std::process::id());
    let sender = conn.unique_name().context("No bus name")?.trim_start_matches(':').replace('.', "_");
    let request = format!("{PATH}/request/{sender}/{token}");
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")?
        .member("Response")?
        .path(request.as_str())?
        .build();
    let messages = zbus::blocking::MessageIterator::for_match_rule(rule, &conn, Some(4))?;
    let mut options: HashMap<&str, Variant> = HashMap::new();
    options.insert("handle_token", Variant::from(token.as_str()));
    options.insert("directory", Variant::from(true));
    options.insert("modal", Variant::from(true));
    conn.call_method(
        Some(NAME),
        PATH,
        Some("org.freedesktop.portal.FileChooser"),
        "OpenFile",
        &("", title, options),
    )
    .context("The desktop has no file chooser portal. Type the folder's path instead.")?;
    for msg in messages {
        let msg = msg?;
        let (response, results): (u32, HashMap<String, OwnedValue>) = msg.body().deserialize()?;
        // 0 is a choice, 1 a cancel, 2 anything else.
        if response != 0 {
            return Ok(None);
        }
        let uris: Vec<String> = results
            .get("uris")
            .context("No folder chosen")?
            .try_clone()?
            .try_into()?;
        let uri = uris.first().context("No folder chosen")?;
        return Ok(Some(file_path(uri).context("Not a local folder")?));
    }
    bail!("The folder dialog closed without an answer")
}

/// The path of a file:// URI, percent-decoded.
fn file_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

#[test]
fn decodes_file_uris() {
    assert_eq!(
        file_path("file:///home/me/Games/battlenet/drive_c/Program%20Files%20(x86)/World%20of%20Warcraft"),
        Some(PathBuf::from("/home/me/Games/battlenet/drive_c/Program Files (x86)/World of Warcraft"))
    );
    assert_eq!(file_path("file:///a%2"), None);
    assert_eq!(file_path("https://example.org/a"), None);
}
