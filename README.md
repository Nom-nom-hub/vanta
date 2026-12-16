# VANTA

VANTA is an independent, lightweight web browser and rendering engine written
from scratch in Rust. It uses no Chromium, CEF, WebKit, Blink, Gecko, Servo,
Electron, Tauri, or other existing engine. The HTML parser, DOM, CSS, layout,
renderer, JavaScript runtime, URL, HTTP/1.1, cookies, cache, and compression
code are custom subsystems. General-purpose libraries such as `wgpu`, `winit`,
SQLite, and Rust HTTP/TLS crates are allowed only at the edges; Phase 5 uses
`wgpu` and `winit` inside `vanta-renderer`/`vanta-app`, `rustls` and
`rustls-native-certs` inside `vanta-network` for TLS only, and `rusqlite`
(bundled SQLite) inside `vanta-storage` for history/session tabs only.

**Repository:** <https://github.com/Nom-nom-hub/vanta> · **Licence:** MIT

## Current status (2026-12-16)

- **Phase 0 — architecture and planning:** complete. See [docs/](docs/).
- **Phase 1 — HTML tokenizer, parser, tree construction, error recovery, and
  serializer:** implemented for the documented scope, with unit and
  integration tests and honest known gaps.
- **Phase 2 — DOM:** implemented for the documented Rust API scope: DOM
  interfaces, traversal, checked mutations, attributes/class list,
  document-tagged handles that reject foreign documents, HTML fragment
  parsing with `innerHTML`/`outerHTML`, and the event dispatch foundation.
- **Phase 3 — CSS/style:** implemented for the documented scope: custom CSS
  Syntax 3 tokenizer/parser and An+B, selector subset with Selectors 4
  specificity and Phase 2 DOM matching, `@media` subset, cascade origins/
  importance/inline styles, inheritance, `inherit`/`initial`/`unset`, and
  typed computed values for 53 longhands plus shorthands (30 core properties
  from Phase 3 plus 23 layout properties added for Phase 4).
