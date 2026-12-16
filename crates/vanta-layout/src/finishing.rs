//! Positioning, overflow/scroll metrics, and paint order finishing passes.

use vanta_style::{ComputedLengthPercentageAuto, Overflow, Position};

use crate::engine::{ContainingBlock, Engine, resolve_lpa};
use crate::geometry::Rect;
use crate::tree::{BoxId, BoxKind, LayoutError};

fn positioned_containing_block(engine: &Engine<'_>, id: BoxId) -> Rect {
    if engine.boxes[id.0].style.position == Position::Fixed {
        return Rect::new(0.0, 0.0, engine.viewport.width, engine.viewport.height);
    }
    let mut current = engine.boxes[id.0].parent;
    while let Some(parent) = current {
        let parent_box = &engine.boxes[parent.0];
        let is_positioned = parent_box.node.is_some()
            && parent_box.kind != BoxKind::Text
            && parent_box.kind != BoxKind::AnonymousBlock
            && parent_box.style.position != Position::Static;
        if is_positioned {
            return parent_box.padding_box;
        }
        current = parent_box.parent;
    }
    Rect::new(0.0, 0.0, engine.viewport.width, engine.viewport.height)
}

pub(crate) fn layout_out_of_flow(engine: &mut Engine<'_>) -> Result<(), LayoutError> {
    let Some(root) = engine.root else {
        return Ok(());
    };
    let mut order = Vec::new();
    engine.collect_preorder(root, &mut order);
    for id in order {
        if !engine.boxes[id.0].out_of_flow {
            continue;
        }
        let cb_rect = positioned_containing_block(engine, id);
        let cb = ContainingBlock {
            x: cb_rect.x,
            y: cb_rect.y,
            width: cb_rect.width,
            height: Some(cb_rect.height),
        };
        let style = engine.boxes[id.0].style.clone();
        let edges = engine.resolve_edges(id, cb.width);
        let margin_left = edges.margin_left;
        let margin_right = edges.margin_right;
        let margin_top = edges.margin_top;
        let margin_bottom = edges.margin_bottom;
        let left = resolve_lpa(style.inset.left, cb.width);
        let right = resolve_lpa(style.inset.right, cb.width);
        let top = resolve_lpa(style.inset.top, cb.height.unwrap_or(0.0));
        let bottom = resolve_lpa(style.inset.bottom, cb.height.unwrap_or(0.0));
        let chrome_h = edges.border.horizontal() + edges.padding.horizontal();
        let chrome_v = edges.border.vertical() + edges.padding.vertical();
        let mut horizontal = match style.width {
            ComputedLengthPercentageAuto::Auto => {
                if let (Some(left), Some(right)) = (left, right) {
                    let outer_width =
                        (cb.width - left - right - margin_left - margin_right).max(0.0);
                    let content_width = (outer_width - chrome_h).max(0.0);
                    engine.resolve_horizontal(
                        id,
                        cb.width,
                        cb.height,
                        Some(content_width),
                        true,
                        false,
                    )?
                } else {
                    engine.resolve_horizontal(id, cb.width, cb.height, None, true, false)?
                }
            }
            ComputedLengthPercentageAuto::Length(_) => {
                engine.resolve_horizontal(id, cb.width, cb.height, None, false, false)?
            }
        };
        horizontal.edges = edges;
        let horizontal_position = if let Some(left) = left {
            cb.x + left + margin_left
        } else if let Some(right) = right {
            cb.x + cb.width - right - margin_right - horizontal.border_box_width
        } else {
            let static_x = engine.boxes[id.0].static_position.x;
            static_x + margin_left
        };
        let forced_height = if matches!(style.height, ComputedLengthPercentageAuto::Auto)
            && top.is_some()
            && bottom.is_some()
        {
            let top_value = top.unwrap_or(0.0);
            let bottom_value = bottom.unwrap_or(0.0);
            let outer_height =
                (cb.height.unwrap_or(0.0) - top_value - bottom_value - margin_top - margin_bottom)
                    .max(0.0);
            Some((outer_height - chrome_v).max(0.0))
        } else {
            None
        };
        let info = engine.layout_box_at(
            id,
            horizontal_position,
            0.0,
            cb,
            horizontal,
            forced_height,
            false,
        )?;
        let _ = info;
        let height = engine.boxes[id.0].border_box.height;
        let vertical_position = if let Some(top) = top {
            cb.y + top + margin_top
        } else if let Some(bottom) = bottom {
            cb.y + cb.height.unwrap_or(0.0) - bottom - margin_bottom - height
        } else {
            engine.boxes[id.0].static_position.y + margin_top
        };
        let delta_y = vertical_position - engine.boxes[id.0].border_box.y;
        if delta_y.abs() > f32::EPSILON {
            engine.translate_inflow_subtree(id, 0.0, delta_y);
        }
        engine.boxes[id.0].margin.top = margin_top;
        engine.boxes[id.0].margin.right = margin_right;
        engine.boxes[id.0].margin.bottom = margin_bottom;
        engine.boxes[id.0].margin.left = margin_left;
    }
    Ok(())
}

