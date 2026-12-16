//! Toolkit-independent VANTA browser session (Phase 8).
//!
//! A session owns tabs, first-party chrome state and geometry, navigation
//! worker polling, unified Rust+JavaScript event dispatch, SQLite persistence
//! for history and session tabs, and both headless CPU rendering and frame
//! composition for the winit presenter.
#![forbid(unsafe_code)]

mod chrome;
mod chrome_bars;
mod chrome_paint;
mod compose;
mod error;
mod navigation;
mod page;
pub mod theme;
mod web_storage;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use vanta_layout::Rect;
use vanta_layout::Size;
use vanta_loader::{
    FetchOutcome, LoadedPage, PageLoadOptions, PreparedDocument, ResourcePlan, WebStorageSetup,
    assemble_page_with_storage, plan_css_dependencies, prepare_document,
};
use vanta_network::{CookieContext, Url};
use vanta_renderer::{Canvas, DamageTracker, DisplayList, FontStore, ImageStore, PaintStats};
use vanta_security::cors::format_origin;
use vanta_storage::{HistoryEntry, ProfileDb, SessionSnapshot, SessionTab, StorageError};
use vanta_style::Color;

pub use chrome::{
    BRAND_RAIL_WIDTH, CONTROL_HEIGHT, ChromeHit, ChromeLayout, ErrorPageLayout, NEW_TAB_WIDTH,
    RETRY_HEIGHT, RETRY_WIDTH, STATUS_HEIGHT, TAB_STRIP_HEIGHT, TOOLBAR_HEIGHT, TOP_CHROME_HEIGHT,
};
pub use chrome_paint::{fit_text, measure_text};
pub use compose::{FrameInput, TabLabel, compose_frame};
pub use error::{BrowserError, LoadError};
pub use page::{FormNavigation, MouseUpResult, PageView};
use web_storage::SharedWebStorage;

use chrome::ChromeHit as Hit;
use compose::FrameInput as ComposeInput;
use navigation::{NavigationWorker, WorkerEvent};

/// Wake callback installed on the session for the UI event loop.
pub type BrowserWaker = Arc<dyn Fn() + Send + Sync>;

/// Window and profile configuration for a browser session.
#[derive(Debug, Clone)]
pub struct BrowserConfig {
    /// Window width in CSS pixels.
    pub width: u32,
    /// Window height in CSS pixels.
    pub height: u32,
    /// Headless canvas render scale (device pixels per CSS pixel).
    pub render_scale: f32,
    /// Optional URL to open on startup when no session is restored.
    pub start_url: Option<String>,
    /// SQLite profile path; `None` uses an in-memory profile.
    pub profile_path: Option<PathBuf>,
    /// Restore saved session tabs from the profile when available.
    pub restore_session: bool,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            width: 1024,
            height: 768,
            render_scale: 1.0,
            start_url: None,
            profile_path: None,
            restore_session: true,
        }
    }
}

/// Keyboard modifiers for host key events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    /// Control key held.
    pub control: bool,
    /// Alt/Option key held.
    pub alt: bool,
    /// Shift key held.
    pub shift: bool,
    /// Super/Windows/Command key held.
    pub super_key: bool,
}

/// Result of one headless render call.
#[derive(Debug, Clone)]
pub struct RenderReport {
    /// True when damage existed and pixels were painted.
    pub painted: bool,
    /// True when the full window was repainted instead of damaged regions.
    pub full: bool,
    /// Number of damage rectangles painted.
    pub damage_rects: usize,
    /// Rasterizer statistics for this paint.
    pub stats: PaintStats,
    /// Canvas width in pixels.
    pub width: u32,
    /// Canvas height in pixels.
    pub height: u32,
}

#[derive(Debug)]
struct AddressEdit {
    text: String,
    cursor: usize,
    select_all: bool,
}

impl AddressEdit {
    fn new(text: String) -> Self {
        let cursor = text.len();
        Self {
            text,
            cursor,
            select_all: true,
        }
    }

    fn insert(&mut self, input: &str) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
        }
        self.text.insert_str(self.cursor, input);
        self.cursor += input.len();
    }

    fn backspace(&mut self) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let previous = self.text[..self.cursor]
            .char_indices()
            .last()
            .map_or(0, |(index, _)| index);
        self.text.replace_range(previous..self.cursor, "");
        self.cursor = previous;
    }

    fn delete(&mut self) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
            return;
        }
        if self.cursor >= self.text.len() {
            return;
        }
        let next = self.text[self.cursor..]
            .char_indices()
            .nth(1)
            .map_or(self.text.len(), |(offset, _)| self.cursor + offset);
        self.text.replace_range(self.cursor..next, "");
    }

    fn move_left(&mut self) {
        self.select_all = false;
        if self.cursor > 0 {
            self.cursor = self.text[..self.cursor]
                .char_indices()
                .last()
                .map_or(0, |(index, _)| index);
        }
    }

    fn move_right(&mut self) {
        self.select_all = false;
        if self.cursor < self.text.len() {
            self.cursor = self.text[self.cursor..]
                .char_indices()
                .nth(1)
                .map_or(self.text.len(), |(offset, _)| self.cursor + offset);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabState {
    Blank,
    Restored,
    Loading(u64),
    Loaded,
    Error,
}

/// One browser tab.
pub struct Tab {
    id: u64,
    title: String,
    requested_url: Option<String>,
    current_url: Option<String>,
    history: Vec<String>,
    history_index: usize,
    state: TabState,
    error: Option<LoadError>,
    page: Option<PageView>,
}

impl Tab {
    fn blank(id: u64) -> Self {
        Self {
            id,
            title: String::new(),
            requested_url: None,
            current_url: None,
            history: Vec::new(),
            history_index: 0,
            state: TabState::Blank,
            error: None,
            page: None,
        }
    }

    fn restored(id: u64, url: Option<String>, title: String) -> Self {
        let history = url.iter().cloned().collect::<Vec<_>>();
        let state = if url.is_some() {
            TabState::Restored
        } else {
            TabState::Blank
        };
        Self {
            id,
            title,
            requested_url: url,
            current_url: None,
            history,
            history_index: 0,
            state,
            error: None,
            page: None,
        }
    }

    /// Stable session-local tab id.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Requested or final URL for this tab.
    #[must_use]
    pub fn url(&self) -> Option<&str> {
        self.requested_url
            .as_deref()
            .or(self.current_url.as_deref())
    }

    /// Final URL of the currently loaded document, if any.
    #[must_use]
    pub fn loaded_url(&self) -> Option<&str> {
        self.current_url.as_deref()
    }

    /// Page title (empty when unknown).
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Human-readable title for the tab strip.
    #[must_use]
    pub fn display_title(&self) -> &str {
        if !self.title.is_empty() {
            &self.title
        } else if let Some(url) = self.url() {
            url
        } else {
            "New Tab"
        }
    }

    /// True while a document navigation is in progress.
    #[must_use]
    pub const fn is_loading(&self) -> bool {
        matches!(self.state, TabState::Loading(_))
    }

    /// Error page shown by this tab, if any.
    #[must_use]
    pub fn error(&self) -> Option<&LoadError> {
        self.error.as_ref()
    }

    /// Current page view when a document is loaded.
    #[must_use]
    pub fn page(&self) -> Option<&PageView> {
        self.page.as_ref()
    }

    /// Per-tab URL history entries.
    #[must_use]
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Current index in per-tab history.
    #[must_use]
    pub const fn history_index(&self) -> usize {
        self.history_index
    }

    /// True when back navigation has an earlier entry.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.history_index > 0 && self.history_index < self.history.len()
    }

    /// True when forward navigation has a later entry.
    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }
}

