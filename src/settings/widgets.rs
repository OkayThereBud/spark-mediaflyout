//! The settings window's own controls. They share one height, one radius and
//! one focus ring, and all of them work from the keyboard.

use egui::{
    Align, Align2, Color32, CursorIcon, EventFilter, FontId, Id, Key, Margin, Painter, Popup, PopupCloseBehavior, Rect, Response,
    Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

use crate::ui::{
    fonts, icons,
    paint::{self, alpha, mix, rgb},
    text::{self, Type},
};

pub const HEIGHT: f32 = 30.0;
const RADIUS: f32 = 7.0;
/// Seconds hover and toggle transitions take.
pub const QUICK: f32 = 0.11;

/// Colours of the settings window.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub dark: bool,
    pub bg: Color32,
    pub nav: Color32,
    /// Fields and raised parts.
    pub raised: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub warn: Color32,
    /// Seconds small transitions take; 0 when motion is reduced.
    pub quick: f32,
}

impl Skin {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: rgb(0x18191B),
                nav: rgb(0x121314),
                raised: rgb(0x27292C),
                text: rgb(0xECEDEE),
                dim: rgb(0x9DA1A6),
                line: rgb(0x2A2C2F),
                accent: rgb(0x5AB0FF),
                on_accent: rgb(0x061726),
                warn: rgb(0xF0B44C),
                quick: QUICK,
            }
        } else {
            Self {
                dark,
                bg: rgb(0xFBFBFA),
                nav: rgb(0xF1F1EF),
                raised: rgb(0xFFFFFF),
                text: rgb(0x1C1D1F),
                dim: rgb(0x62666C),
                line: rgb(0xE2E2DF),
                accent: rgb(0x0B63CE),
                on_accent: rgb(0xFFFFFF),
                warn: rgb(0x9A6200),
                quick: QUICK,
            }
        }
    }

    /// Outline of fields and buttons, 3:1 against the background.
    pub fn edge(&self) -> Color32 {
        mix(self.bg, self.text, if self.dark { 0.36 } else { 0.48 })
    }

    pub fn ty(&self, size: f32, weight: f32, color: Color32) -> Type {
        Type::new(fonts::INTER, size, weight, color)
    }

    /// Sets what egui draws by itself: tooltips, menus and scroll bars.
    pub fn apply(&self, ctx: &egui::Context) {
        ctx.global_style_mut(|s| {
            let v = &mut s.visuals;
            v.dark_mode = self.dark;
            v.window_fill = if self.dark { rgb(0x232528) } else { Color32::WHITE };
            v.window_stroke = Stroke::new(1.0, mix(self.bg, self.text, if self.dark { 0.17 } else { 0.2 }));
            v.menu_corner_radius = 9.into();
            v.popup_shadow =
                egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: paint::black(if self.dark { 0.45 } else { 0.16 }) };
            v.override_text_color = Some(self.text);
            v.selection.bg_fill = alpha(self.accent, 0.35);
            v.selection.stroke = Stroke::new(1.0, self.text);
            v.text_cursor.stroke = Stroke::new(1.5, self.accent);
            v.widgets.inactive.bg_fill = mix(self.bg, self.text, 0.25);
            v.widgets.hovered.bg_fill = mix(self.bg, self.text, 0.4);
            v.widgets.active.bg_fill = mix(self.bg, self.text, 0.5);
            s.spacing.menu_margin = Margin::same(5);
            s.spacing.item_spacing = Vec2::ZERO;
            s.interaction.tooltip_delay = 0.5;
            let body = FontId::new(12.5, fonts::family(fonts::INTER));
            s.text_styles.insert(egui::TextStyle::Body, body.clone());
            s.text_styles.insert(egui::TextStyle::Button, body);
        });
    }
}

fn hovered(ui: &Ui, k: &Skin, r: &Response) -> f32 {
    ui.ctx().animate_bool_with_time(r.id.with("hover"), r.hovered() && ui.is_enabled(), k.quick)
}

pub fn focus_ring(p: &Painter, r: &Response, rect: Rect, radius: f32, k: &Skin) {
    if r.has_focus() && !r.is_pointer_button_down_on() {
        p.rect_stroke(rect.expand(3.0), paint::round(radius + 3.0), Stroke::new(2.0, k.accent), StrokeKind::Inside);
    }
}

