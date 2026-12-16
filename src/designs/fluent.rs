//! Fluent: a native Windows 11 flyout. Acrylic, the system font and accent,
//! WinUI sliders and a command strip along the bottom.

use egui::{Align, Color32, CornerRadius, Rect, Vec2, pos2, vec2};

use crate::{
    config::*,
    flyout::{Condition, Desktop, Look, View},
    ui::{
        fonts,
        paint::{alpha, black, ensure_contrast, rgb, white},
    },
};

pub fn look(b: Look, desktop: &Desktop) -> Look {
    let dark = b.dark;
    let panel = if dark { rgb(0x2B2B2D) } else { rgb(0xF4F4F6) };
    Look {
        width: if b.compact { 320.0 } else { 364.0 },
        min_width: 300.0,
        pad: if b.compact { 12.0 } else { 16.0 },
        radius: 8.0,
        shadow: 0.7,
        opacity: if dark { 0.74 } else { 0.72 },
        wash: 0.22,
        panel,
        text: if dark { Color32::WHITE } else { rgb(0x1B1B1C) },
        dim: if dark { rgb(0xC9C9CC) } else { rgb(0x5A5A5E) },
        faint: if dark { white(0.28) } else { black(0.24) },
        line: if dark { white(0.11) } else { black(0.11) },
        accent: ensure_contrast(desktop.accent, panel, if dark { 5.0 } else { 3.4 }),
        family: fonts::SYSTEM,
        button_size: if b.compact { 32.0 } else { 36.0 },
        button_gap: 10.0,
        handle: HandleMode::Always,
        art_side: ArtPosition::Right,
        art_size: if b.compact { 56.0 } else { 96.0 },
        art_radius: 6.0,
        art_shadow: 0.35,
        open: WindowAnim::Slide,
        close: WindowAnim::Slide,
        ..b
    }
}

struct Heights {
    header: f32,
    main: f32,
    progress: f32,
    times: f32,
    transport: f32,
    footer: f32,
}

const PLAY: f32 = 1.2;

fn heights(l: &Look, cfg: &Config) -> Heights {
    let c = &cfg.controls;
    let mut lines = l.row(17.0);
    lines += if cfg.media.show_artist { l.row(13.0) + 2.0 } else { 0.0 };
    lines += if cfg.media.show_album && !l.compact { l.row(12.0) + 1.0 } else { 0.0 };
    let buttons = c.show_previous || c.show_play || c.show_next || c.show_shuffle || c.show_repeat || c.show_skip;
    Heights {
        header: if cfg.media.show_source || c.show_pin || c.show_close { 28.0 } else { 0.0 },
        main: if l.art { l.art_size.max(lines) } else { lines },
        progress: if c.show_progress { 20.0f32.max(l.bar_height + 8.0) } else { 0.0 },
        times: if c.show_progress && c.time != TimeDisplay::Hidden && !l.compact { l.row(11.5) } else { 0.0 },
        transport: if buttons { l.button_size * PLAY } else { 0.0 },
        footer: match (c.show_volume || c.show_settings, l.compact) {
            (false, _) => 0.0,
            (true, true) => 40.0,
            (true, false) => 48.0,
        },
    }
}

pub fn size(l: &Look, cfg: &Config) -> Vec2 {
    let h = heights(l, cfg);
    let mut y = l.pad - 4.0 + h.header;
    for (height, gap) in blocks(&h) {
        if height > 0.0 {
            y += gap * l.gap + height;
        }
    }
    vec2(l.width, y + l.pad + h.footer)
}

/// Blocks under the header with the gap above each.
fn blocks(h: &Heights) -> [(f32, f32); 4] {
    [(h.main, if h.header > 0.0 { 8.0 } else { 4.0 }), (h.progress, 12.0), (h.times, 0.0), (h.transport, 8.0)]
}

