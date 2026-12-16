//! Decoded artwork and the colours taken from it.

use std::hash::{DefaultHasher, Hash, Hasher};

use egui::Color32;
use image::{RgbaImage, imageops};

/// Covers larger than this are scaled down on arrival.
const MAX_SIDE: u32 = 640;
/// Columns in the cover barcode.
pub const BARS: usize = 120;

/// A cover, decoded once on the backend thread and shared from there.
pub struct Art {
    /// Content hash: equal covers share textures and do not re-animate.
    pub key: u64,
    pub image: RgbaImage,
    pub palette: Palette,
}

impl std::fmt::Debug for Art {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Art({:x}, {}x{})", self.key, self.image.width(), self.image.height())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    /// The colour covering most of the cover.
    pub dominant: Color32,
    /// The most striking colour.
    pub vibrant: Color32,
    /// Another colour, distinct from the dominant one.
    pub second: Color32,
    /// Colours met on a winding path across the cover, left to right.
    pub bars: Vec<Color32>,
}

impl Art {
    pub fn new(image: RgbaImage) -> Self {
        // Covers are shown square, so crop the long side around the centre.
        let side = image.width().min(image.height()).max(1);
        let (x, y) = ((image.width() - side) / 2, (image.height() - side) / 2);
        let mut image = imageops::crop_imm(&image, x, y, side, side).to_image();
        if side > MAX_SIDE {
            image = imageops::resize(&image, MAX_SIDE, MAX_SIDE, imageops::FilterType::CatmullRom);
        }
        let mut h = DefaultHasher::new();
        image.as_raw().hash(&mut h);
        let palette = Palette::extract(&image);
        Self { key: h.finish(), image, palette }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, image::ImageError> {
        image::load_from_memory(bytes).map(|i| Self::new(i.to_rgba8()))
    }

    /// Like [`Art::decode`], minus the frame Spotify adds for Windows: a
    /// 300x300 image holding a 234px cover above a strip with its logo.
    pub fn decode_spotify(bytes: &[u8]) -> Result<Self, image::ImageError> {
        let full = image::load_from_memory(bytes)?.to_rgba8();
        if full.dimensions() == (300, 300) && has_spotify_frame(&full) {
            return Ok(Self::new(imageops::crop_imm(&full, 33, 0, 234, 234).to_image()));
        }
        Ok(Self::new(full))
    }
}

/// The frame's side margins and bottom strip are one flat colour.
fn has_spotify_frame(i: &RgbaImage) -> bool {
    let p = i.get_pixel(4, 4);
    let same = |x, y| i.get_pixel(x, y).0.iter().zip(p.0).all(|(a, b)| a.abs_diff(b) < 10);
    [(4, 150), (295, 4), (295, 150), (4, 295), (295, 295), (20, 240)].iter().all(|&(x, y)| same(x, y))
}

pub fn luma(c: Color32) -> f32 {
    (0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b())) / 255.0
}

fn chroma(c: [f32; 3]) -> f32 {
    c.iter().fold(0.0f32, |a, b| a.max(*b)) - c.iter().fold(255.0f32, |a, b| a.min(*b))
}

impl Palette {
    fn extract(image: &RgbaImage) -> Self {
        let small = imageops::thumbnail(image, BARS as u32, 64);
        let mut buckets = vec![([0f32; 3], 0f32); 4096];
        let mut bars = vec![[0f32; 3]; BARS];
        for p in small.pixels() {
            let [r, g, b, _] = p.0;
            let slot = &mut buckets[usize::from(r >> 4) << 8 | usize::from(g >> 4) << 4 | usize::from(b >> 4)];
            for (i, v) in [r, g, b].into_iter().enumerate() {
                slot.0[i] += f32::from(v);
            }
            slot.1 += 1.0;
        }
        // A path that also moves up and down shows more of a cover than the
        // averages of its columns, which tend to one muddy colour.
        for (x, bar) in bars.iter_mut().enumerate() {
            let t = x as f32 / BARS as f32;
            let y = 32.0 + 26.0 * (t * 15.0 + 0.6).sin() * (0.65 + 0.35 * (t * 41.0).cos());
            for dy in 0..4 {
                let p = small.get_pixel(x as u32, (y as u32 + dy).min(63));
                for i in 0..3 {
                    bar[i] += f32::from(p.0[i]) / 4.0;
                }
            }
        }
        // Merge the fine buckets into clusters of visibly different colours.
        let mut fine: Vec<([f32; 3], f32)> =
            buckets.into_iter().filter(|b| b.1 > 0.0).map(|(c, n)| (c.map(|v| v / n), n)).collect();
        fine.sort_by(|a, b| b.1.total_cmp(&a.1));
        let dist = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt();
        let mut clusters: Vec<([f32; 3], f32)> = Vec::new();
        for (c, n) in fine {
            match clusters.iter_mut().find(|k| dist(k.0, c) < 46.0) {
                Some(k) => {
                    for i in 0..3 {
                        k.0[i] = (k.0[i] * k.1 + c[i] * n) / (k.1 + n);
                    }
                    k.1 += n;
                }
                None => clusters.push((c, n)),
            }
        }
        clusters.sort_by(|a, b| b.1.total_cmp(&a.1));
        let total: f32 = clusters.iter().map(|c| c.1).sum();
        let dominant = clusters[0].0;
        type Cluster = ([f32; 3], f32);
        let best = |score: &dyn Fn(&Cluster) -> f32| {
            clusters.iter().max_by(|a, b| score(a).total_cmp(&score(b))).map_or(dominant, |c| c.0)
        };
        let vibrant = best(&|(c, n)| {
            let bright = c.iter().sum::<f32>() / 765.0;
            chroma(*c) * (n / total).powf(0.25) * (1.0 - (bright - 0.55).abs())
        });
        let second = best(&|(c, n)| dist(*c, dominant) * (n / total).sqrt());
        let rgb = |c: [f32; 3]| Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8);
        Self { dominant: rgb(dominant), vibrant: rgb(vibrant), second: rgb(second), bars: bars.into_iter().map(rgb).collect() }
    }
}

