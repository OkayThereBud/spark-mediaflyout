//! The flyout's window: where it sits, how it comes and goes, and which
//! clicks belong to it.

use std::time::{Duration, Instant};

use egui::{Color32, pos2, vec2};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoopProxy},
    monitor::MonitorHandle,
    window::Window,
};

use super::{
    UserEvent,
    gpu::Gpu,
    pane::Pane,
    placement::{self, Monitor},
};
use crate::{
    config::{self, Config, WindowAnim},
    error::{Error, Result},
    flyout::{Action, Desktop, Flyout, Frame, Look},
    media::Player,
    platform,
    ui::{
        backdrop::{Backdrop, PixelRect},
        motion::{Motion, Stage},
    },
};

/// Room around the panel for its shadow and movement, in points.
const MARGIN: f32 = 44.0;
/// Width in pixels of the desktop picture that gets blurred.
const SNAPSHOT: u32 = 640;
/// How often to look at the pointer while the flyout is open.
const WATCH: Duration = Duration::from_millis(40);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Hidden,
    Opening,
    Open,
    Closing,
}

/// Why the flyout appeared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Somebody asked for it.
    User,
    /// The track changed. Never takes the focus.
    Track,
    /// The tray icon was clicked. Leaves by itself like a track change.
    Tray,
}

pub struct Popup {
    pub pane: Pane,
    flyout: Flyout,
    backdrop: Backdrop,
    phase: Phase,
    /// 0 is hidden, 1 is fully open; linear in time.
    progress: f32,
    last_frame: Instant,
    opened: Instant,
    reason: Reason,
    pub pinned: bool,
    /// Last time the user did something with the flyout.
    touched: Instant,
    had_focus: bool,
    /// The panel on screen, without the window's margin.
    panel: PixelRect,
    monitor: Monitor,
    /// Where the panel's corner is inside the window, in pixels.
    inset: [i32; 2],
    /// Pixels per point, including the user's scale.
    zoom: f32,
    /// Where the panel was put by hand.
    moved: Option<[i32; 2]>,
    /// The window is being dragged; holds the time of the last movement.
    dragging: Option<Instant>,
    through: bool,
    watch: Instant,
}

/// What a round of housekeeping found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Somebody clicked elsewhere.
    pub outside: bool,
    /// A drag ended with the panel at this corner.
    pub dropped: Option<[i32; 2]>,
}

impl Popup {
    pub fn new(el: &ActiveEventLoop, proxy: &EventLoopProxy<UserEvent>, gpu: &mut Option<Gpu>, cfg: &Config) -> Result<Self> {
        let a = Window::default_attributes()
            .with_title("Spark Media Flyout")
            .with_decorations(false)
            .with_resizable(false)
            .with_active(false)
            .with_inner_size(PhysicalSize::new(400, 400));
        let pane = Pane::new(el, proxy, gpu, cfg, platform::window_attributes(a, cfg), true)?;
        platform::prepare(&pane.window, cfg);
        let now = Instant::now();
        Ok(Self {
            pane,
            flyout: Flyout::new("flyout"),
            backdrop: Backdrop::default(),
            phase: Phase::Hidden,
            progress: 0.0,
            last_frame: now,
            opened: now,
            reason: Reason::User,
            pinned: false,
            touched: now,
            had_focus: false,
            panel: PixelRect::default(),
            monitor: Monitor { whole: PixelRect::default(), work: PixelRect::default(), scale: 1.0 },
            inset: [0, 0],
            zoom: 1.0,
            moved: None,
            dragging: None,
            through: false,
            watch: now,
        })
    }

