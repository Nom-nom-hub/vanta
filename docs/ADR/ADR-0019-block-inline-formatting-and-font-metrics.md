# ADR-0019: Block and Inline Formatting with Pluggable Font Metrics

- **Status:** Accepted (Phase 4)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Layout must compute block flow, margin collapsing, line breaking, whitespace
handling, and text measurement before a real font stack exists. Tests need
deterministic metrics independent of system fonts, and Phase 5 needs a clear
metrics interface to replace with shaped text metrics later.

## Decision

- **Block formatting:** normal block flow lays in-flow block children in one
  column. Width auto fills the containing block after non-auto margins,
  padding, and border; definite widths use `box-sizing`. Horizontal auto
  margins center a definite-width block when remaining space is positive.
  Heights auto sum child flow; percentage heights resolve only when the
  containing block has a definite height.
- **Margin collapsing:** sibling margins collapse with
  `max(positive) + min(negative)`; parent and first/last child margins
  collapse when the parent has no separating border/padding and (for bottom)
  auto height; empty blocks collapse through. Block formatting contexts
  (root, inline-block, flex, grid fallback, non-visible overflow, positioned
  boxes) stop margin collapsing.
- **Inline formatting:** block containers with inline content get anonymous
  block children; each anonymous block lays out line boxes. Text is
  tokenized into words, collapsible or preserved spaces, forced breaks, inline
  horizontal edges, and atomic inline-block boxes. Greedy wrapping breaks
  only at collapsible spaces for wrap-capable `white-space` modes; leading and
  trailing collapsible spaces are trimmed; `nowrap` and `pre` do not wrap.
  `text-align` aligns each line; `justify` emits a diagnostic and falls back
  to start.
- **Built-in metrics:** define the `FontMetrics` trait with
  `text_width(&str, &ComputedStyle)` and `line_height(&ComputedStyle)`.
  `SimpleFontMetrics` uses deterministic quarter-em per-character widths and
  line-height `normal = 1.2 × font-size`, number × font-size, or pixels.
  Layout never loads system fonts.
- **Limitations accepted now:** no bidirectional text, shaping, kerning,
  vertical alignment beyond line-height boxes, break-word/hyphenation,
  floats, replaced elements/images, or justify expansion. Inline elements
  contribute only horizontal margin/padding/border edges to line width;
  vertical inline edges are not included in line height unless the box is
  atomic (`inline-block`). These are recorded in `docs/KNOWN_GAPS.md`.

## Consequences

- Tests are deterministic and fast without font files.
- Real shaping can replace `SimpleFontMetrics` behind the same trait in
  Phase 5, but line breaking will still be whitespace-based until a text
  layout upgrade.
- Inline geometry is an approximation of CSS Inline Layout; no claim of full
  CSS Text conformance is made.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Missing metrics | Trait bound prevents absent provider | Caller must inject `FontMetrics` |
| Unknown glyph width | Built-in table fallback | Deterministic half-em/em buckets, no panics |
| Unsupported justify | Diagnostic | Start alignment fallback |
| Deep recursion | Not bounded | Known gap |

## References

- `crates/vanta-layout/src/engine.rs`, `font.rs`, `build.rs`.
- `tests/layout_phase4.rs`.
