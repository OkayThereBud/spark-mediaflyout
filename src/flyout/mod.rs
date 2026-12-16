//! The flyout as a widget: the same code runs in the popup window and in the
//! interactive preview of the settings window.

pub mod look;
pub mod state;
pub mod view;

use egui::util::History;
use egui::{Align2, Event, FontId, Id, Key, Modifiers, MouseWheelUnit, Pos2, Rect, Sense, Ui, Vec2};

use crate::{
    config::{Config, Design},
    media::{Command, Palette, Player, Status},
    ui::{
        backdrop::Glass,
        motion::{Motion, Stage},
        paint::mix,
    },
};
pub use look::{Desktop, Look};
pub use view::{Action, Condition, Shown, View};

/// Circumstances of one frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub desktop: Desktop,
    pub glass: Option<Glass>,
    /// The desktop itself is visible behind whatever is not painted over.
    pub see_through: bool,
    pub pinned: bool,
    /// Whether key presses belong to the flyout.
    pub keyboard: bool,
    /// Entrance or exit in progress.
    pub stage: Option<Stage>,
    /// Seconds since the flyout opened.
    pub age: f32,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            desktop: Desktop::default(),
            glass: None,
            see_through: false,
            pinned: false,
            keyboard: true,
            stage: None,
            age: 1e3,
        }
    }
}

pub struct Flyout {
    id: Id,
    state: state::State,
}

impl Flyout {
    pub fn new(id: &str) -> Self {
        Self { id: Id::unique(id), state: state::State::default() }
    }

    /// Identifies a control, to find it in egui's responses.
    pub fn control(&self, key: &str) -> Id {
        self.id.with(key)
    }

    /// Size of the panel in points, before the user's scale.
    pub fn size(cfg: &Config, desktop: &Desktop) -> Vec2 {
        crate::designs::size(&Look::resolve(cfg, desktop, None), cfg)
    }

    /// Draws the flyout with its top-left corner at `at`, applies media
    /// actions to `player` and returns the ones that concern the window.
    pub fn show(&mut self, ui: &mut Ui, at: Pos2, cfg: &Config, player: &mut Player, frame: &Frame) -> Vec<Action> {
        let motion = Motion::new(cfg, frame.desktop.reduce_motion);
        let shown = shown(player);
        self.state.landing = None;
        let now = ui.input(|i| i.time);
        let swap = self.follow(&shown, &motion, now);
        if swap < 1.0 {
            ui.ctx().request_repaint();
        }

        let look = Look::resolve(cfg, &frame.desktop, self.state.palette.as_ref());
        let rect = Rect::from_min_size(at, crate::designs::size(&look, cfg));
        style(ui, &look);
        let layer = ui.layer_id();
        let first = ui.ctx().graphics(|g| g.get(layer).map_or(0, |l| l.all_entries().len()));

        let mut v = View {
            p: ui.painter().clone(),
            cfg,
            look,
            s: &shown,
            state: &mut self.state,
            glass: frame.glass,
            see_through: frame.see_through,
            motion,
            pinned: frame.pinned,
            id: self.id,
            actions: Vec::new(),
            swap,
            age: if motion.still() { 1e3 } else { frame.age },
            since_open: frame.age,
            ui,
        };
        // Lowest of all, so it only gets what no control wants.
        let body = v.ui.interact(rect, self.id.with("body"), Sense::click_and_drag());
        if body.drag_started() && cfg.window.draggable {
            v.send(Action::StartDrag);
        }
        if body.clicked() {
            v.ui.memory_mut(|m| m.stop_text_input());
        }
        crate::designs::paint(&mut v, rect);
        if frame.keyboard {
            keys(&mut v);
        }
        if cfg.controls.scroll_volume && v.ui.is_enabled() && v.ui.rect_contains_pointer(rect) {
            let notches = wheel(v.ui);
            if notches != 0.0 {
                v.send(Action::Nudge(notches));
            }
        }
        if cfg.advanced.show_fps {
            let (now, dt) = v.ui.input(|i| (i.time, i.unstable_dt));
            // Frames drawn over the last second.
            let fps = v.ui.data_mut(|d| {
                let times = d.get_temp_mut_or_insert_with(v.id.with("frames"), || History::<()>::new(0..1000, 1.0));
                if times.iter().last().is_none_or(|(last, ())| now > last) {
                    times.add(now, ());
                }
                times.rate().unwrap_or(0.0)
            });
            let text = format!("{fps:.0} FPS  {:.1} ms  frame {}", dt * 1000.0, v.ui.ctx().cumulative_frame_nr());
            let font = FontId::new(10.0, crate::ui::fonts::family(crate::ui::fonts::INTER));
            let at = rect.left_top() + Vec2::splat(6.0);
            let g = v.p.layout_no_wrap(text, font, egui::Color32::WHITE);
            v.p.rect_filled(Align2::LEFT_TOP.anchor_size(at, g.size()).expand(3.0), 2.0, egui::Color32::from_black_alpha(190));
            v.p.galley(at, g, egui::Color32::WHITE);
        }
        let hinge = crate::designs::hinge(&v.look, rect);
        let actions = std::mem::take(&mut v.actions);

        if let Some(mut stage) = frame.stage {
            stage.fold = hinge;
            stage.apply(ui.ctx(), layer, first, rect);
        }
        self.schedule(ui, &shown, rect);
        self.dispatch(ui, actions, player)
    }

