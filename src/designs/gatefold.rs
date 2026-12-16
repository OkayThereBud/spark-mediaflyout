//! Gatefold: an opened record sleeve. The cover fills the left half, the
//! right half is printed in a colour from it with the title set as a block
//! whose lines all have the same width.

use egui::{Align, CornerRadius, Rect, Stroke, Vec2, pos2, vec2};

use crate::{
    config::*,
    flyout::{
        Condition, Look, View,
        view::{Ink, Item},
    },
    media::{Palette, art::luma},
    ui::{
        fonts,
        paint::{self, alpha, black, ensure_contrast, ink_on, mix, rgb, tone, white},
        text::Type,
    },
};

pub fn look(b: Look, palette: Option<&Palette>) -> Look {
    let dark = b.dark;
    // Printed in the darker or lighter of the cover's two main colours.
    let panel =
        match palette.map(|p| if luma(p.dominant) < luma(p.second) { (p.dominant, p.second) } else { (p.second, p.dominant) }) {
            Some((deep, _)) if dark => tone(deep, 0.75, 0.16..=0.4),
            Some((_, pale)) => tone(pale, 0.4, 0.8..=0.95),
            None => rgb(if dark { 0x24201D } else { 0xECE4D4 }),
        };
    let text = if dark { rgb(0xFBF8F2) } else { ink_on(panel) };
    let accent = palette.map_or(rgb(0x2F8CFF), |p| tone(p.vibrant, 0.9, 0.5..=1.0));
    Look {
        width: if b.compact { 540.0 } else { 728.0 },
        min_width: if b.compact { 460.0 } else { 600.0 },
        pad: if b.compact { 18.0 } else { 26.0 },
        radius: 5.0,
        border: 0.0,
        shadow: 0.85,
        panel,
        text,
        dim: mix(panel, text, 0.72),
        faint: mix(panel, text, 0.24),
        line: mix(panel, text, 0.16),
        accent: ensure_contrast(accent, panel, 3.2),
        family: fonts::ARCHIVO,
        title_weight: 800.0,
        icons: IconStyle::Bold,
        button_size: if b.compact { 34.0 } else { 40.0 },
        button_gap: 6.0,
        layout: ControlLayout::Left,
        bar_height: 3.0,
        art_size: if b.compact { 240.0 } else { 348.0 },
        art_radius: 5.0,
        art_shadow: 0.0,
        open: WindowAnim::Unfold,
        close: WindowAnim::Unfold,
        ..b
    }
}

pub fn size(l: &Look) -> Vec2 {
    // Room for the header, a title, credits, progress and transport.
    let needed = l.pad * 2.0 + 18.0 + 70.0 + l.row(15.0) + l.row(12.5) + l.row(11.5) + 40.0 * l.gap + l.button_size;
    let h = if l.art { l.art_size.max(needed) } else { needed.max(if l.compact { 220.0 } else { 300.0 }) };
    // Without a cover only the inside page remains.
    vec2(if l.art { l.width.max(h + 270.0) } else { (l.width * 0.56).max(320.0) }, h)
}

/// Only a sleeve with the cover on the left opens like a book.
pub fn hinge(l: &Look, rect: Rect) -> Option<f32> {
    (l.art && l.art_side != ArtPosition::Right).then(|| rect.left() + rect.height())
}

pub fn paint(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    v.surface(rect, l.radius, l.panel);
    let mut page = rect;
    if l.art {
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
        v.focus_ring(&hit, art.shrink(5.0), 0.0);
        let fold = if left { art.right() } else { art.left() };
        page = if left { page.with_min_x(fold) } else { page.with_max_x(fold) };
        if l.gradients {
            crease(v, rect, fold);
        }
    }
    inside(v, page.shrink(l.pad));
}

/// The fold: both halves dip towards it and the spine catches light.
fn crease(v: &View<'_>, rect: Rect, x: f32) {
    let band = |a: f32, b: f32| rect.with_min_x(x + a).with_max_x(x + b);
    paint::horizontal(&v.p, band(-26.0, 0.0), black(0.0), black(0.24));
    paint::horizontal(&v.p, band(0.0, 34.0), black(0.26), black(0.0));
    v.p.vline(x, rect.y_range(), Stroke::new(1.0, white(0.16)));
}

