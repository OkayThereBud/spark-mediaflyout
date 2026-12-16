//! The running application: the event loop and what connects windows, media,
//! settings and platform services.
//!
//! One thread owns all state. Platform threads talk to it through the event
//! loop, so there are no locks around application state. Between events the
//! loop sleeps until the earliest moment something is due; with everything
//! hidden that is never.

pub mod cli;
pub mod gpu;
mod pane;
mod placement;
mod popup;
mod remembered;

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use egui_winit::accesskit_winit;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Theme, Window, WindowId},
};

use crate::{
    config::{Config, Store, ThemeMode, export, parse},
    error::{Error, Result},
    flyout::{Action, Desktop},
    input::Remote,
    logging,
    media::{Command, Event as MediaEvent, Options, Player, Request, watch::Watch},
    paths,
    platform::{self, Part, Pick, Service, Signal, Sink},
    settings::{self, Ask, Panel},
};
use gpu::Gpu;
use pane::Pane;
use popup::{Popup, Reason};
use remembered::{Frame, Remembered};

/// Everything that can wake the event loop from outside.
#[derive(Debug)]
pub enum UserEvent {
    Signal(Signal),
    Access(accesskit_winit::Event),
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(e: accesskit_winit::Event) -> Self {
        UserEvent::Access(e)
    }
}

/// How long a hidden flyout keeps its window and graphics memory.
const KEEP: Duration = Duration::from_secs(60);
/// How long edits gather before they are written.
const SETTLE: Duration = Duration::from_millis(400);
/// How often to look for edits made in a text editor.
const POLL_FILE: Duration = Duration::from_secs(1);
/// A toggle this soon after a click outside was that very click.
const SAME_CLICK: Duration = Duration::from_millis(500);

/// Runs until the user quits.
pub fn run(first: Option<Remote>) -> Result<()> {
    let (store, loaded) = Store::open(paths::config_file());
    logging::configure(&loaded.config);
    log::info!("version {}, settings from {}", env!("CARGO_PKG_VERSION"), store.path.display());
    for i in &loaded.issues {
        log::warn!("settings: {} {}", i.path, i.message);
    }

    let mut builder = EventLoop::<UserEvent>::with_user_event();
    platform::event_loop(&mut builder, &loaded.config);
    let el = builder.build().map_err(|e| Error::Window(e.to_string()))?;
    let proxy = el.create_proxy();
    let p = proxy.clone();
    let sink: Sink = Arc::new(move |s| {
        // Fails only while the loop is shutting down.
        let _ = p.send_event(UserEvent::Signal(s));
    });

    let cfg = loaded.config;
    let mut panel = Panel::default();
    panel.set_issues(loaded.issues);
    let media = platform::media::start(Options::new(&cfg, false), sink.clone());
    let service = match Service::start(&cfg, sink.clone()) {
        Ok(s) => Some(s),
        Err(e) => {
            log::error!("{e}");
            panel.set_problem("service", Some(e.to_string()));
            None
        }
    };
    if cfg.general.start_with_system
        && let Err(e) = platform::set_autostart(true, &sink)
    {
        log::warn!("{e}");
    }
    let mut app = App {
        player: Player::new(&cfg, Some(media)),
        desktop: desktop(&cfg),
        remembered: Remembered::load(),
        reframed: false,
        saved: cfg.clone(),
        applied: cfg.clone(),
        cfg,
        store,
        panel,
        service,
        sink,
        proxy,
        gpu: None,
        popup: None,
        window: None,
        watch: Watch::default(),
        tip: String::new(),
        first,
        save_at: None,
        poll_at: Instant::now(),
        hidden_at: None,
        dismissed_at: None,
        visible: false,
        freed: false,
        failure: None,
    };
    el.run_app(&mut app).map_err(|e| Error::Window(e.to_string()))?;
    app.save();
    app.failure.map_or(Ok(()), Err)
}

fn desktop(cfg: &Config) -> Desktop {
    platform::desktop(match cfg.appearance.theme {
        ThemeMode::System => None,
        ThemeMode::Light => Some(false),
        ThemeMode::Dark => Some(true),
    })
}

