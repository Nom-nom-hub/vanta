//! First-party chrome geometry and hit testing.
//!
//! The layout is toolkit-independent: dimensions are CSS pixels relative to
//! the top-left of the window. Drawing lives in `compose.rs`; all spacing,
//! radii, and sizes come from `theme.rs`.

use vanta_layout::Rect;

use crate::theme::{SPACE_1, SPACE_2, SPACE_4, SPACE_5, SPACE_8, SPACE_10};

/// Width of the wordmark rail in CSS pixels.
pub const BRAND_RAIL_WIDTH: f32 = 104.0;
/// Height of the tab strip in CSS pixels.
pub const TAB_STRIP_HEIGHT: f32 = 32.0;
/// Height of the toolbar in CSS pixels.
pub const TOOLBAR_HEIGHT: f32 = 40.0;
/// Combined top chrome height in CSS pixels.
pub const TOP_CHROME_HEIGHT: f32 = TAB_STRIP_HEIGHT + TOOLBAR_HEIGHT;
/// Height of the bottom status strip in CSS pixels.
pub const STATUS_HEIGHT: f32 = 24.0;
/// Width of the new-tab button in CSS pixels.
pub const NEW_TAB_WIDTH: f32 = 28.0;
/// Height of transport and address controls in CSS pixels.
pub const CONTROL_HEIGHT: f32 = 32.0;
/// Width of a transport button in CSS pixels.
pub const TRANSPORT_WIDTH: f32 = 32.0;
/// Maximum tab width in CSS pixels.
pub const MAX_TAB_WIDTH: f32 = 200.0;
/// Minimum tab width in CSS pixels.
pub const MIN_TAB_WIDTH: f32 = 72.0;
/// Error page container maximum width in CSS pixels.
pub const ERROR_CONTAINER_WIDTH: f32 = 560.0;
/// Error page retry button width in CSS pixels.
pub const RETRY_WIDTH: f32 = 104.0;
/// Error page retry button height in CSS pixels.
pub const RETRY_HEIGHT: f32 = 40.0;

/// A hit-tested chrome control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeHit {
    /// Tab body at the given index.
    Tab(usize),
    /// Close button of the tab at the given index.
    CloseTab(usize),
    /// New-tab button.
    NewTab,
    /// Back button.
    Back,
    /// Forward button.
    Forward,
    /// Reload button.
    Reload,
    /// Address bar field.
    AddressBar,
    /// Retry button on a trusted error page.
    Retry,
    /// Page content viewport.
    Page,
    /// No control (status strip or empty chrome).
    None,
}

/// Rectangles for the trusted error page contents, in window CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ErrorPageLayout {
    /// Small error category label.
    pub label: Rect,
    /// Main heading.
    pub heading: Rect,
    /// URL line, when the error has a URL.
    pub url: Rect,
    /// "What happened" label.
    pub happened_label: Rect,
    /// Error detail text.
    pub detail: Rect,
    /// "What to do" label.
    pub guidance_label: Rect,
    /// Guidance text.
    pub guidance: Rect,
    /// Retry button.
    pub retry: Rect,
    /// Keyboard hint beside the retry button.
    pub hint: Rect,
}

/// Chrome geometry for a window of a given size and tab count.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromeLayout {
    /// Window width in CSS pixels.
    pub width: f32,
    /// Window height in CSS pixels.
    pub height: f32,
    /// Wordmark rail rectangle.
    pub brand: Rect,
    /// Tab body rectangles.
    pub tabs: Vec<Rect>,
    /// Tab close button rectangles.
    pub tab_closes: Vec<Rect>,
    /// New-tab button rectangle.
    pub new_tab: Rect,
    /// Back button rectangle.
    pub back: Rect,
    /// Forward button rectangle.
    pub forward: Rect,
    /// Reload button rectangle.
    pub reload: Rect,
    /// Address bar field rectangle.
    pub address: Rect,
    /// Error page retry button rectangle.
    pub retry: Rect,
    /// Page content viewport rectangle.
    pub content: Rect,
    /// Bottom status strip rectangle.
    pub status: Rect,
}

