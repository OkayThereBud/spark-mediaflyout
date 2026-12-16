//! Cover art for the demo tracks, computed per pixel so that nothing has to
//! be shipped or licensed.

use image::{Rgba, RgbaImage};

type V = [f32; 3];

fn hex(h: u32) -> V {
    [((h >> 16) & 255) as f32 / 255.0, ((h >> 8) & 255) as f32 / 255.0, (h & 255) as f32 / 255.0]
}
fn mix(a: V, b: V, t: f32) -> V {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn step(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d) ^ (y as u32).wrapping_mul(0x1656_67b1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    ((h ^ (h >> 13)) & 0xffff) as f32 / 65535.0
}

/// Renders cover `index` at `size` x `size`.
pub fn render(index: usize, size: u32) -> RgbaImage {
    let paint = [dunes, interference, windows, dahlia, tide][index % 5];
    let px = 1.0 / size as f32;
    RgbaImage::from_fn(size, size, |x, y| {
        // 2x2 supersampling for clean edges.
        let mut c = [0.0; 3];
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let s = paint((x as f32 + dx) * px, (y as f32 + dy) * px, px);
            for i in 0..3 {
                c[i] += s[i] * 0.25;
            }
        }
        // A trace of print grain.
        let g = (hash(x as i32, y as i32) - 0.5) * 0.035;
        let b = |v: f32| ((v + g).clamp(0.0, 1.0) * 255.0) as u8;
        Rgba([b(c[0]), b(c[1]), b(c[2]), 255])
    })
}

/// A huge low sun behind layered dunes.
fn dunes(x: f32, y: f32, px: f32) -> V {
    let mut c = mix(hex(0xF6C177), hex(0xE8613C), y * 1.5);
    let d = ((x - 0.62).powi(2) + (y - 0.40).powi(2)).sqrt();
    c = mix(c, hex(0xFFF1D0), step(0.235 + px, 0.235 - px, d));
    let layers: [(f32, f32, f32, u32, u32); 4] = [
        (0.50, 0.045, 5.0, 0xD9542F, 0xB33A28),
        (0.60, 0.070, 3.6, 0xA8322B, 0x7E2230),
        (0.72, 0.085, 2.7, 0x6B1F35, 0x43162F),
        (0.86, 0.060, 4.1, 0x2E1128, 0x1A0A1C),
    ];
    for (i, (base, amp, f, hi, lo)) in layers.into_iter().enumerate() {
        let ph = i as f32 * 1.9;
        let w = (x * f + ph).sin() + 0.35 * (x * f * 2.3 + ph * 2.0).sin();
        let edge = base + amp * w;
        // The side facing the sun is lit.
        let lit = step(-0.6, 0.9, (x * f + ph).cos());
        c = mix(c, mix(hex(lo), hex(hi), lit), step(edge - px, edge + px, y));
    }
    c
}

/// Two ring systems beating against each other.
fn interference(x: f32, y: f32, _: f32) -> V {
    let ring = |cx: f32, cy: f32| {
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        (d * 118.0).sin()
    };
    let (a, b) = (ring(0.30, 0.36), ring(0.70, 0.64));
    let on = step(-0.14, 0.14, a * b);
    let ink = mix(hex(0x10218B), hex(0x0B1030), y);
    let paper = mix(hex(0xF2EFE6), hex(0xB9D4F5), x * 0.6);
    let mut c = mix(ink, paper, on);
    let d = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt();
    if d < 0.15 {
        c = mix(hex(0xFF4B2B), c, step(0.147, 0.15, d));
    }
    c
}

