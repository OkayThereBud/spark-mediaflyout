//! Field Unit: a pocket device. The cover is dithered onto a one-bit display,
//! the buttons are keys that travel when pressed and volume is a knob.

use std::f32::consts::PI;

use egui::{Align, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, WidgetInfo, pos2, vec2};

use crate::{
    config::*,
    flyout::{
        Look, View,
        view::{Action, Ink, Item},
    },
    media::Repeat,
    ui::{
        fonts,
        gallery::Variant,
        icons,
        paint::{self, alpha, black, mix, rgb, white},
    },
};

pub fn look(b: Look) -> Look {
    let dark = b.dark;
    let (panel, text) = if dark { (rgb(0x2E2F33), rgb(0xECEBE6)) } else { (rgb(0xE6E1D6), rgb(0x2B2A27)) };
    Look {
        width: if b.compact { 372.0 } else { 452.0 },
        min_width: 340.0,
        pad: if b.compact { 13.0 } else { 18.0 },
        radius: 20.0,
        button: ButtonStyle::Auto,
        shadow: 0.9,
        panel,
        text,
        dim: mix(panel, text, if dark { 0.62 } else { 0.7 }),
        faint: mix(panel, text, 0.2),
        line: if dark { black(0.5) } else { black(0.16) },
        // Darker on the light panel to keep 3:1.
        accent: if dark { rgb(0xF2551E) } else { rgb(0xD9431A) },
        family: fonts::JERSEY,
        title_weight: 400.0,
        icons: IconStyle::Fill,
        button_size: if b.compact { 40.0 } else { 46.0 },
        button_gap: 5.0,
        layout: ControlLayout::Left,
        bar: ProgressStyle::Segments,
        bar_height: 8.0,
        handle: HandleMode::Never,
        art_size: if b.compact { 74.0 } else { 112.0 },
        art_radius: 0.0,
        art_shadow: 0.0,
        art_anim: ArtAnim::None,
        open: WindowAnim::Drop,
        close: WindowAnim::Drop,
        ..b
    }
}

/// Colours of the display: background and ink. Dark units are backlit.
fn lcd(l: &Look) -> (Color32, Color32) {
    if l.dark { (rgb(0x1A120C), rgb(0xFFA047)) } else { (rgb(0xBFC8AE), rgb(0x1D241B)) }
}

/// Height of the engraved names under the keys.
const LABEL: f32 = 13.0;

fn screen_height(l: &Look, cfg: &Config) -> f32 {
    let mut text = l.row(27.0);
    text += if cfg.media.show_artist { l.row(18.0) } else { 0.0 };
    text += if cfg.media.show_album && !l.compact { l.row(18.0) } else { 0.0 };
    text += if cfg.controls.show_progress { l.bar_height + 8.0 } else { 0.0 };
    text += if l.compact { 0.0 } else { l.row(16.0) };
    (if l.art { l.art_size.max(text) } else { text }) + 20.0
}

pub fn size(l: &Look, cfg: &Config) -> Vec2 {
    let label = if l.compact { 2.0 } else { LABEL + 5.0 };
    let deck = (l.button_size + label).max(if cfg.controls.show_volume { knob_size(l) } else { 0.0 });
    vec2(l.width, l.pad * 2.0 - 2.0 + screen_height(l, cfg) + 14.0 * l.gap + deck)
}

fn knob_size(l: &Look) -> f32 {
    if l.compact { 50.0 } else { 62.0 }
}

pub fn paint(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    body(v, rect);
    let screen = Rect::from_min_size(rect.min + Vec2::splat(l.pad), vec2(rect.width() - l.pad * 2.0, screen_height(&l, v.cfg)));
    display(v, screen);
    deck(v, screen.with_min_y(screen.bottom() + 14.0 * l.gap).with_max_y(rect.bottom() - l.pad + 2.0));
}

/// Moulded plastic: a lit top edge and a shaded bottom edge.
fn body(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    v.surface(rect, l.radius, l.panel);
    if !l.gradients {
        return;
    }
    paint::vertical(&v.p, rect, l.radius, white(0.1 * l.opacity), black(0.1 * l.opacity));
    let lit = if l.dark { 0.2 } else { 0.85 };
    paint::rim(&v.p, rect.shrink(l.border), (l.radius - l.border).max(0.0), 1.5, |q| {
        let t = (q.y - rect.top()) / rect.height();
        mix(white(lit), black(0.16), (t * 2.2 - 0.6).clamp(0.0, 1.0))
    });
}

