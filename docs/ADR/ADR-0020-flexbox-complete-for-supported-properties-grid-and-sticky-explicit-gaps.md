# ADR-0020: Flexbox for the Supported Property Set; Grid and Sticky as Explicit Gaps

- **Status:** Accepted (Phase 4)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

The Phase 4 brief requires proving layout with tests and finishing flexbox
fully rather than shipping a half-working grid. Sticky positioning is
"where it is honest to include". The style engine supports flex longhands,
`display: grid`, and `position: sticky` as computed values, but has no
min/max sizes, aspect-ratio, grid placement properties, or transforms.

## Decision

- **Implement flexbox for the full set of supported flex properties:**
  direction (row, row-reverse, column, column-reverse), wrap (nowrap, wrap,
  wrap-reverse), `justify-content` (flex-start, flex-end, center,
  space-between, space-around, space-evenly), `align-items`/`align-self`
  (stretch, flex-start, flex-end, center), `align-content` (stretch,
  flex-start, flex-end, center, space-between, space-around, space-evenly),
  `flex-grow`, `flex-shrink`, `flex-basis`, `order`, `row-gap`, `column-gap`,
  auto margins, and reversal. Basis resolves from `flex-basis`, then the main
  size property, then intrinsic content (max-content width or natural content
  height). Flexible lengths distribute positive free space by grow factor and
  negative free space by scaled shrink with an iterative clamp at the
  border/padding minimum.
- **Flexbox limitations outside the supported property set:** no min/max
  width/height, `aspect-ratio`, `flex-basis: content`, percentage gaps,
  `align-self: baseline`, `safe`/`unsafe` overflow alignment, or column
  wrapping when container height is auto. These are recorded in
  `docs/KNOWN_GAPS.md`; full CSS Flexbox conformance is not claimed.
- **Grid is an explicit known gap:** `display: grid` creates a
  `GridFallback` box laid out as a normal block container and emits
  `UnsupportedDisplayGrid`. No grid tracks, placement, spanning, gaps, or
  alignment are implemented. No partial grid geometry is presented as grid
  support.
- **Sticky is an explicit known gap:** `position: sticky` remains parsed and
  computed, but layout keeps the box in normal flow and emits
  `UnsupportedPositionSticky`. No sticky offset behavior is claimed.
- Unsupported boxes still produce diagnostics in `LayoutTree::diagnostics`
  with stable codes.

## Consequences

- Flexbox behavior is provable with deterministic geometry tests for each
  supported property family.
- Grid and sticky callers can detect non-support via diagnostics and box kind
  instead of relying on undocumented fallback.
- Adding min/max sizing or grid requires new style properties, ADR updates,
  and tests before claims can change.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| `display: grid` | Diagnostic `unsupported-display-grid` | Block fallback, explicit gap |
| `position: sticky` | Diagnostic `unsupported-position-sticky` | Normal flow, explicit gap |
| Flex overflow with no shrink | Clamp at border/padding minimum; overflow remains visible/clipped by overflow rules | No negative content sizes |
| Unsupported flex details | Not expressible in current style set or documented gap | Recorded in `docs/KNOWN_GAPS.md` |

## References

- `crates/vanta-layout/src/flex.rs`.
- `docs/specs/04-layout.md`.
- `tests/layout_phase4.rs`.
