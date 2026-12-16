//! The configuration contract: defaults, validation, migration, persistence.

use std::{fs, path::PathBuf};

use spark_mediaflyout::config::*;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("mediaflyout-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Self(d)
    }
    fn file(&self) -> PathBuf {
        self.0.join("config.toml")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A valid value different from the default, whatever the control.
fn other_value(f: &Field) -> Value {
    match (f.control, f.default()) {
        (Control::Toggle, Value::Bool(b)) => Value::Bool(!b),
        (Control::Slider { min, max, .. }, d) => Value::Num(if d == Value::Num(max) { min } else { max }),
        (Control::Choice(o), d) => Value::Str(o.iter().find(|(k, _)| *k != d.as_str()).unwrap().0.into()),
        (Control::Color { .. }, _) => Value::Str("#123456".into()),
        (Control::Text { .. }, _) => Value::Str("some text".into()),
        (Control::Hotkey, _) => Value::Str("Ctrl+Shift+F7".into()),
        (Control::List { .. }, _) => Value::List(vec!["one".into(), "two".into()]),
        (Control::Order(o), _) => Value::List(o.iter().rev().map(|(k, _)| k.to_string()).collect()),
        (c, d) => panic!("no alternative for {c:?} {d:?}"),
    }
}

#[test]
fn every_setting_survives_a_round_trip() {
    let mut cfg = Config::default();
    for f in FIELDS {
        let v = other_value(f);
        assert_eq!((f.set)(&mut cfg, &v), Ok(None), "{}", f.path());
        assert_eq!((f.get)(&cfg), v, "{}", f.path());
        assert_ne!(v, f.default(), "{}", f.path());
    }
    let loaded = parse(&render(&cfg)).unwrap();
    assert_eq!(loaded.issues, vec![]);
    assert_eq!(loaded.config, cfg);
}

#[test]
fn defaults_are_valid_and_documented() {
    let text = render(&Config::default());
    let loaded = parse(&text).unwrap();
    assert_eq!((loaded.config, loaded.issues.len(), loaded.migrated), (Config::default(), 0, false));
    for f in FIELDS {
        assert!(text.contains(&format!("# {}", f.doc)), "{} is undocumented", f.path());
        assert_eq!(FIELDS.iter().filter(|g| g.path() == f.path()).count(), 1);
    }
}

#[test]
fn bad_values_fall_back_one_by_one() {
    let l = parse(
        "version = 2\n[appearance]\nscale = 99\ntheme = \"blue\"\ncorner_radius = \"round\"\nopacity = 0.5\n\
         accent_color = \"#XYZ\"\n[hotkeys]\ntoggle = \"M\"\n[controls]\norder = [\"play\", \"nope\", \"play\"]\n[what]\nx = 1\n",
    )
    .unwrap();
    let d = Config::default();
    assert_eq!(l.config.appearance.scale, 1.75, "out of range is clamped");
    assert_eq!(l.config.appearance.theme, d.appearance.theme);
    assert_eq!(l.config.appearance.corner_radius, Auto::Auto);
    assert_eq!(l.config.appearance.opacity, Auto::Set(0.5), "good neighbours are kept");
    assert_eq!(l.config.appearance.accent_color, d.appearance.accent_color);
    assert_eq!(l.config.hotkeys.toggle, d.hotkeys.toggle);
    assert_eq!(l.config.controls.order[0], "play");
    assert_eq!(l.config.controls.order.len(), BUTTONS.len());
    assert_eq!(l.issues.len(), 7, "{:#?}", l.issues);
}

#[test]
fn version_one_files_are_migrated() {
    let l = parse(
        "[general]\nstart_with_system = false\nrun_in_background = true\nclose_on_outside_click = true\n\
         [appearance]\ntheme = \"dark\"\naccent_color = \"#8B5CF6\"\ntransparency = 0.92\ncorner_radius = 18\nblur_enabled = false\nblur_intensity = 20\n\
         [window]\nalways_on_top = true\nremember_position = true\nanimation_duration = 180\nauto_close = false\n\
         [media]\nshow_album_art = false\nshow_progress = true\nshow_volume = true\nshow_shuffle = false\nshow_repeat = true\n\
         [controls]\nbutton_size = 42\nbutton_spacing = 12\nprogress_bar_height = 5\n\
         [artwork]\nsize = 120\ncorner_radius = 14\ndynamic_colors = true\n",
    )
    .unwrap();
    assert!(l.migrated);
    assert_eq!(l.issues, vec![]);
    let c = l.config;
    assert!(c.window.close_on_outside_click && !c.artwork.show && !c.controls.show_shuffle);
    assert_eq!(c.appearance.opacity, Auto::Set(0.92));
    assert_eq!(c.appearance.backdrop, Backdrop::None);
    assert_eq!(c.appearance.accent_source, AccentSource::Custom);
    assert_eq!(c.motion.duration, 180.0);
    assert_eq!(c.controls.progress_height, Auto::Set(5.0));
}

#[test]
fn saving_keeps_comments_unknown_keys_and_order() {
    let d = Dir::new("keep");
    fs::write(
        d.file(),
        "version = 2\n\n[window]\n# my corner\nposition = \"top-left\" # nice\nfuture_option = 3\n\n[mine]\nx = 1\n",
    )
    .unwrap();
    let (mut store, l) = Store::open(d.file());
    let mut cfg = l.config;
    cfg.window.position = Position::Center;
    store.save(&cfg).unwrap();
    let text = fs::read_to_string(d.file()).unwrap();
    assert!(text.contains("# my corner\nposition = \"center\" # nice\nfuture_option = 3"), "{text}");
    assert!(text.contains("[mine]\nx = 1"));
    assert_eq!(parse(&text).unwrap().config, cfg);
}

#[test]
fn first_start_creates_a_file_and_edits_are_noticed() {
    let d = Dir::new("poll");
    let (mut store, l) = Store::open(d.file());
    assert_eq!(l.config, Config::default());
    assert!(d.file().exists());
    assert!(store.poll().is_none());
    let edit = |from: &str, to: &str| {
        let t = fs::read_to_string(d.file()).unwrap().replace(from, to);
        fs::write(d.file(), t).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        fs::File::options().write(true).open(d.file()).unwrap().set_modified(later).unwrap();
    };
    edit("compact = false", "compact = true");
    assert!(store.poll().unwrap().unwrap().config.appearance.compact);
    edit("compact = true", "compact = = ");
    assert!(store.poll().unwrap().is_err());
    assert!(store.poll().is_none(), "reported once");
}

#[test]
fn broken_files_are_backed_up_not_destroyed() {
    let d = Dir::new("broken");
    fs::write(d.file(), "this is [not toml").unwrap();
    let (_, l) = Store::open(d.file());
    assert_eq!(l.config, Config::default());
    assert_eq!(l.issues.len(), 1);
    assert_eq!(fs::read_to_string(d.file()).unwrap(), "this is [not toml");
    assert_eq!(fs::read_to_string(d.0.join("config.invalid.toml")).unwrap(), "this is [not toml");
}

#[test]
fn newer_files_are_not_rejected() {
    let l = parse("version = 99\n[appearance]\ncompact = true\n").unwrap();
    assert!(l.config.appearance.compact);
    assert_eq!(l.issues.len(), 1);
}

/// `docs/config.example.toml` shows every setting as it is now.
/// Run with `UPDATE_DOCS=1` to refresh it.
#[test]
fn the_documented_example_is_current() {
    // Cargo runs tests from the project folder.
    let file = "docs/config.example.toml";
    let now = render(&Config::default());
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::write(file, &now).unwrap();
    }
    assert_eq!(std::fs::read_to_string(file).unwrap().replace("\r\n", "\n"), now);
}
