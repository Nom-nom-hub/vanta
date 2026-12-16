# Phase 10 — Images and fonts

Status: implemented for the documented scope on 2026-12-16. This is a
follow-on round after the nine roadmap phases. It does not claim full web
compatibility or pixel parity with another browser.

## Goals

- Load and decode images first-party: PNG (existing), baseline JPEG, GIF
  (first frame), WebP container validation with honest rejection, and SVG for
  `<img>` as a document.
- Lay out and paint `<img>` with `width`/`height` attributes, CSS sizing,
  intrinsic size, `alt` fallback, and basic `object-fit`; paint CSS
  `background-image` with `background-size`/`background-repeat` basics.
- Load web fonts from `@font-face` and `<link rel="preload" as="font">`,
  decode TTF/OTF/WOFF, shape/rasterize Latin glyphs, and fall back to the
  built-in bitmap font when a face fails.
- Fetch CSS `@import` and `<link rel="stylesheet">` in cascade order, and send
  image/font fetches through the existing loader, cache, CORS, mixed-content,
  and CSP checks.
- Re-run `vanta-headless` on the same seven real sites, save PNGs and
  summaries under `docs/compat/phase10/`, and record before/after numbers.

## Image decoders (`vanta-renderer`)

`decode_image(bytes, limits)` sniffs the format and dispatches:

| Format | Implementation | Supported | Explicit gaps |
| --- | --- | --- | --- |
| PNG | existing `png.rs` | Baseline/color types already supported in Phase 5 | Interlacing/16-bit remain rejected |
| JPEG | `jpeg.rs` | Baseline SOF0/SOF1, Huffman, DQT/DHT/DRI restart, grayscale/YCbCr, 4:4:4/4:2:2/4:2:0, IDCT | Progressive, arithmetic, non-interleaved multi-scan rejected |
| GIF | `gif.rs` | GIF87a/89a first frame, LZW, transparency, interlace | Animation frames after first ignored |
| WebP | `webp.rs` | RIFF/WEBP container, chunk bounds, VP8X/VP8/VP8L header dimensions | VP8/VP8L pixel decoding is **not implemented**; valid containers return `ImageError::Unsupported` |
| SVG | `svg.rs` | `width`/`height`/`viewBox`, `<g>` transforms, rect/circle/ellipse/line/polygon/polyline/path M/L/H/V/C/Q/Z, hex/named/rgb fills, opacity, basic stroke | No `<text>`, gradients, CSS, filters, external resources; DTD/entities rejected |

All decoders are safe Rust (`#![forbid(unsafe_code)]`), bounded by
`ImageLimits` (`max_width`, `max_height`, `max_pixels`, `max_encoded_bytes`),
and return typed `ImageError` values instead of panicking on malformed input.
Fuzz targets exist for JPEG, GIF, SVG, WebP, and the font parser.

## Image layout and paint

- `LayoutBox` has `alt: Option<String>` populated from `<img alt>`.
- `<img>` is treated as an inline-block replaced element when its computed
  display is inline. HTML `width`/`height` attributes are converted to CSS
  pixel lengths when the corresponding computed property is `auto`.
- `layout_document_with_media` accepts intrinsic image sizes keyed by DOM
  node. Auto width uses the intrinsic width; auto height preserves the
  intrinsic aspect ratio from the used content width.
- `ImageTable::insert_sized` records intrinsic dimensions for `<img>`;
  `insert_background` records CSS background images.
- Display-list generation computes `object-fit` (`fill`, `contain`, `cover`,
  `none`, `scale-down`) destination rectangles, clips `cover` overflow, tiles
  or repeats backgrounds according to `background-size`/`background-repeat`
  basics, and emits a text run with `alt` when an image is missing and `alt`
  is non-empty. Otherwise it keeps the visible placeholder diagnostic.
- The existing CPU rasterizer draws decoded images and backgrounds into the
  headless PNG output. No image is hardcoded.

## Web fonts (`vanta-font`)

New first-party crate `vanta-font` (safe Rust, no third-party dependencies;
uses `vanta_network::zlib_decompress` for WOFF table decompression):

