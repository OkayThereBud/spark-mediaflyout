//! The graphics device and how egui output gets onto a surface.

use std::sync::Arc;

use egui::{Color32, Context, FullOutput, TexturesDelta};
use egui_wgpu::{RendererOptions, ScreenDescriptor};
use wgpu::CurrentSurfaceTexture as Frame;
use winit::window::Window;

use crate::{
    config::{Config, GpuBackend, GpuPower},
    error::{Error, Result},
};

/// Shared by all windows. Dropping it frees the graphics memory.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

/// The graphics API entry point for the configured backend.
pub fn instance(cfg: &Config, display: Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>>) -> wgpu::Instance {
    let backends = match cfg.advanced.gpu_backend {
        GpuBackend::Auto if cfg!(windows) => wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
        GpuBackend::Auto => wgpu::Backends::VULKAN | wgpu::Backends::GL,
        GpuBackend::Dx12 => wgpu::Backends::DX12,
        GpuBackend::Vulkan => wgpu::Backends::VULKAN,
        GpuBackend::Gl => wgpu::Backends::GL,
    };
    let mut options = wgpu::BackendOptions::default();
    // Swapchains made for a window handle cannot be transparent; ones made
    // for a DirectComposition visual can.
    options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        flags: wgpu::InstanceFlags::empty(),
        memory_budget_thresholds: Default::default(),
        backend_options: options,
        display,
    })
}

impl Gpu {
    pub fn new(instance: wgpu::Instance, cfg: &Config, surface: Option<&wgpu::Surface<'_>>) -> Result<Self> {
        let wanted = match cfg.advanced.gpu_power {
            GpuPower::Low => wgpu::PowerPreference::LowPower,
            GpuPower::High => wgpu::PowerPreference::HighPerformance,
        };
        let request = |fallback: bool| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wanted,
                force_fallback_adapter: fallback,
                compatible_surface: surface,
                apply_limit_buckets: false,
            }))
        };
        // Machines without a usable card still have a software renderer.
        let adapter = request(false).or_else(|_| request(true)).map_err(|e| Error::Graphics(e.to_string()))?;
        let info = adapter.get_info();
        log::info!("graphics: {} ({:?}, {:?})", info.name, info.backend, info.device_type);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| Error::Graphics(e.to_string()))?;
        device.on_uncaptured_error(Arc::new(|e| log::error!("graphics: {e}")));
        Ok(Self { instance, adapter, device, queue })
    }

    pub fn max_texture_side(&self) -> usize {
        self.device.limits().max_texture_dimension_2d as usize
    }
}

/// Renders egui output with one texture set. Belongs to one egui context.
struct Painter {
    renderer: egui_wgpu::Renderer,
}

impl Painter {
    fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        Self { renderer: egui_wgpu::Renderer::new(&gpu.device, format, RendererOptions::default()) }
    }

    fn upload(&mut self, gpu: &Gpu, delta: &TexturesDelta) {
        for (id, images) in &delta.set {
            for image in images {
                self.renderer.update_texture(&gpu.device, &gpu.queue, *id, image);
            }
        }
    }

    /// Keeps the texture set current when a frame is not drawn.
    fn skip(&mut self, gpu: &Gpu, mut out: FullOutput) {
        self.upload(gpu, &out.textures_delta);
        self.free(&out.textures_delta);
        out.textures_delta.clear();
    }

    fn free(&mut self, delta: &TexturesDelta) {
        for id in &delta.free {
            self.renderer.free_texture(id);
        }
    }

    fn draw(&mut self, gpu: &Gpu, ctx: &Context, mut out: FullOutput, view: &wgpu::TextureView, size: [u32; 2], clear: Color32) {
        self.upload(gpu, &out.textures_delta);
        let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
        let screen = ScreenDescriptor { size_in_pixels: size, pixels_per_point: out.pixels_per_point };
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let extra = self.renderer.update_buffers(&gpu.device, &gpu.queue, &mut encoder, &jobs, &screen);
        {
            let c = clear.to_array().map(|v| f64::from(v) / 255.0);
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0], g: c[1], b: c[2], a: c[3] }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        gpu.queue.submit(extra.into_iter().chain([encoder.finish()]));
        self.free(&out.textures_delta);
        out.textures_delta.clear();
    }
}

/// A window's surface.
pub struct Screen {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    painter: Painter,
    /// Whether the compositor will honour transparency.
    pub transparent: bool,
}

