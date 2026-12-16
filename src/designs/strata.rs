//! Strata: no panel at all. Separate sheets of glass float over the desktop
//! at different depths, with a liquid volume column at the side.

use egui::{Align, Color32, Pos2, Rect, Vec2, pos2, vec2};

use crate::{
    config::*,
    flyout::{Look, View, view::Ink},
    media::Palette,
    ui::{
        fonts,
        gallery::Variant,
        paint::{self, alpha, black, ensure_contrast, mix, rgb, tone, white},
    },
};

pub fn look(b: Look, palette: Option<&Palette>) -> Look {
    let dark = b.dark;
    let panel = if dark { rgb(0x15161F) } else { rgb(0xF3F5FB) };
    Look {
        width: if b.compact { 268.0 } else { 356.0 },
        min_width: 240.0,
        pad: if b.compact { 12.0 } else { 18.0 },
        radius: 28.0,
        border: 1.25,
        shadow: 0.65,
        opacity: if dark { 0.46 } else { 0.6 },
        panel,
        text: if dark { Color32::WHITE } else { rgb(0x14151C) },
        dim: if dark { white(0.74) } else { black(0.64) },
        faint: if dark { white(0.2) } else { black(0.14) },
        line: white(if dark { 0.5 } else { 0.95 }),
        accent: palette.map_or(rgb(if dark { 0x9DB4FF } else { 0x3F5BD9 }), |p| {
            ensure_contrast(tone(p.vibrant, if dark { 0.6 } else { 0.9 }, 0.6..=1.0), panel, if dark { 7.0 } else { 3.0 })
        }),
        family: fonts::OUTFIT,
        title_weight: 500.0,
        align: Align::Center,
        button_size: if b.compact { 34.0 } else { 40.0 },
        button_gap: 8.0,
        bar_height: 6.0,
        handle: HandleMode::Never,
        art_size: if b.compact { 212.0 } else { 296.0 },
        art_radius: 34.0,
        art_shadow: 0.6,
        art_anim: ArtAnim::Zoom,
        open: WindowAnim::Scale,
        close: WindowAnim::Scale,
        ..b
    }
}

/// Where the sheets go, relative to the top-left corner.
struct Sheets {
    art: Rect,
    plate: Rect,
    transport: Rect,
    volume: Rect,
    gear: Option<Rect>,
    pin: Option<Rect>,
    close: Option<Rect>,
    size: Vec2,
}

fn sheets(l: &Look, cfg: &Config) -> Sheets {
    let c = &cfg.controls;
    let gap = 12.0 * l.gap;
    let side = if l.compact { 40.0 } else { 48.0 };
    let column = if c.show_volume || c.show_settings || c.show_pin || c.show_close { side + gap } else { 0.0 };
    let main = l.width - column;
    let art = if l.art { l.art_size.min(main) } else { 0.0 };

    let mut plate = l.pad * 2.0 - 6.0 + l.row(21.0);
    if cfg.media.show_artist || cfg.media.show_album {
        plate += l.row(13.5) + 2.0;
    }
    if c.show_progress {
        plate += 10.0 * l.gap + l.bar_height;
        if c.time != TimeDisplay::Hidden && !l.compact {
            plate += l.row(11.0) + 5.0;
        }
    }
    let (overlap, inset) = if l.art { (plate * 0.46, 14.0) } else { (0.0, 0.0) };
    let right = l.art_side == ArtPosition::Right;
    let x = if right { column } else { 0.0 };
    let art_rect = Rect::from_min_size(pos2(x + (main - art) * 0.5, 0.0), Vec2::splat(art));
    let plate_rect = Rect::from_min_size(pos2(x + inset, art - overlap), vec2(main - inset * 2.0, plate));
    let bar = l.button_size * 1.25 + if l.compact { 12.0 } else { 20.0 };
    let transport = Rect::from_min_size(pos2(x, plate_rect.bottom() + gap), vec2(main, bar));
    let h = transport.bottom();

    // The side column, from the bottom up: settings, pin, close, then volume.
    let cx = if right { 0.0 } else { main + gap };
    let mut bottom = h;
    let mut round = |show: bool| {
        show.then(|| {
            let r = Rect::from_min_size(pos2(cx, bottom - side), Vec2::splat(side));
            bottom -= side + gap;
            r
        })
    };
    let (gear, pin, close) = (round(c.show_settings), round(c.show_pin), round(c.show_close));
    let volume = Rect::from_min_max(pos2(cx, art * 0.1), pos2(cx + side, bottom));
    Sheets { art: art_rect, plate: plate_rect, transport, volume, gear, pin, close, size: vec2(l.width, h) }
}