fn hand(r: Response) -> Response {
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn glyph(p: &Painter, at: egui::Pos2, size: f32, icon: char, color: Color32) {
    text::icon(p, at, size, fonts::family(fonts::ICON), icon, color);
}

/// An on/off switch.
pub fn switch(ui: &mut Ui, k: &Skin, label: &str, on: &mut bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(40.0, 24.0), Sense::click());
    let r = hand(r);
    let clicked = r.clicked();
    if clicked {
        *on = !*on;
    }
    r.widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), *on, label));
    let t = ui.ctx().animate_bool_with_time(r.id, *on, k.quick);
    let h = hovered(ui, k, &r);
    let p = ui.painter();
    let body = Rect::from_center_size(rect.center(), vec2(38.0, 22.0));
    let off = mix(k.edge(), k.text, 0.08 * h);
    p.rect_filled(body, 11.0, mix(off, mix(k.accent, k.text, 0.1 * h), t));
    let squash = if r.is_pointer_button_down_on() { 2.5 } else { 0.0 };
    let x = egui::lerp(body.left() + 11.0..=body.right() - 11.0, t);
    let knob = Rect::from_center_size(pos2(x + squash * (0.5 - t) * 2.0 * 0.5, body.center().y), vec2(16.0 + squash, 16.0));
    p.rect_filled(knob, 8.0, if k.dark { mix(rgb(0xF4F4F4), k.on_accent, t * 0.9) } else { Color32::WHITE });
    focus_ring(p, &r, body, 11.0, k);
    clicked
}

/// Whether options are few and short enough to show side by side.
pub fn fits_segments(ui: &Ui, k: &Skin, options: &[(&str, &str)]) -> bool {
    let ty = k.ty(12.5, 500.0, k.text);
    options.len() <= 3 && options.iter().map(|o| ty.width_of(ui.painter(), o.1) + 22.0).sum::<f32>() < 250.0
}

/// A few options side by side.
pub fn segmented(ui: &mut Ui, k: &Skin, options: &[(&'static str, &'static str)], value: &str) -> Option<&'static str> {
    let ty = k.ty(12.5, 500.0, k.text);
    let widths: Vec<f32> = options.iter().map(|o| ty.width_of(ui.painter(), o.1).ceil() + 22.0).collect();
    let size = vec2(widths.iter().sum::<f32>() + 4.0, HEIGHT);
    let (rect, frame) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, RADIUS, mix(k.bg, k.text, if k.dark { 0.07 } else { 0.08 }));
    let mut x = rect.left() + 2.0;
    let mut cells = Vec::new();
    for w in &widths {
        cells.push(Rect::from_min_size(pos2(x, rect.top() + 2.0), vec2(*w, HEIGHT - 4.0)));
        x += w;
    }
    // The marker slides to the chosen option.
    if let Some(i) = options.iter().position(|o| o.0 == value) {
        let left = ui.ctx().animate_value_with_time(frame.id.with("left"), cells[i].left() - rect.left(), k.quick);
        let width = ui.ctx().animate_value_with_time(frame.id.with("width"), cells[i].width(), k.quick);
        let at = Rect::from_min_size(pos2(rect.left() + left, cells[i].top()), vec2(width, cells[i].height()));
        let fill = if k.dark { rgb(0x3D4044) } else { Color32::WHITE };
        if !k.dark {
            paint::shadow(ui.painter(), at, RADIUS - 2.0, vec2(0.0, 1.0), 3.0, paint::black(0.2));
        }
        ui.painter().rect_filled(at, RADIUS - 2.0, fill);
        ui.painter().rect_stroke(at, RADIUS - 2.0, Stroke::new(1.0, k.accent), StrokeKind::Inside);
    }
    let mut picked = None;
    for (o, cell) in options.iter().zip(cells) {
        let on = o.0 == value;
        let r = hand(ui.interact(cell, frame.id.with(o.0), Sense::click()));
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, o.1));
        let h = hovered(ui, k, &r);
        let c = if on { k.text } else { mix(k.dim, k.text, h) };
        ty.clone().color(c).draw(ui.painter(), cell, Align::Center, o.1);
        focus_ring(ui.painter(), &r, cell, RADIUS - 2.0, k);
        if r.clicked() && !on {
            picked = Some(o.0);
        }
    }
    picked
}

