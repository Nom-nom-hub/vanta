//! Loaded page view: style, layout, display list, hit testing, and unified
//! host event dispatch.

use std::collections::HashMap;

use vanta_dom::NodeId;
use vanta_js::{ConsoleLevel, HostEventInit};
use vanta_layout::{
    FontMetrics, LayoutOptions, LayoutTree, SimpleFontMetrics, Size, layout_document_with_media,
};
use vanta_loader::{LoadedPage, PageError};
use vanta_network::Url;
use vanta_renderer::{
    DisplayList, FontStore, ImageId, ImageLimits, ImageStore, ImageTable, build_display_list,
    decode_image,
};
use vanta_security::CspResource;
use vanta_style::{
    MatchContext, MediaContext, MediaQueryList, Origin, Stylesheet, compute_styles,
    default_user_agent_stylesheet, parse_stylesheet,
};

/// Outcome of releasing the mouse over a page.
#[derive(Debug, Clone, Default)]
pub struct MouseUpResult {
    /// Resolved link URL when an uncanceled click activated `<a href>`.
    pub link: Option<Url>,
    /// True when page state or layout was recomputed.
    pub changed: bool,
}

/// State for one loaded document in a tab.
pub struct PageView {
    /// DOM, JavaScript runtime, fetch metadata, and errors.
    pub loaded: LoadedPage,
    /// User-agent stylesheet followed by fetched author stylesheets.
    pub stylesheets: Vec<Stylesheet>,
    /// Page viewport size in CSS pixels.
    pub viewport: Size,
    /// Latest layout tree, when layout succeeded.
    pub layout: Option<LayoutTree>,
    /// Latest page display list in page coordinates (including scroll offset).
    pub display_list: DisplayList,
    /// Vertical scroll offset in CSS pixels.
    pub scroll_y: f32,
    /// Currently hovered element.
    pub hovered: Option<NodeId>,
    /// Currently focused element.
    pub focused: Option<NodeId>,
    /// Element currently pressed by the mouse.
    pub active: Option<NodeId>,
    pressed: Option<NodeId>,
    /// Navigation queued by a key-triggered form submission.
    pending_navigation: Option<Url>,
    /// Style or layout failure recorded while rebuilding (shown as diagnostic).
    pub rebuild_error: Option<String>,
    /// Last host dispatch error, when a dispatch could not be performed.
    pub event_error: Option<String>,
    /// Decoded images for this page.
    pub images: ImageStore,
    /// Loaded web fonts for this page.
    pub fonts: FontStore,
    /// Image-to-node associations used by the current display list.
    pub image_table: ImageTable,
    decoded_images: HashMap<String, (ImageId, u32, u32)>,
    image_sizes: HashMap<NodeId, Size>,
}

struct PageFontMetrics<'a> {
    fonts: &'a FontStore,
}

impl FontMetrics for PageFontMetrics<'_> {
    fn text_width(&self, text: &str, style: &vanta_style::ComputedStyle) -> f32 {
        self.fonts
            .measure_text(style, text)
            .unwrap_or_else(|| SimpleFontMetrics::new().text_width(text, style))
    }

    fn line_height(&self, style: &vanta_style::ComputedStyle) -> f32 {
        self.fonts
            .face_line_height(style)
            .unwrap_or_else(|| SimpleFontMetrics::new().line_height(style))
    }
}

