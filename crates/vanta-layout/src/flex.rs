//! Flexbox layout within the documented VANTA layout model.

use vanta_style::{
    AlignContent, AlignItems, AlignSelf, BoxSizing, ComputedLengthPercentage,
    ComputedLengthPercentageAuto, FlexDirection, FlexWrap, JustifyContent,
};

use crate::engine::{BoxEdges, ContainingBlock, Engine, Horizontal};
use crate::geometry::{Edges, Point};
use crate::tree::{BoxId, LayoutError};

#[derive(Debug, Clone)]
pub(crate) struct FlexItem {
    id: BoxId,
    index: usize,
    edges: BoxEdges,
    basis_content_main: f32,
    border_main: f32,
    content_main: f32,
    content_cross: f32,
    border_cross: f32,
    chrome_main: f32,
    chrome_cross: f32,
    align: AlignSelf,
    cross_size_property_auto: bool,
    grow: f32,
    shrink: f32,
    order: i32,
    // Main axis physical margins are left/right for row and top/bottom for column.
    // Cross axis physical margins are top/bottom for row and left/right for column.
}

impl FlexItem {
    fn main_margin_start(&self, row: bool) -> f32 {
        if row {
            self.edges.margin_left
        } else {
            self.edges.margin_top
        }
    }
    fn main_margin_end(&self, row: bool) -> f32 {
        if row {
            self.edges.margin_right
        } else {
            self.edges.margin_bottom
        }
    }
    fn cross_margin_start(&self, row: bool) -> f32 {
        if row {
            self.edges.margin_top
        } else {
            self.edges.margin_left
        }
    }
    fn cross_margin_end(&self, row: bool) -> f32 {
        if row {
            self.edges.margin_bottom
        } else {
            self.edges.margin_right
        }
    }
    fn main_margin_sum(&self, row: bool) -> f32 {
        self.main_margin_start(row) + self.main_margin_end(row)
    }
    fn cross_margin_sum(&self, row: bool) -> f32 {
        self.cross_margin_start(row) + self.cross_margin_end(row)
    }
    fn auto_main_start(&self, row: bool) -> bool {
        if row {
            self.edges.margin_left_auto
        } else {
            self.edges.margin_top_auto
        }
    }
    fn auto_main_end(&self, row: bool) -> bool {
        if row {
            self.edges.margin_right_auto
        } else {
            self.edges.margin_bottom_auto
        }
    }
    fn auto_cross_start(&self, row: bool) -> bool {
        if row {
            self.edges.margin_top_auto
        } else {
            self.edges.margin_left_auto
        }
    }
    fn auto_cross_end(&self, row: bool) -> bool {
        if row {
            self.edges.margin_bottom_auto
        } else {
            self.edges.margin_right_auto
        }
    }
    fn add_main_start_margin(&mut self, row: bool, value: f32) {
        if row {
            self.edges.margin_left += value;
        } else {
            self.edges.margin_top += value;
        }
    }
    fn add_main_end_margin(&mut self, row: bool, value: f32) {
        if row {
            self.edges.margin_right += value;
        } else {
            self.edges.margin_bottom += value;
        }
    }
    fn add_cross_start_margin(&mut self, row: bool, value: f32) {
        if row {
            self.edges.margin_top += value;
        } else {
            self.edges.margin_left += value;
        }
    }
    fn add_cross_end_margin(&mut self, row: bool, value: f32) {
        if row {
            self.edges.margin_bottom += value;
        } else {
            self.edges.margin_right += value;
        }
    }
    fn outer_base_main(&self, row: bool) -> f32 {
        self.basis_content_main + self.chrome_main + self.main_margin_sum(row)
    }
    fn outer_main(&self, row: bool) -> f32 {
        self.border_main + self.main_margin_sum(row)
    }
    fn outer_cross(&self, row: bool) -> f32 {
        self.border_cross + self.cross_margin_sum(row)
    }
}

fn resolved_total(value: ComputedLengthPercentageAuto, base: Option<f32>) -> Option<f32> {
    match value {
        ComputedLengthPercentageAuto::Auto => None,
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(px)) => Some(px),
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Percent(percent)) => {
            base.map(|base| base * percent / 100.0)
        }
    }
}

