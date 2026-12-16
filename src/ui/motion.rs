//! Time-based movement: easing curves and the window's entrance and exit.

use egui::{Color32, Pos2, Rect, emath::TSTransform, vec2};

use crate::config::{Config, Easing, WindowAnim};

/// Resolved motion settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Length of a full entrance in seconds; 0 when motion is reduced.
    pub duration: f32,
    pub easing: Easing,
    pub hover: bool,
}

impl Motion {
    pub fn new(cfg: &Config, system_reduces: bool) -> Self {
        use crate::config::ReduceMotion::*;
        let still = match cfg.motion.reduce_motion {
            System => system_reduces,
            On => true,
            Off => false,
        };
        Self {
            duration: if still { 0.0 } else { cfg.motion.duration / 1000.0 },
            easing: cfg.motion.easing,
            hover: cfg.motion.hover_effects,
        }
    }

    pub fn still(&self) -> bool {
        self.duration <= 0.0
    }

    /// Length of small transitions such as hover, scaled with the setting.
    pub fn quick(&self) -> f32 {
        self.duration * 0.55
    }

    pub fn ease(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self.easing {
            Easing::Smooth => 1.0 - (1.0 - t).powi(3),
            Easing::Snappy => 1.0 - (1.0 - t).powi(5),
            Easing::Linear => t,
            // A damped oscillation that settles exactly at 1.
            Easing::Spring => {
                let damped = 1.0 - (-6.5 * t).exp() * (9.0 * t).cos();
                damped + (1.0 - damped) * t.powi(4)
            }
        }
    }
}

/// How one frame of the entrance or exit presents the panel.
#[derive(Clone, Copy, Debug)]
pub struct Stage {
    pub anim: WindowAnim,
    /// 0 is gone, 1 is fully present, eased.
    pub t: f32,
    /// Direction towards the screen edge the panel belongs to.
    pub edge: egui::Vec2,
    /// The x coordinate of the design's hinge, if it has one.
    pub fold: Option<f32>,
}

impl Stage {
    /// Transforms everything painted to `layer` since `from`.
    pub fn apply(&self, ctx: &egui::Context, layer: egui::LayerId, from: usize, panel: Rect) {
        if self.t == 1.0 || self.anim == WindowAnim::None {
            return;
        }
        let t = self.t;
        let gone = 1.0 - t;
        let about = |p: Pos2, s: f32| {
            TSTransform::from_translation(p.to_vec2())
                * TSTransform::from_scaling(s)
                * TSTransform::from_translation(-p.to_vec2())
        };
        let mut alpha = (t * 1.6).clamp(0.0, 1.0);
        let mut clip = None;
        let transform = match self.anim {
            WindowAnim::Fade | WindowAnim::None | WindowAnim::Auto => TSTransform::IDENTITY,
            WindowAnim::Slide => TSTransform::from_translation(self.edge * 36.0 * gone),
            WindowAnim::Scale => about(panel.center() + self.edge * panel.size() * 0.5, 0.9 + 0.1 * t),
            WindowAnim::Drop => {
                TSTransform::from_translation(vec2(0.0, -40.0 * gone)) * about(panel.center_bottom(), 1.0 + 0.04 * gone)
            }
            WindowAnim::Unfold => {
                let room = 60.0;
                let open = t.min(1.0);
                alpha = (t * 2.5).clamp(0.0, 1.0);
                let outer = panel.expand(room);
                let hinge = self.fold.unwrap_or(panel.center().x);
                // With a hinge the cover is already there and only the sleeve opens.
                let left = if self.fold.is_some() { outer.left() } else { egui::lerp(hinge..=outer.left(), open) };
                clip = Some(outer.with_min_x(left).with_max_x(egui::lerp(hinge..=outer.right(), open)));
                TSTransform::from_translation(vec2(0.0, 10.0 * gone))
            }
        };
        ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            let count = list.all_entries().len();
            for i in from..count {
                list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                    s.transform(transform);
                    if let Some(c) = clip {
                        s.clip_rect = s.clip_rect.intersect(c);
                    }
                    fade(&mut s.shape, alpha);
                });
            }
        });
    }
}

/// Multiplies the opacity of a shape.
pub fn fade(shape: &mut egui::Shape, alpha: f32) {
    if alpha < 1.0 {
        egui::epaint::shape_transform::adjust_colors(shape, move |c: &mut Color32| {
            if *c != Color32::PLACEHOLDER {
                *c = c.gamma_multiply(alpha);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_easing_starts_at_0_and_ends_at_1() {
        for easing in Easing::ALL {
            let m = Motion { duration: 0.2, easing: *easing, hover: true };
            assert!(m.ease(0.0).abs() < 1e-5, "{easing:?}");
            assert!((m.ease(1.0) - 1.0).abs() < 1e-5, "{easing:?}");
        }
    }
}