/// Many options behind a button.
pub fn dropdown(
    ui: &mut Ui,
    k: &Skin,
    label: &str,
    options: &[(&'static str, &'static str)],
    value: &str,
) -> Option<&'static str> {
    let ty = k.ty(12.5, 450.0, k.text);
    let widest = options.iter().map(|o| ty.width_of(ui.painter(), o.1)).fold(0.0, f32::max);
    let (rect, r) = ui.allocate_exact_size(vec2((widest + 48.0).clamp(130.0, 220.0), HEIGHT), Sense::click());
    let r = hand(r);
    let current = options.iter().find(|o| o.0 == value).map_or("", |o| o.1);
    r.widget_info(|| {
        let mut i = WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), label);
        i.current_text_value = Some(current.into());
        i
    });
    let h = hovered(ui, k, &r);
    field(ui.painter(), rect, k, h);
    ty.draw(ui.painter(), rect.with_min_x(rect.left() + 11.0).with_max_x(rect.right() - 26.0), Align::Min, current);
    glyph(ui.painter(), pos2(rect.right() - 15.0, rect.center().y), 11.0, icons::CARET_DOWN, k.dim);
    focus_ring(ui.painter(), &r, rect, RADIUS, k);

    let mut picked = None;
    Popup::menu(&r).width(rect.width()).gap(4.0).show(|ui| {
        ui.set_width(rect.width() - 10.0);
        for o in options {
            let on = o.0 == value;
            let (cell, r) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
            let r = hand(r);
            r.widget_info(|| WidgetInfo::selected(Role::MenuItemRadio, true, on, o.1));
            if r.hovered() || r.has_focus() {
                ui.painter().rect_filled(cell, 5.0, alpha(k.text, 0.08));
            }
            if r.has_focus() {
                ui.painter().rect_stroke(cell, 5.0, Stroke::new(2.0, k.accent), StrokeKind::Inside);
            }
            ty.draw(ui.painter(), cell.shrink2(vec2(8.0, 0.0)), Align::Min, o.1);
            if on {
                glyph(ui.painter(), pos2(cell.right() - 12.0, cell.center().y), 13.0, icons::CHECK, k.accent);
            }
            if r.clicked() {
                picked = Some(o.0);
                ui.close();
            }
        }
    });
    picked.filter(|p| *p != value)
}

/// Background of fields and quiet buttons.
fn field(p: &Painter, rect: Rect, k: &Skin, hover: f32) {
    p.rect_filled(rect, RADIUS, mix(k.raised, k.text, 0.05 * hover));
    p.rect_stroke(rect, RADIUS, Stroke::new(1.0, mix(k.edge(), k.text, 0.12 * hover)), StrokeKind::Inside);
}

/// Range of a slider and how its value reads.
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub unit: &'static str,
}

impl Scale {
    pub fn snap(&self, v: f64) -> f64 {
        let v = ((v - self.min) / self.step).round() * self.step + self.min;
        // Steps like 0.05 would otherwise leave 0.15000000000000002 behind.
        ((v * 1e4).round() / 1e4).clamp(self.min, self.max)
    }

    pub fn show(&self, v: f64) -> String {
        let digits = if self.step >= 1.0 {
            0
        } else if self.step >= 0.1 {
            1
        } else {
            2
        };
        match self.unit {
            "" => format!("{v:.digits$}"),
            u @ ("x" | "%") => format!("{v:.digits$}{u}"),
            u => format!("{v:.digits$} {u}"),
        }
    }

    /// Reads a typed value, with or without its unit.
    pub fn read(&self, s: &str) -> Option<f64> {
        let s = s.trim().trim_end_matches(self.unit).trim().replace(',', ".");
        s.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(self.min, self.max))
    }
}

