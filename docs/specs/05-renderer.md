# Subsystem specification: Renderer (`vanta-renderer`)

Status: **implemented for the documented Phase 5 scope** (2026-12-16).
Known gaps are listed in [../KNOWN_GAPS.md](../KNOWN_GAPS.md). Decisions are
recorded in ADR-0022 through ADR-0026.

## 1. Purpose and ownership

`vanta-renderer` owns the display-list representation, the CPU reference
rasterizer, the built-in glyph rasterizer, the PNG image decoder and image
store, clipping, alpha compositing, dirty-region repaint, the wgpu backend
(headless texture readback and surface presentation through winit), and the
winit window path.

It does not parse HTML or CSS, run layout, fetch resources, or implement
browser UI. It consumes a Phase 4 `LayoutTree` through its public fields and
produces pixels or typed errors. It is `#![forbid(unsafe_code)]`; `wgpu` and
`winit` are used only through their safe public APIs.

## 2. Implemented scope

- **Display list** (`display_list.rs`):
  - `DisplayList { viewport: Size, background: Color, commands:
    Vec<DrawCommand>, diagnostics }` in CSS pixels.
  - `DrawCommand`: `FillRect { rect, color }`, `Border { rect, edges,
    colors }` (four solid strips with per-side color), `TextRun { rect,
    baseline, text, font_size, color }`, `Image { rect, image:
    Option<ImageId> }`, `PushClip { rect }`, `PopClip`.
  - `build_display_list(tree, images: &ImageTable)` visits boxes in
    `LayoutTree::paint_order` (Phase 4 basic z-order): element boxes emit
    background over the border box, borders, and for `img` boxes an image or
    placeholder command; boxes with line boxes emit text runs for non-empty
    fragments using the fragment owner's color and font size.
  - Clipping uses the viewport intersected with strict ancestors' `clip_rect`
    values; a box with its own `clip_rect` clips its own text. The clip stack
    is balanced (`DisplayList::clips_balanced`) and uses at most one nested
    frame because clips are precomputed cumulatively.
  - Diagnostics (`DisplayListDiagnosticKind`): `ZeroSizedImage`
    (`zero-sized-image`) and `ImagePlaceholder` (`image-placeholder`).
- **CPU reference rasterizer** (`raster.rs`):
  - `Canvas { width, height, pixels: Vec<u8> }` RGBA8, created with an opaque
    or alpha background; `new` returns `CanvasError::InvalidSize` for zero or
    overflowing sizes.
  - `paint(list, images)` at scale 1.0 and `paint_scaled(..., scale)` with a
    validated positive finite scale (CSS pixels to device pixels).
  - Rectangles and borders fill pixel rectangles; alpha uses source-over
    integer blending; text draws built-in glyphs; images use nearest-neighbor
    scaling; missing images draw a deterministic placeholder (gray fill,
    border, diagonals).
  - Axis-aligned clip stack (max 256 frames), clip commands intersect with
    the base clip; `PopClip` underflow and clip overflow are counted in
    `PaintStats`, never panics.
  - `PaintStats`: commands, fills, borders, text_runs, glyphs, missing_glyphs,
    missing_glyph_sample (≤16 distinct chars), images, placeholders,
    pixels_written, damage_rects, clip_underflows, clip_overflows.
- **Text** (`font.rs`, `font_data.rs`; ADR-0024):
  - Built-in 5×7 bitmap glyphs for printable ASCII U+0020..=U+007E.
  - Advances match `SimpleFontMetrics`' quarter-em table; glyph ink height
    `round(0.75 × font-size)`, width `round(0.85 × advance)`, centered in the
    advance cell above `baseline` from the layout fragment.
  - Non-ASCII and unsupported characters are not drawn; they increment
    `missing_glyphs` and are sampled in `missing_glyph_sample`. No fake
    placeholder boxes are drawn for text.