/// The display with everything it shows.
fn display(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    let (bg, ink) = lcd(&l);
    // The bezel is sunk into the body.
    let bezel = rect.expand(4.0);
    v.p.rect_filled(bezel, 10.0, if l.dark { rgb(0x121214) } else { rgb(0x3A3934) });
    v.p.rect_filled(rect, 6.0, bg);
    if l.gradients {
        paint::rim(&v.p, bezel, 10.0, 1.0, |q| {
            if q.y > bezel.center().y { white(if l.dark { 0.12 } else { 0.5 }) } else { black(0.4) }
        });
        paint::vertical(&v.p, rect, 6.0, black(if l.dark { 0.5 } else { 0.13 }), Color32::TRANSPARENT);
    }
    let inner = rect.shrink(10.0);
    let mut text = inner;
    if l.art {
        let side = l.art_size.min(inner.height());
        let left = l.art_side != ArtPosition::Right;
        let x = if left { inner.left() } else { inner.right() - side };
        let art = Rect::from_min_size(pos2(x, inner.center().y - side * 0.5), Vec2::splat(side));
        picture(v, art, ink);
        let gap = v.gap(14.0);
        text = if left { text.with_min_x(art.right() + gap) } else { text.with_max_x(art.left() - gap) };
    }

    let mut y = text.top();
    let mut row = |h: f32| {
        let r = Rect::from_min_size(pos2(text.left(), y), vec2(text.width(), h));
        y += h;
        r
    };
    if !l.compact {
        status(v, row(l.row(16.0)), ink);
    }
    let quiet = alpha(ink, 0.78);
    let (title, artist, album) = (v.title_text().to_owned(), v.artist_text().to_owned(), v.album_text().to_owned());
    v.line(row(l.row(27.0)), &l.ty(27.0, l.title_weight, ink), l.align, &title);
    if v.cfg.media.show_artist {
        v.line(row(l.row(18.0)), &l.ty(18.0, 400.0, quiet), l.align, &artist);
    }
    if v.cfg.media.show_album && !l.compact {
        v.line(row(l.row(18.0)), &l.ty(18.0, 400.0, quiet), l.align, &album);
    }
    if v.cfg.controls.show_progress {
        let mut r = text.with_min_y(text.bottom() - l.bar_height - 1.0);
        if let Some((a, b)) = v.times() {
            let ty = l.ty(16.0, 400.0, ink);
            let label = format!("{a}/{b}");
            let at = r.with_min_x(r.right() - ty.width_of(&v.p, &label)).expand2(vec2(0.0, 6.0));
            ty.draw(&v.p, at, Align::Max, &label);
            r = r.with_max_x(at.left() - 10.0);
        }
        v.progress(r, Ink { fill: ink, track: alpha(ink, 0.16), knob: ink });
    }
}

/// The cover in one-bit dots, each a whole number of pixels.
fn picture(v: &mut View<'_>, rect: Rect, ink: Color32) {
    let l = v.look.clone();
    let hit = v.cover_hit(rect);
    if let Some(art) = v.s.art.clone() {
        let points = v.p.pixels_per_point();
        let dot = (rect.width() * points / 75.0).round().max(1.0);
        let dots = (rect.width() * points / dot).floor().max(8.0);
        let snap = |x: f32| (x * points).round() / points;
        let r = Rect::from_min_size(pos2(snap(rect.left()), snap(rect.top())), Vec2::splat(dots * dot / points));
        let ctx = v.ui.ctx().clone();
        // Backlit displays draw light areas, reflective ones dark areas.
        let id = v.state.gallery.get(&ctx, &art, dots, Variant::Dither { invert: l.dark });
        // A new picture is scanned in from the top.
        let clip = v.p.clip_rect().intersect(r.with_max_y(r.top() + r.height() * v.swap));
        paint::image(&v.p.with_clip_rect(clip), r, paint::round(l.art_radius), id, paint::FULL_UV, ink);
    } else {
        v.p.rect_stroke(rect, 0.0, Stroke::new(1.0, alpha(ink, 0.5)), StrokeKind::Inside);
        v.icon(rect.center(), rect.width() * 0.4, icons::MUSIC_NOTE, alpha(ink, 0.7));
    }
    v.focus_ring(&hit, rect, 0.0);
}