impl ChromeLayout {
    /// Computes chrome geometry for `width` x `height` CSS pixels.
    #[must_use]
    pub fn new(width: f32, height: f32, tab_count: usize) -> Self {
        let width = width.max(1.0);
        let height = height.max(1.0);
        let count = tab_count.max(1);
        let rail = BRAND_RAIL_WIDTH.min((width * 0.3).max(72.0));
        let right_x = rail;
        let right_width = (width - rail).max(1.0);

        let tabs_start = right_x + SPACE_2;
        let tab_top = SPACE_1;
        let tab_height = TAB_STRIP_HEIGHT - SPACE_2;
        let gaps = SPACE_1 * (count.saturating_sub(1)) as f32;
        let reserved = SPACE_2 + NEW_TAB_WIDTH + SPACE_2;
        let available = (right_width - reserved - SPACE_2 - gaps).max(1.0);
        let tab_width = (available / count as f32).clamp(MIN_TAB_WIDTH, MAX_TAB_WIDTH);
        let mut tabs = Vec::with_capacity(tab_count);
        let mut tab_closes = Vec::with_capacity(tab_count);
        for index in 0..tab_count {
            let x = tabs_start + index as f32 * (tab_width + SPACE_1);
            let rect = Rect::new(x, tab_top, tab_width, tab_height);
            tabs.push(rect);
            let close_size = 20.0;
            tab_closes.push(Rect::new(
                (rect.right() - SPACE_1 - close_size).max(rect.x),
                rect.y + (rect.height - close_size) / 2.0,
                close_size,
                close_size,
            ));
        }
        let last_right = tabs.last().map_or(tabs_start - SPACE_1, |tab| tab.right());
        let new_tab = Rect::new(
            (last_right + SPACE_1).min((width - NEW_TAB_WIDTH - SPACE_2).max(right_x)),
            SPACE_1 + (tab_height - NEW_TAB_WIDTH) / 2.0,
            NEW_TAB_WIDTH,
            NEW_TAB_WIDTH,
        );

        let toolbar_y = TAB_STRIP_HEIGHT;
        let button_y = toolbar_y + (TOOLBAR_HEIGHT - CONTROL_HEIGHT) / 2.0;
        let back = Rect::new(right_x + SPACE_2, button_y, TRANSPORT_WIDTH, CONTROL_HEIGHT);
        let forward = Rect::new(
            back.right() + SPACE_1,
            button_y,
            TRANSPORT_WIDTH,
            CONTROL_HEIGHT,
        );
        let reload = Rect::new(
            forward.right() + SPACE_1,
            button_y,
            TRANSPORT_WIDTH,
            CONTROL_HEIGHT,
        );
        let address_x = reload.right() + SPACE_2;
        let address = Rect::new(
            address_x,
            toolbar_y + (TOOLBAR_HEIGHT - CONTROL_HEIGHT) / 2.0,
            (width - address_x - SPACE_2).max(1.0),
            CONTROL_HEIGHT,
        );
        let content_height = (height - TOP_CHROME_HEIGHT - STATUS_HEIGHT).max(1.0);
        let content = Rect::new(0.0, TOP_CHROME_HEIGHT, width, content_height);
        let status = Rect::new(0.0, height - STATUS_HEIGHT, width, STATUS_HEIGHT);
        let retry = error_retry_rect(content);
        Self {
            width,
            height,
            brand: Rect::new(0.0, 0.0, rail, TOP_CHROME_HEIGHT),
            tabs,
            tab_closes,
            new_tab,
            back,
            forward,
            reload,
            address,
            retry,
            content,
            status,
        }
    }

    /// Hit-tests a point in window CSS pixels.
    ///
    /// The retry button is tested only when the active tab shows an error page;
    /// callers use [`Self::hit_test_frame`] for that case.
    #[must_use]
    pub fn hit_test(&self, x: f32, y: f32) -> ChromeHit {
        self.hit_test_frame(x, y, false)
    }

