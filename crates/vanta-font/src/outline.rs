//! Bounded outline representation and flattening to line edges.

/// Quadratic control point and end point in font units.
pub(crate) const MAX_OUTLINE_POINTS: usize = 16_384;

/// One outline segment in font units (y increases upward).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum OutlineOp {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A flattened line segment in device coordinates.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    pub(crate) x0: f32,
    pub(crate) y0: f32,
    pub(crate) x1: f32,
    pub(crate) y1: f32,
}

/// Flattens an outline in font units into device-space edges.
///
/// `scale` converts font units to pixels. The caller has already validated it
/// as finite and positive. `origin_x`/`origin_y` are the pen position and
/// baseline in device pixels (y down). Returns `None` when the point budget is
/// exceeded.
pub(crate) fn flatten(
    ops: &[OutlineOp],
    scale: f32,
    origin_x: f32,
    origin_y: f32,
) -> Option<Vec<Edge>> {
    let mut edges = Vec::new();
    let mut current = (0.0f32, 0.0f32);
    let mut contour_start = (0.0f32, 0.0f32);
    let mut has_contour = false;

    let map = |x: f32, y: f32| (origin_x + x * scale, origin_y - y * scale);
    let push_edge = |a: (f32, f32), b: (f32, f32), edges: &mut Vec<Edge>| {
        if !a.0.is_finite()
            || !a.1.is_finite()
            || !b.0.is_finite()
            || !b.1.is_finite()
            || edges.len() >= MAX_OUTLINE_POINTS * 4
        {
            return;
        }
        if (a.0 - b.0).abs() < 1.0e-6 && (a.1 - b.1).abs() < 1.0e-6 {
            return;
        }
        edges.push(Edge {
            x0: a.0,
            y0: a.1,
            x1: b.0,
            y1: b.1,
        });
    };

    for op in ops {
        match *op {
            OutlineOp::MoveTo(x, y) => {
                let point = map(x, y);
                current = point;
                contour_start = point;
                has_contour = true;
            }
            OutlineOp::LineTo(x, y) => {
                let next = map(x, y);
                if has_contour {
                    push_edge(current, next, &mut edges);
                }
                current = next;
            }
            OutlineOp::QuadTo(cx, cy, x, y) => {
                let control = map(cx, cy);
                let end = map(x, y);
                if has_contour {
                    let chord = distance(current, control).max(distance(control, end));
                    let steps = subdivisions(chord, 2, 24);
                    let mut previous = current;
                    for step in 1..=steps {
                        let t = step as f32 / steps as f32;
                        let point = quadratic(current, control, end, t);
                        push_edge(previous, point, &mut edges);
                        previous = point;
                    }
                }
                current = end;
            }
            OutlineOp::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                let c1 = map(c1x, c1y);
                let c2 = map(c2x, c2y);
                let end = map(x, y);
                if has_contour {
                    let chord = distance(current, c1)
                        .max(distance(c1, c2))
                        .max(distance(c2, end));
                    let steps = subdivisions(chord, 2, 32);
                    let mut previous = current;
                    for step in 1..=steps {
                        let t = step as f32 / steps as f32;
                        let point = cubic(current, c1, c2, end, t);
                        push_edge(previous, point, &mut edges);
                        previous = point;
                    }
                }
                current = end;
            }
            OutlineOp::Close => {
                if has_contour {
                    push_edge(current, contour_start, &mut edges);
                }
                current = contour_start;
            }
        }
    }
    if edges.len() > MAX_OUTLINE_POINTS * 4 {
        return None;
    }
    Some(edges)
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    (dx * dx + dy * dy).sqrt()
}

fn subdivisions(chord_px: f32, min: usize, max: usize) -> usize {
    if !chord_px.is_finite() || chord_px <= 0.0 {
        return min;
    }
    ((chord_px * 0.5).ceil() as usize).clamp(min, max)
}

fn quadratic(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), t: f32) -> (f32, f32) {
    let mt = 1.0 - t;
    let a = mt * mt;
    let b = 2.0 * mt * t;
    let c = t * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0,
        a * p0.1 + b * p1.1 + c * p2.1,
    )
}

fn cubic(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), t: f32) -> (f32, f32) {
    let mt = 1.0 - t;
    let a = mt * mt * mt;
    let b = 3.0 * mt * mt * t;
    let c = 3.0 * mt * t * t;
    let d = t * t * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}