/// A tower block at night, most people still up.
fn windows(x: f32, y: f32, px: f32) -> V {
    let mut c = mix(hex(0x0A1B2A), hex(0x1D4152), y);
    let m = ((x - 0.80).powi(2) + (y - 0.17).powi(2)).sqrt();
    c = mix(c, hex(0xE9F0DC), step(0.062 + px, 0.062 - px, m));
    c = mix(c, hex(0x7FA6A8), 0.35 * step(0.30, 0.05, m));
    let towers: [(f32, f32, f32, f32, i32); 3] =
        [(0.00, 0.26, 0.46, 0.30, 11), (0.56, 1.00, 0.52, 0.25, 47), (0.16, 0.70, 0.15, 1.0, 83)];
    for (x0, x1, top, glow, seed) in towers {
        if x < x0 || x > x1 || y < top {
            continue;
        }
        c = mix(hex(0x0B141D), hex(0x13222E), (x - x0) / (x1 - x0));
        let (cols, pitch) = (((x1 - x0) / 0.072).round(), 0.062);
        let u = (x - x0) / (x1 - x0) * cols;
        let v = (y - top - 0.025) / pitch;
        if v < 0.0 {
            continue;
        }
        let (cx, cy) = (u.floor() as i32, v.floor() as i32);
        let (fu, fv) = (u.fract(), v.fract());
        let inside = step(0.16, 0.2, fu) * step(0.84, 0.8, fu) * step(0.14, 0.2, fv) * step(0.80, 0.74, fv);
        let h = hash(cx * 7 + seed, cy * 13 + seed);
        let warm = [0xFFC46B, 0xFFE3A3, 0xF58B4C, 0x7FD1D8][(h * 97.0) as usize % 4];
        let lit = if h > 0.36 { hex(warm) } else { hex(0x1E3442) };
        // Light falls off towards the bottom of each window.
        let lit = mix(lit, hex(0x1E3442), (1.0 - glow) * 0.85 + fv * 0.25);
        c = mix(c, lit, inside);
    }
    c
}

/// Cut-paper petals with soft shadows between the layers.
fn dahlia(x: f32, y: f32, px: f32) -> V {
    let (dx, dy) = (x - 0.5, y - 0.53);
    let (r, a) = ((dx * dx + dy * dy).sqrt(), dy.atan2(dx));
    let mut c = mix(hex(0x0E5C4A), hex(0x083B34), y);
    let rings: [(f32, f32, u32); 6] = [
        (0.46, 11.0, 0xF7B7C3),
        (0.385, 11.0, 0xF08AA0),
        (0.31, 10.0, 0xE85A78),
        (0.235, 9.0, 0xC92C56),
        (0.16, 8.0, 0x8E1741),
        (0.075, 7.0, 0xFFD36B),
    ];
    for (i, (size, n, col)) in rings.into_iter().enumerate() {
        let petal = ((a * n / 2.0 + i as f32 * 1.4).cos().abs()).powf(0.55);
        let edge = size * (0.74 + 0.26 * petal);
        let shade = step(edge + 0.028, edge - 0.004, r) * 0.42;
        c = mix(c, hex(0x1A0712), shade * 0.8);
        let fold = 0.16 * (1.0 - petal) + 0.10 * (r / size);
        c = mix(c, mix(hex(col), hex(0x2A0A1C), fold), step(edge + px, edge - px, r));
    }
    c
}

/// Receding waterlines under a pale sky.
fn tide(x: f32, y: f32, px: f32) -> V {
    let mut c = mix(hex(0xE6E9E2), hex(0xC8D6D3), y * 2.2);
    let bands: [u32; 9] = [0xA9C3C2, 0x8DB2B5, 0x6F9FA7, 0x538A97, 0x3B7385, 0x2A5C71, 0x1E485D, 0x15364A, 0x0E2738];
    for (i, col) in bands.into_iter().enumerate() {
        let k = i as f32;
        let f = 9.0 - k * 0.7;
        let w = (x * f + k * 2.4).sin() * 0.011 * (1.0 + k * 0.35) + (x * f * 2.7 + k).sin() * 0.004;
        let edge = 0.335 + (k / 9.0).powf(1.35) * 0.62 + w;
        c = mix(c, hex(0xF4F6EE), 0.85 * step(edge - 0.006 - px, edge - 0.006, y));
        c = mix(c, hex(col), step(edge - px, edge + px, y));
    }
    // One small red boat for scale.
    let (bx, by) = (x - 0.69, y - 0.32);
    let hull = (by > 0.0 && by < 0.022 && bx.abs() < 0.05 - by * 0.9) as u8 as f32;
    let sail = (by < -0.004 && by > -0.10 && bx > 0.002 && bx < (by + 0.10) * 0.52) as u8 as f32;
    c = mix(c, hex(0xC8322B), hull);
    mix(c, hex(0xD9483B), sail)
}
