//! Layout box tree, geometry output, and tree snapshot formatting.

use std::fmt::Write;

use vanta_dom::NodeId;
use vanta_style::{ComputedStyle, Overflow};

use crate::geometry::{Edges, Point, Rect, Size};

/// Index of a layout box in a [`LayoutTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BoxId(pub usize);

impl BoxId {
    /// Returns the numeric index.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }
}

/// Kind of layout box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoxKind {
    /// Block-level element box.
    Block,
    /// Anonymous block wrapper around consecutive inline content.
    AnonymousBlock,
    /// Inline element box.
    Inline,
    /// Atomic inline-block element box.
    InlineBlock,
    /// Flexible box container.
    Flex,
    /// Element with `display: grid` laid out with grid tracks.
    Grid,
    /// Legacy grid fallback kind retained for API compatibility (not produced).
    GridFallback,
    /// Text node box.
    Text,
}

/// One inline fragment placed on a line.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineFragment {
    /// Box that owns the fragment (text box, inline-block box, or inline box).
    pub box_id: BoxId,
    /// Text content for text fragments.
    pub text: String,
    /// Fragment rectangle in CSS pixels.
    pub rect: Rect,
    /// Baseline coordinate in CSS pixels.
    pub baseline: f32,
}

/// One line box produced by inline formatting.
#[derive(Debug, Clone, PartialEq)]
pub struct LineBox {
    /// Line rectangle.
    pub rect: Rect,
    /// Baseline coordinate.
    pub baseline: f32,
    /// Inline fragments in left-to-right order.
    pub fragments: Vec<InlineFragment>,
}

/// One layout box with used geometry and scroll/clipping metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutBox {
    /// Box id.
    pub id: BoxId,
    /// Source DOM node for element/text boxes; `None` for anonymous boxes.
    pub node: Option<NodeId>,
    /// Parent box id in the layout tree.
    pub parent: Option<BoxId>,
    /// Element local name for element boxes (lowercase as parsed).
    pub tag: Option<String>,
    /// Box kind.
    pub kind: BoxKind,
    /// Computed style copied from the element or parent for text/anonymous boxes.
    pub style: ComputedStyle,
    /// Text content for text boxes.
    pub text: Option<String>,
    /// `alt` text for image elements (used when no image is available).
    pub alt: Option<String>,
    /// HTML `width` attribute hint in CSS pixels for `<img>`.
    pub replaced_attr_width: Option<f32>,
    /// HTML `height` attribute hint in CSS pixels for `<img>`.
    pub replaced_attr_height: Option<f32>,
    /// Child boxes in tree order, including out-of-flow boxes.
    pub children: Vec<BoxId>,
    /// True for `position: absolute` or `position: fixed` boxes.
    pub out_of_flow: bool,
    /// Border box rectangle.
    pub border_box: Rect,
    /// Padding box rectangle.
    pub padding_box: Rect,
    /// Content box rectangle.
    pub content_box: Rect,
    /// Used margins in CSS pixels (auto margins resolved to used values).
    pub margin: Edges,
    /// Used borders in CSS pixels.
    pub border: Edges,
    /// Used padding in CSS pixels.
    pub padding: Edges,
    /// Line boxes for block containers with inline content.
    pub lines: Vec<LineBox>,
    /// Clip rectangle when overflow clips content.
    pub clip_rect: Option<Rect>,
    /// Computed `overflow-x`.
    pub overflow_x: Overflow,
    /// Computed `overflow-y`.
    pub overflow_y: Overflow,
    /// Scrollable content width in CSS pixels.
    pub scroll_width: f32,
    /// Scrollable content height in CSS pixels.
    pub scroll_height: f32,
    /// Maximum horizontal scroll offset.
    pub scroll_max_x: f32,
    /// Maximum vertical scroll offset.
    pub scroll_max_y: f32,
    /// Applied scroll offset.
    pub scroll_offset: Point,
    /// Computed `z-index`.
    pub z_index: Option<i32>,
    /// True when the box establishes a stacking context.
    pub stacking_context: bool,
    /// Static position recorded when the box was taken out of flow.
    pub static_position: Point,
    /// True when the box is a flex item.
    pub flex_item: bool,
}

impl LayoutBox {
    /// Returns true when the box clips its content.
    #[must_use]
    pub fn clips_overflow(&self) -> bool {
        self.clip_rect.is_some()
    }

    /// Returns true when the box can scroll.
    #[must_use]
    pub fn scrollable(&self) -> bool {
        matches!(self.overflow_x, Overflow::Scroll | Overflow::Auto)
            || matches!(self.overflow_y, Overflow::Scroll | Overflow::Auto)
    }
}

/// Kind of layout diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LayoutDiagnosticKind {
    /// `display: grid` is not implemented; laid out with block fallback.
    UnsupportedDisplayGrid,
    /// `position: sticky` is not implemented; left in normal flow.
    UnsupportedPositionSticky,
    /// `text-align: justify` falls back to start alignment.
    UnsupportedTextAlignJustify,
    /// Legacy diagnostic code retained for API compatibility. Inline boxes are
    /// now split around block-level descendants, so build does not emit this.
    UnsupportedBlockInsideInline,
}

