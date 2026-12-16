# Subsystem specification: Renderer (`vanta-renderer`)

Status: **planned — Phase 5**. No implementation exists yet.

## 1. Purpose and ownership

`vanta-renderer` owns GPU initialization, the display-list representation and
consumption, text glyph rasterization/caching, image decoding integration,
clipping, compositing, frame presentation, and redraw/dirty-region
optimization. It targets `wgpu` for GPU work and `winit` for window/surface
lifecycle at this boundary.

It does not perform layout, parse HTML/CSS, run JavaScript, or implement
browser UI. It consumes display lists derived from layout and style output.

## 2. Scope and non-goals

Phase 5 scope:

- Adapter/surface/device initialization through `wgpu`; graceful error
  reporting when no suitable adapter or surface is available.
- Display list: a compact, typed list of draw commands (filled/stroked
  rectangles and paths, rounded corners if supported, text runs, images,
  clips, transforms, layer boundaries, stacking order) produced from layout
  output.
- Frame lifecycle: acquire surface texture, record commands, submit, present;
  handle resize, scale factor changes, and surface loss.
- Text rendering: font loading through a documented font provider/general
  library if approved, glyph rasterization, glyph atlas management, subpixel
  positioning strategy, fallback handling.
- Image decoding: format subset defined in the Phase 5 plan (for example PNG
  first, then JPEG and others), with dimension/decompression limits and alpha
  handling.
- Clipping and compositing: axis-aligned and path clips, layer ordering,
  opacity where supported, scissor/viewport management.
- Redraw optimization and dirty-region tracking only after correct full-frame
  rendering is measured; no unsupported shortcuts presented as complete.
- Low idle CPU: event-driven redraw, no continuous render loop when the
  display list and damage state are unchanged.

Non-goals: 3D APIs, video decoding (unless separately scheduled), PDF/print
output, accessibility tree, platform-native widgets, and browser chrome
(owned by `vanta-app`/`vanta-browser`).

## 3. Inputs, outputs, and interfaces

Inputs:

- A display list and damage rectangles from the layout/renderer boundary.
- Viewport, device pixel ratio, scale, and surface size.
- Font data from the font provider and decoded image/texture resources.
- Window/surface handles owned by `vanta-app` or a platform integration layer.

Outputs:

- Presented frames on a `wgpu` surface.
- Errors/status: no adapter, device lost, surface lost/outdated, out of memory,
  shader/validation error, unsupported texture format.
- Renderer statistics for diagnostics and performance tracking (frame time,
  command count, draw calls, texture memory, cache hits) without claiming
  numbers until measured.
- Presented-frame acknowledgements for event-loop scheduling and idle CPU.

Interfaces:

- Display list types are owned by the renderer or a documented shared display
  list contract. Layout emits geometry and paint metadata; a display-list
  builder (owned by renderer or a small shared render-interface crate per
  ADR) turns them into draw commands without DOM access.
- Resource providers (fonts, images) return typed handles with explicit
  lifetimes. The renderer does not read files or fetch URLs.
- `wgpu`/`winit` types stay inside `vanta-renderer`/`vanta-app`; other crates
  exchange plain VANTA types.

## 4. Invariants

- All GPU resources are explicitly owned and released; no leaks across surface
  or window lifecycle events.
- Every draw command references valid resources and finite geometry.
- Clip stacks are balanced; no command draws outside its declared clip unless
  intentionally unclipped.
- Frame presentation only occurs for a valid acquired surface texture.
- No hardcoded page output: every pixel originates from layout/display-list
  commands and decoded resources.
- Shader code is authored in VANTA (WGSL) and validated by `wgpu`; shader
  source is versioned with the renderer.
- Texture and glyph cache sizes are bounded with explicit eviction policies.
- Idle state submits no frames without damage or invalidation.

## 5. Standards references

- WebGPU/WGSL semantics as implemented by the pinned `wgpu` version.
- PNG, JPEG, and other selected image format specifications.
- CSS Compositing and Blending, CSS Overflow clipping semantics, and CSS
  Color where they affect displayed output.
- OpenType/font format specifications where text rendering needs them.
- Platform windowing contracts via `winit`.

## 6. Error handling

