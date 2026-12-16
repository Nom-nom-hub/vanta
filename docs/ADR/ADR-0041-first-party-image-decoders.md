# ADR-0041: First-party image decoders and honest WebP rejection

Status: accepted (Phase 10, 2026-12-16).

## Context

Phase 5 shipped an in-house PNG decoder. Phase 10 needs JPEG, GIF, WebP if
honest, and SVG for `<img>`. The project rules forbid image crates that replace
the subsystem, require bounded/panic-free parsing of untrusted input, and
require honest reporting when a format is not decoded.

## Decision

- Implement baseline JPEG (`jpeg.rs`), GIF first-frame (`gif.rs`), and a
  bounded SVG `<img>` rasterizer (`svg.rs`) in `vanta-renderer`, all safe Rust
  and all returning typed `ImageError` values.
- Implement WebP container validation (`webp.rs`) for RIFF/WEBP, chunk bounds,
  VP8X/VP8/VP8L header dimensions, and limits. Valid containers return
  `ImageError::Unsupported("WebP decoding is not implemented (container
  validated)")`; no pixels are fabricated.
- Dispatch through `decode_image`/`sniff_image_format` with shared
  `ImageLimits`.
- Add fuzz targets for each decoder and keep the existing PNG target.

## Consequences

- No image codec dependency is added; the workspace remains free of image
  crates.
- JPEG progressive/arithmetic, animated GIF frames, WebP pixels, and SVG text/
  gradients/CSS/filters are explicit gaps. Callers see typed errors or
  placeholders instead of silent corruption.
- Decoders are bounded by dimensions, pixel count, and encoded input size;
  malformed inputs are covered by unit tests and short fuzz runs, not a proof
  of safety.
