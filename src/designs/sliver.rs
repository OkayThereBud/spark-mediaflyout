//! Sliver: everything on one slim strip. The scrubber is a barcode made from
//! the columns of the cover.

use egui::{Align, CornerRadius, Rect, Vec2, pos2, vec2};

use crate::{
    config::*,
    flyout::{
        Condition, Look, View,
        view::{Ink, Item},
    },
    media::Palette,
    ui::{
        fonts,
        paint::{alpha, ensure_contrast, mix, rgb, tone},
    },
};

pub fn look(b: Look, palette: Option<&Palette>) -> Look {
    let dark = b.dark;
    let (panel, text) = if dark { (rgb(0x0C0C0E), rgb(0xF5F4F0)) } else { (rgb(0xF7F6F2), rgb(0x141413)) };
    Look {
        width: if b.compact { 496.0 } else { 666.0 },
        min_width: if b.compact { 360.0 } else { 470.0 },
        pad: if b.compact { 10.0 } else { 14.0 },
        radius: 14.0,
        shadow: 0.75,
        panel,
        text,
        dim: mix(panel, text, 0.6),
        faint: mix(panel, text, 0.2),
        line: mix(panel, text, 0.13),
        accent: palette.map_or(rgb(if dark { 0x5AB0FF } else { 0x0B63CE }), |p| {
            ensure_contrast(tone(p.vibrant, 0.9, 0.5..=0.95), panel, 3.0)
        }),
        family: fonts::INSTRUMENT,
        button_size: if b.compact { 28.0 } else { 32.0 },
        button_gap: 2.0,
        bar: ProgressStyle::Barcode,
        bar_height: if b.compact { 7.0 } else { 14.0 },
        art_size: if b.compact { 68.0 } else { 104.0 },
        art_radius: 14.0,
        art_shadow: 0.0,
        art_anim: ArtAnim::Slide,
        open: WindowAnim::Slide,
        close: WindowAnim::Slide,
        ..b
    }
}

fn text_height(l: &Look, cfg: &Config) -> f32 {
    l.row(16.0) + if cfg.media.show_artist || cfg.media.show_album { l.row(12.5) } else { 0.0 }
}

fn bar_height(l: &Look, cfg: &Config) -> f32 {
    if cfg.controls.show_progress { l.bar_height } else { 0.0 }
}

pub fn size(l: &Look, cfg: &Config) -> Vec2 {
    let bar = bar_height(l, cfg);
    let gap = if bar > 0.0 { 10.0 * l.gap } else { 0.0 };
    let body = text_height(l, cfg).max(l.button_size * 1.2) + gap + bar + l.pad * 2.0;
    vec2(l.width, if l.art { body.max(l.art_size) } else { body })
}

pub fn paint(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    v.surface(rect, l.radius, l.panel);
    let mut body = rect.shrink2(vec2(l.pad + 2.0, l.pad));
    if l.art {
        // Flush with the strip: only the outer corners are round.
        let side = rect.height();
        let left = l.art_side != ArtPosition::Right;
        let r = l.art_radius.min(l.radius).round() as u8;
        let (x, corners) = if left {
            (rect.left(), CornerRadius { nw: r, sw: r, ne: 0, se: 0 })
        } else {
            (rect.right() - side, CornerRadius { ne: r, se: r, nw: 0, sw: 0 })
        };
        let art = Rect::from_min_size(pos2(x, rect.top()), Vec2::splat(side));
        let hit = v.cover_hit(art);
        v.cover_picture(art, corners);
        v.focus_ring(&hit, art.shrink(4.0), l.radius);
        let gap = v.gap(16.0);
        body = if left { body.with_min_x(art.right() + gap) } else { body.with_max_x(art.left() - gap) };
    }

    let bar = bar_height(&l, v.cfg);
    let top = if bar > 0.0 { body.with_max_y(body.bottom() - bar - v.gap(10.0)) } else { body };
    let right = controls(v, top);
    meta(v, top.with_max_x(right - v.gap(14.0)));

    if bar > 0.0 {
        let mut area = body.with_min_y(body.bottom() - bar);
        if !l.compact
            && let Some((a, b)) = v.times()
        {
            let ty = l.ty(11.0, 500.0, l.dim);
            let zero = ty.width_of(&v.p, "0:00");
            let (wa, wb) = (ty.width_of(&v.p, &a).max(zero), ty.width_of(&v.p, &b).max(zero));
            let row = area.expand2(vec2(0.0, 6.0));
            ty.clone().color(l.text).draw(&v.p, row.with_max_x(row.left() + wa), Align::Min, &a);
            ty.draw(&v.p, row.with_min_x(row.right() - wb), Align::Max, &b);
            area = area.with_min_x(area.left() + wa + 10.0).with_max_x(area.right() - wb - 10.0);
        }
        let ink = v.ink();
        v.progress(area, ink);
    }
}

