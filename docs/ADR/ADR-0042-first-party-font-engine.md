# ADR-0042: First-party font engine (TTF/OTF/WOFF) with built-in fallback

Status: accepted (Phase 10, 2026-12-16).

## Context

Phase 5 used a built-in 5×7 bitmap font and `SimpleFontMetrics`. Phase 10
needs real web fonts loaded over the network from `@font-face` and preload
links, decoded and rasterized for real text, with a fallback when a font
fails. The project forbids font crates that replace the subsystem and requires
honest scope limits.

## Decision

- Add a first-party `vanta-font` crate (safe Rust, no third-party
  dependencies; uses `vanta_network::zlib_decompress` for WOFF tables).
- Support SFNT TTF/OTF (`glyf` simple/composite, CFF Type 2 common operators),
  WOFF 1.0 compressed/uncompressed, `cmap` format 4, horizontal metrics, and
  `kern`; rasterize glyphs into coverage bitmaps.
- Add `FontStore` in `vanta-renderer` for face selection by family/weight/
  italic, a `PageFontMetrics` bridge in `vanta-browser` for layout, and a
  web-font path in the CPU rasterizer. Missing faces or glyphs fall back to
  the built-in bitmap font/advances.
- Reject WOFF2 and CFF2 with typed errors; skip WOFF2/CFF2 `@font-face`
  sources during planning and record `PageError::Asset` when a face has no
  supported source.
- Load fonts through the existing loader/security pipeline with CORS
  anonymous mode and CSP `font-src`.

## Consequences

- No font crate dependency is added.
- Latin text with supported outlines renders from real font bytes; complex
  shaping (Arabic/Indic/ligatures/bidi), variable fonts, WOFF2, CFF2, and
  inline-`<style>` `@font-face` fetching remain explicit gaps.
- Font parsing is bounded by `FontLimits` and covered by unit tests plus a
  short fuzz run; this is not a claim of full OpenType conformance.
