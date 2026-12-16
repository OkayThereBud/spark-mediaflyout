//! Linux: MPRIS media sessions, PipeWire or PulseAudio volume, a
//! StatusNotifier tray icon, X11 or portal hotkeys and EWMH window hints.
//!
//! The flyout prefers X11, or XWayland under Wayland, because Wayland does not
//! let programs position their own windows.

mod dialog;
mod hotkeys;
pub mod media;
mod mixer;
mod package;
mod portal;
mod service;
mod x;

use std::{
    fs::File,
    io::Write,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt},
        net::UnixStream,
    },
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use egui::Color32;
use winit::{
    event_loop::EventLoopBuilder,
    platform::{
        wayland::EventLoopBuilderExtWayland,
        x11::{EventLoopBuilderExtX11, WindowAttributesExtX11, WindowType},
    },
    window::{Window, WindowAttributes},
};
use zbus::zvariant::{OwnedValue, Value};

use super::{Sink, launch_command};
use crate::{
    config::{Config, LinuxDisplay},
    error::{Error, Result},
    flyout::Desktop,
    input::Remote,
    ui::paint::mix,
};
pub use dialog::pick_file;
pub use service::Service;
pub use x::{capture, fullscreen, pointer, work_area};

/// Names the program to desktops, matching its `.desktop` file.
pub const APP_ID: &str = "app.spark.MediaFlyout";

/// Whether windows are native Wayland ones.
static WAYLAND: AtomicBool = AtomicBool::new(false);

/// Chooses the display protocol.
pub fn event_loop<T: 'static>(b: &mut EventLoopBuilder<T>, cfg: &Config) {
    let set = |k| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    let wayland = match cfg.linux.display {
        LinuxDisplay::Auto => !set("DISPLAY") && (set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET")),
        LinuxDisplay::Wayland => true,
        LinuxDisplay::X11 => false,
    };
    WAYLAND.store(wayland, Ordering::Relaxed);
    if wayland {
        log::info!("using Wayland: the compositor decides where the flyout appears");
        b.with_wayland();
    } else {
        b.with_x11();
    }
}

/// The terminal is always attached.
pub fn attach_console() {}

/// A private directory for the lock and socket.
fn runtime_dir() -> std::io::Result<PathBuf> {
    if let Some(d) = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
        let d = PathBuf::from(d);
        return Ok(package::shared_dir(&d).unwrap_or(d));
    }
    let uid = std::fs::metadata("/proc/self")?.uid();
    let dir = std::env::temp_dir().join(format!("spark-mediaflyout-{uid}"));
    match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    // Anyone can create it first, so make sure it is ours alone.
    let m = std::fs::symlink_metadata(&dir)?;
    if !m.is_dir() || m.uid() != uid || m.mode() & 0o077 != 0 {
        return Err(std::io::Error::other(format!("{} belongs to somebody else", dir.display())));
    }
    Ok(dir)
}

fn socket() -> std::io::Result<PathBuf> {
    Ok(runtime_dir()?.join("spark-mediaflyout.sock"))
}

/// Becomes the one running instance. False if there already is one.
pub fn claim() -> bool {
    // The open file is the lock; the system releases it when we end.
    static LOCK: OnceLock<Option<File>> = OnceLock::new();
    let lock = LOCK.get_or_init(|| {
        let path = runtime_dir().ok()?.join("spark-mediaflyout.lock");
        let f = File::options().create(true).append(true).open(path).ok()?;
        match f.try_lock() {
            Err(std::fs::TryLockError::WouldBlock) => None,
            _ => Some(f),
        }
    });
    lock.is_some()
}

