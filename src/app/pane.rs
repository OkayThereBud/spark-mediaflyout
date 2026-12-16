//! An egui context in a window of its own, drawn only when something changed.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use egui::{Color32, Context, Ui, ViewportId};
use winit::{
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoopProxy},
    window::{Window, WindowAttributes},
};

use super::{
    UserEvent,
    gpu::{self, Gpu, Screen},
};
use crate::{
    config::Config,
    error::{Error, Result},
    ui::fonts,
};

pub struct Pane {
    // Fields drop in order: the surface has to go before its window.
    screen: Screen,
    state: egui_winit::State,
    pub ctx: Context,
    pub window: Arc<Window>,
    /// When the next frame is due.
    due: Option<Instant>,
    last: Option<Instant>,
}

impl Pane {
    /// Opens a hidden window. Brings up the graphics device if there is none.
    pub fn new(
        el: &ActiveEventLoop,
        proxy: &EventLoopProxy<UserEvent>,
        gpu: &mut Option<Gpu>,
        cfg: &Config,
        attributes: WindowAttributes,
        transparent: bool,
    ) -> Result<Self> {
        let attributes = attributes.with_visible(false).with_transparent(transparent);
        let window = Arc::new(el.create_window(attributes).map_err(|e| Error::Window(e.to_string()))?);
        let (g, surface) = match gpu.take() {
            Some(g) => {
                let surface = Screen::surface(&g.instance, window.clone())?;
                (g, surface)
            }
            None => {
                let instance = gpu::instance(cfg, Some(Box::new(el.owned_display_handle())));
                let surface = Screen::surface(&instance, window.clone())?;
                (Gpu::new(instance, cfg, Some(&surface))?, surface)
            }
        };
        let g = gpu.insert(g);
        let size = window.inner_size().into();
        let screen = Screen::new(g, surface, size, cfg, transparent)?;

        let ctx = Context::default();
        if let Some(problem) = fonts::install(&ctx, cfg) {
            log::warn!("{problem}");
        }
        fonts::install_fallback(&ctx);
        let scale = Some(window.scale_factor() as f32);
        let mut state = egui_winit::State::new(ctx.clone(), ViewportId::ROOT, &window, scale, None, Some(g.max_texture_side()));
        state.init_accesskit(el, &window, proxy.clone());
        Ok(Self { screen, state, ctx, window, due: None, last: None })
    }

    /// Whether the window really is see-through.
    pub fn transparent(&self) -> bool {
        self.screen.transparent
    }

    pub fn on_window_event(&mut self, gpu: &Gpu, e: &WindowEvent) {
        match e {
            WindowEvent::Resized(size) => {
                self.screen.resize(gpu, (*size).into());
                self.wake();
            }
            WindowEvent::RedrawRequested => self.wake(),
            _ => {
                if self.state.on_window_event(&self.window, e).repaint {
                    self.wake();
                }
            }
        }
    }

    pub fn on_access(&mut self, e: egui_winit::accesskit_winit::WindowEvent) {
        use egui_winit::accesskit_winit::WindowEvent::*;
        match e {
            InitialTreeRequested => self.ctx.enable_accesskit(),
            ActionRequested(r) => self.state.on_accesskit_action_request(r),
            AccessibilityDeactivated => self.ctx.disable_accesskit(),
        }
        self.wake();
    }

    pub fn configure(&mut self, gpu: &Gpu, cfg: &Config) {
        self.screen.configure(gpu, cfg);
        self.wake();
    }

    /// Asks for a frame as soon as possible.
    pub fn wake(&mut self) {
        self.due = Some(Instant::now());
    }

    /// When to call [`draw`](Self::draw) next, within the frame rate limit.
    pub fn next_frame(&self, max_fps: u32) -> Option<Instant> {
        let gap = Duration::from_secs_f64(1.0 / f64::from(max_fps.max(1)));
        self.due.map(|d| self.last.map_or(d, |l| d.max(l + gap)))
    }

    pub fn draw(&mut self, gpu: &Gpu, clear: Color32, ui: impl FnMut(&mut Ui)) {
        self.last = Some(Instant::now());
        self.due = None;
        // Resize events can lag behind the window itself.
        self.screen.resize(gpu, self.window.inner_size().into());
        let input = self.state.take_egui_input(&self.window);
        let mut out = self.ctx.run_ui(input, ui);
        self.state.handle_platform_output(&self.window, std::mem::take(&mut out.platform_output));
        let delay = out.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        // An absurdly long delay means never.
        self.due = Instant::now().checked_add(delay).filter(|_| delay < Duration::from_secs(86_400));
        if !self.screen.present(gpu, &self.ctx, out, clear) {
            self.due = Some(Instant::now() + Duration::from_millis(50));
        }
    }
}
