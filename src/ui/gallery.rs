//! Artwork textures. Covers are resampled to the exact pixel size they are
//! shown at, which keeps small ones crisp without mipmaps.

use std::sync::Arc;

use egui::{Color32, ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use image::{RgbaImage, imageops};

use crate::media::{Art, art};

/// A version of a cover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Variant {
    /// The cover itself, with the user's blur (in pixels) and saturation.
    Cover { blur: f32, saturation: f32 },
    /// Heavily blurred, for tinting a panel.
    Wash,
    /// One-bit dither: opaque white where the cover is dark.
    Dither { invert: bool },
}

struct Entry {
    art: u64,
    px: u32,
    variant: Variant,
    texture: TextureHandle,
    used: u64,
}

#[derive(Default)]
pub struct Gallery {
    entries: Vec<Entry>,
}

impl Gallery {
    /// The texture for `art` shown `px` pixels wide.
    pub fn get(&mut self, ctx: &Context, art: &Arc<Art>, px: f32, variant: Variant) -> TextureId {
        let px = match variant {
            Variant::Wash => 48,
            _ => (px.round() as u32).clamp(8, 1280),
        };
        let now = ctx.cumulative_frame_nr();
        if let Some(e) = self.entries.iter_mut().find(|e| e.art == art.key && e.px == px && e.variant == variant) {
            e.used = now;
            return e.texture.id();
        }
        self.entries.retain(|e| now.saturating_sub(e.used) < 90);
        let image = render(&art.image, px, variant);
        let size = [image.width() as usize, image.height() as usize];
        let options = match variant {
            Variant::Dither { .. } => TextureOptions::NEAREST,
            _ => TextureOptions::LINEAR,
        };
        let texture = ctx.load_texture("cover", ColorImage::from_rgba_unmultiplied(size, image.as_raw()), options);
        let id = texture.id();
        self.entries.push(Entry { art: art.key, px, variant, texture, used: now });
        id
    }
}

fn render(source: &RgbaImage, px: u32, variant: Variant) -> RgbaImage {
    let scaled = |px: u32| {
        // Upscaling on the GPU looks the same and costs less.
        if px >= source.width() { source.clone() } else { imageops::resize(source, px, px, imageops::FilterType::CatmullRom) }
    };
    match variant {
        Variant::Cover { blur, saturation } => {
            let mut image = scaled(px);
            if (saturation - 1.0).abs() > 0.01 {
                for p in image.pixels_mut() {
                    let [r, g, b, a] = p.0;
                    let l = art::luma(Color32::from_rgb(r, g, b)) * 255.0;
                    let f = |v: u8| (l + (f32::from(v) - l) * saturation).clamp(0.0, 255.0) as u8;
                    p.0 = [f(r), f(g), f(b), a];
                }
            }
            let ratio = image.width() as f32 / px as f32;
            art::blur(&image, blur * ratio)
        }
        Variant::Wash => art::blur(&imageops::thumbnail(source, px, px), 11.0),
        Variant::Dither { invert } => dither(&imageops::resize(source, px, px, imageops::FilterType::Triangle), invert),
    }
}

/// Atkinson error diffusion: crisp shapes with clean highlights, the look of
/// early one-bit displays.
fn dither(image: &RgbaImage, invert: bool) -> RgbaImage {
    let (w, h) = (image.width() as usize, image.height() as usize);
    // Stretch the contrast first, or dark covers become a solid block.
    let mut v: Vec<f32> = image.pixels().map(|p| art::luma(Color32::from_rgb(p.0[0], p.0[1], p.0[2]))).collect();
    let mut sorted = v.clone();
    sorted.sort_by(f32::total_cmp);
    let (lo, hi) = (sorted[sorted.len() / 25], sorted[sorted.len() - 1 - sorted.len() / 25]);
    let range = (hi - lo).max(0.08);
    for l in &mut v {
        *l = (*l - lo) / range;
    }
    let mut out = RgbaImage::new(w as u32, h as u32);
    for y in 0..h {
        for x in 0..w {
            let old = v[y * w + x];
            let light = old > 0.5;
            let error = (old - if light { 1.0 } else { 0.0 }) / 8.0;
            for (dx, dy) in [(1, 0), (2, 0), (-1, 1), (0, 1), (1, 1), (0, 2)] {
                let (nx, ny) = (x as i32 + dx, y + dy);
                if nx >= 0 && (nx as usize) < w && ny < h {
                    v[ny * w + nx as usize] += error;
                }
            }
            out.put_pixel(x as u32, y as u32, image::Rgba([255, 255, 255, if light == invert { 255 } else { 0 }]));
        }
    }
    out
}
