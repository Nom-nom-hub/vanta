# Visual fidelity (Phase 15)

This report covers the eight headless screenshots in `docs/screenshots/`,
rendered with the release `vanta-headless` binary at 1024x768, scale 1.
Every PNG was opened and inspected after the Phase 15 changes.

## General fixes behind the screenshots

- **CSS grid and sticky:** `display: grid` now lays out tracks (`px`, `%`,
  `auto`, `fr`, `repeat()`, `minmax()`, `auto-fill`/`auto-fit`), explicit and
  implicit tracks, spans, gaps, row/column auto-flow, `grid-template-areas`,
  `grid-column`/`grid-row`, and alignment. Auto tracks use min-content base
  sizes and max-content growth limits before stretching, which stops text
  inside narrow grid cells from overflowing into neighboring columns.
  `position: sticky` applies its inset offset in normal flow; it does not yet
  clamp to scroll edges. The `UnsupportedDisplayGrid` and
  `UnsupportedPositionSticky` diagnostics are gone.
- **In-house lossy WebP:** a first-party RIFF/`WEBP` container parser and
  lossy VP8 key-frame decoder (including `VP8X` extended files with
  uncompressed `ALPH` alpha planes and fancy chroma upsampling) now decodes
  BBC's `.webp` photos. VP8L lossless images and VP8L-compressed alpha planes
  still return a typed `Unsupported` error.
- **JavaScript for modern bundles:** `async`/`await` with promises and the
  event loop, generators (`yield`, `yield*`, `next`/`return`/`throw`,
  `for...of`), `Map`/`Set` with iteration, `Date` basics, `Array.from`,
  `flat`/`flatMap`/`findIndex`/`at`, `Object.assign`/`entries`/`values`/
  `fromEntries`, `padStart`/`padEnd`/`includes`/`startsWith`/`endsWith`/
  `repeat`, tagged templates, class fields/static blocks, async generators
  and `for await`, `&&=`/`||=`/`??=`, regex empty-class fixes, and lone
  surrogate replacement. The parser default nesting depth was lowered to 128
  to stay clear of debug stack overflow on deeply nested generated bundles.
- **DOM and interaction:** `insertBefore`, `replaceChild`, `remove`,
  `cloneNode`, `scrollIntoView` (safe no-op hook), `Node.contains`,
  `matches`, `closest`, checkbox/radio default toggling with `change` events,
  form GET navigation with query encoding (unless `submit` is canceled),
  `MouseEvent`/`KeyboardEvent` constructors with button/modifier fields, and
  basic `document.write`/`writeln` (appends to `body` after parsing).

## Screenshot by screenshot

### `docs/screenshots/webfont-rust-lang.png` — https://www.rust-lang.org/

- Header navigation, language select, gear logo, hero, button, version and
  "Why Rust?" section render without overlap or clipping.
- `scripts_executed: 4`, `images_loaded: 13`, `fonts_loaded: 45`,
  `layout_diagnostics: 0`, `page_errors: 0`.
- **Still wrong:** nothing visible in the 1024x768 viewport; content below the
  fold was not reviewed.

### `docs/screenshots/plain-gnu.png` — GNU software page

- Fundraiser banner, maroon navigation, heading, rule, floating summary box
  and wrapped intro text render correctly.
- `images_loaded: 6`, `layout_diagnostics: 0`, `page_errors: 0`.
- **Network note:** `www.gnu.org` timed out from the sandbox, so this PNG was
  rendered by `vanta-headless` from a local mirror of the same page and assets
  (`http://127.0.0.1:8765/gnu.html`); the address bar shows the local URL and
  "NOT SECURE". Page content, CSS and images are the GNU page snapshot.

### `docs/screenshots/plain-example.png` — https://example.com/

- Paragraph sits at the `25vh` top padding and stays centred with
  `max-width: 26em`; no stretched images, overlap or clipping.
- `scripts_executed: 1` of 1 script, `images_loaded: 0`,
  `layout_diagnostics: 0`, `page_errors: 0`.

### `docs/screenshots/plain-hacker-news.png` — https://news.ycombinator.com/

- Orange header bar, beige background, HN logo, vote arrows, story rows and
  subtext lines render; `submit` and `login` sit at opposite ends.
- `scripts_executed: 1`, `images_loaded: 3`, `layout_diagnostics: 0`,
  `page_errors: 0`.
- **Still wrong:** table layout remains approximate (no full CSS table
  algorithm, column spanning, or `cellpadding`/`cellspacing`). `scrollIntoView`
  exists as a no-op and voting was not clicked through in this screenshot run.

### `docs/screenshots/plain-wikipedia-web-browser.png` — https://en.wikipedia.org/wiki/Web_browser

