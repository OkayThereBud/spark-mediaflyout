//! Upgrades configuration files written for older schema versions.
//!
//! A step edits the document in place from version `n` to `n + 1`, so any old
//! file walks the whole chain. Values the user wrote are moved, not reset.

use toml_edit::{DocumentMut, Item, Table, value};

/// Current schema version, stored as `version` at the top of the file.
pub const VERSION: i64 = 2;

type Step = fn(&mut DocumentMut);
const STEPS: &[Step] = &[v1_to_v2];

/// Returns the version the document had before upgrading, or an error if it
/// was written by a newer release.
pub fn migrate(doc: &mut DocumentMut) -> Result<i64, i64> {
    // Files without a version predate versioning. An empty file is simply new.
    let fallback = if doc.is_empty() { VERSION } else { 1 };
    let found = doc.get("version").and_then(Item::as_integer).unwrap_or(fallback);
    if found > VERSION {
        return Err(found);
    }
    let from = found.max(1);
    for step in &STEPS[(from - 1) as usize..] {
        step(doc);
    }
    if from != VERSION {
        doc["version"] = value(VERSION);
    }
    Ok(from)
}

fn take(doc: &mut DocumentMut, section: &str, key: &str) -> Option<Item> {
    doc.get_mut(section)?.as_table_like_mut()?.remove(key)
}

fn put(doc: &mut DocumentMut, section: &str, key: &str, item: Item) {
    let table = doc.entry(section).or_insert_with(|| Item::Table(Table::new()));
    if let Some(t) = table.as_table_like_mut()
        && !t.contains_key(key)
    {
        t.insert(key, item);
    }
}

/// Version 1 is the original flat layout, where window, motion and visibility
/// options were spread over `[general]`, `[window]` and `[media]`.
fn v1_to_v2(doc: &mut DocumentMut) {
    const MOVES: &[(&str, &str, &str, &str)] = &[
        ("general", "close_on_outside_click", "window", "close_on_outside_click"),
        ("general", "close_on_escape", "window", "close_on_escape"),
        ("appearance", "transparency", "appearance", "opacity"),
        ("window", "animation_duration", "motion", "duration"),
        ("media", "show_album_art", "artwork", "show"),
        ("media", "show_progress", "controls", "show_progress"),
        ("media", "show_volume", "controls", "show_volume"),
        ("media", "show_shuffle", "controls", "show_shuffle"),
        ("media", "show_repeat", "controls", "show_repeat"),
        ("controls", "progress_bar_height", "controls", "progress_height"),
    ];
    for (s0, k0, s1, k1) in MOVES {
        if let Some(item) = take(doc, s0, k0) {
            put(doc, s1, k1, item);
        }
    }
    // `blur_enabled = false` is now a backdrop choice.
    if let Some(item) = take(doc, "appearance", "blur_enabled")
        && item.as_bool() == Some(false)
    {
        put(doc, "appearance", "backdrop", value("none"));
    }
    // An accent colour on its own used to imply a custom accent.
    if doc.get("appearance").is_some_and(|a| a.get("accent_color").is_some()) {
        put(doc, "appearance", "accent_source", value("custom"));
    }
}