struct PendingNavigation {
    tab_id: u64,
    url: String,
    prepared: Option<vanta_loader::PreparedDocument>,
    outcomes: Vec<FetchOutcome>,
}

/// One browser session with tabs, chrome state, worker, and profile.
pub struct BrowserSession {
    tabs: Vec<Tab>,
    active: usize,
    next_tab_id: u64,
    layout: ChromeLayout,
    render_scale: f32,
    edit: Option<AddressEdit>,
    hovered_chrome: Option<ChromeHit>,
    pressed_chrome: Option<ChromeHit>,
    page_mouse_down: bool,
    profile: Option<ProfileDb>,
    storage_error: Option<String>,
    worker: Option<NavigationWorker>,
    worker_error: Option<String>,
    waker: navigation::WakerSlot,
    pending: HashMap<u64, PendingNavigation>,
    next_job: u64,
    page_options: PageLoadOptions,
    images: ImageStore,
    fonts: FontStore,
    frame: DisplayList,
    frame_dirty: bool,
    damage: DamageTracker,
    canvas: Option<Canvas>,
    web_storage: SharedWebStorage,
}

impl BrowserSession {
    /// Creates a browser session, restoring session tabs when configured and
    /// starting the worker and initial load.
    #[must_use]
    pub fn new(config: BrowserConfig) -> Self {
        let width = config.width.max(1) as f32;
        let height = config.height.max(1) as f32;
        let mut storage_error = None;
        let mut profile = match &config.profile_path {
            Some(path) => match ProfileDb::open(path) {
                Ok(db) => Some(db),
                Err(error) => {
                    storage_error = Some(error.to_string());
                    None
                }
            },
            None => match ProfileDb::open_in_memory() {
                Ok(db) => Some(db),
                Err(error) => {
                    storage_error = Some(error.to_string());
                    None
                }
            },
        };
        let waker = navigation::WakerSlot::default();
        let (worker, worker_error) = match NavigationWorker::spawn(waker.clone()) {
            Ok(worker) => (Some(worker), None),
            Err(message) => (None, Some(message)),
        };
        let mut tabs = Vec::new();
        let mut active = 0usize;
        let mut next_tab_id = 1u64;
        if config.restore_session
            && let Some(db) = profile.as_ref()
        {
            match db.load_session() {
                Ok(snapshot) if !snapshot.tabs.is_empty() => {
                    for saved in snapshot.tabs {
                        tabs.push(Tab::restored(next_tab_id, saved.url, saved.title));
                        next_tab_id += 1;
                    }
                    let wanted = snapshot.active_position.unwrap_or(0);
                    active = wanted as usize;
                    if active >= tabs.len() {
                        active = 0;
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    storage_error = Some(format!("saved session rejected: {error}"));
                    profile = None;
                }
            }
        }
        if tabs.is_empty() {
            tabs.push(Tab::blank(next_tab_id));
            next_tab_id += 1;
        }
        let layout = ChromeLayout::new(width, height, tabs.len());
        let frame = DisplayList {
            viewport: Size::new(width, height),
            background: Color::rgba(32, 35, 40, 1.0),
            commands: Vec::new(),
            diagnostics: Vec::new(),
        };
        let mut session = Self {
            tabs,
            active,
            next_tab_id,
            layout,
            render_scale: config.render_scale,
            edit: None,
            hovered_chrome: None,
            pressed_chrome: None,
            page_mouse_down: false,
            profile,
            storage_error,
            worker,
            worker_error,
            waker,
            pending: HashMap::new(),
            next_job: 0,
            page_options: PageLoadOptions::default(),
            images: ImageStore::new(),
            fonts: FontStore::with_bundled_defaults(),
            frame,
            frame_dirty: true,
            damage: DamageTracker::new(),
            canvas: None,
            web_storage: SharedWebStorage::new(),
        };
        session.mark_full_damage();
        // Restored active tab loads eagerly; other restored tabs stay lazy.
        let restored_url = session.active_tab().requested_url.clone();
        if session.active_tab().state == TabState::Restored {
            if let Some(url_text) = restored_url {
                match Url::parse(&url_text) {
                    Ok(url) => {
                        session.start_navigation_for_active(url, false);
                    }
                    Err(error) => {
                        let url = session
                            .active_tab()
                            .requested_url
                            .clone()
                            .unwrap_or_default();
                        let load_error = LoadError::Network { url, error };
                        session.show_error_on_active(load_error);
                    }
                }
            }
        } else if let Some(start_url) = config.start_url {
            session.open_url(&start_url);
        } else {
            session.save_session();
        }
        session
    }

    /// Installs a wake callback invoked by the worker after queuing results.
    pub fn set_waker(&mut self, callback: Option<BrowserWaker>) {
        self.waker.set(callback);
    }

    /// All tabs in strip order.
    #[must_use]
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Number of open tabs.
    #[must_use]
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Active tab index in strip order.
    #[must_use]
    pub const fn active_tab_index(&self) -> usize {
        self.active
    }

    /// Active tab.
    #[must_use]
    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    /// Active tab's loaded page view, if any.
    #[must_use]
    pub fn active_page(&self) -> Option<&PageView> {
        self.active_tab().page.as_ref()
    }

    /// Mutable access to the active page view for host listeners or tests.
    ///
    /// Callers that mutate the DOM should dispatch input through the session
    /// or request a repaint so layout and damage stay consistent.
    pub fn active_page_mut(&mut self) -> Option<&mut PageView> {
        let active = self.active;
        self.tabs.get_mut(active).and_then(|tab| tab.page.as_mut())
    }

    /// Current chrome geometry.
    #[must_use]
    pub fn layout(&self) -> &ChromeLayout {
        &self.layout
    }

    /// Storage error notice when persistence is unavailable, if any.
    #[must_use]
    pub fn storage_error(&self) -> Option<&str> {
        self.storage_error.as_deref()
    }

    /// Text currently shown in the address bar.
    #[must_use]
    pub fn address_text(&self) -> String {
        if let Some(edit) = &self.edit {
            return edit.text.clone();
        }
        self.active_tab()
            .url()
            .map_or_else(String::new, str::to_string)
    }

    /// True while the active tab is loading.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.active_tab().is_loading()
    }

