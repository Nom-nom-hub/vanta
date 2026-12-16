//! Reusable wgpu surface presenter for a winit window.
//!
//! `SurfacePresenter` owns the winit window, wgpu surface/device/queue, and
//! draws a [`DisplayList`] with the same GPU pipeline used by the headless
//! renderer. It does not run an event loop; the caller drives redraws on
//! damage and forwards window events.

use std::num::NonZeroU32;
use std::sync::Arc;

use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

use crate::display_list::DisplayList;
use crate::font::FontStore;
use crate::gpu::{GpuContext, GpuError, block_on};
use crate::image::ImageStore;
use crate::raster::Canvas;
use crate::window::{WindowConfig, WindowError, is_srgb_format};

/// Owns a winit window and wgpu surface for presenting display lists.
pub struct SurfacePresenter {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    context: GpuContext,
}

impl SurfacePresenter {
    /// Creates a window and initializes its GPU surface.
    ///
    /// Must be called on the main thread on platforms with that requirement.
    ///
    /// # Errors
    /// Returns a typed error when window, adapter, device, or surface setup
    /// fails.
    pub fn new(event_loop: &ActiveEventLoop, config: &WindowConfig) -> Result<Self, WindowError> {
        let attributes = Window::default_attributes()
            .with_title(config.title.clone())
            .with_inner_size(LogicalSize::new(
                f64::from(config.width),
                f64::from(config.height),
            ));
        let window = event_loop
            .create_window(attributes)
            .map_err(|error| WindowError::Window(error.to_string()))?;
        let window = Arc::new(window);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| WindowError::Surface(error.to_string()))?;
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false,
        }))
        .map_err(|_| WindowError::Gpu(GpuError::NoAdapter))?;
        let caps = surface.get_capabilities(&adapter);
        if caps.formats.is_empty() {
            return Err(WindowError::Surface(
                "surface reports no supported formats".to_string(),
            ));
        }
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|format| !is_srgb_format(*format))
            .unwrap_or(caps.formats[0]);
        let inner = window.inner_size();
        let width = inner.width.max(1);
        let height = inner.height.max(1);
        let mut surface_config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| WindowError::Surface("no default surface configuration".to_string()))?;
        surface_config.format = format;
        surface_config.present_mode = wgpu::PresentMode::Fifo;
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vanta-browser-device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
            default_queue: wgpu::QueueDescriptor {
                label: Some("vanta-browser-queue"),
            },
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
        }))
        .map_err(|error| WindowError::Gpu(GpuError::RequestDevice(error.to_string())))?;
        let context = GpuContext::from_device(device, queue, format).map_err(WindowError::Gpu)?;
        surface.configure(&context.device, &surface_config);
        Ok(Self {
            window,
            surface,
            surface_config,
            context,
        })
    }

    /// winit window id.
    #[must_use]
    pub fn window_id(&self) -> WindowId {
        self.window.id()
    }

    /// Requests one redraw from the windowing system.
    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    /// Updates the native window title.
    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// Physical inner size in pixels.
    #[must_use]
    pub fn inner_size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    /// DPI scale factor.
    #[must_use]
    pub fn scale_factor(&self) -> f64 {
        self.window.scale_factor()
    }

    /// Resizes the surface to physical pixels.
    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if self.surface_config.width == width && self.surface_config.height == height {
            return;
        }
        self.surface_config.width = width;
        self.surface_config.height = height;
        self.surface
            .configure(&self.context.device, &self.surface_config);
    }

    /// Draws `display_list` into the surface and presents it.
    ///
    /// # Errors
    /// Returns [`WindowError::Gpu`] on validation failure.
    pub fn present(
        &self,
        display_list: &DisplayList,
        images: &ImageStore,
    ) -> Result<(), WindowError> {
        let fonts = FontStore::default();
        self.present_with_fonts(display_list, images, &fonts)
    }

    /// Draws `display_list` into the surface with loaded/bundled fonts and
    /// presents it.
    ///
    /// # Errors
    /// Returns [`WindowError::Gpu`] on validation failure.
    pub fn present_with_fonts(
        &self,
        display_list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
    ) -> Result<(), WindowError> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface
                    .configure(&self.context.device, &self.surface_config);
                self.window.request_redraw();
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(WindowError::Gpu(GpuError::Surface(
                    "surface texture acquisition raised a validation error".to_string(),
                )));
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder =
            self.context
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("vanta-browser-encoder"),
                });
        let scale = self.window.scale_factor() as f32;
        self.context.encode(
            &mut encoder,
            &view,
            display_list,
            images,
            fonts,
            scale,
            self.surface_config.width,
            self.surface_config.height,
        );
        self.context.queue.submit(Some(encoder.finish()));
        self.context.queue.present(frame);
        Ok(())
    }
}

