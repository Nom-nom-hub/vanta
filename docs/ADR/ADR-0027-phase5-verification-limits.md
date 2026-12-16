# ADR-0027: Phase 5 Verification Limits on the Build Machine

- **Status:** Accepted (record of verification environment)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 5 adds wgpu and winit paths. The build machine is a headless cloud VM
with two logical CPUs, no `/dev/dri` GPU device, no Vulkan driver verified, and
no X11/Wayland display server. Honesty rules forbid claiming that a GPU or
window path works when it was not executed.

## Decision

- Verify and report the CPU reference path, display-list builder, PNG decoder,
  dirty-region repaint, and pixel assertions through `cargo test --workspace`.
- Compile and lint the wgpu headless and winit window paths on every build
  (`cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D
  warnings`).
- The headless GPU test calls `GpuRenderer::new_headless(64, 48)`. On this VM
  wgpu returned `GpuError::NoAdapter`; the test prints "GPU headless test
  skipped: no wgpu adapter on this machine" and returns without rendering or
  comparing pixels. The test does not pass on a fake result.
- The winit window path is compiled (and the example `render_window` builds),
  but `run_window` was not executed because no display server exists on the
  VM. No screenshot or visual claim is made.
- `GpuRenderer::render_to_texture` and `window::run_window` remain untested on
  real hardware; the next owner with a GPU/display must run them and record
  the observed result.

## Consequences

- Phase 5 is complete for the documented scope on the CPU reference path and
  build-verified on the GPU/window path; GPU and window runtime behavior is
  not yet verified.
- `docs/KNOWN_GAPS.md` and `docs/specs/05-renderer.md` state this limit
  explicitly.
- A machine with a Vulkan/GLES driver and a display server is required to
  close these verification gaps; no GPU hardware was available here.

## References

- `tests/render_phase5.rs` (`should_match_cpu_reference_or_report_no_adapter_on_headless_gpu`).
- `docs/KNOWN_GAPS.md`, `docs/specs/05-renderer.md`.
