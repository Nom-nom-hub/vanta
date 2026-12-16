//! CSS grid layout for the common track, placement, and alignment cases.

use std::collections::HashSet;

use vanta_style::{
    AlignContent, AlignItems, AlignSelf, ComputedLengthPercentage, ComputedLengthPercentageAuto,
    GridAutoFlow, GridBreadth, GridLineValue, GridTrack, JustifyContent, JustifyItems, RepeatKind,
};

use crate::engine::{ContainingBlock, Engine, Horizontal};
use crate::geometry::Point;
use crate::tree::{BoxId, LayoutError};

const MAX_GRID_TRACKS: usize = 1000;

#[derive(Debug, Clone)]
struct Slot {
    breadth: GridBreadth,
    collapsible: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct TrackSize {
    base: f32,
    limit: f32,
    fr: f32,
    auto: bool,
    inactive: bool,
    size: f32,
}

#[derive(Debug, Clone, Copy)]
struct ItemRect {
    row: usize,
    row_end: usize,
    col: usize,
    col_end: usize,
}

#[derive(Debug, Clone, Copy)]
struct CellMeasure {
    outer_height: f32,
}

fn resolve_length(value: ComputedLengthPercentage, available: f32) -> f32 {
    match value {
        ComputedLengthPercentage::Px(px) => px.max(0.0),
        ComputedLengthPercentage::Percent(percent) => available * percent / 100.0,
    }
}

fn is_intrinsic_breadth(breadth: &GridBreadth) -> bool {
    match breadth {
        GridBreadth::Auto
        | GridBreadth::MinContent
        | GridBreadth::MaxContent
        | GridBreadth::FitContent(_) => true,
        GridBreadth::MinMax(min, max) => is_intrinsic_breadth(min) || is_intrinsic_breadth(max),
        GridBreadth::Length(_) | GridBreadth::Fr(_) => false,
    }
}

fn breadth_minimum(breadth: &GridBreadth, available: f32) -> f32 {
    match breadth {
        GridBreadth::Length(value) => resolve_length(*value, available),
        GridBreadth::Fr(_)
        | GridBreadth::Auto
        | GridBreadth::MinContent
        | GridBreadth::MaxContent
        | GridBreadth::FitContent(_) => 0.0,
        GridBreadth::MinMax(min, _) => breadth_minimum(min, available),
    }
}

fn contains_fr_breadth(breadth: &GridBreadth) -> bool {
    match breadth {
        GridBreadth::Fr(_) => true,
        GridBreadth::MinMax(_, max) => contains_fr_breadth(max),
        _ => false,
    }
}

fn sizing_for_breadth(
    breadth: &GridBreadth,
    available: f32,
    min_intrinsic: f32,
    max_intrinsic: f32,
) -> TrackSize {
    let min_intrinsic = min_intrinsic.max(0.0);
    let max_intrinsic = max_intrinsic.max(min_intrinsic);
    let fit = |limit: f32| {
        let base = max_intrinsic.min(limit).max(min_intrinsic).max(0.0);
        TrackSize {
            base,
            limit: base,
            fr: 0.0,
            auto: false,
            inactive: false,
            size: 0.0,
        }
    };
    match breadth {
        GridBreadth::Length(value) => {
            let base = resolve_length(*value, available);
            TrackSize {
                base,
                limit: base,
                fr: 0.0,
                auto: false,
                inactive: false,
                size: 0.0,
            }
        }
        GridBreadth::Fr(factor) => TrackSize {
            base: 0.0,
            limit: 0.0,
            fr: factor.max(0.0),
            auto: false,
            inactive: false,
            size: 0.0,
        },
        GridBreadth::Auto => TrackSize {
            base: min_intrinsic,
            limit: max_intrinsic,
            fr: 0.0,
            auto: true,
            inactive: false,
            size: 0.0,
        },
        GridBreadth::MinContent => TrackSize {
            base: min_intrinsic,
            limit: min_intrinsic,
            fr: 0.0,
            auto: false,
            inactive: false,
            size: 0.0,
        },
        GridBreadth::MaxContent => TrackSize {
            base: max_intrinsic,
            limit: max_intrinsic,
            fr: 0.0,
            auto: false,
            inactive: false,
            size: 0.0,
        },
        GridBreadth::FitContent(value) => fit(resolve_length(*value, available).max(0.0)),
        GridBreadth::MinMax(min, max) => {
            let min_base = match min.as_ref() {
                GridBreadth::MinContent => min_intrinsic,
                GridBreadth::MaxContent => max_intrinsic,
                GridBreadth::FitContent(value) => max_intrinsic
                    .min(resolve_length(*value, available).max(0.0))
                    .max(min_intrinsic),
                GridBreadth::Auto => min_intrinsic,
                other => breadth_minimum(other, available),
            };
            match max.as_ref() {
                GridBreadth::Fr(factor) => TrackSize {
                    base: min_base,
                    limit: min_base,
                    fr: factor.max(0.0),
                    auto: false,
                    inactive: false,
                    size: 0.0,
                },
                GridBreadth::Auto => {
                    let base = min_base.max(min_intrinsic);
                    TrackSize {
                        base,
                        limit: max_intrinsic.max(base),
                        fr: 0.0,
                        auto: true,
                        inactive: false,
                        size: 0.0,
                    }
                }
                GridBreadth::MinContent => {
                    let base = min_base.max(min_intrinsic);
                    TrackSize {
                        base,
                        limit: base,
                        fr: 0.0,
                        auto: false,
                        inactive: false,
                        size: 0.0,
                    }
                }
                GridBreadth::MaxContent => {
                    let base = min_base.max(max_intrinsic);
                    TrackSize {
                        base,
                        limit: base,
                        fr: 0.0,
                        auto: false,
                        inactive: false,
                        size: 0.0,
                    }
                }
                GridBreadth::FitContent(value) => {
                    let limit = resolve_length(*value, available).max(0.0);
                    let base = min_base
                        .max(max_intrinsic.min(limit))
                        .max(min_intrinsic)
                        .max(0.0);
                    TrackSize {
                        base,
                        limit: base,
                        fr: 0.0,
                        auto: false,
                        inactive: false,
                        size: 0.0,
                    }
                }
                other => {
                    let base = min_base.max(breadth_minimum(other, available));
                    TrackSize {
                        base,
                        limit: base,
                        fr: 0.0,
                        auto: false,
                        inactive: false,
                        size: 0.0,
                    }
                }
            }
        }
    }
}

fn expand_tracks(tracks: &[GridTrack], available: f32, gap: f32) -> Vec<Slot> {
    let mut out = Vec::new();
    for track in tracks {
        match track {
            GridTrack::Breadth(breadth) => out.push(Slot {
                breadth: breadth.clone(),
                collapsible: false,
            }),
            GridTrack::Repeat { kind, tracks } => {
                let count = match kind {
                    RepeatKind::Fixed(count) => *count,
                    RepeatKind::AutoFill | RepeatKind::AutoFit => {
                        let mut unit = 0.0_f32;
                        for breadth in tracks {
                            unit += breadth_minimum(breadth, available);
                        }
                        if unit <= 0.0 {
                            1
                        } else {
                            let usable = (available + gap).max(0.0);
                            let stride = unit + gap.max(0.0);
                            ((usable / stride).floor() as usize).clamp(1, MAX_GRID_TRACKS)
                        }
                    }
                };
                let count = count.clamp(1, MAX_GRID_TRACKS);
                let collapsible = matches!(kind, RepeatKind::AutoFit);
                for _ in 0..count {
                    for breadth in tracks {
                        out.push(Slot {
                            breadth: breadth.clone(),
                            collapsible,
                        });
                    }
                }
            }
        }
    }
    out.retain(|_| true);
    if out.len() > MAX_GRID_TRACKS {
        out.truncate(MAX_GRID_TRACKS);
    }
    out
}

fn line_boundary(value: GridLineValue, explicit: usize) -> Option<i32> {
    match value {
        GridLineValue::Line(number) if number > 0 => Some(number - 1),
        GridLineValue::Line(number) if number < 0 => Some(explicit as i32 + 1 + number),
        _ => None,
    }
}

fn resolve_axis(
    start: GridLineValue,
    end: GridLineValue,
    explicit: usize,
) -> (Option<usize>, usize) {
    let start_line = line_boundary(start, explicit);
    let end_line = line_boundary(end, explicit);
    match (start_line, end_line) {
        (Some(mut a), Some(mut b)) => {
            if b < a {
                std::mem::swap(&mut a, &mut b);
            }
            let a = a.max(0) as usize;
            let b = b.max(a as i32 + 1) as usize;
            (Some(a), (b - a).max(1))
        }
        (Some(a), None) => {
            let a = a.max(0) as usize;
            let span = match end {
                GridLineValue::Span(span) => span.max(1) as usize,
                _ => 1,
            };
            (Some(a), span)
        }
        (None, Some(b)) => {
            let span = match start {
                GridLineValue::Span(span) => span.max(1) as usize,
                _ => 1,
            };
            let end_pos = b.max(1) as usize;
            let start_pos = end_pos.saturating_sub(span);
            (Some(start_pos), span)
        }
        (None, None) => {
            let span = match start {
                GridLineValue::Span(span) => span.max(1) as usize,
                _ => 1,
            };
            (None, span)
        }
    }
}

fn named_area(areas: &[Vec<Option<String>>], name: &str) -> Option<(usize, usize, usize, usize)> {
    let mut min_row = usize::MAX;
    let mut min_col = usize::MAX;
    let mut max_row = 0usize;
    let mut max_col = 0usize;
    let mut found = false;
    for (row_index, row) in areas.iter().enumerate() {
        for (col_index, cell) in row.iter().enumerate() {
            if cell.as_deref() == Some(name) {
                found = true;
                min_row = min_row.min(row_index);
                min_col = min_col.min(col_index);
                max_row = max_row.max(row_index + 1);
                max_col = max_col.max(col_index + 1);
            }
        }
    }
    found.then_some((min_row, max_row, min_col, max_col))
}

fn rect_free(
    occupied: &HashSet<(usize, usize)>,
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
) -> bool {
    for r in row..row + row_span {
        for c in col..col + col_span {
            if occupied.contains(&(r, c)) {
                return false;
            }
        }
    }
    true
}

fn occupy(
    occupied: &mut HashSet<(usize, usize)>,
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
) {
    for r in row..row + row_span {
        for c in col..col + col_span {
            occupied.insert((r, c));
        }
    }
}

fn distribution(justify: JustifyContent, free: f32, count: usize) -> (f32, f32) {
    let free = free.max(0.0);
    let count_f = count as f32;
    match justify {
        JustifyContent::FlexStart => (0.0, 0.0),
        JustifyContent::FlexEnd => (free, 0.0),
        JustifyContent::Center => (free / 2.0, 0.0),
        JustifyContent::SpaceBetween => {
            if count > 1 {
                (0.0, free / (count_f - 1.0))
            } else {
                (0.0, 0.0)
            }
        }
        JustifyContent::SpaceAround => {
            if count > 0 {
                (free / (2.0 * count_f), free / count_f)
            } else {
                (0.0, 0.0)
            }
        }
        JustifyContent::SpaceEvenly => {
            if count > 0 {
                (free / (count_f + 1.0), free / (count_f + 1.0))
            } else {
                (0.0, 0.0)
            }
        }
    }
}

fn align_distribution(align: AlignContent, free: f32, count: usize) -> (f32, f32) {
    let free = free.max(0.0);
    let count_f = count as f32;
    match align {
        AlignContent::Stretch | AlignContent::FlexStart => (0.0, 0.0),
        AlignContent::FlexEnd => (free, 0.0),
        AlignContent::Center => (free / 2.0, 0.0),
        AlignContent::SpaceBetween => {
            if count > 1 {
                (0.0, free / (count_f - 1.0))
            } else {
                (0.0, 0.0)
            }
        }
        AlignContent::SpaceAround => {
            if count > 0 {
                (free / (2.0 * count_f), free / count_f)
            } else {
                (0.0, 0.0)
            }
        }
        AlignContent::SpaceEvenly => {
            if count > 0 {
                (free / (count_f + 1.0), free / (count_f + 1.0))
            } else {
                (0.0, 0.0)
            }
        }
    }
}

fn size_tracks(
    slots: &mut [TrackSize],
    occupied_tracks: &[bool],
    available: f32,
    gap: f32,
    can_grow_fr: bool,
    stretch_auto: bool,
) -> (f32, f32, usize) {
    for (index, track) in slots.iter_mut().enumerate() {
        if track.inactive {
            track.inactive = !occupied_tracks.get(index).copied().unwrap_or(true);
        }
    }
    let active_count = slots.iter().filter(|track| !track.inactive).count();
    let total_gap = gap.max(0.0) * active_count.saturating_sub(1) as f32;
    for track in slots.iter_mut() {
        track.size = if track.inactive { 0.0 } else { track.base };
    }
    // Maximize auto tracks toward their max-content limits before flexible
    // tracks absorb the remaining space.
    let mut free = available - total_gap - slots.iter().map(|track| track.size).sum::<f32>();
    if free > 0.0 {
        loop {
            let eligible = slots
                .iter()
                .filter(|track| !track.inactive && track.auto && track.size + 0.01 < track.limit)
                .count();
            if eligible == 0 {
                break;
            }
            let share = free / eligible as f32;
            if share <= 0.0 {
                break;
            }
            let mut used = 0.0_f32;
            for track in slots.iter_mut() {
                if track.inactive || !track.auto {
                    continue;
                }
                let grow = share.min(track.limit - track.size).max(0.0);
                track.size += grow;
                used += grow;
            }
            free -= used;
            if used <= 0.0 {
                break;
            }
        }
    }
    let total_fr: f32 = slots
        .iter()
        .filter(|track| !track.inactive)
        .map(|track| track.fr)
        .sum();
    if total_fr > 0.0 {
        let non_fr: f32 = slots
            .iter()
            .filter(|track| !track.inactive && track.fr <= 0.0)
            .map(|track| track.size)
            .sum();
        let remaining = if can_grow_fr {
            (available - total_gap - non_fr).max(0.0)
        } else {
            0.0
        };
        for track in slots.iter_mut().filter(|track| !track.inactive) {
            if track.fr > 0.0 {
                track.size = track.base.max(remaining * track.fr / total_fr);
            }
        }
    }
    free = available - total_gap - slots.iter().map(|track| track.size).sum::<f32>();
    if stretch_auto && free > 0.0 {
        let auto_count = slots
            .iter()
            .filter(|track| !track.inactive && track.auto)
            .count();
        if auto_count > 0 {
            let share = free / auto_count as f32;
            for track in slots.iter_mut() {
                if !track.inactive && track.auto {
                    track.size += share;
                }
            }
            free = 0.0;
        }
    }
    (free.max(0.0), total_gap, active_count)
}

fn place_positions(
    slots: &[TrackSize],
    offset: f32,
    between: f32,
    gap: f32,
    active_count: usize,
) -> Vec<f32> {
    let mut starts = vec![0.0_f32; slots.len()];
    let mut cursor = offset;
    let mut active_seen = 0usize;
    for (index, track) in slots.iter().enumerate() {
        starts[index] = cursor;
        if track.inactive {
            continue;
        }
        cursor += track.size;
        active_seen += 1;
        if active_seen < active_count {
            cursor += gap.max(0.0) + between;
        }
    }
    starts
}

fn span_bounds(
    starts: &[f32],
    sizes: &[f32],
    inactive: &[bool],
    start: usize,
    end: usize,
) -> (f32, f32) {
    let mut first: Option<f32> = None;
    let mut last_end = 0.0_f32;
    for index in start..end.min(starts.len()) {
        if inactive.get(index).copied().unwrap_or(false)
            || sizes[index] <= 0.0 && inactive.get(index).copied().unwrap_or(false)
        {
            continue;
        }
        if first.is_none() {
            first = Some(starts[index]);
        }
        last_end = starts[index] + sizes[index];
    }
    match first {
        Some(x) => (x, (last_end - x).max(0.0)),
        None => (starts.get(start).copied().unwrap_or(0.0), 0.0),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VAlign {
    Stretch,
    Start,
    Center,
    End,
}

fn vertical_alignment(items: AlignItems, item: AlignSelf) -> VAlign {
    let resolved = match item {
        AlignSelf::Auto => match items {
            AlignItems::Stretch => AlignSelf::Stretch,
            AlignItems::FlexStart => AlignSelf::FlexStart,
            AlignItems::FlexEnd => AlignSelf::FlexEnd,
            AlignItems::Center => AlignSelf::Center,
        },
        other => other,
    };
    match resolved {
        AlignSelf::Stretch => VAlign::Stretch,
        AlignSelf::FlexStart => VAlign::Start,
        AlignSelf::Center => VAlign::Center,
        AlignSelf::FlexEnd => VAlign::End,
        AlignSelf::Auto => VAlign::Stretch,
    }
}

fn item_horizontal(
    engine: &Engine<'_>,
    child: BoxId,
    cell_width: f32,
    cell_height: Option<f32>,
    justify: JustifyItems,
) -> Result<Horizontal, LayoutError> {
    let style = &engine.boxes[child.0].style;
    let edges = engine.resolve_edges(child, cell_width);
    let width_auto = matches!(style.width, ComputedLengthPercentageAuto::Auto);
    let auto_margin = edges.margin_left_auto || edges.margin_right_auto;
    if width_auto && justify == JustifyItems::Stretch && !auto_margin {
        let chrome = edges.border.horizontal() + edges.padding.horizontal();
        let forced = (cell_width - edges.margin_left - edges.margin_right - chrome).max(0.0);
        engine.resolve_horizontal(child, cell_width, cell_height, Some(forced), false, false)
    } else if width_auto {
        engine.resolve_horizontal(child, cell_width, cell_height, None, true, false)
    } else {
        engine.resolve_horizontal(child, cell_width, cell_height, None, false, false)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_grid_contents(
    engine: &mut Engine<'_>,
    container_id: BoxId,
    content_x: f32,
    content_y: f32,
    content_width: f32,
    explicit_content_height: Option<f32>,
    _cb: ContainingBlock,
) -> Result<f32, LayoutError> {
    let container_style = engine.boxes[container_id.0].style.clone();
    let children = engine.boxes[container_id.0].children.clone();
    let row_gap = container_style.row_gap.max(0.0);
    let column_gap = container_style.column_gap.max(0.0);
    let areas = &container_style.grid_template_areas;
    let area_cols = areas.iter().map(Vec::len).max().unwrap_or(0);
    let area_rows = areas.len();
    let row_flow = matches!(
        container_style.grid_auto_flow,
        GridAutoFlow::Row | GridAutoFlow::RowDense
    );
    let dense = matches!(
        container_style.grid_auto_flow,
        GridAutoFlow::RowDense | GridAutoFlow::ColumnDense
    );

    let column_slots = expand_tracks(
        &container_style.grid_template_columns,
        content_width,
        column_gap,
    );
    let row_slots = expand_tracks(
        &container_style.grid_template_rows,
        explicit_content_height.unwrap_or(0.0),
        row_gap,
    );
    let explicit_cols = column_slots.len().max(area_cols);
    let explicit_rows = row_slots.len().max(area_rows);

    let mut in_flow = Vec::new();
    for child in children {
        if engine.boxes[child.0].out_of_flow {
            engine.boxes[child.0].static_position = Point::new(content_x, content_y);
        } else {
            in_flow.push(child);
        }
    }
    let item_count = in_flow.len();

    let mut req = Vec::with_capacity(item_count);
    for &child in &in_flow {
        let style = &engine.boxes[child.0].style;
        let named = style
            .grid_area_name
            .as_deref()
            .and_then(|name| named_area(areas, name));
        if let Some((row_start, row_end, col_start, col_end)) = named {
            req.push((
                Some(row_start),
                row_end - row_start,
                Some(col_start),
                col_end - col_start,
            ));
        } else {
            let (row_start, row_span) =
                resolve_axis(style.grid_row_start, style.grid_row_end, explicit_rows);
            let (col_start, col_span) = resolve_axis(
                style.grid_column_start,
                style.grid_column_end,
                explicit_cols,
            );
            req.push((row_start, row_span, col_start, col_span));
        }
    }

    let mut base_cols = explicit_cols.max(1);
    let mut base_rows = if row_flow {
        explicit_rows
    } else {
        explicit_rows.max(1)
    };
    for (row, row_span, col, col_span) in &req {
        if let (Some(r), Some(c)) = (row, col) {
            base_cols = base_cols.max(c + col_span);
            base_rows = base_rows.max(r + row_span);
        }
    }

    let mut occupied: HashSet<(usize, usize)> = HashSet::new();
    let mut rects: Vec<Option<ItemRect>> = vec![None; item_count];
    let mut grid_cols = base_cols;
    let mut grid_rows = base_rows;

    // 1. Items with both axes definite.
    for (index, &(row, row_span, col, col_span)) in req.iter().enumerate() {
        if let (Some(r), Some(c)) = (row, col) {
            occupy(&mut occupied, r, c, row_span, col_span);
            rects[index] = Some(ItemRect {
                row: r,
                row_end: r + row_span,
                col: c,
                col_end: c + col_span,
            });
            grid_cols = grid_cols.max(c + col_span);
            grid_rows = grid_rows.max(r + row_span);
        }
    }

    // 2. Definite row, auto column.
    for (index, &(row, row_span, col, col_span)) in req.iter().enumerate() {
        if let Some(r) = row
            && col.is_none()
            && rects[index].is_none()
        {
            let mut placed = None;
            for c in 0..grid_cols {
                if rect_free(&occupied, r, c, row_span, col_span) {
                    placed = Some(c);
                    break;
                }
            }
            let c = placed.unwrap_or_else(|| {
                let c = grid_cols;
                grid_cols += col_span;
                c
            });
            occupy(&mut occupied, r, c, row_span, col_span);
            rects[index] = Some(ItemRect {
                row: r,
                row_end: r + row_span,
                col: c,
                col_end: c + col_span,
            });
            grid_rows = grid_rows.max(r + row_span);
        }
    }

    // 3. Definite column, auto row.
    for (index, &(row, row_span, col, col_span)) in req.iter().enumerate() {
        if let Some(c) = col
            && row.is_none()
            && rects[index].is_none()
        {
            let mut r = 0usize;
            loop {
                if rect_free(&occupied, r, c, row_span, col_span) {
                    break;
                }
                r += 1;
                if r > 10_000 {
                    break;
                }
            }
            occupy(&mut occupied, r, c, row_span, col_span);
            rects[index] = Some(ItemRect {
                row: r,
                row_end: r + row_span,
                col: c,
                col_end: c + col_span,
            });
            grid_rows = grid_rows.max(r + row_span);
            grid_cols = grid_cols.max(c + col_span);
        }
    }

    // 4. Fully automatic items.
    let mut cursor_row = 0usize;
    let mut cursor_col = 0usize;
    for (index, &(_, row_span, _, col_span)) in req.iter().enumerate() {
        if rects[index].is_some() {
            continue;
        }
        let (r, c) = if row_flow {
            let mut r = if dense { 0 } else { cursor_row };
            let mut c = if dense { 0 } else { cursor_col };
            grid_cols = grid_cols.max(col_span);
            loop {
                if c + col_span > grid_cols {
                    c = 0;
                    r += 1;
                }
                if rect_free(&occupied, r, c, row_span, col_span) {
                    break;
                }
                c += 1;
                if r > 10_000 {
                    break;
                }
            }
            if !dense {
                cursor_row = r;
                cursor_col = c + col_span;
            }
            (r, c)
        } else {
            let mut r = if dense { 0 } else { cursor_row };
            let mut c = if dense { 0 } else { cursor_col };
            grid_rows = grid_rows.max(row_span);
            loop {
                if r + row_span > grid_rows {
                    r = 0;
                    c += 1;
                }
                if rect_free(&occupied, r, c, row_span, col_span) {
                    break;
                }
                r += 1;
                if c > 10_000 {
                    break;
                }
            }
            if !dense {
                cursor_row = r + row_span;
                cursor_col = c;
            }
            (r, c)
        };
        occupy(&mut occupied, r, c, row_span, col_span);
        rects[index] = Some(ItemRect {
            row: r,
            row_end: r + row_span,
            col: c,
            col_end: c + col_span,
        });
        grid_cols = grid_cols.max(c + col_span);
        grid_rows = grid_rows.max(r + row_span);
    }
    grid_cols = grid_cols.max(1);

    // Expand implicit tracks with `auto` sizing.
    let mut col_slots: Vec<Slot> = column_slots;
    while col_slots.len() < grid_cols {
        col_slots.push(Slot {
            breadth: GridBreadth::Auto,
            collapsible: false,
        });
    }
    col_slots.truncate(grid_cols);
    let mut row_slot_src: Vec<Slot> = row_slots;
    while row_slot_src.len() < grid_rows {
        row_slot_src.push(Slot {
            breadth: GridBreadth::Auto,
            collapsible: false,
        });
    }
    row_slot_src.truncate(grid_rows);

    let mut col_occupied = vec![false; grid_cols];
    let mut row_occupied = vec![false; grid_rows];
    for rect in rects.iter().flatten() {
        for occupied_col in col_occupied
            .iter_mut()
            .take(rect.col_end.min(grid_cols))
            .skip(rect.col)
        {
            *occupied_col = true;
        }
        for occupied_row in row_occupied
            .iter_mut()
            .take(rect.row_end.min(grid_rows))
            .skip(rect.row)
        {
            *occupied_row = true;
        }
    }

    // Intrinsic column contributions for `auto` tracks.
    let mut col_intrinsic_min = vec![0.0_f32; grid_cols];
    let mut col_intrinsic_max = vec![0.0_f32; grid_cols];
    for (index, &child) in in_flow.iter().enumerate() {
        let Some(rect) = rects[index] else {
            continue;
        };
        let auto_count = (rect.col..rect.col_end.min(grid_cols))
            .filter(|c| is_intrinsic_breadth(&col_slots[*c].breadth))
            .count();
        if auto_count == 0 {
            continue;
        }
        let edges = engine.resolve_edges(child, content_width);
        let (min_width, max_width) = engine.intrinsic_widths(child, content_width);
        let chrome = edges.border.horizontal() + edges.padding.horizontal();
        let max_contribution = max_width.max(min_width).max(0.0) + chrome;
        let min_contribution = min_width.max(0.0) + chrome;
        let max_share = max_contribution / auto_count as f32;
        let min_share = min_contribution / auto_count as f32;
        for (index, breadth) in col_slots
            .iter()
            .enumerate()
            .take(rect.col_end.min(grid_cols))
            .skip(rect.col)
        {
            if is_intrinsic_breadth(&breadth.breadth) {
                col_intrinsic_min[index] = col_intrinsic_min[index].max(min_share);
                col_intrinsic_max[index] = col_intrinsic_max[index].max(max_share);
            }
        }
    }
    let mut col_sizes: Vec<TrackSize> = col_slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let mut size = sizing_for_breadth(
                &slot.breadth,
                content_width,
                col_intrinsic_min[index],
                col_intrinsic_max[index],
            );
            size.inactive = slot.collapsible && !col_occupied[index];
            size
        })
        .collect();
    let (col_free, _col_gap_total, col_active) = size_tracks(
        &mut col_sizes,
        &col_occupied,
        content_width,
        column_gap,
        true,
        matches!(container_style.justify_content, JustifyContent::FlexStart),
    );
    let (justify_offset, justify_between) =
        distribution(container_style.justify_content, col_free, col_active);
    let col_starts = place_positions(
        &col_sizes,
        justify_offset,
        justify_between,
        column_gap,
        col_active,
    );
    let col_widths: Vec<f32> = col_sizes.iter().map(|track| track.size).collect();
    let col_inactive: Vec<bool> = col_sizes.iter().map(|track| track.inactive).collect();

    // Provisional item layout at final cell widths to measure natural heights.
    let mut measures = vec![CellMeasure { outer_height: 0.0 }; item_count];
    for (index, &child) in in_flow.iter().enumerate() {
        let Some(rect) = rects[index] else {
            continue;
        };
        let (cell_x, cell_width) = span_bounds(
            &col_starts,
            &col_widths,
            &col_inactive,
            rect.col,
            rect.col_end,
        );
        let horizontal = item_horizontal(
            engine,
            child,
            cell_width,
            None,
            container_style.justify_items,
        )?;
        let cb = ContainingBlock {
            x: 0.0,
            y: 0.0,
            width: cell_width,
            height: None,
        };
        engine.layout_box_at(child, 0.0, 0.0, cb, horizontal, None, false)?;
        let measured_height = engine.boxes[child.0].border_box.height.max(0.0);
        let edges = engine.resolve_edges(child, cell_width);
        let _ = cell_x;
        measures[index] = CellMeasure {
            outer_height: measured_height + edges.margin_top + edges.margin_bottom,
        };
    }

    // Intrinsic row contributions.
    let mut row_intrinsic = vec![0.0_f32; grid_rows];
    for (index, rect) in rects.iter().enumerate() {
        let Some(rect) = rect else {
            continue;
        };
        let row_span = rect.row_end.saturating_sub(rect.row).max(1) as f32;
        let share = measures[index].outer_height / row_span;
        for entry in row_intrinsic
            .iter_mut()
            .take(rect.row_end.min(grid_rows))
            .skip(rect.row)
        {
            *entry = entry.max(share);
        }
    }
    let mut row_sizes: Vec<TrackSize> = row_slot_src
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let available = explicit_content_height.unwrap_or(0.0);
            let mut size = sizing_for_breadth(
                &slot.breadth,
                available,
                row_intrinsic[index],
                row_intrinsic[index],
            );
            if explicit_content_height.is_none() && contains_fr_breadth(&slot.breadth) {
                // In an auto-height grid, flexible rows size to their content
                // (including minmax(..., 1fr) rows) instead of collapsing.
                size.base = size.base.max(row_intrinsic[index]);
                size.limit = size.limit.max(size.base);
                size.fr = 0.0;
                size.auto = false;
            }
            size.inactive = slot.collapsible && !row_occupied[index];
            size
        })
        .collect();
    let (_row_free, _row_gap_total, row_active) = size_tracks(
        &mut row_sizes,
        &row_occupied,
        explicit_content_height.unwrap_or(0.0),
        row_gap,
        explicit_content_height.is_some(),
        explicit_content_height.is_some()
            && matches!(container_style.align_content, AlignContent::Stretch),
    );
    let total_rows_height: f32 = row_sizes
        .iter()
        .filter(|track| !track.inactive)
        .map(|track| track.size)
        .sum::<f32>()
        + row_gap * row_active.saturating_sub(1) as f32;
    let container_free = explicit_content_height
        .map(|height| (height - total_rows_height).max(0.0))
        .unwrap_or(0.0);
    let (align_offset, align_between) =
        align_distribution(container_style.align_content, container_free, row_active);
    let row_starts = place_positions(&row_sizes, align_offset, align_between, row_gap, row_active);
    let row_heights: Vec<f32> = row_sizes.iter().map(|track| track.size).collect();
    let row_inactive: Vec<bool> = row_sizes.iter().map(|track| track.inactive).collect();

    // Final item layout and alignment within each grid area.
    for (index, &child) in in_flow.iter().enumerate() {
        let Some(rect) = rects[index] else {
            continue;
        };
        let (cell_x, cell_width) = span_bounds(
            &col_starts,
            &col_widths,
            &col_inactive,
            rect.col,
            rect.col_end,
        );
        let (cell_y, cell_height) = span_bounds(
            &row_starts,
            &row_heights,
            &row_inactive,
            rect.row,
            rect.row_end,
        );
        let item_style = engine.boxes[child.0].style.clone();
        let horizontal = item_horizontal(
            engine,
            child,
            cell_width,
            Some(cell_height),
            container_style.justify_items,
        )?;
        let edges = engine.resolve_edges(child, cell_width);
        let outer_width = horizontal.border_box_width + edges.margin_left + edges.margin_right;
        let x_offset = match container_style.justify_items {
            JustifyItems::Stretch | JustifyItems::Start => edges.margin_left,
            JustifyItems::Center => edges.margin_left + (cell_width - outer_width) / 2.0,
            JustifyItems::End => edges.margin_left + cell_width - outer_width,
        };
        let valign = vertical_alignment(container_style.align_items, item_style.align_self);
        let height_auto = matches!(item_style.height, ComputedLengthPercentageAuto::Auto);
        let auto_vertical_margin = edges.margin_top_auto || edges.margin_bottom_auto;
        let stretch_height = valign == VAlign::Stretch && height_auto && !auto_vertical_margin;
        let measured_outer = measures[index].outer_height;
        let y_offset = match valign {
            VAlign::Stretch | VAlign::Start => edges.margin_top,
            VAlign::Center => edges.margin_top + (cell_height - measured_outer) / 2.0,
            VAlign::End => edges.margin_top + cell_height - measured_outer,
        };
        let forced_height = if stretch_height {
            let chrome_v = edges.border.vertical() + edges.padding.vertical();
            Some((cell_height - edges.margin_top - edges.margin_bottom - chrome_v).max(0.0))
        } else {
            None
        };
        let cb = ContainingBlock {
            x: content_x + cell_x,
            y: content_y + cell_y,
            width: cell_width,
            height: Some(cell_height),
        };
        engine.layout_box_at(
            child,
            content_x + cell_x + x_offset,
            content_y + cell_y + y_offset,
            cb,
            horizontal,
            forced_height,
            false,
        )?;
    }

    Ok(total_rows_height.max(0.0))
}