- Article title, site navigation, body paragraphs, infobox text and the lead
  image render in the right order without raw CSS or overlapping blocks.
- `images_loaded: 23`, `scripts_executed: 4` of 5 scripts, `page_errors: 0`,
  `layout_diagnostics: 2` (both `UnsupportedBlockInsideInline`; the two
  previous `UnsupportedPositionSticky` diagnostics are gone).
- **Still wrong:** sticky headers only apply their inset in normal flow (no
  scroll clamping); a few icons and style blocks are missing; the two layout
  diagnostics are visible only as minor positioning differences.

### `docs/screenshots/plain-bbc-news.png` — https://www.bbc.com/news

Before (Phase 14) -> after (Phase 15):

| Metric | Phase 14 | Phase 15 |
| --- | ---: | ---: |
| `scripts_total` | 58 | 58 |
| `scripts_executed` | 10 | 51 |
| `page_errors` | 66 | 4 |
| `images_loaded` | 1 | 20 |
| `layout_diagnostics` | 219 | 55 |

- The top-story grid now lays out as columns: the lead headline wraps inside
  its narrow left column, the middle column shows the real lead photo decoded
  from WebP, and the right column shows a second real photo. The raw
  CSS/markup, dark overlay and overlapping text from Phase 14 are gone.
- `page_errors: 4`: one `ReferenceError: Function is not defined` from
  `03~yq9q893hmn.js` and three `ReferenceError: WeakMap is not defined` from
  tinypass and turbopack chunks. All 55 layout diagnostics are
  `UnsupportedBlockInsideInline`. Seven scripts did not execute: three have
  unsupported types (`application/ld+json`, module, `application/json`) and
  four threw the errors above.
- **Still wrong:** there is still a large blank vertical band in the header
  area above the stories (spacing/positioning from CSS not fully modeled),
  the right-hand card is clipped at the viewport edge, the bottom of the lead
  headline is clipped by the status bar, and BBC is not pixel-faithful to a
  mainstream browser. This is an honest first-paint improvement, not full BBC
  fidelity.

### `docs/screenshots/error-page.png` — http://127.0.0.1:1/

- Centred error content, Retry button and F5 hint; no images, no visible
  defects.

### `docs/screenshots/loading-state.png` — local slow HTTP server

- Focused address bar with orange ring, orange progress bar, "Loading..."
  status and New Tab page; no images, no visible defects.

## Proof and checks

- `tests/grid_phase15.rs` (6 tests): `fr` columns/gaps, `repeat`/`minmax`/
  `auto` tracks, rows/spans/auto-placement/grid areas/column flow,
  `auto-fill`/`auto-fit`/alignment, sticky inset without the diagnostic, and
  negative grid lines/`fr` rows.
- `crates/vanta-js/tests/js_phase15.rs` (7 tests): modern bundle syntax,
  `async`/`await` with promises and timers, generators, `Map`/`Set` iteration,
  `Date`, array/object/string/symbol-iterator helpers, class fields/static
  blocks, and `Promise.all`/`race`/`allSettled`.
- `crates/vanta-js/tests/dom_phase15.rs` (3 tests): mutation/clone/query/
  `contains`/`matches`/`closest`/`scrollIntoView`, checkbox/radio toggling,
  and `MouseEvent`/`KeyboardEvent`/`document.write`.
- `tests/browser_phase15.rs` (3 tests): form GET navigation and
  `preventDefault`, checkbox click default plus host event fields, and
  keyboard event fields plus Enter submit.
- `crates/vanta-renderer/src/webp.rs` unit tests cover lossy VP8 gradient and
  checker reference pixels, extended `VP8X` + uncompressed `ALPH`, malformed
  container/truncation rejection, VP8L `Unsupported`, and limits. The full
  `cargo test -p vanta-renderer` run passed 40 tests.
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`: clean after Phase 15
  changes.
- `cargo test --workspace`: all test binaries passed (see final verification
  in the Phase 15 report).

## Remaining general gaps

Full CSS grid conformance (subgrid, dense packing nuances, `min-content`/
`max-content`/`fit-content()` keywords, percentage track edge cases), sticky
scroll clamping, WebP VP8L/animation/compressed alpha, JPEG/GIF/SVG gaps,
full CSS table layout, modern JavaScript still absent from the subset
(`WeakMap`/`WeakSet`, `Proxy`/`Reflect`, `Intl`, typed arrays, BigInt,
`Function`/`eval`, ES modules, full live collections), full DOM/event
default actions, and the limits listed in `docs/KNOWN_GAPS.md` and
`docs/specs/06-javascript.md`.
