# ADR-0024: Built-in Bitmap Font and Honest Text Rendering

- **Status:** Accepted (Phase 5)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 4 layout measures text with the deterministic `SimpleFontMetrics`
quarter-em table (`FontMetrics` trait, `SimpleFontMetrics`). Phase 5 must
render text pixels consistent with that geometry without using a font stack
that is unavailable or unverified on the test machine. Real font parsing,
shaping, and rasterization (`swash`/`rustybuzz`/`fontdue`) were deferred in
Phase 0/4 with no approved dependency. Rendering fake boxes for every character
would claim glyph support that does not exist.

## Decision

- Render text with a first-party 5×7 bitmap table covering printable ASCII
  U+0020..=U+007E (95 glyphs, 7 rows of 5 cells each, authored in
  `font_data.rs`). No font file, system font, or third-party font crate is
  used.
- Character advances use the same quarter-em rule as
  `SimpleFontMetrics::char_quarter_em`: space and narrow punctuation
  `.,:;'!|ilI` = 1/4 em; digits and most lowercase = 1/2 em; uppercase, `@`,
  `m`, `w` = 3/4 em; other ASCII = 1/2 em; non-ASCII = 1 em. A unit test locks
  the two tables together.
- Glyphs are rasterized per character bitmap-scaled to ink height
  `round(0.75 × font-size)` and ink width `round(0.85 × advance)`, centered
  in the character's advance cell, positioned above the fragment baseline
  (`fragment.baseline`), horizontally advancing from the fragment's left
  edge. Glyph ink is hard-edged (no antialiasing) and uses the computed text
  color with normal alpha blending and clipping.
- Characters with no built-in glyph (all non-ASCII, and codes outside
  0x20..=0x7E) are **not drawn**. The rasterizer increments
  `PaintStats::missing_glyphs` and records up to 16 distinct characters in
  `missing_glyph_sample`. The GPU path draws no quad for them. This is an
  explicit known gap, not fake support.
- Bold and italic are not rendered differently yet; both use the regular
  bitmap. `font-family` is ignored. Text decoration, kerning, shaping, bidi,
  subpixel positioning, and font fallback do not exist.
- The GPU path packs each referenced ASCII glyph's 5×7 cells into the frame
  atlas and draws one textured quad per glyph with the same advance math and
  approximate ink box as the CPU path.

## Alternatives considered

- **Add a font parsing/rasterization crate now.** Deferred: no font
  dependency has an approved ADR; the brief allows a simpler honest
  rasterizer when shaping is out of reach, with gaps marked. A later ADR can
  adopt a font stack and replace `BuiltInFont`.
- **Load a system font.** Rejected: non-deterministic across machines, needs
  font file parsing, and Phase 4 metrics would not match layout without a new
  metrics table anyway.
- **Draw a replacement box for unsupported glyphs.** Rejected: the brief
  explicitly forbids fake boxes pretending to be text. Missing glyphs are
  counted and visible in diagnostics instead.
- **Scale a bitmap font proportionally to `SimpleFontMetrics` exactly per
  character cell.** Chosen as described: widths follow layout advances so
  text does not overlap adjacent fragments or clip its line box.

## Consequences

- ASCII text from real HTML fixtures paints real, legible glyph pixels that
  tests assert by band and color. Other scripts render nothing and are
  reported through `missing_glyphs`.
- Glyph shapes are a simple bitmap design, not typographic quality; large
  font sizes show blocky scaled pixels.
- Layout continues to use `SimpleFontMetrics`; if a real font stack is adopted
  later, both the measured advances and the rasterizer must switch together.

## Failure modes and mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Unsupported character | `BuiltInFont::glyph_rows` returns `None` | No pixels drawn; `missing_glyphs` counter + sample |
| Invalid font size | Non-finite or `<= 0` | Text run skipped, never panics |
| Glyph width larger than advance | Ink width = 0.85 × advance | Stays inside the fragment cell |
| Baseline drift | Shared baseline from layout fragments | Glyph top = baseline − round(0.75 × size) |
| Font tables diverge | Unit test comparing advances to the Phase 4 rule | Test fails before merge |

## References

- `crates/vanta-renderer/src/font.rs`, `font_data.rs`, `raster.rs`.
- `crates/vanta-layout/src/font.rs` (`SimpleFontMetrics`).
- `docs/specs/05-renderer.md`, ADR-0019.
