# VANTA window, GPU self-check, and Windows verification

Status date: 2026-12-16 (Phase 16).

## What was verified without a GPU

The cloud build VM has no display server and no wgpu adapter. The GPU shader
itself was not executed here. The following were verified in software:

- The atlas packer, upload layout, and UV math now live in pure functions in
  `crates/vanta-renderer/src/atlas.rs` and are shared by the wgpu path, the
  window presenter, and the tests.
- `software_gpu_render` runs the same packed atlas, padded upload layout,
  vertex generation, nearest texture sampling, clipping, and source-over blend
  used by the WGSL pipeline on the CPU.
- `tests/render_phase16.rs` compares that pipeline against the CPU reference
  rasterizer for several bundled-font strings and a colored image. The test
  failed before the UV fix with **9,064 mismatched pixels** and now reports
  **0 mismatches** (channel tolerance 2).
- Unit tests in `vanta-renderer` prove the comparison detects a wrong upload
  row pitch, swapped glyph channels, and offset glyph rectangles. Another unit
  test checks row padding to the 256-byte copy alignment.
- The `vanta --gpu-selfcheck` command was executed on the cloud VM and printed:

```text
GPU self-check: SKIPPED - no wgpu GPU adapter is available in this environment.
No docs/screenshots/window-gpu.png was written because no GPU frame was rendered. Run on Windows from the repository root:
  cargo run --release -- --gpu-selfcheck
```

No `docs/screenshots/window-gpu.png` is committed because no real adapter
rendered one here. The CPU headless screenshots are under
`docs/screenshots/`; `error-page.png` was refreshed and shows the real reason
(`connection to '127.0.0.1:1' failed: Connection refused (os error 111)`).

## Run the window on Windows

Run these commands from the repository root in PowerShell:

```powershell
cargo build --release --bin vanta
.\target\release\vanta.exe --no-restore https://example.com/
```

Or, without building separately:

```powershell
cargo run --release -- --no-restore https://example.com/
```

The window uses the real network stack and the operating-system certificate
trust store. On Windows, individual certificates or store entries that rustls
cannot parse are now skipped; HTTPS still verifies against the usable system
roots and fails closed if no usable roots remain. The navigation worker keeps
the typed `NetworkError` instead of replacing it with a generic placeholder, so
an error page shows the actual reason (for example a DNS, TLS, timeout,
connection, or trust-store message).

If the window cannot create a wgpu device or surface, it logs clearly on the
console and opens the window with the CPU reference renderer for the whole
frame (chrome and page) through the software framebuffer presenter:

```text
vanta: GPU window device unavailable (<reason>); falling back to the CPU renderer for the whole window (chrome and page)
```

The normal path remains the wgpu surface presenter; the CPU path uses
`softbuffer` only to present CPU-painted pixels when no GPU device exists.

## Run the GPU self-check on Windows

```powershell
.\target\release\vanta.exe --gpu-selfcheck
```

Or:

```powershell
cargo run --release -- --gpu-selfcheck
```

The command:

1. Creates a headless wgpu renderer at 1024x768.
2. Renders a deterministic test frame containing the `VANTA` wordmark, real
   bundled Space Grotesk and JetBrains Mono strings, URL/error text, and color
   swatches.
3. Copies the rendered texture to a readback buffer and removes row padding.
4. Paints the same display list with the CPU reference rasterizer.
5. Counts pixels that differ by more than 2 in any channel.
6. Writes the GPU-rendered frame to `docs/screenshots/window-gpu.png`.
7. Prints the adapter format, mismatch count, and `PASS` or `FAILED` and exits
   nonzero on any mismatch or GPU/readback failure.

Passing output has this shape (the adapter format depends on the machine):

```text
GPU self-check adapter format: <wgpu format>, frame: 1024x768
GPU self-check test strings: "VANTA", "The quick brown fox jumps over the lazy dog.", URL, TLS/DNS/trust-store lines
GPU self-check mismatch count (channel tolerance 2): 0
GPU self-check frame written: docs/screenshots/window-gpu.png
GPU self-check: PASS
```

This output has **not** been observed on real GPU hardware yet. Please save the
console output and `docs/screenshots/window-gpu.png` from the Windows run. If
the command prints `SKIPPED - no wgpu GPU adapter`, it did not render a frame
and did not write a PNG; report the adapter/display details instead of claiming
a pass.
