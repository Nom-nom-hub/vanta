//! Builds the layout box tree from the DOM and computed styles.

use vanta_dom::{Document, NodeId};
use vanta_style::{
    AlignContent, AlignItems, AlignSelf, BorderStyle, BoxSizing, Color, ComputedLengthPercentage,
    ComputedLengthPercentageAuto, ComputedStyle, Display, FlexDirection, FlexWrap, JustifyContent,
    Overflow, Position, Sides, StyleTree,
};

use crate::geometry::{Edges, Point, Rect};
use crate::tree::{BoxId, BoxKind, LayoutBox, LayoutDiagnostic, LayoutDiagnosticKind, LayoutError};

pub(crate) struct BuildResult {
    pub boxes: Vec<LayoutBox>,
    pub root: Option<BoxId>,
    pub diagnostics: Vec<LayoutDiagnostic>,
}

/// Maximum DOM/box nesting depth accepted before layout returns a typed error
/// instead of risking call-stack exhaustion on hostile markup.
pub(crate) const MAX_LAYOUT_DEPTH: usize = 256;

pub(crate) fn build_box_tree(
    document: &Document,
    styles: &StyleTree,
) -> Result<BuildResult, LayoutError> {
    let Some(root_element) = document.element_children(document.root()).next() else {
        return Ok(BuildResult {
            boxes: Vec::new(),
            root: None,
            diagnostics: Vec::new(),
        });
    };
    let mut boxes = Vec::new();
    let mut diagnostics = Vec::new();
    let root = build_element(
        document,
        styles,
        root_element,
        None,
        0,
        &mut boxes,
        &mut diagnostics,
    )?;
    if let Some(root_id) = root {
        mark_flex_items(&mut boxes, root_id);
    }
    Ok(BuildResult {
        boxes,
        root,
        diagnostics,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_element(
    document: &Document,
    styles: &StyleTree,
    element: NodeId,
    parent: Option<BoxId>,
    depth: usize,
    boxes: &mut Vec<LayoutBox>,
    diagnostics: &mut Vec<LayoutDiagnostic>,
) -> Result<Option<BoxId>, LayoutError> {
    if depth > MAX_LAYOUT_DEPTH {
        return Err(LayoutError::DepthLimitExceeded {
            limit: MAX_LAYOUT_DEPTH,
        });
    }
    let Some(data) = document.element(element) else {
        return Ok(None);
    };
    let tag = data.local_name().to_string();
    let mut style = styles
        .get(element)
        .ok_or(LayoutError::MissingStyle(element))?
        .clone();
    if tag.eq_ignore_ascii_case("img") {
        let parse_dimension = |name: &str| -> Option<f32> {
            document
                .get_attribute(element, name)
                .ok()
                .flatten()
                .and_then(|value| value.trim().parse::<f32>().ok())
                .filter(|value| value.is_finite() && *value > 0.0)
        };
        if style.width == ComputedLengthPercentageAuto::Auto
            && let Some(width) = parse_dimension("width")
        {
            style.width = ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(width));
        }
        if style.height == ComputedLengthPercentageAuto::Auto
            && let Some(height) = parse_dimension("height")
        {
            style.height =
                ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(height));
        }
    }
    if style.layout_excluded || style.display == Display::None {
        return Ok(None);
    }
    let is_root = parent.is_none();
    let out_of_flow = matches!(style.position, Position::Absolute | Position::Fixed);
    let mut kind = match style.display {
        Display::None => return Ok(None),
        Display::Block => BoxKind::Block,
        Display::Inline => BoxKind::Inline,
        Display::InlineBlock => BoxKind::InlineBlock,
        Display::Flex => BoxKind::Flex,
        Display::Grid => {
            diagnostics.push(LayoutDiagnostic {
                kind: LayoutDiagnosticKind::UnsupportedDisplayGrid,
                node: Some(element),
            });
            BoxKind::GridFallback
        }
    };
    if tag.eq_ignore_ascii_case("img") && kind == BoxKind::Inline {
        kind = BoxKind::InlineBlock;
    }
    // The root element and out-of-flow boxes are blockified per CSS display rules.
    if (is_root && kind == BoxKind::Inline)
        || (out_of_flow && matches!(kind, BoxKind::Inline | BoxKind::InlineBlock))
    {
        kind = BoxKind::Block;
    }
    if style.position == Position::Sticky {
        diagnostics.push(LayoutDiagnostic {
            kind: LayoutDiagnosticKind::UnsupportedPositionSticky,
            node: Some(element),
        });
    }
    let id = BoxId(boxes.len());
    boxes.push(new_box(
        id,
        Some(element),
        parent,
        Some(tag.clone()),
        kind,
        style.clone(),
        None,
    ));
    if tag.eq_ignore_ascii_case("img") {
        boxes[id.0].alt = document
            .get_attribute(element, "alt")
            .ok()
            .flatten()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
    }
    let mut children = Vec::new();
    for child in document.children(element) {
        if let Some(text) = document.text_node(child) {
            if !text.data().is_empty() {
                let child_id = BoxId(boxes.len());
                let mut text_style = anonymous_style(&style);
                text_style.display = Display::Inline;
                boxes.push(new_box(
                    child_id,
                    Some(child),
                    Some(id),
                    None,
                    BoxKind::Text,
                    text_style,
                    Some(text.data().to_string()),
                ));
                children.push(child_id);
            }
        } else if let Some(child_id) = build_element(
            document,
            styles,
            child,
            Some(id),
            depth + 1,
            boxes,
            diagnostics,
        )? {
            children.push(child_id);
        }
    }
    if kind == BoxKind::Inline && children.iter().any(|child| is_block_level(&boxes[child.0])) {
        diagnostics.push(LayoutDiagnostic {
            kind: LayoutDiagnosticKind::UnsupportedBlockInsideInline,
            node: Some(element),
        });
        kind = BoxKind::InlineBlock;
        boxes[id.0].kind = kind;
    }
    boxes[id.0].children = children;
    if matches!(
        kind,
        BoxKind::Block
            | BoxKind::AnonymousBlock
            | BoxKind::InlineBlock
            | BoxKind::GridFallback
            | BoxKind::Flex
    ) {
        wrap_inline_runs(id, boxes);
    }
    Ok(Some(id))
}

#[allow(clippy::too_many_arguments)]
fn new_box(
    id: BoxId,
    node: Option<NodeId>,
    parent: Option<BoxId>,
    tag: Option<String>,
    kind: BoxKind,
    style: ComputedStyle,
    text: Option<String>,
) -> LayoutBox {
    let out_of_flow = matches!(style.position, Position::Absolute | Position::Fixed);
    LayoutBox {
        id,
        node,
        parent,
        tag,
        kind,
        style,
        text,
        alt: None,
        children: Vec::new(),
        out_of_flow,
        border_box: Rect::default(),
        padding_box: Rect::default(),
        content_box: Rect::default(),
        margin: Edges::default(),
        border: Edges::default(),
        padding: Edges::default(),
        lines: Vec::new(),
        clip_rect: None,
        overflow_x: vanta_style::Overflow::Visible,
        overflow_y: vanta_style::Overflow::Visible,
        scroll_width: 0.0,
        scroll_height: 0.0,
        scroll_max_x: 0.0,
        scroll_max_y: 0.0,
        scroll_offset: Point::default(),
        z_index: None,
        stacking_context: false,
        static_position: Point::default(),
        flex_item: false,
    }
}

fn is_inline_level(layout_box: &LayoutBox) -> bool {
    matches!(
        layout_box.kind,
        BoxKind::Inline | BoxKind::InlineBlock | BoxKind::Text
    )
}

fn is_block_level(layout_box: &LayoutBox) -> bool {
    matches!(
        layout_box.kind,
        BoxKind::Block | BoxKind::AnonymousBlock | BoxKind::Flex | BoxKind::GridFallback
    )
}

fn make_anonymous(parent: BoxId, children: Vec<BoxId>, boxes: &mut Vec<LayoutBox>) -> BoxId {
    let id = BoxId(boxes.len());
    let style = anonymous_style(&boxes[parent.0].style);
    boxes.push(new_box(
        id,
        None,
        Some(parent),
        None,
        BoxKind::AnonymousBlock,
        style,
        None,
    ));
    for child in &children {
        boxes[child.0].parent = Some(id);
    }
    boxes[id.0].children = children;
    id
}

/// Wraps consecutive inline-level children in anonymous block boxes.
fn wrap_inline_runs(parent: BoxId, boxes: &mut Vec<LayoutBox>) {
    let old_children = std::mem::take(&mut boxes[parent.0].children);
    let parent_kind = boxes[parent.0].kind;
    let mut new_children = Vec::new();
    let mut run = Vec::new();
    for child in old_children {
        if boxes[child.0].out_of_flow {
            flush_run(parent, parent_kind, &mut run, &mut new_children, boxes);
            new_children.push(child);
        } else if is_inline_level(&boxes[child.0]) {
            run.push(child);
        } else {
            flush_run(parent, parent_kind, &mut run, &mut new_children, boxes);
            new_children.push(child);
        }
    }
    flush_run(parent, parent_kind, &mut run, &mut new_children, boxes);
    boxes[parent.0].children = new_children;
}

fn flush_run(
    parent: BoxId,
    parent_kind: BoxKind,
    run: &mut Vec<BoxId>,
    output: &mut Vec<BoxId>,
    boxes: &mut Vec<LayoutBox>,
) {
    if run.is_empty() {
        return;
    }
    let children = std::mem::take(run);
    if parent_kind == BoxKind::Inline {
        output.extend(children);
    } else {
        let anonymous = make_anonymous(parent, children, boxes);
        output.push(anonymous);
    }
}

fn anonymous_style(parent: &ComputedStyle) -> ComputedStyle {
    let mut style = parent.clone();
    let zero_margin = ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(0.0));
    let zero_border = vanta_style::ComputedBorder {
        width: 0.0,
        style: BorderStyle::None,
        color: Color::rgba(0, 0, 0, 0.0),
    };
    style.display = Display::Block;
    style.width = ComputedLengthPercentageAuto::Auto;
    style.height = ComputedLengthPercentageAuto::Auto;
    style.margin = Sides::all(zero_margin);
    style.padding = Sides::all(ComputedLengthPercentage::Px(0.0));
    style.border = Sides::all(zero_border);
    style.box_sizing = BoxSizing::ContentBox;
    style.position = Position::Static;
    style.inset = Sides::all(ComputedLengthPercentageAuto::Auto);
    style.overflow_x = Overflow::Visible;
    style.overflow_y = Overflow::Visible;
    style.flex_direction = FlexDirection::Row;
    style.flex_wrap = FlexWrap::NoWrap;
    style.justify_content = JustifyContent::FlexStart;
    style.align_items = AlignItems::Stretch;
    style.align_self = AlignSelf::Auto;
    style.align_content = AlignContent::Stretch;
    style.flex_grow = 0.0;
    style.flex_shrink = 1.0;
    style.flex_basis = ComputedLengthPercentageAuto::Auto;
    style.order = 0;
    style.row_gap = 0.0;
    style.column_gap = 0.0;
    style.z_index = None;
    style.layout_excluded = false;
    style
}

fn mark_flex_items(boxes: &mut [LayoutBox], root: BoxId) {
    let children = boxes[root.0].children.clone();
    let is_flex = boxes[root.0].kind == BoxKind::Flex;
    if is_flex {
        for child in children {
            if !boxes[child.0].out_of_flow {
                boxes[child.0].flex_item = true;
            }
        }
    }
    for child in boxes[root.0].children.clone() {
        mark_flex_items(boxes, child);
    }
}
