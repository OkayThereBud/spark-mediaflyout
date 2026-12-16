//! What differs between the ways the program is packaged.
//!
//! Some formats run the program from a path that is gone after the next update
//! or even the next start, and Flatpak shuts it off from parts of the system.

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::mpsc,
};

use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use super::{APP_ID, portal};
use crate::{
    error::{Error, Result},
    platform::{Part, Signal, Sink},
};

const NAME: &str = "spark-mediaflyout";

/// Whether this is the Flatpak.
pub fn flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// The path that will still start this program after an update.
pub fn program(exe: PathBuf, var: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let var = |k| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    // An AppImage runs from a folder that is only mounted while it runs. The
    // variable is inherited by programs an AppImage starts, so check that the
    // folder is really ours.
    if let (Some(image), Some(dir)) = (var("APPIMAGE"), var("APPDIR"))
        && exe.starts_with(dir)
    {
        return image;
    }
    // A snap's folder has the revision in its name.
    if let Some(dir) = var("SNAP")
        && exe.starts_with(dir)
    {
        return Path::new("/snap/bin").join(NAME);
    }
    // So does a package in the Nix store, which the profile's PATH points to.
    if exe.starts_with("/nix/store") {
        return NAME.into();
    }
    // Linux says this when the file was replaced while the program runs.
    match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(s) => s.into(),
        None => exe,
    }
}

/// Where instances find each other, if not in the usual folder. Every start of
/// a Flatpak has its own runtime folder, except for this part of it.
pub fn shared_dir(runtime: &Path) -> Option<PathBuf> {
    flatpak().then(|| runtime.join("app").join(APP_ID))
}

/// Asks the portal to start, or stop starting, the Flatpak with the session.
/// The desktop may ask the user, so the result is reported when it is known.
pub fn autostart(on: bool, command: Vec<String>, sink: Sink) -> Result<()> {
    // One thread, so that quick changes are asked for in order.
    static ORDERS: std::sync::OnceLock<mpsc::Sender<(bool, Vec<String>, Sink)>> = std::sync::OnceLock::new();
    let orders = ORDERS.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(bool, Vec<String>, Sink)>();
        let body = move || {
            for (on, command, sink) in rx {
                let problem = match ask(on, &command) {
                    Ok(true) => None,
                    Ok(false) => Some("The desktop did not allow starting with the system.".to_owned()),
                    Err(e) => Some(format!("Starting with the system could not be changed: {e}")),
                };
                if let Some(p) = &problem {
                    log::warn!("{p}");
                }
                sink(Signal::Problem(Part::Autostart, problem));
            }
        };
        if let Err(e) = std::thread::Builder::new().name("autostart".into()).spawn(body) {
            log::error!("cannot start the autostart thread: {e}");
        }
        tx
    });
    orders.send((on, command, sink)).map_err(|_| Error::Platform("Starting with the system could not be changed".into()))
}

/// Whether the desktop did what was asked.
fn ask(on: bool, command: &[String]) -> zbus::Result<bool> {
    let c = portal::bus()?;
    let p = portal::proxy(&c, "org.freedesktop.portal.Background")?;
    let answer: Option<HashMap<String, OwnedValue>> = portal::request(&c, |token| {
        let options: portal::Options = HashMap::from([
            ("handle_token", Value::from(token)),
            ("reason", Value::from("Show what is playing as soon as you sign in.")),
            ("autostart", Value::from(on)),
            ("commandline", Value::from(command.to_vec())),
        ]);
        p.call::<_, _, OwnedObjectPath>("RequestBackground", &("", options))
    })?;
    let granted = answer.and_then(|mut a| a.remove("autostart")).and_then(|v| bool::try_from(v).ok());
    Ok(!on || granted == Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(exe: &str, vars: &[(&str, &str)]) -> String {
        let find = |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| OsString::from(v));
        program(exe.into(), find).to_string_lossy().into_owned()
    }

    #[test]
    fn the_start_command_survives_updates() {
        let image = [("APPIMAGE", "/home/a/Flyout.AppImage"), ("APPDIR", "/tmp/.mount_x")];
        assert_eq!(p("/tmp/.mount_x/usr/bin/spark-mediaflyout", &image), "/home/a/Flyout.AppImage");
        // Started by another AppImage.
        assert_eq!(p("/usr/bin/spark-mediaflyout", &image), "/usr/bin/spark-mediaflyout");
        let snap = [("SNAP", "/snap/spark-mediaflyout/7")];
        assert_eq!(p("/snap/spark-mediaflyout/7/bin/spark-mediaflyout", &snap), "/snap/bin/spark-mediaflyout");
        assert_eq!(p("/nix/store/abc-spark/bin/spark-mediaflyout", &[]), "spark-mediaflyout");
        assert_eq!(p("/usr/bin/spark-mediaflyout (deleted)", &[]), "/usr/bin/spark-mediaflyout");
        assert_eq!(p("/usr/bin/spark-mediaflyout", &[]), "/usr/bin/spark-mediaflyout");
    }
}