impl PageView {
    /// Creates a page view and runs initial style, layout, and display-list
    /// construction.
    #[must_use]
    pub fn new(mut loaded: LoadedPage, viewport: Size) -> Self {
        let mut stylesheets = Vec::with_capacity(loaded.stylesheets.len() + 1);
        stylesheets.push(default_user_agent_stylesheet());
        let media = MediaContext::screen(viewport.width, viewport.height);
        collect_author_stylesheets(&mut loaded, &mut stylesheets, &media);
        let mut images = ImageStore::new();
        let mut decoded_images = HashMap::new();
        let image_assets = loaded.images.clone();
        for asset in image_assets {
            let url = asset
                .data_url
                .clone()
                .unwrap_or_else(|| asset.url.as_string());
            if decoded_images.contains_key(&url) {
                continue;
            }
            match decode_image(&asset.bytes, &ImageLimits::default()) {
                Ok(image) => {
                    let width = image.width();
                    let height = image.height();
                    let id = images.insert(image);
                    decoded_images.insert(url, (id, width, height));
                }
                Err(error) => {
                    let message = format!("image decode failed: {error}");
                    loaded
                        .runtime
                        .report_console(ConsoleLevel::Warn, message.clone());
                    loaded.errors.push(PageError::Asset { url, message });
                }
            }
        }
        let mut fonts = FontStore::with_bundled_defaults();
        if let Some(error) = fonts.bundled_error() {
            let message = format!("bundled default font failed: {error}");
            loaded
                .runtime
                .report_console(ConsoleLevel::Warn, message.clone());
            loaded.errors.push(PageError::Asset {
                url: "vanta://bundled-fonts".to_string(),
                message,
            });
        }
        let font_assets = loaded.fonts.clone();
        for font in font_assets {
            if let Err(error) =
                fonts.insert_bytes(&font.family, font.weight, font.italic, &font.bytes)
            {
                let message = format!("font decode failed: {error}");
                loaded
                    .runtime
                    .report_console(ConsoleLevel::Warn, message.clone());
                loaded.errors.push(PageError::Asset {
                    url: font.url.as_string(),
                    message,
                });
            }
        }
        let mut page = Self {
            loaded,
            stylesheets,
            viewport,
            layout: None,
            display_list: DisplayList {
                viewport,
                background: vanta_style::Color::rgba(255, 255, 255, 1.0),
                commands: Vec::new(),
                diagnostics: Vec::new(),
            },
            scroll_y: 0.0,
            hovered: None,
            focused: None,
            active: None,
            pressed: None,
            pending_navigation: None,
            rebuild_error: None,
            event_error: None,
            images,
            fonts,
            image_table: ImageTable::new(),
            decoded_images,
            image_sizes: HashMap::new(),
        };
        page.rebuild();
        page
    }

    /// Updates the viewport size and recomputes style and layout.
    pub fn set_viewport(&mut self, viewport: Size) {
        self.viewport = viewport;
        self.rebuild();
    }

