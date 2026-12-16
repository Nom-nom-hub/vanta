# ADR-0025: In-house PNG Decoder and DEFLATE Decompressor

- **Status:** Accepted (Phase 5)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 5 requires decoding one real image format. The dependency policy allows
general-purpose decoder crates with review, or an in-house decoder. PNG needs
zlib/DEFLATE decompression, which is the main complexity. Decoders handle
untrusted bytes, so limits, checksum validation, and explicit failure matter
more than format breadth.

## Decision

- Write a minimal PNG decoder in-house (`png.rs`) and a bounded zlib/DEFLATE
  decompressor in-house (`inflate.rs`), both without third-party crates and
  without `unsafe`. No pixel data, decompression, or format library is used.
- **Supported PNG subset:**
  - 8-bit grayscale (color type 0), 8-bit RGB (2), indexed 1/2/4/8-bit (3
    with `PLTE` and optional `tRNS`), 8-bit grayscale+alpha (4), 8-bit RGBA
    (6);
  - non-interlaced only (interlace method 0);
  - compression method 0, filter method 0, scanline filters 0–4 (None, Sub,
    Up, Average, Paeth);
  - `tRNS` for indexed (alpha table), grayscale (transparent gray value), and
    RGB (transparent color);
  - ancillary chunks skipped; unknown critical chunks rejected; `IDAT`
    concatenation; `IEND` required with no trailing bytes.
- **Explicitly unsupported (returns `ImageError::Unsupported`, never wrong
  pixels):** 16-bit depths, Adam7 interlacing, other color-type/bit-depth
  combinations, compressed/filter methods other than 0.
- **Integrity and limits:**
  - every chunk CRC-32 and the zlib Adler-32 checksum are verified;
  - `ImageLimits` defaults: max width 8192, max height 8192, max pixels
    16,000,000, max encoded bytes 64 MiB;
  - dimensions, pixel count, and expected decompressed scanline size are
    checked against limits before allocating the pixel buffer;
  - inflate output is capped at the exact expected scanline size; stored-block
    `LEN/NLEN`, Huffman table validity, back-reference distances (1..=32768
    and not beyond produced output), dynamic code lengths, and trailing data
    are validated;
  - truncated input, bad signature, bad chunk framing, bad CRC/zlib header,
    invalid palette, invalid filter, size mismatch, and inflate errors return
    typed `ImageError` variants with `Display` text.
- Decoded output is non-premultiplied RGBA8 in `Image { width, height, pixels
  }`; `ImageStore` owns decoded images and hands out `ImageId` handles.
  Display lists reference `ImageId`; absent resources get a visible
  placeholder and a diagnostic.
- PNG fixtures under `tests/fixtures/` (`png_rgba_4x4.png`,
  `png_indexed_4x2.png`, `png_gray_2x2.png`, `png_rgb_2x2.png`) were generated
  locally with Python's standard `zlib` only to exercise filters, palette
  bit depths, and `tRNS`; tests also build malformed/unsupported streams.

## Alternatives considered

- **`png` crate (or `image` umbrella).** Feasible and reviewed under the
  policy, but adds a dependency (with a `flate2`/`miniz_oxide` tree) for a
  format subset that is manageable in-house. The owner brief explicitly allows
  a first-party minimal decoder for one real format. An in-house inflate is
  small enough to audit and keeps the core renderer path dependency-free;
  `wgpu`/`winit` remain the only third-party crates.
- **`miniz_oxide` + in-house PNG parsing.** Rejected for now: adds a dependency
  for the one algorithm that is already bounded and tested here. Re-evaluate
  if broader image format support (JPEG/WebP) is added, where a reviewed codec
  crate is more appropriate.
- **System image libraries (libpng/zlib).** Rejected: C FFI/unsafe, system
  CVE and portability burden.
- **JPEG first.** Rejected for Phase 5: PNG is lossless, easier to verify
  byte-exactly, and matches the display-list/alpha needs.

## Consequences

- JPEG, GIF, WebP, 16-bit PNGs, interlaced PNGs, and animated images remain
  unsupported and are documented gaps. No external image loading/fetching
  exists; callers decode bytes and register images explicitly.
- In-house inflate is not fuzzed yet; tests cover stored/fixed/dynamic Huffman
  paths indirectly via fixture PNGs plus malformed streams. Fuzzing belongs to
  Phase 9 hardening.
- No antialiasing/color management on decode; pixels are RGBA8.

## Failure modes and mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Decompression bomb | Expected scanline size computed from limited dimensions; output capped | `PixelLimitExceeded` / `OutputTooLarge` before large allocation |
| Corrupt chunk | CRC-32 check | `ChunkError` |
| Corrupt zlib stream | Header, Huffman, distance, Adler checks | `Inflate(...)` error |
| Bad palette index | Palette bounds check | `InvalidPalette` |
| Unknown critical chunk | Chunk type check | `UnknownCriticalChunk` |
| Trailing/truncated data | IEND/offset checks | `Truncated` / `ChunkError` |
| Unsupported feature | IHDR validation | `Unsupported` (never misdecoded) |

## References

- `crates/vanta-renderer/src/png.rs`, `inflate.rs`, `image.rs`.
- PNG Specification (ISO/IEC 15948), RFC 1950 (zlib), RFC 1951 (DEFLATE).
- `docs/specs/05-renderer.md`, `docs/KNOWN_GAPS.md`.
