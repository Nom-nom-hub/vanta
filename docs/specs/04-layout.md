# Subsystem specification: Layout (`vanta-layout`)

Status: **planned — Phase 4**. No implementation exists yet.

## 1. Purpose and ownership

`vanta-layout` converts the DOM plus computed styles into a layout tree: boxes
with positions, sizes, margins, borders, padding, line boxes, scroll ranges,
and draw-relevant geometry. It owns formatting contexts, line breaking
decisions, text measurement orchestration, positioning, flex and grid layout,
and overflow/scroll extent calculation.

It does not parse CSS, resolve the cascade, rasterize text, or issue GPU
commands. It consumes `vanta-style` output and browser viewport/font inputs.

## 2. Scope and non-goals

Phase 4 scope (expanded incrementally with measured milestones):

- Box model: content, padding, border, margin; box sizing; min/max sizes;
  percentage and supported length units; margin collapsing for block flow.
- Block formatting context: normal block flow, floats if scheduled,
  clearance, containing blocks.
- Inline formatting context: inline boxes, line boxes, whitespace collapsing,
  bidirectional text if scheduled, text and replaced-element alignment.
- Text measurement through a `TextMeasurer` interface supplied by the font
  layer; layout does not depend on `wgpu`.
- Positioning: relative, absolute, fixed, sticky if scheduled; containing
  block selection; z-order metadata for the renderer.
- Flexbox and grid: defined subset with explicit unsupported-case reporting.
  The phase plan and tests define which features are implemented.
- Overflow and scrolling: visible/hidden/scroll/auto semantics for layout
  extents, scrollable overflow rectangles, root scrolling bounds.
- Incremental or full relayout triggered by style/DOM/viewport changes;
  initial implementation may be full relayout with measured performance.

Non-goals: painting, clipping rasterization, compositing layers, event
hit-testing (hit-testing uses layout geometry but belongs to browser/input
code), animations, and full CSS table layout unless explicitly scheduled.

## 3. Inputs, outputs, and interfaces

Inputs:

- `&Document` (read-only, through public DOM accessors).
- Per-node `ComputedStyle` from `vanta-style`.
- Viewport size and device pixel ratio / zoom context (layout units are
  CSS pixels; conversion belongs to layout/renderer boundary).
- A `TextMeasurer` implementation providing font selection keys, shaping or
  advance measurement for text runs, and line metrics.
- A layout root (document or fragment) and request flags (for example,
  preferred scrollbar state supplied by the UI layer).

Outputs:

- `LayoutTree` or box tree with stable box identifiers linked to `NodeId`
  where applicable.
- Geometry for each box: content box, padding box, border box, margin box in
  CSS pixels, finite and normalized.
- Line boxes and text fragments referencing DOM text offsets and font keys.
- Paint order / stacking context hints and clip/overflow metadata sufficient
  for the renderer display list.
- Scrollable overflow rectangles and scroll extents per scroll container.
- Layout diagnostics/status for unsupported layout modes and detected
  constraints (for example, cyclic percentage sizes).

Interfaces:

- Layout is a pure-ish transformation for a fixed input snapshot. It does
  not mutate the DOM or computed styles.
- The text measurer is an injected trait so layout tests can use deterministic
  metrics and the renderer/font subsystem can provide real metrics later.
- Geometry types and box identifiers are owned by `vanta-layout` or a shared
  geometry module approved by ADR. The renderer consumes layout output through
  a documented display-list builder boundary.

## 4. Invariants

- Every geometry value for a laid-out box is finite; NaN and infinity never
  leave the layout algorithm.
- Content/padding/border sizes are non-negative. Border-box width/height
  includes padding and border when `box-sizing: border-box` applies.
- Child boxes have valid parent/containing-block references and no dangling
  box IDs.
- A `display: none` subtree produces no boxes. Every other element in the
  layout root has a box or an explicit reason recorded for omission.