/// A slider with its value beside it. Clicking the value lets it be typed.
pub fn slider(ui: &mut Ui, k: &Skin, label: &str, value: &mut f64, s: &Scale, width: f32, quiet: bool) -> bool {
    const NUMBER: f32 = 62.0;
    let old = *value;
    let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    let track = rect.with_max_x(rect.right() - NUMBER - 10.0).shrink2(vec2(8.0, 0.0));
    let r = ui.interact(track.expand2(vec2(8.0, 0.0)), ui.next_auto_id(), Sense::click_and_drag());
    ui.skip_ahead_auto_ids(1);
    r.widget_info(|| WidgetInfo::slider(ui.is_enabled(), old, label));
    if let Some(at) = r.interact_pointer_pos() {
        let f = f64::from(((at.x - track.left()) / track.width()).clamp(0.0, 1.0));
        *value = s.snap(s.min + f * (s.max - s.min));
    }
    if r.has_focus() {
        let filter = EventFilter { horizontal_arrows: true, vertical_arrows: false, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
        let n = ui.input(|i| i.num_presses(Key::ArrowRight) as f64 - i.num_presses(Key::ArrowLeft) as f64);
        if n != 0.0 {
            *value = s.snap(*value + n * s.step);
        }
    }
    let n = ui.input(|i| {
        use egui::accesskit::Action as A;
        i.num_accesskit_action_requests(r.id, A::Increment) as f64 - i.num_accesskit_action_requests(r.id, A::Decrement) as f64
    });
    if n != 0.0 {
        *value = s.snap(*value + n * s.step);
    }

    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    let h = hovered(ui, k, &r);
    let p = ui.painter();
    let f = ((*value - s.min) / (s.max - s.min)).clamp(0.0, 1.0) as f32;
    let c = track.center().y;
    let x = egui::lerp(track.x_range(), f);
    let bar = |a: f32, b: f32| Rect::from_min_max(pos2(a, c - 2.0), pos2(b, c + 2.0));
    p.rect_filled(bar(track.left() - 2.0, track.right() + 2.0), 2.0, k.edge());
    let fill = if quiet { k.dim } else { k.accent };
    p.rect_filled(bar(track.left() - 2.0, x), 2.0, fill);
    let grow = 1.5 * h + if r.is_pointer_button_down_on() { 1.0 } else { 0.0 };
    p.circle_filled(pos2(x, c), 7.5 + grow + 1.5, k.bg);
    p.circle_filled(pos2(x, c), 7.5 + grow * 0.5, fill);
    focus_ring(p, &r, Rect::from_center_size(pos2(x, c), Vec2::splat(15.0)), 7.5, k);

    let cell = rect.with_min_x(rect.right() - NUMBER);
    let id = r.id.with("number");
    if let Some(mut text) = ui.data(|d| d.get_temp::<String>(id)) {
        field(ui.painter(), cell, k, 1.0);
        let e = edit(ui, k, id.with("edit"), cell, &mut text, "", Align::Center);
        e.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, label));
        if e.lost_focus() {
            if !ui.input(|i| i.key_pressed(Key::Escape))
                && let Some(v) = s.read(&text)
            {
                *value = v;
            }
            ui.data_mut(|d| d.remove::<String>(id));
        } else {
            ui.data_mut(|d| d.insert_temp(id, text));
        }
    } else {
        let n = ui.interact(cell, id, Sense::click()).on_hover_cursor(CursorIcon::Text);
        let shown = s.show(*value);
        n.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("{label}: {shown}, type a value")));
        let h = hovered(ui, k, &n);
        ui.painter().rect_filled(cell.expand2(vec2(6.0, 0.0)), RADIUS, alpha(k.text, 0.07 * h));
        k.ty(12.5, 450.0, if quiet { k.dim } else { k.text }).draw(ui.painter(), cell, Align::Max, &shown);
        focus_ring(ui.painter(), &n, cell, RADIUS, k);
        if n.clicked() {
            let plain = Scale { unit: "", ..*s }.show(*value);
            ui.data_mut(|d| d.insert_temp(id, plain.clone()));
            select_all(ui, id.with("edit"), plain.chars().count());
        }
    }
    *value != old
}

/// Focuses a text field with everything selected.
fn select_all(ui: &Ui, id: Id, len: usize) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::text_edit::TextEditState::default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(len))));
    state.store(ui.ctx(), id);
    ui.memory_mut(|m| m.request_focus(id));
}

/// A bare text input inside `rect`.
fn edit(ui: &mut Ui, k: &Skin, id: Id, rect: Rect, text: &mut String, hint: &str, align: Align) -> Response {
    let e = TextEdit::singleline(text)
        .id(id)
        .font(FontId::new(12.5, fonts::family(fonts::INTER)))
        .text_color(k.text)
        .hint_text(egui::RichText::new(hint).color(k.dim))
        .frame(egui::Frame::NONE)
        .margin(Margin::symmetric(0, 0))
        .align(Align2([align, Align::Center]))
        .desired_width(rect.width() - 20.0);
    ui.put(rect.shrink2(vec2(10.0, 2.0)), e)
}

