//! Reading and writing the configuration file.
//!
//! The file belongs to the user: saving edits values in place and leaves
//! their comments, ordering and unknown keys alone. Writes go through a
//! temporary file so a crash can never leave half a config behind.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use toml_edit::{DocumentMut, Item, Table, value};

use super::{
    migrate::{VERSION, migrate},
    schema::{Config, FIELDS, Field, SECTIONS},
    value::{Control, Value},
};

/// Something in the file that could not be used as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// `section.key`, or empty for file-level problems.
    pub path: String,
    pub message: String,
}

impl Issue {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self { path: path.into(), message: message.into() }
    }
}

#[derive(Debug, Default)]
pub struct Loaded {
    pub config: Config,
    pub issues: Vec<Issue>,
    pub migrated: bool,
    doc: DocumentMut,
}

/// One line for people: where the file stops making sense, and why.
fn broken(text: &str, e: &toml_edit::TomlError) -> String {
    let why = e.message().trim().replace('\n', ", ");
    match e.span().and_then(|at| text.get(..at.start)) {
        Some(before) => format!("Line {} of the settings file cannot be read: {why}.", before.matches('\n').count() + 1),
        None => format!("The settings file cannot be read: {why}."),
    }
}

/// Parses config text. Only a TOML syntax error fails; bad values fall back
/// to their default one by one and are reported as issues.
pub fn parse(text: &str) -> Result<Loaded, Issue> {
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| Issue::new("", broken(text, &e)))?;
    let mut issues = Vec::new();
    let migrated = match migrate(&mut doc) {
        Ok(v) => v != VERSION,
        Err(v) => {
            issues.push(Issue::new(
                "",
                format!("Written by a newer release (version {v}). Settings this version does not know are kept but ignored."),
            ));
            false
        }
    };
    let mut config = Config::default();
    for f in FIELDS {
        let Some(item) = doc.get(f.section).and_then(|s| s.get(f.key)) else {
            continue;
        };
        let result = item
            .as_value()
            .and_then(Value::from_toml)
            .ok_or_else(|| "unsupported value".to_owned())
            .and_then(|v| (f.set)(&mut config, &v));
        match result {
            Ok(None) => {}
            Ok(Some(note)) => issues.push(Issue::new(f.path(), note)),
            Err(e) => issues.push(Issue::new(f.path(), format!("{e}; using {}", f.default()))),
        }
    }
    for (name, item) in doc.iter() {
        let Some(table) = item.as_table_like() else { continue };
        if !SECTIONS.iter().any(|s| s.key == name) {
            issues.push(Issue::new(name, "unknown section, ignored"));
            continue;
        }
        for (key, _) in table.iter() {
            if !FIELDS.iter().any(|f| f.section == name && f.key == key) {
                issues.push(Issue::new(format!("{name}.{key}"), "unknown setting, ignored"));
            }
        }
    }
    Ok(Loaded { config, issues, migrated, doc })
}

/// A fresh, fully commented file for `config`.
pub fn render(config: &Config) -> String {
    let mut doc = DocumentMut::new();
    apply(&mut doc, config);
    doc.to_string()
}

pub fn export(config: &Config, path: &Path) -> io::Result<()> {
    write_atomic(path, &render(config))
}

const HEADER: &str = "# Spark Media Flyout configuration.\n\
    # Edit freely: changes are picked up while the app runs, and your own\n\
    # comments are kept when the app saves. \"auto\" means the active design\n\
    # decides. Delete a line to return it to its default.\n\n\
    # Schema version, used to upgrade old files. Leave this alone.\n";

/// Writes every setting into `doc`, adding what is missing and touching only
/// values that actually changed.
fn apply(doc: &mut DocumentMut, config: &Config) {
    if doc.get("version").is_none() {
        doc.insert("version", value(VERSION));
        if let Some(mut k) = doc.key_mut("version") {
            k.leaf_decor_mut().set_prefix(HEADER);
        }
    }
    for section in SECTIONS {
        if doc.get(section.key).and_then(Item::as_table_like).is_none() {
            let mut t = Table::new();
            t.decor_mut().set_prefix(format!("\n# {}\n", section.doc));
            doc.insert(section.key, Item::Table(t));
        }
        let Some(table) = doc.get_mut(section.key).and_then(Item::as_table_like_mut) else {
            continue;
        };
        for f in FIELDS.iter().filter(|f| f.section == section.key) {
            let new = (f.get)(config);
            match table.get_mut(f.key).and_then(Item::as_value_mut) {
                Some(old) if Value::from_toml(old).as_ref() == Some(&new) => {}
                Some(old) => {
                    let decor = old.decor().clone();
                    *old = new.to_toml();
                    *old.decor_mut() = decor;
                }
                None => {
                    table.insert(f.key, Item::Value(new.to_toml()));
                    if let Some(mut k) = table.key_mut(f.key) {
                        k.leaf_decor_mut().set_prefix(comment(f));
                    }
                }
            }
        }
    }
}