/// Three box passes, close enough to a Gaussian and linear in pixel count.
pub fn blur(image: &RgbaImage, radius: f32) -> RgbaImage {
    let r = (radius * 0.58).round() as i32;
    if r < 1 {
        return image.clone();
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut a = image.as_raw().clone();
    let mut b = vec![0u8; a.len()];
    for _ in 0..3 {
        box_pass(&a, &mut b, w, h, r);
        // The second pass runs over the transposed image, so columns become rows.
        box_pass(&b, &mut a, h, w, r);
    }
    RgbaImage::from_raw(image.width(), image.height(), a).unwrap_or_else(|| image.clone())
}

/// Blurs along rows and writes the transposed result.
fn box_pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: i32) {
    let n = (2 * r + 1) as u32;
    for y in 0..h {
        let row = &src[y * w * 4..(y + 1) * w * 4];
        let at = |x: i32, c: usize| u32::from(row[x.clamp(0, w as i32 - 1) as usize * 4 + c]);
        let mut sum = [0u32; 4];
        for (c, s) in sum.iter_mut().enumerate() {
            *s = (-r..=r).map(|x| at(x, c)).sum();
        }
        for x in 0..w {
            for c in 0..4 {
                dst[(x * h + y) * 4 + c] = ((sum[c] + n / 2) / n) as u8;
                sum[c] = sum[c] + at(x as i32 + r + 1, c) - at(x as i32 - r, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn palette_finds_the_obvious_colours() {
        let img = RgbaImage::from_fn(100, 100, |x, _| if x < 70 { Rgba([30, 30, 34, 255]) } else { Rgba([230, 60, 40, 255]) });
        let p = Palette::extract(&img);
        assert!(luma(p.dominant) < 0.2);
        assert!(p.vibrant.r() > 180 && p.vibrant.g() < 90);
        assert_eq!(p.bars.len(), BARS);
        assert!(p.bars[BARS - 1].r() > 200);
    }

    #[test]
    fn blur_keeps_size_and_flat_areas() {
        let img = RgbaImage::from_pixel(17, 9, Rgba([10, 200, 90, 255]));
        assert_eq!(blur(&img, 6.0), img);
    }

    #[test]
    fn spotify_frame_is_removed_only_when_present() {
        let framed = RgbaImage::from_fn(300, 300, |x, y| {
            if (33..267).contains(&x) && y < 234 { Rgba([200, 20, 20, 255]) } else { Rgba([18, 18, 18, 255]) }
        });
        let png = |i: &RgbaImage| {
            let mut v = std::io::Cursor::new(Vec::new());
            i.write_to(&mut v, image::ImageFormat::Png).unwrap();
            v.into_inner()
        };
        let art = Art::decode_spotify(&png(&framed)).unwrap();
        assert_eq!(art.image.dimensions(), (234, 234));
        assert_eq!(art.image.get_pixel(0, 0).0, [200, 20, 20, 255]);
        let plain = RgbaImage::from_fn(300, 300, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        assert_eq!(Art::decode_spotify(&png(&plain)).unwrap().image.dimensions(), (300, 300));
    }

    #[test]
    fn non_square_covers_are_centre_cropped() {
        let art = Art::new(RgbaImage::new(160, 90));
        assert_eq!(art.image.dimensions(), (90, 90));
    }
}
