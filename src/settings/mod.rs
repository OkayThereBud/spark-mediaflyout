//! The settings window: a page per section of the configuration, generated
//! from the schema, and the design studio.
//!
//! Nothing here knows individual settings beyond a few conveniences, such as
//! where a page gets a heading. A setting added to the schema appears by
//! itself, with the right control, range, help text and reset button.

mod preview;
mod studio;
mod widgets;

use std::path::Path;

use egui::{
    Align, Color32, CursorIcon, Id, Key, Layout, Margin, Modifiers, Rect, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo,
    accesskit::Role, pos2, vec2,
};

use crate::{
    config::{Config, Control, DemoMode, FIELDS, Field, Issue, Rgb, SECTIONS, Section, Value},
    flyout::{Desktop, Look},
    media::Player,
    platform::Pick,
    ui::{icons, paint::alpha},
};
use preview::Preview;
use studio::Studio;
use widgets::{Edit, Kind, Scale, Skin};

/// What the settings window needs the application to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Pick(Pick),
    OpenFolder,
    OpenFile,
    OpenLog,
    ShowFlyout,
    ForgetPosition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Designs,
    Section(&'static str),
}

/// The navigation, in groups. Sections of the other system are left out.
const NAV: &[(&str, &[&str])] = &[
    ("Look", &["", "appearance", "typography", "motion", "artwork"]),
    ("Behaviour", &["general", "window", "controls", "hotkeys"]),
    ("Integration", &["media", "windows", "linux"]),
    ("System", &["advanced"]),
];

/// Headings inside long pages, by the first setting below them.
const HEADINGS: &[(&str, &str)] = &[
    ("appearance.theme", "Colour"),
    ("appearance.opacity", "Material"),
    ("appearance.corner_radius", "Shape"),
    ("appearance.scale", "Size"),
    ("window.position", "Placement"),
    ("window.always_on_top", "Focus and dismissal"),
    ("window.open_on_track_change", "Opening by itself"),
    ("controls.order", "Buttons"),
    ("controls.layout", "Button style"),
    ("controls.show_progress", "Progress"),
    ("controls.show_volume", "Volume"),
    ("controls.show_settings", "Window buttons"),
    ("artwork.show", "Cover"),
    ("artwork.wash", "Colour from the cover"),
    ("artwork.transition", "Behaviour"),
    ("media.session", "Players"),
    ("media.show_artist", "Details"),
    ("media.demo", "Source"),
    ("advanced.max_fps", "Performance"),
    ("advanced.log_level", "Log"),
    ("advanced.show_fps", "Developer"),
];

const NAV_WIDTH: f32 = 196.0;
/// The preview needs this much window to appear beside the settings.
const PREVIEW_FROM: f32 = 960.0;

fn icon(section: &str) -> char {
    match section {
        "general" => icons::POWER,
        "appearance" => icons::CIRCLE_HALF,
        "typography" => icons::TEXT_AA,
        "motion" => icons::TIMER,
        "window" => icons::APP_WINDOW,
        "hotkeys" => icons::KEYBOARD,
        "controls" => icons::SLIDERS_HORIZONTAL,
        "artwork" => icons::IMAGE,
        "media" => icons::PLUGS_CONNECTED,
        "windows" | "linux" => icons::DESKTOP,
        "advanced" => icons::WRENCH,
        _ => icons::SWATCHES,
    }
}

/// Whether a section does anything on this system.
fn here(section: &str) -> bool {
    match section {
        "windows" => cfg!(windows),
        "linux" => !cfg!(windows),
        _ => true,
    }
}

/// Whether a setting does anything on this system. Windows offers no
/// player volume, so there the volume target makes no difference.
pub fn applies(f: &Field) -> bool {
    here(f.section) && !(cfg!(windows) && f.path() == "controls.volume_target")
}

struct Toast {
    text: String,
    undo: Option<Box<Config>>,
    /// When it goes away, in egui time. Set on the first frame it shows.
    until: Option<f64>,
}

pub struct Panel {
    page: Page,
    search: String,
    issues: Vec<Issue>,
    problems: Vec<(&'static str, String)>,
    toast: Option<Toast>,
    capturing: Option<Id>,
    /// Typed but not yet added list entries.
    entry: String,
    confirm_reset: bool,
    studio: Studio,
    side: Preview,
    /// Plays the sample tracks, whatever the settings say.
    sample: Player,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            page: Page::Designs,
            search: String::new(),
            issues: Vec::new(),
            problems: Vec::new(),
            toast: None,
            capturing: None,
            entry: String::new(),
            confirm_reset: false,
            studio: Studio::default(),
            side: Preview::new("side"),
            sample: Player::new(&sample_config(&Config::default()), None),
        }
    }
}

