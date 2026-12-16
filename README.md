# VANTA

VANTA is an independent, lightweight web browser and rendering engine written
from scratch in Rust. It uses no Chromium, CEF, WebKit, Blink, Gecko, Servo,
Electron, Tauri, or other existing engine. The HTML parser, DOM, CSS, layout,
renderer, JavaScript runtime, URL, HTTP/1.1, cookies, cache, and compression
code are custom subsystems. General-purpose libraries such as `wgpu`, `winit`,
SQLite, and Rust HTTP/TLS crates are allowed only at the edges; Phase 5 uses
`wgpu` and `winit` inside `vanta-renderer`, and Phase 7 uses `rustls` and
`rustls-native-certs` inside `vanta-network` for TLS only.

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
  a golden box-tree snapshot test. **Grid layout and sticky positioning are
  explicit known gaps** (diagnostics plus fallback), listed in
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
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
  promises, microtasks, and timers. Classes, generators, async/await,
  templates, regex literals, destructuring, `for...in`, BigInt, Date/RegExp/
  Map/Set, and many other ECMAScript features are explicit known gaps; there
  there is no test262 pass claim. Page-load script execution wiring now exists
  in `vanta-loader` (Phase 7); parser-integrated synchronous scripts and defer/
  async/module semantics do not. See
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
- **Phases 8–9 — storage/browser, security/compatibility:** planned and not
  started. No empty placeholder crates exist.

The workspace has **four direct third-party dependencies**: `wgpu = "=31.0.1"`
(features `std`, `wgsl`, `vulkan`, `gles`) and `winit = "=0.30.13"` (features
`x11`, `wayland`, `wayland-dlopen`, `rwh_06`) confined to `vanta-renderer`;
`rustls = "=0.23.49"` (features `std`, `tls12`, `ring`; default features off)
and `rustls-native-certs = "=0.8.5"` confined to `vanta-network`. `Cargo.lock`
contains **264 package entries**: 11 workspace crates and 253 registry crates
(15 more registry crates than Phase 6). Phases 1–4, 6, and the loader use zero
third-party crates (`vanta-network` is the only other crate with third-party
deps). Workspace crates: `vanta`, `vanta-core`, `vanta-dom`, `vanta-html`,
`vanta-css`, `vanta-style`, `vanta-layout`, `vanta-renderer`, `vanta-js`,
`vanta-network`, `vanta-loader`.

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
  basic stacking contexts/paint order; diagnostics for grid, sticky, justify, 
  and block-inside-inline fallbacks; and `LayoutTree::snapshot()` text dumps.
- `vanta-renderer`: `build_display_list(tree, &ImageTable)` producing
  `FillRect`/`Border`/`TextRun`/`Image`/`PushClip`/`PopClip` commands and
  diagnostics; CPU `Canvas` (`paint`, `paint_scaled`, `paint_dirty`,
  `paint_dirty_scaled`) with `PaintStats`; `DirtyRegion`/`DamageTracker`;
  built-in 5×7 bitmap glyphs for printable ASCII; `png::decode_png` with
  CRC-32/Adler-32 checks and `ImageLimits` (8192×8192, 16M pixels, 64 MiB
  input), `ImageStore`/`ImageId`; `GpuRenderer::new_headless` and
  `render_to_texture` on wgpu 31.0.1; `window::run_window` on winit 0.30.13;
  typed `CanvasError`, `ImageError`, `GpuError`, `WindowError`.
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
- `examples/parse_html.rs`, `examples/dump_tree.rs`, `examples/dump_css.rs`,
  `examples/render_window.rs`, and `examples/fetch_url.rs` (fetch one URL and
  print status/bytes/timing, or `--page` to print the loader result).
- `benches/phase1.rs`, `benches/phase3.rs`, `benches/phase4.rs`,
  `benches/phase5.rs`, `benches/phase6.rs`, and `benches/phase7.rs`:
  standard-library-only benchmark harnesses for HTML/DOM, CSS/style, layout,
  renderer display-list/paint/dirty repaint, JS parse/run/event-loop tick, and
  network request build/parse/gzip/deflate/loopback keep-alive GET.

The parser follows the WHATWG HTML Living Standard as reviewed on 2026-12-16,
including processing-instruction tokens/nodes and the folded select parsing
rules. It accepts already-decoded UTF-8 `&str`; it never executes scripts,
loads URLs, reads files, or expands external entities. This is **not** a
sanitizer.

## Not implemented (see docs/KNOWN_GAPS.md)

- JavaScript beyond the documented Phase 6 subset (no classes, generators,
  async/await, templates, regex literals, destructuring, spread/rest,
  `for...in`, BigInt, Date/RegExp/Map/Set, `eval`, GC, or test262 run); no Web
  IDL layer or live collections; shadow DOM, custom elements, mutation
  observers, ranges, and `insertAdjacentHTML`/`document.write`.
