//! Drives the real flyout in every design with simulated input.

use std::hash::{DefaultHasher, Hash, Hasher};

use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use spark_mediaflyout::{
    config::*,
    flyout::{Action, Desktop, Flyout, Frame},
    media::{Playback, Player, Repeat, Session},
    ui::fonts,
};

const DESKTOP: Desktop = Desktop { dark: true, accent: egui::Color32::from_rgb(90, 160, 240), reduce_motion: false };
const AT: Pos2 = pos2(44.0, 44.0);

struct Rig {
    ctx: Context,
    cfg: Config,
    player: Player,
    flyout: Flyout,
    time: f64,
    /// Seconds since the flyout opened.
    age: f32,
    actions: Vec<Action>,
    /// Fingerprint of the last picture and of all textures so far.
    shapes: u64,
    textures: DefaultHasher,
    /// Everything written in the last picture.
    text: String,
    /// Also fingerprint the glyphs, which the font texture holds.
    glyphs: bool,
}

impl Rig {
    fn new(cfg: Config) -> Self {
        let player = Player::new(&cfg, None);
        Self::with(cfg, player)
    }

    fn with(cfg: Config, player: Player) -> Self {
        Self::build(cfg, player, false)
    }

    fn build(cfg: Config, player: Player, glyphs: bool) -> Self {
        let ctx = Context::default();
        fonts::install(&ctx, &cfg);
        let mut rig = Self {
            ctx,
            cfg,
            player,
            flyout: Flyout::new("test"),
            time: 1.0,
            age: 10.0,
            actions: Vec::new(),
            shapes: 0,
            textures: DefaultHasher::new(),
            text: String::new(),
            glyphs,
        };
        rig.settle();
        rig
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.1;
        let size = Flyout::size(&self.cfg, &DESKTOP) + vec2(88.0, 88.0);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let frame = Frame { desktop: DESKTOP, keyboard: true, age: self.age, ..Default::default() };
        let mut actions = Vec::new();
        let mut out = self.ctx.run_ui(input, |ui| {
            actions.extend(self.flyout.show(ui, AT, &self.cfg, &mut self.player, &frame));
        });
        // The set has no order of its own.
        let mut set: Vec<_> = out.textures_delta.set.iter().collect();
        set.sort_by_key(|(id, _)| format!("{id:?}"));
        for (id, delta) in set {
            // The first one holds the fonts.
            if *id != egui::TextureId::Managed(0) || self.glyphs {
                for d in delta {
                    let egui::ImageData::Color(image) = &d.image;
                    image.pixels().hash(&mut self.textures);
                }
            }
        }
        out.textures_delta.clear();
        self.actions.extend(actions);
        self.text.clear();
        for s in &out.shapes {
            if let egui::Shape::Text(t) = &s.shape {
                self.text += t.galley.text();
                self.text += "\n";
            }
        }
        let mut h = self.textures.clone();
        for p in self.ctx.tessellate(out.shapes, 1.0) {
            if let egui::epaint::Primitive::Mesh(m) = p.primitive {
                m.texture_id.hash(&mut h);
                m.indices.hash(&mut h);
                for v in &m.vertices {
                    (v.pos.x.to_bits(), v.pos.y.to_bits(), v.uv.x.to_bits(), v.uv.y.to_bits(), v.color).hash(&mut h);
                }
            }
        }
        self.shapes = h.finish();
    }

    fn settle(&mut self) {
        for _ in 0..8 {
            self.frame(vec![]);
        }
    }

    fn rect(&self, key: &str) -> Rect {
        let id = self.flyout.control(key);
        self.ctx.read_response(id).unwrap_or_else(|| panic!("{:?} has no {key}", self.cfg.general.design)).rect
    }

    fn button(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }

    fn click_at(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.button(at, true);
        self.button(at, false);
        self.settle();
    }

    fn click(&mut self, key: &str) {
        self.click_at(self.rect(key).center());
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
        self.settle();
    }