/// A framed text field, with an optional leading icon.
#[allow(clippy::too_many_arguments)]
pub fn text_field(
    ui: &mut Ui,
    k: &Skin,
    id: Id,
    label: &str,
    text: &mut String,
    hint: &str,
    width: f32,
    icon: Option<char>,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    let focused = ui.memory(|m| m.has_focus(id));
    field(ui.painter(), rect, k, if focused { 1.0 } else { 0.0 });
    if focused {
        ui.painter().rect_stroke(rect, RADIUS, Stroke::new(1.5, k.accent), StrokeKind::Inside);
    }
    let mut inner = rect;
    if let Some(i) = icon {
        glyph(ui.painter(), pos2(rect.left() + 15.0, rect.center().y), 14.0, i, k.dim);
        inner = rect.with_min_x(rect.left() + 18.0);
    }
    let r = edit(ui, k, id, inner, text, hint, Align::Min);
    r.widget_info(|| WidgetInfo::labeled(Role::TextInput, ui.is_enabled(), label));
    r
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Quiet,
    /// No outline until hovered.
    Bare,
}

pub fn button_width(ui: &Ui, k: &Skin, icon: Option<char>, label: &str) -> f32 {
    let w = k.ty(12.5, 550.0, k.text).width_of(ui.painter(), label).ceil();
    w + 26.0 + if icon.is_some() { 20.0 } else { 0.0 }
}

pub fn button(ui: &mut Ui, k: &Skin, icon: Option<char>, label: &str, kind: Kind) -> Response {
    let width = button_width(ui, k, icon, label);
    let (rect, r) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    let r = hand(r);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let h = hovered(ui, k, &r);
    let down = if r.is_pointer_button_down_on() { 1.0 } else { 0.0 };
    let p = ui.painter();
    let body = rect.shrink(down * 0.75);
    let ink = match kind {
        Kind::Primary => {
            p.rect_filled(body, RADIUS, mix(k.accent, k.text, 0.12 * h));
            k.on_accent
        }
        Kind::Quiet => {
            field(p, body, k, h + down);
            k.text
        }
        Kind::Bare => {
            p.rect_filled(body, RADIUS, alpha(k.text, 0.08 * h));
            mix(k.dim, k.text, h)
        }
    };
    let mut words = body.shrink2(vec2(13.0, 0.0));
    if let Some(i) = icon {
        glyph(p, pos2(words.left() + 6.0, words.center().y), 15.0, i, ink);
        words.min.x += 20.0;
    }
    k.ty(12.5, 550.0, ink).draw(p, words.expand2(vec2(2.0, 0.0)), Align::Center, label);
    focus_ring(p, &r, rect, RADIUS, k);
    r
}

pub fn icon_button(ui: &mut Ui, k: &Skin, icon: char, label: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    icon_button_in(ui, k, rect, hand(r), icon, label)
}

fn icon_button_in(ui: &Ui, k: &Skin, rect: Rect, r: Response, icon: char, label: &str) -> Response {
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let h = hovered(ui, k, &r);
    ui.painter().rect_filled(rect, 6.0, alpha(k.text, 0.09 * h));
    glyph(ui.painter(), rect.center(), 14.0, icon, mix(k.dim, k.text, h));
    focus_ring(ui.painter(), &r, rect, 6.0, k);
    r.on_hover_text(label)
}

/// A small toggle for "let the design decide".
pub fn auto_chip(ui: &mut Ui, k: &Skin, label: &str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(44.0, 22.0), Sense::click());
    let r = hand(r);
    r.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, format!("{label}: use the design's value")));
    let h = hovered(ui, k, &r);
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 11.0, alpha(k.accent, 0.18 + 0.08 * h));
    } else {
        p.rect_stroke(rect, 11.0, Stroke::new(1.0, mix(k.edge(), k.text, 0.25 * h)), StrokeKind::Inside);
    }
    let c = if on { mix(k.accent, k.text, 0.25) } else { mix(k.dim, k.text, h) };
    k.ty(11.5, 550.0, c).draw(p, rect, Align::Center, "Auto");
    focus_ring(p, &r, rect, 11.0, k);
    r.on_hover_text(if on { "The design decides. Move the control to set your own value." } else { "Use the design's own value" })
        .clicked()
}

pub enum Edit {
    Move(usize, usize),
    Remove(usize),
}

