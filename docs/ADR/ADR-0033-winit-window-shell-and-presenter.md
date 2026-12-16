# ADR-0033: winit window shell, SurfacePresenter, and damage-driven redraw

Status: **Accepted** (Phase 8, 2026-12-16)

## Context

Phase 5 built `vanta-renderer` with a wgpu headless path and a winit viewer
(`run_window`) that displayed one fixed display list. Phase 8 needs a real
browser window whose content changes after navigation, input, and layout. The
browser state must stay testable on a headless build VM, and `wgpu` types must
remain confined to the renderer crate (ADR-0023).

## Decision

1. Split browser behavior into a toolkit-independent `vanta-browser` crate and
   a thin `vanta-app` crate that depends on `winit` (same pinned 0.30.13 and
   feature set as the renderer).
2. Add `vanta_renderer::SurfacePresenter` to own the winit `Window`, wgpu
   surface/device/queue, and `GpuContext::encode` presentation. Expose only
   safe operations (`new`, `window_id`, `request_redraw`, `set_title`,
   `inner_size`, `scale_factor`, `resize`, `present`) so no `wgpu` type leaks
   to `vanta-app`.
3. `vanta-app` builds an `EventLoop<UserEvent>` with `ControlFlow::Wait` and
   an `EventLoopProxy<UserEvent>` wake callback installed on `BrowserSession`.
   Window events map to session methods; `RedrawRequested` calls
   `BrowserSession::take_present_frame()` and presents only when damage is
   pending. `present()` consumes pending damage; worker wakeups request a
   redraw only when `poll()` reports a change with damage.
4. `vanta-browser` performs network I/O on one worker thread that returns only
   `Send` data (`FetchedDocument`, `Vec<FetchOutcome>`). DOM/JS/style/layout/
   storage remain on the UI thread because `Document`/`Runtime` are not
   `Send`.
5. Headless tests and benchmarks drive `BrowserSession` directly and paint the
   composed display list with the CPU `Canvas`. No window mock exists; the
   only window code is the real winit path, which fails clearly when no display
   or adapter is available.

## Alternatives considered

- **Put browser state and winit handling in one crate:** simpler initially, but
  would make navigation/layout/event logic untestable without a display and
  would couple browser behavior to winit types. Rejected.
- **Upload CPU `Canvas` pixels through a new GPU texture pipeline:** would
  duplicate the existing GPU display-list pipeline and add another shader and
  atlas path. Presenting the same composed `DisplayList` through the existing
  `GpuContext` reuses verified pipeline code and keeps chrome/page composition
  identical across CPU and GPU paths. The CPU `Canvas` remains the headless
  reference.
- **Continuous redraw or polling loop:** would waste CPU and obscure idle
  behavior. Event-driven damage with `ControlFlow::Wait` is used instead.
- **Async network runtime (tokio) in the browser:** adds a runtime dependency
  not needed for one sequential fetch worker; a standard-library thread and
  channels keep dependencies minimal. Cancelling an in-flight blocking fetch
  is not possible with this design and is recorded as a gap.

## Consequences

- `vanta-app` has no `wgpu` dependency; `vanta-browser` has no `winit`
  dependency.
- Browser navigation works in headless tests; window creation, input mapping,
  and GPU presentation compile and lint but were not executed on the build VM
  (no display). No claim of a viewed window is made.
- Worker fetches are sequential and not cancellable mid-request; queued
  navigations wait behind an in-flight request. Stale results are discarded by
  job id and tab loading state.
- GPU presentation repaints the whole composed list when any damage exists;
  partial repaint is implemented and measured only on the CPU path.