fn sample_config(cfg: &Config) -> Config {
    let mut c = cfg.clone();
    c.media.demo = DemoMode::Always;
    c
}

/// The colour a fresh settings window is filled with.
pub fn background(d: &Desktop) -> Color32 {
    Skin::new(d.dark).bg
}

impl Panel {
    /// Reports what was wrong with a settings file.
    pub fn set_issues(&mut self, issues: Vec<Issue>) {
        self.issues = issues;
    }

    /// Reports a lasting problem, or with `None` that it is gone.
    pub fn set_problem(&mut self, key: &'static str, text: Option<String>) {
        self.problems.retain(|p| p.0 != key);
        self.problems.extend(text.map(|t| (key, t)));
    }

    pub fn show_designs(&mut self) {
        self.page = Page::Designs;
        self.search.clear();
    }

    /// Opens the page of a section, for tests and previews.
    pub fn show_section(&mut self, key: &str) {
        if let Some(s) = SECTIONS.iter().find(|s| s.key == key) {
            self.page = Page::Section(s.key);
        }
    }

    /// The window is gone; drop what belonged to it.
    pub fn closed(&mut self) {
        let Self { page, issues, problems, .. } = std::mem::take(self);
        *self = Self { page, issues, problems, ..Self::default() };
    }

    pub fn notify(&mut self, text: String) {
        self.toast = Some(Toast { text, undo: None, until: None });
    }

    pub fn imported(&mut self, before: Config, adjusted: usize) {
        let text = match adjusted {
            0 => "Settings imported".into(),
            1 => "Settings imported, one value was adjusted".into(),
            n => format!("Settings imported, {n} values were adjusted"),
        };
        self.toast = Some(Toast { text, undo: Some(Box::new(before)), until: None });
    }

    /// Whether a shortcut is being recorded. Global ones have to let go of
    /// their keys meanwhile.
    pub fn capturing(&self) -> bool {
        self.capturing.is_some()
    }

    /// Whether the sample player moved on to another track.
    pub fn tick(&mut self) -> bool {
        self.sample.tick()
    }

    pub fn show(&mut self, ui: &mut Ui, cfg: &mut Config, player: &mut Player, desktop: &Desktop, file: &Path) -> Vec<Ask> {
        let still = crate::ui::motion::Motion::new(cfg, desktop.reduce_motion).still();
        let k = Skin { quick: if still { 0.0 } else { widgets::QUICK }, ..Skin::new(desktop.dark) };
        k.apply(ui.ctx());
        self.sample.configure(&sample_config(cfg));
        let mut asks = Vec::new();
        let full = ui.ctx().content_rect();
        ui.painter().rect_filled(full, 0.0, k.bg);

        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            ui.memory_mut(|m| m.request_focus(search_id()));
        }
        let nav = full.with_max_x(NAV_WIDTH);
        ui.painter().rect_filled(nav, 0.0, k.nav);
        self.nav(&mut child(ui, nav.shrink2(vec2(12.0, 14.0)), "nav"), &k, &mut asks);