pub fn size(l: &Look, cfg: &Config) -> Vec2 {
    sheets(l, cfg).size
}

pub fn paint(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    let s = sheets(&l, v.cfg);
    // Sheets drift against each other as the pointer moves.
    let ctx = v.ui.ctx().clone();
    let still = v.motion.still() || !v.motion.hover;
    let aim = match ctx.pointer_hover_pos().filter(|p| !still && rect.contains(*p)) {
        Some(p) => (p - rect.center()) / rect.size(),
        None => Vec2::ZERO,
    };
    let drift = vec2(
        ctx.animate_value_with_time(v.id.with("drift-x"), aim.x, 0.3),
        ctx.animate_value_with_time(v.id.with("drift-y"), aim.y, 0.3),
    );
    let (age, motion) = (v.age, v.motion);
    let place = |r: Rect, depth: f32, order: f32| {
        let t = if motion.still() { 1.0 } else { (age - order * 0.05) / (motion.duration * 1.8) };
        if t < 1.0 {
            ctx.request_repaint();
        }
        r.translate(rect.min.to_vec2() + drift * depth + vec2(0.0, (1.0 - motion.ease(t)) * (16.0 + order * 12.0)))
    };

    let art = place(s.art, -5.0, 0.0);
    if l.art {
        let r = l.art_radius.min(art.width() * 0.5);
        v.cover(art, r);
        paint::rim(&v.p, art, r, l.border, |q| white(0.4 * light(q, art)));
    }

    let transport = place(s.transport, 3.0, 2.0);
    glass(v, transport, l.radius * 1.3, None);
    v.transport(transport.shrink2(vec2(l.pad * 0.7, 0.0)), 1.25, 0.5);

    let plate = place(s.plate, 6.0, 1.0);
    glass(v, plate, l.radius * 0.86, l.art.then_some(art));
    meta(v, plate);

    if let Some(r) = s.gear {
        let r = place(r, 2.0, 3.0);
        glass(v, r, l.radius, None);
        v.settings_button(r.shrink(6.0));
    }
    if let Some(r) = s.pin {
        let r = place(r, 2.0, 2.5);
        glass(v, r, l.radius, None);
        v.pin_button(r.shrink(6.0));
    }
    if let Some(r) = s.close {
        let r = place(r, 2.0, 2.0);
        glass(v, r, l.radius, None);
        v.close_button(r.shrink(6.0));
    }
    if v.has_volume() && s.volume.height() > 40.0 {
        volume(v, place(s.volume, 4.0, 1.5));
    }
}

/// Light falls from the top left and glances off the bottom right.
fn light(q: Pos2, r: Rect) -> f32 {
    let t = ((q.x - r.left()) / r.width() * 0.45 + (q.y - r.top()) / r.height() * 0.55).clamp(0.0, 1.0);
    let top = (1.0 - t * 1.9).max(0.0);
    let bottom = ((t - 0.72) * 2.0).max(0.0) * 0.6;
    0.12 + 0.88 * top.max(bottom)
}