/// Passes `command` to the running instance.
pub fn hand_over(command: Remote) -> Result<()> {
    let path = socket()?;
    // The other instance may still be starting.
    for _ in 0..40 {
        if let Ok(mut s) = UnixStream::connect(&path) {
            s.set_write_timeout(Some(Duration::from_secs(2)))?;
            return Ok(writeln!(s, "{}", command.name())?);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(Error::Platform("the running instance does not answer".into()))
}

/// What the desktop said last; `None` until it has answered once.
static FACTS: Mutex<Option<Desktop>> = Mutex::new(None);

/// Theme, accent and motion preference. `dark` is the theme the accent will be
/// seen on, if the user has fixed it.
pub fn desktop(dark: Option<bool>) -> Desktop {
    // The portal may have to be started first, which can take seconds. What
    // comes too late is reported by the service as a change.
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("desktop".into()).spawn(move || {
        read_desktop();
        let _ = tx.send(());
    });
    if spawned.is_ok() {
        let _ = rx.recv_timeout(Duration::from_millis(600));
    }
    let mut d = FACTS.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(guess);
    // Desktops publish one accent for both themes; make it readable on either.
    let towards = if dark.unwrap_or(d.dark) { Color32::WHITE } else { Color32::BLACK };
    if d.accent != Desktop::default().accent {
        d.accent = mix(d.accent, towards, 0.2);
    }
    d
}

/// For desktops without a settings portal.
fn guess() -> Desktop {
    let theme = std::env::var("GTK_THEME").unwrap_or_default().to_lowercase();
    Desktop { dark: theme.is_empty() || theme.contains("dark"), ..Desktop::default() }
}

/// Asks the portal and remembers the answers. False if there is none.
fn read_desktop() -> bool {
    const LOOK: &str = "org.freedesktop.appearance";
    const GNOME: &str = "org.gnome.desktop.interface";
    let Ok(bus) = portal::bus() else { return false };
    let number = |v: Option<OwnedValue>| v.and_then(|v| u32::try_from(v).ok());
    let Some(scheme) = number(portal::setting(&bus, LOOK, "color-scheme")) else { return false };
    let mut d = Desktop::default();
    d.dark = match scheme {
        1 => true,
        2 => false,
        // No preference stated, so go by the name of the theme.
        _ => match portal::setting(&bus, GNOME, "gtk-theme").as_deref() {
            Some(Value::Str(s)) => s.to_lowercase().contains("dark"),
            _ => false,
        },
    };
    if let Some(c) = portal::setting(&bus, LOOK, "accent-color").and_then(|v| <(f64, f64, f64)>::try_from(v).ok()) {
        let c = [c.0, c.1, c.2];
        // Anything else means that none is set.
        if c.iter().all(|v| (0.0..=1.0).contains(v)) {
            let [r, g, b] = c.map(|v| (v * 255.0).round() as u8);
            d.accent = Color32::from_rgb(r, g, b);
        }
    }
    let animations = portal::setting(&bus, GNOME, "enable-animations").and_then(|v| bool::try_from(v).ok());
    d.reduce_motion = number(portal::setting(&bus, LOOK, "reduced-motion")) == Some(1) || animations == Some(false);
    *FACTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(d);
    true
}

/// Linux-specific creation settings for the flyout.
pub fn window_attributes(a: WindowAttributes, cfg: &Config) -> WindowAttributes {
    // Utility windows stay out of task bars and tiling layouts.
    let kind = if cfg.window.show_in_taskbar { WindowType::Normal } else { WindowType::Utility };
    let a = WindowAttributesExtX11::with_name(a, APP_ID, "flyout");
    a.with_x11_window_type(vec![kind])
}

/// Whether the flyout's margin has to stay within the monitor. On Wayland the
/// compositor places the window, so there is no edge to keep to.
pub fn stay_on_screen() -> bool {
    !WAYLAND.load(Ordering::Relaxed)
}

/// Whether a hidden window can be shown again. Wayland only has open ones.
pub fn can_hide() -> bool {
    !WAYLAND.load(Ordering::Relaxed)
}

static HINTS: Mutex<x::Hints> = Mutex::new(x::Hints { above: true, taskbar: false });

/// Shows the flyout, taking the keyboard focus only if asked to.
pub fn show(w: &Window, focused: bool) {
    let hints = *HINTS.lock().unwrap_or_else(|e| e.into_inner());
    x::announce(w, hints, focused);
    w.set_visible(true);
    // Not every window manager reads the announcement.
    x::change(w, hints);
    if focused {
        focus(w);
    }
}

pub fn hide(w: &Window) {
    w.set_visible(false);
}

pub fn focus(w: &Window) {
    x::focus(w);
}

/// Nothing to do: the window manager keeps the order it was asked for, and
/// decides itself whether that is above its panels.
pub fn keep_above_taskbar(_: &Window) {}

/// Applies the window settings. Also used when they change.
pub fn prepare(w: &Window, cfg: &Config) {
    let new = x::Hints { above: cfg.window.always_on_top, taskbar: cfg.window.show_in_taskbar };
    let mut hints = HINTS.lock().unwrap_or_else(|e| e.into_inner());
    if *hints != new {
        *hints = new;
        x::change(w, new);
    }
}

/// Lets clicks fall through the window to whatever is below it.
pub fn click_through(w: &Window, through: bool) {
    if let Err(e) = w.set_cursor_hittest(!through) {
        log::debug!("clicks cannot pass through the flyout: {e}");
    }
}

/// The file to start this program with.
pub(super) fn program() -> std::io::Result<PathBuf> {
    Ok(package::program(std::env::current_exe()?, |k| std::env::var_os(k)))
}

/// Starts, or stops starting, with the session. What is only known later goes
/// to `sink`.
pub fn set_autostart(on: bool, sink: &Sink) -> Result<()> {
    if package::flatpak() {
        return package::autostart(on, launch_command()?, sink.clone());
    }
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let config = config
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))
        .ok_or_else(|| Error::Platform("no home directory is set".into()))?;
    let file = config.join("autostart").join(format!("{APP_ID}.desktop"));
    if !on {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    let command = launch_command()?.iter().map(|p| quoted(p)).collect::<Vec<_>>().join(" ");
    std::fs::create_dir_all(config.join("autostart"))?;
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Spark Media Flyout\nComment=Shows and controls what is playing\n\
         Exec={command}\nIcon={APP_ID}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    Ok(std::fs::write(file, text)?)
}

/// One argument of a desktop file's `Exec` line.
fn quoted(arg: &str) -> String {
    let mut out = String::from("\"");
    for c in arg.chars() {
        match c {
            // Escaped once for the argument and again for the file format.
            '"' | '`' | '$' => out.extend(['\\', '\\', c]),
            '\\' => out.push_str("\\\\\\\\"),
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out + "\""
}

/// Opens a file, folder or link with its default program.
pub fn open(target: &str) -> Result<()> {
    let child = Command::new("xdg-open").arg(target).stdin(Stdio::null()).stdout(Stdio::null()).spawn();
    let mut child = child.map_err(|e| Error::Platform(format!("Cannot open {target}: xdg-open: {e}")))?;
    let target = target.to_owned();
    // Somebody has to wait for it, or it lingers when it ends.
    std::thread::Builder::new().name("open".into()).spawn(move || match child.wait() {
        Ok(s) if s.success() => {}
        Ok(s) => log::warn!("cannot open {target}: xdg-open ended with {s}"),
        Err(e) => log::warn!("cannot open {target}: {e}"),
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn exec_lines_are_escaped() {
        assert_eq!(quoted("/opt/my app/x"), "\"/opt/my app/x\"");
        assert_eq!(quoted("a$b%c"), "\"a\\\\$b%%c\"");
    }
}