        let mut body = full.with_min_x(NAV_WIDTH);
        let before = cfg.motion.clone();
        if self.search.trim().is_empty() && self.page == Page::Designs {
            let top = self.banners(ui, &k, body);
            body.min.y = top;
            self.studio.show(&mut child(ui, body, "studio"), &k, cfg, player, &mut self.sample, desktop);
        } else {
            if full.width() >= PREVIEW_FROM {
                let side = body.with_min_x(body.right() - (body.width() * 0.46).clamp(370.0, 560.0));
                body.max.x = side.left() - 8.0;
                let stage = side.shrink2(vec2(0.0, 20.0)).with_max_x(side.right() - 20.0);
                self.side.show(ui, &k, stage, 12.0, cfg, &mut self.sample, desktop, cfg.appearance.scale, true);
                self.replay_button(ui, &k, stage);
            }
            let top = self.banners(ui, &k, body);
            body.min.y = top;
            self.page(&mut child(ui, body, "page"), &k, cfg, player, desktop, file, &mut asks);
        }
        // Show what a change to the motion settings does.
        if before != cfg.motion {
            let now = ui.input(|i| i.time);
            self.side.replay(now, before.close_animation != cfg.motion.close_animation);
        }
        self.toast(ui, &k, cfg, full.with_min_x(NAV_WIDTH));
        asks
    }

    fn replay_button(&mut self, ui: &mut Ui, k: &Skin, stage: Rect) {
        let at = Rect::from_min_size(stage.right_bottom() - vec2(36.0, 36.0), vec2(26.0, 26.0));
        let mut ui = child(ui, at, "replay");
        ui.painter().rect_filled(at, 6.0, alpha(k.bg, 0.8));
        if widgets::icon_button(&mut ui, k, icons::ARROW_COUNTER_CLOCKWISE, "Replay the animations").clicked() {
            let now = ui.input(|i| i.time);
            self.side.replay(now, true);
        }
    }

    fn nav(&mut self, ui: &mut Ui, k: &Skin, asks: &mut Vec<Ask>) {
        let width = ui.available_width();
        let found = widgets::text_field(
            ui,
            k,
            search_id(),
            "Search settings",
            &mut self.search,
            "Search",
            width,
            Some(icons::MAGNIFYING_GLASS),
        );
        if found.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.search.clear();
        }
        ui.add_space(6.0);
        let foot = ui.max_rect().with_min_y(ui.max_rect().bottom() - 34.0);
        let list = ui.available_rect_before_wrap().with_max_y(foot.top() - 8.0);
        ScrollArea::vertical().auto_shrink(false).show(&mut child(ui, list, "nav list"), |ui| {
            for (title, sections) in NAV {
                ui.add_space(10.0);
                let (at, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
                k.ty(11.5, 500.0, k.dim).draw(ui.painter(), at.shrink2(vec2(9.0, 0.0)), Align::Min, title);
                for &s in sections.iter().filter(|s| here(s)) {
                    let (page, name) = match SECTIONS.iter().find(|x| x.key == s) {
                        Some(s) => (Page::Section(s.key), s.title),
                        None => (Page::Designs, "Designs"),
                    };
                    let on = self.page == page && self.search.trim().is_empty();
                    if nav_item(ui, k, width, icon(s), name, on) {
                        self.page = page;
                        self.search.clear();
                        self.capturing = None;
                        self.confirm_reset = false;
                    }
                }
            }
        });
        let mut foot = child(ui, foot, "nav foot");
        if widgets::button(&mut foot, k, Some(icons::ARROW_SQUARE_OUT), "Show flyout", Kind::Quiet).clicked() {
            asks.push(Ask::ShowFlyout);
        }
    }

    /// Draws what is wrong above a page. Returns where the page can start.
    fn banners(&mut self, ui: &mut Ui, k: &Skin, body: Rect) -> f32 {
        let mut y = body.top();
        let mut lines: Vec<String> = self.problems.iter().map(|p| p.1.clone()).collect();
        let own = lines.len();
        lines.extend(
            self.issues
                .iter()
                .take(4)
                .map(|i| if i.path.is_empty() { i.message.clone() } else { format!("{}: {}", i.path, i.message) }),
        );
        if self.issues.len() > 4 {
            lines.push(format!("and {} more, see the log", self.issues.len() - 4));
        }
        if lines.is_empty() {
            return y;
        }
        let head = if own == 0 { "The settings file needed corrections" } else { "Something needs attention" };
        let ty = k.ty(12.5, 400.0, k.text);
        let width = body.width() - 48.0;
        let gs: Vec<_> = lines.iter().map(|l| ty.wrapped(ui.painter(), l, width - 70.0, 3)).collect();
        let height = 36.0 + gs.iter().map(|g| g.size().y + 3.0).sum::<f32>() + 8.0;
        let at = Rect::from_min_size(pos2(body.left() + 24.0, y + 18.0), vec2(width, height));
        ui.painter().rect_filled(at, 9.0, alpha(k.warn, 0.13));
        widgets::glyph(ui.painter(), at.min + vec2(20.0, 19.0), 16.0, icons::WARNING, k.warn);
        k.ty(13.0, 600.0, k.text).draw(
            ui.painter(),
            at.with_max_y(at.top() + 38.0).with_min_x(at.left() + 36.0),
            Align::Min,
            head,
        );
        y = at.top() + 36.0;
        for g in gs {
            let h = g.size().y + 3.0;
            ui.painter().galley(pos2(at.left() + 36.0, y), g, k.text);
            y += h;
        }
        if !self.issues.is_empty() {
            let x = Rect::from_min_size(at.right_top() + vec2(-34.0, 7.0), vec2(26.0, 26.0));
            if widgets::icon_button(&mut child(ui, x, "dismiss"), k, icons::X, "Dismiss").clicked() {
                self.issues.clear();
            }
        }
        at.bottom()
    }

    #[allow(clippy::too_many_arguments)]
    fn page(
        &mut self,
        ui: &mut Ui,
        k: &Skin,
        cfg: &mut Config,
        player: &Player,
        desktop: &Desktop,
        file: &Path,
        asks: &mut Vec<Ask>,
    ) {
        let query = self.search.trim().to_lowercase();
        let salt = if query.is_empty() { format!("{:?}", self.page) } else { "search".into() };
        ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, |ui| {
            egui::Frame::NONE.inner_margin(Margin { left: 28, right: 28, top: 22, bottom: 72 }).show(ui, |ui| {
                ui.set_width(ui.available_width().min(680.0));
                let look = Look::resolve(cfg, desktop, None);
                if query.is_empty() {
                    let Page::Section(key) = self.page else { return };
                    let Some(s) = SECTIONS.iter().find(|s| s.key == key) else { return };
                    self.title(ui, k, cfg, s);
                    for f in FIELDS.iter().filter(|f| f.section == key && applies(f)) {
                        if let Some(h) = HEADINGS.iter().find(|h| h.0 == f.path()) {
                            heading(ui, k, h.1);
                        }
                        self.row(ui, k, cfg, f, player, &look, asks);
                    }
                    if key == "advanced" {
                        self.file_card(ui, k, cfg, file, asks);
                    }
                } else {
                    let hits: Vec<&Field> = FIELDS.iter().filter(|f| applies(f) && matches(f, &query)).collect();
                    let text = if hits.is_empty() { "Nothing found" } else { "Search results" };
                    widgets::paragraph(ui, &k.ty(22.0, 650.0, k.text), ui.cursor().min, ui.available_width(), text);
                    ui.add_space(40.0);
                    if hits.is_empty() {
                        let text = format!("No setting matches \"{}\".", self.search.trim());
                        widgets::paragraph(ui, &k.ty(13.0, 400.0, k.dim), ui.cursor().min, ui.available_width(), &text);
                    }
                    let mut last = "";
                    for f in hits {
                        if f.section != last {
                            last = f.section;
                            heading(ui, k, SECTIONS.iter().find(|s| s.key == last).map_or("", |s| s.title));
                        }
                        self.row(ui, k, cfg, f, player, &look, asks);
                    }
                }
            });
        });
    }

    fn title(&mut self, ui: &mut Ui, k: &Skin, cfg: &mut Config, s: &Section) {
        let width = ui.available_width();
        let changed = FIELDS.iter().any(|f| f.section == s.key && (f.get)(cfg) != f.default());
        let g = k.ty(13.0, 400.0, k.dim).wrapped(ui.painter(), s.doc, width - 20.0, 3);
        let (at, _) = ui.allocate_exact_size(vec2(width, 34.0 + g.size().y + 8.0), Sense::hover());
        k.ty(22.0, 650.0, k.text).draw(ui.painter(), at.with_max_y(at.top() + 30.0), Align::Min, s.title);
        ui.painter().galley(at.min + vec2(0.0, 34.0), g, k.dim);
        if changed {
            let w = widgets::button_width(ui, k, None, "Reset page");
            let at = Rect::from_min_size(pos2(at.right() - w, at.top()), vec2(w, widgets::HEIGHT));
            if widgets::button(&mut child(ui, at, "reset page"), k, None, "Reset page", Kind::Bare).clicked() {
                let before = cfg.clone();
                for f in FIELDS.iter().filter(|f| f.section == s.key) {
                    // Defaults are valid by construction.
                    let _ = (f.set)(cfg, &f.default());
                }
                self.toast = Some(Toast { text: format!("{} reset", s.title), undo: Some(Box::new(before)), until: None });
            }
        }
    }

    /// One setting: name and explanation on the left, control on the right.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut Ui,
        k: &Skin,
        cfg: &mut Config,
        f: &'static Field,
        player: &Player,
        look: &Look,
        asks: &mut Vec<Ask>,
    ) {
        let active = (f.active)(cfg);
        let path = f.path();
        let width = ui.available_width();
        let value = (f.get)(cfg);
        let shown = f.shown(cfg);
        let ctl = f.control_for(cfg);
        let wide = match ctl {
            Control::List { .. } | Control::Order(_) | Control::Text { .. } => true,
            // Not enough room for both beside each other.
            Control::Slider { .. } => width < 430.0,
            _ => false,
        };
        // The reset button has its place whether it shows or not.
        const RESET: f32 = 30.0;
        let control = match ctl {
            Control::Toggle => 40.0,
            Control::Slider { auto, .. } => {
                if auto {
                    252.0
                } else {
                    220.0
                }
            }
            Control::Choice(o) if widgets::fits_segments(ui, k, o) => {
                o.iter().map(|o| o.1.len() as f32 * 7.0 + 22.0).sum::<f32>().min(254.0)
            }
            Control::Choice(_) => 170.0,
            Control::Color { auto } => {
                if auto {
                    166.0
                } else {
                    112.0
                }
            }
            Control::Hotkey => 180.0,
            _ => 0.0,
        };
        let room = if wide { width - RESET } else { width - control - RESET - 14.0 };
        let name = k.ty(13.5, 500.0, k.text).wrapped(ui.painter(), f.label, room, 2);
        let doc = k.ty(12.0, 400.0, k.dim).wrapped(ui.painter(), f.doc, room, 8);
        let text = name.size().y + 3.0 + doc.size().y;
        let (at, _) = ui.allocate_exact_size(vec2(width, text.max(widgets::HEIGHT) + 20.0), Sense::hover());
        let fade = if active { 1.0 } else { 0.42 };
        let top = at.center().y - text * 0.5;
        let below = top + name.size().y + 3.0;
        ui.painter().galley_with_override_text_color(pos2(at.left(), top), name, alpha(k.text, fade));
        ui.painter().galley_with_override_text_color(pos2(at.left(), below), doc, alpha(k.dim, fade));

        let changed = value != f.default();
        if changed && f.section != "general" || changed && f.key != "design" {
            let r = Rect::from_center_size(pos2(at.right() - 11.0, at.center().y), vec2(26.0, 26.0));
            if widgets::icon_button(&mut child(ui, r, &path), k, icons::ARROW_COUNTER_CLOCKWISE, "Back to the default").clicked()
            {
                let _ = (f.set)(cfg, &f.default());
                if f.key == "remember_position" {
                    asks.push(Ask::ForgetPosition);
                }
                return;
            }
        }

        let mut new = None;
        let draw = |ui: &mut Ui| {
            if !active {
                ui.disable();
            }
            new = self.control(ui, k, f, ctl, &shown, player, look, asks);
        };
        // Its own fixed id: ids counted from the top of the page would change
        // when a reset button appears, and a drag would lose its control.
        let b = UiBuilder::new().scope_id(Id::unique(("control", &path)));
        if wide {
            ui.scope_builder(b, draw);
            ui.add_space(12.0);
        } else {
            let r = Rect::from_min_max(at.min, pos2(at.right() - RESET, at.bottom()));
            ui.scope_builder(b.max_rect(r).layout(Layout::right_to_left(Align::Center)), draw);
        }
        if let Some(v) = new {
            match (f.set)(cfg, &v) {
                Ok(_) if f.key == "remember_position" && v == Value::Bool(false) => asks.push(Ask::ForgetPosition),
                Ok(_) => {}
                Err(e) => self.toast = Some(Toast { text: e, undo: None, until: None }),
            }
        }
        let y = ui.cursor().top();
        ui.painter().hline(at.x_range(), y, egui::Stroke::new(1.0, k.line));
    }

    /// The control for a setting. Returns the new value if it was changed.
    #[allow(clippy::too_many_arguments)]
    fn control(
        &mut self,
        ui: &mut Ui,
        k: &Skin,
        f: &'static Field,
        ctl: Control,
        value: &Value,
        player: &Player,
        look: &Look,
        asks: &mut Vec<Ask>,
    ) -> Option<Value> {
        match ctl {
            Control::Toggle => {
                let mut on = *value == Value::Bool(true);
                widgets::switch(ui, k, f.label, &mut on).then_some(Value::Bool(on))
            }
            Control::Slider { min, max, step, unit, auto } => {
                let s = Scale { min, max, step, unit };
                let own = resolved(&f.path(), look);
                let is_auto = value.is_auto();
                let start = value.as_num().or(own).unwrap_or(min);
                let mut v = start;
                let mut out = None;
                // Laid out from the right, except below its text.
                let width = if ui.layout().is_horizontal() { 200.0 } else { ui.available_width().min(260.0) };
                let mut chip = |ui: &mut Ui| {
                    if auto && widgets::auto_chip(ui, k, f.label, is_auto) {
                        out = Some(if is_auto { Value::Num(s.snap(start)) } else { Value::Str("auto".into()) });
                    }
                };
                let mut moved = false;
                if ui.layout().is_horizontal() {
                    chip(ui);
                    ui.add_space(if auto { 8.0 } else { 0.0 });
                    moved = widgets::slider(ui, k, f.label, &mut v, &s, width, is_auto);
                } else {
                    ui.horizontal(|ui| {
                        moved = widgets::slider(ui, k, f.label, &mut v, &s, width, is_auto);
                        ui.add_space(8.0);
                        chip(ui);
                    });
                }
                if moved { Some(Value::Num(v)) } else { out }
            }
            Control::Choice(options) => {
                let picked = if widgets::fits_segments(ui, k, options) {
                    widgets::segmented(ui, k, options, value.as_str())
                } else {
                    widgets::dropdown(ui, k, f.label, options, value.as_str())
                };
                picked.map(|p| Value::Str(p.into()))
            }
            Control::Color { auto } => {
                let is_auto = value.is_auto();
                let mut out = None;
                if auto {
                    if widgets::auto_chip(ui, k, f.label, is_auto) {
                        out = Some(Value::Str(if is_auto { Rgb::from(look.panel).to_string() } else { "auto".into() }));
                    }
                    ui.add_space(8.0);
                }
                let mut c = Rgb::parse(value.as_str()).map_or(look.panel, |c| Color32::from_rgb(c.0, c.1, c.2));
                if widgets::color(ui, k, f.label, &mut c) {
                    out = Some(Value::Str(Rgb::from(c).to_string()));
                }
                out
            }
            Control::Hotkey => {
                // Drawn from the right: the field first, then its clear button.
                let mut out = None;
                let b = UiBuilder::new()
                    .max_rect(ui.max_rect().with_min_x(ui.max_rect().right() - 180.0))
                    .layout(Layout::right_to_left(Align::Center));
                ui.scope_builder(b, |ui| {
                    out = widgets::hotkey(ui, k, f.label, value.as_str(), &mut self.capturing);
                });
                out.map(Value::Str)
            }
            Control::Text { hint } => {
                let mut text = value.as_str().to_owned();
                let mut changed = false;
                ui.horizontal(|ui| {
                    let browse = f.key == "font_file";
                    let w = (ui.available_width() - if browse { 120.0 } else { 0.0 }).min(360.0);
                    changed = widgets::text_field(ui, k, Id::unique(f.path()), f.label, &mut text, hint, w, None).changed();
                    if browse {
                        ui.add_space(8.0);
                        if widgets::button(ui, k, Some(icons::FOLDER_OPEN), "Browse", Kind::Quiet).clicked() {
                            asks.push(Ask::Pick(Pick::Font));
                        }
                    }
                });
                if f.key == "preferred_player"
                    && let Some(name) = suggestions(ui, k, player, std::slice::from_ref(&text))
                {
                    return Some(Value::Str(name));
                }
                changed.then_some(Value::Str(text))
            }
            Control::List { hint } => {
                let Value::List(mut list) = value.clone() else { return None };
                let items: Vec<_> = list.iter().map(|s| (s.clone(), s.clone())).collect();
                let edit = widgets::chips(ui, k, Id::unique(f.path()), &items, true);
                if !items.is_empty() {
                    ui.add_space(8.0);
                }
                let mut add = None;
                ui.horizontal(|ui| {
                    let id = Id::unique((f.path(), "add"));
                    // One buffer is enough: only one field has the focus.
                    let focused = ui.memory(|m| m.has_focus(id));
                    let mut text = if focused { self.entry.clone() } else { String::new() };
                    let e = widgets::text_field(ui, k, id, f.label, &mut text, hint, 200.0, Some(icons::PLUS));
                    if e.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        add = Some(self.entry.trim().to_lowercase());
                        self.entry.clear();
                        e.request_focus();
                    } else if focused {
                        self.entry = text;
                    } else if e.has_focus() {
                        self.entry.clear();
                    }
                });
                let add = suggestions(ui, k, player, &list).or(add);
                if let Some(name) = add.filter(|n| !n.is_empty() && !list.contains(n)) {
                    list.push(name);
                    return Some(Value::List(list));
                }
                apply(edit?, &mut list);
                Some(Value::List(list))
            }
            Control::Order(options) => {
                let Value::List(mut list) = value.clone() else { return None };
                let label = |key: &String| options.iter().find(|o| o.0 == key).map_or(key.clone(), |o| o.1.to_owned());
                let items: Vec<_> = list.iter().map(|s| (s.clone(), label(s))).collect();
                apply(widgets::chips(ui, k, Id::unique(f.path()), &items, false)?, &mut list);
                Some(Value::List(list))
            }
        }
    }

    /// Everything about the file itself, at the end of the advanced page.
    fn file_card(&mut self, ui: &mut Ui, k: &Skin, cfg: &mut Config, file: &Path, asks: &mut Vec<Ask>) {
        heading(ui, k, "Settings file");
        let width = ui.available_width();
        let intro = "Every setting is in this file, with comments. Edits made there apply as soon as it is saved.";
        let h = widgets::paragraph(ui, &k.ty(12.0, 400.0, k.dim), ui.cursor().min + vec2(0.0, 8.0), width, intro);
        ui.add_space(h + 16.0);
        let path = file.to_string_lossy();
        let h = widgets::paragraph(ui, &k.ty(12.5, 500.0, k.text), ui.cursor().min, width, &path);
        ui.add_space(h + 12.0);
        let row = |ui: &mut Ui, buttons: &[(char, &str, Ask, bool)], asks: &mut Vec<Ask>| {
            let (left, limit) = (ui.cursor().left(), ui.max_rect().right());
            let mut at = ui.cursor().min;
            for (icon, label, ask, on) in buttons {
                let w = widgets::button_width(ui, k, Some(*icon), label);
                if at.x > left && at.x + w > limit {
                    at = pos2(left, at.y + widgets::HEIGHT + 8.0);
                }
                let r = Rect::from_min_size(at, vec2(w, widgets::HEIGHT));
                at.x += w + 8.0;
                ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                    ui.add_enabled_ui(*on, |ui| {
                        if widgets::button(ui, k, Some(*icon), label, Kind::Quiet).clicked() {
                            asks.push(*ask);
                        }
                    });
                });
            }
        };
        row(
            ui,
            &[
                (icons::ARROW_SQUARE_OUT, "Open file", Ask::OpenFile, true),
                (icons::FOLDER_OPEN, "Open folder", Ask::OpenFolder, true),
                (icons::DOWNLOAD_SIMPLE, "Import", Ask::Pick(Pick::Import), true),
                (icons::UPLOAD_SIMPLE, "Export", Ask::Pick(Pick::Export), true),
                (icons::INFO, "Open log", Ask::OpenLog, cfg.advanced.log_to_file),
            ],
            asks,
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if !self.confirm_reset {
                let r = ui.add_enabled_ui(*cfg != Config::default(), |ui| {
                    widgets::button(ui, k, Some(icons::ARROW_COUNTER_CLOCKWISE), "Reset everything", Kind::Quiet)
                });
                self.confirm_reset = r.inner.clicked();
            } else {
                if widgets::button(ui, k, None, "Reset every setting", Kind::Primary).clicked() {
                    let before = std::mem::take(cfg);
                    self.toast =
                        Some(Toast { text: "Every setting was reset".into(), undo: Some(Box::new(before)), until: None });
                    self.confirm_reset = false;
                }
                if widgets::button(ui, k, None, "Cancel", Kind::Bare).clicked() {
                    self.confirm_reset = false;
                }
            }
        });
        ui.add_space(20.0);
        let about = format!(
            "Version {}, free software under the GNU GPL 3. Source: {}. Fonts are under the SIL Open Font License. Icons are Phosphor, Fluent, Tabler and Bootstrap under MIT, Lucide under ISC and Material Symbols under Apache 2.0.",
            env!("CARGO_PKG_VERSION"),
            env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://")
        );
        let h = widgets::paragraph(ui, &k.ty(12.0, 400.0, k.dim), ui.cursor().min, width, &about);
        ui.add_space(h);
    }

    /// A short message over the bottom of the window.
    fn toast(&mut self, ui: &mut Ui, k: &Skin, cfg: &mut Config, body: Rect) {
        let Some(t) = &mut self.toast else { return };
        let now = ui.input(|i| i.time);
        let until = *t.until.get_or_insert(now + if t.undo.is_some() { 9.0 } else { 5.0 });
        if now >= until {
            self.toast = None;
            return;
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(until - now));
        let undoable = t.undo.is_some();
        let ty = k.ty(13.0, 500.0, k.bg);
        let g = ty.wrapped(ui.painter(), &t.text, body.width() - 180.0, 3);
        let size = vec2(g.size().x + if undoable { 110.0 } else { 62.0 }, g.size().y.max(20.0) + 22.0);
        let at = Rect::from_center_size(pos2(body.center().x, body.bottom() - 20.0 - size.y * 0.5), size);
        let mut gone = false;
        let inner = egui::Area::new(Id::unique("toast")).order(egui::Order::Foreground).fixed_pos(at.min).show(ui.ctx(), |ui| {
            let (at, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(at, 9.0, k.text);
            ui.painter().galley(pos2(at.left() + 16.0, at.center().y - g.size().y * 0.5), g, k.bg);
            // Light on dark instead of dark on light, or the reverse.
            let inverse = Skin { text: k.bg, dim: crate::ui::paint::mix(k.bg, k.text, 0.35), ..*k };
            let mut undo = false;
            if undoable {
                let r = Rect::from_center_size(pos2(at.right() - 66.0, at.center().y), vec2(60.0, widgets::HEIGHT));
                undo = widgets::button(&mut child(ui, r, "undo"), &inverse, None, "Undo", Kind::Bare).clicked();
            }
            let r = Rect::from_center_size(pos2(at.right() - 20.0, at.center().y), vec2(26.0, 26.0));
            gone = widgets::icon_button(&mut child(ui, r, "close toast"), &inverse, icons::X, "Dismiss").clicked();
            undo
        });
        if inner.inner {
            if let Some(before) = t.undo.take() {
                *cfg = *before;
            }
            gone = true;
        }
        if gone {
            self.toast = None;
        }
    }
}