    /// True while any tab has an in-flight or active load.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        !self.pending.is_empty() || self.tabs.iter().any(Tab::is_loading)
    }

    /// Saved history rows from the profile.
    ///
    /// # Errors
    /// Returns a storage error when the query fails.
    pub fn stored_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, StorageError> {
        match &self.profile {
            Some(profile) => profile.recent_history(limit),
            None => Ok(Vec::new()),
        }
    }

    /// Headless canvas after [`Self::render_headless`].
    #[must_use]
    pub fn canvas(&self) -> Option<&Canvas> {
        self.canvas.as_ref()
    }

    /// Image store used by the active page renderer.
    #[must_use]
    pub fn images(&self) -> &ImageStore {
        self.tabs
            .get(self.active)
            .and_then(|tab| tab.page.as_ref())
            .map_or(&self.images, |page| &page.images)
    }

    /// Font store used by the active page renderer.
    #[must_use]
    pub fn fonts(&self) -> &FontStore {
        self.tabs
            .get(self.active)
            .and_then(|tab| tab.page.as_ref())
            .map_or(&self.fonts, |page| &page.fonts)
    }

    /// True when unsent damage requires a redraw.
    #[must_use]
    pub fn needs_redraw(&self) -> bool {
        !self.damage.is_empty()
    }

    /// Requests a full-window repaint on the next present or render call.
    ///
    /// The winit shell uses this for surface recovery; tests and benchmarks
    /// use it to exercise full repaint cost.
    pub fn request_full_repaint(&mut self) {
        self.mark_full_damage();
    }

    /// Recomputes and returns the current frame display list.
    pub fn display_list(&mut self) -> &DisplayList {
        self.prepare_frame();
        &self.frame
    }

    /// Prepares and consumes the current frame for GPU presentation.
    ///
    /// Returns `None` when no damage is pending.
    pub fn take_present_frame(&mut self) -> Option<(&DisplayList, &ImageStore, &FontStore, usize)> {
        if self.damage.is_empty() {
            return None;
        }
        self.prepare_frame();
        let region = self.damage.take();
        let count = region.rects().len();
        let (images, fonts) = self
            .tabs
            .get(self.active)
            .and_then(|tab| tab.page.as_ref())
            .map_or((&self.images, &self.fonts), |page| {
                (&page.images, &page.fonts)
            });
        Some((&self.frame, images, fonts, count))
    }

    fn prepare_frame(&mut self) {
        if !self.frame_dirty {
            return;
        }
        let title_strings: Vec<String> = self
            .tabs
            .iter()
            .map(|tab| tab.display_title().to_string())
            .collect();
        let labels: Vec<TabLabel<'_>> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, _tab)| TabLabel {
                title: title_strings.get(index).map_or("", String::as_str),
                active: index == self.active,
            })
            .collect();
        let active_tab = &self.tabs[self.active];
        let loading = active_tab.is_loading();
        let (status, status_error) = if let Some(error) = &self.storage_error {
            (format!("Profile storage disabled: {error}"), true)
        } else if loading {
            ("Loading...".to_string(), false)
        } else if let Some(error) = &active_tab.error {
            (format!("Load failed: {}", error.heading()), false)
        } else if let Some(page) = &active_tab.page
            && let Some(error) = &page.rebuild_error
        {
            (format!("Page render error: {error}"), true)
        } else if active_tab.url().is_some() {
            ("Ready".to_string(), false)
        } else {
            ("New Tab".to_string(), false)
        };
        let address = self.address_text();
        let page_ref = active_tab
            .page
            .as_ref()
            .map(|page| (&page.display_list, page.scroll_y));
        let error = active_tab.error.as_ref();
        let input = ComposeInput {
            layout: &self.layout,
            tabs: &labels,
            address: &address,
            address_editing: self.edit.is_some(),
            loading,
            page: page_ref,
            error,
            status: &status,
            status_error,
            hovered: self.hovered_chrome,
            pressed: self.pressed_chrome,
            can_back: active_tab.can_go_back(),
            can_forward: active_tab.can_go_forward(),
        };
        self.frame = compose_frame(&input);
        self.frame_dirty = false;
    }

    /// Paints pending damage into the headless CPU canvas.
    ///
    /// # Errors
    /// Returns [`BrowserError::InvalidScale`] for an invalid render scale or
    /// [`BrowserError::Canvas`] when allocation/painting fails.
    pub fn render_headless(&mut self) -> Result<RenderReport, BrowserError> {
        let scale = self.render_scale;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(BrowserError::InvalidScale);
        }
        self.prepare_frame();
        let pixel_width = (self.layout.width * scale).round().max(1.0) as u32;
        let pixel_height = (self.layout.height * scale).round().max(1.0) as u32;
        let needs_canvas = self
            .canvas
            .as_ref()
            .is_none_or(|canvas| canvas.width() != pixel_width || canvas.height() != pixel_height);
        if needs_canvas {
            let canvas = Canvas::new(pixel_width, pixel_height, self.frame.background)
                .map_err(|error| BrowserError::Canvas(error.to_string()))?;
            self.canvas = Some(canvas);
            self.damage.mark(self.full_rect());
        }
        if self.damage.is_empty() {
            return Ok(RenderReport {
                painted: false,
                full: false,
                damage_rects: 0,
                stats: PaintStats::default(),
                width: pixel_width,
                height: pixel_height,
            });
        }
        let region = self.damage.take();
        let viewport = Rect::new(0.0, 0.0, self.layout.width, self.layout.height);
        let full = region.rects().iter().any(|rect| {
            rect.x <= viewport.x
                && rect.y <= viewport.y
                && rect.right() >= viewport.right()
                && rect.bottom() >= viewport.bottom()
        });
        let stats = {
            let (images, fonts) = self
                .tabs
                .get(self.active)
                .and_then(|tab| tab.page.as_ref())
                .map_or((&self.images, &self.fonts), |page| {
                    (&page.images, &page.fonts)
                });
            let Some(canvas) = self.canvas.as_mut() else {
                return Err(BrowserError::Canvas("canvas missing".to_string()));
            };
            if full {
                canvas
                    .paint_scaled_with_fonts(&self.frame, images, fonts, scale)
                    .map_err(|error| BrowserError::Canvas(error.to_string()))?
            } else {
                canvas
                    .paint_dirty_scaled_with_fonts(
                        &self.frame,
                        images,
                        fonts,
                        region.rects(),
                        scale,
                    )
                    .map_err(|error| BrowserError::Canvas(error.to_string()))?
            }
        };
        Ok(RenderReport {
            painted: true,
            full,
            damage_rects: region.rects().len(),
            stats,
            width: pixel_width,
            height: pixel_height,
        })
    }

    /// Polls worker events and processes completions. Returns true when any
    /// state or damage changed.
    pub fn poll(&mut self) -> bool {
        let events = self
            .worker
            .as_ref()
            .map(NavigationWorker::drain)
            .unwrap_or_default();
        let mut changed = false;
        for event in events {
            changed |= self.handle_worker_event(event);
        }
        self.flush_web_storage();
        changed
    }

    /// Polls until no navigation is pending or `timeout` elapses.
    ///
    /// Returns true when the session became idle.
    pub fn wait_until_idle(&mut self, timeout: Duration) -> bool {
        let start = Instant::now();
        loop {
            self.poll();
            if !self.is_busy() {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn handle_worker_event(&mut self, event: WorkerEvent) -> bool {
        match event {
            WorkerEvent::DocumentFetched { job_id, result } => {
                let Some(pending) = self.pending.get(&job_id) else {
                    return false;
                };
                let tab_id = pending.tab_id;
                let requested_url = pending.url.clone();
                if !self.tab_has_loading_job(tab_id, job_id) {
                    self.pending.remove(&job_id);
                    return false;
                }
                match *result {
                    Err(error) => {
                        self.pending.remove(&job_id);
                        self.set_tab_error(
                            tab_id,
                            LoadError::Network {
                                url: requested_url,
                                error,
                            },
                        );
                        true
                    }
                    Ok(fetched) => {
                        if fetched.status >= 400 {
                            let url = fetched.final_url.as_string();
                            let status = fetched.status;
                            self.pending.remove(&job_id);
                            self.set_tab_error(tab_id, LoadError::HttpStatus { url, status });
                            return true;
                        }
                        let prepared = prepare_document(fetched, &self.page_options);
                        if prepared.plan.fetches.is_empty() {
                            self.pending.remove(&job_id);
                            let loaded = self.assemble_with_storage(prepared, Vec::new());
                            self.install_loaded(tab_id, loaded);
                            return true;
                        }
                        let plan = prepared.plan.clone();
                        if let Some(pending) = self.pending.get_mut(&job_id) {
                            pending.prepared = Some(prepared);
                        }
                        let sent = self
                            .worker
                            .as_ref()
                            .is_some_and(|worker| worker.fetch_resources(job_id, plan).is_ok());
                        if sent {
                            self.mark_chrome_damage();
                            true
                        } else {
                            self.pending.remove(&job_id);
                            self.set_tab_error(
                                tab_id,
                                LoadError::Internal {
                                    message: "navigation worker stopped before resource fetch"
                                        .to_string(),
                                },
                            );
                            true
                        }
                    }
                }
            }
            WorkerEvent::ResourcesFetched { job_id, outcomes } => {
                let Some(mut pending) = self.pending.remove(&job_id) else {
                    return false;
                };
                if !self.tab_has_loading_job(pending.tab_id, job_id) {
                    return false;
                }
                let Some(mut prepared) = pending.prepared.take() else {
                    self.set_tab_error(
                        pending.tab_id,
                        LoadError::Internal {
                            message: "resource outcomes arrived without a prepared document"
                                .to_string(),
                        },
                    );
                    return true;
                };
                pending.outcomes.extend(outcomes);
                plan_css_dependencies(&mut prepared, &pending.outcomes, &self.page_options);
                if prepared.plan.fetches.len() > pending.outcomes.len() {
                    let subplan = ResourcePlan {
                        fetches: prepared.plan.fetches[pending.outcomes.len()..].to_vec(),
                        document_url: prepared.plan.document_url.clone(),
                        ..ResourcePlan::default()
                    };
                    pending.prepared = Some(prepared);
                    let sent = self
                        .worker
                        .as_ref()
                        .is_some_and(|worker| worker.fetch_resources(job_id, subplan).is_ok());
                    if sent {
                        self.pending.insert(job_id, pending);
                        return true;
                    }
                    self.set_tab_error(
                        pending.tab_id,
                        LoadError::Internal {
                            message: "navigation worker stopped before asset fetch".to_string(),
                        },
                    );
                    return true;
                }
                let loaded = self.assemble_with_storage(prepared, pending.outcomes);
                self.install_loaded(pending.tab_id, loaded);
                true
            }
        }
    }

    fn assemble_with_storage(
        &mut self,
        prepared: PreparedDocument,
        outcomes: Vec<FetchOutcome>,
    ) -> LoadedPage {
        let origin = format_origin(&prepared.final_url.origin());
        self.flush_web_storage();
        if let Some(profile) = &self.profile {
            let result = self.web_storage.load_origin(profile, &origin);
            if let Err(error) = result {
                self.storage_error = Some(error.to_string());
            }
        }
        let setup = WebStorageSetup {
            origin,
            host: self.web_storage.host(),
        };
        let loaded = assemble_page_with_storage(
            prepared,
            outcomes,
            self.page_options.execute_scripts,
            Some(setup),
        );
        self.flush_web_storage();
        loaded
    }

    fn flush_web_storage(&mut self) {
        if let Some(profile) = &mut self.profile {
            let storage = &self.web_storage;
            if let Err(error) = storage.flush(profile) {
                self.storage_error = Some(error.to_string());
            }
        }
    }

    fn tab_has_loading_job(&self, tab_id: u64, job_id: u64) -> bool {
        self.tabs
            .iter()
            .any(|tab| tab.id == tab_id && tab.state == TabState::Loading(job_id))
    }

    fn install_loaded(&mut self, tab_id: u64, loaded: LoadedPage) {
        let content = self.layout.content;
        let content_size = Size::new(content.width, content.height);
        let final_url = loaded.final_url.as_string();
        let title = loaded.document.title().trim().to_string();
        let page_view = PageView::new(loaded, content_size);
        let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return;
        };
        {
            let tab = &mut self.tabs[index];
            tab.page = Some(page_view);
            tab.error = None;
            tab.state = TabState::Loaded;
            tab.current_url = Some(final_url.clone());
            tab.requested_url = Some(final_url.clone());
            tab.title = title.clone();
            if tab.history_index < tab.history.len() {
                tab.history[tab.history_index] = final_url.clone();
            } else if tab.history.is_empty() {
                tab.history.push(final_url.clone());
                tab.history_index = 0;
            }
        }
        if let Some(profile) = self.profile.as_mut() {
            let visited_at_ms = i64::try_from(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|duration| duration.as_millis())
                    .unwrap_or(0),
            )
            .unwrap_or(i64::MAX);
            if let Err(error) = profile.add_history(&final_url, &title, visited_at_ms) {
                self.storage_error = Some(format!("could not save history: {error}"));
            }
        }
        self.save_session();
        self.mark_full_damage();
    }

    fn set_tab_error(&mut self, tab_id: u64, error: LoadError) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return;
        };
        {
            let tab = &mut self.tabs[index];
            tab.state = TabState::Error;
            tab.error = Some(error.clone());
            tab.page = None;
            tab.title = error.heading().to_string();
            if let Some(url) = error.url() {
                tab.requested_url = Some(url.to_string());
                tab.current_url = None;
                if tab.history_index < tab.history.len() {
                    tab.history[tab.history_index] = url.to_string();
                }
            }
        }
        self.pending.retain(|_, pending| pending.tab_id != tab_id);
        self.save_session();
        self.mark_full_damage();
    }

    fn save_session(&mut self) {
        let Some(profile) = self.profile.as_mut() else {
            return;
        };
        let snapshot = SessionSnapshot {
            tabs: self
                .tabs
                .iter()
                .enumerate()
                .map(|(position, tab)| SessionTab {
                    position: position as u32,
                    url: tab.url().map(str::to_string),
                    title: tab.title.clone(),
                })
                .collect(),
            active_position: if self.tabs.is_empty() {
                None
            } else {
                Some(self.active as u32)
            },
        };
        if let Err(error) = profile.save_session(&snapshot) {
            self.storage_error = Some(format!("could not save session: {error}"));
        }
    }

    fn full_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.layout.width, self.layout.height)
    }

    fn mark_full_damage(&mut self) {
        self.damage.mark(self.full_rect());
        self.frame_dirty = true;
    }

    fn mark_page_damage(&mut self) {
        let content = self.layout.content;
        self.damage.mark(Rect::new(
            content.x,
            content.y,
            content.width,
            content.height,
        ));
        self.frame_dirty = true;
    }

    fn mark_address_damage(&mut self) {
        let address = self.layout.address;
        self.damage.mark(Rect::new(
            (address.x - 2.0).max(0.0),
            (address.y - 2.0).max(0.0),
            address.width + 4.0,
            address.height + 4.0,
        ));
        self.frame_dirty = true;
    }

    fn mark_chrome_damage(&mut self) {
        self.damage.mark(Rect::new(
            0.0,
            0.0,
            self.layout.width,
            TOP_CHROME_HEIGHT + 2.0,
        ));
        self.damage.mark(Rect::new(
            0.0,
            self.layout.height - STATUS_HEIGHT,
            self.layout.width,
            STATUS_HEIGHT,
        ));
        self.frame_dirty = true;
    }

    /// Resizes the window viewport in CSS pixels.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let width_f = width as f32;
        let height_f = height as f32;
        if (self.layout.width - width_f).abs() < f32::EPSILON
            && (self.layout.height - height_f).abs() < f32::EPSILON
        {
            return;
        }
        self.layout = ChromeLayout::new(width_f, height_f, self.tabs.len());
        let content = self.layout.content;
        let viewport = Size::new(content.width, content.height);
        for tab in &mut self.tabs {
            if let Some(page) = tab.page.as_mut() {
                page.set_viewport(viewport);
            }
        }
        self.canvas = None;
        self.mark_full_damage();
    }

    fn new_tab(&mut self) -> usize {
        let tab = Tab::blank(self.next_tab_id);
        self.next_tab_id += 1;
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.layout = ChromeLayout::new(self.layout.width, self.layout.height, self.tabs.len());
        self.edit = None;
        self.save_session();
        self.mark_full_damage();
        self.active
    }

    /// Opens a blank new tab and selects it.
    pub fn open_new_tab(&mut self) -> usize {
        self.new_tab()
    }

    /// Selects a tab by index, lazily loading restored tabs on first select.
    pub fn select_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if index == self.active && self.tabs[index].state != TabState::Restored {
            return;
        }
        self.active = index;
        self.edit = None;
        self.page_mouse_down = false;
        let restored_url = self.tabs[index].requested_url.clone();
        let is_restored = self.tabs[index].state == TabState::Restored;
        self.mark_full_damage();
        if is_restored && let Some(url_text) = restored_url {
            match Url::parse(&url_text) {
                Ok(url) => {
                    self.start_navigation(index, url, false);
                }
                Err(error) => {
                    let tab_id = self.tabs[index].id;
                    self.set_tab_error(
                        tab_id,
                        LoadError::Network {
                            url: url_text,
                            error,
                        },
                    );
                }
            }
        }
        self.save_session();
    }

    /// Closes a tab by index. Closing the last tab leaves a blank tab.
    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            let tab = Tab::blank(self.next_tab_id);
            self.next_tab_id += 1;
            self.tabs.push(tab);
            self.active = 0;
        } else if self.active > index {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        self.layout = ChromeLayout::new(self.layout.width, self.layout.height, self.tabs.len());
        self.edit = None;
        self.hovered_chrome = None;
        self.page_mouse_down = false;
        self.save_session();
        self.mark_full_damage();
    }

    /// Opens an address in the active tab.
    ///
    /// Invalid addresses show a trusted error page and return `false`.
    pub fn open_url(&mut self, input: &str) -> bool {
        match normalize_address(input) {
            Ok(url) => {
                self.edit = None;
                self.start_navigation(self.active, url, true);
                true
            }
            Err(error) => {
                self.edit = None;
                self.show_error_on_active(error);
                false
            }
        }
    }

    /// Opens an address in a new tab and selects it.
    pub fn open_url_in_new_tab(&mut self, input: &str) -> bool {
        self.new_tab();
        self.open_url(input)
    }

    fn start_navigation_for_active(&mut self, url: Url, record_history: bool) {
        let index = self.active;
        self.start_navigation(index, url, record_history);
    }

    fn start_navigation(&mut self, index: usize, url: Url, record_history: bool) {
        self.start_navigation_with_context(index, url, record_history, None);
    }

    fn start_navigation_with_context(
        &mut self,
        index: usize,
        url: Url,
        record_history: bool,
        context: Option<CookieContext>,
    ) {
        self.start_navigation_request_with_context(index, url, None, record_history, context);
    }

    fn start_navigation_request_with_context(
        &mut self,
        index: usize,
        url: Url,
        post_body: Option<Vec<u8>>,
        record_history: bool,
        context: Option<CookieContext>,
    ) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        let tab_id = tab.id;
        let url_string = url.as_string();
        if record_history {
            let keep = (tab.history_index + 1).min(tab.history.len());
            tab.history.truncate(keep);
            tab.history.push(url_string.clone());
            tab.history_index = tab.history.len().saturating_sub(1);
        } else if tab.history.is_empty() {
            tab.history.push(url_string.clone());
            tab.history_index = 0;
        }
        tab.requested_url = Some(url_string.clone());
        tab.current_url = None;
        tab.error = None;
        self.next_job += 1;
        let job_id = self.next_job;
        tab.state = TabState::Loading(job_id);
        self.pending.insert(
            job_id,
            PendingNavigation {
                tab_id,
                url: url_string,
                prepared: None,
                outcomes: Vec::new(),
            },
        );
        let send_result = match &self.worker {
            Some(worker) => worker
                .fetch_document(job_id, url, context.unwrap_or_default(), post_body)
                .map_err(|message| LoadError::Internal { message }),
            None => Err(LoadError::Internal {
                message: self
                    .worker_error
                    .clone()
                    .unwrap_or_else(|| "navigation worker unavailable".to_string()),
            }),
        };
        if let Err(error) = send_result {
            self.pending.remove(&job_id);
            self.set_tab_error(tab_id, error);
            return;
        }
        self.save_session();
        self.mark_full_damage();
    }

    /// Navigates back in the active tab's history.
    pub fn back(&mut self) -> bool {
        let index = self.active;
        let Some(tab) = self.tabs.get(index) else {
            return false;
        };
        if tab.history_index == 0 || tab.history_index >= tab.history.len() {
            return false;
        }
        let new_index = tab.history_index - 1;
        let url_text = tab.history[new_index].clone();
        self.tabs[index].history_index = new_index;
        if let Ok(url) = Url::parse(&url_text) {
            self.start_navigation(index, url, false);
            true
        } else {
            let tab_id = self.tabs[index].id;
            self.set_tab_error(
                tab_id,
                LoadError::InvalidUrl {
                    input: url_text,
                    message: "history entry is not a valid URL".to_string(),
                },
            );
            true
        }
    }

    /// Navigates forward in the active tab's history.
    pub fn forward(&mut self) -> bool {
        let index = self.active;
        let Some(tab) = self.tabs.get(index) else {
            return false;
        };
        if tab.history_index + 1 >= tab.history.len() {
            return false;
        }
        let new_index = tab.history_index + 1;
        let url_text = tab.history[new_index].clone();
        self.tabs[index].history_index = new_index;
        if let Ok(url) = Url::parse(&url_text) {
            self.start_navigation(index, url, false);
            true
        } else {
            let tab_id = self.tabs[index].id;
            self.set_tab_error(
                tab_id,
                LoadError::InvalidUrl {
                    input: url_text,
                    message: "history entry is not a valid URL".to_string(),
                },
            );
            true
        }
    }

    /// Reloads the active tab without adding a history entry.
    pub fn reload(&mut self) -> bool {
        let index = self.active;
        let Some(tab) = self.tabs.get(index) else {
            return false;
        };
        if tab.is_loading() {
            return false;
        }
        let url_text = tab
            .error
            .as_ref()
            .and_then(|error| error.url())
            .map(str::to_string)
            .or_else(|| tab.requested_url.clone());
        let Some(url_text) = url_text else {
            return false;
        };
        match Url::parse(&url_text) {
            Ok(url) => {
                self.start_navigation(index, url, false);
                true
            }
            Err(error) => {
                let tab_id = self.tabs[index].id;
                self.set_tab_error(
                    tab_id,
                    LoadError::Network {
                        url: url_text,
                        error,
                    },
                );
                true
            }
        }
    }

    fn show_error_on_active(&mut self, error: LoadError) {
        let tab_id = self.active_tab().id;
        self.set_tab_error(tab_id, error);
    }

    /// Focuses the address bar for editing with its current text selected.
    pub fn focus_address(&mut self) {
        let text = self.address_text();
        self.edit = Some(AddressEdit::new(text));
        self.mark_address_damage();
    }

    fn commit_address(&mut self) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        let input = edit.text.trim().to_string();
        if input.is_empty() {
            self.mark_address_damage();
            return;
        }
        match normalize_address(&input) {
            Ok(url) => {
                let index = self.active;
                self.start_navigation(index, url, true);
            }
            Err(error) => {
                self.show_error_on_active(error);
            }
        }
    }

    fn cancel_address(&mut self) {
        if self.edit.take().is_some() {
            self.mark_address_damage();
        }
    }

    /// Handles a key press from the window. Returns true when state changed.
    pub fn key_down(&mut self, key: &str, modifiers: KeyModifiers) -> bool {
        if self.edit.is_some() {
            return self.user_key_in_address(key, modifiers);
        }
        if modifiers.control && key.eq_ignore_ascii_case("l") {
            self.focus_address();
            return true;
        }
        if modifiers.control && key.eq_ignore_ascii_case("t") {
            self.new_tab();
            return true;
        }
        if modifiers.control && key.eq_ignore_ascii_case("w") {
            let index = self.active;
            self.close_tab(index);
            return true;
        }
        if (modifiers.control && key.eq_ignore_ascii_case("r")) || key.eq_ignore_ascii_case("f5") {
            return self.reload();
        }
        if modifiers.alt && key == "ArrowLeft" {
            return self.back();
        }
        if modifiers.alt && key == "ArrowRight" {
            return self.forward();
        }
        if modifiers.control && key == "Tab" {
            let next = (self.active + 1) % self.tabs.len();
            self.select_tab(next);
            return true;
        }
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return false;
        };
        let Some(page) = tab.page.as_mut() else {
            return false;
        };
        let changed = page.key_down_event(
            key,
            modifiers.alt,
            modifiers.control,
            modifiers.shift,
            modifiers.super_key,
        );
        let pending = page.take_pending_request();
        if changed {
            self.mark_page_damage();
        }
        if let Some(navigation) = pending {
            let context = self.tabs[active]
                .current_url
                .as_deref()
                .and_then(|url| Url::parse(url).ok())
                .map(|document| CookieContext::top_level_from(&document, true));
            self.start_navigation_request_with_context(
                active,
                navigation.url,
                navigation.body,
                true,
                context,
            );
        }
        changed
    }

    fn user_key_in_address(&mut self, key: &str, modifiers: KeyModifiers) -> bool {
        if modifiers.control && key.eq_ignore_ascii_case("a") {
            if let Some(edit) = self.edit.as_mut() {
                edit.select_all = true;
            }
            return false;
        }
        if modifiers.control || modifiers.alt {
            return false;
        }
        match key {
            "Enter" => {
                self.commit_address();
                true
            }
            "Escape" => {
                self.cancel_address();
                true
            }
            "Backspace" => {
                if let Some(edit) = self.edit.as_mut() {
                    edit.backspace();
                }
                self.mark_address_damage();
                true
            }
            "Delete" => {
                if let Some(edit) = self.edit.as_mut() {
                    edit.delete();
                }
                self.mark_address_damage();
                true
            }
            "ArrowLeft" => {
                if let Some(edit) = self.edit.as_mut() {
                    edit.move_left();
                }
                self.mark_address_damage();
                true
            }
            "ArrowRight" => {
                if let Some(edit) = self.edit.as_mut() {
                    edit.move_right();
                }
                self.mark_address_damage();
                true
            }
            "Home" => {
                if let Some(edit) = self.edit.as_mut() {
                    edit.cursor = 0;
                    edit.select_all = false;
                }
                self.mark_address_damage();
                true
            }
            "End" => {
                if let Some(edit) = self.edit.as_mut() {
                    edit.cursor = edit.text.len();
                    edit.select_all = false;
                }
                self.mark_address_damage();
                true
            }
            _ => false,
        }
    }

    /// Handles committed text input from the window. Returns true when state
    /// changed.
    pub fn text_input(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        if let Some(edit) = self.edit.as_mut() {
            edit.insert(text);
            self.mark_address_damage();
            return true;
        }
        let active = self.active;
        let Some(tab) = self.tabs.get_mut(active) else {
            return false;
        };
        let Some(page) = tab.page.as_mut() else {
            return false;
        };
        let changed = page.text_input(text);
        if changed {
            self.mark_page_damage();
        }
        changed
    }

    fn frame_hit_test(&self, x: f32, y: f32) -> ChromeHit {
        let error_page = self
            .tabs
            .get(self.active)
            .is_some_and(|tab| tab.error.is_some());
        self.layout.hit_test_frame(x, y, error_page)
    }

    /// Handles pointer movement in window CSS pixels.
    pub fn mouse_move(&mut self, x: f32, y: f32) -> bool {
        let hit = self.frame_hit_test(x, y);
        let new_hover = match hit {
            Hit::Page | Hit::None => None,
            other => Some(other),
        };
        let chrome_changed = if self.hovered_chrome != new_hover {
            self.hovered_chrome = new_hover;
            self.mark_chrome_damage();
            true
        } else {
            false
        };
        let content = self.layout.content;
        let active = self.active;
        let Some(page) = self.tabs.get_mut(active).and_then(|tab| tab.page.as_mut()) else {
            return chrome_changed;
        };
        if matches!(hit, Hit::Page) {
            page.mouse_move(x - content.x, y - content.y);
            self.mark_page_damage();
            true
        } else if page.hovered.is_some() {
            page.hovered = None;
            page.rebuild();
            self.mark_page_damage();
            true
        } else {
            chrome_changed
        }
    }

    /// Handles a primary mouse press in window CSS pixels.
    pub fn mouse_down(&mut self, x: f32, y: f32) -> bool {
        let hit = self.frame_hit_test(x, y);
        self.page_mouse_down = false;
        if hit == Hit::Page {
            let content = self.layout.content;
            let active = self.active;
            let changed = {
                let Some(page) = self.tabs.get_mut(active).and_then(|tab| tab.page.as_mut()) else {
                    return false;
                };
                page.mouse_down(x - content.x, y - content.y)
            };
            self.page_mouse_down = true;
            self.mark_page_damage();
            return changed;
        }
        if hit == Hit::None {
            return false;
        }
        self.pressed_chrome = Some(hit);
        self.mark_chrome_damage();
        let active = self.active;
        if let Some(page) = self.tabs.get_mut(active).and_then(|tab| tab.page.as_mut()) {
            page.cancel_pointer();
        }
        true
    }

    /// Handles a primary mouse release in window CSS pixels.
    pub fn mouse_up(&mut self, x: f32, y: f32) -> bool {
        if let Some(pressed) = self.pressed_chrome.take() {
            self.mark_chrome_damage();
            let hit = self.frame_hit_test(x, y);
            if hit == pressed {
                return self.perform_chrome_action(hit);
            }
            return true;
        }
        if !self.page_mouse_down {
            return false;
        }
        self.page_mouse_down = false;
        let content = self.layout.content;
        let active = self.active;
        let result = {
            let Some(page) = self.tabs.get_mut(active).and_then(|tab| tab.page.as_mut()) else {
                return false;
            };
            page.mouse_up(x - content.x, y - content.y)
        };
        let mut changed = result.changed;
        self.flush_web_storage();
        self.mark_page_damage();
        if let Some(navigation) = result.form_navigation {
            let context = self.tabs[active]
                .current_url
                .as_deref()
                .and_then(|url| Url::parse(url).ok())
                .map(|document| CookieContext::top_level_from(&document, true));
            self.start_navigation_request_with_context(
                active,
                navigation.url,
                navigation.body,
                true,
                context,
            );
            changed = true;
        } else if let Some(link) = result.link {
            let context = self.tabs[active]
                .current_url
                .as_deref()
                .and_then(|url| Url::parse(url).ok())
                .map(|document| CookieContext::top_level_from(&document, true));
            self.start_navigation_with_context(active, link, true, context);
            changed = true;
        }
        changed
    }

    /// Convenience click: move, press, release at window CSS coordinates.
    pub fn click(&mut self, x: f32, y: f32) -> bool {
        let moved = self.mouse_move(x, y);
        let down = self.mouse_down(x, y);
        let up = self.mouse_up(x, y);
        moved || down || up
    }

    /// Handles a wheel event at window CSS coordinates.
    pub fn wheel(&mut self, x: f32, y: f32, delta_y: f32) -> bool {
        if !matches!(self.layout.hit_test(x, y), Hit::Page) {
            return false;
        }
        let content = self.layout.content;
        let active = self.active;
        let changed = {
            let Some(page) = self.tabs.get_mut(active).and_then(|tab| tab.page.as_mut()) else {
                return false;
            };
            page.wheel(x - content.x, y - content.y, delta_y)
        };
        if changed {
            self.mark_page_damage();
        }
        changed
    }

    fn perform_chrome_action(&mut self, hit: ChromeHit) -> bool {
        match hit {
            ChromeHit::Tab(index) => {
                self.select_tab(index);
                true
            }
            ChromeHit::CloseTab(index) => {
                self.close_tab(index);
                true
            }
            ChromeHit::NewTab => {
                self.new_tab();
                true
            }
            ChromeHit::Back => {
                self.back();
                true
            }
            ChromeHit::Forward => {
                self.forward();
                true
            }
            ChromeHit::Reload => {
                self.reload();
                true
            }
            ChromeHit::AddressBar => {
                self.focus_address();
                true
            }
            ChromeHit::Retry => self.reload(),
            ChromeHit::Page | ChromeHit::None => false,
        }
    }
}

/// Normalizes address-bar text into a URL.
///
/// # Errors
/// Returns [`LoadError::InvalidUrl`] when text is not a usable address.
pub fn normalize_address(input: &str) -> Result<Url, LoadError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(LoadError::InvalidUrl {
            input: input.to_string(),
            message: "address is empty".to_string(),
        });
    }
    if trimmed.contains("://") {
        return Url::parse(trimmed).map_err(|error| LoadError::InvalidUrl {
            input: input.to_string(),
            message: error.to_string(),
        });
    }
    let lower = trimmed.to_ascii_lowercase();
    let scheme_like = ["http:", "https:", "file:", "javascript:", "data:", "about:"]
        .iter()
        .any(|prefix| lower.starts_with(prefix));
    if scheme_like || trimmed.chars().any(char::is_whitespace) {
        return Url::parse(trimmed).map_err(|error| LoadError::InvalidUrl {
            input: input.to_string(),
            message: error.to_string(),
        });
    }
    let candidate = format!("http://{trimmed}");
    Url::parse(&candidate).map_err(|error| LoadError::InvalidUrl {
        input: input.to_string(),
        message: error.to_string(),
    })
}
