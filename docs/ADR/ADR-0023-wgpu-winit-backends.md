# ADR-0023: wgpu and winit Versions, Features, and Backend Policy

- **Status:** Accepted (Phase 5)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

The owner brief requires GPU drawing through `wgpu` and a real window path
through `winit`. Both are general-purpose libraries at the edge of the engine:
`wgpu` for GPU access and `winit` for window creation/events. Neither may
replace a VANTA subsystem, and both add a large transitive dependency tree,
native platform code, and `unsafe` inside dependencies. The Phase 4 tree had
zero third-party dependencies, so the exact versions, features, purpose, and
weight must be recorded.

## Decision

- Add `wgpu = "=31.0.1"` with `default-features = false` and features
  `["std", "wgsl", "vulkan", "gles"]`. Default desktop features for other
  platforms (`dx12`, `metal`) and `webgpu`/`web` are disabled to reduce build
  weight and wasm surface. Windows, Linux, and macOS targets that need
  `dx12`/`metal` later will require a platform-specific feature review.
- Add `winit = "=0.30.13"` with `default-features = false` and features
  `["x11", "wayland", "wayland-dlopen", "rwh_06"]`. The window CSD/adwaita
  feature is disabled; focus is a plain content window.
- Both crates are used only inside `vanta-renderer`; no `wgpu`/`winit` type
  crosses the crate boundary except in `GpuRenderer`/`WindowConfig` method
  signatures where `wgpu::TextureFormat` is returned. Display lists, images,
  colors, and geometry remain plain VANTA types.
- **Shared pipeline:** one WGSL vertex/fragment pipeline draws textured quads
  in a single render pass. Solid rectangles sample a reserved 1×1 white atlas
  texel; glyph cells and decoded images are packed into a 2048×2048 RGBA8
  atlas rebuilt per frame; rectangles, borders, glyph quads, and image or
  placeholder quads are emitted into one CPU-side vertex buffer (48 bytes per
  vertex, serialized with `f32::to_le_bytes`, no `unsafe`). Clipping is done
  in the fragment shader against a device-pixel clip rectangle. Blending is
  standard source-over (`wgpu::BlendState::ALPHA_BLENDING`).
- **Headless path:** `GpuRenderer::new_headless(width, height)` requests an
  adapter without a surface, renders to an `Rgba8Unorm` offscreen texture with
  `COPY_SRC`, copies it to a mapped readback buffer (256-byte row alignment),
  strips padding, and returns tightly packed RGBA8 pixels. No adapter returns
  `GpuError::NoAdapter`; the GPU test prints a skip message and returns
  without claiming a rendered frame.
- **Window path:** `window::run_window(display_list, images, WindowConfig)`
  runs a `winit` 0.30 `ApplicationHandler` with `ControlFlow::Wait`. It
  creates the surface from the window, requests a surface-compatible adapter,
  configures a non-sRGB format when available (so sRGB byte colors map
  directly), uses `PresentMode::Fifo`, and redraws only on resume, resize,
  scale change, and explicit redraw requests. Surface status handling:
  `Outdated`/`Lost` reconfigure and request a redraw; `Timeout`/`Occluded`
  skip the frame; `Validation` returns a typed error and exits the loop.
- **Async execution:** wgpu's native request methods are futures. A small
  single-threaded poll loop using `std::task::Waker::noop()` drives adapter
  and device requests, avoiding an async runtime dependency.
- **No unsafe in VANTA:** the renderer crate keeps `#![forbid(unsafe_code)]`.
  `wgpu` and `winit` contain internal `unsafe` and platform FFI; VANTA wraps
  them through safe public APIs only. Their licences are MIT OR Apache-2.0
  (`wgpu` 31.0.1) and Apache-2.0 (`winit` 0.30.13), compatible with MIT
  distribution.

## Weight measured during adoption

- `cargo generate-lockfile` resolves 238 packages (297 tree nodes) for
  `wgpu 31.0.1` + `winit 0.30.13` with the features above.