fn search_id() -> Id {
    Id::unique("settings search")
}

/// A part of the window with its own layout, starting at the top left.
fn child(ui: &mut Ui, rect: Rect, salt: &str) -> Ui {
    let mut c = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(salt).layout(Layout::top_down(Align::Min)));
    c.set_clip_rect(rect.expand(4.0).intersect(ui.clip_rect()));
    c
}

fn nav_item(ui: &mut Ui, k: &Skin, width: f32, icon: char, name: &str, on: bool) -> bool {
    let (at, r) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, name));
    let h = ui.ctx().animate_bool_with_time(r.id, r.hovered(), k.quick);
    let fill = if on { 0.1 } else { 0.05 * h };
    ui.painter().rect_filled(at, 7.0, alpha(k.text, fill));
    let c = if on { k.text } else { crate::ui::paint::mix(k.dim, k.text, 0.4 + 0.6 * h) };
    widgets::glyph(ui.painter(), pos2(at.left() + 18.0, at.center().y), 16.0, icon, if on { k.accent } else { c });
    k.ty(13.0, if on { 600.0 } else { 450.0 }, c).draw(ui.painter(), at.with_min_x(at.left() + 34.0), Align::Min, name);
    if r.has_focus() {
        ui.painter().rect_stroke(at, 7.0, egui::Stroke::new(2.0, k.accent), egui::StrokeKind::Inside);
    }
    r.clicked()
}

