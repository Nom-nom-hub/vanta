# Visual fidelity (Phase 14)

This report covers the eight headless screenshots in `docs/screenshots/`,
rendered with the release `vanta-headless` binary at 1024x768, scale 1.
Every PNG was opened and inspected after the Phase 14 changes.

## General fixes behind the screenshots

- **JavaScript syntax and built-ins:** spread/rest, array/object/parameter
  destructuring, optional chaining, nullish coalescing, template literals,
  classes (`constructor`, methods, statics, getters/setters, `extends`,
  `super`, `instanceof`), `for...in`, arrow parameters with destructuring and
  rest, object shorthand/computed/method/getter/setter literals, regex
  lookahead/backreferences, regex-aware `String.replace`/`split`, `substr`,
  `Array.splice`/`unshift`, `Object.freeze`/`isFrozen`/`getOwnPropertyNames`,
  and a minimal `Symbol()` value.
- **DOM APIs:** `innerHTML`/`outerHTML` get/set, `insertAdjacentHTML`,
  `nextElementSibling`/`previousElementSibling`, `dataset`, `attributes`,
  `createElement`/`createTextNode`/`createComment`, `append`/`prepend`,
  `querySelector`/`querySelectorAll`, `classList`, live `value`/`checked`/
  `selected`, `form`/`elements`, `click`/`submit`/`requestSubmit`/`focus`/
  `blur`, inline `on<type>` handlers, `document.cookie`, and `window`
  event listener methods.
- **Script network:** `fetch`, `XMLHttpRequest`, `URL`, `URLSearchParams`,
  `Headers`, `location`, and `encodeURIComponent`/`decodeURIComponent`/
  `encodeURI`/`decodeURI`. Requests go through a host trait implemented by
  `vanta-loader`, which reuses the existing cache, CORS, CSP `connect-src`,
  mixed-content, Origin, and cookie/credentials rules. The JS engine opens no
  sockets itself.
- **Events and timers:** host click/key/input events reach `addEventListener`
  and inline/`onclick` handlers; `preventDefault` cancels anchor activation
  and submit default handling; `setTimeout`/`setInterval`/`clearInterval` are
  supported with deterministic virtual time.
- **Forms:** text inputs now have an intrinsic layout size, focusable hit
  boxes, live typed values, Backspace editing, click-to-submit and Enter-to-
  submit event dispatch. A search form can read its input and update the page
  from a `submit` handler.
- **CSS/rendering:** `visibility: hidden|collapse` hides boxes and fragments
  while keeping layout; UA `noscript { display: none; }` hides raw fallback
  markup; `data:` URLs decode to image bytes and are keyed correctly for
  rendering. Form controls use default intrinsic sizes when CSS leaves them
  `auto`.
- **BBC first-paint cleanup:** `visibility` and `noscript` handling removed
  the raw CSS/markup and dark overlay that appeared in the earlier Phase 14
  render.

## Screenshot by screenshot

### `docs/screenshots/webfont-rust-lang.png` — https://www.rust-lang.org/

- Header navigation, language select, gear logo, hero, button, version and
  "Why Rust?" section render without overlap or clipping.
- `scripts_executed: 4`, `images_loaded: 13`, `fonts_loaded: 45`,
  `layout_diagnostics: 0`, `page_errors: 0`. The four site scripts that
  previously produced page errors now run cleanly.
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
- `scripts_executed: 1`, `layout_diagnostics: 0`, `page_errors: 0`. The
  external `s.js` now parses and executes.
- **Still wrong:** nothing visible in the viewport.

### `docs/screenshots/plain-hacker-news.png` — https://news.ycombinator.com/

- Orange header bar, beige background, HN logo, vote arrows, story rows and
  subtext lines render; `submit` and `login` sit at opposite ends.
- `scripts_executed: 1`, `images_loaded: 3`, `layout_diagnostics: 0`,
  `page_errors: 0`. The DOM/network APIs that `hn.js` click handlers need
  (`innerHTML`, `nextElementSibling`, `fetch`, `URL`, `location`,
  `encodeURIComponent`, etc.) are now present; interactive voting was not
  clicked through in this screenshot run.
