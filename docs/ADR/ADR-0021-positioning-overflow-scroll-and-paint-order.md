# ADR-0021: Positioning, Overflow/Scroll Metrics, and Basic Paint Order

- **Status:** Accepted (Phase 4)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 4 needs positioning, overflow/scroll extent calculation, clipping
metadata, scroll offsets, and z-order basics sufficient for tests and Phase 5
display-list planning. Transforms, full stacking-context painting, and real
scrollbars are not implemented.

## Decision

- **Relative positioning:** computed `left`/`top` take precedence over
  `right`/`bottom`; otherwise the opposite inset negates the offset. The
  offset translates the box and its in-flow descendants during a visual pass
  after normal flow, preserving the space reserved in flow. Text and
  anonymous boxes do not independently apply inherited `position`.
- **Absolute and fixed positioning:** the containing block is the nearest
  positioned ancestor's padding box, or the viewport for `fixed` and for
  `absolute` without a positioned ancestor. Opposite insets stretch auto width
  or height; otherwise auto main size uses shrink-to-fit width; auto insets
  fall back to the static position recorded during normal flow. Out-of-flow
  boxes are laid out after normal flow and relative offsets so containing
  blocks are final. Fixed boxes ignore ancestor scroll translation.
- **Overflow and scrolling:** overflow is the union of a box's padding box
  and descendant border/margin boxes, skipping fixed-position boxes. Every
  box records `scroll_width`, `scroll_height`, and max offsets; non-visible
  overflow sets `clip_rect` to the padding box. Caller-supplied scroll offsets
  keyed by `NodeId` apply only to `scroll`/`auto` boxes, clamp to
  `0..=scroll_max`, and translate scrolled descendants (not fixed subtrees).
  Negative overflow is not made scrollable; scrollbars are not laid out and do
  not consume space.
- **z-order basics:** the root and boxes that are positioned or flex items
  with numeric `z-index` establish stacking contexts. Paint order emits the
  context box, then negative-z child contexts sorted by `(z, tree order)`,
  then normal boxes in tree order, then non-negative child contexts sorted by
  `(z, tree order)`. `LayoutBox::stacking_context` and `z_index` are exposed
  for Phase 5.
- **Known approximations:** absolute auto margins are not distributed;
  static positions are approximate for unusual inline out-of-flow cases;
  there is no full CSS stacking order for in-flow/inline layers, transforms,
  opacity, or blend modes; fixed positioning is viewport-based with no
  transforms; sticky is unsupported and reported.

## Consequences

- Tests can assert coordinates, clip rectangles, scroll extents, applied
  offsets, and basic z-order without a renderer.
- Phase 5 receives sufficient geometry for simple rectangular display lists
  but must not treat `paint_order` as a full browser stacking implementation.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Fixed boxes inside scroll containers | Scroll tests | Fixed subtrees excluded from scroll translation |
| Offset beyond scroll range | Offset clamping tests | Clamped to max extent |
| Sticky positioning | Diagnostic | Normal flow + `unsupported-position-sticky` |
| Complex stacking order | Documented gap | Basic context ordering only |

## References

- `crates/vanta-layout/src/finishing.rs`, `engine.rs`.
- `docs/specs/04-layout.md`.
- `tests/layout_phase4.rs`.
