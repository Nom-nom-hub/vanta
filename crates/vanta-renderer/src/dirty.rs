//! Dirty-region tracking for partial redraw.

use vanta_layout::Rect;

/// Maximum number of disjoint damage rectangles kept before merging all
/// pending damage into one bounding rectangle.
const MAX_REGION_RECTS: usize = 64;

/// Set of axis-aligned damage rectangles in CSS pixels.
///
/// Rectangles are merged conservatively: two overlapping or touching
/// rectangles collapse into their bounding rectangle, so the region may cover
/// extra pixels but never misses damaged pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DirtyRegion {
    rects: Vec<Rect>,
}

impl DirtyRegion {
    /// Creates an empty region.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a region with one rectangle when it has positive area.
    #[must_use]
    pub fn from_rect(rect: Rect) -> Self {
        let mut region = Self::new();
        region.add(rect);
        region
    }

    /// Adds a damage rectangle. Non-finite or non-positive rectangles are
    /// ignored; they cover no pixels.
    pub fn add(&mut self, rect: Rect) {
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
        {
            return;
        }
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let mut merged = rect;
        let mut index = 0;
        while index < self.rects.len() {
            let existing = self.rects[index];
            if rects_overlap_or_touch(existing, merged) {
                merged = bounding_rect(existing, merged);
                self.rects.swap_remove(index);
            } else {
                index += 1;
            }
        }
        self.rects.push(merged);
        if self.rects.len() > MAX_REGION_RECTS {
            let mut total = self.rects[0];
            for rect in self.rects.iter().skip(1) {
                total = bounding_rect(total, *rect);
            }
            self.rects.clear();
            self.rects.push(total);
        }
    }

    /// Adds all rectangles from another region.
    pub fn union(&mut self, other: &Self) {
        for rect in &other.rects {
            self.add(*rect);
        }
    }

    /// Returns the rectangles in the region.
    #[must_use]
    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    /// Returns true when the region has no damage.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    /// Removes all rectangles.
    pub fn clear(&mut self) {
        self.rects.clear();
    }
}

fn rects_overlap_or_touch(a: Rect, b: Rect) -> bool {
    a.x <= b.right() && b.x <= a.right() && a.y <= b.bottom() && b.y <= a.bottom()
}

fn bounding_rect(a: Rect, b: Rect) -> Rect {
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = a.right().max(b.right());
    let bottom = a.bottom().max(b.bottom());
    Rect::new(left, top, right - left, bottom - top)
}

/// Pending damage accumulator used by the window path to schedule redraws.
#[derive(Debug, Clone, Default)]
pub struct DamageTracker {
    pending: DirtyRegion,
    frames_requested: u64,
}

impl DamageTracker {
    /// Creates an empty tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks a rectangle as damaged.
    pub fn mark(&mut self, rect: Rect) {
        self.pending.add(rect);
    }

    /// Marks the whole viewport as damaged.
    pub fn mark_full(&mut self, viewport: Rect) {
        self.pending.add(viewport);
    }

    /// Returns true when the tracker has no pending damage.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Takes all pending damage and clears the tracker.
    pub fn take(&mut self) -> DirtyRegion {
        self.frames_requested = self.frames_requested.saturating_add(1);
        std::mem::take(&mut self.pending)
    }

    /// Number of times damage has been taken (requested redraws).
    #[must_use]
    pub fn frames_requested(&self) -> u64 {
        self.frames_requested
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_merge_overlapping_damage_rects() {
        let mut region = DirtyRegion::new();
        region.add(Rect::new(0.0, 0.0, 10.0, 10.0));
        region.add(Rect::new(5.0, 5.0, 10.0, 10.0));
        assert_eq!(region.rects(), &[Rect::new(0.0, 0.0, 15.0, 15.0)]);
    }

    #[test]
    fn should_keep_disjoint_damage_rects_separate() {
        let mut region = DirtyRegion::new();
        region.add(Rect::new(0.0, 0.0, 10.0, 10.0));
        region.add(Rect::new(50.0, 50.0, 10.0, 10.0));
        assert_eq!(region.rects().len(), 2);
        assert_eq!(region.rects()[0], Rect::new(0.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn should_ignore_non_positive_or_non_finite_damage() {
        let mut region = DirtyRegion::new();
        region.add(Rect::new(0.0, 0.0, 0.0, 10.0));
        region.add(Rect::new(0.0, 0.0, f32::NAN, 10.0));
        assert!(region.is_empty());
    }
}