fn compute_box_overflow(engine: &mut Engine<'_>, id: BoxId) -> Rect {
    let children = engine.boxes[id.0].children.clone();
    let mut content_bounds = engine.boxes[id.0].padding_box;
    for child in children {
        let child_bounds = compute_box_overflow(engine, child);
        if engine.is_fixed_box(child) {
            continue;
        }
        content_bounds = content_bounds.union(child_bounds);
    }
    let layout_box = &mut engine.boxes[id.0];
    let padding_box = layout_box.padding_box;
    let border_box = layout_box.border_box;
    let margin = layout_box.margin;
    let clips = !matches!(layout_box.kind, BoxKind::Text | BoxKind::Inline)
        && layout_box.node.is_some()
        && (layout_box.overflow_x != Overflow::Visible
            || layout_box.overflow_y != Overflow::Visible);
    let scroll_width = padding_box
        .width
        .max(content_bounds.right() - padding_box.x)
        .max(0.0);
    let scroll_height = padding_box
        .height
        .max(content_bounds.bottom() - padding_box.y)
        .max(0.0);
    layout_box.scroll_width = scroll_width;
    layout_box.scroll_height = scroll_height;
    layout_box.scroll_max_x = (scroll_width - padding_box.width).max(0.0);
    layout_box.scroll_max_y = (scroll_height - padding_box.height).max(0.0);
    if clips {
        layout_box.clip_rect = Some(padding_box);
        border_box.expand(margin)
    } else {
        layout_box.clip_rect = None;
        border_box.expand(margin).union(content_bounds)
    }
}

pub(crate) fn compute_overflow_metrics(engine: &mut Engine<'_>) {
    if let Some(root) = engine.root {
        compute_box_overflow(engine, root);
    }
}

pub(crate) fn compute_paint_order(engine: &Engine<'_>) -> Vec<BoxId> {
    let mut out = Vec::new();
    if let Some(root) = engine.root {
        paint_context(engine, root, &mut out);
    }
    out
}

fn paint_context(engine: &Engine<'_>, context: BoxId, out: &mut Vec<BoxId>) {
    out.push(context);
    let mut child_contexts: Vec<(i32, usize, BoxId)> = Vec::new();
    let mut normal: Vec<BoxId> = Vec::new();
    let mut sequence = 0usize;
    collect_context_children(
        engine,
        context,
        &mut child_contexts,
        &mut normal,
        &mut sequence,
    );
    child_contexts.sort_by_key(|(z, seq, _)| (*z, *seq));
    for (z, _, child) in &child_contexts {
        if *z < 0 {
            paint_context(engine, *child, out);
        }
    }
    out.extend(normal);
    for (z, _, child) in &child_contexts {
        if *z >= 0 {
            paint_context(engine, *child, out);
        }
    }
}

fn collect_context_children(
    engine: &Engine<'_>,
    parent: BoxId,
    contexts: &mut Vec<(i32, usize, BoxId)>,
    normal: &mut Vec<BoxId>,
    sequence: &mut usize,
) {
    for child in &engine.boxes[parent.0].children {
        *sequence += 1;
        let child_box = &engine.boxes[child.0];
        if child_box.stacking_context {
            let z = child_box.z_index.unwrap_or(0);
            contexts.push((z, *sequence, *child));
        } else {
            normal.push(*child);
            collect_context_children(engine, *child, contexts, normal, sequence);
        }
    }
}