- **Phase 4 — layout:** implemented for the documented scope in the new
  `vanta-layout` crate: box model/box tree, block flow with margin collapsing,
  inline formatting/line breaking/white-space with pluggable `FontMetrics`
  (`SimpleFontMetrics` built in), relative/absolute/fixed positioning and
  basic z-order, flexbox for the full supported flex property set, overflow/
  clipping/scroll extents and offsets, typed diagnostics, geometry tests, and
  a golden box-tree snapshot test. **Phase 15 adds common CSS grid** (tracks,
  `repeat`/`minmax`/`auto-fill`/`auto-fit`, `fr`/`px`/`%`/`auto`, gaps, spans,
  auto-flow, grid areas, alignment) and **sticky inset offsets**; full grid
  conformance (subgrid, full dense packing) and sticky scroll clamping remain
  known gaps in [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 5 — renderer:** implemented for the documented scope in the new
  `vanta-renderer` crate: display list from the Phase 4 layout tree and paint
  order (fills, four-side borders, text runs, images/placeholders, balanced
  clips), CPU reference rasterizer with source-over alpha and stats,
  dirty-region repaint, built-in 5×7 ASCII bitmap font matching
  `SimpleFontMetrics` advances (non-ASCII not drawn and counted as missing),
  in-house PNG decoder + bounded DEFLATE inflater with limits, wgpu headless
  offscreen/readback path, and a winit window path. Headless pixel tests pass
  on HTML fixtures. **The wgpu and winit paths compile and pass clippy but were
  not executed on the build VM (no GPU adapter, no display server); real font
  shaping, non-PNG formats, and full CSS compositing are explicit known gaps**
  listed in [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 6 — JavaScript:** implemented for the documented subset in the new
  `vanta-js` crate: first-party tokenizer, spanned AST, recursive-descent
  parser with early errors, tree-walking interpreter, objects/prototypes,
  closures, exceptions with stack traces, selected built-ins, DOM bindings
  through the Phase 2 DOM, and a deterministic host-driven event loop with
  promises, microtasks, and timers. Phase 14 adds classes/destructuring/
  spread/optional chaining/templates/`for...in` and regex-aware string methods;
  Phase 15 adds generators, `async`/`await`, `Map`/`Set`, `Date`, `Array.from`/
  `flat`/`flatMap`/`findIndex`/`at`, `Object.assign`/`entries`/`values`/
  `fromEntries`, tagged templates, class fields/static blocks, async
  generators, `&&=`/`||=`/`??=`, and promise combinators. `WeakMap`/`WeakSet`,
  `Proxy`/`Reflect`, typed arrays, BigInt, `Function`/`eval`, private members,
  and ES modules remain explicit known gaps; there is no test262 pass claim.
  Page-load script execution wiring exists in `vanta-loader` (Phase 7);
  parser-integrated synchronous scripts and defer/async/module semantics do
  not. See
  [docs/specs/06-javascript.md](docs/specs/06-javascript.md) and
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 7 — networking and resource loading:** implemented for the documented
  scope in the new `vanta-network` and `vanta-loader` crates. First-party URL
  subset, HTTP/1.1 request/response framing (Content-Length, chunked, close
  delimited), redirects, in-memory cookie jar, in-memory HTTP cache with
  freshness and ETag/Last-Modified revalidation, gzip/deflate decoding,
  keep-alive connection reuse, timeouts, typed errors and size/header limits.
  HTTPS uses `rustls = "=0.23.49"` (ring provider, TLS 1.2/1.3) with
  `rustls-native-certs = "=0.8.5"` system roots; certificate and hostname
  verification are always enabled and there is no insecure API, flag, or
  example option. `vanta-loader` fetches a document, parses it with
  `vanta-html`, loads and parses linked stylesheets with `vanta-style`, then
  fetches and executes inline/external scripts in document order through
  `vanta-js`, and runs the event loop. **HTTP/2 and HTTP/3 are not
  implemented; no WHATWG URL/Fetch, cookie, cache, or TLS conformance claim is
  made.** Limits and gaps are in
  [docs/specs/07-networking.md](docs/specs/07-networking.md) and
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 8 — browser shell and storage:** implemented for the documented
  Phase 8 scope in `vanta-storage`, `vanta-browser`, `vanta-app`, plus the
  root `vanta` binary. One real winit window/event loop with damage-driven
  redraw (no busy loop), input mapping, and `SurfacePresenter` GPU
  presentation; first-party chrome model/composition (tab strip, address bar,
  back/forward, reload, loading indicator, status strip, plain error pages);
  URL -> loader -> DOM/CSS/layout/display-list navigation on a background
  fetch worker; unified host event dispatch for Rust DOM and JS listeners plus
  link activation, scrolling, focus, and address editing; SQLite schema v1 for
  history and session tabs only. **The window/GPU path compiles and passes
  clippy but was not executed on this build VM (no display server or usable
  GPU adapter), so no window was observed; headless tests and CPU benchmarks
  were executed.** No bookmarks, downloads, private profiles, settings/history
  UI, diagnostics panels, in-flight network cancellation, or favicons/images.
  See [docs/specs/08-browser-shell.md](docs/specs/08-browser-shell.md) and
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 9 — security and real sites:** implemented for the documented scope
  in new `vanta-security`, `vanta-network`, `vanta-loader`, `vanta-js`,
  `vanta-storage`, `vanta-layout`, `vanta-browser`, and the headless
  `vanta-headless` tool: CSP subset (headers/meta/nonces), same-origin/CORS,
  mixed-content blocking, secure context, SameSite + Public Suffix List
  cookies, cache privacy, request/framing/URL hardening, JS execution budget,
  layout nesting limit, origin-keyed Web Storage (SQLite schema v2),
  dependency audit/deny and fuzz targets, and a seven-site real-URL headless
  run. **Still absent:** OS sandbox, site-isolated processes, permissions
  UI, JS Fetch/XHR, and several CSP directives; see
  [docs/specs/09-security-and-real-sites.md](docs/specs/09-security-and-real-sites.md),
  [docs/COMPATIBILITY_PHASE9.md](docs/COMPATIBILITY_PHASE9.md), and
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 10 — images and fonts:** implemented for the documented scope in
  `vanta-renderer`, new `vanta-font`, `vanta-style`, `vanta-layout`,
  `vanta-loader`, and `vanta-browser`:   first-party baseline JPEG, GIF
  first-frame, SVG-for-`<img>`, and WebP container validation with honest
  `Unsupported` rejection; Phase 15 adds first-party lossy VP8 WebP decoding
  (including `VP8X` + uncompressed `ALPH`); Phase 17 adds VP8L lossless and
  VP8L-compressed alpha, while WebP animation remains unsupported; `<img>` intrinsic/width/height/alt/object-fit and
  background-image layout/paint; TTF/OTF/WOFF parsing and glyph rasterization
  with built-in fallback; external CSS `@import`/`@font-face`/background
  fetching with CSP/CORS/mixed-content checks; fuzz targets, benchmarks, and a
  seven-site headless run with PNGs in `docs/compat/phase10/`. **Still
  absent:** WebP VP8L/animation, WOFF2/CFF2, complex shaping, inline-`<style>`
  `@font-face`/`@import` fetching, and full CSS. See
  [docs/specs/10-assets.md](docs/specs/10-assets.md),
  [docs/COMPATIBILITY_PHASE10.md](docs/COMPATIBILITY_PHASE10.md), and
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 11 — chrome redesign and bundled default fonts:** implemented for
  the documented scope in `vanta-font`, `vanta-renderer`, `vanta-browser`,
  `vanta-app`, and `vanta-headless`: OFL Space Grotesk and JetBrains Mono
  embedded in the binary via `include_bytes!` and used as default page/UI
  fonts, with the bitmap font only as last-resort fallback; tokenized dark
  chrome (`theme.rs`) matching the public site with one orange `#ff5a1f`
  accent, orange `V` wordmark, rounded tabs with active/inactive/close/new-tab
  controls, address bar with connection state/focus ring, orange loading bar,
  dark error pages with what-happened/what-to-do/Retry, and real-font chrome
  text; full-window headless screenshots for four real sites (including plain
  pages with no web font), the error page, and the loading state under
  `docs/screenshots/`. **Not finished:** winit/GPU window rendering was not
  executed on the display-less VM; chrome has no animation, keyboard focus
  traversal, or accessibility tree; page layout compatibility limits on
  real sites remain. See [docs/CHROME_DESIGN.md](docs/CHROME_DESIGN.md) and
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 12–15 — visual fidelity, scripting, grid, and WebP:** Phases 12–14
  added image aspect ratios/`object-fit`, backgrounds/gradients, floats/clear,
  legacy `bgcolor`, Web fonts and the Phase 14 scripting/DOM/network subset.
  **Phase 15** adds common CSS grid layout, sticky inset offsets, in-house
  lossy VP8 WebP decoding, modern bundle JavaScript (`async`/`await`,
  generators, `Map`/`Set`, `Date`, array/object/string helpers, tagged
  templates, class fields/static blocks, promise combinators), and DOM/event
  gaps (`insertBefore`, `replaceChild`, `remove`, `cloneNode`, `contains`,
  `matches`, `closest`, `scrollIntoView`, checkbox/radio toggling, form GET
  navigation, `MouseEvent`/`KeyboardEvent`, basic `document.write`).
  `tests/grid_phase15.rs`, `crates/vanta-js/tests/js_phase15.rs`,
  `dom_phase15.rs`, `tests/browser_phase15.rs`, and WebP unit tests cover the
  additions. BBC News now loads 20 images, executes 51/58 scripts, reports 4
  page errors (`Function` once, `WeakMap` three times) and 55
  `UnsupportedBlockInsideInline` diagnostics, down from 66 errors / 1 image /
  219 diagnostics in Phase 14; remaining gaps are in
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md) and
  [docs/VISUAL_FIDELITY.md](docs/VISUAL_FIDELITY.md).
- **Phase 16 — real window, GPU text, and navigation fixes:** fixed the
  scrambled-glyph root cause in the GPU atlas (UV coordinates were divided by
  the atlas size twice and mixed texel/normalized units). Atlas packing, padded
  upload layout, and UV math are now pure shared functions
  (`crates/vanta-renderer/src/atlas.rs`), the WGSL geometry snaps real-font
  glyphs like the CPU rasterizer, and `software_gpu_render` plus
  `tests/render_phase16.rs` compare the GPU atlas/shader model with the CPU
  reference (0 mismatches after the fix; 9,064 before). Added `vanta
  --gpu-selfcheck` to render/read back a GPU frame, compare it with CPU, log
  mismatches, and write `docs/screenshots/window-gpu.png` when a real adapter
  exists. Added a whole-window CPU fallback presenter when no GPU device can be
  created, fixed Windows trust-store loading to skip individual malformed
  certificates while keeping verification fail-closed, preserved typed worker
  errors, and showed the real network reason on the error page. Real GPU and
  window execution still need one Windows run; commands and the observed
  cloud-VM output are in [docs/WINDOW.md](docs/WINDOW.md).
- **Phase 17 — BBC News quality, JS/DOM gaps, grid/sticky, and VP8L:** fixed
  BBC's sticky header gap (`position: sticky` no longer applies its inset at
  scroll 0), split inline boxes around block children instead of the
  inline-block/`UnsupportedBlockInsideInline` fallback, and sized auto-height
  `minmax(0, 1fr)` grid rows to content. BBC News now has 55/58 scripts
  executed, 0 page errors (was 4: `Function` + `WeakMap` x3), 21 images, and 0
  layout diagnostics (was 55). Added grid `min-content`/`max-content`/
  `fit-content()` tracks, dense packing, and sticky clamping to the nearest
  scroll container; JS `WeakMap`/`WeakSet` (documented strong-reference
  approximation), `Function` constructor, basic `Proxy`/`Reflect`,
  `ArrayBuffer`/`DataView`/`Uint8Array`/`Int32Array`/`Float64Array`, and
  BigInt basics; live DOM collections, `DocumentFragment`,
  `append`/`prepend`/`before`/`after`/`replaceWith`, form POST/`FormData`, and
  real vertical `scrollIntoView`; and WebP VP8L lossless/compressed-alpha
  decoding. New tests: `js_phase17.rs`, `dom_phase17.rs`,
  `browser_phase17.rs`, `grid_phase17.rs`, `layout_phase17.rs`, and
  renderer WebP unit tests. Remaining gaps and screenshot notes are in
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md) and
  [docs/VISUAL_FIDELITY.md](docs/VISUAL_FIDELITY.md).

