# Subsystem specification: Layout (`vanta-layout`)

Status: **implemented for the documented Phase 4 scope** (2026-12-16).
Known gaps are listed in [../KNOWN_GAPS.md](../KNOWN_GAPS.md). Decisions are
recorded in ADR-0018 through ADR-0021.

## 1. Purpose and ownership

`vanta-layout` converts the Phase 2 DOM plus Phase 3 computed styles into a
layout tree: boxes with border/padding/content rectangles, used margins,
lines, inline fragments, scroll metrics, clip rectangles, and a basic paint
order. It owns the box tree, block flow, inline formatting and line breaking,
flexbox layout, positioning, overflow/scroll extent calculation, and layout
diagnostics.

It does not parse HTML or CSS, resolve the cascade, shape or rasterize text,
paint, or issue GPU commands. It consumes `vanta-dom` and `vanta-style`
through their public APIs and is `#![forbid(unsafe_code)]`.

## 2. Implemented scope

- **Box model and box tree:** content, padding, border, and margin boxes for
  every non-excluded element and text node. `box-sizing: content-box` and
  `border-box`; px and percentage lengths; auto widths for block boxes;
  horizontal auto-margin centering for block boxes with definite widths;
  percentage heights only when the containing block has a definite height;
  color, `position`, `z-index`, `overflow`, `flex-item`, and `clip` metadata.
  Consecutive inline-level children of block containers are wrapped in
  anonymous block boxes; whitespace-only runs still produce text boxes until
  inline collapse discards them.
- **Block formatting:** normal block flow with block-level children, auto
  height from children, sibling margin collapsing, parent/first-child and
  parent/last-child margin collapsing when no border/padding/height blocks
  it, empty block collapse-through, and block formatting context boundaries
  from root, inline-block, flex containers, grid fallback containers,
  non-visible overflow, and positioned boxes. Negative margins use the CSS
  positive/negative collapse combination rule. Floated boxes (`float:
  left|right`) are blockified, placed out of normal flow, tracked per block
  formatting context, contribute to container height, and support `clear:
  left|right|both`. Table rows distribute leftover width to auto-width
  `td`/`th` cells (single auto cell fills the row).
- **Inline formatting:** line boxes for block containers with inline
  content; text nodes; inline elements with horizontal margin/padding/border
  edges; atomic `inline-block` boxes; greedy line breaking at whitespace;
  `white-space: normal | nowrap | pre | pre-wrap | pre-line`; leading and
  trailing collapsible space trimming; `text-align` start/left/end/right/
  center; `text-align: justify` falls back to start with a diagnostic.
  Line boxes shorten and wrap beside active floats. `vertical-align`
  supports baseline/top/middle/bottom/text-top/text-bottom/sub/super and
  length/percentage shifts for inline text and atomic boxes. Phase 17 splits
  inline boxes around block-level descendants, hoisting the block into parent
  block flow and keeping before/after inline fragments; common block-inside-
  inline markup no longer emits `UnsupportedBlockInsideInline`. Text advance
  widths and line heights come from the injected `FontMetrics` trait.
  `SimpleFontMetrics` is a deterministic built-in table for tests.
- **Positioning:** `static` and `relative` (visual offset with normal-flow
  space preserved), `absolute` and `fixed` out-of-flow layout against the
  nearest positioned ancestor's padding box or the viewport, inset
  `left`/`right`/`top`/`bottom` and auto inset static-position fallback,
  stretch between opposite insets, percentage insets, and basic stacking
  contexts with `z-index`. Phase 17 implements `position: sticky`: inset
  offsets apply only when the box crosses its nearest scroll container/
  viewport inset and are clamped to its containing block using layout scroll
  offsets. The browser page shell still needs a root `scroll_y` hook for
  root-document sticky updates.
- **Flexbox:** full support for the computed flex properties available in
  `vanta-style`: `flex-direction` (row/row-reverse/column/column-reverse),
  `flex-wrap` (nowrap/wrap/wrap-reverse), `justify-content` (flex-start,
  flex-end, center, space-between, space-around, space-evenly),
  `align-items`/`align-self` (stretch, flex-start, flex-end, center),
  `align-content` (stretch, flex-start, flex-end, center, space-between,
  space-around, space-evenly), `flex-grow`, `flex-shrink`, `flex-basis`,
  `order`, `row-gap`, `column-gap`, auto margins, and main/cross reversal.
  Flexible lengths use one grow distribution and an iterative shrink loop
  with clamping at border/padding minimum; intrinsic fallback is max-content
  width or natural content height.
