# ADR-0026: Dirty-Region Redraw and Partial Repaint

- **Status:** Accepted (Phase 5)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 5 requires dirty-region redraw: only repaint what changed. Layout still
recomputes the full tree on every call and produces no damage list, so the
renderer must provide a conservative damage representation and a partial
repaint path that can be measured honestly. Full correctness must exist first;
partial repaint must not leave stale pixels inside damage or paint outside it.

## Decision

- Provide `DirtyRegion`: an ordered set of CSS-pixel damage rectangles.
  Non-finite or non-positive rectangles are ignored. Overlapping or touching
  rectangles merge into their bounding rectangle (conservative: may cover
  extra pixels, never misses damage). If more than 64 disjoint rectangles
  accumulate, they merge into one bounding rectangle. `union` adds another
  region.
- Provide `DamageTracker`: `mark(rect)`, `mark_full(viewport)`,
  `is_empty()`, and `take() -> DirtyRegion` with a `frames_requested` counter
  for scheduling/diagnostics. It does not run an event loop; the window path
  keeps event-driven redraw and currently rebuilds/damages by redrawing on
  resize/expose.
- `Canvas::paint_dirty(list, images, damage)` (and `_scaled`):
  1. clips each damage rectangle to the display list viewport and merges it
     via `DirtyRegion`;
  2. for each resulting pixel rectangle, clears that rectangle to the display
     list background;
  3. replays the full display list with the damage rectangle as the base clip
     (culling fills, borders, glyph pixels, images, and clipped commands
     against the active clip);
  4. leaves every pixel outside the damage untouched.
  `PaintStats::damage_rects` counts painted regions; pixels written and
  commands executed are reported.
- Dirty repaint deliberately replays the display list rather than maintaining
  per-command bounding boxes or retained layers. This is correct for any
  display list, including stacked z-order and clips, and its cost is measured
  in `benches/phase5.rs`.

## Alternatives considered

- **Per-command invalidation / retained layers.** Deferred: requires layout
  damage propagation and per-layer caching; not justified before measuring
  the simple path.
- **Clip with scissor rectangles and skip command traversal.** The CPU path
  culls each command against the active clip; command traversal itself remains
  O(commands). GPU path does not yet draw partial regions; it draws the full
  list.
- **Exact damaged-subtree tracking in layout.** Out of scope for Phase 5
  layout (ADR-0018/0021 documents full relayout); `DamageTracker` is the
  interface for a future layout damage source.
- **Rubber-band / incremental damage from DOM mutations.** No mutation
  observation hook exists yet; future browser layer calls `mark`.

## Consequences

- Dirty redraw has measured benefit only when damaged area is much smaller
  than the full canvas and the display list is modest; benchmark numbers are
  recorded in `docs/PERFORMANCE.md` (including the cost of replaying commands).
- Merging touching rectangles over-damages; this is intentional and safe.
- Pixels outside damage remain whatever was previously painted, which is
  correct only when the caller's damage accurately covers every changed
  command. The API documents this contract; tests verify that outside-damage
  pixels keep the old frame.
- The window path does not yet receive incremental damage; it repaints the
  full display list on redraw events.

## Failure modes and mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Missed damage leaves stale pixels | Caller contract + dirty tests | Conservative merging; tests assert outside stays old, inside updates |
| Huge damage list memory | 64-rectangle cap | Merge into one bounding rectangle |
| Non-finite damage | Finite checks | Ignored (covers no pixels) |
| Damage outside viewport | Clamp to viewport | Zero-area regions skipped |
| Underestimated speedup | Benchmarks compare full vs dirty on the same canvas | Recorded measured numbers only |

## References

- `crates/vanta-renderer/src/dirty.rs`, `raster.rs`.
- `tests/render_phase5.rs`, `benches/phase5.rs`.
- `docs/specs/05-renderer.md`, `docs/PERFORMANCE.md`.