fn heading(ui: &mut Ui, k: &Skin, text: &str) {
    let (at, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    k.ty(14.5, 650.0, k.text).draw(ui.painter(), at.with_min_y(at.bottom() - 26.0), Align::Min, text);
}

/// Every word of the query has to appear somewhere in the setting's texts.
fn matches(f: &Field, query: &str) -> bool {
    let section = SECTIONS.iter().find(|s| s.key == f.section).map_or("", |s| s.title);
    let options = match f.control {
        Control::Choice(o) | Control::Order(o) => o.iter().map(|o| o.1).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    };
    let text = format!("{section} {} {} {} {options}", f.label, f.doc, f.key).to_lowercase();
    query.split_whitespace().all(|w| text.contains(w))
}

fn apply(e: Edit, list: &mut Vec<String>) {
    match e {
        Edit::Move(from, to) => {
            let x = list.remove(from);
            list.insert(to, x);
        }
        Edit::Remove(i) => {
            list.remove(i);
        }
    }
}

/// Offers the names of players that are open right now.
fn suggestions(ui: &mut Ui, k: &Skin, player: &Player, have: &[String]) -> Option<String> {
    let mut names: Vec<String> = player.sessions().map(|s| s.app.to_lowercase()).collect();
    names.dedup();
    names.retain(|n| !n.is_empty() && !have.contains(n));
    if names.is_empty() {
        return None;
    }
    ui.add_space(8.0);
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for n in names {
            if widgets::button(ui, k, Some(icons::PLUS), &n, Kind::Bare).on_hover_text("Open right now").clicked() {
                out = Some(n);
            }
        }
    });
    out
}

