//! Operates the real settings window through its accessibility tree.

use std::path::Path;

use egui::{
    Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect,
    accesskit::{Node, Role},
    vec2,
};
use spark_mediaflyout::{
    config::*,
    flyout::Desktop,
    media::Player,
    settings::{Ask, Panel},
    ui::fonts,
};

struct Rig {
    ctx: Context,
    cfg: Config,
    player: Player,
    panel: Panel,
    time: f64,
    nodes: Vec<Node>,
    asks: Vec<Ask>,
}

impl Rig {
    fn new(section: &str) -> Self {
        let cfg = Config::default();
        let ctx = Context::default();
        fonts::install(&ctx, &cfg);
        ctx.enable_accesskit();
        let mut panel = Panel::default();
        panel.show_section(section);
        let player = Player::new(&cfg, None);
        let mut rig = Self { ctx, cfg, player, panel, time: 1.0, nodes: vec![], asks: vec![] };
        rig.settle();
        rig
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.1;
        let input = RawInput {
            // Tall enough to show every page without scrolling.
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 3200.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let (panel, cfg, player, asks) = (&mut self.panel, &mut self.cfg, &mut self.player, &mut self.asks);
        let mut out = self.ctx.run_ui(input, |ui| {
            asks.extend(panel.show(ui, cfg, player, &Desktop::default(), Path::new("config.toml")));
        });
        out.textures_delta.clear();
        if let Some(u) = out.platform_output.accesskit_update {
            self.nodes = u.nodes.into_iter().map(|n| n.1).collect();
        }
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    fn all(&self, role: Role, label: &str) -> Vec<Pos2> {
        let mut v: Vec<Pos2> = self
            .nodes
            .iter()
            .filter(|n| n.role() == role && !n.is_disabled() && n.label().is_some_and(|l| l.starts_with(label)))
            .filter_map(|n| n.bounds())
            .map(|b| Pos2::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
            .collect();
        v.sort_by(|a, b| a.y.total_cmp(&b.y));
        v
    }

    fn find(&self, role: Role, label: &str) -> Pos2 {
        *self.all(role, label).first().unwrap_or_else(|| {
            let have: Vec<_> = self.nodes.iter().filter(|n| n.role() == role).map(|n| n.label()).collect();
            panic!("no {role:?} \"{label}\" in {have:?}")
        })
    }

    fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
        self.settle();
    }

    fn type_text(&mut self, s: &str) {
        self.frame(vec![Event::Text(s.into())]);
        self.settle();
    }
}

/// Settings that others switch off until these are set.
fn unlock(cfg: &mut Config, f: &Field) {
    if (f.active)(cfg) {
        return;
    }
    for other in FIELDS {
        let before = cfg.clone();
        let options: Vec<Value> = match other.control {
            Control::Toggle => vec![Value::Bool(true), Value::Bool(false)],
            Control::Choice(o) => o.iter().map(|o| Value::Str(o.0.into())).collect(),
            _ => vec![],
        };
        for v in options {
            (other.set)(cfg, &v).unwrap();
            if (f.active)(cfg) {
                return;
            }
        }
        *cfg = before;
    }
    panic!("{} can never be used", f.path());
}

#[test]
fn every_setting_can_be_changed_and_reset() {
    for f in FIELDS.iter().filter(|f| spark_mediaflyout::settings::applies(f)) {
        let mut r = Rig::new(f.section);
        unlock(&mut r.cfg, f);
        r.settle();
        let before = (f.get)(&r.cfg);
        let path = f.path();
        match f.control_for(&r.cfg) {
            Control::Toggle => r.click(r.find(Role::Switch, f.label)),
            Control::Slider { min, max, .. } => {
                let low = before.as_num().is_some_and(|v| v < (min + max) / 2.0);
                r.click(r.find(Role::Slider, f.label) + vec2(if low { 40.0 } else { -40.0 }, 0.0));
            }
            Control::Choice(options) => {
                let other = options.iter().find(|o| o.0 != before.as_str()).unwrap();
                if let Some(&at) = r.all(Role::ComboBox, f.label).first() {
                    r.click(at);
                    r.click(r.find(Role::MenuItemRadio, other.1));
                } else {
                    // Options of different settings can share a name, so
                    // search for this one alone.
                    let at = r.all(Role::RadioButton, other.1);
                    for at in at {
                        let saved = r.cfg.clone();
                        r.click(at);
                        if (f.get)(&r.cfg) != before {
                            break;
                        }
                        r.cfg = saved;
                        r.settle();
                    }
                }
            }
            Control::Color { .. } => {
                r.click(r.find(Role::ColorWell, f.label));
                r.click(r.find(Role::Slider, "Saturation and brightness") + vec2(50.0, -40.0));
            }
            Control::Hotkey => {
                r.click(r.find(Role::Button, f.label));
                assert!(r.panel.capturing(), "{path}");
                r.press(Key::F9, Modifiers::CTRL);
                assert!(!r.panel.capturing(), "{path}");
                assert_eq!((f.get)(&r.cfg).as_str(), "Ctrl+F9", "{path}");
            }
            Control::Text { .. } => {
                r.click(r.find(Role::TextInput, f.label));
                r.type_text("abc");
            }
            Control::List { .. } => {
                r.click(r.find(Role::TextInput, f.label));
                r.type_text("Some Player");
                r.press(Key::Enter, Modifiers::NONE);
                let Value::List(l) = (f.get)(&r.cfg) else { panic!() };
                assert!(l.contains(&"some player".to_owned()), "{path}: {l:?}");
            }
            Control::Order(options) => {
                r.click(r.find(Role::ListItem, options[0].1));
                r.press(Key::ArrowRight, Modifiers::NONE);
            }
        }
        assert_ne!((f.get)(&r.cfg), before, "{path} did not change");
        // What the window wrote survives the file.
        let loaded = parse(&render(&r.cfg)).unwrap();
        assert!(loaded.issues.is_empty(), "{path}: {:?}", loaded.issues);
        assert_eq!(loaded.config, r.cfg, "{path}");

        // Reset this page, then take it back.
        let changed = r.cfg.clone();
        r.press(Key::Escape, Modifiers::NONE);
        r.click(r.find(Role::Button, "Reset page"));
        assert_eq!((f.get)(&r.cfg), f.default(), "{path} did not reset");
        r.click(r.find(Role::Button, "Undo"));
        assert_eq!(r.cfg, changed, "{path} was not restored");
    }
}

#[test]
fn designs_are_previewed_before_they_are_used() {
    let mut r = Rig::new("");
    for &d in &Design::ALL[1..] {
        let before = r.cfg.general.design;
        r.click(r.find(Role::RadioButton, &format!("{}:", d.label())));
        assert_eq!(r.cfg.general.design, before);
        r.click(r.find(Role::Button, "Use this design"));
        assert_eq!(r.cfg.general.design, d);
    }
    r.click(r.find(Role::Switch, "Compact"));
    assert!(r.cfg.appearance.compact);
    r.click(r.find(Role::RadioButton, "Dark"));
    assert_eq!(r.cfg.appearance.theme, ThemeMode::Dark);
}

#[test]
fn search_the_file_buttons_and_a_full_reset() {
    let mut r = Rig::new("general");
    r.press(Key::F, Modifiers::COMMAND | Modifiers::CTRL);
    r.type_text("crossfade");
    assert!(r.all(Role::Switch, "Start with").is_empty());
    r.press(Key::Escape, Modifiers::NONE);
    assert!(!r.all(Role::Switch, "Start with").is_empty());

    let mut r = Rig::new("advanced");
    for b in ["Open file", "Open folder", "Import", "Export", "Show flyout"] {
        r.click(r.find(Role::Button, b));
    }
    assert_eq!(r.asks.len(), 5, "{:?}", r.asks);
    r.cfg.general.design = Design::ALL[3];
    r.cfg.appearance.opacity = Auto::Set(0.5);
    let before = r.cfg.clone();
    r.settle();
    r.click(r.find(Role::Button, "Reset everything"));
    assert_eq!(r.cfg, before, "asks first");
    r.click(r.find(Role::Button, "Reset every setting"));
    assert_eq!(r.cfg, Config::default());
    r.click(r.find(Role::Button, "Undo"));
    assert_eq!(r.cfg, before);
}

#[test]
fn sliders_take_typed_values() {
    let mut r = Rig::new("appearance");
    r.click(r.find(Role::Button, "Scale: "));
    r.type_text("1,37");
    r.press(Key::Enter, Modifiers::NONE);
    assert!((r.cfg.appearance.scale - 1.37).abs() < 1e-6, "{}", r.cfg.appearance.scale);
}

impl Rig {
    fn button(&mut self, at: Pos2, pressed: bool) {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        self.frame(vec![Event::PointerButton { pos: at, button, pressed, modifiers }]);
    }

    /// Drags from `at` through `steps` and returns the value after each one.
    fn drag(&mut self, f: &Field, at: Pos2, steps: &[egui::Vec2]) -> Vec<Value> {
        self.frame(vec![Event::PointerMoved(at)]);
        self.button(at, true);
        let mut seen = vec![];
        for &s in steps {
            self.frame(vec![Event::PointerMoved(at + s)]);
            // Anything the change adds to the page is there a frame later.
            self.frame(vec![]);
            seen.push((f.get)(&self.cfg));
        }
        self.button(at + *steps.last().unwrap(), false);
        self.settle();
        seen
    }
}

/// A drag keeps hold while the page around it changes: the first change adds
/// "Reset page" and the setting's own reset button, going back removes them.
#[test]
fn a_drag_holds_until_the_button_is_released() {
    let mut lost = vec![];
    for f in FIELDS.iter().filter(|f| spark_mediaflyout::settings::applies(f)) {
        let mut r = Rig::new(f.section);
        unlock(&mut r.cfg, f);
        r.settle();
        let (at, steps) = match f.control {
            Control::Slider { .. } => {
                let x = [-30.0, 30.0, -45.0, 45.0, -60.0, 60.0];
                (r.find(Role::Slider, f.label), x.map(|x| vec2(x, 0.0)))
            }
            Control::Color { .. } => {
                r.click(r.find(Role::ColorWell, f.label));
                let x = [-30.0, 30.0, -45.0, 45.0, -60.0, 60.0];
                (r.find(Role::Slider, "Saturation and brightness"), x.map(|x| vec2(x, x * 0.5)))
            }
            _ => continue,
        };
        let seen = r.drag(f, at, &steps);
        if seen.windows(2).any(|w| w[0] == w[1]) {
            lost.push(format!("{}: {seen:?}", f.path()));
        }
    }
    assert!(lost.is_empty(), "let go of:\n{}", lost.join("\n"));
}
