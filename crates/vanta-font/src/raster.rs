//! Glyph outline rasterizer with bounded supersampled scanline coverage.

use crate::outline::{Edge, flatten};

const SUBROWS: usize = 4;

/// Rasterized glyph coverage bitmap.
#[derive(Debug, Clone, PartialEq)]
pub struct RasterizedGlyph {
    /// Bitmap width in pixels.
    pub width: u32,
    /// Bitmap height in pixels.
    pub height: u32,
    /// Horizontal offset from the pen position to the bitmap left edge.
    pub left: i32,
    /// Vertical offset from the baseline up to the bitmap top edge.
    pub top: i32,
    /// Pen advance in pixels.
    pub advance: f32,
    /// Row-major 8-bit alpha coverage values (`width * height` bytes).
    pub coverage: Vec<u8>,
}

/// Returns the rasterized glyph or `None` when it has no pixels or exceeds
/// `max_dimension`.
pub(crate) fn rasterize(
    ops: &[crate::outline::OutlineOp],
    units_per_em: f32,
    font_size_px: f32,
    advance_units: f32,
    max_dimension: u32,
) -> Option<RasterizedGlyph> {
    if !font_size_px.is_finite()
        || font_size_px <= 0.0
        || !units_per_em.is_finite()
        || units_per_em <= 0.0
        || !advance_units.is_finite()
    {
        return None;
    }
    let scale = font_size_px / units_per_em;
    let advance = advance_units * scale;
    if ops.is_empty() {
        return Some(RasterizedGlyph {
            width: 0,
            height: 0,
            left: 0,
            top: 0,
            advance,
            coverage: Vec::new(),
        });
    }
    let edges = flatten(ops, scale, 0.0, 0.0)?;
    if edges.is_empty() {
        return Some(RasterizedGlyph {
            width: 0,
            height: 0,
            left: 0,
            top: 0,
            advance,
            coverage: Vec::new(),
        });
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for edge in &edges {
        min_x = min_x.min(edge.x0).min(edge.x1);
        max_x = max_x.max(edge.x0).max(edge.x1);
        min_y = min_y.min(edge.y0).min(edge.y1);
        max_y = max_y.max(edge.y0).max(edge.y1);
    }
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return None;
    }
    // Device y grows downward and the baseline is y = 0.
    let left = (min_x.floor() as i64).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let right = (max_x.ceil() as i64).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let top_device = (min_y.floor() as i64).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let bottom_device =
        (max_y.ceil() as i64).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let width_i = (i64::from(right) - i64::from(left)).max(0);
    let height_i = (i64::from(bottom_device) - i64::from(top_device)).max(0);
    if width_i <= 0 || height_i <= 0 {
        return Some(RasterizedGlyph {
            width: 0,
            height: 0,
            left: 0,
            top: 0,
            advance,
            coverage: Vec::new(),
        });
    }
    let width = u32::try_from(width_i).ok()?;
    let height = u32::try_from(height_i).ok()?;
    if width > max_dimension || height > max_dimension {
        return None;
    }
    let pixel_count = u64::from(width) * u64::from(height);
    if pixel_count > 16_000_000 {
        return None;
    }
    let mut accumulation = vec![0u16; pixel_count as usize];
    let top_f = top_device as f32;
    let total_rows = height as usize * SUBROWS;
    let mut crossings: Vec<(f32, i32)> = Vec::new();
    for row in 0..total_rows {
        let sample_y = top_f + (row as f32 + 0.5) / SUBROWS as f32;
        crossings.clear();
        for edge in &edges {
            crossings_of(edge, sample_y, &mut crossings);
        }
        if crossings.is_empty() {
            continue;
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0i32;
        let mut start_x = 0.0f32;
        let pixel_row = row / SUBROWS;
        let row_offset = pixel_row * width as usize;
        for (x, delta) in &crossings {
            let previous = winding;
            winding += *delta;
            if previous == 0 && winding != 0 {
                start_x = *x;
            } else if previous != 0 && winding == 0 {
                accumulate_span(
                    start_x,
                    *x,
                    left,
                    width,
                    &mut accumulation[row_offset..row_offset + width as usize],
                );
            }
        }
    }
    let mut coverage = Vec::with_capacity(pixel_count as usize);
    let divisor = SUBROWS as u32;
    for value in accumulation {
        let scaled = (u32::from(value) + divisor / 2) / divisor;
        coverage.push(scaled.min(255) as u8);
    }
    Some(RasterizedGlyph {
        width,
        height,
        left,
        top: (-i64::from(top_device)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        advance,
        coverage,
    })
}

fn crossings_of(edge: &Edge, sample_y: f32, out: &mut Vec<(f32, i32)>) {
    let (y0, y1) = (edge.y0, edge.y1);
    let (x0, x1) = (edge.x0, edge.x1);
    if y0 == y1 {
        return;
    }
    let (top, bottom, top_x, bottom_x, direction) = if y0 < y1 {
        (y0, y1, x0, x1, 1)
    } else {
        (y1, y0, x1, x0, -1)
    };
    if sample_y < top || sample_y >= bottom {
        return;
    }
    let t = (sample_y - top) / (bottom - top);
    let x = top_x + (bottom_x - top_x) * t;
    if x.is_finite() {
        out.push((x, direction));
    }
}

fn accumulate_span(start_x: f32, end_x: f32, left: i32, width: u32, row: &mut [u16]) {
    if end_x <= start_x {
        return;
    }
    let row_left = left as f64;
    let row_right = row_left + f64::from(width);
    let span_start = f64::from(start_x).max(row_left);
    let span_end = f64::from(end_x).min(row_right);
    if span_end <= span_start {
        return;
    }
    let mut x = span_start;
    while x < span_end {
        let pixel = (x.floor() as i64 - i64::from(left)).clamp(0, i64::from(width) - 1) as usize;
        let pixel_end = row_left + (pixel as f64 + 1.0);
        let segment_end = span_end.min(pixel_end);
        let overlap = (segment_end - x).max(0.0);
        let units = (overlap * 256.0).round() as u32;
        if let Some(slot) = row.get_mut(pixel) {
            *slot = slot.saturating_add(u16::try_from(units.min(256)).unwrap_or(256));
        }
        x = segment_end;
    }
}