- **Images** (`png.rs`, `inflate.rs`, `image.rs`; ADR-0025):
  - In-house PNG decoder: 8-bit grayscale/RGB/gray+alpha/RGBA, indexed
    1/2/4/8-bit with `PLTE`, `tRNS` for indexed/grayscale/RGB, filters 0–4,
    non-interlaced. 16-bit depths and Adam7 interlacing return
    `ImageError::Unsupported`.
  - In-house bounded zlib/DEFLATE decompressor (stored, fixed, dynamic
    Huffman), Adler-32 and chunk CRC-32 verification, output cap equal to
    expected scanline size.
  - `ImageLimits` defaults: 8192×8192, 16,000,000 pixels, 64 MiB encoded.
    Input over limits, bad signature, truncation, bad CRC/framing, unknown
    critical chunks, invalid palette/filter, and inflate errors return typed
    `ImageError` values.
  - Phase 10 adds in-house baseline JPEG, first-frame GIF, SVG-for-`<img>`,
    and WebP container validation; Phase 15 adds lossy VP8 (including `VP8X`
    + uncompressed `ALPH`); Phase 17 adds VP8L lossless (transforms, LZ77,
    color cache, meta-Huffman groups) and VP8L-compressed `ALPH` method 1.
    Animated WebP and `ALPH` preprocessing remain typed `Unsupported` errors.
  - `ImageStore` owns decoded `Image` values and returns `ImageId` handles;
    `ImageTable` maps DOM `NodeId` (image element) to `ImageId` for the
    display-list builder. The renderer never reads files or URLs.
- **Clipping and compositing**: axis-aligned clips from layout clip
  rectangles; source-over alpha blending for fills, borders, glyphs, images,
  and placeholders; stacking order comes from `LayoutTree::paint_order`.
  `opacity` layers, transforms, and blend modes are not implemented.
- **Dirty regions** (`dirty.rs`; ADR-0026):
  - `DirtyRegion` conservatively merges overlapping/touching rectangles and
    caps at 64 rectangles; `DamageTracker` accumulates pending damage and
    counts taken frames.
  - `Canvas::paint_dirty(list, images, damage)` (and `_scaled`) clears each
    clamped damage rectangle to the list background and replays the command
    list clipped to it, leaving pixels outside damage untouched. Stats report
    `damage_rects`, commands, and pixels written.
- **wgpu backend** (`gpu.rs`; ADR-0023):
  - `GpuRenderer::new_headless(width, height)` -> typed errors
    (`NoAdapter`, `RequestDevice`, `InvalidSize`, `Device`, `Readback`).
  - One WGSL pipeline draws textured quads (48-byte vertex: position, UV,
    color, clip) with source-over alpha and per-fragment rectangle clipping.
    Atlas (2048×2048 RGBA8, rebuilt per frame) holds the reserved white texel,
    ASCII glyph cells, and decoded images (largest-fit omission on overflow;
    no garbage UVs).
  - **Phase 16:** pure `atlas.rs` functions own packing, half-texel UVs
    (`glyph_uv`, normalized once), row pitch rounded to the 256-byte copy
    alignment, and padded upload data. The WGSL and the software comparison
    path share them. The old UV closure divided left/top by the atlas size
    twice while leaving right/bottom in texel units; glyph quads interpolated
    from the atlas origin to each glyph corner, producing scrambled shapes with
    correct advances.
  - Real-font glyph pen/baseline positions are rounded in device pixels to
    match the CPU rasterizer before emitting quads.
  - `software_gpu_render` runs the same atlas, padded upload, vertices,
    nearest sampling, fragment clip, and alpha blend on the CPU for tests and
    no-adapter self-check comparison (`pixel_mismatch_count` uses a channel
    tolerance).
  - `render_to_texture(list, images, scale) -> GpuReadback { width, height,
    pixels }` renders to an `Rgba8Unorm` offscreen texture and reads back
    tightly packed RGBA8 with row padding removed.
- **winit window path** (`window.rs`):
  - `run_window(display_list, images, WindowConfig { title, width, height })`
    creates a window and surface, requests a compatible adapter, configures a
    non-sRGB format when available with `PresentMode::Fifo`, and draws on
    expose, resize, scale change, and redraw requests with
    `ControlFlow::Wait` (no idle continuous redraw).
  - `Outdated`/`Lost` reconfigure and request redraw; `Timeout`/`Occluded`
    skip; `Validation` returns a typed `WindowError`. Event-loop, window, GPU,
    and surface errors are returned, not swallowed.
  - **Phase 16:** `SurfacePresenter` (`present.rs`) is the window presenter;
    when GPU/surface setup fails, `vanta-app` logs the reason and uses
    `CpuPresenter`, which paints the whole frame with the CPU `Canvas` and
    presents the finished `0x00RRGGBB` pixels through a softbuffer framebuffer.
    `vanta --gpu-selfcheck` renders the deterministic test frame through the
    wgpu offscreen path, reads it back, compares with CPU, writes
    `docs/screenshots/window-gpu.png` on an adapter, and exits nonzero on
    mismatch; with no adapter it prints `SKIPPED` and writes no PNG.
- **Example**: `examples/render_window.rs` renders an HTML file (optional
  CSS file) or a built-in demo page through the window path and prints parse,
  CSS, and display-list diagnostics to stderr.

## 3. Inputs, outputs, and interfaces