/// Items in an order that dragging or the arrow keys change.
pub fn chips(ui: &mut Ui, k: &Skin, id: Id, items: &[(String, String)], removable: bool) -> Option<Edit> {
    const GAP: f32 = 6.0;
    let ty = k.ty(12.5, 500.0, k.text);
    let left = ui.cursor().min;
    let limit = ui.available_width();
    let mut at = Vec2::ZERO;
    let cells: Vec<Rect> = items
        .iter()
        .map(|(_, label)| {
            let w = ty.width_of(ui.painter(), label).ceil() + 34.0 + if removable { 18.0 } else { 0.0 };
            if at.x > 0.0 && at.x + w > limit {
                at = vec2(0.0, at.y + HEIGHT + GAP);
            }
            let r = Rect::from_min_size(left + at, vec2(w, HEIGHT));
            at.x += w + GAP;
            r
        })
        .collect();
    let height = if items.is_empty() { 0.0 } else { at.y + HEIGHT };
    ui.allocate_exact_size(vec2(limit, height), Sense::hover());

    let mut out = None;
    for (i, ((key, label), cell)) in items.iter().zip(&cells).enumerate() {
        let id = id.with(key);
        let r = ui.interact(*cell, id, Sense::click_and_drag()).on_hover_and_drag_cursor(CursorIcon::Grab);
        r.widget_info(|| {
            WidgetInfo::labeled(
                Role::ListItem,
                ui.is_enabled(),
                format!("{label}, {} of {}, arrow keys move it", i + 1, items.len()),
            )
        });
        if r.clicked() {
            r.request_focus();
        }
        let h = hovered(ui, k, &r);
        let held = r.dragged();
        if held && let Some(at) = ui.ctx().pointer_interact_pos() {
            let over = cells.iter().position(|c| c.expand(GAP * 0.5).contains(at));
            // Wait until the pointer is past the middle, or they would swap back and forth.
            if let Some(j) = over.filter(|&j| j != i)
                && ((j > i && at.x > cells[j].center().x)
                    || (j < i && at.x < cells[j].center().x)
                    || cells[j].top() != cell.top())
            {
                out = Some(Edit::Move(i, j));
            }
        }
        if r.has_focus() {
            let filter = EventFilter { horizontal_arrows: true, ..Default::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
            let (l, rr, del) =
                ui.input(|i| (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::Delete)));
            if l && i > 0 {
                out = Some(Edit::Move(i, i - 1));
            } else if rr && i + 1 < items.len() {
                out = Some(Edit::Move(i, i + 1));
            } else if del && removable {
                out = Some(Edit::Remove(i));
            }
        }
        let p = ui.painter();
        field(p, *cell, k, if held { 2.0 } else { h });
        if held {
            p.rect_stroke(*cell, RADIUS, Stroke::new(1.5, k.accent), StrokeKind::Inside);
        }
        glyph(p, pos2(cell.left() + 13.0, cell.center().y), 12.0, icons::DOTS_SIX_VERTICAL, k.dim);
        ty.draw(p, cell.with_min_x(cell.left() + 23.0), Align::Min, label);
        if removable {
            let x = Rect::from_center_size(pos2(cell.right() - 14.0, cell.center().y), Vec2::splat(20.0));
            let r = hand(ui.interact(x, id.with("remove"), Sense::click()));
            r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("Remove {label}")));
            let h = hovered(ui, k, &r);
            ui.painter().rect_filled(x, 5.0, alpha(k.text, 0.1 * h));
            glyph(ui.painter(), x.center(), 10.0, icons::X, mix(k.dim, k.text, h));
            focus_ring(ui.painter(), &r, x.shrink(3.0), 2.0, k);
            if r.clicked() {
                out = Some(Edit::Remove(i));
            }
        }
        focus_ring(ui.painter(), &r, *cell, RADIUS, k);
    }
    out
}