    /// Notices track changes. Returns the eased progress of the transition.
    fn follow(&mut self, s: &Shown, motion: &Motion, now: f64) -> f32 {
        let st = &mut self.state;
        let track = format!("{}\u{1}{}\u{1}{:?}", s.title, s.artist, s.condition);
        let same_art = st.current.as_ref().map(|a| a.key) == s.art.as_ref().map(|a| a.key);
        if track != st.track || !same_art {
            if st.started {
                st.previous = st.current.clone();
                st.changed = now;
                st.from_palette = st.palette.clone();
            } else {
                // Nothing to animate from on the first frame.
                st.changed = now - 1e3;
                st.started = true;
            }
            st.track = track;
            st.current = s.art.clone();
        }
        let length = f64::from(motion.duration * 1.7);
        let t = if length > 0.0 { ((now - st.changed) / length).clamp(0.0, 1.0) as f32 } else { 1.0 };
        // Overshoot would make fades flicker.
        let eased = motion.ease(t).clamp(0.0, 1.0);
        if t >= 1.0 {
            st.previous = None;
            st.from_palette = None;
        }
        st.palette = match (&st.from_palette, s.art.as_ref().map(|a| &a.palette)) {
            (Some(a), Some(b)) => Some(blend(a, b, eased)),
            (_, b) => b.cloned(),
        };
        if t >= 1.0 { 1.0 } else { eased }
    }

