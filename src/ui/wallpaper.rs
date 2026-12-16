//! A stand-in desktop for the design studio: soft folds of cloth under a
//! low light, so that glass and shadows have something to work with.

use image::{Rgba, RgbaImage};

use super::backdrop::{PixelRect, Snapshot};

/// Renders the wallpaper at `w` x `h`.
pub fn render(w: u32, h: u32, dark: bool) -> RgbaImage {
    let (deep, mid, lit, hot) = if dark {
        ([0.045, 0.065, 0.085], [0.10, 0.20, 0.25], [0.31, 0.45, 0.46], [0.93, 0.55, 0.36])
    } else {
        ([0.52, 0.66, 0.70], [0.74, 0.83, 0.84], [0.93, 0.94, 0.91], [0.98, 0.74, 0.58])
    };
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| {
        let t = t.clamp(0.0, 1.0);
        [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
    };
    let aspect = w as f32 / h as f32;
    RgbaImage::from_fn(w, h, |px, py| {
        let (x, y) = (px as f32 / h as f32, py as f32 / h as f32);
        // Folds run diagonally and bunch together towards one corner.
        let u = x * 0.8 + y * 1.25 + 0.16 * (x * 2.1 - y * 1.3).sin() + 0.07 * (x * 4.7 + y * 2.9).sin();
        let s = (u * 5.2).sin() * 0.5 + 0.5;
        let ridge = s.powf(2.2);
        let crease = (1.0 - s).powf(5.0);
        let mut c = mix(mid, lit, ridge * 0.75);
        c = mix(c, deep, crease * 0.85 + 0.35 * y);
        let d = ((x / aspect - 0.78).powi(2) + (y - 0.18).powi(2)).sqrt();
        c = mix(c, hot, (1.0 - d * 1.5).clamp(0.0, 1.0).powi(2) * (0.25 + 0.65 * ridge));
        let n = (px.wrapping_mul(73_856_093) ^ py.wrapping_mul(19_349_663)).wrapping_mul(0x27d4_eb2d) >> 24;
        let grain = (n as f32 / 255.0 - 0.5) * 0.012;
        let b = |v: f32| ((v + grain).clamp(0.0, 1.0) * 255.0) as u8;
        Rgba([b(c[0]), b(c[1]), b(c[2]), 255])
    })
}

/// The wallpaper as the picture behind a flyout, covering `area`.
pub fn snapshot(image: &RgbaImage, area: PixelRect) -> Snapshot {
    let (w, h) = (image.width() / 3, image.height() / 3);
    Snapshot { image: image::imageops::thumbnail(image, w.max(1), h.max(1)), area }
}