impl Screen {
    pub fn surface(instance: &wgpu::Instance, window: Arc<Window>) -> Result<wgpu::Surface<'static>> {
        instance.create_surface(window).map_err(|e| Error::Graphics(e.to_string()))
    }

    pub fn new(gpu: &Gpu, surface: wgpu::Surface<'static>, size: [u32; 2], cfg: &Config, transparent: bool) -> Result<Self> {
        let caps = surface.get_capabilities(&gpu.adapter);
        // egui blends in gamma space, so a plain (not sRGB) format is right.
        let format = *caps
            .formats
            .iter()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .or(caps.formats.first())
            .ok_or_else(|| Error::Graphics("the window cannot be drawn to".into()))?;
        let alpha = [wgpu::CompositeAlphaMode::PreMultiplied, wgpu::CompositeAlphaMode::Inherit];
        let alpha = alpha.into_iter().find(|a| transparent && caps.alpha_modes.contains(a));
        if transparent && alpha.is_none() {
            log::warn!("this display cannot show transparent windows (offers {:?})", caps.alpha_modes);
        }
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: Default::default(),
            width: size[0].max(1),
            height: size[1].max(1),
            present_mode: present_mode(cfg),
            desired_maximum_frame_latency: 1,
            alpha_mode: alpha.unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: Vec::new(),
        };
        surface.configure(&gpu.device, &config);
        Ok(Self { surface, config, painter: Painter::new(gpu, format), transparent: alpha.is_some() })
    }

    pub fn resize(&mut self, gpu: &Gpu, size: [u32; 2]) {
        if size != [self.config.width, self.config.height] && size[0] > 0 && size[1] > 0 {
            [self.config.width, self.config.height] = size;
            self.surface.configure(&gpu.device, &self.config);
        }
    }

    pub fn configure(&mut self, gpu: &Gpu, cfg: &Config) {
        let mode = present_mode(cfg);
        if mode != self.config.present_mode {
            self.config.present_mode = mode;
            self.surface.configure(&gpu.device, &self.config);
        }
    }

    /// Draws one frame. Returns false if nothing reached the screen and the
    /// frame should be tried again.
    pub fn present(&mut self, gpu: &Gpu, ctx: &Context, out: FullOutput, clear: Color32) -> bool {
        let (frame, stale) = match self.surface.get_current_texture() {
            Frame::Success(f) => (f, false),
            Frame::Suboptimal(f) => (f, true),
            other => {
                // Textures are sent once, so they must not be lost with the frame.
                self.painter.skip(gpu, out);
                log::debug!("no frame to draw to: {other:?}");
                if !matches!(other, Frame::Timeout | Frame::Occluded) {
                    self.surface.configure(&gpu.device, &self.config);
                }
                return matches!(other, Frame::Occluded);
            }
        };
        let view = frame.texture.create_view(&Default::default());
        self.painter.draw(gpu, ctx, out, &view, [self.config.width, self.config.height], clear);
        gpu.queue.present(frame);
        if stale {
            self.surface.configure(&gpu.device, &self.config);
        }
        true
    }
}

fn present_mode(cfg: &Config) -> wgpu::PresentMode {
    if cfg.advanced.vsync { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync }
}

/// Draws egui output into an image, for automated checks of the visuals.
pub struct Offscreen {
    pub gpu: Gpu,
    painter: Painter,
}

const OFFSCREEN: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Offscreen {
    pub fn new(cfg: &Config) -> Result<Self> {
        let gpu = Gpu::new(instance(cfg, None), cfg, None)?;
        let painter = Painter::new(&gpu, OFFSCREEN);
        Ok(Self { gpu, painter })
    }

    /// Starts over with a fresh texture set, for use with a new context.
    pub fn reset(&mut self) {
        self.painter = Painter::new(&self.gpu, OFFSCREEN);
    }

    /// Takes in textures of a frame that is not itself wanted.
    pub fn skip(&mut self, out: FullOutput) {
        self.painter.skip(&self.gpu, out);
    }

    pub fn image(&mut self, ctx: &Context, out: FullOutput, size: [u32; 2], clear: Color32) -> Result<image::RgbaImage> {
        let device = &self.gpu.device;
        let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        self.painter.draw(&self.gpu, ctx, out, &target.create_view(&Default::default()), size, clear);

        let stride = (size[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(stride * size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
            },
            extent,
        );
        self.gpu.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| {
            if let Err(e) = r {
                log::error!("reading the image back: {e}");
            }
        });
        device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| Error::Graphics(e.to_string()))?;
        let data = buffer.slice(..).get_mapped_range().map_err(|e| Error::Graphics(e.to_string()))?;
        let mut pixels = Vec::with_capacity((size[0] * size[1] * 4) as usize);
        for row in data.chunks(stride as usize) {
            pixels.extend_from_slice(&row[..size[0] as usize * 4]);
        }
        image::RgbaImage::from_raw(size[0], size[1], pixels).ok_or_else(|| Error::Graphics("image size".into()))
    }
}