- Networking beyond the documented Phase 7 subset: no HTTP/2 or HTTP/3, no
  streaming request/response API or cancellation, no proxy/HTTP auth, no
  Brotli/Zstandard, no WHATWG URL/IDNA conformance, no DNS timeout/cache, no
  public-suffix list or SameSite cross-site enforcement, no persistent
  cookies/cache, no HTTP cache invalidation on unsafe methods, no TLS
  revocation/CT/ECH/PQ/client certificates, and no fuzzing of the HTTP parser
  or inflater. The loader is sequential and synchronous: no parallel fetch or
  priority, no parser-integrated/defer/async/module scripts, no `@import`,
  images, fonts, iframes, or Fetch/XHR APIs in JS, no CSP/CORS/same-origin/
  mixed-content enforcement, and no rendering/window integration.
- Unified event loop with rendering/browser shell, predefined UI event
  classes, default actions, inline event handler attributes, window event
  targets, and shadow-DOM retargeting; Phase 6 JS listeners live in
  `vanta-js` separately from Phase 2 Rust listeners.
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
- Grid layout (`display: grid` uses block fallback with an explicit
  `UnsupportedDisplayGrid` diagnostic) and sticky positioning (`position:
  sticky` stays in normal flow with `UnsupportedPositionSticky`).
- Layout beyond the documented Phase 4 model: no floats, bidi/shaping,
  vertical-align, min/max sizes, incremental relayout, scrollbars, full CSS
  stacking order, iterative deep-tree safeguards, or WPT/reftest layout
  conformance suite. See [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- Renderer beyond the documented Phase 5 scope: no real font loading,
  shaping, bold/italic, antialiasing, or non-ASCII glyphs (only printable
  ASCII bitmap glyphs are drawn; the rest are counted as missing); no image
  formats beyond the non-interlaced 8-bit PNG subset (no 16-bit or interlaced
  PNG, JPEG, GIF, WebP, SVG, or image fetching/`<img>` intrinsic sizing); no
  opacity layers, transforms, blend modes, rounded corners/paths, background
  images/gradients, or full CSS stacking; no layout-driven damage tracking or
  GPU partial redraw; and the wgpu/winit runtime paths are unverified on
  hardware without a GPU adapter/display server (see docs/KNOWN_GAPS.md).
- Storage, browser UI, CSP, sandboxing, and site isolation.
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
cargo run --example render_window -- tests/fixtures/simple.html
cargo run --example fetch_url -- https://example.com/   # live network example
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

- `cargo test --workspace`: **225 tests passed, 0 failed, 0 ignored**
  (previous 193 plus Phase 7: `tests/network_phase7.rs` 17,
  `tests/loader_phase7.rs` 7, `crates/vanta-network/tests/tls_phase7.rs` 7,
  and one `vanta-network` cache unit test).
  - Unit tests: `vanta-core` 6, `vanta-dom` 2, `vanta-html` 32,
    `vanta-network` 1, `vanta-renderer` 11.
  - Integration tests: `dom` 9, `dom_interfaces` 10, `events` 7,
    `error_recovery` 8, `fixtures` 2, `fragments` 8, `serializer` 9,
    `tokenizer` 9, `tree_construction` 16, `css_tokenizer` 8, `css_parser` 6,
    `css_selectors` 7, `css_style` 13, `layout_phase4` 9, `render_phase5` 8,
    `js_phase6` 12, `js_node_diff` 1, `network_phase7` 17,
    `loader_phase7` 7, `tls_phase7` 7.
- `cargo fmt --all -- --check`: pass (rustfmt 1.11.0).
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
  (clippy 0.1.100).
- `cargo build --release --workspace`: release/bench build passed during
  `cargo bench --bench phase7` (2m04s from the cached debug workspace).
- Phase 7 tests use only local servers (HTTP on loopback; local rustls server
  with test-only CA fixture in `tests/fixtures/tls/`). They cover URL parsing,
  HTTP framing/limits/redirects/cookies/cache/compression/timeouts,
  connection reuse, TLS success and failure (untrusted, mismatch, expired,
  self-signed), no-insecure-API source guard, and loader dependency order/
  script execution/errors. No test uses the public internet.
- Manual example checks (not part of the test suite): `fetch_url` against a
  local page returned status 200, 247 bytes, 3.951 ms, and `--page` loaded
  1 stylesheet and 2 scripts (console: `app`, `inline updated`), 0 page errors.
  `fetch_url https://example.com/` over the real network with the system trust
  store returned status 200, 577 bytes, 27.494 ms total (TLS 12.752 ms).
- Phase 7 benchmark medians (`cargo bench --bench phase7`, AMD Ryzen 7 3800X,
  2 logical CPUs, rustc 1.100.1): request build **54.3 ns/request**;
  Content-Length parse **1.93 µs**, chunked parse **1.47 µs**; gzip decode
  **9.49 µs** (76 → 2564 bytes, 270.1 MB/s), deflate decode **10.69 µs**
  (64 → 2564 bytes, 239.8 MB/s); loopback keep-alive HTTP GET **22.32 µs/
  request**. Full details are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).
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
  no parser-integrated/defer/async/module scripts, and no browser/renderer
  integration with loaded pages.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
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