    fn session(&self) -> &Session {
        self.player.current().expect("the demo is playing")
    }
}

fn config(d: Design) -> Config {
    let mut cfg = Config::default();
    cfg.general.design = d;
    cfg
}

#[test]
fn every_design_controls_playback() {
    for &d in Design::ALL {
        let mut r = Rig::new(config(d));
        assert!(r.session().playing());
        r.click("play");
        assert_eq!(r.session().playback, Playback::Paused, "{d:?}");
        r.click("play");
        assert!(r.session().playing(), "{d:?}");

        let first = r.session().track.title.clone();
        r.click("next");
        assert_ne!(r.session().track.title, first, "{d:?}");
        r.click("previous");
        assert_eq!(r.session().track.title, first, "{d:?}");

        let was = r.session().shuffle;
        r.click("shuffle");
        assert_ne!(r.session().shuffle, was, "{d:?}");
        let mut seen = vec![r.session().repeat];
        for _ in 0..2 {
            r.click("repeat");
            seen.push(r.session().repeat);
        }
        for mode in [Repeat::Off, Repeat::All, Repeat::One] {
            assert!(seen.contains(&mode), "{d:?}: {seen:?}");
        }

        let bar = r.rect("progress");
        r.click_at(pos2(bar.left() + bar.width() * 0.5, bar.center().y));
        let f = r.session().progress();
        assert!((f - 0.5).abs() < 0.03, "{d:?} seeked to {f}");

        r.click("cover");
        assert!(!r.session().playing(), "{d:?}");

        r.click("pin");
        r.click("settings");
        r.click("close");
        assert_eq!(r.actions, [Action::Pin, Action::Settings, Action::Close], "{d:?}");
    }
}

#[test]
fn a_seek_never_shows_the_old_position() {
    use spark_mediaflyout::{media::Command, ui::text::time};
    for &d in Design::ALL {
        let mut r = Rig::new(config(d));
        r.player.command(Command::PlayPause);
        r.player.command(Command::Seek(60.0));
        r.settle();
        let old = time(60.0);
        if !r.text.contains(&old) {
            continue; // This design shows no times.
        }
        let bar = r.rect("progress");
        let at = pos2(bar.left() + bar.width() * 0.25, bar.center().y);
        r.frame(vec![Event::PointerMoved(at)]);
        r.button(at, true);
        // Times drawn before the bar may follow one frame later, at once.
        if r.text.contains(&old) {
            assert!(r.ctx.has_requested_repaint(), "{d:?} waits to show the new spot");
            r.frame(vec![]);
        }
        assert!(!r.text.contains(&old), "{d:?} while pressed:\n{}", r.text);
        // The frame that lets go is drawn before the player hears of the seek.
        r.button(at, false);
        assert!(!r.text.contains(&old), "{d:?} when let go:\n{}", r.text);
        assert!(r.ctx.has_requested_repaint(), "{d:?} waits to show the seek");
        r.frame(vec![]);
        assert!(!r.text.contains(&old), "{d:?} after:\n{}", r.text);
        let to = r.session().position;
        assert!(r.text.contains(&time(to)), "{d:?} shows {to}:\n{}", r.text);
    }
}

#[test]
fn every_design_changes_the_volume() {
    for &d in Design::ALL {
        let mut r = Rig::new(config(d));
        // Poster's slider rises from the speaker.
        if d == Design::Poster {
            r.click("speaker");
            r.settle();
        }
        let bar = r.rect("volume");
        let before = r.player.volume().unwrap();
        // Up and to the right is louder on every kind of control.
        r.frame(vec![Event::PointerMoved(bar.center())]);
        r.button(bar.center(), true);
        for i in 1..6 {
            r.frame(vec![Event::PointerMoved(bar.center() + vec2(i as f32 * 4.0, i as f32 * -4.0))]);
        }
        let middle = r.player.volume().unwrap();
        r.button(bar.center() + vec2(20.0, -20.0), false);
        r.frame(vec![Event::PointerMoved(bar.center())]);
        r.button(bar.center(), true);
        for i in 1..6 {
            r.frame(vec![Event::PointerMoved(bar.center() + vec2(i as f32 * -5.0, i as f32 * 5.0))]);
        }
        r.button(bar.center() + vec2(-25.0, 25.0), false);
        let low = r.player.volume().unwrap();
        assert!(middle != before && low < middle, "{d:?}: {before} {middle} {low}");

        let wheel = |y| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        r.frame(vec![Event::PointerMoved(AT + vec2(30.0, 30.0))]);
        r.frame(vec![wheel(1.0)]);
        r.settle();
        let v = r.player.volume().unwrap();
        assert!((v - low - 0.05).abs() < 0.001, "{d:?}: {low} then {v}");
    }
}

