//! Hotkey notation shared by the config file, the settings panel and both
//! platform hotkey listeners.

use std::{fmt, str::FromStr};

/// A key combination such as `Ctrl+Alt+M`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Windows or Super key.
    pub logo: bool,
    /// Canonical key name from [`KEYS`].
    pub key: &'static str,
}

/// Key names with their Windows virtual-key code and X11 keysym.
pub const KEYS: &[(&str, u32, u32)] = &[
    ("A", 0x41, 0x61),
    ("B", 0x42, 0x62),
    ("C", 0x43, 0x63),
    ("D", 0x44, 0x64),
    ("E", 0x45, 0x65),
    ("F", 0x46, 0x66),
    ("G", 0x47, 0x67),
    ("H", 0x48, 0x68),
    ("I", 0x49, 0x69),
    ("J", 0x4A, 0x6A),
    ("K", 0x4B, 0x6B),
    ("L", 0x4C, 0x6C),
    ("M", 0x4D, 0x6D),
    ("N", 0x4E, 0x6E),
    ("O", 0x4F, 0x6F),
    ("P", 0x50, 0x70),
    ("Q", 0x51, 0x71),
    ("R", 0x52, 0x72),
    ("S", 0x53, 0x73),
    ("T", 0x54, 0x74),
    ("U", 0x55, 0x75),
    ("V", 0x56, 0x76),
    ("W", 0x57, 0x77),
    ("X", 0x58, 0x78),
    ("Y", 0x59, 0x79),
    ("Z", 0x5A, 0x7A),
    ("0", 0x30, 0x30),
    ("1", 0x31, 0x31),
    ("2", 0x32, 0x32),
    ("3", 0x33, 0x33),
    ("4", 0x34, 0x34),
    ("5", 0x35, 0x35),
    ("6", 0x36, 0x36),
    ("7", 0x37, 0x37),
    ("8", 0x38, 0x38),
    ("9", 0x39, 0x39),
    ("F1", 0x70, 0xFFBE),
    ("F2", 0x71, 0xFFBF),
    ("F3", 0x72, 0xFFC0),
    ("F4", 0x73, 0xFFC1),
    ("F5", 0x74, 0xFFC2),
    ("F6", 0x75, 0xFFC3),
    ("F7", 0x76, 0xFFC4),
    ("F8", 0x77, 0xFFC5),
    ("F9", 0x78, 0xFFC6),
    ("F10", 0x79, 0xFFC7),
    ("F11", 0x7A, 0xFFC8),
    ("F12", 0x7B, 0xFFC9),
    ("Space", 0x20, 0x20),
    ("Enter", 0x0D, 0xFF0D),
    ("Tab", 0x09, 0xFF09),
    ("Backspace", 0x08, 0xFF08),
    ("Insert", 0x2D, 0xFF63),
    ("Delete", 0x2E, 0xFFFF),
    ("Home", 0x24, 0xFF50),
    ("End", 0x23, 0xFF57),
    ("PageUp", 0x21, 0xFF55),
    ("PageDown", 0x22, 0xFF56),
    ("Left", 0x25, 0xFF51),
    ("Up", 0x26, 0xFF52),
    ("Right", 0x27, 0xFF53),
    ("Down", 0x28, 0xFF54),
    ("Comma", 0xBC, 0x2C),
    ("Period", 0xBE, 0x2E),
    ("Minus", 0xBD, 0x2D),
    ("Equals", 0xBB, 0x3D),
    ("Slash", 0xBF, 0x2F),
    ("Semicolon", 0xBA, 0x3B),
    ("Backtick", 0xC0, 0x60),
];

impl Hotkey {
    pub fn virtual_key(&self) -> u32 {
        KEYS.iter().find(|k| k.0 == self.key).map_or(0, |k| k.1)
    }

    pub fn keysym(&self) -> u32 {
        KEYS.iter().find(|k| k.0 == self.key).map_or(0, |k| k.2)
    }