fn inside(v: &mut View<'_>, area: Rect) {
    let l = v.look.clone();
    let small = 26.0;
    let head = area.with_max_y(area.top() + 18.0);
    let mut x = area.right() + 4.0;
    let at = |x: f32| Rect::from_center_size(pos2(x - small * 0.5, head.center().y), Vec2::splat(small));
    if v.cfg.controls.show_close {
        v.close_button(at(x));
        x -= small + 2.0;
    }
    if v.cfg.controls.show_pin {
        v.pin_button(at(x));
        x -= small + 2.0;
    }
    if v.cfg.controls.show_settings {
        v.settings_button(at(x));
        x -= small + 2.0;
    }
    v.source(head.with_max_x(x - 6.0), &l.ty(12.0, 650.0, l.dim).wide(110.0), Align::Min);

    // Bottom up: transport, then progress. The title gets the rest.
    let mut bottom = area.bottom();
    let mut take = |h: f32, gap: f32| {
        let r = area.with_min_y(bottom - h).with_max_y(bottom);
        bottom -= h + gap;
        r
    };
    let items = v.items();
    if !items.is_empty() || v.has_volume() {
        let row = take(l.button_size, v.gap(14.0));
        transport(v, row, &items);
    }
    if v.cfg.controls.show_progress {
        if let Some((a, b)) = v.times() {
            let r = take(l.row(11.5), 5.0);
            let ty = l.ty(11.5, 550.0, l.dim);
            ty.draw(&v.p, r, Align::Min, &a);
            ty.draw(&v.p, r, Align::Max, &b);
        }
        let r = take(l.bar_height, v.gap(if l.compact { 12.0 } else { 18.0 }));
        let ink = Ink { fill: l.text, track: l.faint, knob: l.text };
        v.progress(r, ink);
    }
    let top = head.bottom() + v.gap(if l.compact { 8.0 } else { 16.0 });
    title(v, area.with_min_y(top).with_max_y(bottom));
}

fn transport(v: &mut View<'_>, row: Rect, items: &[Item]) {
    let l = v.look.clone();
    let mut zone = row;
    if v.has_volume() {
        let w = (row.width() * 0.2).clamp(44.0, 84.0);
        let slider = row.with_min_x(row.right() - w);
        let ink = Ink { fill: l.text, track: l.faint, knob: l.text };
        v.volume(slider, ink, 3.0);
        v.mute_button(Rect::from_center_size(pos2(slider.left() - 18.0, row.center().y), Vec2::splat(28.0)));
        zone = zone.with_max_x(slider.left() - 40.0);
    }
    // Flush left: the first glyph, not its hit area, lines up with the text.
    let bare = items.first().is_some_and(|i| i.key != "play") && l.button == ButtonStyle::Plain;
    let nudge = if bare && l.layout == ControlLayout::Left { l.button_size * 0.22 } else { 0.0 };
    let rects = v.place(items, zone.with_min_x(zone.left() - nudge), 1.3);
    for (item, r) in items.iter().zip(rects) {
        let clicked = if item.key == "play" { stamp(v, item, r) } else { v.round_button(item, r, r.width() * 0.5, false) };
        if clicked {
            v.press(item);
        }
    }
}

/// The play button: a solid printed block.
fn stamp(v: &mut View<'_>, item: &Item, r: Rect) -> bool {
    let l = v.look.clone();
    let block = Rect::from_center_size(r.center(), vec2(r.width(), l.button_size.min(r.width())));
    let resp = v.bare_button(item.key, block, item.label, item.enabled, None);
    let f = v.feel(&resp, false);
    let fill = mix(l.text, l.accent, f.hover);
    v.p.rect_filled(block.shrink(f.press * 1.5), 2.0, alpha(fill, if item.enabled { 1.0 } else { 0.35 }));
    v.play_glyph(block.center(), block.height() * 0.52, ink_on(fill));
    v.focus_ring(&resp, block, 2.0);
    v.tip(&resp, item.label);
    resp.clicked()
}

/// A title broken into lines that share one size and, through the width axis
/// of the typeface, one width.
#[derive(Clone, Debug)]
pub struct Lockup {
    key: (String, u32, u32, Type),
    /// `None` when the title cannot be set this way.
    lines: Option<(f32, Vec<(String, f32)>)>,
}

const NARROW: f32 = 62.0;
const WIDE: f32 = 125.0;
const LEADING: f32 = 0.98;
const MAX_SIZE: f32 = 84.0;

