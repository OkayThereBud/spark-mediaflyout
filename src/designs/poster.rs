//! Poster: Fluent's material with the cover in the lead. The picture fills the
//! panel between a title bar and a control deck, and the volume slider rises
//! from the speaker when that is clicked.

use egui::{Align, CornerRadius, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};

use super::fluent;
use crate::{
    config::*,
    flyout::{Action, Condition, Desktop, Look, View},
    ui::{
        icons,
        paint::{self, black},
    },
};

pub fn look(b: Look, desktop: &Desktop) -> Look {
    let compact = b.compact;
    Look {
        width: if compact { 272.0 } else { 364.0 },
        min_width: 240.0,
        align: Align::Center,
        button: ButtonStyle::Filled,
        button_size: if compact { 34.0 } else { 42.0 },
        button_gap: 5.0,
        // As wide as the panel allows, also when that is made wider.
        art_size: f32::INFINITY,
        // Sits in the middle unless a side is asked for.
        art_side: ArtPosition::Auto,
        ..fluent::look(b, desktop)
    }
}

const PLAY: f32 = 1.2;
/// The settings and speaker buttons.
const SMALL: f32 = 32.0;

struct Heights {
    header: f32,
    art: f32,
    text: f32,
    progress: f32,
    times: f32,
    buttons: f32,
}

impl Heights {
    fn new(l: &Look, cfg: &Config) -> Self {
        let (c, m) = (&cfg.controls, &cfg.media);
        let transport = c.show_previous || c.show_play || c.show_next || c.show_shuffle || c.show_repeat || c.show_skip;
        let buttons = if transport { l.button_size * PLAY } else { 0.0 };
        Self {
            header: match (m.show_source || c.show_pin || c.show_close, l.compact) {
                (false, _) => 0.0,
                (true, true) => 24.0,
                (true, false) => 28.0,
            },
            art: if l.art { l.art_size.min(l.width - l.pad * 2.0) } else { 0.0 },
            text: l.row(18.0) + if m.show_artist || m.show_album { l.row(13.5) + 2.0 } else { 0.0 },
            progress: if c.show_progress { 20.0f32.max(l.bar_height + 8.0) } else { 0.0 },
            times: if c.show_progress && c.time != TimeDisplay::Hidden && !l.compact { l.row(11.5) } else { 0.0 },
            buttons: if c.show_settings || c.show_volume { buttons.max(SMALL) } else { buttons },
        }
    }

    /// Between the cover and the text.
    fn art_gap(&self, l: &Look) -> f32 {
        if l.art { 12.0 * l.gap } else { 0.0 }
    }

    fn body(&self, l: &Look) -> f32 {
        l.pad + self.art + self.art_gap(l) + self.text + 14.0 * l.gap
    }

    /// Between the timeline and the buttons.
    fn deck_gap(&self, l: &Look) -> f32 {
        if self.progress > 0.0 && self.buttons > 0.0 { 6.0 * l.gap } else { 0.0 }
    }

    fn deck(&self, l: &Look) -> f32 {
        let inner = self.progress + self.times + self.deck_gap(l) + self.buttons;
        if inner > 0.0 { inner + l.pad * 1.5 } else { 0.0 }
    }
}

pub fn size(l: &Look, cfg: &Config) -> Vec2 {
    let h = Heights::new(l, cfg);
    vec2(l.width, h.header + h.body(l) + h.deck(l))
}

pub fn paint(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    let h = Heights::new(&l, v.cfg);
    v.surface(rect, l.radius, l.panel);
    let inner = rect.shrink2(vec2(l.pad, 0.0));

    if h.header > 0.0 {
        header(v, rect.with_max_y(rect.top() + h.header));
    }

    let mut y = rect.top() + h.header + l.pad;
    if h.art > 0.0 {
        let x = match l.art_side {
            ArtPosition::Auto => inner.center().x - h.art * 0.5,
            ArtPosition::Left => inner.left(),
            ArtPosition::Right => inner.right() - h.art,
        };
        v.cover(Rect::from_min_size(pos2(x, y), Vec2::splat(h.art)), l.art_radius);
        y += h.art + h.art_gap(&l);
    }
    meta(v, Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), h.text)));

    if h.deck(&l) > 0.0 {
        deck(v, rect.with_min_y(rect.bottom() - h.deck(&l)), &h);
    }
}

