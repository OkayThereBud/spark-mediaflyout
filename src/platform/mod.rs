//! Everything that differs between operating systems, behind one interface.
//!
//! `windows` and `linux` export the same items; the rest of the program only
//! ever talks to the ones re-exported here.
//!
//! | item | purpose |
//! |---|---|
//! | `claim`, `hand_over` | single instance and commands to the running one |
//! | `Service` | tray icon, global hotkeys, desktop change notifications |
//! | `media::start` | the media session backend thread |
//! | `desktop` | theme, accent colour and motion preference |
//! | `pointer`, `work_area`, `capture`, `fullscreen` | the screen |
//! | `window_attributes`, `prepare`, `show`, `hide`, `focus`, `click_through` | the flyout window |
//! | `pick_file` | the system's file dialogs |
//! | `can_hide`, `stay_on_screen` | what the display server allows |
//! | `set_autostart`, `open` | the shell |

use std::{path::PathBuf, sync::Arc};

use crate::input::Remote;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
pub use windows::*;

/// Messages from platform threads to the event loop.
#[derive(Clone, Debug)]
pub enum Signal {
    Media(crate::media::Event),
    Remote(Remote),
    /// The tray icon was clicked; may be what just took the focus away.
    TrayClick,
    /// Theme, accent colour or motion preference changed.
    Desktop,
    /// The user chose a file.
    Picked(Pick, PathBuf),
    /// A service could not do part of its job. `None` clears the problem.
    Problem(Part, Option<String>),
}

/// The parts of the platform code that can fail independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Hotkeys,
    Tray,
    Autostart,
}

/// What a file is being chosen for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Import,
    Export,
    Font,
}

impl Pick {
    fn title(self) -> &'static str {
        match self {
            Pick::Import => "Import settings",
            Pick::Export => "Export settings",
            Pick::Font => "Choose a font",
        }
    }
    /// Description and extensions of the files to show.
    fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Pick::Import | Pick::Export => ("Settings (TOML)", &["toml"]),
            Pick::Font => ("Fonts", &["ttf", "otf", "ttc"]),
        }
    }
}

pub type Sink = Arc<dyn Fn(Signal) + Send + Sync>;

/// Where the pointer is and whether a button is held, system-wide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
    pub pressed: bool,
}

/// The command that starts this program in the background.
fn launch_command() -> std::io::Result<Vec<String>> {
    let mut c = vec![program()?.to_string_lossy().into_owned(), "--background".to_owned()];
    if let Some(f) = crate::paths::custom_config_file() {
        c.extend(["--config".to_owned(), f.to_string_lossy().into_owned()]);
    }
    Ok(c)
}

/// All of a monitor, in physical pixels.
pub fn whole(m: &winit::monitor::MonitorHandle) -> crate::ui::backdrop::PixelRect {
    let (p, s) = (m.position(), m.size());
    crate::ui::backdrop::PixelRect { x: p.x, y: p.y, w: s.width as i32, h: s.height as i32 }
}

/// The tray menu. `None` is a separator.
const MENU: &[Option<(Remote, &str)>] = &[
    Some((Remote::Toggle, "Open flyout")),
    None,
    Some((Remote::PlayPause, "Play / pause")),
    Some((Remote::Next, "Next track")),
    Some((Remote::Previous, "Previous track")),
    None,
    Some((Remote::Studio, "Designs")),
    Some((Remote::Settings, "Settings")),
    None,
    Some((Remote::Quit, "Quit")),
];