    /// Recomputes style, layout, display list, and clamps the scroll offset.
    pub fn rebuild(&mut self) {
        let mut context = MatchContext::new();
        if let Some(hovered) = self.hovered {
            let mut current = Some(hovered);
            while let Some(node) = current {
                context.hovered.insert(node);
                current = self.loaded.document.parent(node);
            }
        }
        if let Some(focused) = self.focused {
            context.focused.insert(focused);
        }
        if let Some(active) = self.active {
            context.active.insert(active);
        }
        let media = MediaContext::screen(self.viewport.width, self.viewport.height);
        let styles =
            match compute_styles(&self.loaded.document, &self.stylesheets, &media, &context) {
                Ok(styles) => styles,
                Err(error) => {
                    self.rebuild_error = Some(format!("style computation failed: {error}"));
                    self.layout = None;
                    self.display_list.commands.clear();
                    self.display_list.viewport = self.viewport;
                    return;
                }
            };
        let mut image_table = ImageTable::new();
        let mut image_sizes = HashMap::new();
        if let Some(root) = self.loaded.document.document_element() {
            for node in self.loaded.document.descendants(root) {
                if let Some(element) = self.loaded.document.element(node)
                    && element.local_name().eq_ignore_ascii_case("img")
                    && let Ok(Some(src)) = self.loaded.document.get_attribute(node, "src")
                    && let Some(key) = resolve_image_key(&self.loaded.final_url, src.trim())
                    && let Some(&(id, width, height)) = self.decoded_images.get(&key)
                {
                    image_table.insert_sized(node, id, width, height);
                    image_sizes.insert(node, Size::new(width as f32, height as f32));
                }
                if let Some(style) = styles.get(node) {
                    for (layer_index, layer) in style.background_layers.iter().enumerate() {
                        if let vanta_style::ComputedBackgroundImage::Url(background) = &layer.image
                            && let Some(key) =
                                resolve_image_key(&self.loaded.final_url, background.trim())
                            && let Some(&(id, width, height)) = self.decoded_images.get(&key)
                        {
                            image_table.insert_background_layer(
                                node,
                                layer_index,
                                id,
                                width,
                                height,
                            );
                        }
                    }
                }
            }
        }
        let metrics = PageFontMetrics { fonts: &self.fonts };
        let tree = match layout_document_with_media(
            &self.loaded.document,
            &styles,
            &LayoutOptions::new(self.viewport),
            &metrics,
            &image_sizes,
        ) {
            Ok(tree) => tree,
            Err(error) => {
                self.rebuild_error = Some(format!("layout failed: {error}"));
                self.layout = None;
                self.display_list.commands.clear();
                self.display_list.viewport = self.viewport;
                return;
            }
        };
        self.display_list = build_display_list(&tree, &image_table);
        self.image_table = image_table;
        self.image_sizes = image_sizes;
        self.layout = Some(tree);
        self.rebuild_error = None;
        let max_scroll = self.max_scroll_y();
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);
    }

    /// Maximum vertical scroll offset for the current layout.
    #[must_use]
    pub fn max_scroll_y(&self) -> f32 {
        let Some(tree) = &self.layout else {
            return 0.0;
        };
        let bottom = tree
            .boxes
            .iter()
            .map(|layout_box| layout_box.border_box.bottom())
            .fold(self.viewport.height, f32::max);
        (bottom - self.viewport.height).max(0.0)
    }

    /// True when the document can scroll vertically.
    #[must_use]
    pub fn scrollable(&self) -> bool {
        self.max_scroll_y() > 0.0
    }

    /// Sets the scroll offset, clamping to the valid range.
    pub fn set_scroll_y(&mut self, scroll_y: f32) {
        self.scroll_y = scroll_y.clamp(0.0, self.max_scroll_y());
    }

    /// Hit-tests a point in page viewport coordinates (excluding chrome).
    #[must_use]
    pub fn hit_test_viewport(&self, x: f32, y: f32) -> Option<NodeId> {
        self.hit_test_document(x, y + self.scroll_y)
    }

    /// Hit-tests a point in document coordinates (scroll offset excluded).
    #[must_use]
    pub fn hit_test_document(&self, x: f32, y: f32) -> Option<NodeId> {
        let tree = self.layout.as_ref()?;
        for box_id in tree.paint_order.iter().rev() {
            let Some(layout_box) = tree.get(*box_id) else {
                continue;
            };
            let rect = layout_box.border_box;
            if rect.width <= 0.0 || rect.height <= 0.0 {
                continue;
            }
            if x < rect.x || y < rect.y || x >= rect.right() || y >= rect.bottom() {
                continue;
            }
            let Some(node) = layout_box.node else {
                continue;
            };
            if matches!(
                layout_box.kind,
                vanta_layout::BoxKind::Text | vanta_layout::BoxKind::AnonymousBlock
            ) {
                if let Some(element) = self.element_ancestor(node) {
                    return Some(element);
                }
            } else {
                return Some(node);
            }
        }
        None
    }

    fn element_ancestor(&self, node: NodeId) -> Option<NodeId> {
        let mut current = Some(node);
        while let Some(candidate) = current {
            if self.loaded.document.element(candidate).is_some() {
                return Some(candidate);
            }
            current = self.loaded.document.parent(candidate);
        }
        None
    }

    fn fallback_target(&self) -> Option<NodeId> {
        self.loaded
            .document
            .document_element()
            .or_else(|| Some(self.loaded.document.root()))
    }

    fn dispatch(&mut self, target: NodeId, init: &HostEventInit<'_>) -> bool {
        let result =
            self.loaded
                .runtime
                .dispatch_host_event(&mut self.loaded.document, target, init);
        match result {
            Ok(not_canceled) => {
                self.loaded
                    .runtime
                    .sync_dom_attributes(&mut self.loaded.document);
                not_canceled
            }
            Err(error) => {
                self.event_error = Some(error.to_string());
                true
            }
        }
    }

    fn is_focusable(&self, node: NodeId) -> bool {
        let Some(element) = self.loaded.document.element(node) else {
            return false;
        };
        let name = element.local_name().to_ascii_lowercase();
        match name.as_str() {
            "input" | "textarea" | "button" | "select" => true,
            "a" => matches!(
                self.loaded.document.get_attribute(node, "href"),
                Ok(Some(value)) if !value.trim().is_empty()
            ),
            _ => false,
        }
    }

    fn submit_form_ancestor(&self, node: NodeId) -> Option<NodeId> {
        let element = self.loaded.document.element(node)?;
        let tag = element.local_name().to_ascii_lowercase();
        let is_submit = match tag.as_str() {
            "button" => {
                let kind = self
                    .loaded
                    .document
                    .get_attribute(node, "type")
                    .ok()
                    .flatten()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                kind.is_empty() || kind == "submit"
            }
            "input" => self
                .loaded
                .document
                .get_attribute(node, "type")
                .ok()
                .flatten()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("submit")),
            _ => false,
        };
        if !is_submit {
            return None;
        }
        let mut current = Some(node);
        while let Some(candidate) = current {
            if self
                .loaded
                .document
                .element(candidate)
                .is_some_and(|element| element.local_name().eq_ignore_ascii_case("form"))
            {
                return Some(candidate);
            }
            current = self.loaded.document.parent(candidate);
        }
        None
    }

    fn anchor_href(&self, node: NodeId) -> Option<String> {
        let mut current = Some(node);
        while let Some(candidate) = current {
            if let Some(element) = self.loaded.document.element(candidate)
                && element.local_name().eq_ignore_ascii_case("a")
                && let Ok(Some(href)) = self.loaded.document.get_attribute(candidate, "href")
                && !href.trim().is_empty()
            {
                return Some(href.trim().to_string());
            }
            current = self.loaded.document.parent(candidate);
        }
        None
    }

    /// Dispatches a `mousemove` event and updates hover state.
    pub fn mouse_move(&mut self, x: f32, y: f32) -> bool {
        let hit = self.hit_test_viewport(x, y);
        let target = hit.or_else(|| self.fallback_target());
        if let Some(target) = target {
            let init = HostEventInit::new("mousemove", true, true)
                .with_pointer(f64::from(x), f64::from(y))
                .with_mouse_button(0, 0);
            self.dispatch(target, &init);
        }
        let hover_changed = hit != self.hovered;
        self.hovered = hit;
        self.rebuild();
        hover_changed
    }

    /// Dispatches `mousedown`, updates focus/active state, and stores the
    /// pressed target for click synthesis.
    pub fn mouse_down(&mut self, x: f32, y: f32) -> bool {
        let hit = self.hit_test_viewport(x, y);
        self.pressed = hit;
        self.active = hit;
        let new_focus = hit.filter(|node| self.is_focusable(*node));
        if new_focus != self.focused {
            let old_focus = self.focused;
            if let Some(old) = old_focus {
                let init = HostEventInit::new("blur", false, false);
                self.dispatch(old, &init);
            }
            self.focused = new_focus;
            if let Some(new) = new_focus {
                let init = HostEventInit::new("focus", false, false);
                self.dispatch(new, &init);
            }
        }
        let target = hit.or_else(|| self.fallback_target());
        if let Some(target) = target {
            let init = HostEventInit::new("mousedown", true, true)
                .with_pointer(f64::from(x), f64::from(y))
                .with_mouse_button(0, 1);
            self.dispatch(target, &init);
        }
        self.rebuild();
        true
    }

    /// Dispatches `mouseup` and, when down and up share a target, `click`.
    /// Returns a resolved link URL when an uncanceled click activates `<a>`.
    pub fn mouse_up(&mut self, x: f32, y: f32) -> MouseUpResult {
        let up_target = self.hit_test_viewport(x, y);
        let down_target = self.pressed.take();
        self.active = None;
        if let Some(target) = up_target.or_else(|| self.fallback_target()) {
            let init = HostEventInit::new("mouseup", true, true)
                .with_pointer(f64::from(x), f64::from(y))
                .with_mouse_button(0, 0);
            self.dispatch(target, &init);
        }
        let mut link = None;
        if let (Some(down), Some(up)) = (down_target, up_target)
            && down == up
        {
            let init = HostEventInit::new("click", true, true)
                .with_pointer(f64::from(x), f64::from(y))
                .with_mouse_button(0, 0);
            let not_canceled = self.dispatch(up, &init);
            if not_canceled {
                if let Err(error) = self
                    .loaded
                    .runtime
                    .default_click_action(&mut self.loaded.document, up)
                {
                    self.event_error = Some(error.to_string());
                }
                if let Some(form) = self.submit_form_ancestor(up) {
                    let submit = HostEventInit::new("submit", true, true);
                    let submit_ok = self.dispatch(form, &submit);
                    if submit_ok {
                        link = self.form_navigation_url(form);
                    }
                }
                if link.is_none() {
                    let pending = self
                        .loaded
                        .runtime
                        .take_pending_form_navigation(&self.loaded.document);
                    if let Some(pending) = pending {
                        link = self.form_navigation_url(pending);
                    }
                }
            }
            if not_canceled
                && link.is_none()
                && let Some(href) = self.anchor_href(up)
                && let Ok(url) = self.loaded.final_url.join(&href)
            {
                link = Some(url);
            }
        }
        self.rebuild();
        MouseUpResult {
            link,
            changed: true,
        }
    }

    /// Cancels pointer press state (for example when the pointer leaves the
    /// page viewport while pressed).
    pub fn cancel_pointer(&mut self) {
        self.pressed = None;
        self.active = None;
    }

    /// Dispatches a cancelable `wheel` event; scrolls when not canceled.
    pub fn wheel(&mut self, x: f32, y: f32, delta_y: f32) -> bool {
        let hit = self.hit_test_viewport(x, y);
        let target = hit.or_else(|| self.fallback_target());
        let mut not_canceled = true;
        if let Some(target) = target {
            let init = HostEventInit::new("wheel", true, true)
                .with_pointer(f64::from(x), f64::from(y))
                .with_wheel_delta(f64::from(delta_y));
            not_canceled = self.dispatch(target, &init);
        }
        if not_canceled {
            self.scroll_y = (self.scroll_y + delta_y).clamp(0.0, self.max_scroll_y());
        }
        self.rebuild();
        true
    }

    /// Dispatches `keydown` to the focused element, or the document element
    /// when nothing is focused.
    pub fn key_down(&mut self, key: &str) -> bool {
        self.key_down_event(key, false, false, false, false)
    }

    /// Dispatches `keydown` with modifier state to the focused element.
    pub fn key_down_event(
        &mut self,
        key: &str,
        alt: bool,
        ctrl: bool,
        shift: bool,
        meta: bool,
    ) -> bool {
        let target = self.focused.or_else(|| self.fallback_target());
        let Some(target) = target else {
            return false;
        };
        if let Some(focused) = self.focused
            && let Some(mut value) = self
                .loaded
                .runtime
                .control_value(&self.loaded.document, focused)
        {
            if key == "Backspace" && value.pop().is_some() {
                self.loaded
                    .runtime
                    .set_control_value(&self.loaded.document, focused, value);
                let init = HostEventInit::new("input", true, false).with_data("");
                self.dispatch(focused, &init);
            } else if key == "Enter"
                && let Some(form) = self.form_ancestor(focused)
            {
                let init = HostEventInit::new("submit", true, true);
                let submit_ok = self.dispatch(form, &init);
                if submit_ok {
                    self.pending_navigation = self.form_navigation_url(form);
                }
            }
        }
        let code = match key {
            " " => "Space",
            "Enter" => "Enter",
            "Backspace" => "Backspace",
            "Escape" => "Escape",
            "Tab" => "Tab",
            "ArrowLeft" => "ArrowLeft",
            "ArrowRight" => "ArrowRight",
            "ArrowUp" => "ArrowUp",
            "ArrowDown" => "ArrowDown",
            other => other,
        };
        let init = HostEventInit::new("keydown", true, true)
            .with_key(key)
            .with_keyboard(Some(code), alt, ctrl, shift, meta);
        self.dispatch(target, &init);
        self.rebuild();
        true
    }

    /// Takes a navigation queued by a page key event, such as form submit.
    pub fn take_pending_navigation(&mut self) -> Option<Url> {
        self.pending_navigation.take()
    }

    /// Dispatches `input` with text data to the focused element.
    pub fn text_input(&mut self, text: &str) -> bool {
        let Some(target) = self.focused else {
            return false;
        };
        if let Some(mut value) = self
            .loaded
            .runtime
            .control_value(&self.loaded.document, target)
        {
            value.push_str(text);
            self.loaded
                .runtime
                .set_control_value(&self.loaded.document, target, value);
        }
        let init = HostEventInit::new("input", true, false).with_data(text);
        self.dispatch(target, &init);
        self.rebuild();
        true
    }

    fn form_navigation_url(&mut self, form: NodeId) -> Option<Url> {
        let method = self
            .loaded
            .document
            .get_attribute(form, "method")
            .ok()
            .flatten()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !method.is_empty() && method != "get" {
            return None;
        }
        let action = self
            .loaded
            .document
            .get_attribute(form, "action")
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut url = self.loaded.final_url.join(action.trim()).ok()?;
        let controls: Vec<NodeId> = self.loaded.document.descendants(form).collect();
        let mut pairs: Vec<(String, String)> = Vec::new();
        for node in controls {
            let Some(element) = self.loaded.document.element(node) else {
                continue;
            };
            let tag = element.local_name().to_ascii_lowercase();
            if !matches!(tag.as_str(), "input" | "textarea" | "select") {
                continue;
            }
            let disabled = |name: &str| {
                self.loaded
                    .document
                    .has_attribute(node, name)
                    .unwrap_or(false)
            };
            if disabled("disabled") {
                continue;
            }
            let Some(name) = self
                .loaded
                .document
                .get_attribute(node, "name")
                .ok()
                .flatten()
                .filter(|name| !name.is_empty())
            else {
                continue;
            };
            let kind = if tag == "input" {
                self.loaded
                    .document
                    .get_attribute(node, "type")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "text".to_string())
                    .to_ascii_lowercase()
            } else {
                tag.clone()
            };
            if matches!(
                kind.as_str(),
                "submit" | "button" | "reset" | "file" | "image"
            ) {
                continue;
            }
            let value = if matches!(kind.as_str(), "checkbox" | "radio") {
                if !self
                    .loaded
                    .runtime
                    .control_checked(&self.loaded.document, node)
                {
                    continue;
                }
                self.loaded
                    .document
                    .get_attribute(node, "value")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "on".to_string())
            } else {
                self.loaded
                    .runtime
                    .control_value(&self.loaded.document, node)
                    .unwrap_or_default()
            };
            pairs.push((name, value));
        }
        let query = pairs
            .iter()
            .map(|(name, value)| {
                format!(
                    "{}={}",
                    percent_encode_form_component(name),
                    percent_encode_form_component(value)
                )
            })
            .collect::<Vec<_>>()
            .join("&");
        url.query = if query.is_empty() { None } else { Some(query) };
        url.fragment = None;
        Some(url)
    }

    fn form_ancestor(&self, node: NodeId) -> Option<NodeId> {
        let mut current = self.loaded.document.parent(node);
        while let Some(candidate) = current {
            if self
                .loaded
                .document
                .element(candidate)
                .is_some_and(|element| element.local_name().eq_ignore_ascii_case("form"))
            {
                return Some(candidate);
            }
            current = self.loaded.document.parent(candidate);
        }
        None
    }

    /// Consumes and returns the runtime's captured console lines as a string.
    #[must_use]
    pub fn console_output(&self) -> String {
        self.loaded.runtime.console_output()
    }
}