impl LayoutDiagnosticKind {
    /// Stable diagnostic code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnsupportedDisplayGrid => "unsupported-display-grid",
            Self::UnsupportedPositionSticky => "unsupported-position-sticky",
            Self::UnsupportedTextAlignJustify => "unsupported-text-align-justify",
            Self::UnsupportedBlockInsideInline => "unsupported-block-inside-inline",
        }
    }
}

/// A layout diagnostic tied to an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutDiagnostic {
    /// Diagnostic category.
    pub kind: LayoutDiagnosticKind,
    /// Element node related to the diagnostic.
    pub node: Option<NodeId>,
}

/// Layout computation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// Connected element has no computed style.
    MissingStyle(NodeId),
    /// Internal box reference was missing.
    MissingBox(BoxId),
    /// DOM/box nesting exceeded the deterministic layout recursion limit.
    DepthLimitExceeded {
        /// Maximum nesting depth accepted by the layout engine.
        limit: usize,
    },
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingStyle(node) => write!(f, "missing computed style for node {node:?}"),
            Self::MissingBox(id) => write!(f, "missing layout box {}", id.index()),
            Self::DepthLimitExceeded { limit } => {
                write!(f, "layout nesting depth exceeded limit {limit}")
            }
        }
    }
}

impl std::error::Error for LayoutError {}

/// Complete layout result for one document.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutTree {
    /// Viewport size in CSS pixels.
    pub viewport: Size,
    /// All layout boxes.
    pub boxes: Vec<LayoutBox>,
    /// Root element box id, if the document has a root element.
    pub root: Option<BoxId>,
    /// Diagnostics produced during layout.
    pub diagnostics: Vec<LayoutDiagnostic>,
    /// Basic paint order (negative z-index, normal flow/auto, positive z-index).
    pub paint_order: Vec<BoxId>,
}

impl LayoutTree {
    /// Returns a box by id.
    #[must_use]
    pub fn get(&self, id: BoxId) -> Option<&LayoutBox> {
        self.boxes.get(id.0)
    }

    /// Finds the first layout box for a DOM node.
    #[must_use]
    pub fn box_for_node(&self, node: NodeId) -> Option<&LayoutBox> {
        self.boxes
            .iter()
            .find(|layout_box| layout_box.node == Some(node))
    }

    /// Returns an indented snapshot of the box tree for debugging and tests.
    #[must_use]
    pub fn snapshot(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "viewport {}x{}",
            format_number(self.viewport.width),
            format_number(self.viewport.height)
        );
        if let Some(root) = self.root {
            self.snapshot_box(root, 0, &mut out);
        }
        if !self.diagnostics.is_empty() {
            let _ = writeln!(out, "diagnostics:");
            for diagnostic in &self.diagnostics {
                let _ = writeln!(
                    out,
                    "  {} node={:?}",
                    diagnostic.kind.code(),
                    diagnostic.node.map(NodeId::raw)
                );
            }
        }
        let _ = write!(out, "paint_order:");
        for id in &self.paint_order {
            let _ = write!(out, " {}", id.index());
        }
        out.push('\n');
        out
    }

    fn snapshot_box(&self, id: BoxId, depth: usize, out: &mut String) {
        let Some(layout_box) = self.get(id) else {
            return;
        };
        for _ in 0..depth {
            out.push_str("  ");
        }
        let name = match (&layout_box.tag, &layout_box.text) {
            (Some(tag), _) => tag.clone(),
            (None, Some(text)) => format!("text {:?}", text),
            (None, None) => "anonymous".to_string(),
        };
        let _ = writeln!(
            out,
            "{:?} {} border=({:.2},{:.2},{:.2},{:.2}) content=({:.2},{:.2},{:.2},{:.2}) margin=({:.2},{:.2},{:.2},{:.2})",
            layout_box.kind,
            name,
            layout_box.border_box.x,
            layout_box.border_box.y,
            layout_box.border_box.width,
            layout_box.border_box.height,
            layout_box.content_box.x,
            layout_box.content_box.y,
            layout_box.content_box.width,
            layout_box.content_box.height,
            layout_box.margin.top,
            layout_box.margin.right,
            layout_box.margin.bottom,
            layout_box.margin.left,
        );
        if layout_box.clip_rect.is_some()
            || layout_box.scrollable()
            || layout_box.scroll_offset.x != 0.0
            || layout_box.scroll_offset.y != 0.0
        {
            for _ in 0..depth {
                out.push_str("  ");
            }
            let _ = writeln!(
                out,
                "  scroll={:.2}x{:.2} max=({:.2},{:.2}) offset=({:.2},{:.2}) clip={}",
                layout_box.scroll_width,
                layout_box.scroll_height,
                layout_box.scroll_max_x,
                layout_box.scroll_max_y,
                layout_box.scroll_offset.x,
                layout_box.scroll_offset.y,
                layout_box.clip_rect.is_some()
            );
        }
        for line in &layout_box.lines {
            for _ in 0..depth {
                out.push_str("  ");
            }
            let _ = writeln!(
                out,
                "  line=({:.2},{:.2},{:.2},{:.2})",
                line.rect.x, line.rect.y, line.rect.width, line.rect.height
            );
        }
        for child in &layout_box.children {
            self.snapshot_box(*child, depth + 1, out);
        }
    }
}

fn format_number(value: f32) -> String {
    if (value - value.round()).abs() < 0.005 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}