- Text fragments refer to valid DOM text nodes and byte/character ranges that
  lie within the node's text.
- Layout of the same snapshot, viewport, and measurer is deterministic.
- Scroll extents are at least as large as the scrollport (never smaller in a
  way that makes content unreachable without cause).
- Iterative traversal is used where input depth can be attacker-controlled;
  deep DOM trees must not overflow the call stack.

## 5. Standards references

- CSS Box Model, CSS Sizing, CSS Display.
- CSS 2.1 / CSS Inline Layout and CSS Text for inline flow and whitespace.
- CSS Positioned Layout, CSS Overflow.
- CSS Flexible Box Layout and CSS Grid Layout for their scoped subsets.
- CSS Writing Modes / bidi where supported.
- Web Platform Tests layout suites as future conformance evidence, with
  pass/fail counts reported only from real runs.

## 6. Error handling

- Unsupported display/layout modes fall back according to a documented,
  explicit policy (for example, block layout with a compat diagnostic), never
  by silently pretending the correct layout happened.
- Missing text measurer or font failure: layout can use a documented
  last-resort metric for robustness, but the condition is surfaced to the
  caller; normal operation must inject a measurer.
- Invalid/unknown style values are prevented by the style contract; layout
  defensively maps unexpected enums to a defined default and records an
  internal diagnostic in debug builds.
- Cycles in percentage sizing or intrinsic sizing are resolved using CSS
  rules where defined, or bounded defaults with diagnostics.
- Layout must not panic on valid computed styles. Arithmetic overflow is
  clamped to finite ranges.

## 7. Security considerations

- Hostile pages can create huge or deeply nested trees and extreme numeric
  values. Clamp sizes and coordinates to finite limits, bound box counts and
  iteration work, and avoid recursion on unbounded depth.
- Layout is CPU-only and has no I/O or execution capability.
- Text measurement inputs are untrusted strings; shaping/font code must treat
  them as data and enforce glyph/run limits.
- No `unsafe` without review. Any later SIMD optimization requires
  benchmarks, documentation, and safety review if it uses `unsafe`.

## 8. Dependencies

- `vanta-dom`, `vanta-style`, `vanta-css` value types.
- `vanta-core` for shared spans/geometry only if agreed.
- No graphics dependency. Font shaping lives behind `TextMeasurer`; its
  implementation is owned by the text/renderer area and evaluated in Phase 5.
- No existing layout engine.

## 9. Test strategy

- Unit tests for box model arithmetic, margins (including collapsing),
  percentages, min/max constraints, line breaking, alignment, and geometry
  normalization.
- Deterministic mock `TextMeasurer` for layout tests so results do not depend
  on system fonts.
- Golden geometry tests for HTML+CSS fixtures covering block, inline,
  positioning, flex, grid, and overflow.
- Property tests for finite, non-negative box dimensions and tree invariants.
- Regression tests for every fixed layout bug.
- Benchmarks: layout time and box count on representative pages, large
  trees, and relayout scenarios. Compare against the [PERFORMANCE.md](../PERFORMANCE.md)
  budget before accepting optimizations.

## 10. Phase status and failure modes

Phase status: **not started**. Enters after CSS/style Phase 3 and DOM Phase 2
are stable enough to supply styles and the DOM snapshot.

| Failure | Detection | Handling |
| --- | --- | --- |
| NaN/infinite geometry | Invariant checks and tests | Reject at computation points; clamp/fallback with test coverage |
| Stack overflow on deep DOM | Stress tests | Iterative traversal or explicit depth handling |
| Expensive/degenerate layout | Benchmarks and work counters | Clamp values, bound work, simplify algorithms |
| Unsupported layout mode silently misrendered | Compat diagnostics | Record unsupported status; do not claim compatibility |
| Font measurer mismatch with renderer | Shared integration tests | Renderer and layout use the same font keys/metrics provider |
| Scroll extent excludes content | Scrolling tests | Compute overflow from union of boxes per CSS rules |
