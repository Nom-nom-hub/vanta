# Phase 10 real-site compatibility report

Date: 2026-12-16. Environment: Linux build VM (AMD Ryzen 7 3800X, 2 logical
CPUs), Rust 1.100.1, no display server and no GPU adapter. Tested build:
Phase 10 working tree on top of accepted Phase 9 `851f9893`, release
`vanta-headless` (`cargo build --release --bin vanta-headless`).

This report records only what the headless tool observed on the same seven
public pages as Phase 9. It is **not** a conformance score and not a claim
about the web as a whole.

## Commands and artifacts

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release --bin vanta-headless
./target/release/vanta-headless --out-dir docs/compat/phase10 --name <name> \
  --timeout 45 <url>
```

PNGs and text summaries are saved under `docs/compat/phase10/` in the
repository. Every PNG is 1024×768 RGBA8 and 3,146,804 bytes (the first-party
encoder still uses stored DEFLATE blocks). The PNGs were visually inspected
for rust-lang, wikipedia-rust, gnu-free-sw, and bbc-news; the remaining PNGs
were not visually inspected. No pixel-for-pixel comparison with another
browser was made.

## Before and after

Before numbers are from `docs/COMPATIBILITY_PHASE9.md` (final Phase 9 run).
After numbers are from this Phase 10 run. Times are one-run wall-clock
observations, not medians; Phase 9's report describes a debug build while
`docs/PERFORMANCE.md` describes a release build, so timing deltas include
build-profile and network variance and are not a controlled benchmark.

| Site | Phase 9 ms | Phase 10 ms | DOM nodes (9 → 10) | Page errors (9 → 10) | Images loaded | Fonts loaded |
| --- | ---: | ---: | --- | --- | ---: | ---: |
| example.com | 675.132 | 74.435 | 16 → 16 | 1 → 1 | 0 | 0 |
| Wikipedia Rust article | 9,560.717 | 882.169 | 19,459 → 19,459 | 2 → 2 | 26 | 0 |
| rust-lang.org | 733.400 | 2,362.484 | 639 → 639 | 3 → 3 | 9 | 45 |
| MDN home | 592.365 | 153.448 | 1,987 → 1,987 | 1 → 14 | 1 | 0 |
| Hacker News | 1,182.593 | 3,825.635 | 1,201 → 1,207 | 1 → 1 | 2 | 0 |
| BBC News | 3,785.669 | 2,825.957 | 1,729 → 1,729 | 48 → 71 | 1 | 0 |
| GNU free-sw | 662.673 | 275.433 | 1,417 → 1,417 | 0 → 0 | 5 | 0 |

All seven documents loaded over HTTPS with normal certificate/hostname
verification and returned HTTP 200. All seven wrote PNGs.

## What improved

- **Images now load and paint.** Wikipedia loaded 26 images (including the
  article photo, which exposed and fixed a real baseline-JPEG Huffman decoding
  bug), rust-lang loaded 9, GNU loaded 5, Hacker News loaded 2, MDN loaded 1,
  BBC loaded 1. The rust-lang, Wikipedia, and GNU PNGs visibly contain decoded
  images where Phase 9 drew placeholders.
- **Web fonts now load and paint.** rust-lang loaded 45 faces from its
  external stylesheets and its PNG shows web-font text instead of only the
  built-in bitmap font.
- **CSS `@import` and stylesheet ordering** are expanded and flattened before
  the parent sheet; MDN's 20 fetched stylesheets and the other sites' sheets
  now include imported sheets in cascade order.
- **Error counts stayed flat or dropped** on example, Wikipedia, rust-lang,
  Hacker News, and GNU. Wikipedia's error count returned to 2 after the JPEG
  fix.

## What did not improve or regressed in the counts

- **MDN errors 1 → 14:** the extra 13 errors are honest `@font-face` reports
  for WOFF2-only faces (Inter, JetBrains Mono, BarlowCondensed-SemiBold).
  WOFF2 is not decoded; the page falls back to the built-in font. MDN's CSP
  still blocks its inline script as in Phase 9.
- **BBC errors 48 → 71:** the extra 23 errors are 20 WebP image decode
  rejections (BBC serves `.jpg.webp`/`.png.webp` URLs; the container is
  validated but VP8/VP8L pixels are not decoded) plus 3 WOFF2-only font
  reports. The page still renders its static text; its script-driven layout
  remains broken as in Phase 9.
- **Hacker News DOM nodes 1,201 → 1,207 and time 1,182 → 3,825 ms:** the
  page content changed between runs and the single request took 2,840 ms
  (network variance). No new errors were introduced.
- **Timings are not a controlled comparison:** the Phase 9 report used a
  debug build; Phase 10 used release. The large Wikipedia/example/MDN/GNU
  drops are consistent with release optimization plus caching/network
  variance, not a claim of a specific speedup.

## Remaining gaps visible in this run

- WebP pixel decoding is not implemented; BBC's WebP images remain
  placeholders.
- WOFF2/CFF2 fonts are not decoded; MDN and BBC fall back to the built-in
  font for those faces.
- JavaScript coverage is still the Phase 6 subset; BBC's Next.js scripts and
  MDN's CSP-blocked inline script still fail/are blocked.
- Inline `<style>` `@font-face`/`@import` rules are not fetched by the loader;
  only external stylesheets are expanded.
- Layout still lacks grid/sticky and full CSS; diagnostics remain on MDN,
  Wikipedia, Hacker News, and BBC.