    /// On screen and staying there.
    pub fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Opening | Phase::Open)
    }

    pub fn is_visible(&self) -> bool {
        self.phase != Phase::Hidden
    }

    /// Shows the flyout. `remembered` is a corner saved from an earlier drag.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &mut self,
        el: &ActiveEventLoop,
        gpu: &Gpu,
        cfg: &Config,
        desktop: &Desktop,
        player: &mut Player,
        reason: Reason,
        remembered: Option<[i32; 2]>,
    ) -> Result<()> {
        let now = Instant::now();
        self.touched = now;
        if self.is_open() {
            if reason != Reason::Track {
                self.reason = reason;
                platform::focus(&self.pane.window);
            }
            return Ok(());
        }
        let was_hidden = self.phase == Phase::Hidden;
        if !was_hidden {
            // Caught while leaving: continue from where it is.
            let t = closing(self.progress);
            self.progress = invert(|p| Motion::new(cfg, desktop.reduce_motion).ease(p), t);
        } else {
            self.progress = 0.0;
        }
        self.phase = Phase::Opening;
        self.reason = reason;
        self.last_frame = now;
        if !was_hidden {
            self.pane.wake();
            return Ok(());
        }

        self.opened = now;
        self.had_focus = false;
        self.dragging = None;
        let pointer = platform::pointer().map(|p| [p.x, p.y]);
        let (all, primary) = monitors(el);
        if all.is_empty() {
            self.phase = Phase::Hidden;
            return Err(Error::Window("no monitor is connected".into()));
        }
        self.moved = remembered.filter(|_| cfg.window.remember_position);
        self.monitor = match self.moved {
            Some(at) => placement::nearest(&all, at),
            None => placement::choose(&all, primary, pointer, cfg.window.screen, cfg.window.screen_number),
        };
        // Has to happen before the flyout itself is in the picture.
        let wants = cfg.appearance.backdrop == config::Backdrop::Desktop && cfg.appearance.blur_intensity >= 1.0;
        let shot = wants.then(|| platform::capture(self.monitor.whole, SNAPSHOT)).flatten();
        self.backdrop.set(shot);
        self.arrange(cfg, desktop, pointer);
        // Draw first, so the window never appears empty.
        self.draw(gpu, cfg, desktop, player);
        self.set_through(false);
        let focus = reason != Reason::Track && cfg.window.focus_on_open;
        platform::show(&self.pane.window, focus);
        // Moving a hidden window is not reliable everywhere.
        self.put();
        self.last_frame = Instant::now();
        self.pane.wake();
        log::debug!("flyout opened at {:?} in {:.0} ms", self.panel, now.elapsed().as_secs_f32() * 1e3);
        Ok(())
    }

    pub fn close(&mut self, cfg: &Config, desktop: &Desktop) {
        if self.is_open() {
            let m = Motion::new(cfg, desktop.reduce_motion);
            let t = m.ease(self.progress);
            self.progress = if self.phase == Phase::Opening { invert(closing, t) } else { 1.0 };
            self.phase = Phase::Closing;
            self.last_frame = Instant::now();
            self.pane.wake();
        }
    }

    fn hide(&mut self) {
        self.phase = Phase::Hidden;
        self.progress = 0.0;
        self.pinned = false;
        platform::hide(&self.pane.window);
        // A full picture of the screen is no use until next time.
        self.backdrop.set(None);
    }

    /// Reacts to changed settings while the window exists.
    pub fn configure(&mut self, gpu: &Gpu, cfg: &Config, desktop: &Desktop) {
        self.pane.configure(gpu, cfg);
        platform::prepare(&self.pane.window, cfg);
        if self.is_visible() {
            self.arrange(cfg, desktop, None);
        }
    }

    /// Sizes and positions the window for the current design and settings.
    fn arrange(&mut self, cfg: &Config, desktop: &Desktop, pointer: Option<[i32; 2]>) {
        let m = self.monitor;
        let points = Flyout::size(cfg, desktop);
        // A flyout larger than the screen is of no use; shrink it to fit.
        let area = if cfg.window.cover_taskbar { m.whole } else { m.work };
        let room = vec2(area.w as f32, area.h as f32) / (points * m.scale);
        let scale = cfg.appearance.scale.min(room.x).min(room.y).max(0.3);
        self.zoom = m.scale * scale;
        let size = [(points.x * self.zoom).round() as i32, (points.y * self.zoom).round() as i32];
        let margin = [cfg.window.offset_x, cfg.window.offset_y].map(|v| (v * m.scale).round() as i32);
        let at = match self.moved {
            // By hand it can go anywhere, also over the taskbar.
            Some(at) => placement::inside(m.whole, at, size),
            // Next to a pointer that has since moved on, only the size changes.
            None if pointer.is_none() && self.is_visible() && cfg.window.position == config::Position::Cursor => {
                placement::inside(area, [self.panel.x, self.panel.y], size)
            }
            None => placement::place(cfg.window.position, area, size, margin, pointer),
        };
        self.panel = PixelRect { x: at[0], y: at[1], w: size[0], h: size[1] };
        self.put();
    }

    /// The window's rectangle: the panel with room around it.
    fn frame(&self) -> PixelRect {
        let p = self.panel;
        let m = if self.pane.transparent() { (MARGIN * self.zoom).round() as i32 } else { 0 };
        let full = PixelRect { x: p.x - m, y: p.y - m, w: p.w + 2 * m, h: p.h + 2 * m };
        if !platform::stay_on_screen() {
            return full;
        }
        // Some window managers push windows back onto the screen.
        let w = self.monitor.work;
        let (x, y) = (full.x.max(w.x).min(p.x), full.y.max(w.y).min(p.y));
        let right = (full.x + full.w).min(w.x + w.w).max(p.x + p.w);
        let bottom = (full.y + full.h).min(w.y + w.h).max(p.y + p.h);
        PixelRect { x, y, w: right - x, h: bottom - y }
    }

    fn put(&mut self) {
        let f = self.frame();
        self.inset = [self.panel.x - f.x, self.panel.y - f.y];
        let w = &self.pane.window;
        w.set_outer_position(PhysicalPosition::new(f.x, f.y));
        let size = PhysicalSize::new(f.w as u32, f.h as u32);
        if w.inner_size() != size {
            let _ = w.request_inner_size(size);
        }
        self.pane.wake();
    }

    pub fn on_window_event(&mut self, gpu: &Gpu, cfg: &Config, desktop: &Desktop, e: &WindowEvent) -> bool {
        let mut dismissed = false;
        match e {
            WindowEvent::Focused(true) => self.had_focus = true,
            WindowEvent::Focused(false) => {
                dismissed = self.had_focus && self.phase != Phase::Hidden && self.dragging.is_none();
                self.had_focus = false;
            }
            WindowEvent::Moved(p) if self.dragging.is_some() => {
                self.dragging = Some(Instant::now());
                self.panel.x = p.x + self.inset[0];
                self.panel.y = p.y + self.inset[1];
                self.moved = Some([self.panel.x, self.panel.y]);
                // The blurred desktop has to stay put behind the panel.
                self.pane.wake();
            }
            WindowEvent::ScaleFactorChanged { .. } if self.is_visible() && self.dragging.is_none() => {
                self.arrange(cfg, desktop, None);
            }
            // Using it restarts the countdown; one that opened by itself still
            // leaves by itself afterwards.
            WindowEvent::KeyboardInput { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::CursorMoved { .. } => self.touched = Instant::now(),
            _ => {}
        }
        // Without a global pointer, clicks beside the panel arrive here.
        if matches!(e, WindowEvent::MouseInput { state: winit::event::ElementState::Pressed, .. })
            && let Some(p) = self.pane.ctx.pointer_latest_pos()
        {
            let p = p * self.pane.ctx.pixels_per_point();
            let [x, y] = [p.x as i32 - self.inset[0], p.y as i32 - self.inset[1]];
            dismissed |= x < 0 || y < 0 || x >= self.panel.w || y >= self.panel.h;
        }
        self.pane.on_window_event(gpu, e);
        dismissed
    }

    /// When [`housekeeping`](Self::housekeeping) wants to run next.
    pub fn next_watch(&self) -> Option<Instant> {
        self.is_visible().then_some(self.watch)
    }

    /// Follows the pointer: clicks beside the panel go to what is below it.
    pub fn housekeeping(&mut self, el: &ActiveEventLoop, cfg: &Config, desktop: &Desktop) -> Found {
        self.watch = Instant::now() + WATCH;
        let mut found = Found::default();
        let pointer = platform::pointer();
        let held = pointer.is_some_and(|p| p.pressed);
        // Raising it while it leaves, or while the taskbar is being pressed,
        // makes the two swap places on every round: a flash over the taskbar.
        if cfg.window.always_on_top && self.is_open() && !held {
            platform::keep_above_taskbar(&self.pane.window);
        }
        if let Some(moved) = self.dragging {
            // Without a global pointer, only a longer rest tells that it ended.
            let rest = Duration::from_millis(if pointer.is_some() { 120 } else { 1500 });
            if !held && moved.elapsed() > rest {
                self.dragging = None;
                let (all, _) = monitors(el);
                if !all.is_empty() {
                    let middle = [self.panel.x + self.panel.w / 2, self.panel.y + self.panel.h / 2];
                    self.monitor = placement::nearest(&all, middle);
                    self.arrange(cfg, desktop, None);
                }
                let at = [self.panel.x, self.panel.y];
                self.moved = Some(at);
                found.dropped = Some(at);
            }
            return found;
        }
        let Some(p) = pointer else { return found };
        let over = self.panel.contains(p.x, p.y);
        if over {
            self.touched = Instant::now();
        }
        self.set_through(!over);
        // Clicks from just before it opened do not count.
        found.outside = held && !over && self.opened.elapsed() > Duration::from_millis(250);
        found
    }

    fn set_through(&mut self, through: bool) {
        if self.through != through {
            self.through = through;
            platform::click_through(&self.pane.window, through);
        }
    }

    /// Something happened worth a longer look: the countdown starts again.
    pub fn linger(&mut self) {
        self.touched = Instant::now();
    }

    /// When the flyout should leave by itself.
    pub fn closes_at(&self, cfg: &Config) -> Option<Instant> {
        if self.pinned || !self.is_open() {
            return None;
        }
        stays(cfg, self.reason).map(|d| self.touched + d)
    }

    pub fn start_drag(&mut self) {
        if let Err(e) = self.pane.window.drag_window() {
            log::debug!("cannot drag the flyout: {e}");
            return;
        }
        self.dragging = Some(Instant::now());
    }

    pub fn draw(&mut self, gpu: &Gpu, cfg: &Config, desktop: &Desktop, player: &mut Player) -> Vec<Action> {
        let now = Instant::now();
        let motion = Motion::new(cfg, desktop.reduce_motion);
        // A slow first frame must not swallow the animation.
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(1.0 / 20.0);
        self.last_frame = now;
        let look = Look::resolve(cfg, desktop, None);
        let (length, anim) = match self.phase {
            Phase::Closing => (motion.duration * 0.67, look.close),
            _ => (motion.duration, look.open),
        };
        let step = if length > 0.0 && anim != WindowAnim::None { dt / length } else { 1.0 };
        let mut leaving = false;
        match self.phase {
            Phase::Opening => {
                self.progress = (self.progress + step).min(1.0);
                if self.progress >= 1.0 {
                    self.phase = Phase::Open;
                }
            }
            Phase::Closing => {
                self.progress = (self.progress - step).max(0.0);
                leaving = self.progress <= 0.0;
            }
            Phase::Open | Phase::Hidden => {}
        }
        if leaving {
            self.hide();
            return Vec::new();
        }
        let stage = (self.phase != Phase::Open).then(|| Stage {
            anim,
            t: if self.phase == Phase::Closing { closing(self.progress) } else { motion.ease(self.progress) },
            edge: if self.moved.is_some() { vec2(0.0, 0.5) } else { placement::edge(cfg.window.position) },
            fold: None,
        });

        let native = self.pane.window.scale_factor() as f32;
        self.pane.ctx.set_zoom_factor(self.zoom / native);
        let origin = [self.panel.x - self.inset[0], self.panel.y - self.inset[1]];
        let glass = self.backdrop.glass(&self.pane.ctx, cfg.appearance.blur_intensity, origin, self.zoom);
        let frame = Frame {
            desktop: *desktop,
            glass,
            see_through: self.pane.transparent(),
            pinned: self.pinned,
            keyboard: true,
            stage,
            age: self.opened.elapsed().as_secs_f32(),
        };
        let at = pos2(self.inset[0] as f32, self.inset[1] as f32) / self.zoom;
        let clear = if self.pane.transparent() { Color32::TRANSPARENT } else { look.panel };
        let animating = stage.is_some();
        let Self { pane, flyout, .. } = self;
        let mut actions = Vec::new();
        pane.draw(gpu, clear, |ui| {
            actions.extend(flyout.show(ui, at, cfg, player, &frame));
            if animating {
                ui.ctx().request_repaint();
            }
        });
        actions
    }
}