The workspace has **six direct third-party dependencies**: `wgpu = "=31.0.1"`
(features `std`, `wgsl`, `vulkan`, `gles`), `winit = "=0.30.13"` (features
`x11`, `wayland`, `wayland-dlopen`, `rwh_06`), and `softbuffer = "=0.4.8"`
(features `x11`, `x11-dlopen`, `wayland`, `wayland-dlopen`; presentation only
for the CPU fallback window) used at the renderer window edge;
`rustls = "=0.23.49"` (features `std`, `tls12`, `ring`; default features off)
and `rustls-native-certs = "=0.8.5"` confined to `vanta-network`; and
`rusqlite = "=0.44.0"` (`default-features = false`, feature `bundled`,
libsqlite3-sys 0.41.0) confined to `vanta-storage`. `Cargo.lock` contains
**281 package entries**: 16 workspace crates and 265 registry crates.
Phases 1–4, 6, and `vanta-security`, `vanta-loader`, `vanta-browser`, and
`vanta-font` use zero third-party crates. Workspace crates: `vanta`,
`vanta-core`, `vanta-dom`, `vanta-html`, `vanta-css`, `vanta-style`,
`vanta-layout`, `vanta-renderer`, `vanta-font`, `vanta-js`, `vanta-network`,
`vanta-security`, `vanta-loader`, `vanta-storage`, `vanta-browser`,
`vanta-app`.
MSRV is **Rust 1.89**.