pub fn paint(v: &mut View<'_>, rect: Rect) {
    let h = heights(&v.look, v.cfg);
    let l = v.look.clone();
    v.surface(rect, l.radius, l.panel);
    let inner = rect.shrink2(vec2(l.pad, 0.0));

    let mut y = rect.top() + l.pad - 4.0;
    if h.header > 0.0 {
        let header = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), h.header));
        let mut x = header.right() + 4.0;
        let at = |x: f32| Rect::from_min_size(pos2(x - 28.0, header.top()), Vec2::splat(28.0));
        if v.cfg.controls.show_close {
            v.close_button(at(x));
            x -= 28.0;
        }
        if v.cfg.controls.show_pin {
            v.pin_button(at(x));
            x -= 28.0;
        }
        v.source(header.with_max_x(x - 12.0), &l.ty(12.0, 500.0, l.dim), Align::Min);
        y += h.header;
    }
    let [main, progress, times, transport] = blocks(&h).map(|(height, gap)| {
        let top = y + if height > 0.0 { gap * l.gap } else { 0.0 };
        y = top + height;
        Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), height))
    });

    let mut text = main;
    if l.art {
        let side = l.art_size.min(main.width() * 0.5);
        let left = l.art_side == ArtPosition::Left;
        let x = if left { main.left() } else { main.right() - side };
        let art = Rect::from_min_size(pos2(x, main.center().y - side * 0.5), Vec2::splat(side));
        v.cover(art, l.art_radius);
        let gap = v.gap(16.0);
        text = if left { text.with_min_x(art.right() + gap) } else { text.with_max_x(art.left() - gap) };
    }
    meta(v, text);

    if h.progress > 0.0 {
        let ink = v.ink();
        v.progress(progress.shrink2(vec2(2.0, 0.0)), ink);
    }
    if h.times > 0.0
        && let Some((a, b)) = v.times()
    {
        let ty = l.ty(11.5, 400.0, l.dim);
        ty.draw(&v.p, times, Align::Min, &a);
        ty.draw(&v.p, times, Align::Max, &b);
    }
    if h.transport > 0.0 {
        v.transport(transport, PLAY, 0.5);
    }
    if h.footer > 0.0 {
        footer(v, rect.with_min_y(rect.bottom() - h.footer));
    }
}

fn meta(v: &mut View<'_>, area: Rect) {
    let l = v.look.clone();
    let (title, artist, album) = (v.title_text().to_owned(), v.artist_text().to_owned(), v.album_text().to_owned());
    let mut rows = vec![(title, l.ty(17.0, l.title_weight, l.text), l.row(17.0))];
    if v.cfg.media.show_artist {
        rows.push((artist, l.ty(13.0, 400.0, l.dim), l.row(13.0) + 2.0));
    }
    if v.cfg.media.show_album && !l.compact {
        rows.push((album, l.ty(12.0, 400.0, alpha(l.dim, 0.8)), l.row(12.0) + 1.0));
    }
    rows.retain(|r| !r.0.is_empty() || v.s.condition == Condition::Loading);
    let total: f32 = rows.iter().map(|r| r.2).sum();
    let mut y = area.center().y - total * 0.5;
    for (text, ty, h) in rows {
        v.line(Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), h)), &ty, l.align, &text);
        y += h;
    }
}

/// The command strip: volume on the left, settings on the right.
fn footer(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    let r = l.radius.round() as u8;
    let corners = CornerRadius { nw: 0, ne: 0, sw: r, se: r };
    v.p.rect_filled(rect, corners, if l.dark { black(0.2) } else { black(0.05) });
    v.p.hline(rect.x_range(), rect.top() + 0.5, egui::Stroke::new(1.0, if l.dark { black(0.22) } else { black(0.07) }));
    let c = rect.center().y;
    let button = |x: f32| Rect::from_center_size(pos2(x, c), Vec2::splat(32.0));
    let mut right = rect.right() - l.pad;
    if v.cfg.controls.show_settings {
        v.settings_button(button(right - 10.0));
        right -= 42.0;
    }
    if v.has_volume() {
        v.mute_button(button(rect.left() + l.pad + 10.0));
        let value = l.ty(12.0, 500.0, l.dim);
        let percent = format!("{:.0}", v.s.volume.unwrap_or(0.0) * 100.0);
        let room = value.width_of(&v.p, "100");
        value.draw(&v.p, rect.with_min_x(right - room).with_max_x(right), Align::Max, &percent);
        let track = rect.with_min_x(rect.left() + l.pad + 38.0).with_max_x(right - room - 14.0);
        let ink = v.ink();
        v.volume(track, ink, 4.0);
    }
}