- **Grid:** Phase 15/17 implement common `display: grid` layout with
  `px`/`%`/`auto`/`fr`, `min-content`/`max-content`/`fit-content()` tracks,
  `repeat()`/`minmax()`/`auto-fill`/`auto-fit`, explicit and implicit tracks,
  spans, gaps, row/column auto-flow including `dense`, grid-template-areas,
  alignment, and content-sized auto-height `minmax(..., 1fr)` rows. Subgrid,
  some percentage/indefinite-size edge cases, and full CSS Grid conformance
  remain gaps.
- **Overflow and scrolling:** scrollable overflow union of descendant border
  and margin boxes (fixed-position boxes excluded), scroll width/height and
  max offsets per box, clip rectangle for non-visible overflow, and caller
  supplied scroll offsets keyed by DOM `NodeId`, clamped to the scroll range.
  `overflow: visible` does not clip; `hidden`, `clip`, `scroll`, and `auto`
  clip to the padding box. Scroll offsets translate scrolled descendants and
  leave fixed-position subtrees unaffected.
- **Paint order basics:** root and positioned/flex-item boxes with numeric
  `z-index` form stacking contexts. Paint order visits negative z-index
  contexts, then normal boxes in tree order, then non-negative z-index
  contexts sorted by z-index and tree order.
- **Diagnostics:** typed `LayoutDiagnosticKind` codes for unsupported grid,
  unsupported sticky, `text-align: justify` fallback, and complex
  block-inside-inline conversion (`UnsupportedBlockInsideInline`; simple
  block children convert to inline-block without a diagnostic). Layout
  failures return `LayoutError` (`MissingStyle`, `MissingBox`).
- **Snapshot:** `LayoutTree::snapshot()` prints viewport size, every box with
  kind, tag/text, border/content rectangles, margins, clip/scroll data when
  applicable, line boxes, diagnostics, and paint order.

## 3. Inputs, outputs, and interfaces

Inputs:

- `&Document` (read-only, public DOM accessors).
- `&StyleTree` from `vanta-style` (every laid-out element must have a
  computed style; missing styles return `LayoutError::MissingStyle`).
- Viewport `Size` in CSS pixels.
- Optional scroll offsets (`LayoutOptions { viewport, scroll_offsets }`) keyed
  by `NodeId`.
- `&dyn FontMetrics` with `text_width(&str, &ComputedStyle) -> f32` and
  `line_height(&ComputedStyle) -> f32`.

Public API:

- `layout_document(document, styles, viewport, metrics) -> Result<LayoutTree, LayoutError>`.
- `layout_document_with_options(document, styles, options, metrics) -> Result<LayoutTree, LayoutError>`.
- Output `LayoutTree { viewport, boxes: Vec<LayoutBox>, root: Option<BoxId>, diagnostics, paint_order }`
  with `get(BoxId)`, `box_for_node(NodeId)`, and `snapshot()`.
- `LayoutBox` exposes border, padding, content and margin rectangles, margins,
  borders, padding, lines, inline fragments, clip rectangle, scroll width/
  height/max offsets/offset, z-index, stacking-context flag, static position,
  and flex-item flag.

Font metrics contract:

- `SimpleFontMetrics::text_width` uses quarter-em units: space and narrow
  punctuation `.,:;'!|ilI` = 1/4 em; digits and other lowercase = 1/2 em;
  uppercase and `m`/`w`/`@` = 3/4 em; other ASCII = 1/2 em; non-ASCII = 1 em.
  Total is multiplied by computed `font-size` / 4.
- `SimpleFontMetrics::line_height`: `normal` = 1.2 × font size;
  `LineHeight::Number(n)` = n × font size; `LineHeight::Px(px)` = px.

## 4. Invariants

- Box ids index the `LayoutTree::boxes` vector and parent/child links point
  only to valid boxes; the root exists iff the document has a rendered root
  element.
- `display: none` and `layout_excluded` subtrees produce no boxes.
- Content/padding/border sizes are non-negative; border boxes include padding
  and border under `box-sizing: border-box`.
- Layout of the same DOM, styles, viewport, scroll offsets, and font metrics
  is deterministic and does not mutate inputs.