/// How long a flyout that opened for `reason` stays once left alone.
fn stays(cfg: &Config, reason: Reason) -> Option<Duration> {
    let w = &cfg.window;
    let delay = match reason {
        Reason::Track => w.track_change_delay,
        Reason::User | Reason::Tray if w.auto_close => w.auto_close_delay,
        Reason::Tray => w.track_change_delay,
        Reason::User => return None,
    };
    Some(Duration::from_secs_f32(delay))
}

/// Presence while leaving: starts slowly, then goes.
fn closing(progress: f32) -> f32 {
    1.0 - (1.0 - progress).powi(2)
}

/// Finds where a rising curve reaches `value`.
fn invert(curve: impl Fn(f32) -> f32, value: f32) -> f32 {
    let (mut a, mut b) = (0.0, 1.0);
    for _ in 0..20 {
        let m = (a + b) / 2.0;
        if curve(m) < value { a = m } else { b = m }
    }
    b
}

/// All monitors, left to right, and the index of the primary one.
fn monitors(el: &ActiveEventLoop) -> (Vec<Monitor>, usize) {
    let mut list: Vec<MonitorHandle> = el.available_monitors().collect();
    list.sort_by_key(|m| (m.position().x, m.position().y));
    let primary = el.primary_monitor().and_then(|p| list.iter().position(|m| *m == p)).unwrap_or(0);
    let all = list
        .iter()
        .map(|m| Monitor { whole: platform::whole(m), work: platform::work_area(m), scale: m.scale_factor() as f32 })
        .collect();
    (all, primary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_back_mid_way_does_not_jump() {
        for t in [0.1, 0.5, 0.93] {
            assert!((closing(invert(closing, t)) - t).abs() < 1e-3);
        }
    }

    #[test]
    fn a_tray_click_leaves_by_itself() {
        let mut cfg = Config::default();
        cfg.window.auto_close = false;
        cfg.window.track_change_delay = 4.0;
        cfg.window.auto_close_delay = 9.0;
        assert_eq!(stays(&cfg, Reason::Tray), Some(Duration::from_secs(4)));
        assert_eq!(stays(&cfg, Reason::User), None);
        cfg.window.auto_close = true;
        assert_eq!(stays(&cfg, Reason::Tray), Some(Duration::from_secs(9)));
        assert_eq!(stays(&cfg, Reason::User), Some(Duration::from_secs(9)));
    }
}