/// The darker strips that hold the cover between them.
fn strip(v: &View<'_>, rect: Rect, corners: CornerRadius, edge: f32) {
    let dark = v.look.dark;
    v.p.rect_filled(rect, corners, if dark { black(0.2) } else { black(0.05) });
    v.p.hline(rect.x_range(), edge, Stroke::new(1.0, if dark { black(0.22) } else { black(0.07) }));
}

fn header(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    let r = l.radius.round() as u8;
    strip(v, rect, CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, rect.bottom() - 0.5);
    // The same room on both sides keeps the name in the middle.
    let (pin, close) = (v.cfg.controls.show_pin, v.cfg.controls.show_close);
    let side = l.pad + if pin || close { 8.0 + 22.0 * f32::from(u8::from(pin) + u8::from(close)) } else { 0.0 };
    v.source(rect.shrink2(vec2(side, 0.0)), &l.ty(11.5, 500.0, l.text), Align::Center);
    let mut x = rect.right() - l.pad - 5.0;
    let at = |x: f32| Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(18.0));
    if close {
        v.close_button(at(x));
        x -= 22.0;
    }
    if pin {
        v.pin_button(at(x));
    }
}

fn meta(v: &mut View<'_>, area: Rect) {
    let l = v.look.clone();
    let mut rows = vec![(v.title_text().to_owned(), l.ty(18.0, l.title_weight, l.text), l.row(18.0))];
    if v.cfg.media.show_artist || v.cfg.media.show_album {
        let credit = if l.compact && v.cfg.media.show_artist { v.artist_text().to_owned() } else { v.credit() };
        rows.push((credit, l.ty(13.5, 400.0, l.dim), l.row(13.5) + 2.0));
    }
    rows.retain(|r| !r.0.is_empty() || v.s.condition == Condition::Loading);
    let total: f32 = rows.iter().map(|r| r.2).sum();
    let mut y = area.center().y - total * 0.5;
    for (text, ty, h) in rows {
        v.line(Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), h)), &ty, l.align, &text);
        y += h;
    }
}

/// Timeline and buttons.
fn deck(v: &mut View<'_>, rect: Rect, h: &Heights) {
    let l = v.look.clone();
    let r = l.radius.round() as u8;
    strip(v, rect, CornerRadius { nw: 0, ne: 0, sw: r, se: r }, rect.top() + 0.5);
    let inner = rect.shrink2(vec2(l.pad, l.pad * 0.75));
    let row = |top: f32, height: f32| Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), height));

    if h.progress > 0.0 {
        let ink = v.ink();
        v.progress(row(inner.top(), h.progress).shrink2(vec2(2.0, 0.0)), ink);
    }
    if h.times > 0.0
        && let Some((a, b)) = v.times()
    {
        let ty = l.ty(11.5, 400.0, l.dim);
        let times = row(inner.top() + h.progress, h.times);
        ty.draw(&v.p, times, Align::Min, &a);
        ty.draw(&v.p, times, Align::Max, &b);
    }
    if h.buttons > 0.0 {
        let buttons = row(inner.bottom() - h.buttons, h.buttons);
        let c = &v.cfg.controls;
        let (gear, speaker) = (c.show_settings, c.show_volume);
        let side = if gear || speaker { SMALL + 2.0 } else { 0.0 };
        v.transport(buttons.shrink2(vec2(side, 0.0)), PLAY, 0.5);
        // The symbols, not their hover areas, line up with the timeline.
        let small = |x: f32| Rect::from_center_size(pos2(x, buttons.center().y), Vec2::splat(SMALL));
        if gear {
            v.settings_button(small(inner.left() + 10.0));
        }
        if v.has_volume() {
            let at = small(inner.right() - 10.0);
            volume(v, at);
        }
    }
}