/// Breaks `text` into one to three lines and finds the size and line widths
/// that fill `width` x `height` best.
fn fit(v: &View<'_>, text: &str, width: f32, height: f32, ty: &Type) -> Option<(f32, Vec<(String, f32)>)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() || words.len() > 12 {
        return None;
    }
    // Widths scale linearly with size, so measure at a reference size.
    const REF: f32 = 40.0;
    let measure = |line: &str, wdth: f32| {
        let mut t = ty.clone().wide(wdth);
        t.size = REF;
        t.width_of(&v.p, line) / REF
    };
    let mut best: Option<(f32, f32, Vec<String>)> = None;
    // Every set bit is a line break after that word.
    for breaks in (0u32..1 << (words.len() - 1)).filter(|b| b.count_ones() <= 2) {
        let mut lines = vec![words[0].to_owned()];
        for (i, w) in words.iter().enumerate().skip(1) {
            match lines.last_mut() {
                Some(l) if breaks & 1 << (i - 1) == 0 => {
                    l.push(' ');
                    l.push_str(w);
                }
                _ => lines.push((*w).to_owned()),
            }
        }
        let widest = lines.iter().map(|l| measure(l, NARROW)).fold(0.01, f32::max);
        let size = (height / (lines.len() as f32 * LEADING)).min(width / widest).min(MAX_SIZE);
        // Lines that stay short even when stretched spoil the block.
        let fill = lines.iter().map(|l| (measure(l, WIDE) * size / width).min(1.0)).sum::<f32>() / lines.len() as f32;
        let score = size * fill * fill;
        if best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, size, lines));
        }
    }
    let (_, size, lines) = best?;
    if size < 17.0 {
        return None;
    }
    let justified = lines.into_iter().map(|l| {
        let (mut lo, mut hi) = (NARROW, WIDE);
        for _ in 0..7 {
            let mid = (lo + hi) * 0.5;
            if measure(&l, mid) * size <= width { lo = mid } else { hi = mid }
        }
        (l, lo)
    });
    Some((size, justified.collect()))
}

fn title(v: &mut View<'_>, area: Rect) {
    let l = v.look.clone();
    let (artist, album) = (v.artist_text().to_owned(), v.album_text().to_owned());
    let loading = v.s.condition == Condition::Loading;
    let artist_row = if artist.is_empty() && !loading { 0.0 } else { l.row(15.0) };
    let album_row = if album.is_empty() && !loading { 0.0 } else { l.row(12.5) };
    let room = area.height() - artist_row - album_row - 14.0;
    let mut y = area.top();
    if loading {
        v.line(Rect::from_min_size(area.min, vec2(area.width(), 44.0)), &l.ty(42.0, 800.0, l.text), Align::Min, "");
        y += 52.0;
    } else {
        y += heading(v, Rect::from_min_size(area.min, vec2(area.width(), room))) + 8.0;
    }
    let mut row = |h: f32| {
        let r = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), h));
        y += h;
        r
    };
    if artist_row > 0.0 {
        v.line(row(artist_row), &l.ty(15.0, 650.0, l.text), l.align, &artist);
    }
    if album_row > 0.0 {
        v.line(row(album_row), &l.ty(12.5, 450.0, l.dim), l.align, &album);
    }
}

/// Draws the title and returns the height it used.
fn heading(v: &mut View<'_>, area: Rect) -> f32 {
    let l = v.look.clone();
    let text = v.title_text().to_owned();
    let ty = l.ty(40.0, l.title_weight, l.text);
    // A smaller text size setting leaves air instead of being ignored.
    let room = area.height() * l.text_scale.min(1.0);
    let key = (text.clone(), area.width() as u32, room as u32, ty.clone());
    let lines = match &v.state.lockup {
        Some(k) if k.key == key => k.lines.clone(),
        _ => {
            let lines = fit(v, &text, area.width(), room, &ty);
            v.state.lockup = Some(Lockup { key, lines: lines.clone() });
            lines
        }
    };
    let k = v.swap;
    let shift = (1.0 - k) * 22.0 * v.state.direction;
    let Some((size, lines)) = lines else {
        // Titles that resist fitting are set as ordinary text.
        let t = l.ty(19.0, l.title_weight, alpha(l.text, k)).wide(80.0);
        let rows = (area.height() / (t.size * 1.25)).floor().clamp(1.0, 4.0) as usize;
        let g = t.wrapped(&v.p, &text, area.width(), rows);
        let h = g.size().y;
        v.p.galley(area.min + vec2(shift, 0.0), g, l.text);
        return h;
    };
    let h = size * LEADING;
    for (i, (line, wdth)) in lines.iter().enumerate() {
        let mut t = ty.clone().wide(*wdth).color(alpha(l.text, k));
        t.size = size;
        let g = t.line(&v.p, line);
        let x = match l.align {
            Align::Center => area.center().x - g.size().x * 0.5,
            // Optical margin: large letters carry side bearing.
            _ => area.left() - size * 0.04,
        };
        let y = area.top() + i as f32 * h + (h - g.size().y) * 0.5;
        v.p.galley(pos2(x + shift * (1.0 + 0.5 * i as f32), y), g, l.text);
    }
    // Leave room for descenders.
    h * lines.len() as f32 + size * 0.1
}