## What works now

- `vanta-core`: compact `ByteSpan` and line/column source locations.
- `vanta-dom`: safe arena `Document` with 8-byte document-tagged `NodeId`
  handles (a handle from another document is rejected), parent/child/sibling
  links, read-only `Node`/`Element`/`Text`/`Comment`/`DocumentType`/
  `DocumentFragment`/processing-instruction views, traversal iterators, checked
  mutations (`append`/insert/remove/replace/clone/import and fragment
  insertion), attributes with optional prefix and namespace
  (XLink/XML/XMLNS), `ClassList`, text content, document metadata, template
  contents, quirks mode, DOMException-name mapping, and event listeners with
  capture/target/bubble dispatch, stopping, and cancellation.
- `vanta-html`:
  - input preprocessing (leading BOM removal, CRLF/CR-to-LF normalization);
  - WHATWG-aligned tokenizer (tags, attributes, comments, doctypes, CDATA
    gating, RCDATA, RAWTEXT, script-data escaped/double-escaped states,
    PLAINTEXT, processing instructions);
  - generated 2,231-entry WHATWG named character reference table plus numeric
    reference handling;
  - tree construction for HTML documents including implied
    `html`/`head`/`body`, quirks-mode classification, active formatting
    elements and adoption agency, tables with foster parenting, current
    in-body select rules, template contents, framesets, processing
    instructions, and SVG/MathML foreign content with integration points;
  - fragment parsing with context element rules (`FragmentContext`), separate
    fragment result documents, and `innerHTML`/`outerHTML` getters/setters
    with atomic DOM updates and diagnostics;
  - typed, bounded parse diagnostics with byte spans and a fatal node cap;
  - iterative HTML serializer with escaping, void elements, qualified
    attributes, raw-text parents, comments, processing instructions, name-only
    doctypes, template contents, and checked handle helpers.
- `vanta-css`: CSS Syntax Level 3 preprocessing/tokenizer, component values,
  stylesheet/rule/declaration/at-rule parsing with recovery, An+B parsing,
  selector parsing and matching against the Phase 2 DOM, Selectors Level 4
  specificity, bounded diagnostics, nesting-depth and match-visit limits.
- `vanta-style`: `@media` subset (type, `not`/`only`, comma OR lists, `and`
  with width/height min/max/equality and orientation); other at-rules skipped
  with `UnsupportedAtRule`; cascade order UA/user/author normal+important with
  inline author styles, specificity, and source order; inheritance and
  CSS-wide keywords; computed values for `color`, `background-color`,
  `font-family`, `font-size`, `font-weight`, `font-style`, `text-align`,
  `display`, `width`, `height`, margins, paddings, border
  widths/styles/colors on four sides, box sizing, position/inset, overflow,
  flex properties, gaps, order, z-index, white-space, and line-height;
  shorthands `margin`, `padding`, `border`, `border-width/style/color`,
  per-side border shorthands, `inset`, `overflow`, `flex`, `flex-flow`, and
  `gap`; optional UA stylesheet as data (`DEFAULT_USER_AGENT_CSS`),
  `display: none` layout-exclusion marking, and recomputation after DOM
  mutations.