/// The explanatory comment above a setting.
fn comment(f: &Field) -> String {
    let range = match f.control {
        Control::Slider { min, max, unit, auto, .. } => {
            let unit = if unit.is_empty() { String::new() } else { format!(" {unit}") };
            let auto = if auto { " or \"auto\"" } else { "" };
            format!(" ({min} to {max}{unit}{auto})")
        }
        Control::Choice(options) => {
            let all: Vec<_> = options.iter().map(|(k, _)| *k).collect();
            format!(" ({})", all.join(" | "))
        }
        Control::Color { auto: true } => " (#RRGGBB or \"auto\")".into(),
        Control::Color { auto: false } => " (#RRGGBB)".into(),
        Control::Hotkey => " (for example \"Ctrl+Alt+M\")".into(),
        _ => String::new(),
    };
    format!("# {}{range}\n", f.doc)
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The configuration file on disk.
pub struct Store {
    pub path: PathBuf,
    doc: DocumentMut,
    seen: Option<SystemTime>,
}

impl Store {
    /// Opens `path`, creating it with commented defaults if it is missing.
    ///
    /// A file that is not valid TOML is copied aside and defaults are used,
    /// so a typo never stops the app from starting. The broken file itself is
    /// only replaced once the user changes a setting.
    pub fn open(path: PathBuf) -> (Self, Loaded) {
        let mut store = Self { path, doc: DocumentMut::new(), seen: None };
        let (loaded, write) = match fs::read_to_string(&store.path) {
            Ok(text) => match parse(&text) {
                Ok(loaded) => {
                    if loaded.migrated {
                        let _ = fs::copy(&store.path, store.path.with_extension("old.toml"));
                    }
                    let write = loaded.migrated;
                    (loaded, write)
                }
                Err(issue) => {
                    let backup = store.path.with_extension("invalid.toml");
                    let note = match fs::copy(&store.path, &backup) {
                        Ok(_) => format!("A copy is in {}.", backup.display()),
                        Err(e) => format!("It could not be backed up: {e}."),
                    };
                    let text =
                        format!("The configuration file has a syntax error, so defaults are in use. {note}\n{}", issue.message);
                    (Loaded { issues: vec![Issue::new("", text)], ..Default::default() }, false)
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Loaded::default(), true),
            Err(e) => {
                let text = format!("The configuration file could not be read: {e}");
                (Loaded { issues: vec![Issue::new("", text)], ..Default::default() }, false)
            }
        };
        store.doc = loaded.doc.clone();
        store.seen = modified(&store.path);
        if write && let Err(e) = store.save(&loaded.config) {
            log::error!("cannot write {}: {e}", store.path.display());
        }
        (store, loaded)
    }

    pub fn save(&mut self, config: &Config) -> io::Result<()> {
        // Pick up comments or keys added by hand since we last looked.
        if modified(&self.path) != self.seen
            && let Ok(text) = fs::read_to_string(&self.path)
            && let Ok(loaded) = parse(&text)
        {
            self.doc = loaded.doc;
        }
        apply(&mut self.doc, config);
        write_atomic(&self.path, &self.doc.to_string())?;
        self.seen = modified(&self.path);
        Ok(())
    }

    /// Re-reads the file if something else changed it. A syntax error is
    /// returned as an issue and the running configuration stays in place.
    pub fn poll(&mut self) -> Option<Result<Loaded, Issue>> {
        let now = modified(&self.path);
        if now.is_none() || now == self.seen {
            return None;
        }
        self.seen = now;
        let result = parse(&fs::read_to_string(&self.path).ok()?);
        if let Ok(l) = &result {
            self.doc = l.doc.clone();
        }
        Some(result)
    }
}
