# Visual fidelity (Phase 17)

This report covers the eight headless screenshots in `docs/screenshots/`,
rendered with the release `vanta-headless` binary at 1024x768, scale 1.
Every PNG was opened and inspected after the Phase 17 changes except
`plain-gnu.png`, whose host timed out (noted below). `error-page.png` and
`loading-state.png` are unchanged from Phase 16 and were opened again.

## General fixes behind the screenshots

- **Sticky header gap:** `position: sticky` previously added its inset like
  `position: relative` at scroll 0. BBC's nav with `top: 80px` moved 80px down
  and left a blank band under the header. Sticky now applies its inset only
  when the box crosses the scrollport inset and clamps to its containing block.
  Sticky offsets for nested scroll containers are passed through layout
  options; the page shell does not yet feed its root `scroll_y` into layout.
- **Inline boxes around blocks:** an inline box containing block/grid children
  was converted to a shrink-to-fit inline-block (or emitted
  `UnsupportedBlockInsideInline`). Inline boxes are now split into before/after
  inline fragments around the hoisted block, which stays in normal block flow.
  All 55 BBC `UnsupportedBlockInsideInline` diagnostics and both Wikipedia
  diagnostics are gone; the legacy enum remains for API compatibility but is
  no longer emitted.
- **Grid rows:** auto-height `minmax(0, 1fr)` rows now size to content instead
  of collapsing to 0. On BBC the first story section grew from 444px to 856px,
  so the right-side cards no longer overflow or overlap the next section. All
  BBC card layout boxes now end at or before the 1024px viewport (previously a
  card extended to x=1260). Grid also adds `min-content`, `max-content`,
  `fit-content(<length-percentage>)`, intrinsic `minmax()` combinations, and
  `dense` packing.
- **In-house WebP lossless:** VP8L lossless images (transforms, LZ77, color
  cache, meta-Huffman groups) and VP8L-compressed alpha planes decode to RGBA8
  with bounds-checked streams. Animated WebP remains unsupported.
- **JavaScript for modern bundles:** adds `WeakMap`/`WeakSet`, the global
  `Function` constructor through the existing parser in global scope, basic
  `Proxy`/`Reflect`, `ArrayBuffer`/`DataView` and `Uint8Array`/`Int32Array`/
  `Float64Array`, and BigInt basics (signed 128-bit). BBC's `Function` and
  `WeakMap` page errors are gone.
- **DOM and forms:** live wrappers for `getElementsByClassName`,
  `getElementsByTagName`, `children`, and `childNodes`;
  `createDocumentFragment`; `append`/`prepend`/`before`/`after`/`replaceWith`;
  `FormData` basics; form POST with
  `application/x-www-form-urlencoded`; and real vertical `scrollIntoView`
  scrolling of the nearest scrollable ancestor. `classList.toggle`/`replace`
  behavior is covered by tests (the underlying Phase 2 class list already
  implemented both).

## Screenshot by screenshot

### `docs/screenshots/webfont-rust-lang.png` — https://www.rust-lang.org/

- Header navigation, language select, gear logo, hero, button, version and
  "Why Rust?" section render without overlap or clipping.
- `scripts_executed: 4`, `images_loaded: 13`, `fonts_loaded: 45`,
  `layout_diagnostics: 0`, `page_errors: 0` (unchanged).
- **Still wrong:** nothing visible in the 1024x768 viewport; content below the
  fold was not reviewed.

### `docs/screenshots/plain-gnu.png` — GNU software page

- **Not refreshed in Phase 17:** `www.gnu.org` timed out again from the
  sandbox (IPv4 and HTTPS, including curl), so the existing Phase 15 PNG was
  retained and opened for this report. It was previously rendered by
  `vanta-headless` from a local mirror of the same page and assets
  (`http://127.0.0.1:8765/gnu.html`); the address bar shows the local URL and
  "NOT SECURE".
- Previous recorded numbers: `images_loaded: 6`, `scripts_executed: 0`,
  `layout_diagnostics: 0`, `page_errors: 0`.
- **Still wrong:** no updated Phase 17 measurement exists for this page because
  the host is unreachable here.

### `docs/screenshots/plain-example.png` — https://example.com/

- Paragraph sits at the `25vh` top padding and stays centred with
  `max-width: 26em`; no stretched images, overlap or clipping.
- `scripts_executed: 1` of 1 script, `images_loaded: 0`,
  `layout_diagnostics: 0`, `page_errors: 0`.
- **Still wrong:** example.com currently serves a short notice without a
  heading; the screenshot matches the served HTML.

### `docs/screenshots/plain-hacker-news.png` — https://news.ycombinator.com/

- Orange header bar, beige background, HN logo, vote arrows, story rows and
  subtext lines render; `submit` and `login` sit at opposite ends.
- `scripts_executed: 1`, `images_loaded: 3`, `layout_diagnostics: 0`,
  `page_errors: 0`.