/// Annunciators along the top of the display, lit or ghosted.
fn status(v: &mut View<'_>, rect: Rect, ink: Color32) {
    let ty = v.look.ty(16.0, 400.0, ink);
    let mut x = rect.right();
    let repeat = if v.s.repeat == Repeat::One { "RPT 1" } else { "RPT" };
    for (label, on) in [(repeat, v.s.repeat != Repeat::Off), ("SHUF", v.s.shuffle)] {
        let t = ty.clone().color(if on { ink } else { alpha(ink, 0.2) });
        x -= t.draw(&v.p, rect.with_max_x(x), Align::Max, label).width() + 9.0;
    }
    v.source(rect.with_max_x(x - 4.0), &ty.color(alpha(ink, 0.8)), Align::Min);
}

fn deck(v: &mut View<'_>, area: Rect) {
    let l = v.look.clone();
    let mut zone = area;
    if v.has_volume() {
        let d = knob_size(&l);
        knob(v, pos2(area.right() - d * 0.5 - 2.0, area.top() + d * 0.5), d * 0.5);
        zone = zone.with_max_x(area.right() - d - v.gap(16.0));
    }
    let c = &v.cfg.controls;
    let (pin, close, gear) = (c.show_pin, c.show_close, c.show_settings);
    if pin || close || gear {
        // Half-height service keys beside the transport: pin and close above settings.
        let (w, h) = (l.button_size * 0.62, (l.button_size - 4.0) * 0.5);
        let full = if pin && close { w * 2.0 + 4.0 } else { w };
        let x = zone.right() - full;
        let slot = |x: f32, row: f32, w: f32| Rect::from_min_size(pos2(x, area.top() + row * (h + 4.0)), vec2(w, h));
        if pin {
            let label = if v.pinned { "Unpin" } else { "Keep open" };
            let item = Item { key: "pin", icon: icons::PUSH_PIN, label, enabled: true, on: v.pinned };
            if key(v, &item, slot(x, 0.0, w), "") {
                v.send(Action::Pin);
            }
        }
        if close {
            let item = Item { key: "close", icon: icons::X, label: "Close", enabled: true, on: false };
            if key(v, &item, slot(zone.right() - w, 0.0, w), "") {
                v.send(Action::Close);
            }
        }
        if gear {
            let item = Item { key: "settings", icon: icons::GEAR_SIX, label: "Settings", enabled: true, on: false };
            if key(v, &item, slot(x, 1.0, full), "") {
                v.send(Action::Settings);
            }
        }
        zone = zone.with_max_x(x - v.gap(12.0));
    }
    let items = v.items();
    let rects = v.place(&items, zone.with_max_y(zone.top() + l.button_size), 1.3);
    for (item, r) in items.iter().zip(rects) {
        let name = match item.key {
            "shuffle" => "SHUF",
            "rewind" => "REW",
            "previous" => "PREV",
            "play" => "PLAY",
            "next" => "NEXT",
            "forward" => "FWD",
            _ => "RPT",
        };
        let pressed = if l.button == ButtonStyle::Auto {
            let cap = vec2(r.width(), l.button_size.min(r.width() * 1.15));
            key(v, item, Rect::from_center_size(r.center(), cap), name)
        } else {
            let play = item.key == "play";
            let r = Rect::from_center_size(r.center(), Vec2::splat(r.width().min(l.button_size)));
            v.round_button(item, r, r.height() * 0.5, play)
        };
        if pressed {
            v.press(item);
        }
    }
}

