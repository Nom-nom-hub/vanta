# ADR-0022: Renderer Crate, Display List, and CPU Reference Path

- **Status:** Accepted (Phase 5)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 5 must turn the Phase 4 layout tree into pixels without parsing HTML or
CSS and without borrowing an existing rendering engine. Tests must run
headlessly with deterministic pixel assertions, even on machines with no GPU
or display server. Rendering needs an explicit contract between layout and
both a GPU backend and a testable reference path.

## Decision

- Create `crates/vanta-renderer` with `#![forbid(unsafe_code)]`, depending on
  `vanta-layout`, `vanta-style`, `vanta-dom`, plus `wgpu` and `winit` at the
  graphics/window edge (ADR-0023). The facade re-exports it as
  `vanta::renderer`.
- Define a flat, typed `DisplayList { viewport, background, commands,
  diagnostics }` in CSS pixels. Commands are `FillRect`, `Border` (four solid
  strips with per-side colors), `TextRun` (fragment rectangle, baseline, text,
  font size, color), `Image` (decoded `ImageId` or placeholder), and balanced
  `PushClip`/`PopClip`.
- `build_display_list(tree, image_table)` consumes only the public
  `LayoutTree` and an explicit `NodeId -> ImageId` table. It needs no DOM
  access and performs no layout. Boxes are visited in `LayoutTree::paint_order`
  (Phase 4's basic z-order). Element boxes paint background over the border
  box, then four border strips, then an image or image placeholder for `img`
  boxes, then line-box text fragments. Clip rectangles are the intersection of
  the viewport and strict ancestors' `clip_rect` values; a clipping box also
  clips its own line-box text. The builder emits a balanced clip stack and
  asserts balance in tests.
- Render `LayoutTree` diagnostics are not hidden: display-list diagnostics
  record image placeholders and zero-sized images with stable codes.
- Provide a CPU RGBA8 `Canvas` reference rasterizer with axis-aligned pixel
  clipping, source-over alpha compositing, nearest-neighbor image scaling,
  a visible placeholder (gray fill, border, diagonals) for images without a
  decoded resource, and counters (`PaintStats`) for commands, glyphs, missing
  glyphs, images, placeholders, pixels written, and clip-stack errors.
  Coordinates convert from CSS pixels with an explicit positive finite scale;
  invalid scale or canvas size returns `CanvasError`.
- Unsupported or degenerate inputs never panic: non-finite/empty rectangles
  are skipped, a clip stack deeper than 256 frames is counted in
  `clip_overflows` and ignored, and `PopClip` underflow is counted in
  `clip_underflows`.

## Alternatives considered

- **Rasterize directly from `LayoutBox` fields in the GPU backend.** Rejected:
  it would couple GPU code to layout internals and leave no testable contract
  between layout and paint.
- **Expose `DisplayList` from `vanta-layout`.** Rejected: layout owns geometry
  and paint order, not paint commands, colors, or resource handles. Keeping the
  list in the renderer preserves layer direction.
- **Use an existing 2D renderer or glyph cache crate.** Rejected: rendering
  pipeline is a core VANTA subsystem; the brief allows only general-purpose
  GPU/window access.
- **Only a GPU path.** Rejected: tests must run on machines without an adapter
  and must read back deterministic pixels.

## Consequences

- Tests assert real pixels through the CPU reference path; the GPU path
  consumes the same display list (ADR-0023).
- `paint_order` remains Phase 4's basic stacking order, not full CSS stacking.
  Only axis-aligned clips, solid borders, and rectangular backgrounds exist;
  no rounded corners, paths, transforms, opacity layers, or blend modes.
- Canvas background is opaque white and CSS background propagation from `body`
  to the viewport is not implemented; pages must paint `html`/`body` boxes.
- Each display list is rebuilt from scratch; no incremental damage is derived
  from layout changes yet (ADR-0026).

## Failure modes and mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Unbalanced clip stack | `DisplayList::clips_balanced`, `clip_underflows` | Builder test assertion; rasterizer counts, never panics |
| Non-finite geometry | Finite checks in rasterizer/GPU vertex builder | Commands skipped, never drawn with NaN |
| Clip depth attack | 256-frame cap | Overflow counted in `PaintStats::clip_overflows` |
| Image without resource | `image: None` + `ImagePlaceholder` diagnostic | Visible placeholder and `placeholders` counter |
| Missing GPU adapter | `GpuRenderer::new_headless` error | Returns `GpuError::NoAdapter`; tests report skip |

## References

- `crates/vanta-renderer/src/display_list.rs`, `raster.rs`.
- `docs/specs/05-renderer.md`, ADR-0021.