    /// Builds a hotkey from a key pressed in the settings panel.
    pub fn from_egui(key: egui::Key, m: egui::Modifiers) -> Option<Self> {
        use egui::Key as K;
        let name = match key {
            K::ArrowLeft => "Left",
            K::ArrowRight => "Right",
            K::ArrowUp => "Up",
            K::ArrowDown => "Down",
            other => other.name(),
        };
        let key = KEYS.iter().find(|k| k.0.eq_ignore_ascii_case(name))?.0;
        let function_key = key.len() > 1 && key.starts_with('F');
        // A bare letter as a global hotkey would make it impossible to type.
        if !(m.ctrl || m.alt || function_key) {
            return None;
        }
        Some(Self { ctrl: m.ctrl, alt: m.alt, shift: m.shift, logo: false, key })
    }
}

impl FromStr for Hotkey {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let mut h = Self { ctrl: false, alt: false, shift: false, logo: false, key: "" };
        for part in s.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => h.ctrl = true,
                "alt" => h.alt = true,
                "shift" => h.shift = true,
                "win" | "super" | "meta" => h.logo = true,
                _ if !h.key.is_empty() => return Err(format!("\"{s}\" has more than one key")),
                _ => {
                    h.key =
                        KEYS.iter().find(|k| k.0.eq_ignore_ascii_case(part)).ok_or_else(|| format!("unknown key \"{part}\""))?.0;
                }
            }
        }
        if h.key.is_empty() {
            return Err(format!("\"{s}\" has no key"));
        }
        let function_key = h.key.len() > 1 && h.key.starts_with('F');
        if !(h.ctrl || h.alt || h.logo || function_key) {
            return Err(format!("\"{s}\" needs Ctrl, Alt or Win"));
        }
        Ok(h)
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mods = [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+"), (self.logo, "Win+")];
        for (on, name) in mods {
            if on {
                f.write_str(name)?;
            }
        }
        f.write_str(self.key)
    }
}

/// What a global hotkey, the tray or another process can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remote {
    Toggle,
    Show,
    Hide,
    Settings,
    Studio,
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Quit,
}

impl Remote {
    /// Command names accepted on the command line and over IPC.
    pub const ALL: &'static [(&'static str, Self)] = &[
        ("toggle", Self::Toggle),
        ("show", Self::Show),
        ("hide", Self::Hide),
        ("settings", Self::Settings),
        ("studio", Self::Studio),
        ("play-pause", Self::PlayPause),
        ("next", Self::Next),
        ("previous", Self::Previous),
        ("volume-up", Self::VolumeUp),
        ("volume-down", Self::VolumeDown),
        ("quit", Self::Quit),
    ];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|(k, _)| *k == s).map(|(_, r)| *r)
    }

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, r)| *r == self).map_or("", |(k, _)| k)
    }
}

/// The global hotkeys that are currently bound.
pub fn bindings(cfg: &crate::config::Config) -> Vec<(Remote, Hotkey)> {
    let h = &cfg.hotkeys;
    if !h.enabled {
        return Vec::new();
    }
    [
        (Remote::Toggle, &h.toggle),
        (Remote::PlayPause, &h.play_pause),
        (Remote::Next, &h.next),
        (Remote::Previous, &h.previous),
        (Remote::VolumeUp, &h.volume_up),
        (Remote::VolumeDown, &h.volume_down),
    ]
    .into_iter()
    .filter_map(|(r, s)| Some((r, s.parse().ok()?)))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_round_trip() {
        for s in ["Ctrl+Alt+M", "F9", "Ctrl+Shift+Win+Left", "Alt+Comma"] {
            assert_eq!(s.parse::<Hotkey>().unwrap().to_string(), s);
        }
        assert_eq!("control + alt + m".parse::<Hotkey>().unwrap().to_string(), "Ctrl+Alt+M");
    }

    #[test]
    fn unusable_hotkeys_are_rejected() {
        for s in ["M", "Ctrl", "Ctrl+Nope", "Ctrl+A+B", "Shift+A", ""] {
            assert!(s.parse::<Hotkey>().is_err(), "{s}");
        }
    }
}