/// A key cap standing on its base. Pressing pushes it down; toggles that are
/// on stay halfway down with their lamp lit.
fn key(v: &mut View<'_>, item: &Item, rect: Rect, name: &str) -> bool {
    let l = v.look.clone();
    let r = v.bare_button(item.key, rect, item.label, item.enabled, item.on.then_some(true));
    let f = v.feel(&r, item.on);
    let play = item.key == "play";
    let face = match (play, l.dark) {
        (true, _) => l.accent,
        (false, true) => rgb(0x47494F),
        (false, false) => rgb(0xF6F3EC),
    };
    let face = mix(face, Color32::WHITE, 0.12 * f.hover);
    let side = mix(face, Color32::BLACK, if l.dark { 0.45 } else { 0.28 });
    let travel = (rect.height() * 0.09).clamp(2.0, 4.5);
    let round = (rect.height() * 0.16).clamp(3.0, 8.0);
    let base = rect.with_min_y(rect.top() + travel);
    v.p.rect_filled(base.expand(1.5), paint::round(round + 1.5), black(if l.dark { 0.55 } else { 0.4 }));
    v.p.rect_filled(base, paint::round(round), side);
    let down = travel * f.press.max(f.on * 0.55);
    let cap = Rect::from_min_size(rect.min + vec2(0.0, down), vec2(rect.width(), rect.height() - travel));
    if l.gradients {
        paint::vertical(&v.p, cap, round, mix(face, Color32::WHITE, 0.12), mix(face, Color32::BLACK, 0.06));
        let lit = if l.dark && !play { 0.2 } else { 0.55 };
        paint::rim(&v.p, cap, round, 1.0, |q| white(if q.y < cap.center().y { lit } else { 0.04 }));
    } else {
        v.p.rect_filled(cap, paint::round(round), face);
    }
    let off = if item.enabled { 1.0 } else { 0.3 };
    if play {
        v.play_glyph(cap.center(), cap.height() * 0.5, alpha(l.on_accent, off));
    } else {
        let size = cap.height() * if name.is_empty() { 0.72 } else { 0.46 };
        v.icon(cap.center(), size, item.icon, alpha(l.text, off));
    }
    if matches!(item.key, "shuffle" | "repeat" | "pin") {
        // A lamp set into the corner of the key.
        let lamp = cap.right_top() + vec2(-5.5, 5.5);
        v.p.circle_filled(lamp, 4.5, alpha(l.accent, 0.25 * f.on));
        v.p.circle_filled(lamp, 2.0, mix(alpha(l.text, 0.22), l.accent, f.on));
    }
    let labelled = !name.is_empty() && !l.compact;
    if labelled {
        let at = Rect::from_min_size(pos2(rect.left() - 4.0, rect.bottom() + 4.0), vec2(rect.width() + 8.0, LABEL));
        l.ty(13.0, 400.0, l.dim).tracked(0.4).draw(&v.p, at, Align::Center, name);
    } else {
        v.tip(&r, item.label);
    }
    v.focus_ring(&r, rect, round);
    r.clicked()
}

/// The volume knob: turn it by dragging up or right, or by scrolling.
fn knob(v: &mut View<'_>, c: Pos2, radius: f32) {
    let l = v.look.clone();
    let rect = Rect::from_center_size(c, Vec2::splat(radius * 2.0));
    let now = v.s.volume.unwrap_or(0.0);
    let info = || WidgetInfo::slider(true, f64::from(now * 100.0).round(), "Volume");
    let r = v.control("volume", rect, Sense::click_and_drag(), true, info).on_hover_and_drag_cursor(egui::CursorIcon::ResizeNeSw);
    if r.has_focus() {
        let filter = egui::EventFilter { vertical_arrows: true, ..Default::default() };
        v.ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
    }
    let d = r.drag_delta();
    if r.dragged() && d != Vec2::ZERO {
        v.send(Action::Volume((now + (d.x - d.y) / 150.0).clamp(0.0, 1.0)));
    }
    if r.double_clicked() {
        v.send(Action::Mute);
    }
    v.steps(&r, |v, n| v.send(Action::Nudge(n)));

    let f = v.feel(&r, false);
    let level = v.shown_volume();
    let direction = |t: f32| Vec2::angled(PI * (0.75 + 1.5 * t));
    // Engraved scale around the knob.
    for i in 0..=10 {
        let t = i as f32 / 10.0;
        let lit = level > 0.0 && t <= level + 0.001;
        let color = if lit { l.accent } else { mix(l.panel, l.text, if l.dark { 0.45 } else { 0.55 }) };
        let d = direction(t);
        v.p.line_segment([c + d * (radius - 3.5), c + d * radius], Stroke::new(1.75, color));
    }
    let cap = radius - 8.0;
    v.p.circle_filled(c + vec2(0.0, 2.5), cap + 1.0, black(if l.dark { 0.5 } else { 0.3 }));
    let face = mix(if l.dark { rgb(0x3D3F45) } else { rgb(0xF2EEE5) }, Color32::WHITE, 0.1 * f.hover.max(f.press));
    if l.gradients {
        let disc = Rect::from_center_size(c, Vec2::splat(cap * 2.0));
        paint::vertical(&v.p, disc, cap, mix(face, Color32::WHITE, 0.14), mix(face, Color32::BLACK, 0.14));
        paint::rim(&v.p, disc, cap, 1.0, |q| white(if q.y < c.y { 0.4 } else { 0.03 }));
        paint::vertical(&v.p, disc.shrink(cap * 0.2), cap, mix(face, Color32::BLACK, 0.07), mix(face, Color32::WHITE, 0.08));
    } else {
        v.p.circle_filled(c, cap, face);
    }
    let d = direction(level);
    v.p.line_segment([c + d * cap * 0.38, c + d * cap * 0.86], Stroke::new(2.75, l.accent));
    v.focus_ring(&r, rect, radius);
    v.tip(&r, &format!("Volume {:.0}%, double-click to mute", now * 100.0));
}
