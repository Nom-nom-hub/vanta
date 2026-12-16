//! Core layout engine: block flow, inline formatting, flex dispatch, and finishing.

use std::collections::HashMap;

use vanta_dom::{Document, NodeId};
use vanta_style::{
    BoxSizing, Clear, ComputedLengthPercentage, ComputedLengthPercentageAuto, FlexDirection, Float,
    Overflow, Position, StyleTree, TextAlign, VerticalAlign, WhiteSpace,
};

use crate::build::build_box_tree;
use crate::font::FontMetrics;
use crate::geometry::{Edges, Point, Rect, Size};
use crate::tree::{
    BoxId, BoxKind, InlineFragment, LayoutBox, LayoutDiagnostic, LayoutDiagnosticKind, LayoutError,
    LayoutTree, LineBox,
};

/// Options for document layout.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    /// Viewport size in CSS pixels.
    pub viewport: Size,
    /// Explicit scroll offsets keyed by DOM node id.
    pub scroll_offsets: HashMap<NodeId, Point>,
}

impl LayoutOptions {
    /// Creates options with the given viewport and zero scroll offsets.
    #[must_use]
    pub fn new(viewport: Size) -> Self {
        Self {
            viewport,
            scroll_offsets: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ActiveFloat {
    side: Float,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

pub(crate) struct Engine<'a> {
    pub boxes: Vec<LayoutBox>,
    pub diagnostics: Vec<LayoutDiagnostic>,
    pub metrics: &'a dyn FontMetrics,
    pub viewport: Size,
    pub scroll_offsets: HashMap<NodeId, Point>,
    pub image_sizes: HashMap<NodeId, Size>,
    pub root: Option<BoxId>,
    floats: Vec<ActiveFloat>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct BlockInfo {
    pub effective_top: f32,
    pub effective_bottom: f32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ContainingBlock {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BoxEdges {
    pub margin_top: f32,
    pub margin_right: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub margin_top_auto: bool,
    pub margin_right_auto: bool,
    pub margin_bottom_auto: bool,
    pub margin_left_auto: bool,
    pub border: Edges,
    pub padding: Edges,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Horizontal {
    pub edges: BoxEdges,
    pub content_width: f32,
    pub border_box_width: f32,
}

#[derive(Debug, Clone)]
pub(crate) enum InlinePiece {
    Word {
        box_id: BoxId,
        text: String,
        width: f32,
        line_height: f32,
    },
    Space {
        box_id: BoxId,
        width: f32,
        line_height: f32,
        collapsible: bool,
        text: String,
    },
    Break,
    Edge {
        box_id: BoxId,
        width: f32,
        line_height: f32,
    },
    Atomic {
        box_id: BoxId,
        outer_width: f32,
        outer_height: f32,
        margin_left: f32,
        margin_top: f32,
    },
}

#[derive(Debug, Clone)]
enum PlacedItem {
    Text {
        box_id: BoxId,
        text: String,
        width: f32,
        line_height: f32,
    },
    Edge {
        box_id: BoxId,
        width: f32,
    },
    Atomic {
        box_id: BoxId,
        outer_width: f32,
        outer_height: f32,
        margin_left: f32,
        margin_top: f32,
    },
}

/// Computes layout for a document using the built-in styling input.
pub fn layout_document(
    document: &Document,
    styles: &StyleTree,
    viewport: Size,
    metrics: &dyn FontMetrics,
) -> Result<LayoutTree, LayoutError> {
    layout_document_with_options(document, styles, &LayoutOptions::new(viewport), metrics)
}

/// Computes layout with explicit viewport and scroll offsets.
pub fn layout_document_with_options(
    document: &Document,
    styles: &StyleTree,
    options: &LayoutOptions,
    metrics: &dyn FontMetrics,
) -> Result<LayoutTree, LayoutError> {
    let empty = HashMap::new();
    layout_document_with_media(document, styles, options, metrics, &empty)
}

/// Computes layout with explicit viewport, scroll offsets, and intrinsic image
/// sizes keyed by `<img>` DOM node. Images without a recorded size keep the
/// legacy auto-width behavior.
pub fn layout_document_with_media(
    document: &Document,
    styles: &StyleTree,
    options: &LayoutOptions,
    metrics: &dyn FontMetrics,
    image_sizes: &HashMap<NodeId, Size>,
) -> Result<LayoutTree, LayoutError> {
    let build = build_box_tree(document, styles)?;
    let mut engine = Engine {
        boxes: build.boxes,
        diagnostics: build.diagnostics,
        metrics,
        viewport: options.viewport,
        scroll_offsets: options.scroll_offsets.clone(),
        image_sizes: image_sizes.clone(),
        root: build.root,
        floats: Vec::new(),
    };
    if let Some(root) = engine.root {
        engine.layout_root(root)?;
        engine.apply_relative_offsets();
        engine.layout_out_of_flow()?;
        engine.compute_overflow_metrics();
        engine.apply_scroll_offsets();
        engine.apply_sticky_offsets();
        dedup_diagnostics(&mut engine.diagnostics);
        let paint_order = engine.compute_paint_order();
        Ok(LayoutTree {
            viewport: engine.viewport,
            boxes: engine.boxes,
            root: engine.root,
            diagnostics: engine.diagnostics,
            paint_order,
        })
    } else {
        Ok(LayoutTree {
            viewport: engine.viewport,
            boxes: engine.boxes,
            root: None,
            diagnostics: engine.diagnostics,
            paint_order: Vec::new(),
        })
    }
}

fn dedup_diagnostics(diagnostics: &mut Vec<LayoutDiagnostic>) {
    let mut seen = Vec::new();
    diagnostics.retain(|diagnostic| {
        let key = (diagnostic.kind, diagnostic.node);
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
}

pub(crate) fn resolve_len_pct(value: ComputedLengthPercentage, base: f32) -> f32 {
    match value {
        ComputedLengthPercentage::Px(px) => px,
        ComputedLengthPercentage::Percent(percent) => base * percent / 100.0,
    }
}

fn resolve_constraint_content(
    value: Option<ComputedLengthPercentage>,
    base: Option<f32>,
    box_sizing: BoxSizing,
    chrome: f32,
) -> Option<f32> {
    let value = value?;
    let total = match value {
        ComputedLengthPercentage::Px(px) => px,
        ComputedLengthPercentage::Percent(percent) => base? * percent / 100.0,
    };
    Some(match box_sizing {
        BoxSizing::ContentBox => total.max(0.0),
        BoxSizing::BorderBox => (total - chrome).max(0.0),
    })
}

pub(crate) fn resolve_lpa(value: ComputedLengthPercentageAuto, base: f32) -> Option<f32> {
    match value {
        ComputedLengthPercentageAuto::Auto => None,
        ComputedLengthPercentageAuto::Length(inner) => Some(resolve_len_pct(inner, base)),
    }
}

pub(crate) fn collapse_margins(first: f32, second: f32) -> f32 {
    first.max(second).max(0.0) + first.min(second).min(0.0)
}

impl Engine<'_> {
    pub(crate) fn layout_root(&mut self, root: BoxId) -> Result<(), LayoutError> {
        let cb = ContainingBlock {
            x: 0.0,
            y: 0.0,
            width: self.viewport.width,
            height: Some(self.viewport.height),
        };
        let horizontal = self.resolve_horizontal(
            root,
            self.viewport.width,
            Some(self.viewport.height),
            None,
            false,
            true,
        )?;
        let border_x = horizontal.edges.margin_left;
        let vertical_margins = self.vertical_margins(root, self.viewport.width);
        let mut horizontal = horizontal;
        horizontal.edges.margin_top = vertical_margins.0;
        horizontal.edges.margin_bottom = vertical_margins.1;
        let info = self.layout_box_at(
            root,
            border_x,
            horizontal.edges.margin_top,
            cb,
            horizontal,
            None,
            true,
        )?;
        // Root margins do not collapse outside the viewport; keep the box at
        // y=0 if its top margin is non-negative and place it after that margin.
        let target_y = horizontal.edges.margin_top.max(0.0);
        let delta = target_y - self.boxes[root.0].border_box.y;
        if delta.abs() > f32::EPSILON {
            self.translate_inflow_subtree(root, 0.0, delta);
        }
        self.root_info(info);
        Ok(())
    }

    fn root_info(&self, _info: BlockInfo) {}

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn layout_box_at(
        &mut self,
        id: BoxId,
        border_x: f32,
        border_y: f32,
        cb: ContainingBlock,
        horizontal: Horizontal,
        forced_content_height: Option<f32>,
        is_root: bool,
    ) -> Result<BlockInfo, LayoutError> {
        let kind = self.boxes[id.0].kind;
        let style = self.boxes[id.0].style.clone();
        let edges = horizontal.edges;
        let border = edges.border;
        let padding = edges.padding;
        let border_box_width = horizontal.border_box_width;
        let content_width = horizontal.content_width;
        let chrome_v = border.vertical() + padding.vertical();
        let explicit_content_height = if let Some(height) = forced_content_height {
            Some(height.max(0.0))
        } else {
            match style.height {
                ComputedLengthPercentageAuto::Auto => None,
                ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(px)) => {
                    if style.box_sizing == BoxSizing::BorderBox {
                        Some((px - chrome_v).max(0.0))
                    } else {
                        Some(px.max(0.0))
                    }
                }
                ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Percent(
                    percent,
                )) => cb.height.map(|height| {
                    let total = height * percent / 100.0;
                    if style.box_sizing == BoxSizing::BorderBox {
                        (total - chrome_v).max(0.0)
                    } else {
                        total.max(0.0)
                    }
                }),
            }
        };
        let explicit_content_height = if self.is_replaced_tag(id) {
            self.resolve_replaced(id, cb.width, cb.height, Some(content_width))
                .map(|(_, height)| height)
                .or(explicit_content_height)
        } else {
            explicit_content_height
        };
        let content_x = border_x + border.left + padding.left;
        let content_y = border_y + border.top + padding.top;
        {
            let layout_box = &mut self.boxes[id.0];
            layout_box.border_box = Rect::new(border_x, border_y, border_box_width, 0.0);
            layout_box.padding_box = Rect::new(
                border_x + border.left,
                border_y + border.top,
                (border_box_width - border.horizontal()).max(0.0),
                0.0,
            );
            layout_box.content_box = Rect::new(content_x, content_y, content_width, 0.0);
            layout_box.margin = Edges::new(
                edges.margin_top,
                edges.margin_right,
                edges.margin_bottom,
                edges.margin_left,
            );
            layout_box.border = border;
            layout_box.padding = padding;
            layout_box.overflow_x = style.overflow_x;
            layout_box.overflow_y = style.overflow_y;
            layout_box.z_index = style.z_index;
            let positioned_box = !matches!(kind, BoxKind::Text | BoxKind::AnonymousBlock)
                && layout_box.node.is_some()
                && style.position != Position::Static;
            layout_box.stacking_context =
                is_root || ((positioned_box || layout_box.flex_item) && style.z_index.is_some());
            layout_box.lines.clear();
        }

        let child_cb_height = if explicit_content_height.is_some() {
            explicit_content_height
        } else {
            None
        };
        let child_cb = ContainingBlock {
            x: content_x,
            y: content_y,
            width: content_width,
            height: child_cb_height,
        };
        let is_bfc = is_root || self.establishes_bfc(id);
        let saved_floats = if is_bfc {
            Some(std::mem::take(&mut self.floats))
        } else {
            None
        };
        let (natural_height, eff_top, eff_bottom, _collapsed_through) = match kind {
            BoxKind::Text | BoxKind::Inline => (0.0, edges.margin_top, edges.margin_bottom, false),
            BoxKind::Flex => {
                let height = self.layout_flex_contents(
                    id,
                    content_x,
                    content_y,
                    content_width,
                    explicit_content_height,
                    child_cb,
                )?;
                (height, edges.margin_top, edges.margin_bottom, false)
            }
            BoxKind::AnonymousBlock => {
                let height =
                    self.layout_inline_context(id, content_x, content_y, content_width, child_cb)?;
                (height, edges.margin_top, edges.margin_bottom, false)
            }
            BoxKind::Grid => {
                let height = self.layout_grid_contents(
                    id,
                    content_x,
                    content_y,
                    content_width,
                    explicit_content_height,
                    child_cb,
                )?;
                (height, edges.margin_top, edges.margin_bottom, false)
            }
            BoxKind::Block | BoxKind::InlineBlock | BoxKind::GridFallback => self
                .layout_block_contents(
                    id,
                    content_x,
                    content_y,
                    content_width,
                    explicit_content_height,
                    child_cb,
                    is_bfc,
                    &style,
                )?,
        };

        let mut content_height = explicit_content_height.unwrap_or(natural_height.max(0.0));
        if self.boxes[id.0].tag.as_deref() != Some("img") {
            let max_height =
                resolve_constraint_content(style.max_height, cb.height, style.box_sizing, chrome_v);
            let min_height =
                resolve_constraint_content(style.min_height, cb.height, style.box_sizing, chrome_v);
            if let Some(maximum) = max_height {
                content_height = content_height.min(maximum);
            }
            if let Some(minimum) = min_height {
                content_height = content_height.max(minimum);
            }
        }
        let border_box_height = content_height + chrome_v;
        {
            let layout_box = &mut self.boxes[id.0];
            layout_box.content_box.height = content_height;
            layout_box.padding_box.height =
                (content_height + padding.top + padding.bottom).max(0.0);
            layout_box.border_box.height = border_box_height;
        }
        if let Some(saved) = saved_floats {
            self.floats = saved;
        }
        let (effective_top, effective_bottom) = if explicit_content_height.is_some() {
            (edges.margin_top, edges.margin_bottom)
        } else {
            (eff_top, eff_bottom)
        };
        Ok(BlockInfo {
            effective_top,
            effective_bottom,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_block_contents(
        &mut self,
        id: BoxId,
        content_x: f32,
        content_y: f32,
        content_width: f32,
        explicit_height: Option<f32>,
        child_cb: ContainingBlock,
        is_bfc: bool,
        style: &vanta_style::ComputedStyle,
    ) -> Result<(f32, f32, f32, bool), LayoutError> {
        let box_edges_border = self.boxes[id.0].border;
        let box_padding = self.boxes[id.0].padding;
        let margin_top = self.boxes[id.0].margin.top;
        let margin_bottom = self.boxes[id.0].margin.bottom;
        let children = self.boxes[id.0].children.clone();
        let border_top = box_edges_border.top;
        let border_bottom = box_edges_border.bottom;
        let padding_top = box_padding.top;
        let padding_bottom = box_padding.bottom;
        let mut count = 0usize;
        let mut first_effective_top = 0.0;
        let mut prev_border_bottom = content_y;
        let mut prev_effective_bottom = 0.0;
        let mut first_border_x = content_x;
        let mut last_child = None;
        let float_start = self.floats.len();
        for child in children {
            if self.boxes[child.0].out_of_flow {
                self.boxes[child.0].static_position = Point::new(content_x, prev_border_bottom);
                continue;
            }
            let child_float = self.boxes[child.0].style.float;
            if child_float != Float::None {
                let child_horizontal = self.resolve_horizontal(
                    child,
                    content_width,
                    child_cb.height,
                    None,
                    true,
                    false,
                )?;
                let (child_mt, child_mb) = self.vertical_margins(child, content_width);
                let mut child_horizontal = child_horizontal;
                child_horizontal.edges.margin_top = child_mt;
                child_horizontal.edges.margin_bottom = child_mb;
                self.layout_box_at(child, 0.0, 0.0, child_cb, child_horizontal, None, false)?;
                let border_w = self.boxes[child.0].border_box.width;
                let border_h = self.boxes[child.0].border_box.height;
                let outer_w = child_horizontal.edges.margin_left
                    + border_w
                    + child_horizontal.edges.margin_right;
                let outer_h = child_mt + border_h + child_mb;
                let mut start_y = if count == 0 {
                    content_y
                } else {
                    prev_border_bottom.max(content_y)
                };
                let clear = self.boxes[child.0].style.clear;
                if clear != Clear::None {
                    start_y = self.clear_bottom(start_y, clear);
                }
                let (margin_x, margin_y) = self.find_float_position(
                    content_x,
                    content_width,
                    start_y,
                    outer_w,
                    outer_h,
                    child_float,
                );
                let target_x = margin_x + child_horizontal.edges.margin_left;
                let target_y = margin_y + child_mt;
                let delta_x = target_x - self.boxes[child.0].border_box.x;
                let delta_y = target_y - self.boxes[child.0].border_box.y;
                self.translate_inflow_subtree(child, delta_x, delta_y);
                self.floats.push(ActiveFloat {
                    side: child_float,
                    x: margin_x,
                    y: margin_y,
                    width: outer_w,
                    height: outer_h,
                });
                continue;
            }
            let child_horizontal =
                self.resolve_horizontal(child, content_width, child_cb.height, None, false, true)?;
            let border_x = content_x + child_horizontal.edges.margin_left;
            let (child_mt, child_mb) = self.vertical_margins(child, content_width);
            let mut child_horizontal = child_horizontal;
            child_horizontal.edges.margin_top = child_mt;
            child_horizontal.edges.margin_bottom = child_mb;
            let can_collapse_top = !is_bfc && border_top == 0.0 && padding_top == 0.0;
            let clear = self.boxes[child.0].style.clear;
            let mut tentative_y = if count == 0 {
                if can_collapse_top {
                    content_y
                } else {
                    content_y + child_mt
                }
            } else {
                prev_border_bottom + collapse_margins(prev_effective_bottom, child_mt)
            };
            if clear != Clear::None {
                tentative_y = self.clear_bottom(tentative_y, clear);
            }
            let info = self.layout_box_at(
                child,
                border_x,
                tentative_y,
                child_cb,
                child_horizontal,
                None,
                false,
            )?;
            let mut child_y = if count == 0 {
                first_border_x = border_x;
                first_effective_top = info.effective_top;
                if can_collapse_top {
                    content_y
                } else {
                    content_y + info.effective_top
                }
            } else {
                let gap = collapse_margins(prev_effective_bottom, info.effective_top);
                prev_border_bottom + gap
            };
            if clear != Clear::None {
                child_y = self.clear_bottom(child_y, clear);
            }
            let delta_y = child_y - self.boxes[child.0].border_box.y;
            if delta_y.abs() > f32::EPSILON {
                self.translate_inflow_subtree(child, 0.0, delta_y);
            }
            prev_border_bottom = child_y + self.boxes[child.0].border_box.height;
            prev_effective_bottom = info.effective_bottom;
            last_child = Some(child);
            count += 1;
        }
        let _ = first_border_x;
        let float_bottom = self.floats[float_start..]
            .iter()
            .map(|f| f.y + f.height)
            .fold(prev_border_bottom, f32::max);
        prev_border_bottom = prev_border_bottom.max(float_bottom);
        let height_auto = explicit_height.is_none();
        let can_collapse_bottom =
            !is_bfc && height_auto && border_bottom == 0.0 && padding_bottom == 0.0;
        let can_collapse_top = !is_bfc && border_top == 0.0 && padding_top == 0.0;
        if count == 0 && float_bottom <= content_y + f32::EPSILON {
            let border_v = box_edges_border.vertical() + box_padding.vertical();
            if !is_bfc && border_v == 0.0 && height_auto {
                let combined = collapse_margins(margin_top, margin_bottom);
                Ok((0.0, combined, combined, true))
            } else {
                Ok((0.0, margin_top, margin_bottom, false))
            }
        } else {
            let effective_top = if can_collapse_top {
                collapse_margins(margin_top, first_effective_top)
            } else {
                margin_top
            };
            let (natural_height, effective_bottom) = if can_collapse_bottom {
                (
                    (prev_border_bottom - content_y).max(0.0),
                    collapse_margins(margin_bottom, prev_effective_bottom),
                )
            } else {
                (
                    (prev_border_bottom - content_y + prev_effective_bottom).max(0.0),
                    margin_bottom,
                )
            };
            let _ = last_child;
            let _ = style;
            Ok((natural_height, effective_top, effective_bottom, false))
        }
    }

    fn find_float_position(
        &self,
        area_x: f32,
        area_width: f32,
        mut y: f32,
        width: f32,
        height: f32,
        side: Float,
    ) -> (f32, f32) {
        let area_right = area_x + area_width;
        for _ in 0..128 {
            let mut left = area_x;
            let mut right = area_right;
            let mut next_bottom: Option<f32> = None;
            for active in &self.floats {
                if active.y < y + height - 0.001 && active.y + active.height > y + 0.001 {
                    match active.side {
                        Float::Left => left = left.max(active.x + active.width),
                        Float::Right => right = right.min(active.x),
                        _ => {}
                    }
                    let bottom = active.y + active.height;
                    next_bottom =
                        Some(next_bottom.map_or(bottom, |current: f32| current.min(bottom)));
                }
            }
            if width > area_width {
                return (area_x, y);
            }
            let x = match side {
                Float::Right => right - width,
                _ => left,
            };
            let fits = x >= area_x - 0.01 && x + width <= area_right + 0.01 && right >= left - 0.01;
            if fits {
                return (x, y);
            }
            if let Some(next) = next_bottom
                && next > y + 0.001
            {
                y = next;
            } else {
                y += 1.0;
            }
        }
        (area_x, y)
    }

    fn clear_bottom(&self, mut y: f32, clear: Clear) -> f32 {
        for active in &self.floats {
            let matches = match clear {
                Clear::Left => active.side == Float::Left,
                Clear::Right => active.side == Float::Right,
                Clear::Both => active.side != Float::None,
                Clear::None => false,
            };
            if matches && active.y + active.height > y {
                y = active.y + active.height;
            }
        }
        y
    }

    fn line_area(&self, block_x: f32, block_width: f32, y: f32, extent: f32) -> (f32, f32) {
        let mut left = block_x;
        let mut right = block_x + block_width;
        for active in &self.floats {
            if active.y < y + extent - 0.001 && active.y + active.height > y + 0.001 {
                match active.side {
                    Float::Left => left = left.max(active.x + active.width),
                    Float::Right => right = right.min(active.x),
                    _ => {}
                }
            }
        }
        if right < left {
            right = left;
        }
        let width = (right - left).max(0.0);
        (left, width)
    }

    fn next_float_bottom(
        &self,
        block_x: f32,
        block_width: f32,
        y: f32,
        extent: f32,
    ) -> Option<f32> {
        let mut bottom: Option<f32> = None;
        for active in &self.floats {
            if active.y < y + extent - 0.001
                && active.y + active.height > y + 0.001
                && active.x < block_x + block_width
                && active.x + active.width > block_x
            {
                let candidate = active.y + active.height;
                bottom = Some(bottom.map_or(candidate, |current: f32| current.min(candidate)));
            }
        }
        bottom
    }

    fn ensure_line_width(
        &self,
        block_x: f32,
        block_width: f32,
        current_line_y: &mut f32,
        extent: f32,
        needed: f32,
    ) {
        for _ in 0..16 {
            let (_, width) = self.line_area(block_x, block_width, *current_line_y, extent);
            if width + 0.05 >= needed {
                return;
            }
            let Some(next) = self.next_float_bottom(block_x, block_width, *current_line_y, extent)
            else {
                return;
            };
            if next <= *current_line_y + 0.001 {
                return;
            }
            *current_line_y = next;
        }
    }

    pub(crate) fn establishes_bfc(&self, id: BoxId) -> bool {
        let layout_box = &self.boxes[id.0];
        let style = &layout_box.style;
        matches!(
            layout_box.kind,
            BoxKind::InlineBlock | BoxKind::Flex | BoxKind::Grid | BoxKind::GridFallback
        ) || style.overflow_x != Overflow::Visible
            || style.overflow_y != Overflow::Visible
            || matches!(style.position, Position::Absolute | Position::Fixed)
    }

    pub(crate) fn resolve_edges(&self, id: BoxId, cb_width: f32) -> BoxEdges {
        let style = &self.boxes[id.0].style;
        let margin = style.margin;
        let resolve_margin = |value: ComputedLengthPercentageAuto| match value {
            ComputedLengthPercentageAuto::Auto => (0.0, true),
            ComputedLengthPercentageAuto::Length(inner) => {
                (resolve_len_pct(inner, cb_width), false)
            }
        };
        let (mt, mt_auto) = resolve_margin(margin.top);
        let (mr, mr_auto) = resolve_margin(margin.right);
        let (mb, mb_auto) = resolve_margin(margin.bottom);
        let (ml, ml_auto) = resolve_margin(margin.left);
        let padding = Edges::new(
            resolve_len_pct(style.padding.top, cb_width),
            resolve_len_pct(style.padding.right, cb_width),
            resolve_len_pct(style.padding.bottom, cb_width),
            resolve_len_pct(style.padding.left, cb_width),
        );
        let border = Edges::new(
            style.border.top.width,
            style.border.right.width,
            style.border.bottom.width,
            style.border.left.width,
        );
        BoxEdges {
            margin_top: mt,
            margin_right: mr,
            margin_bottom: mb,
            margin_left: ml,
            margin_top_auto: mt_auto,
            margin_right_auto: mr_auto,
            margin_bottom_auto: mb_auto,
            margin_left_auto: ml_auto,
            border,
            padding,
        }
    }

    pub(crate) fn vertical_margins(&self, id: BoxId, cb_width: f32) -> (f32, f32) {
        let edges = self.resolve_edges(id, cb_width);
        (edges.margin_top, edges.margin_bottom)
    }

    fn is_replaced_tag(&self, id: BoxId) -> bool {
        matches!(
            self.boxes[id.0].tag.as_deref(),
            Some("img" | "input" | "textarea")
        )
    }

    fn replaced_size(&self, id: BoxId) -> Option<(f32, f32)> {
        let layout_box = &self.boxes[id.0];
        if !self.is_replaced_tag(id) {
            return None;
        }
        let node = layout_box.node?;
        self.image_sizes
            .get(&node)
            .map(|size| (size.width.max(1.0), size.height.max(1.0)))
    }

    fn replaced_ratio(&self, id: BoxId) -> Option<f32> {
        if let Some((width, height)) = self.replaced_size(id) {
            return Some(width / height);
        }
        let layout_box = &self.boxes[id.0];
        match (
            layout_box.replaced_attr_width,
            layout_box.replaced_attr_height,
        ) {
            (Some(width), Some(height)) if width > 0.0 && height > 0.0 => Some(width / height),
            _ => None,
        }
    }

    /// Resolves the replaced box content size, preserving the intrinsic (or
    /// HTML attribute) aspect ratio whenever at least one CSS side is `auto`.
    pub(crate) fn resolve_replaced(
        &self,
        id: BoxId,
        cb_width: f32,
        cb_height: Option<f32>,
        forced_content_width: Option<f32>,
    ) -> Option<(f32, f32)> {
        let layout_box = &self.boxes[id.0];
        if !self.is_replaced_tag(id) {
            return None;
        }
        let style = &layout_box.style;
        let edges = self.resolve_edges(id, cb_width);
        let chrome_h = edges.border.horizontal() + edges.padding.horizontal();
        let chrome_v = edges.border.vertical() + edges.padding.vertical();
        let natural = self.replaced_size(id);
        let attr_width = layout_box.replaced_attr_width;
        let attr_height = layout_box.replaced_attr_height;
        let ratio = self.replaced_ratio(id);
        let box_sizing = style.box_sizing;
        let resolve_css =
            |value: ComputedLengthPercentageAuto, base: Option<f32>, chrome: f32| -> Option<f32> {
                let total = match value {
                    ComputedLengthPercentageAuto::Auto => return None,
                    ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(px)) => px,
                    ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Percent(
                        pct,
                    )) => base? * pct / 100.0,
                };
                Some(match box_sizing {
                    BoxSizing::ContentBox => total.max(0.0),
                    BoxSizing::BorderBox => (total - chrome).max(0.0),
                })
            };
        let css_width = resolve_css(style.width, Some(cb_width), chrome_h);
        let css_height = resolve_css(style.height, cb_height, chrome_v);
        let (width_explicit, raw_width) = if let Some(forced) = forced_content_width {
            (true, forced.max(0.0))
        } else if let Some(width) = css_width {
            (true, width)
        } else {
            (false, 0.0)
        };
        let (height_explicit, raw_height) = match css_height {
            Some(height) => (true, height),
            None => (false, 0.0),
        };
        let (mut content_width, mut content_height, preserve_ratio) =
            match (width_explicit, height_explicit) {
                (true, true) => (raw_width, raw_height, false),
                (true, false) => {
                    let height = ratio.map_or(0.0, |ratio| raw_width / ratio);
                    (raw_width, height, true)
                }
                (false, true) => {
                    let width = ratio.map_or_else(
                        || natural.map_or(0.0, |(width, _)| width),
                        |ratio| raw_height * ratio,
                    );
                    (width, raw_height, true)
                }
                (false, false) => {
                    if let (Some(width), Some(height)) = (attr_width, attr_height) {
                        (width, height, ratio.is_some())
                    } else if let Some((width, height)) = natural {
                        (width, height, true)
                    } else if let Some(width) = attr_width {
                        let height = ratio.map_or(0.0, |ratio| width / ratio);
                        (width, height, true)
                    } else {
                        let height = attr_height?;
                        let width = ratio.map_or(0.0, |ratio| height * ratio);
                        (width, height, true)
                    }
                }
            };
        let max_width =
            resolve_constraint_content(style.max_width, Some(cb_width), box_sizing, chrome_h);
        let min_width =
            resolve_constraint_content(style.min_width, Some(cb_width), box_sizing, chrome_h);
        let max_height =
            resolve_constraint_content(style.max_height, cb_height, box_sizing, chrome_v);
        let min_height =
            resolve_constraint_content(style.min_height, cb_height, box_sizing, chrome_v);
        let clamp_width = |width: f32| {
            let mut value = width.max(0.0);
            if let Some(maximum) = max_width {
                value = value.min(maximum);
            }
            if let Some(minimum) = min_width {
                value = value.max(minimum);
            }
            value
        };
        let clamp_height = |height: f32| {
            let mut value = height.max(0.0);
            if let Some(maximum) = max_height {
                value = value.min(maximum);
            }
            if let Some(minimum) = min_height {
                value = value.max(minimum);
            }
            value
        };
        if preserve_ratio && let Some(ratio) = ratio.filter(|ratio| *ratio > 0.0) {
            for _ in 0..2 {
                content_width = clamp_width(content_width);
                content_height = content_width / ratio;
                let clamped_height = clamp_height(content_height);
                if (clamped_height - content_height).abs() > f32::EPSILON {
                    content_height = clamped_height;
                    content_width = content_height * ratio;
                }
            }
            content_width = clamp_width(content_width);
            content_height = content_width / ratio;
        } else {
            content_width = clamp_width(content_width);
            content_height = clamp_height(content_height);
        }
        Some((content_width.max(0.0), content_height.max(0.0)))
    }

    pub(crate) fn resolve_horizontal(
        &self,
        id: BoxId,
        cb_width: f32,
        cb_height: Option<f32>,
        forced_content_width: Option<f32>,
        shrink_to_fit: bool,
        allow_auto_margin_center: bool,
    ) -> Result<Horizontal, LayoutError> {
        let style = &self.boxes[id.0].style;
        let mut edges = self.resolve_edges(id, cb_width);
        let chrome_h = edges.border.horizontal() + edges.padding.horizontal();
        let replaced = self.resolve_replaced(id, cb_width, cb_height, forced_content_width);
        let (mut content_width, mut border_box_width, mut width_was_auto) =
            if let Some((width, _)) = replaced {
                let width = width.max(0.0);
                (width, width + chrome_h, false)
            } else if let Some(forced) = forced_content_width {
                let content = forced.max(0.0);
                (content, content + chrome_h, false)
            } else {
                match style.width {
                    ComputedLengthPercentageAuto::Auto => {
                        if shrink_to_fit {
                            let (min_main, max_main) = self.intrinsic_widths(id, cb_width);
                            let available =
                                (cb_width - edges.margin_left - edges.margin_right - chrome_h)
                                    .max(0.0);
                            let preferred = max_main.max(min_main);
                            let content = preferred.min(available.max(min_main)).max(0.0);
                            (content, content + chrome_h, true)
                        } else {
                            let available =
                                (cb_width - edges.margin_left - edges.margin_right - chrome_h)
                                    .max(0.0);
                            (available, available + chrome_h, true)
                        }
                    }
                    ComputedLengthPercentageAuto::Length(inner) => {
                        let total = resolve_len_pct(inner, cb_width).max(0.0);
                        let border_box = if style.box_sizing == BoxSizing::BorderBox {
                            total.max(chrome_h)
                        } else {
                            total + chrome_h
                        };
                        ((border_box - chrome_h).max(0.0), border_box, false)
                    }
                }
            };
        if replaced.is_none() {
            let max_width = resolve_constraint_content(
                style.max_width,
                Some(cb_width),
                style.box_sizing,
                chrome_h,
            );
            let min_width = resolve_constraint_content(
                style.min_width,
                Some(cb_width),
                style.box_sizing,
                chrome_h,
            );
            let mut constrained = false;
            if let Some(maximum) = max_width
                && content_width > maximum
            {
                content_width = maximum;
                constrained = true;
            }
            if let Some(minimum) = min_width
                && content_width < minimum
            {
                content_width = minimum;
                constrained = true;
            }
            if constrained && width_was_auto {
                width_was_auto = false;
            }
            border_box_width = content_width + chrome_h;
        }
        let mut margin_left = edges.margin_left;
        let mut margin_right = edges.margin_right;
        if allow_auto_margin_center && !width_was_auto {
            if edges.margin_left_auto && edges.margin_right_auto {
                let remaining = cb_width - border_box_width - margin_left - margin_right;
                if remaining > 0.0 {
                    margin_left = remaining / 2.0;
                    margin_right = remaining / 2.0;
                }
            } else if edges.margin_left_auto {
                let remaining = cb_width - border_box_width - margin_right;
                if remaining > 0.0 {
                    margin_left = remaining;
                }
            } else if edges.margin_right_auto {
                let remaining = cb_width - border_box_width - margin_left;
                if remaining > 0.0 {
                    margin_right = remaining;
                }
            }
        }
        edges.margin_left = margin_left;
        edges.margin_right = margin_right;
        Ok(Horizontal {
            edges,
            content_width,
            border_box_width,
        })
    }

    pub(crate) fn intrinsic_widths(&self, id: BoxId, cb_width: f32) -> (f32, f32) {
        let layout_box = &self.boxes[id.0];
        match layout_box.kind {
            BoxKind::Text => {
                let text = layout_box.text.as_deref().unwrap_or("");
                let style = &layout_box.style;
                let flattened = text.replace(['\n', '\t'], " ");
                let collapsed = match style.white_space {
                    WhiteSpace::Pre | WhiteSpace::PreWrap => flattened,
                    _ if text.trim().is_empty() => {
                        let parent_is_flex = layout_box
                            .parent
                            .is_some_and(|parent| self.boxes[parent.0].kind == BoxKind::Flex);
                        if parent_is_flex {
                            String::new()
                        } else {
                            " ".to_string()
                        }
                    }
                    _ => {
                        let mut out = String::new();
                        let mut in_whitespace = false;
                        for ch in flattened.chars() {
                            if ch.is_whitespace() {
                                if !in_whitespace {
                                    out.push(' ');
                                    in_whitespace = true;
                                }
                            } else {
                                out.push(ch);
                                in_whitespace = false;
                            }
                        }
                        out
                    }
                };
                let full = self.metrics.text_width(&collapsed, style);
                let min = match style.white_space {
                    WhiteSpace::Pre | WhiteSpace::PreWrap => text
                        .split('\n')
                        .map(|line| self.metrics.text_width(line, style))
                        .fold(0.0_f32, f32::max),
                    _ => text
                        .split_whitespace()
                        .map(|word| self.metrics.text_width(word, style))
                        .fold(0.0_f32, f32::max),
                };
                (min, full)
            }
            BoxKind::Inline
            | BoxKind::InlineBlock
            | BoxKind::Block
            | BoxKind::AnonymousBlock
            | BoxKind::Flex
            | BoxKind::Grid
            | BoxKind::GridFallback => {
                let style = &layout_box.style;
                if self.is_replaced_tag(id) {
                    let width = layout_box
                        .replaced_attr_width
                        .or_else(|| self.replaced_size(id).map(|(width, _)| width));
                    if let Some(width) = width {
                        if let ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(
                            px,
                        )) = style.width
                        {
                            return (px.max(0.0), px.max(0.0));
                        }
                        return (width, width);
                    }
                }
                let edges = self.resolve_edges(id, cb_width);
                let chrome = edges.border.horizontal() + edges.padding.horizontal();
                if let ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(px)) =
                    style.width
                {
                    let content = if style.box_sizing == BoxSizing::BorderBox {
                        (px - chrome).max(0.0)
                    } else {
                        px.max(0.0)
                    };
                    return (content, content);
                }
                let flex_row = layout_box.kind == BoxKind::Flex
                    && matches!(
                        style.flex_direction,
                        FlexDirection::Row | FlexDirection::RowReverse
                    );
                let mut max_width = 0.0_f32;
                let mut min_width = 0.0_f32;
                let mut inline_sum = 0.0_f32;
                let mut inline_min = 0.0_f32;
                let mut flex_sum_max = 0.0_f32;
                let mut flex_sum_min = 0.0_f32;
                let mut flex_count = 0usize;
                for child in &layout_box.children {
                    if self.boxes[child.0].out_of_flow {
                        continue;
                    }
                    let (child_min, child_max) = self.intrinsic_widths(*child, cb_width);
                    let child_box = &self.boxes[child.0];
                    let child_edges = self.resolve_edges(*child, cb_width);
                    let child_chrome =
                        child_edges.border.horizontal() + child_edges.padding.horizontal();
                    let child_margins = child_edges.margin_left + child_edges.margin_right;
                    let child_outer_max = child_max + child_chrome + child_margins;
                    let child_outer_min = child_min + child_chrome + child_margins;
                    if flex_row {
                        flex_sum_max += child_outer_max;
                        flex_sum_min += child_outer_min;
                        flex_count += 1;
                    } else if matches!(
                        child_box.kind,
                        BoxKind::Inline | BoxKind::InlineBlock | BoxKind::Text
                    ) {
                        inline_sum += child_outer_max;
                        inline_min = inline_min.max(child_outer_min);
                    } else {
                        max_width = max_width.max(child_outer_max);
                        min_width = min_width.max(child_outer_min);
                    }
                }
                if flex_row {
                    let gaps = style.column_gap * flex_count.saturating_sub(1) as f32;
                    return (flex_sum_min + gaps, flex_sum_max + gaps);
                }
                max_width = max_width.max(inline_sum);
                min_width = min_width.max(inline_min);
                (min_width, max_width.max(min_width))
            }
        }
    }

    // ----- Inline formatting -----

    fn layout_inline_context(
        &mut self,
        block_id: BoxId,
        x: f32,
        y: f32,
        width: f32,
        cb: ContainingBlock,
    ) -> Result<f32, LayoutError> {
        let block_style = self.boxes[block_id.0].style.clone();
        let children = self.boxes[block_id.0].children.clone();
        let mut pieces = Vec::new();
        let mut state = InlineBuildState {
            last_collapsible_space: true,
        };
        let table_cell_widths = self.compute_table_cell_widths(&children, cb, width)?;
        for child in &children {
            if self.boxes[child.0].out_of_flow {
                self.boxes[child.0].static_position = Point::new(x, y);
                continue;
            }
            self.flatten_inline(
                *child,
                cb,
                width,
                &mut pieces,
                &mut state,
                &table_cell_widths,
            )?;
        }
        let available_width = width.max(0.0);
        let mut lines: Vec<LineBox> = Vec::new();
        let mut placed: Vec<PlacedItem> = Vec::new();
        let mut line_width = 0.0_f32;
        let mut pending_space: Option<(BoxId, String, f32, f32)> = None;
        let mut current_line_y = y;
        let strut_height = self.metrics.line_height(&block_style);
        let wrap_allowed = !matches!(
            block_style.white_space,
            WhiteSpace::NoWrap | WhiteSpace::Pre
        );
        let mut justify_reported = false;
        for piece in pieces {
            match piece {
                InlinePiece::Break => {
                    pending_space = None;
                    finish_line(
                        self,
                        block_id,
                        &block_style,
                        x,
                        available_width,
                        &mut current_line_y,
                        strut_height,
                        &mut placed,
                        &mut line_width,
                        &mut lines,
                        true,
                        &mut justify_reported,
                    );
                }
                InlinePiece::Space {
                    box_id,
                    width: space_width,
                    line_height,
                    collapsible,
                    text,
                } => {
                    if collapsible {
                        if !placed.is_empty() || pending_space.is_some() {
                            pending_space = Some((box_id, text, space_width, line_height));
                        }
                    } else {
                        pending_space = None;
                        placed.push(PlacedItem::Text {
                            box_id,
                            text,
                            width: space_width,
                            line_height,
                        });
                        line_width += space_width;
                    }
                }
                InlinePiece::Word {
                    box_id,
                    text,
                    width: word_width,
                    line_height,
                } => {
                    let extra_space = pending_space.as_ref().map_or(0.0, |space| space.2);
                    let mut line_limit = self
                        .line_area(x, available_width, current_line_y, strut_height)
                        .1;
                    if wrap_allowed && placed.is_empty() && word_width > line_limit + 0.05 {
                        self.ensure_line_width(
                            x,
                            available_width,
                            &mut current_line_y,
                            strut_height,
                            word_width,
                        );
                        line_limit = self
                            .line_area(x, available_width, current_line_y, strut_height)
                            .1;
                    }
                    if wrap_allowed
                        && !placed.is_empty()
                        && line_width + extra_space + word_width > line_limit + 0.05
                    {
                        pending_space = None;
                        finish_line(
                            self,
                            block_id,
                            &block_style,
                            x,
                            available_width,
                            &mut current_line_y,
                            strut_height,
                            &mut placed,
                            &mut line_width,
                            &mut lines,
                            false,
                            &mut justify_reported,
                        );
                    }
                    if let Some((space_box, space_text, space_width, space_lh)) =
                        pending_space.take()
                        && !placed.is_empty()
                    {
                        placed.push(PlacedItem::Text {
                            box_id: space_box,
                            text: space_text,
                            width: space_width,
                            line_height: space_lh,
                        });
                        line_width += space_width;
                    }
                    placed.push(PlacedItem::Text {
                        box_id,
                        text,
                        width: word_width,
                        line_height,
                    });
                    line_width += word_width;
                }
                InlinePiece::Edge {
                    box_id,
                    width: edge_width,
                    line_height,
                } => {
                    let _ = line_height;
                    if let Some((space_box, space_text, space_width, space_lh)) =
                        pending_space.take()
                        && !placed.is_empty()
                    {
                        placed.push(PlacedItem::Text {
                            box_id: space_box,
                            text: space_text,
                            width: space_width,
                            line_height: space_lh,
                        });
                        line_width += space_width;
                    }
                    placed.push(PlacedItem::Edge {
                        box_id,
                        width: edge_width,
                    });
                    line_width += edge_width;
                }
                InlinePiece::Atomic {
                    box_id,
                    outer_width,
                    outer_height,
                    margin_left,
                    margin_top,
                } => {
                    let extra_space = pending_space.as_ref().map_or(0.0, |space| space.2);
                    let mut line_limit = self
                        .line_area(x, available_width, current_line_y, strut_height)
                        .1;
                    if wrap_allowed && placed.is_empty() && outer_width > line_limit + 0.05 {
                        self.ensure_line_width(
                            x,
                            available_width,
                            &mut current_line_y,
                            strut_height,
                            outer_width,
                        );
                        line_limit = self
                            .line_area(x, available_width, current_line_y, strut_height)
                            .1;
                    }
                    if wrap_allowed
                        && !placed.is_empty()
                        && line_width + extra_space + outer_width > line_limit + 0.05
                    {
                        pending_space = None;
                        finish_line(
                            self,
                            block_id,
                            &block_style,
                            x,
                            available_width,
                            &mut current_line_y,
                            strut_height,
                            &mut placed,
                            &mut line_width,
                            &mut lines,
                            false,
                            &mut justify_reported,
                        );
                    }
                    if let Some((space_box, space_text, space_width, space_lh)) =
                        pending_space.take()
                        && !placed.is_empty()
                    {
                        placed.push(PlacedItem::Text {
                            box_id: space_box,
                            text: space_text,
                            width: space_width,
                            line_height: space_lh,
                        });
                        line_width += space_width;
                    }
                    placed.push(PlacedItem::Atomic {
                        box_id,
                        outer_width,
                        outer_height,
                        margin_left,
                        margin_top,
                    });
                    line_width += outer_width;
                }
            }
        }
        finish_line(
            self,
            block_id,
            &block_style,
            x,
            available_width,
            &mut current_line_y,
            strut_height,
            &mut placed,
            &mut line_width,
            &mut lines,
            false,
            &mut justify_reported,
        );
        let height = current_line_y - y;
        self.boxes[block_id.0].lines = lines;
        self.finalize_inline_boxes(block_id);
        Ok(height)
    }

    fn compute_table_cell_widths(
        &self,
        children: &[BoxId],
        cb: ContainingBlock,
        available_width: f32,
    ) -> Result<HashMap<BoxId, f32>, LayoutError> {
        let mut result = HashMap::new();
        let cells: Vec<BoxId> = children
            .iter()
            .copied()
            .filter(|id| {
                let layout_box = &self.boxes[id.0];
                layout_box.kind == BoxKind::InlineBlock
                    && layout_box.tag.as_deref().is_some_and(|tag| {
                        tag.eq_ignore_ascii_case("td") || tag.eq_ignore_ascii_case("th")
                    })
            })
            .collect();
        if cells.is_empty() {
            return Ok(result);
        }
        if cells.len() == 1 {
            let id = cells[0];
            let is_auto = matches!(
                self.boxes[id.0].style.width,
                ComputedLengthPercentageAuto::Auto
            );
            if is_auto {
                let horizontal =
                    self.resolve_horizontal(id, available_width, cb.height, None, true, false)?;
                let margins = horizontal.edges.margin_left + horizontal.edges.margin_right;
                let chrome = horizontal.border_box_width - horizontal.content_width;
                let (min_content, _) = self.intrinsic_widths(id, available_width);
                let min_border = (min_content + chrome).max(0.0);
                let target_border = (available_width - margins).max(min_border);
                result.insert(id, target_border);
            }
            return Ok(result);
        }
        let mut fixed_total = 0.0f32;
        let mut autos: Vec<(BoxId, f32, f32, f32, f32)> = Vec::new();
        for id in cells {
            let horizontal =
                self.resolve_horizontal(id, available_width, cb.height, None, true, false)?;
            let margins = horizontal.edges.margin_left + horizontal.edges.margin_right;
            let chrome = horizontal.border_box_width - horizontal.content_width;
            let outer = horizontal.border_box_width + margins;
            let is_auto = matches!(
                self.boxes[id.0].style.width,
                ComputedLengthPercentageAuto::Auto
            );
            if is_auto {
                let (min_content, _) = self.intrinsic_widths(id, available_width);
                let min_border = (min_content + chrome).max(0.0);
                autos.push((id, outer, margins, chrome, min_border));
            } else {
                fixed_total += outer;
            }
        }
        if autos.is_empty() {
            return Ok(result);
        }
        let auto_natural: f32 = autos.iter().map(|entry| entry.1).sum();
        let leftover = available_width - fixed_total - auto_natural;
        if leftover <= 0.0 {
            return Ok(result);
        }
        let weights: Vec<f32> = autos
            .iter()
            .map(|entry| {
                let natural = entry.1.max(0.0);
                (natural * natural).max(1.0)
            })
            .collect();
        let total_weight: f32 = weights.iter().sum();
        if total_weight <= 0.0 {
            return Ok(result);
        }
        for (index, (id, natural, margins, _chrome, min_border)) in autos.into_iter().enumerate() {
            let extra = leftover * weights[index] / total_weight;
            let target_border = (natural + extra - margins).max(min_border);
            result.insert(id, target_border);
        }
        Ok(result)
    }

    #[allow(clippy::too_many_arguments)]
    fn flatten_inline(
        &mut self,
        id: BoxId,
        cb: ContainingBlock,
        available_width: f32,
        pieces: &mut Vec<InlinePiece>,
        state: &mut InlineBuildState,
        table_cell_widths: &HashMap<BoxId, f32>,
    ) -> Result<(), LayoutError> {
        let kind = self.boxes[id.0].kind;
        let style = self.boxes[id.0].style.clone();
        match kind {
            BoxKind::Text => {
                let text = self.boxes[id.0].text.clone().unwrap_or_default();
                let line_height = self.metrics.line_height(&style);
                let mut word = String::new();
                let mut chars = text.chars().peekable();
                let collapse = matches!(
                    style.white_space,
                    WhiteSpace::Normal | WhiteSpace::NoWrap | WhiteSpace::PreLine
                );
                let preserve_spaces =
                    matches!(style.white_space, WhiteSpace::Pre | WhiteSpace::PreWrap);
                let preserve_newlines = matches!(
                    style.white_space,
                    WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::PreLine
                );
                while let Some(ch) = chars.next() {
                    if ch == '\r' {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        if preserve_newlines {
                            flush_word(pieces, &mut word, id, &style, self.metrics, line_height);
                            pieces.push(InlinePiece::Break);
                            state.last_collapsible_space = true;
                        }
                        continue;
                    }
                    if ch == '\n' {
                        if preserve_newlines {
                            flush_word(pieces, &mut word, id, &style, self.metrics, line_height);
                            pieces.push(InlinePiece::Break);
                            state.last_collapsible_space = true;
                        } else if collapse && !state.last_collapsible_space {
                            flush_word(pieces, &mut word, id, &style, self.metrics, line_height);
                            state.last_collapsible_space = true;
                            // In normal/nowrap modes newline is a collapsible space.
                            pieces.push(InlinePiece::Space {
                                box_id: id,
                                width: self.metrics.text_width(" ", &style),
                                line_height,
                                collapsible: true,
                                text: " ".to_string(),
                            });
                        }
                        continue;
                    }
                    if ch.is_ascii_whitespace() {
                        if preserve_spaces {
                            flush_word(pieces, &mut word, id, &style, self.metrics, line_height);
                            let space_text = " ";
                            pieces.push(InlinePiece::Space {
                                box_id: id,
                                width: self.metrics.text_width(space_text, &style),
                                line_height,
                                collapsible: false,
                                text: space_text.to_string(),
                            });
                            state.last_collapsible_space = false;
                        } else if collapse && !state.last_collapsible_space {
                            flush_word(pieces, &mut word, id, &style, self.metrics, line_height);
                            state.last_collapsible_space = true;
                            pieces.push(InlinePiece::Space {
                                box_id: id,
                                width: self.metrics.text_width(" ", &style),
                                line_height,
                                collapsible: true,
                                text: " ".to_string(),
                            });
                        }
                    } else {
                        state.last_collapsible_space = false;
                        word.push(ch);
                    }
                }
                flush_word(pieces, &mut word, id, &style, self.metrics, line_height);
            }
            BoxKind::Inline => {
                let edges = self.resolve_edges(id, cb.width);
                let line_height = self.metrics.line_height(&style);
                let prefix = edges.margin_left + edges.border.left + edges.padding.left;
                if prefix > 0.0 {
                    pieces.push(InlinePiece::Edge {
                        box_id: id,
                        width: prefix,
                        line_height,
                    });
                }
                let children = self.boxes[id.0].children.clone();
                for child in children {
                    if self.boxes[child.0].out_of_flow {
                        continue;
                    }
                    self.flatten_inline(
                        child,
                        cb,
                        available_width,
                        pieces,
                        state,
                        table_cell_widths,
                    )?;
                }
                let suffix = edges.padding.right + edges.border.right + edges.margin_right;
                if suffix > 0.0 {
                    pieces.push(InlinePiece::Edge {
                        box_id: id,
                        width: suffix,
                        line_height,
                    });
                }
            }
            BoxKind::InlineBlock
            | BoxKind::Block
            | BoxKind::Flex
            | BoxKind::Grid
            | BoxKind::GridFallback => {
                let forced_content_width = table_cell_widths.get(&id).map(|target_border| {
                    let edges = self.resolve_edges(id, available_width);
                    let chrome = edges.border.horizontal() + edges.padding.horizontal();
                    (target_border - chrome).max(0.0)
                });
                let shrink_to_fit = forced_content_width.is_none();
                let horizontal = self.resolve_horizontal(
                    id,
                    available_width,
                    cb.height,
                    forced_content_width,
                    shrink_to_fit,
                    false,
                )?;
                let child_cb = ContainingBlock {
                    x: 0.0,
                    y: 0.0,
                    width: available_width,
                    height: cb.height,
                };
                self.layout_box_at(id, 0.0, 0.0, child_cb, horizontal, None, false)?;
                let border_box_width = self.boxes[id.0].border_box.width;
                let border_box_height = self.boxes[id.0].border_box.height;
                let margin_left = horizontal.edges.margin_left;
                let margin_right = horizontal.edges.margin_right;
                let margin_top = self.vertical_margins(id, available_width).0;
                let margin_bottom = self.vertical_margins(id, available_width).1;
                pieces.push(InlinePiece::Atomic {
                    box_id: id,
                    outer_width: margin_left + border_box_width + margin_right,
                    outer_height: margin_top + border_box_height + margin_bottom,
                    margin_left,
                    margin_top,
                });
            }
            _ => {}
        }
        Ok(())
    }

    fn finalize_inline_boxes(&mut self, block_id: BoxId) {
        let children = self.boxes[block_id.0].children.clone();
        for child in children {
            if self.boxes[child.0].out_of_flow {
                continue;
            }
            self.finalize_inline_box(block_id, child);
        }
    }

    fn finalize_inline_box(&mut self, block_id: BoxId, id: BoxId) {
        let kind = self.boxes[id.0].kind;
        if matches!(
            kind,
            BoxKind::InlineBlock
                | BoxKind::Block
                | BoxKind::Flex
                | BoxKind::Grid
                | BoxKind::GridFallback
        ) {
            return;
        }
        let children = self.boxes[id.0].children.clone();
        for child in children {
            if !self.boxes[child.0].out_of_flow {
                self.finalize_inline_box(block_id, child);
            }
        }
        let mut rect: Option<Rect> = None;
        for line in &self.boxes[block_id.0].lines {
            for fragment in &line.fragments {
                if fragment.box_id == id {
                    rect = Some(match rect {
                        Some(current) => current.union(fragment.rect),
                        None => fragment.rect,
                    });
                }
            }
        }
        if kind == BoxKind::Inline {
            for child in &self.boxes[id.0].children {
                if self.boxes[child.0].out_of_flow {
                    continue;
                }
                let child_rect = self.boxes[child.0].border_box;
                if child_rect.width > 0.0 || child_rect.height > 0.0 {
                    rect = Some(match rect {
                        Some(current) => current.union(child_rect),
                        None => child_rect,
                    });
                }
            }
        }
        if let Some(rect) = rect {
            let edges = self.resolve_edges(id, self.viewport.width);
            let padding_box = Rect::new(rect.x, rect.y, rect.width, rect.height);
            let border_box = Rect::new(
                padding_box.x - edges.padding.left,
                padding_box.y,
                padding_box.width + edges.padding.horizontal(),
                padding_box.height,
            );
            let layout_box = &mut self.boxes[id.0];
            layout_box.border_box = border_box;
            layout_box.padding_box = padding_box;
            layout_box.content_box = padding_box;
            layout_box.border = edges.border;
            layout_box.padding = edges.padding;
            layout_box.margin = Edges::new(
                edges.margin_top,
                edges.margin_right,
                edges.margin_bottom,
                edges.margin_left,
            );
        }
    }

    // ----- Translations and scroll helpers -----

    pub(crate) fn translate_inflow_subtree(&mut self, id: BoxId, dx: f32, dy: f32) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let children = self.boxes[id.0].children.clone();
        {
            let layout_box = &mut self.boxes[id.0];
            layout_box.border_box = layout_box.border_box.translated(dx, dy);
            layout_box.padding_box = layout_box.padding_box.translated(dx, dy);
            layout_box.content_box = layout_box.content_box.translated(dx, dy);
            layout_box.static_position.x += dx;
            layout_box.static_position.y += dy;
            if let Some(clip) = &mut layout_box.clip_rect {
                *clip = clip.translated(dx, dy);
            }
            for line in &mut layout_box.lines {
                line.rect = line.rect.translated(dx, dy);
                line.baseline += dy;
                for fragment in &mut line.fragments {
                    fragment.rect = fragment.rect.translated(dx, dy);
                    fragment.baseline += dy;
                }
            }
        }
        for child in children {
            if self.boxes[child.0].out_of_flow {
                self.boxes[child.0].static_position.x += dx;
                self.boxes[child.0].static_position.y += dy;
            } else {
                self.translate_inflow_subtree(child, dx, dy);
            }
        }
    }

    fn apply_relative_offsets(&mut self) {
        let Some(root) = self.root else {
            return;
        };
        let mut order = Vec::new();
        self.collect_preorder(root, &mut order);
        for id in order {
            if self.boxes[id.0].out_of_flow
                || matches!(
                    self.boxes[id.0].kind,
                    BoxKind::Text | BoxKind::AnonymousBlock
                )
                || self.boxes[id.0].node.is_none()
                || self.boxes[id.0].style.position != Position::Relative
            {
                continue;
            }
            let cb = self.relative_containing_block(id);
            let style = self.boxes[id.0].style.clone();
            let left = resolve_lpa(style.inset.left, cb.width);
            let right = resolve_lpa(style.inset.right, cb.width);
            let top = resolve_lpa(style.inset.top, cb.height);
            let bottom = resolve_lpa(style.inset.bottom, cb.height);
            let dx = left.unwrap_or_else(|| right.map_or(0.0, |value| -value));
            let dy = top.unwrap_or_else(|| bottom.map_or(0.0, |value| -value));
            self.translate_inflow_subtree(id, dx, dy);
        }
    }

    fn relative_containing_block(&self, id: BoxId) -> Size {
        let mut current = self.boxes[id.0].parent;
        while let Some(parent) = current {
            let parent_box = &self.boxes[parent.0];
            if !matches!(
                parent_box.kind,
                BoxKind::Inline | BoxKind::Text | BoxKind::AnonymousBlock
            ) {
                return Size::new(parent_box.content_box.width, parent_box.content_box.height);
            }
            current = parent_box.parent;
        }
        Size::new(self.viewport.width, self.viewport.height)
    }

    pub(crate) fn collect_preorder(&self, id: BoxId, out: &mut Vec<BoxId>) {
        out.push(id);
        for child in &self.boxes[id.0].children {
            self.collect_preorder(*child, out);
        }
    }

    fn apply_sticky_offsets(&mut self) {
        let Some(root) = self.root else {
            return;
        };
        let mut order = Vec::new();
        self.collect_preorder(root, &mut order);
        for id in order {
            let layout_box = &self.boxes[id.0];
            if layout_box.out_of_flow
                || matches!(layout_box.kind, BoxKind::Text | BoxKind::AnonymousBlock)
                || layout_box.node.is_none()
                || layout_box.style.position != Position::Sticky
            {
                continue;
            }
            let rect = layout_box.border_box;
            if rect.width <= 0.0 && rect.height <= 0.0 {
                continue;
            }
            let style = layout_box.style.clone();
            let cb = self.relative_containing_block(id);
            let left_inset = resolve_lpa(style.inset.left, cb.width);
            let right_inset = resolve_lpa(style.inset.right, cb.width);
            let top_inset = resolve_lpa(style.inset.top, cb.height);
            let bottom_inset = resolve_lpa(style.inset.bottom, cb.height);

            // Sticky offsets are relative to the nearest scrollport, or the
            // viewport when no ancestor clips/scrolls.
            let mut scrollport = Rect::new(0.0, 0.0, self.viewport.width, self.viewport.height);
            let mut ancestor = self.boxes[id.0].parent;
            while let Some(parent_id) = ancestor {
                let parent = &self.boxes[parent_id.0];
                if !matches!(parent.kind, BoxKind::Inline | BoxKind::Text)
                    && (parent.overflow_x != Overflow::Visible
                        || parent.overflow_y != Overflow::Visible)
                {
                    scrollport = parent.padding_box;
                    break;
                }
                ancestor = parent.parent;
            }

            // Constraint rectangle: the content box of the nearest block
            // container ancestor. The sticky box may not leave it.
            let mut containing = None;
            let mut block_ancestor = self.boxes[id.0].parent;
            while let Some(parent_id) = block_ancestor {
                let parent = &self.boxes[parent_id.0];
                if !matches!(parent.kind, BoxKind::Inline | BoxKind::Text) {
                    containing = Some(parent.content_box);
                    break;
                }
                block_ancestor = parent.parent;
            }
            let containing = containing
                .unwrap_or_else(|| Rect::new(0.0, 0.0, self.viewport.width, self.viewport.height));

            let mut dx = 0.0_f32;
            let mut dy = 0.0_f32;
            if let Some(top) = top_inset {
                let threshold = scrollport.y + top;
                if rect.y < threshold {
                    dy = threshold - rect.y;
                }
            } else if let Some(bottom) = bottom_inset {
                let threshold = scrollport.bottom() - bottom;
                if rect.bottom() > threshold {
                    dy = threshold - rect.bottom();
                }
            }
            if let Some(left) = left_inset {
                let threshold = scrollport.x + left;
                if rect.x < threshold {
                    dx = threshold - rect.x;
                }
            } else if let Some(right) = right_inset {
                let threshold = scrollport.right() - right;
                if rect.right() > threshold {
                    dx = threshold - rect.right();
                }
            }

            if dy != 0.0 {
                let min_y = containing.y;
                let max_y = containing.bottom() - rect.height;
                let target_y = (rect.y + dy).clamp(min_y.min(max_y), min_y.max(max_y));
                dy = target_y - rect.y;
            }
            if dx != 0.0 {
                let min_x = containing.x;
                let max_x = containing.right() - rect.width;
                let target_x = (rect.x + dx).clamp(min_x.min(max_x), min_x.max(max_x));
                dx = target_x - rect.x;
            }
            if dx != 0.0 || dy != 0.0 {
                self.translate_inflow_subtree(id, dx, dy);
            }
        }
    }

    pub(crate) fn apply_scroll_offsets(&mut self) {
        let ids: Vec<BoxId> = self.boxes.iter().map(|b| b.id).collect();
        for id in ids {
            let Some(node) = self.boxes[id.0].node else {
                continue;
            };
            let Some(requested) = self.scroll_offsets.get(&node).copied() else {
                continue;
            };
            if !self.boxes[id.0].scrollable() {
                continue;
            }
            let x = requested.x.clamp(0.0, self.boxes[id.0].scroll_max_x);
            let y = requested.y.clamp(0.0, self.boxes[id.0].scroll_max_y);
            self.boxes[id.0].scroll_offset = Point::new(x, y);
            if x != 0.0 || y != 0.0 {
                let children = self.boxes[id.0].children.clone();
                for child in children {
                    self.translate_scrolled(child, -x, -y);
                }
            }
        }
    }

    fn translate_scrolled(&mut self, id: BoxId, dx: f32, dy: f32) {
        if self.is_fixed_box(id) {
            return;
        }
        let children = self.boxes[id.0].children.clone();
        {
            let layout_box = &mut self.boxes[id.0];
            layout_box.border_box = layout_box.border_box.translated(dx, dy);
            layout_box.padding_box = layout_box.padding_box.translated(dx, dy);
            layout_box.content_box = layout_box.content_box.translated(dx, dy);
            layout_box.static_position.x += dx;
            layout_box.static_position.y += dy;
            if let Some(clip) = &mut layout_box.clip_rect {
                *clip = clip.translated(dx, dy);
            }
            for line in &mut layout_box.lines {
                line.rect = line.rect.translated(dx, dy);
                line.baseline += dy;
                for fragment in &mut line.fragments {
                    fragment.rect = fragment.rect.translated(dx, dy);
                    fragment.baseline += dy;
                }
            }
        }
        for child in children {
            self.translate_scrolled(child, dx, dy);
        }
    }

    pub(crate) fn is_fixed_box(&self, id: BoxId) -> bool {
        let layout_box = &self.boxes[id.0];
        layout_box.kind != BoxKind::Text
            && layout_box.node.is_some()
            && layout_box.style.position == Position::Fixed
    }
}

struct InlineBuildState {
    last_collapsible_space: bool,
}

fn flush_word(
    pieces: &mut Vec<InlinePiece>,
    word: &mut String,
    box_id: BoxId,
    style: &vanta_style::ComputedStyle,
    metrics: &dyn FontMetrics,
    line_height: f32,
) {
    if word.is_empty() {
        return;
    }
    let text = std::mem::take(word);
    let width = metrics.text_width(&text, style);
    pieces.push(InlinePiece::Word {
        box_id,
        text,
        width,
        line_height,
    });
}

#[allow(clippy::too_many_arguments)]
fn finish_line(
    engine: &mut Engine<'_>,
    block_id: BoxId,
    block_style: &vanta_style::ComputedStyle,
    x: f32,
    available_width: f32,
    current_line_y: &mut f32,
    strut_height: f32,
    placed: &mut Vec<PlacedItem>,
    line_width: &mut f32,
    lines: &mut Vec<LineBox>,
    force: bool,
    justify_reported: &mut bool,
) {
    let used_width = *line_width;
    if placed.is_empty() && !force {
        *line_width = 0.0;
        return;
    }
    let mut max_ascent = strut_height * 0.8;
    let mut max_descent = strut_height * 0.2;
    for item in placed.iter() {
        match item {
            PlacedItem::Text { line_height, .. } => {
                max_ascent = max_ascent.max(*line_height * 0.8);
                max_descent = max_descent.max(*line_height * 0.2);
            }
            PlacedItem::Atomic { outer_height, .. } => {
                // Inline-block and replaced boxes use their bottom margin edge
                // as the baseline when they have no in-flow line boxes.
                max_ascent = max_ascent.max(*outer_height);
            }
            PlacedItem::Edge { .. } => {}
        }
    }
    let line_height_max = max_ascent + max_descent;
    let line_extent = line_height_max.max(strut_height);
    let mut line_x = x;
    let mut line_area_width = available_width;
    for _ in 0..16 {
        let (area_x, area_width) =
            engine.line_area(x, available_width, *current_line_y, line_extent);
        line_x = area_x;
        line_area_width = area_width;
        if used_width <= area_width + 0.05 {
            break;
        }
        let Some(next_bottom) =
            engine.next_float_bottom(x, available_width, *current_line_y, line_extent)
        else {
            break;
        };
        if next_bottom <= *current_line_y + 0.001 {
            break;
        }
        *current_line_y = next_bottom;
    }
    let align = block_style.text_align;
    if align == TextAlign::Justify && !*justify_reported {
        *justify_reported = true;
        engine.diagnostics.push(LayoutDiagnostic {
            kind: LayoutDiagnosticKind::UnsupportedTextAlignJustify,
            node: engine.boxes[block_id.0].node,
        });
    }
    let offset = match align {
        TextAlign::Start | TextAlign::Left | TextAlign::Justify => 0.0,
        TextAlign::End | TextAlign::Right => (line_area_width - used_width).max(0.0),
        TextAlign::Center => ((line_area_width - used_width) / 2.0).max(0.0),
    };
    let line_y = *current_line_y;
    let line_baseline = line_y + max_ascent;
    let mut cursor_x = line_x + offset;
    let mut fragments = Vec::new();
    for item in placed.drain(..) {
        match item {
            PlacedItem::Text {
                box_id,
                text,
                width,
                line_height,
            } => {
                let default_top = line_baseline - line_height * 0.8;
                let vertical_align = engine.boxes[box_id.0].style.vertical_align;
                let shift = vertical_align_shift(
                    vertical_align,
                    line_y,
                    line_height_max,
                    strut_height,
                    default_top,
                    line_height,
                );
                let top = default_top + shift;
                fragments.push(InlineFragment {
                    box_id,
                    text,
                    rect: Rect::new(cursor_x, top, width, line_height),
                    baseline: line_baseline + shift,
                });
                cursor_x += width;
            }
            PlacedItem::Edge { box_id, width } => {
                fragments.push(InlineFragment {
                    box_id,
                    text: String::new(),
                    rect: Rect::new(cursor_x, line_y, width, 0.0),
                    baseline: line_baseline,
                });
                cursor_x += width;
            }
            PlacedItem::Atomic {
                box_id,
                outer_width,
                outer_height,
                margin_left,
                margin_top,
                ..
            } => {
                let target_x = cursor_x + margin_left;
                let default_top = line_baseline - outer_height + margin_top;
                let vertical_align = engine.boxes[box_id.0].style.vertical_align;
                let shift = vertical_align_shift(
                    vertical_align,
                    line_y,
                    line_height_max,
                    strut_height,
                    default_top,
                    outer_height,
                );
                let target_y = default_top + shift;
                let current_x = engine.boxes[box_id.0].border_box.x;
                let current_y = engine.boxes[box_id.0].border_box.y;
                engine.translate_inflow_subtree(box_id, target_x - current_x, target_y - current_y);
                let rect = engine.boxes[box_id.0].border_box;
                fragments.push(InlineFragment {
                    box_id,
                    text: String::new(),
                    rect,
                    baseline: rect.bottom(),
                });
                cursor_x += outer_width;
            }
        }
    }
    let rect = Rect::new(line_x, line_y, line_area_width, line_height_max);
    let baseline = line_baseline;
    lines.push(LineBox {
        rect,
        baseline,
        fragments,
    });
    *current_line_y += line_height_max;
    *line_width = 0.0;
}

fn vertical_align_shift(
    vertical_align: VerticalAlign,
    line_y: f32,
    line_height: f32,
    strut_height: f32,
    default_top: f32,
    item_height: f32,
) -> f32 {
    let default_bottom = default_top + item_height;
    let default_center = default_top + item_height * 0.5;
    match vertical_align {
        VerticalAlign::Baseline => 0.0,
        VerticalAlign::Top | VerticalAlign::TextTop => line_y - default_top,
        VerticalAlign::Bottom | VerticalAlign::TextBottom => line_y + line_height - default_bottom,
        VerticalAlign::Middle => (line_y + line_height * 0.5) - default_center,
        VerticalAlign::Sub => strut_height * 0.2,
        VerticalAlign::Super => -strut_height * 0.4,
        VerticalAlign::Length(value) => match value {
            ComputedLengthPercentage::Px(px) => -px,
            ComputedLengthPercentage::Percent(percent) => -(percent / 100.0) * line_height,
        },
    }
}

// Helper methods implemented in sibling modules.
impl Engine<'_> {
    pub(crate) fn layout_flex_contents(
        &mut self,
        id: BoxId,
        content_x: f32,
        content_y: f32,
        content_width: f32,
        explicit_content_height: Option<f32>,
        cb: ContainingBlock,
    ) -> Result<f32, LayoutError> {
        crate::flex::layout_flex_contents(
            self,
            id,
            content_x,
            content_y,
            content_width,
            explicit_content_height,
            cb,
        )
    }

    pub(crate) fn layout_grid_contents(
        &mut self,
        id: BoxId,
        content_x: f32,
        content_y: f32,
        content_width: f32,
        explicit_content_height: Option<f32>,
        cb: ContainingBlock,
    ) -> Result<f32, LayoutError> {
        crate::grid::layout_grid_contents(
            self,
            id,
            content_x,
            content_y,
            content_width,
            explicit_content_height,
            cb,
        )
    }

    pub(crate) fn layout_out_of_flow(&mut self) -> Result<(), LayoutError> {
        crate::finishing::layout_out_of_flow(self)
    }

    pub(crate) fn compute_overflow_metrics(&mut self) {
        crate::finishing::compute_overflow_metrics(self);
    }

    pub(crate) fn compute_paint_order(&mut self) -> Vec<BoxId> {
        crate::finishing::compute_paint_order(self)
    }
}