Inputs: Phase 4 `LayoutTree`, `ImageStore` (decoded RGBA8 images),
`ImageTable` (`NodeId -> ImageId`), optional target dimensions/scale,
`DirtyRegion`/damage rectangles, and window configuration.

Outputs: `DisplayList` and diagnostics; `Canvas` pixels and `PaintStats`;
`DirtyRegion`/`DamageTracker`; `GpuReadback` pixels; presented frames or
typed `CanvasError`, `ImageError`, `GpuError`, `WindowError`, `WindowError`
variants. `vanta-renderer` re-exports its public types through
`vanta::renderer`.

Dependency direction: `vanta-renderer -> vanta-layout, vanta-style,
vanta-dom` plus `wgpu`/`winit` at the edge only. Layout never depends on the
renderer.

## 4. Invariants

- Display lists produced by `build_display_list` have balanced
  `PushClip`/`PopClip` commands; clips are axis-aligned and finite.
- All geometry passed to rasterization is checked for finiteness and
  positive dimensions; invalid rectangles are skipped, not drawn.
- Paint order is `LayoutTree::paint_order`; later commands overwrite earlier
  ones (with alpha blending).
- Full paint clears the entire canvas to `DisplayList::background`; dirty
  paint clears and repaints only the supplied damage.
- Missing glyphs never produce fake pixels; missing images always produce a
  visible placeholder plus a diagnostic/counter.
- No `unsafe` in VANTA code; no `unwrap`/`expect` on untrusted renderer input.
- Errors are typed and returned; the GPU test skips only on `NoAdapter` and
  prints that it skipped.

## 5. Standards references

- WebGPU/WGSL semantics as implemented by `wgpu 31.0.1`.
- PNG (ISO/IEC 15948), zlib RFC 1950, DEFLATE RFC 1951.
- CSS Compositing/Blending for source-over alpha; CSS Overflow clipping
  concepts as supplied by Phase 4 `clip_rect`.
- CSS Color byte values are rendered directly as sRGB bytes without color
  management.
- Platform windowing through `winit 0.30.13`. Pixel-perfect browser or
  reftest conformance is not claimed.

## 6. Error handling

- Renderer allocation/scale errors: `CanvasError::InvalidSize`,
  `InvalidScale`.
- Image errors: `ImageError` variants for input size, signature, truncation,
  chunk framing/CRC, unknown critical chunk, invalid header/dimensions/palette/
  filter, pixel limits, unsupported features, inflate errors, size mismatch,
  invalid pixel buffer.
- GPU errors: `GpuError::{NoAdapter, RequestDevice, Device, InvalidSize,
  Readback, Surface}`.
- Window errors: `WindowError::{EventLoop, Window, Gpu, Surface}`; surface
  validation errors end the loop and are returned from `run_window`.
- Display-list and paint diagnostics/counters surface image placeholders,
  zero-sized images, missing glyphs, and clip-stack violations.

## 7. Security considerations

- Renderer processes untrusted layout output, decoded images, and bytes only
  through bounded, checked paths: PNG dimensions/pixel/encoded limits are
  enforced before allocation; inflate output is capped; back-references are
  validated; CRC and Adler checks are verified; chunk lengths use checked
  arithmetic; unknown critical chunks fail.
- No file, network, or system font access. No `unsafe` in VANTA code;
  `wgpu`/`winit` internal `unsafe` and platform FFI are confined to those
  dependencies and called through safe APIs.
- Clip depth is capped; non-finite geometry is skipped; atlas packing checks
  bounds before writing texels; image UVs are omitted if they do not fit
  rather than reading garbage.
- Not yet fuzzed; PNG/inflate fuzzing is Phase 9 hardening (documented gap).
- Texture uploads are limited to decoded RGBA8 data; no cross-origin readback
  or GPU pointer access exists.

## 8. Dependencies

- First-party: `vanta-layout`, `vanta-style`, `vanta-dom`.
- Third-party (graphics/window edge only): `wgpu = "=31.0.1"` (features
  `std, wgsl, vulkan, gles`; MIT OR Apache-2.0), `winit = "=0.30.13"`
  (features `x11, wayland, wayland-dlopen, rwh_06`; Apache-2.0), and
  `softbuffer = "=0.4.8"` (features `x11, x11-dlopen, wayland, wayland-dlopen`;
  MIT OR Apache-2.0; raw CPU-fallback framebuffer presentation only). See
  `docs/DEPENDENCIES.md` and ADR-0023 for weight measurements and the Phase 16
  amendment.
- No image decoding or font crates; PNG/DEFLATE and bitmap font are
  first-party.