struct App {
    cfg: Config,
    /// The settings everything was last brought in line with.
    applied: Config,
    /// The settings as they are in the file.
    saved: Config,
    store: Store,
    remembered: Remembered,
    /// The settings window moved or changed size since its place was noted.
    reframed: bool,
    player: Player,
    desktop: Desktop,
    panel: Panel,
    service: Option<Service>,
    sink: Sink,
    proxy: EventLoopProxy<UserEvent>,
    // Windows before the device they draw with.
    popup: Option<Popup>,
    window: Option<Pane>,
    gpu: Option<Gpu>,
    /// The last real track, to notice changes.
    watch: Watch,
    /// What the tray icon says.
    tip: String,
    /// What to do once running.
    first: Option<Remote>,
    save_at: Option<Instant>,
    poll_at: Instant,
    hidden_at: Option<Instant>,
    /// When a click elsewhere closed the flyout.
    dismissed_at: Option<Instant>,
    /// Whether the media backend was told that somebody is looking.
    visible: bool,
    /// Global hotkeys are off because one is being recorded.
    freed: bool,
    failure: Option<Error>,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(r) = self.first.take() {
            self.remote(el, r);
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, e: UserEvent) {
        match e {
            UserEvent::Signal(s) => self.signal(el, s),
            UserEvent::Access(e) => {
                let panes = [self.popup.as_mut().map(|p| &mut p.pane), self.window.as_mut()];
                if let Some(p) = panes.into_iter().flatten().find(|p| p.window.id() == e.window_id) {
                    p.on_access(e.window_event);
                }
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, e: WindowEvent) {
        let Some(gpu) = &self.gpu else { return };
        if let Some(p) = self.popup.as_mut().filter(|p| p.pane.window.id() == id) {
            if matches!(e, WindowEvent::CloseRequested) {
                return self.dismiss(el);
            }
            if p.on_window_event(gpu, &self.cfg, &self.desktop, &e) {
                self.clicked_elsewhere(el);
            } else if matches!(e, WindowEvent::Moved(_) | WindowEvent::RedrawRequested) {
                // While the system moves a window it runs its own loop.
                self.draw_due(el);
            }
        } else if let Some(w) = self.window.as_mut().filter(|w| w.window.id() == id) {
            match e {
                WindowEvent::CloseRequested => self.close_settings(el),
                e => {
                    w.on_window_event(gpu, &e);
                    // Noted once the events settle: while a window is being
                    // maximized it moves before it knows it is maximized.
                    if matches!(e, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                        self.reframed = true;
                    }
                    if matches!(e, WindowEvent::Resized(_) | WindowEvent::RedrawRequested) {
                        self.draw_due(el);
                    }
                }
            }
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if self.window.is_some() {
            self.note_settings_frame();
            self.remembered.save();
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if std::mem::take(&mut self.reframed) {
            self.note_settings_frame();
        }
        self.housekeeping(el);
        self.draw_due(el);
        self.follow_settings();
        let next = self.next();
        el.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

impl App {
    /// The earliest moment anything has to happen.
    fn next(&self) -> Option<Instant> {
        let fps = self.cfg.advanced.max_fps;
        let popup = self.popup.as_ref();
        let visible = popup.is_some_and(Popup::is_visible) || self.window.is_some();
        [
            popup.filter(|p| p.is_visible()).and_then(|p| p.pane.next_frame(fps)),
            popup.and_then(Popup::next_watch),
            popup.and_then(|p| p.closes_at(&self.cfg)),
            self.window.as_ref().and_then(|w| w.next_frame(fps)),
            self.save_at,
            visible.then_some(self.poll_at),
            self.hidden_at.filter(|_| self.popup.is_some() && self.cfg.advanced.release_gpu).map(|t| t + KEEP),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn housekeeping(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let visible = self.popup.as_ref().is_some_and(Popup::is_visible) || self.window.is_some();
        if visible != self.visible {
            self.visible = visible;
            self.player.request(Request::Configure(Options::new(&self.cfg, visible)));
        }
        if self.save_at.is_some_and(|t| t <= now) {
            self.save();
        }
        if visible && self.poll_at <= now {
            self.poll_at = now + POLL_FILE;
            self.reload();
        }
        // Wake whoever shows the demo player when it moves on to another track.
        if visible && (self.player.tick() | (self.window.is_some() && self.panel.tick())) {
            self.wake();
        }
        if let Some(p) = self.popup.as_mut().filter(|p| p.next_watch().is_some_and(|t| t <= now)) {
            let found = p.housekeeping(el, &self.cfg, &self.desktop);
            if let Some(at) = found.dropped.filter(|_| self.cfg.window.remember_position) {
                self.remembered.position = Some(at);
                self.remembered.save();
            }
            if found.outside {
                self.clicked_elsewhere(el);
            }
        }
        if self.popup.as_ref().and_then(|p| p.closes_at(&self.cfg)).is_some_and(|t| t <= now) {
            self.dismiss(el);
        }
        if self.hidden_at.is_some_and(|t| t + KEEP <= now) && self.cfg.advanced.release_gpu {
            self.hidden_at = None;
            self.popup = None;
            if self.window.is_none() {
                self.gpu = None;
            }
            log::debug!("released the flyout's graphics memory");
        }
    }

    /// Draws every window whose frame is due.
    fn draw_due(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let fps = self.cfg.advanced.max_fps;
        let due = |p: &Pane| p.next_frame(fps).is_some_and(|t| t <= now);
        let Some(gpu) = &self.gpu else { return };

        if let Some(p) = self.popup.as_mut().filter(|p| p.is_visible() && due(&p.pane)) {
            let actions = p.draw(gpu, &self.cfg, &self.desktop, &mut self.player);
            if !p.is_visible() {
                self.hidden(el);
            }
            for a in actions {
                self.action(el, a);
            }
            self.watch.settle(&self.player);
        }
        let Some(gpu) = &self.gpu else { return };
        if let Some(w) = self.window.as_mut().filter(|w| due(w)) {
            let mut asks = Vec::new();
            let (panel, cfg, player, desktop) = (&mut self.panel, &mut self.cfg, &mut self.player, &self.desktop);
            let path = &self.store.path;
            w.draw(gpu, settings::background(desktop), |ui| asks.extend(panel.show(ui, cfg, player, desktop, path)));
            for a in asks {
                self.ask(el, a);
            }
            self.watch.settle(&self.player);
            self.free_hotkeys();
        }
        self.follow_settings();
    }

    /// Lets go of the global hotkeys while a new one is being pressed.
    fn free_hotkeys(&mut self) {
        let free = self.panel.capturing();
        if free == self.freed {
            return;
        }
        self.freed = free;
        if let Some(s) = &self.service {
            let mut cfg = self.cfg.clone();
            cfg.hotkeys.enabled &= !free;
            s.configure(&cfg);
        }
    }

    fn wake(&mut self) {
        if let Some(p) = &mut self.popup {
            p.pane.wake();
        }
        if let Some(w) = &mut self.window {
            w.wake();
        }
    }

    fn signal(&mut self, el: &ActiveEventLoop, s: Signal) {
        match s {
            Signal::Media(e) => self.media(el, e),
            Signal::Remote(r) => self.remote(el, r),
            Signal::TrayClick => {
                self.toggle(el, Reason::Tray);
                self.wake();
            }
            Signal::Desktop => {
                let d = desktop(&self.cfg);
                if d != self.desktop {
                    self.desktop = d;
                    self.theme_window();
                    self.wake();
                }
            }
            Signal::Problem(part, text) => {
                if let Some(t) = &text {
                    log::warn!("{t}");
                }
                let key = match part {
                    Part::Hotkeys => "hotkeys",
                    Part::Tray => "tray",
                    Part::Autostart => "autostart",
                };
                self.panel.set_problem(key, text);
                self.wake();
            }
            Signal::Picked(what, path) => self.picked(what, &path),
        }
    }

    fn media(&mut self, el: &ActiveEventLoop, e: MediaEvent) {
        self.player.on_event(e);
        self.wake();
        let news = self.watch.see(&self.player);
        let tip = match self.player.current().filter(|_| !self.player.is_demo()).map(|s| &s.track).filter(|t| !t.title.is_empty())
        {
            Some(t) if t.artist.is_empty() => t.title.clone(),
            Some(t) => format!("{}\n{}", t.title, t.artist),
            None => "Spark Media Flyout".into(),
        };
        if tip != self.tip {
            if let Some(s) = &self.service {
                s.tooltip(&tip);
            }
            self.tip = tip;
        }
        let w = &self.cfg.window;
        if !news || !w.open_on_track_change {
            return;
        }
        if let Some(p) = self.popup.as_mut().filter(|p| p.is_open()) {
            p.linger();
        } else if !(w.quiet_in_fullscreen && platform::fullscreen()) {
            self.open(el, Reason::Track);
        }
    }

    fn remote(&mut self, el: &ActiveEventLoop, r: Remote) {
        log::debug!("asked to {}", r.name());
        match r {
            Remote::Toggle => self.toggle(el, Reason::User),
            Remote::Show => self.open(el, Reason::User),
            Remote::Hide => self.dismiss(el),
            Remote::Settings => self.open_settings(el, false),
            Remote::Studio => self.open_settings(el, true),
            Remote::PlayPause => self.player.command(Command::PlayPause),
            Remote::Next => self.player.command(Command::Next),
            Remote::Previous => self.player.command(Command::Previous),
            Remote::VolumeUp => self.player.nudge_volume(1.0),
            Remote::VolumeDown => self.player.nudge_volume(-1.0),
            Remote::Quit => el.exit(),
        }
        self.wake();
    }

    fn toggle(&mut self, el: &ActiveEventLoop, reason: Reason) {
        if self.popup.as_ref().is_some_and(Popup::is_open) {
            self.dismiss(el);
        } else if self.dismissed_at.take().is_none_or(|t| t.elapsed() > SAME_CLICK) {
            self.open(el, reason);
        }
    }

    fn open(&mut self, el: &ActiveEventLoop, reason: Reason) {
        self.reload();
        self.follow_settings();
        self.desktop = desktop(&self.cfg);
        self.hidden_at = None;
        if let Err(e) = self.try_open(el, reason) {
            log::error!("the flyout cannot open: {e}");
            self.popup = None;
            self.fail(el, e);
        }
    }

    fn try_open(&mut self, el: &ActiveEventLoop, reason: Reason) -> Result<()> {
        if self.popup.is_none() {
            self.popup = Some(Popup::new(el, &self.proxy, &mut self.gpu, &self.cfg)?);
        }
        if let (Some(p), Some(gpu)) = (&mut self.popup, &self.gpu) {
            p.open(el, gpu, &self.cfg, &self.desktop, &mut self.player, reason, self.remembered.position)?;
        }
        Ok(())
    }

    /// Without any window there is nothing left to show the error in.
    fn fail(&mut self, el: &ActiveEventLoop, e: Error) {
        if self.window.is_none() && !self.cfg.general.show_tray_icon {
            self.failure = Some(e);
            el.exit();
        }
    }

    fn dismiss(&mut self, el: &ActiveEventLoop) {
        if let Some(p) = &mut self.popup {
            p.close(&self.cfg, &self.desktop);
            // Without motion this already hides it.
            self.draw_due(el);
        }
    }

    fn clicked_elsewhere(&mut self, el: &ActiveEventLoop) {
        let Some(p) = self.popup.as_ref().filter(|p| p.is_open()) else { return };
        if self.cfg.window.close_on_outside_click && !p.pinned {
            self.dismissed_at = Some(Instant::now());
            self.dismiss(el);
        }
    }

    /// The flyout has finished leaving.
    fn hidden(&mut self, el: &ActiveEventLoop) {
        self.hidden_at = Some(Instant::now());
        if !platform::can_hide() {
            self.popup = None;
        }
        if !self.cfg.general.run_in_background && self.window.is_none() {
            el.exit();
        }
    }

    fn action(&mut self, el: &ActiveEventLoop, a: Action) {
        match a {
            Action::Close => self.dismiss(el),
            Action::Pin => {
                if let Some(p) = &mut self.popup {
                    p.pinned = !p.pinned;
                    p.pane.wake();
                }
            }
            Action::Settings => {
                self.open_settings(el, false);
                if self.popup.as_ref().is_some_and(|p| !p.pinned) {
                    self.dismiss(el);
                }
            }
            Action::StartDrag => {
                if let Some(p) = &mut self.popup {
                    p.start_drag();
                }
            }
            Action::Design(d) => self.cfg.general.design = d,
            // The flyout deals with these itself.
            Action::Media(_) | Action::Skip(_) | Action::Volume(_) | Action::Nudge(_) | Action::Mute | Action::Cycle => {}
        }
    }

    fn open_settings(&mut self, el: &ActiveEventLoop, designs: bool) {
        if designs {
            self.panel.show_designs();
        }
        if self.window.is_none() {
            self.desktop = desktop(&self.cfg);
            let mut a = Window::default_attributes()
                .with_title("Spark Media Flyout")
                .with_window_icon(icon())
                .with_theme(Some(if self.desktop.dark { Theme::Dark } else { Theme::Light }))
                .with_inner_size(LogicalSize::new(1080.0, 760.0))
                .with_min_inner_size(LogicalSize::new(720.0, 480.0));
            if let Some(f) = self.remembered.settings {
                let screens: Vec<_> = el.available_monitors().map(|m| (m.position(), m.size())).collect();
                a = a.with_inner_size(PhysicalSize::new(f.size[0], f.size[1]));
                if let Some(at) = f.at.filter(|&at| on_a_screen(&screens, at, f.size[0])) {
                    a = a.with_position(PhysicalPosition::new(at[0], at[1]));
                }
            }
            match Pane::new(el, &self.proxy, &mut self.gpu, &self.cfg, a, false) {
                Ok(w) => {
                    self.window = Some(w);
                    self.draw_first();
                }
                Err(e) => {
                    log::error!("the settings cannot open: {e}");
                    return self.fail(el, e);
                }
            }
        }
        if let Some(w) = &mut self.window {
            w.window.set_visible(true);
            if self.remembered.settings.is_some_and(|f| f.maximized) && !w.window.is_maximized() {
                w.window.set_maximized(true);
            }
            w.window.set_minimized(false);
            w.window.focus_window();
            w.wake();
        }
    }

    /// Fills the settings window before it appears.
    fn draw_first(&mut self) {
        let (Some(w), Some(gpu)) = (&mut self.window, &self.gpu) else { return };
        let (panel, cfg, player, desktop) = (&mut self.panel, &mut self.cfg, &mut self.player, &self.desktop);
        let path = &self.store.path;
        w.draw(gpu, settings::background(desktop), |ui| {
            panel.show(ui, cfg, player, desktop, path);
        });
    }

    /// Keeps the settings window's place for the next time it opens. A
    /// maximized window keeps the place it will go back to.
    fn note_settings_frame(&mut self) {
        let Some(w) = &self.window else { return };
        let win = &w.window;
        if win.is_minimized() == Some(true) || !win.is_visible().unwrap_or(true) {
            return;
        }
        let maximized = win.is_maximized();
        let size = win.inner_size();
        let mut f = self.remembered.settings.unwrap_or(Frame { at: None, size: [size.width, size.height], maximized });
        f.maximized = maximized;
        if !maximized {
            f.at = win.outer_position().ok().map(|p| [p.x, p.y]);
            f.size = [size.width, size.height];
        }
        self.remembered.settings = Some(f);
    }

    fn close_settings(&mut self, el: &ActiveEventLoop) {
        self.note_settings_frame();
        self.remembered.save();
        self.window = None;
        self.panel.closed();
        self.free_hotkeys();
        self.save();
        let flyout = self.popup.as_ref().is_some_and(Popup::is_visible);
        if self.popup.is_none() && self.cfg.advanced.release_gpu {
            self.gpu = None;
        }
        if !self.cfg.general.run_in_background && !flyout {
            el.exit();
        }
    }

    fn theme_window(&self) {
        if let Some(w) = &self.window {
            w.window.set_theme(Some(if self.desktop.dark { Theme::Dark } else { Theme::Light }));
        }
    }

    fn ask(&mut self, el: &ActiveEventLoop, a: Ask) {
        match a {
            Ask::Pick(what) => {
                if let Some(w) = &self.window {
                    platform::pick_file(&w.window, what, self.sink.clone());
                }
            }
            Ask::OpenFolder => {
                self.save();
                let dir = paths::config_dir();
                self.try_shell(&dir.to_string_lossy());
            }
            Ask::OpenFile => {
                self.save();
                let file = self.store.path.clone();
                self.try_shell(&file.to_string_lossy());
            }
            Ask::OpenLog => self.try_shell(&logging::path().to_string_lossy()),
            Ask::ShowFlyout => self.open(el, Reason::User),
            Ask::ForgetPosition => {
                self.remembered.position = None;
                self.remembered.save();
            }
        }
    }

    fn try_shell(&mut self, target: &str) {
        if let Err(e) = platform::open(target) {
            self.panel.notify(e.to_string());
        }
    }

    fn picked(&mut self, what: Pick, path: &Path) {
        match what {
            Pick::Font => self.cfg.typography.font_file = path.to_string_lossy().into_owned(),
            Pick::Export => {
                let done = export(&self.cfg, path);
                self.panel.notify(match done {
                    Ok(()) => format!("Exported to {}", path.display()),
                    Err(e) => format!("Could not export: {e}"),
                });
            }
            Pick::Import => {
                let read = std::fs::read_to_string(path).map_err(|e| e.to_string());
                match read.and_then(|t| parse(&t).map_err(|i| i.message)) {
                    Ok(l) => {
                        self.panel.imported(std::mem::replace(&mut self.cfg, l.config), l.issues.len());
                        self.panel.set_issues(l.issues);
                    }
                    Err(e) => self.panel.notify(format!("Nothing was imported: {e}")),
                }
            }
        }
        self.wake();
    }

    /// Picks up edits made outside the app.
    fn reload(&mut self) {
        // Our own unsaved edits are newer than anything in the file.
        if self.save_at.is_some() {
            return;
        }
        match self.store.poll() {
            None => {}
            Some(Ok(l)) => {
                log::info!("the settings file changed");
                self.saved = l.config.clone();
                self.cfg = l.config;
                self.follow_settings();
                self.panel.set_issues(l.issues);
                self.wake();
            }
            Some(Err(issue)) => {
                log::warn!("{}", issue.message);
                self.panel.set_issues(vec![issue]);
                self.wake();
            }
        }
    }

    fn save(&mut self) {
        self.save_at = None;
        if self.cfg == self.saved {
            return;
        }
        match self.store.save(&self.cfg) {
            Ok(()) => {
                self.saved = self.cfg.clone();
                self.panel.set_problem("save", None);
            }
            Err(e) => {
                log::error!("cannot save the settings: {e}");
                self.panel.set_problem("save", Some(format!("Settings could not be saved: {e}")));
            }
        }
    }

    /// Brings everything in line with changed settings.
    fn follow_settings(&mut self) {
        if self.cfg == self.applied {
            return;
        }
        let old = std::mem::replace(&mut self.applied, self.cfg.clone());
        let new = &self.cfg;
        if *new != self.saved {
            self.save_at = Some(Instant::now() + SETTLE);
        }
        if old.advanced != new.advanced {
            logging::configure(new);
        }
        self.player.configure(new);
        let options = Options::new(new, self.visible);
        if options != Options::new(&old, self.visible) {
            self.player.request(Request::Configure(options));
        }
        if let Some(s) = &self.service {
            s.configure(new);
        }
        if old.general.start_with_system != new.general.start_with_system {
            let done = platform::set_autostart(new.general.start_with_system, &self.sink);
            self.panel.set_problem("autostart", done.err().map(|e| e.to_string()));
        }
        if old.appearance.theme != new.appearance.theme {
            self.desktop = desktop(new);
        }
        let font = |c: &Config| (c.typography.font, c.typography.font_file.clone());
        if font(&old) != font(new) {
            let mut problem = None;
            for p in [self.popup.as_ref().map(|p| &p.pane), self.window.as_ref()].into_iter().flatten() {
                problem = crate::ui::fonts::install(&p.ctx, new);
            }
            self.panel.set_problem("font", problem);
        }
        if let Some(gpu) = &self.gpu {
            if let Some(p) = &mut self.popup {
                p.configure(gpu, new, &self.desktop);
            }
            if let Some(w) = &mut self.window {
                w.configure(gpu, new);
            }
        }
    }
}

fn icon() -> Option<winit::window::Icon> {
    let i = crate::ui::mark::render(64);
    winit::window::Icon::from_rgba(i.into_raw(), 64, 64).ok()
}

/// Whether a window whose top-left corner is `at` keeps enough of its title
/// bar on one of `screens` to be dragged back.
fn on_a_screen(screens: &[(PhysicalPosition<i32>, PhysicalSize<u32>)], at: [i32; 2], width: u32) -> bool {
    const BAR: i64 = 32;
    const GRIP: i64 = 96;
    let [x, y] = at.map(i64::from);
    screens.iter().any(|(p, s)| {
        let (sx, sy) = (i64::from(p.x), i64::from(p.y));
        let (sw, sh) = (i64::from(s.width), i64::from(s.height));
        let across = (x + i64::from(width)).min(sx + sw) - x.max(sx);
        let down = (y + BAR).min(sy + sh) - y.max(sy);
        across >= GRIP && down >= BAR / 2
    })
}