- **Still wrong:** table layout remains approximate (no full CSS table
  algorithm, column spanning, or `cellpadding`/`cellspacing`). `scrollIntoView`
  is still missing.

### `docs/screenshots/plain-wikipedia-web-browser.png` — https://en.wikipedia.org/wiki/Web_browser

- Article title, site navigation, body paragraphs, infobox text and the lead
  image render in the right order without raw CSS or overlapping blocks.
- `images_loaded: 23`, `scripts_executed: 4` of 5 scripts, `page_errors: 0`,
  `layout_diagnostics: 4` (two `UnsupportedBlockInsideInline`, two
  `UnsupportedPositionSticky`).
- **Still wrong:** sticky header elements stay in normal flow; a few icons
  and style blocks are missing; the 4 layout diagnostics are visible only as
  minor positioning differences, not broken layout.

### `docs/screenshots/plain-bbc-news.png` — https://www.bbc.com/news

- Top "Watch Live" row, BBC section navigation, edition bar and the lead
  headline with its subheading render with correct contrast and no raw
  fallback markup or dark overlay.
- `images_loaded: 1`, `scripts_executed: 10` of 58 scripts,
  `layout_diagnostics: 219` (mostly `UnsupportedDisplayGrid`,
  `UnsupportedPositionSticky`, `UnsupportedBlockInsideInline`),
  `page_errors: 66` (43 syntax errors in modern Next.js bundles, 2
  `ReferenceError`s, and 21 WebP image decode failures).
- **Still wrong:** the hero/top-story grid is empty and leaves a large blank
  area because CSS grid layout is unsupported; most images are WebP and are
  not decoded; the lead headline sits near the viewport edge, and the bottom
  of the card row is clipped by the status bar. This is an honest first-paint
  render, not BBC fidelity.

### `docs/screenshots/error-page.png` — http://127.0.0.1:1/

- Centred error content, Retry button and F5 hint; no images, no visible
  defects.

### `docs/screenshots/loading-state.png` — local slow HTTP server

- Focused address bar with orange ring, orange progress bar, "Loading..."
  status and New Tab page; no images, no visible defects.

## Proof and checks

- `tests/phase14.rs` (3 end-to-end tests against local HTTP servers):
  a page runs `fetch('/api/data')` and inserts JSON with `innerHTML` (asserts
  the resulting DOM text and inserted `.loaded` element); a click on a button
  updates text, `classList` and `dataset`, verified in the document; typing
  into a search input and clicking submit runs the `submit` handler and
  updates the page with the typed query.
- `crates/vanta-js/tests/syntax_phase14.rs` (10 tests) covers each new syntax
  family, classes, destructuring, spread/rest, optional chaining/nullish,
  templates, arrows and `for...in`; `dom_phase14.rs` (3 tests) covers DOM,
  form and event APIs; `web_phase14.rs` (5 tests) covers URL/params/encoding,
  host `fetch` resolve/reject, sync and async XHR, and timers;
  `regex_literals.rs` (4 tests) covers regex literals and `RegExp`/`String.match`.
- `cargo test --workspace`: all test binaries ok (67 `test result: ok`, no
  failures).
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- Render summaries: example.com `page_errors: 0`, `layout_diagnostics: 0`;
  Hacker News `page_errors: 0`, `layout_diagnostics: 0`; rust-lang.org
  `page_errors: 0`, `images_loaded: 13`, `layout_diagnostics: 0`; GNU mirror
  `page_errors: 0`, `images_loaded: 6`; Wikipedia `page_errors: 0`,
  `images_loaded: 23`, `layout_diagnostics: 4`; BBC `page_errors: 66`,
  `images_loaded: 1`, `layout_diagnostics: 219`.

## Remaining general gaps

CSS grid layout and sticky positioning, WebP/JPEG/GIF/SVG image decoding,
full CSS table layout, modern JavaScript still absent from the subset
(generators, `async`/`await`, modules, `Map`/`Set`, `Proxy`, `Date`, typed
arrays, BigInt, `eval`), full live collections, default form GET navigation,
and the remaining DOM/event/network limits listed in
`docs/KNOWN_GAPS.md` and `docs/specs/06-javascript.md`.
