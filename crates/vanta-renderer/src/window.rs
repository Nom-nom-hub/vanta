//! winit window path that presents a display list through the wgpu surface.
//!
//! Redraw is event-driven: frames are only produced on resize/scale changes
//! and the initial map. No continuous render loop runs while idle.

use std::sync::Arc;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::display_list::DisplayList;
use crate::font::FontStore;
use crate::gpu::{GpuContext, GpuError, block_on};
use crate::image::ImageStore;

/// Window configuration for the viewer path.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    /// Window title.
    pub title: String,
    /// Initial logical width in CSS pixels.
    pub width: u32,
    /// Initial logical height in CSS pixels.
    pub height: u32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "VANTA".to_string(),
            width: 800,
            height: 600,
        }
    }
}

/// Window path error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowError {
    /// Event loop creation or run failed.
    EventLoop(String),
    /// Window creation failed.
    Window(String),
    /// GPU initialization or surface error.
    Gpu(GpuError),
    /// Surface/device setup failed.
    Surface(String),
}

impl std::fmt::Display for WindowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EventLoop(message) => write!(f, "window event loop error: {message}"),
            Self::Window(message) => write!(f, "window creation failed: {message}"),
            Self::Gpu(error) => write!(f, "{error}"),
            Self::Surface(message) => write!(f, "surface error: {message}"),
        }
    }
}

impl std::error::Error for WindowError {}

struct RunningWindow {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    context: GpuContext,
}

struct ViewerApp {
    display_list: DisplayList,
    images: ImageStore,
    fonts: FontStore,
    config: WindowConfig,
    window_state: Option<RunningWindow>,
    error: Option<WindowError>,
}

impl ApplicationHandler for ViewerApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window_state.is_some() || self.error.is_some() {
            return;
        }
        match create_window_state(event_loop, &self.config) {
            Ok(state) => {
                self.window_state = Some(state);
                if let Some(running) = &self.window_state {
                    running.window.request_redraw();
                }
            }
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(running) = self.window_state.as_mut() else {
            return;
        };
        if running.window.id() != window_id {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }
                running.config.width = size.width;
                running.config.height = size.height;
                running
                    .surface
                    .configure(&running.context.device, &running.config);
                running.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let inner = running.window.inner_size();
                if inner.width > 0 && inner.height > 0 {
                    running.config.width = inner.width;
                    running.config.height = inner.height;
                    running
                        .surface
                        .configure(&running.context.device, &running.config);
                }
                running.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) =
                    draw_frame(running, &self.display_list, &self.images, &self.fonts)
                {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }
}

fn create_window_state(
    event_loop: &ActiveEventLoop,
    config: &WindowConfig,
) -> Result<RunningWindow, WindowError> {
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
    // Prefer a non-sRGB format so sRGB byte colors from the display list map
    // directly to stored values; fall back to the first supported format.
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
        label: Some("vanta-window-device"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        trace: wgpu::Trace::Off,
        default_queue: wgpu::QueueDescriptor {
            label: Some("vanta-window-queue"),
        },
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
    }))
    .map_err(|error| WindowError::Gpu(GpuError::RequestDevice(error.to_string())))?;
    let context = GpuContext::from_device(device, queue, format).map_err(WindowError::Gpu)?;
    surface.configure(&context.device, &surface_config);
    Ok(RunningWindow {
        window,
        surface,
        config: surface_config,
        context,
    })
}

fn draw_frame(
    running: &RunningWindow,
    display_list: &DisplayList,
    images: &ImageStore,
    fonts: &FontStore,
) -> Result<(), WindowError> {
    let frame = match running.surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(texture)
        | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
        wgpu::CurrentSurfaceTexture::Outdated => {
            running
                .surface
                .configure(&running.context.device, &running.config);
            running.window.request_redraw();
            return Ok(());
        }
        wgpu::CurrentSurfaceTexture::Lost => {
            running
                .surface
                .configure(&running.context.device, &running.config);
            running.window.request_redraw();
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
        running
            .context
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vanta-window-encoder"),
            });
    let scale = running.window.scale_factor() as f32;
    running.context.encode(
        &mut encoder,
        &view,
        display_list,
        images,
        fonts,
        scale,
        running.config.width,
        running.config.height,
    );
    running.context.queue.submit(Some(encoder.finish()));
    running.context.queue.present(frame);
    Ok(())
}

/// Runs a blocking window event loop that presents `display_list`.
///
/// This must be called on the main thread on platforms with that
/// requirement. Redraws happen on expose, resize, and scale changes; no frame
/// is produced while idle.
pub fn run_window(
    display_list: DisplayList,
    images: ImageStore,
    config: WindowConfig,
) -> Result<(), WindowError> {
    run_window_with_fonts(display_list, images, FontStore::default(), config)
}

/// Runs a blocking window event loop with explicit font faces.
pub fn run_window_with_fonts(
    display_list: DisplayList,
    images: ImageStore,
    fonts: FontStore,
    config: WindowConfig,
) -> Result<(), WindowError> {
    let event_loop = EventLoop::new().map_err(|error| WindowError::EventLoop(error.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = ViewerApp {
        display_list,
        images,
        fonts,
        config,
        window_state: None,
        error: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|error| WindowError::EventLoop(error.to_string()))?;
    if let Some(error) = app.error {
        return Err(error);
    }
    Ok(())
}

pub(crate) fn is_srgb_format(format: wgpu::TextureFormat) -> bool {
    matches!(
        format,
        wgpu::TextureFormat::Rgba8UnormSrgb
            | wgpu::TextureFormat::Bgra8UnormSrgb
            | wgpu::TextureFormat::Bc1RgbaUnormSrgb
            | wgpu::TextureFormat::Bc2RgbaUnormSrgb
            | wgpu::TextureFormat::Bc3RgbaUnormSrgb
            | wgpu::TextureFormat::Bc7RgbaUnormSrgb
            | wgpu::TextureFormat::Etc2Rgb8UnormSrgb
            | wgpu::TextureFormat::Etc2Rgb8A1UnormSrgb
            | wgpu::TextureFormat::Etc2Rgba8UnormSrgb
    )
}