#[test]
fn the_volume_slider_only_opens_on_a_click() {
    let mut r = Rig::new(config(Design::Poster));
    let open = |r: &Rig| r.ctx.read_response(r.flyout.control("volume")).is_some();
    assert!(!open(&r), "open from the start");
    // A player may report its volume at any time, as when a song starts.
    r.player.set_volume(0.33);
    r.settle();
    assert!(!open(&r), "opened by a change");
    let speaker = r.rect("speaker").center();
    r.frame(vec![Event::PointerMoved(speaker)]);
    r.settle();
    assert!(!open(&r), "opened by pointing");

    r.click("speaker");
    r.settle();
    assert!(open(&r));
    r.click("mute");
    r.settle();
    assert_eq!(r.player.volume(), Some(0.0));
    assert!(open(&r), "muting closed it");
    r.click("mute");
    assert_eq!(r.player.volume(), Some(0.33));
    r.click("speaker");
    r.settle();
    assert!(!open(&r), "a second click leaves it open");

    r.click("speaker");
    r.settle();
    assert!(open(&r));
    r.age = 0.0;
    r.settle();
    assert!(!open(&r), "still open when the flyout opens again");

    r.click("speaker");
    r.settle();
    assert!(open(&r));
    let cover = AT + vec2(40.0, 120.0);
    r.button(cover, true);
    r.button(cover, false);
    r.settle();
    assert!(!open(&r), "a click elsewhere leaves it open");
}

#[test]
fn keyboard_shortcuts_work() {
    let mut r = Rig::new(config(Design::Fluent));
    r.key(Key::Space, Modifiers::NONE);
    assert!(!r.session().playing());
    let at = r.session().now();
    r.key(Key::ArrowRight, Modifiers::NONE);
    assert!((r.session().now() - at - 10.0).abs() < 0.1);
    let v = r.player.volume().unwrap();
    r.key(Key::ArrowUp, Modifiers::NONE);
    assert!(r.player.volume().unwrap() > v);
    r.key(Key::Escape, Modifiers::NONE);
    assert_eq!(r.actions, [Action::Close]);
    r.cfg.window.close_on_escape = false;
    r.key(Key::Escape, Modifiers::NONE);
    assert_eq!(r.actions.len(), 1);
}

#[test]
fn dragging_the_body_moves_the_window_only_when_allowed() {
    for &d in Design::ALL {
        for allowed in [true, false] {
            let mut cfg = config(d);
            cfg.window.draggable = allowed;
            let mut r = Rig::new(cfg);
            let at = AT + vec2(5.0, 5.0);
            r.frame(vec![Event::PointerMoved(at)]);
            r.button(at, true);
            r.frame(vec![Event::PointerMoved(at + vec2(20.0, 0.0))]);
            r.frame(vec![]);
            assert_eq!(r.actions.contains(&Action::StartDrag), allowed, "{d:?}");
        }
    }
}

