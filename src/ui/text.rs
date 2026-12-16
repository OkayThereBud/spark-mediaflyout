//! Text with variable-font axes, and lines that glide when they do not fit.

use std::sync::Arc;

use egui::{
    Align, Color32, FontFamily, FontId, Galley, Painter, Pos2, Rect, Shape,
    epaint::{
        TextShape,
        text::{LayoutJob, TextFormat, VariationCoords},
    },
    pos2,
};

/// Everything that decides how a run of text looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub family: FontFamily,
    pub size: f32,
    pub weight: f32,
    /// Width axis in percent, for typefaces that have one.
    pub width: f32,
    /// Extra space between letters in points.
    pub tracking: f32,
    pub color: Color32,
}

impl Type {
    pub fn new(family: &str, size: f32, weight: f32, color: Color32) -> Self {
        Self { family: super::fonts::family(family), size, weight, width: 100.0, tracking: 0.0, color }
    }
    pub fn tracked(mut self, t: f32) -> Self {
        self.tracking = t;
        self
    }
    pub fn wide(mut self, w: f32) -> Self {
        self.width = w;
        self
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = c;
        self
    }

    fn format(&self) -> TextFormat {
        let mut coords = VariationCoords::new([(b"wght", self.weight), (b"opsz", self.size)]);
        if self.width != 100.0 {
            coords.push(b"wdth", self.width);
        }
        TextFormat {
            font_id: FontId::new(self.size, self.family.clone()),
            extra_letter_spacing: self.tracking,
            color: self.color,
            coords,
            ..Default::default()
        }
    }

    /// Lays out one line without limits.
    pub fn line(&self, p: &Painter, text: &str) -> Arc<Galley> {
        let mut job = LayoutJob::single_section(text.replace(['\n', '\r'], " "), self.format());
        job.wrap.max_width = f32::INFINITY;
        p.layout_job(job)
    }

    /// Lays out wrapped text, cut off with an ellipsis after `rows`.
    pub fn wrapped(&self, p: &Painter, text: &str, width: f32, rows: usize) -> Arc<Galley> {
        let mut job = LayoutJob::single_section(text.to_owned(), self.format());
        job.wrap.max_width = width;
        job.wrap.max_rows = rows;
        job.wrap.break_anywhere = rows == 1;
        p.layout_job(job)
    }

    pub fn width_of(&self, p: &Painter, text: &str) -> f32 {
        self.line(p, text).size().x
    }

    /// Draws one line inside `rect`, centred vertically and cut to fit.
    pub fn draw(&self, p: &Painter, rect: Rect, align: Align, text: &str) -> Rect {
        let g = self.wrapped(p, text, rect.width().max(1.0), 1);
        let x = align.align_size_within_range(g.size().x, rect.x_range()).min;
        let pos = pos2(x, rect.center().y - g.size().y * 0.5);
        let out = Rect::from_min_size(pos, g.size());
        p.galley(pos, g, self.color);
        out
    }
}

/// Phase of a gliding line: how far it has moved at `time`.
///
/// It rests, glides to the end, rests, and glides back. The second value is
/// the time until something moves again.
fn glide(time: f64, overflow: f32, speed: f32) -> (f32, f64) {
    const REST: f64 = 2.2;
    let travel = f64::from(overflow / speed.max(1.0));
    let t = time % (2.0 * (REST + travel));
    let smooth = |k: f64| {
        let k = k.clamp(0.0, 1.0);
        (k * k * (3.0 - 2.0 * k)) as f32
    };
    if t < REST {
        (0.0, REST - t)
    } else if t < REST + travel {
        (overflow * smooth((t - REST) / travel), 0.0)
    } else if t < 2.0 * REST + travel {
        (overflow, 2.0 * REST + travel - t)
    } else {
        (overflow * (1.0 - smooth((t - 2.0 * REST - travel) / travel)), 0.0)
    }
}

/// Draws a line that glides when it is wider than `rect`. `since` is the time
/// the text appeared; `speed` of `None` cuts it off instead.
pub fn marquee(p: &Painter, rect: Rect, align: Align, ty: &Type, text: &str, since: f64, speed: Option<f32>) -> Rect {
    let g = ty.line(p, text);
    let overflow = g.size().x - rect.width();
    let Some(speed) = speed.filter(|_| overflow > 0.5) else {
        return ty.draw(p, rect, align, text);
    };
    let ctx = p.ctx();
    let (shift, wait) = glide(ctx.input(|i| i.time) - since, overflow, speed);
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    let pos = pos2(rect.left() - shift, rect.center().y - g.size().y * 0.5);
    let g = fade_edges(&g, pos, rect, shift > 0.5, shift < overflow - 0.5);
    let clip = p.with_clip_rect(p.clip_rect().intersect(rect.expand2(egui::vec2(1.0, 8.0))));
    clip.add(Shape::Text(TextShape::new(pos, g, ty.color)));
    rect
}

/// Fades glyphs near the sides by recolouring their vertices. Unlike an
/// overlay this works on any background.
fn fade_edges(g: &Arc<Galley>, pos: Pos2, rect: Rect, left: bool, right: bool) -> Arc<Galley> {
    const FADE: f32 = 22.0;
    let mut g = (**g).clone();
    for row in &mut g.rows {
        let x0 = pos.x + row.pos.x;
        for v in &mut Arc::make_mut(&mut row.row).visuals.mesh.vertices {
            let x = x0 + v.pos.x;
            let mut a = 1.0f32;
            if left {
                a = a.min((x - rect.left()) / FADE);
            }
            if right {
                a = a.min((rect.right() - x) / FADE);
            }
            v.color = v.color.gamma_multiply(a.clamp(0.0, 1.0));
        }
    }
    Arc::new(g)
}

/// Draws a single icon centred on `at`.
pub fn icon(p: &Painter, at: Pos2, size: f32, family: FontFamily, icon: char, color: Color32) {
    let g = p.layout_no_wrap(icon.to_string(), FontId::new(size, family), color);
    // Centre the em box, not the line box: the glyphs fill their em.
    let row = g.rows.first().and_then(|r| r.row.glyphs.first().map(|gl| gl.pos.y));
    let baseline = row.unwrap_or(g.size().y);
    p.galley(pos2(at.x - g.size().x * 0.5, at.y + size * 0.5 - baseline), g, color);
}

pub fn time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(time(0.0), "0:00");
        assert_eq!(time(71.9), "1:11");
        assert_eq!(time(3725.0), "1:02:05");
        assert_eq!(time(-3.0), "0:00");
    }

    #[test]
    fn glide_rests_at_both_ends() {
        assert_eq!(glide(1.0, 100.0, 50.0).0, 0.0);
        assert_eq!(glide(2.2 + 2.0 + 1.0, 100.0, 50.0).0, 100.0);
        assert!(glide(1.0, 100.0, 50.0).1 > 1.0);
        assert_eq!(glide(3.0, 100.0, 50.0).1, 0.0);
    }
}
