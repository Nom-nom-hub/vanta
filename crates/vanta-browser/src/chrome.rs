//! First-party chrome geometry and hit testing.
//!
//! The layout is toolkit-independent: dimensions are CSS pixels relative to
//! the top-left of the window. Drawing lives in `compose.rs`.

use vanta_layout::Rect;

/// Height of the tab strip in CSS pixels.
pub const TAB_STRIP_HEIGHT: f32 = 32.0;
/// Height of the toolbar in CSS pixels.
pub const TOOLBAR_HEIGHT: f32 = 40.0;
/// Combined top chrome height in CSS pixels.
pub const TOP_CHROME_HEIGHT: f32 = TAB_STRIP_HEIGHT + TOOLBAR_HEIGHT;
/// Height of the bottom status strip in CSS pixels.
pub const STATUS_HEIGHT: f32 = 18.0;
/// Width of the new-tab button in CSS pixels.
pub const NEW_TAB_WIDTH: f32 = 28.0;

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
    /// Page content viewport.
    Page,
    /// No control (status strip or empty chrome).
    None,
}

/// Chrome geometry for a window of a given size and tab count.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromeLayout {
    /// Window width in CSS pixels.
    pub width: f32,
    /// Window height in CSS pixels.
    pub height: f32,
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
        let gaps = 4.0 * count as f32;
        let usable = (width - 8.0 - NEW_TAB_WIDTH - gaps - 4.0).max(40.0);
        let tab_width = (usable / count as f32).clamp(48.0, 180.0);
        let mut tabs = Vec::with_capacity(tab_count);
        let mut tab_closes = Vec::with_capacity(tab_count);
        for index in 0..tab_count {
            let x = 4.0 + index as f32 * (tab_width + 4.0);
            let rect = Rect::new(x, 4.0, tab_width, TAB_STRIP_HEIGHT - 8.0);
            tabs.push(rect);
            tab_closes.push(Rect::new(
                (rect.right() - 18.0).max(rect.x),
                rect.y + 4.0,
                14.0,
                16.0,
            ));
        }
        let last_right = tabs.last().map_or(4.0, |tab| tab.right());
        let new_x = (last_right + 4.0).min((width - NEW_TAB_WIDTH - 4.0).max(4.0));
        let new_tab = Rect::new(new_x, 5.0, NEW_TAB_WIDTH, 22.0);
        let button_y = TAB_STRIP_HEIGHT + 6.0;
        let button_h = 28.0;
        let back = Rect::new(6.0, button_y, 28.0, button_h);
        let forward = Rect::new(38.0, button_y, 28.0, button_h);
        let reload = Rect::new(70.0, button_y, 28.0, button_h);
        let address = Rect::new(104.0, button_y, (width - 112.0).max(1.0), button_h);
        let content_height = (height - TOP_CHROME_HEIGHT - STATUS_HEIGHT).max(1.0);
        let content = Rect::new(0.0, TOP_CHROME_HEIGHT, width, content_height);
        let status = Rect::new(0.0, height - STATUS_HEIGHT, width, STATUS_HEIGHT);
        Self {
            width,
            height,
            tabs,
            tab_closes,
            new_tab,
            back,
            forward,
            reload,
            address,
            content,
            status,
        }
    }

    /// Hit-tests a point in window CSS pixels.
    #[must_use]
    pub fn hit_test(&self, x: f32, y: f32) -> ChromeHit {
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

fn contains(rect: Rect, x: f32, y: f32) -> bool {
    x >= rect.x && y >= rect.y && x < rect.right() && y < rect.bottom()
}