/// Settings that show up in a still picture have to change it in some design.
#[test]
fn every_visual_setting_is_visible() {
    // Covered elsewhere or only noticeable over time, with the reason.
    let exempt = [
        ("general.design", "every other test"),
        ("appearance.backdrop", "needs a desktop behind it, see below"),
        ("appearance.blur_intensity", "needs a desktop behind it, see below"),
        ("appearance.scale", "applied by the window"),
        ("typography.font_file", "needs a file"),
        ("typography.marquee", "moves text that does not fit, see below"),
        ("typography.marquee_speed", "moves text that does not fit, see below"),
        ("controls.skip_seconds", "behaviour"),
        ("controls.restart_first", "behaviour"),
        ("controls.volume_target", "behaviour"),
        ("controls.volume_step", "behaviour"),
        ("controls.scroll_volume", "behaviour"),
        ("artwork.transition", "animation"),
        ("artwork.fallback", "needs a missing cover, see below"),
        ("artwork.click", "behaviour"),
        ("media.session", "choice of player"),
        ("media.preferred_player", "choice of player"),
        ("media.priority", "choice of player"),
        ("media.ignored", "choice of player"),
        ("media.refresh", "backend"),
        ("media.demo", "choice of player"),
    ];
    let base = |d: Design, change: &dyn Fn(&mut Config)| {
        let mut cfg = config(d);
        cfg.appearance.backdrop = Backdrop::None;
        change(&mut cfg);
        // Icon weights can differ only in the glyphs' pictures.
        let player = Player::new(&cfg, None);
        let mut r = Rig::build(cfg, player, true);
        r.player.command(spark_mediaflyout::media::Command::PlayPause);
        r.player.command(spark_mediaflyout::media::Command::Seek(60.0));
        r.settle();
        r.shapes
    };
    let plain: Vec<u64> = Design::ALL.iter().map(|&d| base(d, &|_| {})).collect();
    let again: Vec<u64> = Design::ALL.iter().map(|&d| base(d, &|_| {})).collect();
    assert_eq!(plain, again, "pictures are not repeatable");

    let mut dead = Vec::new();
    let visual = ["general", "appearance", "typography", "controls", "artwork", "media"];
    for f in FIELDS.iter().filter(|f| visual.contains(&f.section)) {
        let path = f.path();
        if f.section == "general" || exempt.iter().any(|(p, _)| *p == path) {
            continue;
        }
        // Only what the settings page offers for the default config.
        let values: Vec<Value> = match f.control_for(&Config::default()) {
            Control::Toggle => vec![Value::Bool(f.default() == Value::Bool(false))],
            Control::Slider { min, max, .. } => vec![Value::Num(min), Value::Num(max)],
            Control::Choice(o) => o.iter().map(|o| Value::Str(o.0.into())).filter(|v| *v != f.default()).collect(),
            Control::Color { .. } => vec![Value::Str("#12AB34".into())],
            Control::Order(o) => vec![Value::List(o.iter().rev().map(|o| o.0.to_owned()).collect())],
            _ => panic!("{path} needs a case here"),
        };
        for v in values {
            let seen = Design::ALL.iter().zip(&plain).any(|(&d, plain)| {
                base(d, &|c| {
                    if path == "appearance.accent_color" {
                        c.appearance.accent_source = AccentSource::Custom;
                    }
                    (f.set)(c, &v).expect("valid");
                }) != *plain
            });
            // Naming the design's or system's own value changes nothing.
            // Nor does switching off a wash that is off by itself.
            let off = path == "artwork.wash" && v == Value::Num(0.0);
            let same = off || ["accent_source", "font", "theme", "align"].contains(&f.key) || v == f.default();
            if !seen && !same {
                dead.push(format!("{path} = {v}"));
            }
        }
    }
    assert!(dead.is_empty(), "no visible effect: {dead:#?}");
}