- Initialization failures are returned as typed errors; the app layer decides
  whether to retry, show an error, or exit. The renderer never pretends a frame
  was drawn when it was not.
- `SurfaceError::Lost`/`Outdated` triggers resource reconfiguration; `OutOfMemory`
  is surfaced and caches are trimmed before retrying where safe.
- Device validation errors are reported in debug builds and diagnostics; they
  are defects to fix, not ignored.
- Image decode failures produce an explicit failure (or a documented broken
  image placeholder only if product policy calls for it) and never garbage
  pixels.
- Missing glyphs use the font fallback chain; if none exists, a documented
  replacement glyph is used and the condition can be diagnosed.
- Errors are not swallowed inside draw submission.

## 7. Security considerations

- GPU drivers and window systems are outside VANTA's memory-safety boundary.
  Keep `wgpu` usage within validated APIs, validate shader inputs, enforce
  texture/buffer limits, and treat driver errors as failures.
- No `unsafe` in VANTA code without review. If platform integration later
  requires `unsafe`, isolate it in a small reviewed module with documented
  invariants and tests.
- Image decoders process untrusted bytes. Enforce maximum dimensions, pixel
  count, decompression ratio, and memory limits before allocation; decode in a
  constrained worker where feasible. Decoder crates require Phase 5 ADRs.
- Fonts are untrusted data. Limit table sizes, glyph counts, and cache memory;
  do not let font parsing block the UI or exhaust memory.
- Texture uploads from decoded images are treated as untrusted content: no
  direct GPU pointer access, no cross-origin readback, and bounded dimensions.
- Zoom/scale calculations must stay finite and within GPU limits.

## 8. Dependencies

- `wgpu` and `winit` are the planned general-purpose graphics/windowing
  libraries for this phase; exact versions are pinned in Cargo.lock and
  evaluated in `docs/DEPENDENCIES.md` before addition.
- Font parsing/rasterization and image decoding libraries, if used, are
  general-purpose libraries evaluated by ADR. They must not be browser
  engines or include an existing rendering engine.
- `vanta-layout`, `vanta-style`, `vanta-dom` are inputs through documented
  interfaces, not direct DOM traversal from render code.
- No Chromium/Skia/WebRender/other engine compositor.

## 9. Test strategy

- Unit tests for display-list construction, command encoding, clip-stack
  balance, viewport transforms, and texture cache eviction.
- Headless `wgpu` tests where an adapter is available: render deterministic
  scenes to offscreen textures and compare pixels with documented tolerances.
  Tests that require a GPU are reported as skipped when unavailable, never as
  passed.
- Image decoder tests: valid formats, corrupt headers, truncated data,
  decompression bombs, dimension limits, and alpha handling.
- Text tests: shaping/advance consistency with layout's measurer, glyph cache
  behavior, fallback. Golden images only where tolerance is understood.
- Visual regression fixtures for representative HTML/CSS pages once layout
  exists, with explicit tolerance thresholds and human review of large
  baseline changes.
- Performance benchmarks: frame CPU/GPU time, draw calls, texture memory,
  startup time to first frame, idle CPU wakeups, and dirty-region redraw cost.
  Numbers are recorded from real runs in [PERFORMANCE.md](../PERFORMANCE.md).

## 10. Phase status and failure modes

Phase status: **not started**. Phase 5 begins after layout produces a stable
box/paint interface.

| Failure | Detection | Handling |
| --- | --- | --- |
| No GPU adapter/surface | Initialization error | Return typed error; app shows actionable failure, no fake rendering |
| Surface lost/outdated | `wgpu` surface error | Reconfigure and retry within a bounded policy |
| Device lost | Error scope/device event | Stop submission, report, attempt bounded reinitialization |
| Shader/validation error | wgpu validation error | Defect: fail tests, fix shader/pipeline; diagnostic log |
| Image decompression bomb | Decoder dimension/limit checks | Reject before large allocation; explicit decode error |
| Unbounded glyph/texture cache | Memory benchmarks and counters | Bounded caches with eviction and diagnostics |
| Continuous idle redraw | Idle CPU measurements | Event-driven frame scheduling; redraw only on damage |
| Pixel differences from layout | Visual regression tests | Reconcile transforms/metrics; do not pin wrong output without review |