fn meta(v: &mut View<'_>, area: Rect) {
    let l = v.look.clone();
    let credit = if l.compact { v.artist_text().to_owned() } else { v.credit() };
    let title = v.title_text().to_owned();
    let two = !credit.is_empty() || v.s.condition == Condition::Loading;
    let (a, b) = (l.row(16.0), if two { l.row(12.5) } else { 0.0 });
    let y = area.center().y - (a + b) * 0.5;
    let row = |top: f32, h: f32| Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), h));
    v.line(row(y, a), &l.ty(16.0, l.title_weight, l.text), l.align, &title);
    if two {
        v.line(row(y + a, b), &l.ty(12.5, 450.0, l.dim), l.align, &credit);
    }
}

/// Lays the controls out from the right edge and returns where they begin.
fn controls(v: &mut View<'_>, area: Rect) -> f32 {
    let l = v.look.clone();
    let c = area.center().y;
    let mut x = area.right();
    let small = 26.0;
    let at = |x: f32| Rect::from_center_size(pos2(x - small * 0.5 + 4.0, c), Vec2::splat(small));
    if v.cfg.controls.show_close {
        v.close_button(at(x));
        x -= small;
    }
    if v.cfg.controls.show_pin {
        v.pin_button(at(x));
        x -= small;
    }
    if v.cfg.controls.show_settings {
        v.settings_button(at(x));
        x -= small;
    }
    if v.has_volume() {
        x -= v.gap(8.0);
        if !l.compact {
            let w = 58.0;
            let ink = Ink { fill: l.text, track: l.faint, knob: l.text };
            v.volume(area.with_min_x(x - w).with_max_x(x), ink, 3.0);
            x -= w + 4.0;
        }
        v.mute_button(Rect::from_center_size(pos2(x - small * 0.5, c), Vec2::splat(small)));
        x -= small;
    }
    let mut items = v.items();
    if l.compact {
        items.retain(|i| !matches!(i.key, "shuffle" | "repeat"));
    }
    if !items.is_empty() {
        x -= v.gap(10.0);
        let units = items.len() as f32 + if items.iter().any(|i| i.key == "play") { 0.2 } else { 0.0 };
        let want = units * l.button_size + (items.len() - 1) as f32 * l.button_gap * l.gap;
        // The title keeps at least a third of the strip.
        let w = want.min((x - area.left()) * 0.62);
        let rects = v.place(&items, area.with_min_x(x - w).with_max_x(x), 1.2);
        for (item, r) in items.iter().zip(rects) {
            if button(v, item, r) {
                v.press(item);
            }
        }
        x -= w;
    }
    x
}

/// Bare glyphs; the play symbol is larger instead of sitting on a disc.
fn button(v: &mut View<'_>, item: &Item, r: Rect) -> bool {
    if item.key != "play" || v.look.button != ButtonStyle::Plain {
        return v.round_button(item, r, r.width() * 0.54, false);
    }
    let resp = v.bare_button(item.key, r, item.label, item.enabled, None);
    let f = v.feel(&resp, false);
    let l = &v.look;
    let c = alpha(mix(l.text, l.accent, f.hover), if item.enabled { 1.0 } else { 0.35 });
    v.play_glyph(r.center(), r.width() * (0.72 - 0.06 * f.press), c);
    v.focus_ring(&resp, r, r.width() * 0.5);
    v.tip(&resp, item.label);
    resp.clicked()
}