/// What the design uses while a setting is on automatic.
fn resolved(path: &str, l: &Look) -> Option<f64> {
    Some(f64::from(match path {
        "appearance.opacity" => l.opacity,
        "appearance.corner_radius" => l.radius,
        "appearance.border_width" => l.border,
        "appearance.shadow" => l.shadow,
        "appearance.width" => l.width,
        "appearance.padding" => l.pad,
        "typography.weight" => l.title_weight,
        "controls.button_size" => l.button_size,
        "controls.button_spacing" => l.button_gap,
        "controls.progress_height" => l.bar_height,
        "artwork.size" => l.art_size,
        "artwork.corner_radius" => l.art_radius,
        "artwork.shadow" => l.art_shadow,
        "artwork.wash" => l.wash,
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_can_be_reached() {
        let listed: Vec<&str> = NAV.iter().flat_map(|n| n.1.iter().copied()).collect();
        for s in SECTIONS {
            assert!(listed.contains(&s.key), "{} has no page", s.key);
        }
        for (path, _) in HEADINGS {
            assert!(crate::config::field(path).is_some(), "{path} does not exist");
        }
        let look = Look::resolve(&Config::default(), &Desktop::default(), None);
        for f in FIELDS {
            if let Control::Slider { auto: true, .. } = f.control {
                assert!(resolved(&f.path(), &look).is_some(), "{} has no automatic value", f.path());
            }
        }
    }

    #[test]
    fn search_finds_settings_by_any_word() {
        let find = |q: &str| FIELDS.iter().filter(|f| matches(f, q)).map(Field::path).collect::<Vec<_>>();
        assert!(find("spotify").contains(&"windows.crop_spotify_artwork".to_owned()));
        assert!(find("corner cover").contains(&"artwork.corner_radius".to_owned()));
        assert!(find("xyzzy").is_empty());
    }
}