#[test]
fn artwork_fallbacks_and_gliding_text_show() {
    let picture = |change: &dyn Fn(&mut Config), time: f64| {
        let mut cfg = config(Design::Fluent);
        change(&mut cfg);
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut player = Player::new(&cfg, Some(tx));
        let mut s = Session::new("x", "X");
        s.track.title = "A title far too long to fit into the flyout without some help from the marquee".into();
        player.on_event(spark_mediaflyout::media::Event::Sessions(vec![s]));
        let mut r = Rig::with(cfg, player);
        r.time += time;
        r.frame(vec![]);
        r.shapes
    };
    let a: Vec<u64> = ArtFallback::ALL.iter().map(|&f| picture(&|c| c.artwork.fallback = f, 0.0)).collect();
    assert!(a[0] != a[1] && a[1] != a[2] && a[0] != a[2]);
    assert_ne!(picture(&|_| {}, 0.0), picture(&|_| {}, 4.0), "does not glide");
    let off = |c: &mut Config| c.typography.marquee = false;
    assert_eq!(picture(&off, 0.0), picture(&off, 4.0));
    assert_ne!(picture(&|_| {}, 4.0), picture(&|c| c.typography.marquee_speed = 100.0, 4.0));
}

/// The developer overlay counts frames as they are drawn.
#[test]
fn the_overlay_shows_frames_per_second() {
    let mut cfg = config(Design::Poster);
    cfg.advanced.show_fps = true;
    let mut r = Rig::new(cfg);
    for _ in 0..30 {
        r.frame(vec![]);
    }
    // The test draws one every tenth of a second.
    assert!(r.text.contains("10 FPS  100.0 ms"), "{}", r.text);
}

/// Without dynamic colours the artwork is still used where it was asked for.
#[test]
fn artwork_colours_work_when_chosen() {
    let picture = |change: &dyn Fn(&mut Config)| {
        let mut cfg = config(Design::Poster);
        assert!(!cfg.artwork.dynamic_colors);
        cfg.appearance.backdrop = Backdrop::None;
        change(&mut cfg);
        let mut r = Rig::new(cfg);
        r.player.command(spark_mediaflyout::media::Command::PlayPause);
        r.player.command(spark_mediaflyout::media::Command::Seek(60.0));
        r.settle();
        r.shapes
    };
    let plain = picture(&|_| {});
    assert_ne!(plain, picture(&|c| c.appearance.accent_source = AccentSource::Artwork), "accent");
    assert_ne!(plain, picture(&|c| c.appearance.backdrop = Backdrop::Artwork), "backdrop");
    assert_ne!(plain, picture(&|c| c.artwork.wash = Auto::Set(1.0)), "wash");
}

/// Every icon set and weight draws, and draws differently from the others.
#[test]
fn every_icon_set_draws() {
    let picture = |change: &dyn Fn(&mut Config)| {
        let mut cfg = config(Design::Poster);
        change(&mut cfg);
        let player = Player::new(&cfg, None);
        let mut r = Rig::build(cfg, player, true);
        // Paused at a set place, so that only the icons can differ.
        r.player.command(spark_mediaflyout::media::Command::PlayPause);
        r.player.command(spark_mediaflyout::media::Command::Seek(60.0));
        r.settle();
        r.shapes
    };
    assert_eq!(picture(&|_| {}), picture(&|_| {}), "the picture is not steady");
    let mut seen = std::collections::HashMap::new();
    for &set in IconSet::ALL {
        for style in set.weights() {
            let shapes = picture(&|c| {
                c.appearance.icon_set = set;
                c.appearance.icon_style = style;
            });
            if let Some(other) = seen.insert(shapes, (set, style)) {
                panic!("{set:?} {style:?} looks like {other:?}");
            }
        }
    }
    // Bootstrap Regular is what Poster has unless told otherwise.
    assert_eq!(seen.get(&picture(&|_| {})), Some(&(IconSet::Bootstrap, IconStyle::Regular)));
    // A weight the set lacks draws as the nearest one.
    let lucide = |style| {
        picture(&|c| {
            c.appearance.icon_set = IconSet::Lucide;
            c.appearance.icon_style = style;
        })
    };
    assert_eq!(lucide(IconStyle::Bold), lucide(IconStyle::Regular));
    // Without solid icons the play button follows the weight.
    assert_ne!(picture(&|_| {}), picture(&|c| c.appearance.solid_icons = false));
}
