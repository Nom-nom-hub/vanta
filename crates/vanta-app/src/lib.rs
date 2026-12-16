//! winit application shell for the VANTA browser.
//!
//! This crate maps window events to the toolkit-independent browser session
//! and presents damaged frames through the renderer's wgpu surface presenter.
//! Redraws are requested only after damage or worker wakeups; the event loop
//! waits when idle and never runs a continuous frame loop.
#![forbid(unsafe_code)]

mod selfcheck;

pub use selfcheck::{gpu_selfcheck_frame, run_gpu_selfcheck};

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use vanta_browser::{BrowserConfig, BrowserSession, KeyModifiers};
use vanta_renderer::{CpuPresenter, SurfacePresenter, WindowConfig, WindowError};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::WindowId;

const INITIAL_WIDTH: u32 = 1024;
const INITIAL_HEIGHT: u32 = 768;

/// User event sent from the navigation worker to wake the event loop.
#[derive(Debug, Clone, Copy)]
pub enum UserEvent {
    /// Worker queued results or a state change needs polling.
    Wake,
}

/// Parsed command-line arguments.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cli {
    /// Optional URL to open on startup.
    pub url: Option<String>,
    /// Explicit SQLite profile path.
    pub profile_path: Option<PathBuf>,
    /// Do not restore session tabs on startup.
    pub no_restore: bool,
    /// Run the GPU text self-check and exit.
    pub gpu_selfcheck: bool,
    /// Print usage and exit.
    pub help: bool,
}

/// Default profile database path from environment variables.
#[must_use]
pub fn default_profile_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("VANTA_PROFILE_DIR") {
        return PathBuf::from(dir).join("profile.sqlite3");
    }
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(dir).join("vanta").join("profile.sqlite3");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("vanta")
            .join("profile.sqlite3");
    }
    PathBuf::from("vanta-profile.sqlite3")
}

/// Usage text.
#[must_use]
pub const fn usage() -> &'static str {
    "Usage: vanta [OPTIONS] [URL]\n\
     \n\
     Options:\n\
       --profile <PATH>   Use this SQLite profile file\n\
       --no-restore       Do not restore saved session tabs\n\
       --gpu-selfcheck    Render/read back a GPU test frame, compare with CPU,\n\
                          and write docs/screenshots/window-gpu.png\n\
       -h, --help         Show this help\n\
     \n\
     Environment:\n\
       VANTA_PROFILE_DIR  Directory for the default profile\n"
}

/// Parses command-line arguments (excluding argv[0]).
///
/// # Errors
/// Returns a message for unknown options or extra positional arguments.
pub fn parse_args<I, S>(args: I) -> Result<Cli, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut cli = Cli::default();
    let mut iter = args.into_iter();
    let mut positional_only = false;
    while let Some(arg) = iter.next() {
        let arg = arg.as_ref();
        if !positional_only && arg == "--" {
            positional_only = true;
            continue;
        }
        if !positional_only && (arg == "-h" || arg == "--help") {
            cli.help = true;
            continue;
        }
        if !positional_only && arg == "--no-restore" {
            cli.no_restore = true;
            continue;
        }
        if !positional_only && arg == "--gpu-selfcheck" {
            cli.gpu_selfcheck = true;
            continue;
        }
        if !positional_only && arg == "--profile" {
            let Some(value) = iter.next() else {
                return Err("--profile requires a path".to_string());
            };
            cli.profile_path = Some(PathBuf::from(value.as_ref()));
            continue;
        }
        if !positional_only && let Some(value) = arg.strip_prefix("--profile=") {
            if value.is_empty() {
                return Err("--profile requires a path".to_string());
            }
            cli.profile_path = Some(PathBuf::from(value));
            continue;
        }
        if !positional_only && arg.starts_with('-') {
            return Err(format!("unknown option '{arg}'"));
        }
        if cli.url.is_some() {
            return Err(format!("unexpected extra argument '{arg}'"));
        }
        cli.url = Some(arg.to_string());
    }
    Ok(cli)
}