/// A colour swatch that opens a picker.
pub fn color(ui: &mut Ui, k: &Skin, label: &str, value: &mut Color32) -> bool {
    let old = *value;
    let (rect, r) = ui.allocate_exact_size(vec2(112.0, HEIGHT), Sense::click());
    let r = hand(r);
    let hex = |c: Color32| format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
    r.widget_info(|| WidgetInfo::labeled(Role::ColorWell, ui.is_enabled(), format!("{label}: {}", hex(old))));
    let h = hovered(ui, k, &r);
    field(ui.painter(), rect, k, h);
    let swatch = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(HEIGHT - 12.0));
    ui.painter().rect_filled(swatch, 4.0, old);
    ui.painter().rect_stroke(swatch, 4.0, Stroke::new(1.0, alpha(k.text, 0.2)), StrokeKind::Inside);
    k.ty(12.5, 450.0, k.text).draw(ui.painter(), rect.with_min_x(swatch.right() + 8.0), Align::Min, &hex(old));
    focus_ring(ui.painter(), &r, rect, RADIUS, k);

    Popup::menu(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).gap(4.0).show(|ui| {
        let id = r.id.with("hsv");
        // Hue and saturation vanish in greys, so the picker keeps its own copy.
        let kept = ui.data(|d| d.get_temp::<([f32; 3], Color32)>(id));
        let mut hsv = kept.filter(|(_, c)| *c == *value).map_or_else(|| to_hsv(*value), |(h, _)| h);
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.add_space(5.0);
            let (sq, s) = ui.allocate_exact_size(vec2(196.0, 130.0), Sense::click_and_drag());
            s.widget_info(|| WidgetInfo::labeled(Role::Slider, true, "Saturation and brightness"));
            if let Some(at) = s.interact_pointer_pos() {
                let d = (at - sq.min) / sq.size();
                (hsv[1], hsv[2]) = (d.x.clamp(0.0, 1.0), 1.0 - d.y.clamp(0.0, 1.0));
            }
            let at = |u: f32, v: f32| pos2(egui::lerp(sq.x_range(), u), egui::lerp(sq.y_range(), v));
            let mut m = egui::Mesh::default();
            const N: u32 = 14;
            for j in 0..=N {
                for i in 0..=N {
                    let (u, v) = (i as f32 / N as f32, j as f32 / N as f32);
                    m.colored_vertex(at(u, v), from_hsv([hsv[0], u, 1.0 - v]));
                    if i < N && j < N {
                        let a = j * (N + 1) + i;
                        m.add_triangle(a, a + 1, a + N + 1);
                        m.add_triangle(a + 1, a + N + 2, a + N + 1);
                    }
                }
            }
            ui.painter().add(egui::Shape::mesh(m));
            let dot = at(hsv[1], 1.0 - hsv[2]);
            ui.painter().circle_filled(dot, 6.0, from_hsv(hsv));
            ui.painter().circle_stroke(dot, 6.5, Stroke::new(2.0, Color32::WHITE));
            ui.painter().circle_stroke(dot, 8.0, Stroke::new(1.0, paint::black(0.4)));

            ui.add_space(10.0);
            let (bar, b) = ui.allocate_exact_size(vec2(16.0, 130.0), Sense::click_and_drag());
            b.widget_info(|| WidgetInfo::slider(true, f64::from(hsv[0] * 360.0), "Hue"));
            if let Some(at) = b.interact_pointer_pos() {
                hsv[0] = ((at.y - bar.top()) / bar.height()).clamp(0.0, 0.999);
            }
            let mut m = egui::Mesh::default();
            for i in 0..=12u32 {
                let f = i as f32 / 12.0;
                let (y, c) = (egui::lerp(bar.y_range(), f), from_hsv([f, 1.0, 1.0]));
                m.colored_vertex(pos2(bar.left(), y), c);
                m.colored_vertex(pos2(bar.right(), y), c);
                if i > 0 {
                    let a = i * 2;
                    m.add_triangle(a - 2, a - 1, a);
                    m.add_triangle(a - 1, a + 1, a);
                }
            }
            ui.painter().add(egui::Shape::mesh(m));
            let y = egui::lerp(bar.y_range(), hsv[0]);
            let mark = Rect::from_center_size(pos2(bar.center().x, y), vec2(20.0, 6.0));
            ui.painter().rect_filled(mark, 3.0, Color32::WHITE);
            ui.painter().rect_stroke(mark, 3.0, Stroke::new(1.0, paint::black(0.4)), StrokeKind::Outside);
            ui.add_space(5.0);
        });
        let picked = from_hsv(hsv);
        if hsv != to_hsv(*value) && picked != *value {
            *value = picked;
        }
        ui.data_mut(|d| d.insert_temp(id, (hsv, *value)));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(5.0);
            let tid = id.with("hex");
            let focused = ui.memory(|m| m.has_focus(tid));
            let mut t = if focused { ui.data(|d| d.get_temp(tid)).unwrap_or_default() } else { hex(*value) };
            let e = text_field(ui, k, tid, "Hex colour", &mut t, "#RRGGBB", 222.0, None);
            if e.changed()
                && let Some(c) = crate::config::Rgb::parse(&t)
            {
                *value = Color32::from_rgb(c.0, c.1, c.2);
            }
            ui.data_mut(|d| d.insert_temp(tid, t));
        });
        ui.add_space(5.0);
    });
    *value != old
}