    /// Asks for the next frame no sooner than something visible will change.
    fn schedule(&self, ui: &Ui, s: &Shown, rect: Rect) {
        if s.playing() && self.state.scrub.is_none() {
            let per_pixel = s.duration / f64::from(rect.width() * ui.pixels_per_point());
            let next_second = 1.0 - s.position.fract();
            let wait = per_pixel.min(next_second).clamp(0.05, 0.5);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
    }

    fn dispatch(&mut self, ui: &Ui, actions: Vec<Action>, player: &mut Player) -> Vec<Action> {
        let mut rest = Vec::new();
        let count = actions.len();
        for a in actions {
            match a {
                Action::Media(c) => {
                    match c {
                        Command::Next => self.state.direction = 1.0,
                        Command::Previous => self.state.direction = -1.0,
                        _ => {}
                    }
                    player.command(c);
                }
                Action::Skip(s) => player.skip(s),
                Action::Volume(v) => player.set_volume(v),
                Action::Nudge(n) => player.nudge_volume(n),
                Action::Mute => player.toggle_mute(),
                Action::Cycle => player.cycle(),
                other => rest.push(other),
            }
        }
        // This frame was drawn before the player changed: show the outcome
        // now, not at the next scheduled frame.
        if rest.len() < count {
            ui.ctx().request_repaint();
        }
        rest
    }
}

fn blend(a: &Palette, b: &Palette, t: f32) -> Palette {
    Palette {
        dominant: mix(a.dominant, b.dominant, t),
        vibrant: mix(a.vibrant, b.vibrant, t),
        second: mix(a.second, b.second, t),
        bars: a.bars.iter().zip(&b.bars).map(|(x, y)| mix(*x, *y, t)).collect(),
    }
}

/// Flattens the player's state for drawing.
pub fn shown(player: &Player) -> Shown {
    let condition = match player.status() {
        Status::Ready => Condition::Ready,
        Status::Loading => Condition::Loading,
        Status::Idle => Condition::Idle,
        Status::Failed(_) => Condition::Failed,
    };
    let players = if player.is_demo() { 1 } else { player.sessions().count() };
    let volume = player.volume();
    match player.current() {
        Some(s) => Shown {
            condition,
            title: s.track.title.clone(),
            artist: s.track.artist.clone(),
            album: s.track.album.clone(),
            source: s.app.clone(),
            playback: s.playback,
            position: s.now(),
            duration: s.duration,
            shuffle: s.shuffle,
            repeat: s.repeat,
            volume,
            caps: s.caps,
            art: s.art.clone(),
            players,
        },
        None => Shown {
            condition,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            source: String::new(),
            playback: Default::default(),
            position: 0.0,
            duration: 0.0,
            shuffle: false,
            repeat: Default::default(),
            volume,
            caps: Default::default(),
            art: None,
            players,
        },
    }
}

/// Tooltips are the only stock egui element on the flyout.
fn style(ui: &mut Ui, l: &Look) {
    let bg = if l.dark { mix(l.panel, egui::Color32::WHITE, 0.09) } else { mix(l.panel, egui::Color32::WHITE, 0.6) };
    ui.ctx().global_style_mut(|s| {
        s.visuals.popup_shadow = egui::Shadow::NONE;
        s.visuals.window_fill = bg;
        s.visuals.window_stroke = egui::Stroke::new(1.0, mix(bg, l.text, 0.16));
        s.visuals.menu_corner_radius = 6.into();
        s.visuals.override_text_color = Some(crate::ui::paint::ensure_contrast(l.text, bg, 4.5));
        s.spacing.menu_margin = egui::Margin::symmetric(8, 5);
        s.interaction.tooltip_delay = 0.6;
        s.text_styles.insert(egui::TextStyle::Body, FontId::new(12.0, crate::ui::fonts::family(l.family)));
    });
}

/// Wheel movement in notches since the last frame.
fn wheel(ui: &Ui) -> f32 {
    ui.input(|i| {
        i.events
            .iter()
            .map(|e| match e {
                Event::MouseWheel { unit: MouseWheelUnit::Line | MouseWheelUnit::Page, delta, .. } => delta.y,
                Event::MouseWheel { unit: MouseWheelUnit::Point, delta, .. } => delta.y / 50.0,
                _ => 0.0,
            })
            .sum()
    })
}

/// Keyboard shortcuts. Plain keys only count while no control has focus,
/// except arrows, which every control leaves alone.
fn keys(v: &mut View<'_>) {
    let free = v.ui.memory(|m| m.focused().is_none());
    let skip = f64::from(v.cfg.controls.skip_seconds);
    let caps = v.s.caps;
    let hit = |m: Modifiers, k: Key| v.ui.input_mut(|i| i.consume_key(m, k));
    let mut out = Vec::new();
    if hit(Modifiers::CTRL, Key::Comma) {
        out.push(Action::Settings);
    }
    let numbers = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6];
    for (&design, key) in Design::ALL.iter().zip(numbers) {
        if hit(Modifiers::CTRL, key) {
            out.push(Action::Design(design));
        }
    }
    if v.cfg.window.close_on_escape && hit(Modifiers::NONE, Key::Escape) {
        out.push(Action::Close);
    }
    for (key, by) in [(Key::ArrowUp, 1.0), (Key::ArrowDown, -1.0)] {
        if hit(Modifiers::NONE, key) {
            out.push(Action::Nudge(by));
        }
    }
    for (key, by) in [(Key::ArrowLeft, -skip), (Key::ArrowRight, skip)] {
        if hit(Modifiers::NONE, key) {
            out.push(Action::Skip(by));
        }
    }
    if free {
        if hit(Modifiers::NONE, Key::Space) && caps.play_pause {
            out.push(Action::Media(Command::PlayPause));
        }
        if hit(Modifiers::NONE, Key::N) && caps.next {
            out.push(Action::Media(Command::Next));
        }
        if hit(Modifiers::NONE, Key::P) && caps.previous {
            out.push(Action::Media(Command::Previous));
        }
        if hit(Modifiers::NONE, Key::S) && caps.shuffle {
            out.push(Action::Media(Command::Shuffle(!v.s.shuffle)));
        }
        if hit(Modifiers::NONE, Key::R) && caps.repeat {
            out.push(Action::Media(Command::Repeat(v.s.repeat.next())));
        }
        if hit(Modifiers::NONE, Key::M) {
            out.push(Action::Mute);
        }
    }
    v.actions.extend(out);
}