- `vanta-layout`: deterministic layout engine consuming DOM + `StyleTree`.
  Builds the box tree with anonymous inline-run wrappers; lays out block flow
  with auto sizes, auto margins, and margin collapsing; inline formatting with
  greedy whitespace line breaking, white-space modes, text alignment, and
  `FontMetrics` measurement (`SimpleFontMetrics` built in); relative,
  absolute, and fixed positioning; flexbox (direction, wrap, justify/align/
  align-content, grow/shrink/basis, order, gaps, auto margins, reversal);
  overflow scroll extents, padding-box clipping, clamped scroll offsets;
  common CSS grid (tracks, placement/spans, gaps, auto-flow, areas,
  alignment) and sticky inset offsets; basic stacking contexts/paint order;
  diagnostics for justify and block-inside-inline fallbacks; and
  `LayoutTree::snapshot()` text dumps.
- `vanta-renderer`: `build_display_list(tree, &ImageTable)` producing
  `FillRect`/`Border`/`TextRun`/`Image`/`PushClip`/`PopClip` commands and
  diagnostics; CPU `Canvas` (`paint`, `paint_scaled`, `paint_dirty`,
  `paint_dirty_scaled`) with `PaintStats`; `DirtyRegion`/`DamageTracker`;
  built-in 5×7 bitmap glyphs for printable ASCII; `png::decode_png` with
  CRC-32/Adler-32 checks and `ImageLimits` (8192×8192, 16M pixels, 64 MiB
  input), `ImageStore`/`ImageId`; `GpuRenderer::new_headless` and
  `render_to_texture` on wgpu 31.0.1; `SurfacePresenter` (window/surface
  creation, resize, present) and `window::run_window` on winit 0.30.13; typed
  `CanvasError`, `ImageError`, `GpuError`, `WindowError`.
- `vanta-network` (`#![forbid(unsafe_code)]`): strict `http`/`https` URL parse
  and relative resolution; HTTP/1.1 over `std::net` with keep-alive pool,
  timeout/deadline checks, header/body/line limits, redirect handling
  (301/302/303/307/308, loop and cross-origin header stripping), in-memory
  `CookieJar` (domain/path/Secure/HttpOnly/SameSite/expiry rules), in-memory
  `HttpCache` (freshness, validators/304, `Vary`, `no-store`/`no-cache`),
  bounded first-party gzip/zlib/raw DEFLATE decoder with CRC-32/Adler-32
  checks, typed `NetworkError`/`ErrorClass`, and mandatory rustls
  verification with OS trust store or explicit trust anchors. No third-party
  HTTP, URL, cookie, cache, or compression crate.
- `vanta-loader` (`#![forbid(unsafe_code)]`): `PageLoader` fetches a document
  and its linked stylesheets and scripts through `vanta-network`, parses HTML
  with `vanta-html`, CSS with `vanta-style`, runs scripts with
  `vanta-js::Runtime::run_script` in document order, then runs the event
  loop. Returns the `Document`, `Runtime`, stylesheets, script records,
  console output, HTML diagnostics, typed `PageError`s, and timing.
- `vanta-storage` (`#![forbid(unsafe_code)]`): SQLite profile schema v1 with
  only `history` and `session_tabs` via bundled `rusqlite 0.39.0`; open checks
  busy timeout/foreign keys/`user_version`/`integrity_check`, transactional
  schema creation, bound parameters, typed `StorageError`, in-memory profiles
  for tests; corrupt/unsupported profiles are reported and never overwritten.
- `vanta-browser` (`#![forbid(unsafe_code)]`): toolkit-independent
  `BrowserSession` with tabs (select/close/new, lazy restored tabs),
  per-tab URL history + back/forward/reload, address-bar editing, navigation
  worker channel over `vanta-loader` two-phase fetch helpers
  (`fetch_document`/`fetch_resources`/`assemble_page`), first-party chrome
  model + hit testing (tokenized Phase 11 theme, hover/pressed/disabled
  states, Retry), frame composition with page clipped below chrome, loading
  bar, typed error pages (network/TLS/HTTP/invalid address/internal),
  unified host event dispatch (Rust DOM + JS listeners, link navigation,
  wheel scroll, focus/hover/active, text input), SQLite persistence for
  history/session tabs only, damage tracking, and headless CPU painting.
- `vanta-app` + root `vanta` binary: winit 0.30.13 `ApplicationHandler`
  event loop (`ControlFlow::Wait`), wake-proxy redraw requests, X11/Wayland
  window events (resize/scale, close, redraw), mouse/scroll/keyboard/text/
  commit mapping, shortcuts (`Ctrl+L/T/W/R`, `F5`, `Alt+Left/Right`,
  `Ctrl+Tab`), `SurfacePresenter` presentation, CLI `--profile`,
  `--no-restore`, `--help`, URL argument. **Window path is compile/clippy
  verified only on this VM (no display/adapter); headless tests cover the
  browser session.**
- `examples/parse_html.rs`, `examples/dump_tree.rs`, `examples/dump_css.rs`,
  `examples/render_window.rs`, and `examples/fetch_url.rs` (fetch one URL and
  print status/bytes/timing, or `--page` to print the loader result).
