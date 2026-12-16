# ADR-0018: Layout Crate, Box Tree, and Geometry Model

- **Status:** Accepted (Phase 4)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 4 must turn the Phase 3 computed style tree into geometry without
parsing CSS, loading fonts, or depending on a rendering or layout library. The
engine needs a stable public boundary for Phase 5 display-list integration
and deterministic tests.

## Decision

- Create the `vanta-layout` crate depending only on `vanta-dom` and
  `vanta-style`, with `#![forbid(unsafe_code)]` and zero third-party
  dependencies.
- Keep a flat arena `LayoutTree { boxes: Vec<LayoutBox>, root, diagnostics, paint_order }`
  with `BoxId(usize)` indices. `LayoutBox` stores parent/child links, source
  `NodeId` or anonymous/text marker, copied `ComputedStyle`, box kind,
  border/padding/content rectangles, used margins/borders/padding, line
  boxes, inline fragments, overflow/clip/scroll metadata, z-index and
  stacking-context flags, static position, and flex-item flag.
- Define `vanta_layout::geometry::{Point, Size, Edges, Rect}` in CSS pixels.
  `Rect` stores `x`, `y`, `width`, `height` and exposes `right`, `bottom`,
  `translated`, `union`, and `expand`.
- Box kinds are `Block`, `AnonymousBlock`, `Inline`, `InlineBlock`, `Flex`,
  `GridFallback`, and `Text`. Consecutive inline-level children of block and
  flex containers are wrapped in anonymous block boxes. Text and anonymous
  boxes receive zeroed box-model properties while keeping inherited text
  styles.
- The root element and out-of-flow inline-level elements are blockified.
  Elements with `display: none` or `layout_excluded` produce no boxes.
- Public entry points are `layout_document` and
  `layout_document_with_options`; layout is pure for a fixed snapshot and
  returns `LayoutError::MissingStyle` when an element lacks computed style.
- Unsupported layout modes never panic or silently claim correctness: they
  produce typed diagnostics (`unsupported-display-grid`,
  `unsupported-position-sticky`, `unsupported-text-align-justify`,
  `unsupported-block-inside-inline`).
- `LayoutTree::snapshot()` prints a deterministic text tree for debugging and
  golden snapshot tests.

## Consequences

- `vanta-layout` has no renderer or font-loading dependency; Phase 5 can
  consume boxes and lines directly.
- Layout recomputes the entire tree per call; no incremental relayout or
  damage tracking exists yet.
- Geometry uses `f32` CSS pixels. Extreme finite CSS values could overflow
  during arithmetic because saturation is not yet implemented; tracked in
  `docs/KNOWN_GAPS.md`.
- Adding newer CSS layout modes requires new box kinds or fallbacks and a
  corresponding diagnostic if the layout is not real.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Element without computed style | `LayoutError::MissingStyle` | Abort layout with typed error |
| Unsupported display/position | Diagnostic kind/code | Documented fallback box/behavior |
| Deep DOM recursion | Not yet bounded | Known gap; iterative traversal later |

## References

- `crates/vanta-layout/src/tree.rs`, `geometry.rs`, `build.rs`, `engine.rs`.
- `docs/specs/04-layout.md`.