- Missing computed styles return `LayoutError::MissingStyle`; unsupported
  grid/sticky/justify/block-inline cases emit explicit diagnostics instead of
  claiming support.
- Scroll extents are at least the scrollport dimensions; requested scroll
  offsets are clamped to `0..=scroll_max`.
- Geometry arithmetic is finite for ordinary inputs. Extreme finite CSS
  lengths can overflow `f32` in sums because no saturation clamp is applied;
  this is recorded as a known gap.

## 5. Standards references

- CSS Box Model, CSS Sizing, CSS Display.
- CSS 2.1 / CSS Inline Layout and CSS Text for inline flow and whitespace.
- CSS Positioned Layout, CSS Overflow.
- CSS Flexible Box Layout for the implemented flex property set.
- CSS Grid Layout: specified as a known gap with block fallback.
- No browser WPT layout harness exists yet; conformance evidence is the
  workspace test suite and layout snapshot tests.

## 6. Error handling

- Connected elements without computed styles fail with
  `LayoutError::MissingStyle(node)`.
- Unsupported display/positioning modes use documented fallbacks plus typed
  diagnostics: grid → block fallback, sticky → normal flow,
  block-inside-inline → inline-block conversion, justify → start alignment.
- Flex containers whose height is auto do not wrap in column direction;
  this is a documented limitation of the flex model.
- No errors are swallowed: constructors propagate `LayoutError`, and
  diagnostics are returned in `LayoutTree::diagnostics`.

## 7. Security considerations

- Layout is CPU-only with no I/O, script execution, or network access.
- Text measurement treats strings as data; the default metrics table is
  table-driven and never loads system fonts.
- Scroll offsets are clamped; overflow clipping uses padding boxes.
- Layout traversal is recursive. A deeply nested DOM can overflow the call
  stack; an iterative traversal/depth limit is a known gap.
- No `unsafe` is used; the crate root forbids it.

## 8. Dependencies

- `vanta-style` and `vanta-dom` (first-party only).
- No third-party crates. No existing layout engine. Font shaping and real
  font parsing are deferred to Phase 5 behind `FontMetrics`.

## 9. Test strategy

`tests/layout_phase4.rs` contains deterministic geometry tests using
`SimpleFontMetrics` and the public facade:

- box model: content-box, border-box, padding/border, auto margins;
- block flow: auto height, sibling margin collapsing, parent/child margin
  collapse, bottom margin collapse;
- inline formatting: line breaking, white space (`normal`, `nowrap`, `pre`),
  center alignment, line heights;
- positioning: relative offsets, absolute containing blocks, right/bottom
  insets, fixed to viewport, z-order paint order;
- flexbox: row justify/align, gaps, order, auto margins, grow, shrink, wrap,
  column layout, `row-reverse`;
- overflow/scrolling: scroll extents, clipping, clamped offsets, fixed
  exclusion; hidden clipping;
- grid/sticky diagnostics and fallback;
- golden snapshot test printing the box tree, lines, fragments, and paint
  order.

Benchmarks (`benches/phase4.rs`) measure layout on the same tiny, medium, and
inline-only HTML/CSS fixtures used by the Phase 3 style benchmarks, with
precomputed style trees. Numbers are recorded in
[../PERFORMANCE.md](../PERFORMANCE.md).

## 10. Phase status and failure modes

Phase status: **complete for the documented Phase 4–17 layout scope**
(2026-12-16). Common CSS grid and sticky clamping were added in Phases 15
and 17; subgrid, root page-scroll sticky wiring, CSS tables, and partial
Flexbox/Layout details are listed in [../KNOWN_GAPS.md](../KNOWN_GAPS.md).

| Failure | Detection | Handling |
| --- | --- | --- |
| Missing computed style | `LayoutError::MissingStyle` | Layout aborts with typed error |
| `display: grid` | Grid layout | Supported common tracks/placement; subgrid remains a gap |
| `position: sticky` | Sticky offset/clamp pass | Applies inset at scroll crossing and clamps to containing block |
| `text-align: justify` | Diagnostic | Start alignment fallback |
| Block child inside inline | Inline split | Inline box split around block; block hoisted to parent flow (legacy `UnsupportedBlockInsideInline` enum remains but is not emitted) |
| Deep DOM recursion | Not bounded yet | Known gap; stack overflow possible |
| Extreme numeric overflow | Not clamped yet | Known gap; finite geometry not guaranteed for extreme inputs |