- SFNT TTF/OTF parsing: `head`, `hhea`, `maxp`, `hmtx`, `cmap` format 4,
  `loca`, `glyf` simple/composite glyphs, `kern`, and CFF Type 2 outlines for
  common operators.
- WOFF 1.0 with compressed or uncompressed tables.
- Glyph rasterization with coverage bitmaps and advance/kerning metrics.
- `FontStore` in `vanta-renderer` selects the closest loaded face by family,
  weight, and italic style; `PageFontMetrics` feeds real advances and line
  height into layout; the CPU rasterizer draws web-font glyphs and falls back
  to the built-in 5×7 bitmap font when no face matches or a face fails to
  parse.
- **Bundled defaults (Phase 11):** `vanta-font::bundled` embeds OFL Space
  Grotesk (Regular/Medium/Bold) and JetBrains Mono (Regular/Medium) from
  `assets/fonts/` with `include_bytes!` and per-face `OnceLock` caches. The
  licence files are committed beside the faces. `FontStore::with_bundled_defaults()`
  installs them as default page/UI faces; `BrowserSession` and `PageView` use
  it, and the user-agent sheet sets Space Grotesk for `html` and JetBrains
  Mono for monospace elements. Author web fonts win by family name; a bare
  `FontStore::new()` and unmatched glyphs still fall back to the bitmap font.
  No font file is read from disk at runtime.
- **Gaps:** WOFF2 and CFF2 are rejected honestly; there is no complex
  shaping (Arabic/Indic/ligatures/bidi), no variable fonts, and Latin coverage
  depends on the loaded face's `cmap`/outlines. `@font-face` inside inline
  `<style>` is parsed by the style engine but not fetched by the loader; only
  external stylesheets are expanded for font/image/import dependencies.
  Complex shaping and full fallback chains remain absent; bundled default
  fonts cover Latin and the chrome glyph set only.

## Loading, ordering, and security

- `SubresourceKind` adds `Image` and `Font`; `FetchedResource` carries raw
  bytes for binary assets; `LoadedPage` exposes `images`, `fonts`, and
  `preloaded_fonts`.
- `plan_resources_with_policy` plans `<img src>`, inline `style`
  `background-image`, and `<link rel="preload" as="font">`.
- `plan_css_dependencies` scans fetched external stylesheets once for
  `@import`, `@font-face` sources (skipping WOFF2/CFF2 format hints), and CSS
  `background-image` URLs. New fetches are appended and fetched in a second
  worker round; `assemble_page` flattens imported stylesheets before their
  parent in cascade order.
- Every image/font fetch goes through the existing loader path: cache and
  cookies in `vanta-network`, CORS checks (fonts use CORS anonymous mode),
  mixed-content blocking, CSP `img-src`/`font-src`, and `max_subresources`.
- Decode failures are recorded as `PageError::Asset` and logged to the page
  console; the page still renders with placeholders/fallback text.

## Verification

- Unit tests in `vanta-renderer` (JPEG/GIF/SVG/WebP), `vanta-font` (TTF/OTF/
  WOFF/rasterizer/limits), and `vanta-style` (`@import`, `@font-face`,
  `object-fit`, background properties).
- Integration tests in `tests/assets_phase10.rs` cover all decoders, loader
  import/font/image fetching, layout/paint, alt/object-fit/background, WOFF
  fallback, CSP, mixed content, and CORS.
- Fuzz targets and short runs are recorded in `docs/FUZZING.md`.
- Benchmarks in `benches/phase10.rs`; numbers in `docs/PERFORMANCE.md`.
- Real-site run and PNGs in `docs/compat/phase10/`; comparison in
  `docs/COMPATIBILITY_PHASE10.md`.
- Phase 11 default-font/chrome tests are in `tests/chrome_phase11.rs` and the
  new bundled-face tests in `vanta-font`/`vanta-renderer`; full-window
  screenshots are in `docs/screenshots/` and documented in
  `docs/CHROME_DESIGN.md`.
