//! Things the app remembers that are not settings.

use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::paths;

#[derive(Debug, Default, PartialEq)]
pub struct Remembered {
    /// Top-left corner of the panel after the last drag, in physical pixels.
    pub position: Option<[i32; 2]>,
    /// The settings window as it last closed.
    pub settings: Option<Frame>,
}

/// A window's place, in physical pixels. `at` and `size` are those of the
/// window before it was maximized.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Top-left corner of the outer window. Not known where windows cannot
    /// find out where they are, such as on Wayland.
    pub at: Option<[i32; 2]>,
    pub size: [u32; 2],
    pub maximized: bool,
}

impl Remembered {
    /// Anything unreadable counts as never remembered.
    pub fn load() -> Self {
        std::fs::read_to_string(paths::state_file()).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    fn parse(text: &str) -> Self {
        let doc: DocumentMut = text.parse().unwrap_or_default();
        let pair = |item: Option<&Item>| {
            let a = item?.as_array()?;
            let n = |i: usize| a.get(i)?.as_integer();
            if a.len() != 2 {
                return None;
            }
            Some([n(0)?, n(1)?])
        };
        let point = |item| pair(item).and_then(|[x, y]| Some([i32::try_from(x).ok()?, i32::try_from(y).ok()?]));
        let settings = doc.get("settings_window").and_then(Item::as_table_like).and_then(|t| {
            let [w, h] = pair(t.get("size"))?;
            // A window this small or this large was never a real one.
            let fits = |v: i64| (100..=100_000).contains(&v);
            (fits(w) && fits(h)).then_some(())?;
            Some(Frame {
                at: point(t.get("position")),
                size: [u32::try_from(w).ok()?, u32::try_from(h).ok()?],
                maximized: t.get("maximized").and_then(Item::as_bool).unwrap_or(false),
            })
        });
        Self { position: point(doc.get("position")), settings }
    }

    fn render(&self) -> String {
        let mut doc = DocumentMut::new();
        if let Some([x, y]) = self.position {
            doc.insert("position", value(Array::from_iter([i64::from(x), i64::from(y)])));
        }
        if let Some(f) = self.settings {
            let mut t = Table::new();
            if let Some([x, y]) = f.at {
                t.insert("position", value(Array::from_iter([i64::from(x), i64::from(y)])));
            }
            t.insert("size", value(Array::from_iter([i64::from(f.size[0]), i64::from(f.size[1])])));
            t.insert("maximized", value(f.maximized));
            doc.insert("settings_window", Item::Table(t));
        }
        doc.to_string()
    }

    pub fn save(&self) {
        let file = paths::state_file();
        let done = std::fs::create_dir_all(paths::config_dir()).and_then(|()| std::fs::write(&file, self.render()));
        if let Err(e) = done {
            log::warn!("cannot write {}: {e}", file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_round_trips_and_garbage_is_ignored() {
        let r = Remembered { position: Some([-1500, 20]), settings: None };
        assert_eq!(Remembered::parse(&r.render()), r);
        for text in ["", "position = 3", "position = [1]", "position = [1, 99999999999]", "]["] {
            assert_eq!(Remembered::parse(text), Remembered::default());
        }
    }

    #[test]
    fn the_settings_window_round_trips() {
        for at in [Some([-1900, 40]), None] {
            let settings = Some(Frame { at, size: [1200, 800], maximized: true });
            let r = Remembered { position: None, settings };
            assert_eq!(Remembered::parse(&r.render()), r);
        }
        for text in [
            "[settings_window]\nposition = [1, 2]",
            "[settings_window]\nsize = [5, 800]",
            "[settings_window]\nsize = [800, 600, 1]",
            "settings_window = 4",
        ] {
            assert_eq!(Remembered::parse(text).settings, None, "{text}");
        }
        let odd = Remembered::parse("[settings_window]\nposition = [1]\nsize = [800, 600]\nmaximized = 3");
        assert_eq!(odd.settings, Some(Frame { at: None, size: [800, 600], maximized: false }));
    }
}