## 9. Test strategy

- Unit tests in `vanta-renderer`: glyph table completeness (7×5, printable
  ASCII), non-ASCII missing, quarter-em advance parity; dirty-region merge/
  disjoint/ignore-invalid; inflate stored block, output cap, Adler mismatch;
  alpha blending and invalid canvas scale/size.
- `tests/render_phase5.rs` (8 tests through the public `vanta` facade):
  1. End-to-end layout -> display list -> headless CPU paint: background
     colors at known points, border strips, text glyph pixels in the correct
     band and none outside, clipping of an oversized child, z-order overlap,
     missing non-ASCII glyph not drawn, display-list command kinds and clip
     balance.
  2. `tests/fixtures/simple.html` parsed with the default UA stylesheet plus
     author CSS: known background pixels (body padding, html background,
     canvas white), blue `h1` glyph pixels in its band, black paragraph glyph
     pixels below, zero missing glyphs.
  3. `tests/fixtures/malformed.html`: recovery parse -> style -> layout ->
     paint without panic; text pixels present.
  4. Image placeholder + decoded PNG (`png_rgba_4x4.png`) painted from a
     display list with `ImageTable`; placeholder diagnostic counted.
  5. Direct display-list clip stack + 50% alpha blending blend check.
  6. Dirty-region repaint: outside-damage pixels keep the old frame, inside
     updates; `DamageTracker`/`DirtyRegion` behavior.
  7. PNG decode variants (`png_rgba_4x4.png`, `png_indexed_4x2.png`,
     `png_gray_2x2.png`, `png_rgb_2x2.png`) with exact pixel values; corrupt
     signature/truncation/CRC/dimension/pixel/input limits; unsupported
     16-bit/interlaced rejected; unknown critical chunk rejected; bad zlib
     reported.
  8. Headless wgpu smoke test: renders a scene to a 64×48 texture and compares
     readback with CPU reference; on a machine with no adapter it prints a
     skip message and returns without claiming a render.
- **Phase 16 tests:** `tests/render_phase16.rs` compares the shared
  atlas/padded-upload/vertex/shader model (`software_gpu_render`) against the
  CPU reference for bundled-font strings and a colored image (failed with
  9,064 mismatched pixels before the UV fix; passes with 0 after) and checks
  the 1024×768 self-check frame. Unit tests in `atlas.rs`/`gpu.rs` verify UV
  normalization once, 256-byte row padding, and that the comparison detects a
  wrong row pitch, swapped glyph channels, and offset glyph rectangles.
- Not covered by automated tests in this environment: real GPU adapter
  execution (skipped: no adapter), winit window presentation or CPU fallback
  presentation (no display server), and real hardware GPU pixel readback
  (`vanta --gpu-selfcheck` prints `SKIPPED` here; run on Windows per
  `docs/WINDOW.md`).

## 10. Phase status and failure modes

Phase status: **implemented for the documented Phase 5 scope, with Phase 16
GPU text/self-check/fallback fixes** (2026-12-16). The CPU pipeline, PNG
decoder, display list, dirty-region repaint, software GPU-shader comparison,
and pixel-readback tests run headlessly. The wgpu and winit paths compile and
pass clippy, but real GPU/window execution still needs a hardware run on
Windows (`docs/WINDOW.md`). Known gaps are listed in
[../KNOWN_GAPS.md](../KNOWN_GAPS.md).

| Failure | Detection | Handling |
| --- | --- | --- |
| No GPU adapter/surface | `request_adapter` error | `GpuError::NoAdapter`; GPU test skips with a message; `--gpu-selfcheck` skips; window logs and uses CPU fallback presenter |
| Surface lost/outdated | `CurrentSurfaceTexture::Lost/Outdated` | Reconfigure and request redraw |
| Surface validation error | `CurrentSurfaceTexture::Validation` | Returned as `WindowError`; event loop exits |
| Device/request failure | wgpu error | Typed `GpuError` with message |
| Image decompression bomb | Dimension/pixel limits + output cap | Reject before large allocation |
| Unsupported PNG feature | IHDR validation | `ImageError::Unsupported`, no pixels |
| Missing glyph | `BuiltInFont::glyph_rows` | Not drawn; counted and sampled |
| Missing image resource | `image: None` | Visible placeholder + diagnostic + counter |
| Clip stack misuse | `clips_balanced` + rasterizer counters | Test assertion; counted overflows/underflows |
| Atlas overflow | Bounds checks in `build_atlas` | Entry omitted; never garbage UVs |
| Invalid scale/geometry | Validation/skip checks | Typed error or command skipped |