const COLUMN: Vec2 = vec2(40.0, 164.0);

/// What the volume column remembers.
#[derive(Clone, Copy, Default)]
struct Column {
    open: bool,
    /// How long the flyout had been open, to notice when it opens anew.
    age: f32,
}

/// The speaker button and the volume slider over it. The slider only opens
/// when the button is clicked, and closes with a click anywhere else.
fn volume(v: &mut View<'_>, speaker: Rect) {
    let l = v.look.clone();
    let ctx = v.ui.ctx().clone();
    let id = v.id.with("volume-column");
    let mut state: Column = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    if v.since_open < state.age {
        state.open = false;
    }
    state.age = v.since_open;

    let bottom = speaker.top() - 6.0;
    let column = Rect::from_min_max(
        pos2(speaker.center().x - COLUMN.x * 0.5, bottom - COLUMN.y),
        pos2(speaker.center().x + COLUMN.x * 0.5, bottom),
    );
    let pressed = v.ui.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None });
    if pressed.is_some_and(|p| !column.contains(p) && !speaker.contains(p)) {
        state.open = false;
    }
    let level = v.s.volume.unwrap_or(0.0);
    if v.small_button("speaker", speaker, v.volume_icon(), "Volume", false) {
        state.open = !state.open;
    }
    let open = state.open;
    ctx.data_mut(|d| d.insert_temp(id, state));

    let k = ctx.animate_bool_with_time(id.with("open"), open, v.motion.quick());
    if k <= 0.0 {
        return;
    }
    let plain = v.p.clone();
    v.p.multiply_opacity(k);
    let body = column.translate(vec2(0.0, (1.0 - k) * 8.0));
    let radius = l.radius.min(COLUMN.x * 0.5);
    paint::shadow(&v.p, body, radius, vec2(0.0, 4.0), 16.0, black(if l.dark { 0.45 } else { 0.22 }));
    v.p.rect_filled(body, paint::round(radius), l.panel);
    v.p.rect_stroke(body, paint::round(radius), Stroke::new(1.0, l.line), StrokeKind::Inside);

    let track =
        Rect::from_min_max(pos2(body.center().x - 2.0, body.top() + 40.0), pos2(body.center().x + 2.0, body.bottom() - 44.0));
    let ink = v.ink();
    v.p.rect_filled(track, 2.0, ink.track);
    let shown = v.shown_volume();
    let y = track.bottom() - track.height() * shown;
    v.p.rect_filled(track.with_min_y(y), 2.0, ink.fill);
    if open {
        // All of the column takes the pointer, so nothing behind it does.
        v.ui.interact(body, id.with("body"), Sense::click_and_drag());
        // The slider's part ends above the mute button: pressing that must not
        // also move the slider.
        let r = v.volume_drag(body.with_max_y(body.bottom() - 37.0), track, true);
        let f = v.feel(&r, false);
        let grip = v.grip(f);
        v.knob(pos2(track.center().x, y), ink, f, grip);
        v.focus_ring(&r, body, radius);
        let mute = Rect::from_center_size(pos2(body.center().x, body.bottom() - 19.0), Vec2::splat(SMALL));
        let muted = level <= 0.0;
        if v.small_button("mute", mute, icons::SPEAKER_X, if muted { "Unmute" } else { "Mute" }, muted) {
            v.send(Action::Mute);
        }
    }
    let ty = l.ty(12.0, 500.0, l.text);
    ty.draw(&v.p, body.with_max_y(body.top() + 30.0).translate(vec2(0.0, 3.0)), Align::Center, &format!("{:.0}", level * 100.0));
    v.p = plain;
}