- `benches/phase1.rs`, `benches/phase3.rs`, `benches/phase4.rs`,
  `benches/phase5.rs`, `benches/phase6.rs`, `benches/phase7.rs`, and
  `benches/phase8.rs`: standard-library-only benchmark harnesses for HTML/DOM,
  CSS/style, layout, renderer display-list/paint/dirty repaint, JS
  parse/run/event-loop tick, network request build/parse/gzip/deflate/loopback
  keep-alive GET, and Phase 8 headless startup, navigation-to-first-layout,
  and full/dirty repaint cost.

The parser follows the WHATWG HTML Living Standard as reviewed on 2026-12-16,
including processing-instruction tokens/nodes and the folded select parsing
rules. It accepts already-decoded UTF-8 `&str`; it never executes scripts,
loads URLs, reads files, or expands external entities. This is **not** a
sanitizer.

## Not implemented (see docs/KNOWN_GAPS.md)

- JavaScript beyond the documented Phase 6–17 subset: no `eval`, `Intl`,
  private members, ES modules, GC (so `WeakMap`/`WeakSet` hold strong
  references), or test262 run; BigInt is signed 128-bit; typed arrays cover
  `Uint8Array`/`Int32Array`/`Float64Array` basics; Proxy/Reflect cover basic
  traps. No Web IDL layer; common JS live collections exist but
  `querySelectorAll` remains a snapshot; shadow DOM, custom elements, mutation
  observers, ranges, and parser-time `document.write` (Phase 15's
  implementation appends to `body` after parsing) remain absent.
- Networking beyond the documented Phase 7 subset: no HTTP/2 or HTTP/3, no
  streaming request/response API or cancellation, no proxy/HTTP auth, no
  Brotli/Zstandard, no WHATWG URL/IDNA conformance, no DNS timeout/cache,
  no persistent cookies/cache, no HTTP cache invalidation on unsafe methods,
  no TLS revocation/CT/ECH/PQ/client certificates. Phase 9 adds SameSite
  request contexts with a vendored Public Suffix List, `__Secure-`/`__Host-`
  cookie prefixes, cache privacy for Cookie/Set-Cookie, and framing/URL/request
  hardening. The loader is sequential and synchronous: no parallel fetch or
  priority, no parser-integrated/defer/async/module scripts, no `@import`,
  images, fonts, iframes, or Fetch/XHR APIs in JS. Phase 9 enforces a CSP
  subset (headers/meta, nonces), same-origin/CORS for loader resources, active
  mixed-content blocking, and secure-context helpers. Phase 8 adds the winit
  window/browser shell; the loader fetch helpers used by the browser worker
  remain sequential blocking calls with no in-flight cancellation.
- Browser/page integration beyond Phase 17: no wall-clock JS timer pumping
  while the window is idle, no IME composition, form POST covers
  `application/x-www-form-urlencoded` only (multipart/plain reject with an
  event error), no `CustomEvent`/`DOMContentLoaded`/`load`/`isTrusted`, no full
  default-action set, no shadow-DOM retargeting; `MouseEvent`/`KeyboardEvent`
  constructors, checkbox/radio toggling, and vertical `scrollIntoView` host
  scrolling exist. Phase 8 unifies dispatch for browser host input across Rust
  and JS listeners (shared target/phase/cancel/stop state), though the
  listener stores remain separate. Iframes are not loaded, so pages that
  reserve iframe/ad slots can show empty bands.
- Storage/browser beyond Phase 8: history, session tabs, and origin-keyed
  `localStorage` (SQLite schema v2) persist; no bookmarks, settings, downloads,
  persisted cookies/cache, private profiles, or IndexedDB; no storage quota or
  storage events; no tab reorder/drag, history UI, search provider, zoom,
  clipboard/context menus, find-in-page, devtools, favicons/images,
  accessibility tree, permissions UI, sandbox, site-isolated processes, or
  multi-window support. The window/GPU presentation path was compiled/linted
  only (no display/adapter on the build VM). JS Fetch/XHR and iframes do not
  exist, so the CSP/CORS engine covers loader subresources and not those APIs.
- Encoding sniffing/decoding from bytes and streaming parse input.
- Upstream experimental `<selectedcontent>` select behavior.
- CSS beyond the documented subset: full CSS Color 4/5 spaces/functions and
  the full named-color table, `calc()`/`min()`/`max()`/`clamp()`,
  `revert`/`revert-layer`, `font-style: oblique`, cascade layers, animations/
  transitions, custom properties, selector namespaces/pseudo-elements,
  `:nth-child(... of ...)`, live form state, fieldset legend exception,
  unsupported `@media` feature evaluation (whole rule is skipped), and
  invalidation caching. Exact per-token spans inside nested at-rule blocks are
  not retained.