/// CPU-only winit window presenter used when no wgpu device can be created.
///
/// The whole frame (chrome and page) is painted by the CPU reference
/// rasterizer into a [`Canvas`] and copied to a softbuffer framebuffer surface.
/// It never uses the GPU pipeline.
pub struct CpuPresenter {
    window: Arc<Window>,
    _context: softbuffer::Context<Arc<Window>>,
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    width: u32,
    height: u32,
}

impl CpuPresenter {
    /// Creates a window and CPU framebuffer surface.
    ///
    /// # Errors
    /// Returns a typed error when window creation or software surface setup
    /// fails.
    pub fn new(event_loop: &ActiveEventLoop, config: &WindowConfig) -> Result<Self, WindowError> {
        let attributes = Window::default_attributes()
            .with_title(config.title.clone())
            .with_inner_size(LogicalSize::new(
                f64::from(config.width),
                f64::from(config.height),
            ));
        let window = event_loop
            .create_window(attributes)
            .map_err(|error| WindowError::Window(error.to_string()))?;
        let window = Arc::new(window);
        let inner = window.inner_size();
        let width = inner.width.max(1);
        let height = inner.height.max(1);
        let context = softbuffer::Context::new(window.clone()).map_err(|error| {
            WindowError::Surface(format!("CPU fallback display context failed: {error}"))
        })?;
        let mut surface = softbuffer::Surface::new(&context, window.clone()).map_err(|error| {
            WindowError::Surface(format!("CPU fallback framebuffer failed: {error}"))
        })?;
        surface
            .resize(
                NonZeroU32::new(width).unwrap_or(NonZeroU32::MIN),
                NonZeroU32::new(height).unwrap_or(NonZeroU32::MIN),
            )
            .map_err(|error| {
                WindowError::Surface(format!("CPU fallback framebuffer resize failed: {error}"))
            })?;
        Ok(Self {
            window,
            _context: context,
            surface,
            width,
            height,
        })
    }

    /// winit window id.
    #[must_use]
    pub fn window_id(&self) -> WindowId {
        self.window.id()
    }

    /// Requests one redraw from the windowing system.
    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    /// Updates the native window title.
    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// Physical inner size in pixels.
    #[must_use]
    pub fn inner_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// DPI scale factor.
    #[must_use]
    pub fn scale_factor(&self) -> f64 {
        self.window.scale_factor()
    }

    /// Resizes the software framebuffer to physical pixels.
    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if self.width == width && self.height == height {
            return;
        }
        let Some(nonzero_width) = NonZeroU32::new(width) else {
            return;
        };
        let Some(nonzero_height) = NonZeroU32::new(height) else {
            return;
        };
        if self.surface.resize(nonzero_width, nonzero_height).is_ok() {
            self.width = width;
            self.height = height;
        }
    }

    /// Paints the whole display list with the CPU reference rasterizer and
    /// presents it through the software framebuffer.
    ///
    /// # Errors
    /// Returns [`WindowError::Surface`] when canvas allocation or presentation
    /// fails.
    pub fn present_with_fonts(
        &mut self,
        display_list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
    ) -> Result<(), WindowError> {
        let scale = self.window.scale_factor() as f32;
        let mut canvas = Canvas::new(self.width, self.height, display_list.background)
            .map_err(|error| WindowError::Surface(format!("CPU fallback canvas error: {error}")))?;
        canvas
            .paint_scaled_with_fonts(display_list, images, fonts, scale)
            .map_err(|error| WindowError::Surface(format!("CPU fallback paint error: {error}")))?;
        let mut buffer = self.surface.buffer_mut().map_err(|error| {
            WindowError::Surface(format!("CPU fallback buffer mapping failed: {error}"))
        })?;
        if buffer.len() < (self.width as usize * self.height as usize) {
            return Err(WindowError::Surface(
                "CPU fallback framebuffer has wrong size".to_string(),
            ));
        }
        for (dst, pixel) in buffer
            .iter_mut()
            .zip(canvas.pixels().as_chunks::<4>().0.iter())
        {
            *dst = (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2]);
        }
        buffer.present().map_err(|error| {
            WindowError::Surface(format!("CPU fallback presentation failed: {error}"))
        })?;
        Ok(())
    }
}