    /// Hit-tests a point, optionally including the trusted error-page retry
    /// button.
    #[must_use]
    pub fn hit_test_frame(&self, x: f32, y: f32, error_page: bool) -> ChromeHit {
        if error_page && contains(self.retry, x, y) {
            return ChromeHit::Retry;
        }
        if contains(self.content, x, y) {
            return ChromeHit::Page;
        }
        for (index, close) in self.tab_closes.iter().enumerate() {
            if contains(*close, x, y) {
                return ChromeHit::CloseTab(index);
            }
        }
        for (index, tab) in self.tabs.iter().enumerate() {
            if contains(*tab, x, y) {
                return ChromeHit::Tab(index);
            }
        }
        if contains(self.new_tab, x, y) {
            return ChromeHit::NewTab;
        }
        if contains(self.back, x, y) {
            return ChromeHit::Back;
        }
        if contains(self.forward, x, y) {
            return ChromeHit::Forward;
        }
        if contains(self.reload, x, y) {
            return ChromeHit::Reload;
        }
        if contains(self.address, x, y) {
            return ChromeHit::AddressBar;
        }
        ChromeHit::None
    }
}

/// Computes the trusted error-page layout inside `content`.
#[must_use]
pub fn error_page_layout(content: Rect) -> ErrorPageLayout {
    let horizontal_pad = if content.width >= 720.0 {
        SPACE_8
    } else {
        SPACE_5
    };
    let available = (content.width - horizontal_pad * 2.0).max(200.0);
    let width = available.min(ERROR_CONTAINER_WIDTH);
    let x = content.x + ((content.width - width) / 2.0).max(horizontal_pad);
    let top_offset = ((content.height - 380.0) * 0.25).clamp(SPACE_5, SPACE_10);
    let top = content.y + top_offset;
    let label = Rect::new(x, top, width, SPACE_4);
    let heading = Rect::new(x, top + SPACE_5, width, 72.0);
    let url = Rect::new(x, top + 100.0, width, 32.0);
    let happened_label = Rect::new(x, top + 140.0, width, SPACE_4);
    let detail = Rect::new(x, top + 156.0, width, 64.0);
    let guidance_label = Rect::new(x, top + 228.0, width, SPACE_4);
    let guidance = Rect::new(x, top + 244.0, width, 40.0);
    let retry = Rect::new(x, top + 296.0, RETRY_WIDTH, RETRY_HEIGHT);
    let hint = Rect::new(
        retry.right() + SPACE_4,
        retry.y,
        (x + width - retry.right() - SPACE_4).max(0.0),
        retry.height,
    );
    ErrorPageLayout {
        label,
        heading,
        url,
        happened_label,
        detail,
        guidance_label,
        guidance,
        retry,
        hint,
    }
}

fn error_retry_rect(content: Rect) -> Rect {
    error_page_layout(content).retry
}

fn contains(rect: Rect, x: f32, y: f32) -> bool {
    x >= rect.x && y >= rect.y && x < rect.right() && y < rect.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_keep_chrome_on_grid_and_inside_window_bounds() {
        let layout = ChromeLayout::new(1024.0, 768.0, 1);
        assert_eq!(layout.brand.width, BRAND_RAIL_WIDTH);
        assert_eq!(layout.content.y, TOP_CHROME_HEIGHT);
        assert_eq!(layout.status.bottom(), layout.height);
        assert!(layout.tabs[0].x >= layout.brand.right());
        assert!(layout.new_tab.right() <= layout.width);
        assert!(layout.address.right() <= layout.width);
        for rect in [
            layout.back,
            layout.forward,
            layout.reload,
            layout.address,
            layout.new_tab,
            layout.tabs[0],
        ] {
            assert!(rect.x >= 0.0 && rect.y >= 0.0);
            assert!(rect.right() <= layout.width);
            assert!(rect.bottom() <= TOP_CHROME_HEIGHT);
        }
        assert!(error_page_layout(layout.content).retry.bottom() <= layout.content.bottom());
    }

    #[test]
    fn should_hit_retry_only_on_error_pages() {
        let layout = ChromeLayout::new(800.0, 600.0, 1);
        let retry = layout.retry;
        let (x, y) = (retry.x + retry.width / 2.0, retry.y + retry.height / 2.0);
        assert_eq!(layout.hit_test_frame(x, y, true), ChromeHit::Retry);
        assert_eq!(layout.hit_test_frame(x, y, false), ChromeHit::Page);
    }
}