- Full CSS grid conformance (subgrid, percentage/indefinite-size edge cases)
  and page-shell root-scroll sticky pinning (sticky clamping works for layout
  scroll offsets and nested scroll containers, but the browser shell does not
  yet pass its root `scroll_y` into layout).
- Layout beyond the documented Phase 4–17 model: no bidi/shaping, min/max
  sizes, `aspect-ratio`, incremental relayout, scrollbar space, full CSS
  stacking order, iterative deep-tree safeguards, or WPT/reftest layout
  conformance suite; CSS tables remain approximate. See
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- Renderer beyond the documented Phase 5+ scope: no complex shaping,
  antialiasing, variable fonts, or WOFF2/CFF2; image decoding includes
  non-interlaced 8-bit PNG, baseline JPEG, first-frame GIF, SVG-for-`<img>`
  subset, lossy VP8 WebP, and lossless VP8L WebP with compressed alpha (no
  16-bit/interlaced PNG, progressive JPEG, animated GIF, animated WebP,
  `ALPH` preprocessing, or ICC color management); no opacity layers,
  transforms, blend modes, rounded corners/paths, or full CSS stacking; no
  layout-driven damage tracking or GPU partial redraw; and the wgpu/winit
  runtime paths are unverified on hardware without a GPU adapter/display
  server (see docs/KNOWN_GAPS.md).
- CSP hashes, `strict-dynamic`, `report-only`, `frame-ancestors`, and inline
  style attributes are not enforced; permissions prompts, sandboxing, site
  isolation, Trusted Types, and JS Fetch/XHR/preflight dispatch are not implemented.
- Request encoder rejects non-ASCII header values, hop-by-hop headers, and
  mismatched `Host`/`Content-Length`.
- HTML sanitizer, fuzzing harness, and full conformance runners.
- Legacy `serialize_node` returns an empty string for an unknown handle;
  checked serializers and HTML mutation APIs report typed errors instead.

No claim of full html5lib/WPT conformance or modern-website compatibility is
made.

## Quick start

```sh
cargo test --workspace
cargo build --release --workspace
cargo run --example parse_html -- tests/fixtures/simple.html
printf '<p>Hello &amp; <b>world' | cargo run --example parse_html
printf '<p>Hello &amp; <b>world' | cargo run --example dump_tree
cargo bench --bench phase1
cargo bench --bench phase3
cargo bench --bench phase4
cargo bench --bench phase5
cargo bench --bench phase6
cargo bench --bench phase7
cargo bench --bench phase8
cargo bench --bench phase10
cargo run --bin vanta -- --help
cargo run --bin vanta -- --profile /tmp/vanta.sqlite3 http://127.0.0.1:8080/  # needs a display server
cargo run --example render_window -- tests/fixtures/simple.html
cargo run --example fetch_url -- https://example.com/   # live network example
cargo build --release --bin vanta-headless
./target/release/vanta-headless --out-dir docs/screenshots --name plain-example https://example.com/
# flags: --capture loading, --focus-address, --extra-new-tab (see docs/CHROME_DESIGN.md)
```

External WPT tree-construction probe (development-only; fixtures are not
vendored):

```sh
cargo build --example dump_tree
python3 tools/tree_construction_probe.py <path-to-WPT-tree-construction-directory>

cargo build --example dump_css
python3 tools/css_parsing_probe.py <path-to-css-parsing-tests-directory>
```

## Verification snapshot (2026-12-16)

- `cargo test --workspace`: **421 tests passed, 0 failed, 0 ignored**
  after Phase 17 (the headless GPU test still skips with a printed message
  because the VM has no adapter).
- `cargo fmt --all -- --check`: pass (rustfmt 1.11.0).
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
  (clippy 0.1.100).
- Phase 11 headless evidence (release `vanta-headless`, 1024×768 CPU
  rasterizer, TLS verification on): `docs/screenshots/` has PNG + summary
  pairs for example.com (78.842 ms, 0 web fonts), GNU software (417.638 ms,
  6 images, 0 web fonts, two tabs), Hacker News (567.817 ms, 2 images, 0 web
  fonts, two tabs), rust-lang.org (1,069.564 ms, 9 images, 45 web fonts), a
  refused-connection error page (exit 1, 34.113 ms), and a loading capture
  against a local 4 s-delay server (30.915 ms). Phase 14 adds Wikipedia
  (Web browser article) and BBC News to the same folder (eight PNG pairs now),
  all 1024×768 RGBA8 and report `embedded_default_fonts: ready`; Phase 15
  refreshes all eight PNGs and every PNG was opened and inspected after the
  Phase 15 render. Phase 15 site numbers: example.com `page_errors: 0`,
  `layout_diagnostics: 0`; Hacker News `page_errors: 0`, `images_loaded: 3`,
  `layout_diagnostics: 0`; rust-lang.org `page_errors: 0`, `images_loaded: 13`,
  `fonts_loaded: 45`; GNU mirror `page_errors: 0`, `images_loaded: 6`;
  Wikipedia `page_errors: 0`, `images_loaded: 23`, `layout_diagnostics: 2`;
  BBC News `scripts_executed: 51` of 58, `page_errors: 4`, `images_loaded: 20`,
  `layout_diagnostics: 55`. Phase 17 refreshes five live-site PNGs and opens
  them: example/Hacker News/rust-lang keep `page_errors: 0` and 0 diagnostics;
  Wikipedia is `scripts_executed: 4`, `images_loaded: 23`, `page_errors: 0`,
  `layout_diagnostics: 0`; BBC News is `scripts_executed: 55` of 58,
  `page_errors: 0`, `images_loaded: 21`, `layout_diagnostics: 0`. GNU timed out
  from the sandbox again, so its Phase 15 local-mirror PNG was retained and
  not claimed as refreshed. See
  [docs/VISUAL_FIDELITY.md](docs/VISUAL_FIDELITY.md) and
  [docs/CHROME_DESIGN.md](docs/CHROME_DESIGN.md).
