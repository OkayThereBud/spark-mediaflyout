//! The app's own icon, drawn from code at whatever size is asked for.

use image::{Rgba, RgbaImage};

/// Distance from `(x, y)` to a rounded box centred on `(cx, cy)`.
fn rounded(x: f32, y: f32, (cx, cy): (f32, f32), (hw, hh): (f32, f32), r: f32) -> f32 {
    let (qx, qy) = ((x - cx).abs() - hw + r, (y - cy).abs() - hh + r);
    qx.max(qy).min(0.0) + qx.max(0.0).hypot(qy.max(0.0)) - r
}

/// Distance to the play triangle.
fn triangle(x: f32, y: f32) -> f32 {
    let (left, right, half) = (0.46, 0.79, 0.215);
    let slope = half / (right - left);
    let side = ((y - 0.5).abs() - (right - x) * slope) / (1.0 + slope * slope).sqrt();
    (left - x).max(side) - 0.012
}

/// A play symbol trailing two bars, on a blue tile.
pub fn render(size: u32) -> RgbaImage {
    let px = 1.0 / size as f32;
    // Small sizes need the tile to fill its box and thicker bars.
    let edge = if size <= 24 { 0.5 } else { 0.46 };
    let cover = |d: f32| (0.5 - d / px).clamp(0.0, 1.0);
    RgbaImage::from_fn(size, size, |ix, iy| {
        let (x, y) = ((ix as f32 + 0.5) * px, (iy as f32 + 0.5) * px);
        let tile = cover(rounded(x, y, (0.5, 0.5), (edge, edge), 0.22));
        let bar = |cx: f32, hh: f32| rounded(x, y, (cx, 0.5), (0.04, hh), 0.02);
        let ink = cover(triangle(x, y).min(bar(0.365, 0.2)).min(bar(0.235, 0.12)));
        let top = [0x3D, 0x9B, 0xFF];
        let bottom = [0x0B, 0x5C, 0xD6];
        let paper = [0xF5, 0xFA, 0xFF];
        let c = |i: usize| {
            let base = top[i] as f32 + (bottom[i] as f32 - top[i] as f32) * y;
            (base + (paper[i] as f32 - base) * ink) as u8
        };
        Rgba([c(0), c(1), c(2), (tile * 255.0) as u8])
    })
}