/// Hue, saturation and value of the gamma-encoded colour, each 0..=1.
fn to_hsv(c: Color32) -> [f32; 3] {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, if max > 0.0 { d / max } else { 0.0 }, max]
}

fn from_hsv([h, s, v]: [f32; 3]) -> Color32 {
    let f = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(f(5.0), f(3.0), f(1.0))
}

/// Draws wrapped text and returns its height.
pub fn paragraph(ui: &Ui, ty: &Type, at: egui::Pos2, width: f32, text: &str) -> f32 {
    let g = ty.wrapped(ui.painter(), text, width, 12);
    let h = g.size().y;
    ui.painter().galley(at, g, ty.color);
    h
}

/// A hotkey field. Returns the new text once a shortcut was pressed.
pub fn hotkey(ui: &mut Ui, k: &Skin, label: &str, value: &str, capturing: &mut Option<Id>) -> Option<String> {
    use crate::input::Hotkey;
    let id = ui.next_auto_id().with("hotkey");
    let mut out = None;
    let (rect, _) = ui.allocate_exact_size(vec2(150.0, HEIGHT), Sense::hover());
    ui.add_space(4.0);
    if !value.is_empty() && icon_button(ui, k, icons::X, &format!("Clear {label}")).clicked() {
        out = Some(String::new());
    }
    let r = hand(ui.interact(rect, id, Sense::click()));
    let on = *capturing == Some(id);
    r.widget_info(|| {
        WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("{label}: {}", if value.is_empty() { "none" } else { value }))
    });
    let h = hovered(ui, k, &r);
    field(ui.painter(), rect, k, h);
    let (text, c) = match (on, value) {
        (true, _) => ("Press keys…", k.accent),
        (_, "") => ("None", k.dim),
        (_, v) => (v, k.text),
    };
    k.ty(12.5, 500.0, c).draw(ui.painter(), rect, Align2::CENTER_CENTER.x(), text);
    if on {
        ui.painter().rect_stroke(rect, RADIUS, Stroke::new(1.5, k.accent), StrokeKind::Inside);
        let all = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
        ui.memory_mut(|m| {
            m.request_focus(id);
            m.set_focus_lock_filter(id, all);
        });
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        match pressed {
            Some((Key::Escape, _)) => *capturing = None,
            Some((Key::Backspace | Key::Delete, m)) if m.is_none() => {
                out = Some(String::new());
                *capturing = None;
            }
            Some((key, m)) => {
                if let Some(h) = Hotkey::from_egui(key, m) {
                    out = Some(h.to_string());
                    *capturing = None;
                }
            }
            None => {}
        }
        if r.clicked_elsewhere() {
            *capturing = None;
        }
    } else {
        focus_ring(ui.painter(), &r, rect, RADIUS, k);
    }
    if r.clicked() {
        *capturing = if on { None } else { Some(id) };
    }
    r.on_hover_text("Click, then press a shortcut with Ctrl or Alt, or a function key. Backspace clears it, Escape cancels.");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips() {
        for c in [0xE85D3A, 0x000000, 0xFFFFFF, 0x12AB34, 0x3A5DE8, 0x808080, 0xFF00FF] {
            assert_eq!(from_hsv(to_hsv(rgb(c))), rgb(c), "{c:06X}");
        }
    }

    #[test]
    fn scales_snap_show_and_read() {
        let s = Scale { min: 0.5, max: 1.8, step: 0.05, unit: "x" };
        assert_eq!(s.snap(1.026), 1.05);
        assert_eq!(s.snap(9.0), 1.8);
        assert_eq!(s.show(1.05), "1.05x");
        assert_eq!(s.read("1,2 x"), Some(1.2));
        assert_eq!(s.read("nan"), None);
        assert_eq!(Scale { min: 60.0, max: 800.0, step: 10.0, unit: "ms" }.show(220.0), "220 ms");
    }
}