/// One sheet of glass. `over` is the cover it overlaps, if any, which is then
/// seen frosted through it.
fn glass(v: &mut View<'_>, rect: Rect, radius: f32, over: Option<Rect>) {
    let l = v.look.clone();
    let radius = radius.min(rect.width().min(rect.height()) * 0.5);
    // The rim replaces the flat border.
    v.look.border = 0.0;
    v.surface(rect, radius, Color32::TRANSPARENT);
    v.look.border = l.border;
    if let (Some(art), Some(cover), true) = (over, v.s.art.clone(), l.opacity < 1.0) {
        let shared = art.intersect(rect);
        if shared.is_positive() {
            let ctx = v.ui.ctx().clone();
            let id = v.state.gallery.get(&ctx, &cover, 48.0, Variant::Wash);
            let d = (rect.min - art.min) / art.width();
            let uv = Rect::from_min_size(pos2(d.x, d.y), rect.size() / art.width());
            // The glass also softens the lower edge of the cover.
            let soft = shared.bottom() - 18.0;
            let clip = v.p.clip_rect().intersect(rect.with_max_y(soft));
            paint::image(&v.p.with_clip_rect(clip), rect, paint::round(radius), id, uv, Color32::WHITE);
            let edge = Rect::from_min_max(pos2(rect.left(), soft), pos2(rect.right(), shared.bottom() + 16.0));
            let at = |y: f32| uv.top() + (y - rect.top()) / rect.height() * uv.height();
            let strip = Rect::from_min_max(pos2(uv.left(), at(edge.top())), pos2(uv.right(), at(edge.bottom()).min(1.0)));
            paint::image_fade(&v.p, edge, id, strip, Color32::WHITE);
        }
    }
    let lift = match (l.gradients, l.dark) {
        (false, _) => 0.0,
        (true, true) => 0.1,
        (true, false) => 0.35,
    };
    let top = alpha(mix(l.panel, Color32::WHITE, lift), l.opacity);
    paint::vertical(&v.p, rect, radius, top, alpha(l.panel, (l.opacity * 1.12).min(1.0)));
    let k = f32::from(l.line.a()) / 255.0;
    paint::rim(&v.p, rect, radius, l.border, |q| white(k * light(q, rect)));
}

fn meta(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    let area = rect.shrink2(vec2(l.pad, l.pad - 3.0));
    let mut y = area.top();
    let mut row = |h: f32| {
        let r = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), h));
        y += h;
        r
    };
    let title = v.title_text().to_owned();
    v.line(row(l.row(21.0)), &l.ty(21.0, l.title_weight, l.text), l.align, &title);
    if v.cfg.media.show_artist || v.cfg.media.show_album {
        let credit = if l.compact { v.artist_text().to_owned() } else { v.credit() };
        v.line(row(l.row(13.5) + 2.0), &l.ty(13.5, 400.0, l.dim), l.align, &credit);
    }
    if v.cfg.controls.show_progress {
        row(10.0 * l.gap);
        let ink = Ink { fill: l.text, track: l.faint, knob: l.text };
        v.progress(row(l.bar_height), ink);
        if !l.compact
            && let Some((a, b)) = v.times()
        {
            row(5.0);
            let r = row(l.row(11.0));
            let ty = l.ty(11.0, 500.0, l.dim);
            ty.draw(&v.p, r, Align::Min, &a);
            ty.draw(&v.p, r, Align::Max, &b);
            v.source(r.shrink2(vec2(44.0, 0.0)), &ty.color(alpha(l.dim, 0.85)), Align::Center);
        }
    }
}

/// A glass tube filled to the current level.
fn volume(v: &mut View<'_>, rect: Rect) {
    let l = v.look.clone();
    let radius = l.radius.min(rect.width() * 0.5);
    glass(v, rect, radius, None);
    let r = v.volume_drag(rect, rect, true);
    let f = v.feel(&r, false);
    let level = v.shown_volume();
    let inner = rect.shrink(4.0 - f.hover);
    let y = inner.bottom() - inner.height() * level;
    let tube = v.p.with_clip_rect(v.p.clip_rect().intersect(inner.with_min_y(y)));
    let fill = alpha(l.accent, 0.92);
    let top = if l.gradients { mix(fill, Color32::WHITE, 0.25) } else { fill };
    paint::vertical(&tube, inner, (radius - 4.0).max(0.0), top, fill);
    if level > 0.02 && level < 0.99 {
        // The meniscus catches the light.
        tube.rect_filled(inner.with_min_y(y - 1.0).with_max_y(y + 1.5), 0.0, white(0.6));
    }
    let at = pos2(rect.center().x, rect.bottom() - rect.width() * 0.5);
    let covered = level * inner.height() > rect.width() * 0.5;
    v.icon(at, 20.0, v.volume_icon(), if covered { l.on_accent } else { l.text });
    v.focus_ring(&r, rect, radius);
    v.tip(&r, &format!("Volume {:.0}%", v.s.volume.unwrap_or(0.0) * 100.0));
}