- Phase 8 tests use only local loopback HTTP/raw TCP servers and temporary
  SQLite files; no test uses the public internet. They cover headless
  navigation/CSS/JS/layout/chrome/error pages, unified Rust+JS events, click
  dispatch/link navigation, back/forward/reload, address editing/tabs/loading
  bar, error pages for refused connections and TLS handshake failure, history
  and restored-session persistence, corrupt-profile fallback, wheel scroll,
  resize, and dirty repaint. HTTPS **success** through the browser session is
  not tested (Phase 7 covers HTTPS success in network/loader tests).
- Binary checks: `vanta --help` printed usage and exited 0. Running the binary
  with no display (`VANTA_PROFILE_DIR=/tmp/... ./target/debug/vanta
  --no-restore http://127.0.0.1:9/`) exited 1 with
  `vanta: cannot create window event loop: ... neither WAYLAND_DISPLAY nor
  WAYLAND_SOCKET nor DISPLAY is set.` **No window was opened or viewed on
  this VM**; the winit/GPU path is compile/lint-verified only.
- Phase 8 benchmark medians (`cargo bench --bench phase8`, AMD Ryzen 7 3800X,
  2 logical CPUs, rustc 1.100.1, optimized bench profile, headless CPU path):
  startup to first full frame (blank tab, in-memory profile) **1.302 ms**;
  navigation to first layout (loopback HTTP + CSS + layout) **4.559 ms**;
  full-window repaint 1024×768 **2.298 ms**; dirty address-field repaint
  **0.069 ms**; dirty page-viewport repaint (scroll) **2.327 ms**. Full
  details are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).
- Phase 7 benchmark medians remain as recorded in
  [docs/PERFORMANCE.md](docs/PERFORMANCE.md): request build 54.3 ns/request;
  Content-Length parse 1.93 µs, chunked parse 1.47 µs; gzip decode 9.49 µs
  (76 → 2564 bytes), deflate decode 10.69 µs (64 → 2564 bytes); loopback
  keep-alive HTTP GET 22.32 µs/request.
- Phase 6 JS differential check: `tests/js_node_diff.rs` matched Node
  v24.22.1 output byte-for-byte for `tests/fixtures/phase6_differential.js`.
- External WPT tree-construction probe: **1973 total, 1963 passed, 10 failed,
  0 skipped fragment tests**. Full documents: **1757/1767**; fragments:
  **206/206**. Six failures need JavaScript execution and four expect
  `<selectedcontent>` behavior absent from the reviewed live specification.
- External CSS parsing probe: **277/277 passed across 9 files**; 14 files
  skipped with printed reasons (byte-encoding stylesheets and CSS Color 3/4/5).
- Known limits remain documented in [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md):
  no HTTP/2/3, no WHATWG URL/Fetch conformance, no persistent cache/cookies,
  no parser-integrated/defer/async/module scripts, no bookmarks/settings/
  downloads/private profiles, no CSP/sandbox/site isolation, and a
  compile/lint-only window/GPU path.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Chrome design and screenshot evidence](docs/CHROME_DESIGN.md)
- [Specifications](docs/specs/)
- [Architecture decision records](docs/ADR/)
- [Phase 1 plan](docs/PHASE1_PLAN.md) and [task plan](docs/plans/phase-1.json)
- [Testing strategy and results](docs/TESTING.md)
- [Performance measurement](docs/PERFORMANCE.md)
- [Known gaps](docs/KNOWN_GAPS.md)
- [Standards and conformance map](docs/STANDARDS.md)
- [Security threat model](docs/SECURITY.md)
- [Dependency policy](docs/DEPENDENCIES.md)
- [Roadmap](docs/ROADMAP.md)
- [Agent coordination rules](AGENTS.md)

## Licence

MIT. See [LICENSE](LICENSE).