/// Runs the browser CLI from `std::env::args().skip(1)`.
pub fn run_cli() -> ExitCode {
    let cli = match parse_args(std::env::args().skip(1)) {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("vanta: {error}\n\n{}", usage());
            return ExitCode::from(2);
        }
    };
    if cli.help {
        print!("{}", usage());
        return ExitCode::SUCCESS;
    }
    if cli.gpu_selfcheck {
        return match run_gpu_selfcheck() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("vanta: GPU self-check failed: {error}");
                ExitCode::FAILURE
            }
        };
    }
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vanta: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the browser window until the user closes it.
///
/// Requires a display server and a wgpu-compatible adapter. Errors are
/// returned; a window is never faked.
///
/// # Errors
/// Returns an error when the event loop, window, or GPU surface cannot start.
pub fn run(cli: Cli) -> Result<(), String> {
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|error| format!("cannot create window event loop: {error}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let profile_path = cli.profile_path.unwrap_or_else(default_profile_path);
    let config = BrowserConfig {
        width: INITIAL_WIDTH,
        height: INITIAL_HEIGHT,
        render_scale: 1.0,
        start_url: cli.url,
        profile_path: Some(profile_path),
        restore_session: !cli.no_restore,
    };
    let mut app = BrowserApp {
        session: BrowserSession::new(config),
        presenter: None,
        proxy,
        cursor: (-10_000.0, -10_000.0),
        modifiers: KeyModifiers::default(),
        last_title: String::new(),
        error: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|error| format!("window event loop failed: {error}"))?;
    if let Some(error) = app.error {
        return Err(error);
    }
    Ok(())
}

enum Presenter {
    Gpu(Box<SurfacePresenter>),
    Cpu(CpuPresenter),
}

impl Presenter {
    fn window_id(&self) -> WindowId {
        match self {
            Self::Gpu(presenter) => presenter.window_id(),
            Self::Cpu(presenter) => presenter.window_id(),
        }
    }

    fn request_redraw(&self) {
        match self {
            Self::Gpu(presenter) => presenter.request_redraw(),
            Self::Cpu(presenter) => presenter.request_redraw(),
        }
    }

    fn set_title(&self, title: &str) {
        match self {
            Self::Gpu(presenter) => presenter.set_title(title),
            Self::Cpu(presenter) => presenter.set_title(title),
        }
    }

    fn inner_size(&self) -> (u32, u32) {
        match self {
            Self::Gpu(presenter) => presenter.inner_size(),
            Self::Cpu(presenter) => presenter.inner_size(),
        }
    }

    fn scale_factor(&self) -> f64 {
        match self {
            Self::Gpu(presenter) => presenter.scale_factor(),
            Self::Cpu(presenter) => presenter.scale_factor(),
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        match self {
            Self::Gpu(presenter) => presenter.resize(width, height),
            Self::Cpu(presenter) => presenter.resize(width, height),
        }
    }

    fn present_with_fonts(
        &mut self,
        display_list: &vanta_renderer::DisplayList,
        images: &vanta_renderer::ImageStore,
        fonts: &vanta_renderer::FontStore,
    ) -> Result<(), WindowError> {
        match self {
            Self::Gpu(presenter) => presenter.present_with_fonts(display_list, images, fonts),
            Self::Cpu(presenter) => presenter.present_with_fonts(display_list, images, fonts),
        }
    }
}

struct BrowserApp {
    session: BrowserSession,
    presenter: Option<Presenter>,
    proxy: EventLoopProxy<UserEvent>,
    cursor: (f32, f32),
    modifiers: KeyModifiers,
    last_title: String,
    error: Option<String>,
}

impl BrowserApp {
    fn present(&self) -> Option<&Presenter> {
        self.presenter.as_ref()
    }

    fn request_redraw_if_needed(&self) {
        if self.session.needs_redraw()
            && let Some(presenter) = self.present()
        {
            presenter.request_redraw();
        }
    }

    fn update_title(&mut self) {
        let title = self.session.active_tab().display_title();
        let full = if title.is_empty() || title == "New Tab" {
            "VANTA".to_string()
        } else {
            format!("VANTA - {title}")
        };
        if full != self.last_title {
            if let Some(presenter) = self.present() {
                presenter.set_title(&full);
            }
            self.last_title = full;
        }
    }

    fn logical_cursor(&self, x: f64, y: f64) -> (f32, f32) {
        let scale = self
            .present()
            .map_or(1.0, Presenter::scale_factor)
            .max(f32::EPSILON as f64);
        ((x / scale) as f32, (y / scale) as f32)
    }

    fn resize_to_window(&mut self, presenter: &mut Presenter) {
        let (width, height) = presenter.inner_size();
        let scale = presenter.scale_factor().max(f64::EPSILON);
        let logical_width = ((f64::from(width) / scale).round() as u32).max(1);
        let logical_height = ((f64::from(height) / scale).round() as u32).max(1);
        self.session.resize(logical_width, logical_height);
    }

    fn handle_key(&mut self, event: winit::event::KeyEvent) -> bool {
        if event.state != ElementState::Pressed {
            return false;
        }
        let key = key_name(&event.logical_key);
        let repeat_allowed = key.as_deref().is_some_and(|name| {
            matches!(name, "Backspace" | "Delete" | "ArrowLeft" | "ArrowRight")
        });
        if event.repeat && !repeat_allowed {
            return false;
        }
        let mut changed = false;
        if let Some(key) = key {
            changed |= self.session.key_down(&key, self.modifiers);
        }
        if !event.repeat
            && !self.modifiers.control
            && !self.modifiers.alt
            && let Some(text) = event.text.as_deref()
            && !text.is_empty()
            && !text.chars().any(char::is_control)
        {
            changed |= self.session.text_input(text);
        }
        changed
    }
}

impl ApplicationHandler<UserEvent> for BrowserApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.presenter.is_some() || self.error.is_some() {
            return;
        }
        let config = WindowConfig {
            title: "VANTA".to_string(),
            width: INITIAL_WIDTH,
            height: INITIAL_HEIGHT,
        };
        let presenter = match SurfacePresenter::new(event_loop, &config) {
            Ok(presenter) => Presenter::Gpu(Box::new(presenter)),
            Err(error) if matches!(&error, WindowError::Gpu(_) | WindowError::Surface(_)) => {
                eprintln!(
                    "vanta: GPU window device unavailable ({error}); falling back to the CPU renderer for the whole window (chrome and page)"
                );
                match CpuPresenter::new(event_loop, &config) {
                    Ok(presenter) => Presenter::Cpu(presenter),
                    Err(fallback_error) => {
                        self.error = Some(window_error_message(&fallback_error));
                        event_loop.exit();
                        return;
                    }
                }
            }
            Err(error) => {
                self.error = Some(window_error_message(&error));
                event_loop.exit();
                return;
            }
        };
        let mut presenter = presenter;
        self.resize_to_window(&mut presenter);
        self.session.set_waker(Some(Arc::new({
            let proxy = self.proxy.clone();
            move || {
                let _ = proxy.send_event(UserEvent::Wake);
            }
        })));
        self.update_title();
        presenter.request_redraw();
        self.presenter = Some(presenter);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Wake => {
                let changed = self.session.poll();
                if changed {
                    self.update_title();
                    self.request_redraw_if_needed();
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(presenter_id) = self.present().map(Presenter::window_id) else {
            return;
        };
        if presenter_id != window_id {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }
                let scale = self
                    .present()
                    .map_or(1.0_f64, Presenter::scale_factor)
                    .max(f64::EPSILON);
                if let Some(presenter) = self.presenter.as_mut() {
                    presenter.resize(size.width, size.height);
                }
                let logical_width = ((f64::from(size.width) / scale).round() as u32).max(1);
                let logical_height = ((f64::from(size.height) / scale).round() as u32).max(1);
                self.session.resize(logical_width, logical_height);
                self.request_redraw_if_needed();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let logical = if let Some(presenter) = self.presenter.as_mut() {
                    let (width, height) = presenter.inner_size();
                    presenter.resize(width, height);
                    let scale = presenter.scale_factor().max(f64::EPSILON);
                    Some((
                        ((f64::from(width) / scale).round() as u32).max(1),
                        ((f64::from(height) / scale).round() as u32).max(1),
                    ))
                } else {
                    None
                };
                if let Some((width, height)) = logical {
                    self.session.resize(width, height);
                }
                self.request_redraw_if_needed();
            }
            WindowEvent::RedrawRequested => {
                let Some((list, images, fonts, _damage_count)) = self.session.take_present_frame()
                else {
                    return;
                };
                let Some(presenter) = self.presenter.as_mut() else {
                    return;
                };
                let result = presenter.present_with_fonts(list, images, fonts);
                if let Err(error) = result {
                    self.error = Some(window_error_message(&error));
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = self.logical_cursor(position.x, position.y);
                self.cursor = (x, y);
                let changed = self.session.mouse_move(x, y);
                if changed {
                    self.request_redraw_if_needed();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = (-10_000.0, -10_000.0);
                if self.session.mouse_move(-10_000.0, -10_000.0) {
                    self.request_redraw_if_needed();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button != MouseButton::Left {
                    return;
                }
                let (x, y) = self.cursor;
                let changed = match state {
                    ElementState::Pressed => self.session.mouse_down(x, y),
                    ElementState::Released => self.session.mouse_up(x, y),
                };
                if changed {
                    self.update_title();
                    self.request_redraw_if_needed();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = self.cursor;
                let scale = self
                    .present()
                    .map_or(1.0_f64, Presenter::scale_factor)
                    .max(f64::EPSILON);
                let delta_y = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => -lines * 40.0,
                    MouseScrollDelta::PixelDelta(position) => -(position.y / scale) as f32,
                };
                if self.session.wheel(x, y, delta_y) {
                    self.request_redraw_if_needed();
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                self.modifiers = KeyModifiers {
                    control: state.control_key(),
                    alt: state.alt_key(),
                    shift: state.shift_key(),
                    super_key: state.super_key(),
                };
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if self.handle_key(event) {
                    self.update_title();
                    self.request_redraw_if_needed();
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) if self.session.text_input(&text) => {
                self.request_redraw_if_needed();
            }
            _ => {}
        }
    }
}

fn key_name(key: &Key) -> Option<String> {
    match key {
        Key::Named(NamedKey::Enter) => Some("Enter".to_string()),
        Key::Named(NamedKey::Escape) => Some("Escape".to_string()),
        Key::Named(NamedKey::Backspace) => Some("Backspace".to_string()),
        Key::Named(NamedKey::Delete) => Some("Delete".to_string()),
        Key::Named(NamedKey::ArrowLeft) => Some("ArrowLeft".to_string()),
        Key::Named(NamedKey::ArrowRight) => Some("ArrowRight".to_string()),
        Key::Named(NamedKey::ArrowUp) => Some("ArrowUp".to_string()),
        Key::Named(NamedKey::ArrowDown) => Some("ArrowDown".to_string()),
        Key::Named(NamedKey::Home) => Some("Home".to_string()),
        Key::Named(NamedKey::End) => Some("End".to_string()),
        Key::Named(NamedKey::Tab) => Some("Tab".to_string()),
        Key::Named(NamedKey::Space) => Some(" ".to_string()),
        Key::Named(NamedKey::F5) => Some("F5".to_string()),
        Key::Character(value) => Some(value.to_string()),
        _ => None,
    }
}

fn window_error_message(error: &WindowError) -> String {
    match error {
        WindowError::EventLoop(message) => format!("window event loop error: {message}"),
        WindowError::Window(message) => format!("window creation failed: {message}"),
        WindowError::Gpu(error) => format!("GPU initialization failed: {error}"),
        WindowError::Surface(message) => format!("surface error: {message}"),
    }
}