/// Collects author stylesheets in document order from inline `<style>`
/// elements and fetched `<link rel="stylesheet">` results.
fn media_attribute_matches(
    document: &vanta_dom::Document,
    node: NodeId,
    media: &MediaContext,
) -> bool {
    match document.get_attribute(node, "media") {
        Ok(Some(value)) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                true
            } else {
                MediaQueryList::parse_str(trimmed).is_none_or(|list| list.matches(media))
            }
        }
        _ => true,
    }
}

fn collect_author_stylesheets(
    loaded: &mut LoadedPage,
    stylesheets: &mut Vec<Stylesheet>,
    media: &MediaContext,
) {
    let mut used = vec![false; loaded.stylesheets.len()];
    let mut ordered = Vec::new();
    if let Some(root) = loaded.document.document_element() {
        for node in loaded.document.descendants(root) {
            let Some(element) = loaded.document.element(node) else {
                continue;
            };
            let name = element.local_name().to_ascii_lowercase();
            if name == "style" {
                if !media_attribute_matches(&loaded.document, node, media) {
                    continue;
                }
                let nonce = loaded
                    .document
                    .get_attribute(node, "nonce")
                    .ok()
                    .flatten()
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty());
                if let Err(violation) =
                    loaded
                        .csp
                        .check_inline(CspResource::Style, &loaded.final_url, nonce.as_deref())
                {
                    loaded
                        .runtime
                        .report_console(ConsoleLevel::Warn, violation.to_string());
                    loaded.errors.push(PageError::Csp { violation });
                    continue;
                }
                if let Ok(Some(text)) = loaded.document.text_content(node)
                    && !text.trim().is_empty()
                {
                    ordered.push(parse_stylesheet(&text, Origin::Author));
                }
            } else if name == "link" {
                let is_stylesheet = loaded
                    .document
                    .get_attribute(node, "rel")
                    .ok()
                    .flatten()
                    .is_some_and(|rel| {
                        rel.split_ascii_whitespace()
                            .any(|token| token.eq_ignore_ascii_case("stylesheet"))
                    });
                if !is_stylesheet {
                    continue;
                }
                if !media_attribute_matches(&loaded.document, node, media) {
                    let href = loaded
                        .document
                        .get_attribute(node, "href")
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    if let Some(target) = loaded.final_url.join(href.trim()).ok()
                        && let Some(index) = loaded
                            .stylesheets
                            .iter()
                            .position(|stylesheet| stylesheet.url == target)
                    {
                        for slot in used.iter_mut().take(index + 1) {
                            *slot = true;
                        }
                    }
                    continue;
                }
                let href = loaded
                    .document
                    .get_attribute(node, "href")
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                let target = loaded.final_url.join(href.trim()).ok();
                if let Some(index) = loaded.stylesheets.iter().position(|stylesheet| {
                    target.as_ref().is_some_and(|url| &stylesheet.url == url)
                }) {
                    for (position, stylesheet) in
                        loaded.stylesheets.iter().enumerate().take(index + 1)
                    {
                        if !used[position] {
                            used[position] = true;
                            ordered.push(stylesheet.stylesheet.clone());
                        }
                    }
                }
            }
        }
    }
    for (position, stylesheet) in loaded.stylesheets.iter().enumerate() {
        if !used[position] {
            ordered.push(stylesheet.stylesheet.clone());
        }
    }
    stylesheets.extend(ordered);
}

fn resolve_image_key(base: &Url, reference: &str) -> Option<String> {
    if reference.len() >= 5 && reference[..5].eq_ignore_ascii_case("data:") {
        return Some(reference.to_string());
    }
    base.join(reference).ok().map(|url| url.as_string())
}

fn percent_encode_form_component(input: &str) -> String {
    let mut out = String::new();
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(*byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}
