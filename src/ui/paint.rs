//! Shapes egui does not have: gradients, rim light and shadows that stay
//! outside translucent panels. All are plain vertex-coloured meshes.

use egui::{
    Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, TextureId, Vec2,
    epaint::{RectShape, Vertex, WHITE_UV},
    lerp, pos2, vec2,
};

use crate::media::art::luma;

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn white(a: f32) -> Color32 {
    alpha(Color32::WHITE, a)
}

pub fn black(a: f32) -> Color32 {
    Color32::from_black_alpha((a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Contrast ratio as defined by WCAG.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let l = |c: Color32| {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (a, b) = (l(a) + 0.05, l(b) + 0.05);
    a.max(b) / a.min(b)
}

/// Whichever of near-black and white is easier to read on `bg`.
pub fn ink_on(bg: Color32) -> Color32 {
    let dark = rgb(0x111113);
    if contrast(bg, dark) > contrast(bg, Color32::WHITE) * 1.25 { dark } else { Color32::WHITE }
}

/// Moves `c` towards black or white until it stands out from `bg`.
pub fn ensure_contrast(c: Color32, bg: Color32, ratio: f32) -> Color32 {
    let target = if luma(bg) > 0.5 { Color32::BLACK } else { Color32::WHITE };
    (0..=10).map(|i| mix(c, target, i as f32 * 0.09)).find(|k| contrast(*k, bg) >= ratio).unwrap_or(target)
}

/// Scales lightness and saturation in HSV; used to tame cover colours.
pub fn tone(c: Color32, max_sat: f32, value: std::ops::RangeInclusive<f32>) -> Color32 {
    let mut h = egui::ecolor::Hsva::from(c);
    // Hsva is linear; work on the gamma-encoded value, which matches perception.
    let v = h.v.powf(1.0 / 2.2).clamp(*value.start(), *value.end());
    h.v = v.powf(2.2);
    h.s = h.s.min(max_sat);
    h.into()
}

pub fn round(r: f32) -> CornerRadius {
    CornerRadius::same(r.clamp(0.0, 255.0).round() as u8)
}

/// Points along a rounded rectangle, clockwise, with outward normals.
/// Corners are never sharper than a point, so that insets stay convex.
fn outline(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    let r = radius.max(1.0).min(rect.width().min(rect.height()) * 0.5);
    let steps = ((r * 0.9) as usize).clamp(3, 24);
    let mut out = Vec::with_capacity(4 * (steps + 1));
    let inner = rect.shrink(r);
    for (corner, quarter) in
        [(inner.right_top(), 3.0), (inner.right_bottom(), 0.0), (inner.left_bottom(), 1.0), (inner.left_top(), 2.0)]
    {
        for i in 0..=steps {
            let a = (quarter + i as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
            let n = vec2(a.cos(), a.sin());
            out.push((corner + n * r, n));
        }
    }
    out
}

/// Joins consecutive closed rings of `n` vertices with triangles.
fn stitch(mesh: &mut Mesh, first: u32, n: u32, rings: u32) {
    for k in 0..rings - 1 {
        for i in 0..n {
            let (a, b) = (first + k * n + i, first + k * n + (i + 1) % n);
            mesh.add_triangle(a, b, a + n);
            mesh.add_triangle(b, b + n, a + n);
        }
    }
}

/// A rounded rectangle whose colour is a linear function of position.
pub fn gradient(p: &Painter, rect: Rect, radius: f32, color: impl Fn(Pos2) -> Color32) {
    let half_px = 0.5 / p.pixels_per_point();
    let pts = outline(rect, radius);
    let n = pts.len() as u32;
    let mut mesh = Mesh::default();
    for (pos, normal) in &pts {
        mesh.colored_vertex(*pos - *normal * half_px, color(*pos));
    }
    for (pos, normal) in &pts {
        mesh.colored_vertex(*pos + *normal * half_px, Color32::TRANSPARENT);
    }
    for i in 1..n - 1 {
        mesh.add_triangle(0, i, i + 1);
    }
    stitch(&mut mesh, 0, n, 2);
    p.add(Shape::mesh(mesh));
}

pub fn vertical(p: &Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    gradient(p, rect, radius, |q| mix(top, bottom, (q.y - rect.top()) / rect.height().max(1.0)));
}

pub fn horizontal(p: &Painter, rect: Rect, left: Color32, right: Color32) {
    quad(p, [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()], [left, right, right, left]);
}

/// An inner outline whose colour depends on position: light on a glass edge.
pub fn rim(p: &Painter, rect: Rect, radius: f32, width: f32, color: impl Fn(Pos2) -> Color32) {
    if width <= 0.0 {
        return;
    }
    let half_px = 0.5 / p.pixels_per_point();
    let pts = outline(rect, radius);
    let n = pts.len() as u32;
    let mut mesh = Mesh::default();
    for (inset, on) in [(-half_px, false), (half_px, true), ((width - half_px).max(half_px), true), (width + half_px, false)] {
        for (pos, normal) in &pts {
            mesh.colored_vertex(*pos - *normal * inset, if on { color(*pos) } else { Color32::TRANSPARENT });
        }
    }
    stitch(&mut mesh, 0, n, 4);
    p.add(Shape::mesh(mesh));
}

/// Distance from `q` to the edge of a rounded rectangle, negative inside.
pub fn sdf(q: Pos2, rect: Rect, r: f32) -> f32 {
    let d = (q - rect.center()).abs() - rect.size() * 0.5 + Vec2::splat(r);
    d.max(Vec2::ZERO).length() + d.x.max(d.y).min(0.0) - r
}

/// A soft shadow drawn only outside `rect`, so that it does not darken
/// whatever shows through a translucent panel.
pub fn shadow(p: &Painter, rect: Rect, radius: f32, offset: Vec2, blur: f32, color: Color32) {
    if color.a() == 0 || blur <= 0.0 {
        return;
    }
    const RINGS: u32 = 14;
    let radius = radius.min(rect.width().min(rect.height()) * 0.5);
    let caster = rect.translate(offset).shrink(blur * 0.08);
    let reach = blur + offset.length();
    // Straight edges need intermediate points because the offset makes the
    // falloff vary along them.
    let mut pts: Vec<(Pos2, Vec2)> = Vec::new();
    let base = outline(rect, radius.max(0.5));
    for (i, &(a, na)) in base.iter().enumerate() {
        let (b, nb) = base[(i + 1) % base.len()];
        let parts = ((a.distance(b) / 24.0).ceil() as usize).max(1);
        for k in 0..parts {
            let t = k as f32 / parts as f32;
            pts.push((a.lerp(b, t), (na * (1.0 - t) + nb * t).normalized()));
        }
    }
    let mut mesh = Mesh::default();
    for k in 0..RINGS {
        let t = k as f32 / (RINGS - 1) as f32;
        let d = reach * t * t;
        for (pos, normal) in &pts {
            let q = *pos + *normal * d;
            // Logistic approximation of a Gaussian-blurred edge, pinned to
            // zero at the outermost ring.
            let s = sdf(q, caster, radius) / (blur * 0.42);
            let a = 1.0 / (1.0 + (1.7 * s).exp()) * (1.0 - t.powi(3));
            mesh.colored_vertex(q, alpha(color, a));
        }
    }
    stitch(&mut mesh, 0, pts.len() as u32, RINGS);
    p.add(Shape::mesh(mesh));
}

/// A textured rounded rectangle.
pub fn image(p: &Painter, rect: Rect, radius: impl Into<CornerRadius>, tex: TextureId, uv: Rect, tint: Color32) {
    p.add(RectShape::filled(rect, radius, tint).with_texture(tex, uv));
}

/// A textured rectangle that fades out towards its lower edge.
pub fn image_fade(p: &Painter, rect: Rect, tex: TextureId, uv: Rect, tint: Color32) {
    let mut mesh = Mesh::with_texture(tex);
    let fade = alpha(tint, 0.0);
    for (pos, uv, color) in [
        (rect.left_top(), uv.left_top(), tint),
        (rect.right_top(), uv.right_top(), tint),
        (rect.right_bottom(), uv.right_bottom(), fade),
        (rect.left_bottom(), uv.left_bottom(), fade),
    ] {
        mesh.vertices.push(Vertex { pos, uv, color });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

pub const FULL_UV: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// Vertical columns in the given colours.
pub fn columns(p: &Painter, rect: Rect, count: usize, gap: f32, color: impl Fn(usize) -> Color32) {
    let mut mesh = Mesh::default();
    let w = rect.width() / count as f32;
    let snap = |x: f32| (x * p.pixels_per_point()).round() / p.pixels_per_point();
    for i in 0..count {
        let x0 = snap(rect.left() + i as f32 * w);
        let x1 = snap(rect.left() + (i + 1) as f32 * w - gap);
        mesh.add_colored_rect(Rect::from_min_max(pos2(x0, rect.top()), pos2(x1, rect.bottom())), color(i));
    }
    p.add(Shape::mesh(mesh));
}

/// A ring segment from angle `from` to `to` (radians, clockwise from the right).
pub fn arc(p: &Painter, center: Pos2, radius: f32, width: f32, from: f32, to: f32, color: Color32) {
    let n = (((to - from).abs() * radius / 2.0) as usize).clamp(2, 96);
    let pts = (0..=n).map(|i| center + Vec2::angled(lerp(from..=to, i as f32 / n as f32)) * radius).collect();
    p.add(Shape::line(pts, egui::Stroke::new(width, color)));
}

/// A filled triangle fan for simple convex polygons with antialiasing.
pub fn polygon(p: &Painter, pts: Vec<Pos2>, color: Color32) {
    p.add(Shape::convex_polygon(pts, color, egui::Stroke::NONE));
}

/// A mesh quad with one colour per corner: left-top, right-top, right-bottom, left-bottom.
pub fn quad(p: &Painter, pts: [Pos2; 4], colors: [Color32; 4]) {
    let mut mesh = Mesh::default();
    for (pos, color) in pts.into_iter().zip(colors) {
        mesh.vertices.push(Vertex { pos, uv: WHITE_UV, color });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_helpers_are_readable() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.1);
        for bg in [0x000000, 0xFFFFFF, 0x808080, 0xE85D3A, 0x1144CC, 0xF7E94A] {
            assert!(contrast(ink_on(rgb(bg)), rgb(bg)) >= 3.0, "{bg:06x}");
            assert!(contrast(ensure_contrast(rgb(0x777777), rgb(bg), 3.0), rgb(bg)) >= 3.0, "{bg:06x}");
        }
    }

    #[test]
    fn sdf_signs() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 50.0));
        assert!(sdf(pos2(50.0, 25.0), r, 10.0) < 0.0);
        assert!((sdf(pos2(110.0, 25.0), r, 10.0) - 10.0).abs() < 1e-4);
        assert!(sdf(pos2(0.0, 0.0), r, 10.0) > 0.0);
    }
}
