//! File dialogs: the desktop portal where there is one, else zenity or kdialog.

use std::{collections::HashMap, ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf, process::Command};

use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use super::portal;
use crate::platform::{Pick, Signal, Sink};

const DEFAULT_NAME: &str = "mediaflyout-settings.toml";

/// Asks for a file in front of `owner` without blocking it.
pub fn pick_file(owner: &Window, what: Pick, sink: Sink) {
    let parent = match owner.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(h)) => format!("x11:{:x}", h.window),
        Ok(RawWindowHandle::Xcb(h)) => format!("x11:{:x}", h.window),
        // Wayland would need an exported handle; the dialog is then unparented.
        _ => String::new(),
    };
    let body = move || {
        let chosen = ask_portal(&parent, what).unwrap_or_else(|e| {
            log::debug!("no file dialog from the desktop portal: {e}");
            ask_tool(what)
        });
        match chosen {
            Some(path) => sink(Signal::Picked(what, path)),
            None => log::debug!("no file chosen"),
        }
    };
    if let Err(e) = std::thread::Builder::new().name("dialog".into()).spawn(body) {
        log::error!("cannot open the file dialog: {e}");
    }
}

fn ask_portal(parent: &str, what: Pick) -> zbus::Result<Option<PathBuf>> {
    let c = portal::bus()?;
    let p = portal::proxy(&c, "org.freedesktop.portal.FileChooser")?;
    let (name, extensions) = what.filter();
    let patterns: Vec<(u32, String)> = extensions.iter().map(|e| (0, format!("*.{e}"))).collect();
    let answer = portal::request(&c, |token| {
        let mut options: portal::Options = HashMap::from([
            ("handle_token", Value::from(token)),
            ("modal", Value::from(true)),
            ("filters", Value::from(vec![(name, patterns)])),
        ]);
        let method = if what == Pick::Export {
            options.insert("current_name", Value::from(DEFAULT_NAME));
            "SaveFile"
        } else {
            "OpenFile"
        };
        p.call::<_, _, OwnedObjectPath>(method, &(parent, what.title(), options))
    })?;
    let uris = answer.and_then(|mut a: HashMap<String, OwnedValue>| a.remove("uris"));
    let uris: Vec<String> = uris.and_then(|v| v.try_into().ok()).unwrap_or_default();
    Ok(uris.first().and_then(|u| file_path(u)))
}

/// For desktops without a portal.
fn ask_tool(what: Pick) -> Option<PathBuf> {
    let (name, extensions) = what.filter();
    let patterns = extensions.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(" ");
    let save = what == Pick::Export;
    let mut zenity = Command::new("zenity");
    zenity.args(["--file-selection", "--title", what.title(), "--file-filter", &format!("{name} | {patterns}")]);
    if save {
        zenity.args(["--save", "--filename", DEFAULT_NAME]);
    }
    let mut kdialog = Command::new("kdialog");
    kdialog.args(["--title", what.title(), if save { "--getsavefilename" } else { "--getopenfilename" }]);
    kdialog.args([if save { DEFAULT_NAME } else { "." }, &format!("{name} ({patterns})")]);
    for mut tool in [zenity, kdialog] {
        // A failure to start means the tool is missing; anything else is an answer.
        let Ok(out) = tool.output() else { continue };
        let mut bytes = out.stdout;
        while bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        return (out.status.success() && !bytes.is_empty()).then(|| PathBuf::from(OsString::from_vec(bytes)));
    }
    log::warn!("no file dialog is available; install xdg-desktop-portal, zenity or kdialog");
    None
}

/// The path in a `file://` address.
pub fn file_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // Skip the host name, which is empty or "localhost".
    let bytes = &rest.as_bytes()[rest.find('/')?..];
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |k: usize| bytes.get(k).and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    Some(PathBuf::from(OsString::from_vec(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_addresses_become_paths() {
        let p = |u| file_path(u).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(p("file:///tmp/a%20b.png").as_deref(), Some("/tmp/a b.png"));
        assert_eq!(p("file://localhost/x/%C3%A9%").as_deref(), Some("/x/é%"));
        assert_eq!(p("https://example.com/a"), None);
    }
}