- **Still wrong:** table layout remains approximate (no full CSS table
  algorithm, column spanning, or `cellpadding`/`cellspacing`). Voting was not
  clicked through in this screenshot run.

### `docs/screenshots/plain-wikipedia-web-browser.png` — https://en.wikipedia.org/wiki/Web_browser

- Article title, site navigation, body paragraphs, infobox text and the lead
  image render in the right order without raw CSS or overlapping blocks.
- `images_loaded: 23`, `scripts_executed: 4` of 5 scripts, `page_errors: 0`,
  `layout_diagnostics: 0` (down from 2 `UnsupportedBlockInsideInline` in
  Phase 15).
- **Still wrong:** a few icons and style blocks are missing; `type="module"`
  and `application/ld+json` scripts are skipped; root-document sticky headers
  still need a page-shell scroll hook.

### `docs/screenshots/plain-bbc-news.png` — https://www.bbc.com/news

| Metric | Phase 14 | Phase 15 | Phase 17 |
| --- | ---: | ---: | ---: |
| `scripts_total` | 58 | 58 | 58 |
| `scripts_executed` | 10 | 51 | 55 |
| `page_errors` | 66 | 4 | 0 |
| `images_loaded` | 1 | 20 | 21 |
| `layout_diagnostics` | 219 | 55 | 0 |

- The 80px sticky offset gap between "Watch Live" and the main nav is gone.
  Inline splitting and content-sized `minmax(0, 1fr)` rows keep the lead
  headline, middle lead photo, and right-hand card inside the viewport without
  the old horizontal overflow or section overlap. The three-column story grid
  and real WebP photos render.
- `page_errors: 0`: the previous `Function` and three `WeakMap` errors are
  gone. The 55 `UnsupportedBlockInsideInline` diagnostics are gone. Three
  scripts are still skipped only because their types are not executed
  (`application/ld+json`, `module`, `application/json`).
- **Still wrong:** a 278px `#f6f6f6` ad-slot container
  (`data-component="ad-slot"`, `height: 278px` in BBC's CSS) remains an empty
  band between the sub-navigation and the top story because ads/iframes are not
  loaded. That height comes from the page's own CSS, not a collapsed sticky or
  grid rule. The right-hand card reaches the viewport right edge, the lead
  headline continues below the 768px fold, and BBC is not pixel-faithful to a
  mainstream browser. This is honest progress, not full BBC fidelity.

### `docs/screenshots/error-page.png` — http://127.0.0.1:1/

- Centred error content, Retry button and F5 hint; shows the real
  `connection to '127.0.0.1:1' failed: Connection refused (os error 111)`.
  Unchanged from Phase 16.

### `docs/screenshots/loading-state.png` — local slow HTTP server

- Focused address bar with orange ring, orange progress bar, "Loading..."
  status and New Tab page; unchanged from Phase 16.

## Proof and checks

- `tests/grid_phase17.rs` (8 tests): `min-content`/`max-content`/
  `fit-content()`, intrinsic `minmax()`, dense row packing, sticky clamping in
  nested scroll containers, and auto-height `minmax(..., 1fr)` rows.
- `tests/layout_phase17.rs` (3 tests): synthetic header sticky gap, inline
  box splitting around block children (including nested/mixed content), and
  card/grid width containment regression.
- `crates/vanta-js/tests/js_phase17.rs` (7 tests): `WeakMap`/`WeakSet`,
  `Function` constructor, `Proxy`/`Reflect`, `ArrayBuffer`/`DataView`/typed
  arrays, and BigInt.
- `crates/vanta-js/tests/dom_phase17.rs` (5 tests) and
  `tests/browser_phase17.rs` (2 tests): live collections, `DocumentFragment`,
  `append`/`prepend`/`before`/`after`/`replaceWith`, `classList.toggle`/
  `replace`, `FormData`, form POST, and real `scrollIntoView` scrolling.
- `crates/vanta-renderer/src/webp.rs` and `webp/vp8l.rs` tests cover VP8L
  lossless RGB/RGBA fixtures with exact pixels, compressed alpha, transforms,
  LZ77, color cache, meta-Huffman groups, and malformed/bounds cases.
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`: clean after Phase 17
  changes.
- `cargo test --workspace`: all test binaries passed (see the Phase 17 section
  in `docs/TESTING.md`).

## Remaining general gaps

Subgrid and full CSS Grid conformance, root-document sticky scrolling in the
page shell, CSS tables, `calc()`/`min()`/`max()`/`clamp()`, CSS custom
properties, animated WebP, WOFF2/CFF2, complex shaping, JavaScript `Intl`,
`eval`, ES modules, GC-backed WeakMap/WeakSet semantics, full typed-array
prototype methods, and the limits listed in `docs/KNOWN_GAPS.md` and
`docs/specs/06-javascript.md`.