fn content_from_total(total: f32, chrome: f32, box_sizing: BoxSizing) -> f32 {
    match box_sizing {
        BoxSizing::ContentBox => total.max(0.0),
        BoxSizing::BorderBox => (total - chrome).max(0.0),
    }
}

fn resolve_dimension_content(
    value: ComputedLengthPercentageAuto,
    base: Option<f32>,
    chrome: f32,
    box_sizing: BoxSizing,
) -> Option<f32> {
    resolved_total(value, base).map(|total| content_from_total(total, chrome, box_sizing))
}

fn justify_distribution(justify: JustifyContent, free: f32, count: usize) -> (f32, f32) {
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

fn align_content_distribution(align: AlignContent, free: f32, count: usize) -> (f32, f32) {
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

fn resolved_align(items: AlignItems, item: AlignSelf) -> AlignSelf {
    match item {
        AlignSelf::Auto => match items {
            AlignItems::Stretch => AlignSelf::Stretch,
            AlignItems::FlexStart => AlignSelf::FlexStart,
            AlignItems::FlexEnd => AlignSelf::FlexEnd,
            AlignItems::Center => AlignSelf::Center,
        },
        other => other,
    }
}

fn make_horizontal(mut base: Horizontal, edges: BoxEdges, content_width: f32) -> Horizontal {
    let chrome_h = edges.border.horizontal() + edges.padding.horizontal();
    base.edges = edges;
    base.content_width = content_width.max(0.0);
    base.border_box_width = base.content_width + chrome_h;
    base
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_flex_contents(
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
    let row = matches!(
        container_style.flex_direction,
        FlexDirection::Row | FlexDirection::RowReverse
    );
    let reverse_main = matches!(
        container_style.flex_direction,
        FlexDirection::RowReverse | FlexDirection::ColumnReverse
    );
    let wrap = container_style.flex_wrap != FlexWrap::NoWrap;
    let reverse_cross = container_style.flex_wrap == FlexWrap::WrapReverse;
    let main_gap = if row {
        container_style.column_gap
    } else {
        container_style.row_gap
    };
    let cross_gap = if row {
        container_style.row_gap
    } else {
        container_style.column_gap
    };
    let container_cross_definite = if row {
        explicit_content_height
    } else {
        Some(content_width)
    };
    let main_base_for_percent = if row {
        Some(content_width)
    } else {
        explicit_content_height
    };

    let mut items: Vec<FlexItem> = Vec::new();
    for (index, child) in children.into_iter().enumerate() {
        if engine.boxes[child.0].out_of_flow {
            engine.boxes[child.0].static_position = Point::new(content_x, content_y);
            continue;
        }
        let style = engine.boxes[child.0].style.clone();
        let edges = engine.resolve_edges(child, content_width);
        let chrome_main = if row {
            edges.border.horizontal() + edges.padding.horizontal()
        } else {
            edges.border.vertical() + edges.padding.vertical()
        };
        let chrome_cross = if row {
            edges.border.vertical() + edges.padding.vertical()
        } else {
            edges.border.horizontal() + edges.padding.horizontal()
        };
        let align = resolved_align(container_style.align_items, style.align_self);
        let main_value = if row { style.width } else { style.height };
        let cross_value = if row { style.height } else { style.width };
        let cross_size_property_auto = matches!(cross_value, ComputedLengthPercentageAuto::Auto);
        let main_dimension_content = resolve_dimension_content(
            main_value,
            main_base_for_percent,
            chrome_main,
            style.box_sizing,
        );
        let basis_content_main = match style.flex_basis {
            ComputedLengthPercentageAuto::Auto => {
                if let Some(content) = main_dimension_content {
                    content
                } else if row {
                    let (min_width, max_width) = engine.intrinsic_widths(child, content_width);
                    max_width.max(min_width).max(0.0)
                } else {
                    // Column with auto height: measure natural height at the
                    // provisional cross width.
                    let provisional = provisional_cross_horizontal(
                        engine,
                        child,
                        &edges,
                        content_width,
                        explicit_content_height,
                        align,
                        &style,
                    )?;
                    let item_cb = ContainingBlock {
                        x: 0.0,
                        y: 0.0,
                        width: content_width,
                        height: explicit_content_height,
                    };
                    engine.layout_box_at(child, 0.0, 0.0, item_cb, provisional, None, false)?;
                    engine.boxes[child.0].content_box.height.max(0.0)
                }
            }
            ComputedLengthPercentageAuto::Length(inner) => {
                match resolve_len_percent_or_none(inner, main_base_for_percent) {
                    Some(total) => content_from_total(total, chrome_main, style.box_sizing),
                    None => {
                        // Percentage flex-basis against an indefinite main size
                        // behaves as `auto` and measures intrinsic content.
                        let provisional = provisional_cross_horizontal(
                            engine,
                            child,
                            &edges,
                            content_width,
                            explicit_content_height,
                            align,
                            &style,
                        )?;
                        let item_cb = ContainingBlock {
                            x: 0.0,
                            y: 0.0,
                            width: content_width,
                            height: explicit_content_height,
                        };
                        engine.layout_box_at(child, 0.0, 0.0, item_cb, provisional, None, false)?;
                        engine.boxes[child.0].content_box.height.max(0.0)
                    }
                }
            }
        };
        let provisional_cross = resolve_dimension_content(
            cross_value,
            if row {
                explicit_content_height
            } else {
                Some(content_width)
            },
            chrome_cross,
            style.box_sizing,
        );
        let mut item = FlexItem {
            id: child,
            index,
            edges,
            basis_content_main: basis_content_main.max(0.0),
            border_main: (basis_content_main.max(0.0) + chrome_main).max(chrome_main),
            content_main: basis_content_main.max(0.0),
            content_cross: provisional_cross.unwrap_or(0.0),
            border_cross: provisional_cross
                .map(|content| content + chrome_cross)
                .unwrap_or(0.0),
            chrome_main,
            chrome_cross,
            align,
            cross_size_property_auto,
            grow: style.flex_grow.max(0.0),
            shrink: style.flex_shrink.max(0.0),
            order: style.order,
        };
        // For row auto cross size starts zero; for column auto width we use
        // the provisional width computed above.
        if row && cross_size_property_auto {
            item.content_cross = 0.0;
            item.border_cross = 0.0;
        }
        if !row && cross_size_property_auto {
            let provisional = provisional_cross_horizontal(
                engine,
                child,
                &item.edges,
                content_width,
                explicit_content_height,
                item.align,
                &style,
            )?;
            item.content_cross = provisional.content_width;
            item.border_cross = provisional.border_box_width;
        }
        items.push(item);
    }
    // Stable order by flex order, then DOM order.
    items.sort_by_key(|item| (item.order, item.index));
    if items.is_empty() {
        return Ok(0.0);
    }

    let items_base_outer: f32 = items
        .iter()
        .map(|item| item.outer_base_main(row))
        .sum::<f32>()
        + main_gap * (items.len().saturating_sub(1)) as f32;
    let available_main = if row {
        content_width
    } else {
        explicit_content_height.unwrap_or(items_base_outer)
    };
    let column_auto = !row && explicit_content_height.is_none();
    let can_wrap = wrap && !column_auto;

    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut current_outer = 0.0_f32;
    for (index, item) in items.iter().enumerate() {
        let outer = item.outer_base_main(row);
        if can_wrap
            && !current.is_empty()
            && current_outer + main_gap + outer > available_main + 0.001
        {
            lines.push(std::mem::take(&mut current));
            current_outer = 0.0;
        }
        if !current.is_empty() {
            current_outer += main_gap;
        }
        current_outer += outer;
        current.push(index);
    }
    if !current.is_empty() {
        lines.push(current);
    }

    // Resolve flexible lengths per line and record forward main-axis outer starts.
    let mut main_outer_start = vec![0.0_f32; items.len()];
    let mut main_used_per_line: Vec<f32> = Vec::with_capacity(lines.len());
    for line in &lines {
        let count = line.len();
        let gaps_total = main_gap * count.saturating_sub(1) as f32;
        let base_used = line
            .iter()
            .map(|idx| items[*idx].outer_base_main(row))
            .sum::<f32>()
            + gaps_total;
        let free = available_main - base_used;
        if free > 0.0 {
            let total_grow: f32 = line.iter().map(|idx| items[*idx].grow).sum();
            if total_grow > 0.0 {
                for idx in line {
                    let increase = free * items[*idx].grow / total_grow;
                    items[*idx].border_main =
                        (items[*idx].border_main + increase).max(items[*idx].chrome_main);
                    items[*idx].content_main =
                        (items[*idx].border_main - items[*idx].chrome_main).max(0.0);
                }
            }
        } else if free < 0.0 {
            for _ in 0..8 {
                let used = line
                    .iter()
                    .map(|idx| items[*idx].outer_main(row))
                    .sum::<f32>()
                    + gaps_total;
                let overflow = used - available_main;
                if overflow <= 0.001 {
                    break;
                }
                let mut scaled: Vec<(usize, f32)> = Vec::new();
                let mut total_scaled = 0.0_f32;
                for idx in line {
                    let item = &items[*idx];
                    if item.shrink > 0.0 && item.border_main > item.chrome_main + 0.0001 {
                        let factor = item.shrink * item.basis_content_main.max(0.0);
                        if factor > 0.0 {
                            scaled.push((*idx, factor));
                            total_scaled += factor;
                        }
                    }
                }
                if total_scaled <= 0.0 {
                    break;
                }
                let mut changed = false;
                for (idx, factor) in scaled {
                    let item = &mut items[idx];
                    let reduction = overflow * factor / total_scaled;
                    let new_border = (item.border_main - reduction).max(item.chrome_main);
                    if (item.border_main - new_border).abs() > 0.0001 {
                        changed = true;
                    }
                    item.border_main = new_border;
                    item.content_main = (new_border - item.chrome_main).max(0.0);
                }
                if !changed {
                    break;
                }
            }
        }
        // Main-axis auto margins absorb positive free space before justify-content.
        let used_after_flex = line
            .iter()
            .map(|idx| items[*idx].outer_main(row))
            .sum::<f32>()
            + gaps_total;
        let free_after_flex = available_main - used_after_flex;
        if free_after_flex > 0.0 {
            let mut auto_count = 0usize;
            for idx in line {
                if items[*idx].auto_main_start(row) {
                    auto_count += 1;
                }
                if items[*idx].auto_main_end(row) {
                    auto_count += 1;
                }
            }
            if auto_count > 0 {
                let share = free_after_flex / auto_count as f32;
                for idx in line {
                    if items[*idx].auto_main_start(row) {
                        items[*idx].add_main_start_margin(row, share);
                    }
                    if items[*idx].auto_main_end(row) {
                        items[*idx].add_main_end_margin(row, share);
                    }
                }
            }
        }
        let used_final = line
            .iter()
            .map(|idx| items[*idx].outer_main(row))
            .sum::<f32>()
            + gaps_total;
        let free_final = (available_main - used_final).max(0.0);
        let (offset, between_extra) =
            justify_distribution(container_style.justify_content, free_final, count);
        let mut cursor = offset;
        for idx in line {
            let outer_size = items[*idx].outer_main(row);
            main_outer_start[*idx] = cursor;
            cursor += outer_size + main_gap + between_extra;
        }
        main_used_per_line.push(used_final);
    }

    // Preliminary layout to determine each item's cross size.
    let item_cb = ContainingBlock {
        x: 0.0,
        y: 0.0,
        width: content_width,
        height: explicit_content_height,
    };
    for item in &mut items {
        if row {
            let base = engine.resolve_horizontal(
                item.id,
                content_width,
                item_cb.height,
                Some(item.content_main),
                false,
                false,
            )?;
            let edges = item.edges;
            let horizontal = make_horizontal(base, edges, item.content_main);
            engine.layout_box_at(item.id, 0.0, 0.0, item_cb, horizontal, None, false)?;
            let border_height = engine.boxes[item.id.0].border_box.height;
            item.border_cross = border_height;
            item.content_cross = (border_height - item.chrome_cross).max(0.0);
        } else {
            let base = engine.resolve_horizontal(
                item.id,
                content_width,
                item_cb.height,
                Some(item.content_cross),
                false,
                false,
            )?;
            let horizontal = make_horizontal(base, item.edges, item.content_cross);
            engine.layout_box_at(
                item.id,
                0.0,
                0.0,
                item_cb,
                horizontal,
                Some(item.content_main),
                false,
            )?;
            item.border_cross = item.content_cross + item.chrome_cross;
        }
    }

    // Compute line cross sizes.
    let mut line_cross_sizes: Vec<f32> = lines
        .iter()
        .map(|line| {
            line.iter()
                .map(|idx| items[*idx].outer_cross(row))
                .fold(0.0_f32, f32::max)
        })
        .collect();
    let line_count = lines.len();
    if let Some(container_cross) = container_cross_definite {
        if line_count == 1 {
            line_cross_sizes[0] = container_cross;
        } else if container_style.align_content == AlignContent::Stretch {
            let total_lines = line_cross_sizes.iter().sum::<f32>()
                + cross_gap * line_count.saturating_sub(1) as f32;
            let free_cross = container_cross - total_lines;
            if free_cross > 0.0 {
                let extra = free_cross / line_count as f32;
                for size in &mut line_cross_sizes {
                    *size += extra;
                }
            }
        }
    }

    // Stretch items with auto cross size in the cross axis.
    for (line_index, line) in lines.iter().enumerate() {
        let line_cross = line_cross_sizes[line_index];
        for idx in line {
            let item = &mut items[*idx];
            if item.align != AlignSelf::Stretch || !item.cross_size_property_auto {
                continue;
            }
            if item.auto_cross_start(row) || item.auto_cross_end(row) {
                continue;
            }
            if row {
                let target_content =
                    (line_cross - item.cross_margin_sum(row) - item.chrome_cross).max(0.0);
                if (target_content - item.content_cross).abs() > 0.001 {
                    let base = engine.resolve_horizontal(
                        item.id,
                        content_width,
                        item_cb.height,
                        Some(item.content_main),
                        false,
                        false,
                    )?;
                    let horizontal = make_horizontal(base, item.edges, item.content_main);
                    engine.layout_box_at(
                        item.id,
                        0.0,
                        0.0,
                        item_cb,
                        horizontal,
                        Some(target_content),
                        false,
                    )?;
                    item.content_cross = target_content;
                    item.border_cross = target_content + item.chrome_cross;
                }
            } else {
                let target_content =
                    (line_cross - item.cross_margin_sum(row) - item.chrome_cross).max(0.0);
                if (target_content - item.content_cross).abs() > 0.001 {
                    let base = engine.resolve_horizontal(
                        item.id,
                        content_width,
                        item_cb.height,
                        Some(target_content),
                        false,
                        false,
                    )?;
                    let horizontal = make_horizontal(base, item.edges, target_content);
                    engine.layout_box_at(
                        item.id,
                        0.0,
                        0.0,
                        item_cb,
                        horizontal,
                        Some(item.content_main),
                        false,
                    )?;
                    item.content_cross = target_content;
                    item.border_cross = target_content + item.chrome_cross;
                }
            }
        }
    }

    let total_lines_cross =
        line_cross_sizes.iter().sum::<f32>() + cross_gap * line_count.saturating_sub(1) as f32;
    let container_content_height = if row {
        explicit_content_height.unwrap_or(total_lines_cross)
    } else if column_auto {
        main_used_per_line.iter().copied().sum::<f32>()
            + main_gap * lines.len().saturating_sub(1) as f32
    } else {
        explicit_content_height.unwrap_or(0.0)
    };
    let container_cross_used = if row {
        container_content_height
    } else {
        content_width
    };
    let free_cross = (container_cross_used - total_lines_cross).max(0.0);
    let (line_offset, line_between) =
        align_content_distribution(container_style.align_content, free_cross, line_count);
    let mut line_forward_start = line_offset;
    let mut line_starts = Vec::with_capacity(line_count);
    for line_cross in &line_cross_sizes {
        let forward = line_forward_start;
        let physical = if reverse_cross {
            container_cross_used - (forward + *line_cross)
        } else {
            forward
        };
        line_starts.push(physical);
        line_forward_start += *line_cross + cross_gap + line_between;
    }

    for (line_index, line) in lines.iter().enumerate() {
        let line_cross = line_cross_sizes[line_index];
        let line_start = line_starts[line_index];
        for idx in line {
            let item = &mut items[*idx];
            let outer_cross =
                item.border_cross + item.cross_margin_start(row) + item.cross_margin_end(row);
            let free_item = line_cross - outer_cross;
            if free_item > 0.0 && (item.auto_cross_start(row) || item.auto_cross_end(row)) {
                let mut auto_count = 0usize;
                if item.auto_cross_start(row) {
                    auto_count += 1;
                }
                if item.auto_cross_end(row) {
                    auto_count += 1;
                }
                let share = free_item / auto_count as f32;
                if item.auto_cross_start(row) {
                    item.add_cross_start_margin(row, share);
                }
                if item.auto_cross_end(row) {
                    item.add_cross_end_margin(row, share);
                }
            }
            let remaining = line_cross
                - item.border_cross
                - item.cross_margin_start(row)
                - item.cross_margin_end(row);
            let cross_pos = match item.align {
                AlignSelf::Auto | AlignSelf::FlexStart | AlignSelf::Stretch => {
                    line_start + item.cross_margin_start(row)
                }
                AlignSelf::FlexEnd => {
                    line_start + line_cross - item.cross_margin_end(row) - item.border_cross
                }
                AlignSelf::Center => line_start + item.cross_margin_start(row) + remaining / 2.0,
            };
            let outer_start = main_outer_start[*idx];
            let outer_size = item.outer_main(row);
            let main_border_pos = if reverse_main {
                let outer_physical = available_main - (outer_start + outer_size);
                if row {
                    outer_physical + item.edges.margin_left
                } else {
                    outer_physical + item.edges.margin_top
                }
            } else if row {
                outer_start + item.edges.margin_left
            } else {
                outer_start + item.edges.margin_top
            };
            let (target_x, target_y) = if row {
                (content_x + main_border_pos, content_y + cross_pos)
            } else {
                (content_x + cross_pos, content_y + main_border_pos)
            };
            let current_x = engine.boxes[item.id.0].border_box.x;
            let current_y = engine.boxes[item.id.0].border_box.y;
            let dx = target_x - current_x;
            let dy = target_y - current_y;
            let edges = item.edges;
            let item_id = item.id;
            let margin = Edges::new(
                edges.margin_top,
                edges.margin_right,
                edges.margin_bottom,
                edges.margin_left,
            );
            engine.translate_inflow_subtree(item_id, dx, dy);
            engine.boxes[item_id.0].margin = margin;
        }
    }

    // The parent sets the final content height from this natural height.
    Ok(container_content_height.max(0.0))
}

fn resolve_len_percent_or_none(value: ComputedLengthPercentage, base: Option<f32>) -> Option<f32> {
    match value {
        ComputedLengthPercentage::Px(px) => Some(px),
        ComputedLengthPercentage::Percent(percent) => base.map(|base| base * percent / 100.0),
    }
}

fn provisional_cross_horizontal(
    engine: &Engine<'_>,
    id: BoxId,
    edges: &BoxEdges,
    content_width: f32,
    cb_height: Option<f32>,
    align: AlignSelf,
    style: &vanta_style::ComputedStyle,
) -> Result<Horizontal, LayoutError> {
    let base = match style.width {
        ComputedLengthPercentageAuto::Auto => {
            let auto_margin = edges.margin_left_auto || edges.margin_right_auto;
            if align == AlignSelf::Stretch && !auto_margin {
                let chrome_h = edges.border.horizontal() + edges.padding.horizontal();
                let content =
                    (content_width - edges.margin_left - edges.margin_right - chrome_h).max(0.0);
                engine.resolve_horizontal(
                    id,
                    content_width,
                    cb_height,
                    Some(content),
                    false,
                    false,
                )?
            } else {
                engine.resolve_horizontal(id, content_width, cb_height, None, true, false)?
            }
        }
        ComputedLengthPercentageAuto::Length(_) => {
            engine.resolve_horizontal(id, content_width, cb_height, None, false, false)?
        }
    };
    Ok(make_horizontal(base, *edges, base.content_width))
}