- A scratch debug build on the cloud VM (AMD Ryzen 7 3800X, 2 logical CPUs,
  rustc 1.100.1) took 1m04s real (1m52s user) and produced a 1,003 MB
  `target/` directory for that probe alone. The workspace `target/` is cleaned
  after work; `[profile.dev] debug = "line-tables-only"` reduces debug artifact
  size.
- Registry download for the probe was about 153 MB.
- These numbers are recorded from the actual builds, not estimated. No GPU
  was present on the build VM (`/dev/dri` absent), so runtime memory and GPU
  startup cost are not measured.

## Alternatives considered

- **Default features for wgpu/winit.** Rejected: pulls wasm/web and unused
  backends, increasing compile time and binary size.
- **`softbuffer` or a custom software-only path only.** Rejected as a
  replacement: wgpu is required for GPU drawing. **Phase 16 amendment:**
  `softbuffer = "=0.4.8"` (default features off; `x11`, `x11-dlopen`,
  `wayland`, `wayland-dlopen`) is added in `vanta-renderer` for **raw
  framebuffer presentation only** in `CpuPresenter`, the fallback window used
  only when no wgpu device/surface can be created. It performs no drawing,
  text, layout, or rasterization; the CPU `Canvas` paints the complete frame
  and softbuffer only presents the finished pixel buffer. wgpu remains the
  primary window path and the software path is not a GPU substitute. This
  avoids unsafe platform blitting in VANTA; `#![forbid(unsafe_code)]` is kept.
  This added seven lockfile registry entries (281 total packages).
- **Add an async runtime (`pollster`, `futures-executor`) for requests.**
  Rejected: a 15-line no-op-waker poll loop covers native wgpu requests
  without another dependency.
- **Per-image textures and bind groups.** Deferred: one atlas keeps a single
  bind group per frame; a larger or multi-atlas resource cache is future work.
- **sRGB surface format with linearized shader colors.** Rejected for now:
  choosing a non-sRGB surface format when available keeps byte colors
  direct. Platforms that only expose sRGB formats will need an explicit
  sRGB color-space decision.

## Consequences

- The workspace now has third-party dependencies; `Cargo.lock` is committed
  and pins exact versions. `docs/DEPENDENCIES.md` records the evaluation.
- Building tests now compiles wgpu/winit. The GPU and window paths were
  compiled and clippy-checked on the build VM, but could not be executed there
  because no GPU adapter and no display server exist. They must be verified on
  hardware with a GPU and a windowing system before claiming visual results.
- The GPU atlas is rebuilt and uploaded every frame, which is simple but not
  optimal; glyph/image caching and partial atlas updates are future work.
- A 2048×2048 atlas bounds glyph coverage (ASCII printable only) and image
  sizes; larger images are not drawn on the GPU path (and are not silently
  misdrawn).
- `winit` 0.31 is in beta at adoption time; 0.30.13 stable is pinned.

## Failure modes and mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| No GPU adapter | `request_adapter` error | Typed `GpuError::NoAdapter`; no fake frame; window logs and falls back to `CpuPresenter` (Phase 16) |
| Device request failure | `request_device` error | `GpuError::RequestDevice` with message |
| Surface lost/outdated | `CurrentSurfaceTexture` status | Reconfigure and request redraw (bounded by events) |
| Surface validation error | `CurrentSurfaceTexture::Validation` | Typed error, exit event loop |
| Readback callback/mapping failure | Channel result / map result | `GpuError::Readback` |
| Atlas overflow | Bounds checks in `build_atlas` | Entry omitted; nothing drawn with garbage UVs |
| Dependency weight/compile time | Measured above; workspace `cargo clean` after work | Feature trimming; re-measure at upgrades |

## References

- `crates/vanta-renderer/src/gpu.rs`, `window.rs`.
- `docs/DEPENDENCIES.md`, ADR-0005, ADR-0022.
- wgpu 31.0.1 and winit 0.30.13 crate metadata and source inspected from the
  Cargo registry during adoption.
