//! The design studio: every design, live, side by side.

use egui::{
    Align, CursorIcon, Key, Layout, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, accesskit::Role, pos2, vec2,
};

use super::{
    child,
    preview::Preview,
    widgets::{self, Kind, Skin},
};
use crate::{
    config::{Config, Design, ReduceMotion, ThemeMode},
    designs,
    flyout::Desktop,
    media::Player,
    ui::{
        icons,
        paint::{alpha, mix},
    },
};

pub struct Studio {
    stage: Preview,
    cards: Vec<Preview>,
    /// The design on the stage; `None` follows the one in use.
    chosen: Option<Design>,
    /// Shows real music instead of the samples.
    real: bool,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            stage: Preview::new("stage"),
            cards: Design::ALL.iter().map(|d| Preview::new(d.key())).collect(),
            chosen: None,
            real: false,
        }
    }
}

const CARD: f32 = 178.0;

impl Studio {
    pub fn show(&mut self, ui: &mut Ui, k: &Skin, cfg: &mut Config, player: &mut Player, sample: &mut Player, desktop: &Desktop) {
        let full = ui.max_rect().shrink2(vec2(24.0, 20.0));
        let design = self.chosen.unwrap_or(cfg.general.design);
        let on = |d: Design| {
            let mut c = cfg.clone();
            c.general.design = d;
            c
        };
        let mut pick = design;

        let head = full.with_max_y(full.top() + 46.0);
        k.ty(22.0, 650.0, k.text).draw(ui.painter(), head.with_max_y(head.top() + 26.0), Align::Min, design.label());
        k.ty(13.0, 400.0, k.dim).draw(ui.painter(), head.with_min_y(head.top() + 27.0), Align::Min, designs::tagline(design));
        let mut apply = false;
        let mut theme = None;
        let mut compact = cfg.appearance.compact;
        let tools = UiBuilder::new()
            .max_rect(head.with_max_y(head.top() + 34.0))
            .id_salt("tools")
            .layout(Layout::right_to_left(Align::Center));
        ui.scope_builder(tools, |ui| {
            if design == cfg.general.design {
                ui.add_enabled_ui(false, |ui| widgets::button(ui, k, Some(icons::CHECK), "In use", Kind::Quiet));
            } else {
                apply = widgets::button(ui, k, Some(icons::CHECK), "Use this design", Kind::Primary).clicked();
            }
            ui.add_space(16.0);
            theme = widgets::segmented(ui, k, ThemeMode::OPTIONS, cfg.appearance.theme.key());
        });

        let cards = full.with_min_y(full.bottom() - CARD.min(full.height() * 0.32));
        let stage = Rect::from_min_max(pos2(full.left(), head.bottom() + 12.0), pos2(full.right(), cards.top() - 16.0));
        let shown = if self.real { &mut *player } else { &mut *sample };
        self.stage.show(ui, k, stage, 14.0, &on(design), shown, desktop, cfg.appearance.scale, true);

        // Options over the bottom of the stage
        let bar = Rect::from_min_max(stage.left_bottom() + vec2(10.0, -40.0), stage.right_bottom() - vec2(10.0, 10.0));
        let mut left = child(ui, bar, "stage options");
        left.horizontal(|ui| {
            for (i, (label, on)) in [("Compact", &mut compact), ("My music", &mut self.real)].into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                pill(ui, k, label, on);
            }
        });
        let replay = Rect::from_min_size(bar.right_top() - vec2(30.0, 0.0), vec2(30.0, 30.0));
        ui.painter().rect_filled(replay, 7.0, alpha(k.bg, 0.86));
        let mut right = child(ui, replay.shrink(2.0), "replay");
        if widgets::icon_button(&mut right, k, icons::ARROW_COUNTER_CLOCKWISE, "Replay the animations").clicked() {
            let now = ui.input(|i| i.time);
            self.stage.replay(now, true);
        }

        let n = Design::ALL.len() as f32;
        let gap = 12.0;
        let w = (cards.width() - gap * (n - 1.0)) / n;
        for (i, (&d, preview)) in Design::ALL.iter().zip(&mut self.cards).enumerate() {
            let at = Rect::from_min_size(pos2(cards.left() + i as f32 * (w + gap), cards.top()), vec2(w, cards.height()));
            let r = ui.interact(at, ui.scope_id().with(d.key()), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            r.widget_info(|| {
                WidgetInfo::selected(Role::RadioButton, true, d == design, format!("{}: {}", d.label(), designs::tagline(d)))
            });
            let picture = at.with_max_y(at.bottom() - 28.0);
            // All of them gliding along would draw attention and power.
            let mut still = on(d);
            still.motion.reduce_motion = ReduceMotion::On;
            preview.show(ui, k, picture, 10.0, &still, shown, desktop, 1.0, false);
            let h = ui.ctx().animate_bool_with_time(r.id, r.hovered(), k.quick);
            let edge = if d == design { k.accent } else { alpha(k.text, 0.3 * h) };
            if d == design || h > 0.0 {
                ui.painter().rect_stroke(picture.expand(3.0), 13.0, Stroke::new(2.0, edge), StrokeKind::Inside);
            }
            // Outside the selection ring, so a focused card shows both.
            widgets::focus_ring(ui.painter(), &r, picture.expand(4.0), 13.0, k);
            let name = at.with_min_y(at.bottom() - 22.0);
            let c = if d == design { k.text } else { mix(k.dim, k.text, h) };
            let text = k.ty(12.5, 550.0, c).draw(ui.painter(), name, Align::Center, d.label());
            if d == cfg.general.design {
                widgets::glyph(ui.painter(), pos2(text.left() - 11.0, name.center().y), 12.0, icons::CHECK, k.accent);
            }
            if r.clicked() {
                pick = d;
            }
        }
        // Arrow keys walk through the designs unless something has the focus.
        if ui.memory(|m| m.focused().is_none()) {
            let step = ui.input(|i| i.num_presses(Key::ArrowRight) as i32 - i.num_presses(Key::ArrowLeft) as i32);
            let at = design as i32 + step;
            if step != 0 {
                pick = Design::ALL[at.rem_euclid(Design::ALL.len() as i32) as usize];
            }
        }

        if pick != design {
            self.chosen = Some(pick);
            let now = ui.input(|i| i.time);
            self.stage.replay(now, false);
            ui.ctx().request_repaint();
        }
        if apply {
            cfg.general.design = design;
        }
        if let Some(t) = theme.and_then(ThemeMode::parse) {
            cfg.appearance.theme = t;
        }
        cfg.appearance.compact = compact;
    }
}

/// A labelled switch that stays readable on the wallpaper.
fn pill(ui: &mut Ui, k: &Skin, label: &str, on: &mut bool) {
    let ty = k.ty(12.5, 500.0, k.text);
    let w = ty.width_of(ui.painter(), label).ceil() + 66.0;
    let (at, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
    ui.painter().rect_filled(at, 7.0, alpha(k.bg, 0.86));
    ty.draw(ui.painter(), at.with_min_x(at.left() + 11.0), Align::Min, label);
    let s = Rect::from_center_size(pos2(at.right() - 26.0, at.center().y), vec2(40.0, 24.0));
    widgets::switch(&mut child(ui, s, label), k, label, on);
}
