//! The blurred picture of the desktop behind translucent panels.

use egui::{ColorImage, Context, Pos2, Rect, TextureHandle, TextureId, TextureOptions, pos2, vec2};
use image::RgbaImage;

use crate::media::art;

/// A downscaled picture of part of the screen.
pub struct Snapshot {
    pub image: RgbaImage,
    /// The screen area it covers, in physical pixels.
    pub area: PixelRect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PixelRect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// A blurred texture and where its whole area lies in window coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Glass {
    pub texture: TextureId,
    pub area: Rect,
}

impl Glass {
    /// Texture coordinates of what lies behind `rect`.
    pub fn uv(&self, rect: Rect) -> Rect {
        let f = |p: Pos2| {
            let d = (p - self.area.min) / self.area.size();
            pos2(d.x, d.y)
        };
        Rect::from_min_max(f(rect.min), f(rect.max))
    }
}

#[derive(Default)]
pub struct Backdrop {
    source: Option<Snapshot>,
    blurred: Option<(f32, TextureHandle)>,
}

impl Backdrop {
    pub fn set(&mut self, source: Option<Snapshot>) {
        self.source = source;
        self.blurred = None;
    }

    /// The glass for a window whose top-left corner is at `origin` (physical
    /// pixels), blurred by `radius` points.
    pub fn glass(&mut self, ctx: &Context, radius: f32, origin: [i32; 2], points: f32) -> Option<Glass> {
        let s = self.source.as_ref()?;
        let px = radius * points * s.image.width() as f32 / s.area.w.max(1) as f32;
        if self.blurred.as_ref().is_none_or(|(r, _)| *r != px) {
            let image = art::blur(&s.image, px);
            let size = [image.width() as usize, image.height() as usize];
            let texture =
                ctx.load_texture("backdrop", ColorImage::from_rgba_unmultiplied(size, image.as_raw()), TextureOptions::LINEAR);
            self.blurred = Some((px, texture));
        }
        let min = pos2((s.area.x - origin[0]) as f32, (s.area.y - origin[1]) as f32) / points;
        let area = Rect::from_min_size(min, vec2(s.area.w as f32, s.area.h as f32) / points);
        self.blurred.as_ref().map(|(_, t)| Glass { texture: t.id(), area })
    }
}
