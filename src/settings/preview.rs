//! A live flyout on a stand-in desktop. It is the same code the real window
//! runs, so every control on it works.

use egui::{Area, Color32, Id, Order, Pos2, Rect, TextureHandle, Ui, Vec2, emath::TSTransform, vec2};

use super::widgets::Skin;
use crate::{
    config::{Config, Position, WindowAnim},
    flyout::{Desktop, Flyout, Frame, Look},
    media::Player,
    ui::{
        backdrop::{Backdrop, PixelRect},
        motion::{Motion, Stage},
        paint, wallpaper,
    },
};

pub struct Preview {
    id: Id,
    flyout: Flyout,
    backdrop: Backdrop,
    wall: Option<(TextureHandle, [u32; 2], bool)>,
    pinned: bool,
    /// When a replay started, and whether it begins by closing.
    replay: Option<(f64, bool)>,
    /// When the flyout was last opened, for entrances inside it.
    opened: f64,
}

impl Preview {
    pub fn new(name: &str) -> Self {
        Self {
            id: Id::unique(("preview", name)),
            flyout: Flyout::new(name),
            backdrop: Backdrop::default(),
            wall: None,
            pinned: false,
            replay: None,
            opened: 0.0,
        }
    }

    /// Plays the opening, or the closing followed by the opening.
    pub fn replay(&mut self, now: f64, closing: bool) {
        self.replay = Some((now, closing));
        self.opened = now;
    }

    /// Draws the desktop in `rect` with the flyout centred on it, no larger
    /// than `limit` times its real size.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        k: &Skin,
        rect: Rect,
        radius: f32,
        cfg: &Config,
        player: &mut Player,
        desktop: &Desktop,
        limit: f32,
        live: bool,
    ) {
        self.paint_wall(ui, rect, radius, desktop.dark);
        ui.painter().rect_stroke(
            rect,
            paint::round(radius),
            egui::Stroke::new(1.0, paint::alpha(k.text, 0.1)),
            egui::StrokeKind::Inside,
        );

        let size = Flyout::size(cfg, desktop);
        let margin = if live { 26.0 } else { 9.0 };
        // Buttons sit along the bottom of a live one.
        let floor = rect.with_max_y(rect.bottom() - if live { 30.0 } else { 0.0 });
        let room = (floor.size() - Vec2::splat(margin * 2.0)).max(Vec2::splat(1.0));
        let scale = (room.x / size.x).min(room.y / size.y).min(limit);
        // Whole points keep the text sharp.
        let at = (floor.center() - size * scale * 0.5).round();
        let f = detail(rect);
        let glass = self.backdrop.glass(ui.ctx(), cfg.appearance.blur_intensity, offset((at - rect.min) * f), scale * f);

        let now = ui.input(|i| i.time);
        let frame = Frame {
            desktop: *desktop,
            glass,
            pinned: self.pinned,
            // Keys belong to the settings around it.
            keyboard: false,
            stage: self.stage(cfg, desktop, now),
            age: (now - self.opened) as f32,
            ..Default::default()
        };
        if frame.stage.is_some() {
            ui.ctx().request_repaint();
        }

        let area = Area::new(self.id)
            .order(Order::Middle)
            .fixed_pos(Pos2::ZERO)
            .constrain(false)
            .movable(false)
            .interactable(live)
            .fade_in(false);
        // The layer works in the flyout's own points.
        let to_screen = TSTransform::new(at.to_vec2(), scale);
        ui.ctx().set_transform_layer(area.layer(), to_screen);
        let clip = to_screen.inverse() * rect.intersect(ui.clip_rect());
        let enabled = ui.is_enabled();
        let shown = area.show(ui.ctx(), |ui| {
            ui.set_clip_rect(clip);
            if !live || !enabled {
                // Dimming is for settings that do nothing; this is a picture.
                ui.visuals_mut().disabled_alpha = 1.0;
                ui.disable();
            }
            // Flyout::show paints at absolute positions, so claim its room.
            ui.allocate_space(size);
            self.flyout.show(ui, Pos2::ZERO, cfg, player, &frame)
        });
        for a in shown.inner {
            use crate::flyout::Action;
            match a {
                Action::Pin => self.pinned = !self.pinned,
                Action::Close => self.replay(now, true),
                // There is no window to move, and the settings are open.
                _ => {}
            }
        }
        // The flyout has set the style to its own.
        k.apply(ui.ctx());
    }

    fn stage(&mut self, cfg: &Config, desktop: &Desktop, now: f64) -> Option<Stage> {
        /// Seconds without a flyout between closing and opening.
        const PAUSE: f32 = 0.25;
        let (start, closing) = self.replay?;
        let motion = Motion::new(cfg, desktop.reduce_motion);
        let look = Look::resolve(cfg, desktop, None);
        let edge =
            if matches!(cfg.window.position, Position::TopLeft | Position::TopCenter | Position::TopRight) { -1.0 } else { 1.0 };
        let stage = |anim: WindowAnim, t: f32| Some(Stage { anim, t, edge: vec2(0.0, edge), fold: None });
        let mut t = (now - start) as f32;
        if motion.still() {
            self.replay = None;
            return None;
        }
        if closing {
            let length = motion.duration * 2.0 / 3.0;
            if t < length {
                return stage(look.close, 1.0 - (t / length).powi(2));
            }
            t -= length + PAUSE;
            self.opened = now;
            if t < 0.0 {
                return stage(WindowAnim::Fade, 0.0);
            }
            self.opened = now - f64::from(t);
        }
        if t >= motion.duration {
            self.replay = None;
            return None;
        }
        stage(look.open, motion.ease(t / motion.duration))
    }

    fn paint_wall(&mut self, ui: &Ui, rect: Rect, radius: f32, dark: bool) {
        let size = (rect.size() * detail(rect)).round().max(Vec2::splat(1.0));
        let px = [size.x as u32, size.y as u32];
        if self.wall.as_ref().is_none_or(|(_, p, d)| *p != px || *d != dark) {
            let image = wallpaper::render(px[0], px[1], dark);
            let area = PixelRect { x: 0, y: 0, w: px[0] as i32, h: px[1] as i32 };
            self.backdrop.set(Some(wallpaper::snapshot(&image, area)));
            let pixels = egui::ColorImage::from_rgba_unmultiplied([px[0] as usize, px[1] as usize], image.as_raw());
            self.wall = Some((ui.ctx().load_texture("wallpaper", pixels, egui::TextureOptions::LINEAR), px, dark));
        }
        if let Some((t, ..)) = &self.wall {
            paint::image(ui.painter(), rect, paint::round(radius), t.id(), paint::FULL_UV, Color32::WHITE);
        }
    }
}

/// Wallpaper pixels per point. It is soft enough that a large window does
/// not need them all, and textures have a maximum size.
fn detail(rect: Rect) -> f32 {
    (1400.0 / rect.width().max(rect.height())).min(1.0)
}

/// Where the flyout's corner is on the wallpaper, in its pixels.
fn offset(d: Vec2) -> [i32; 2] {
    [d.x.round() as i32, d.y.round() as i32]
}
