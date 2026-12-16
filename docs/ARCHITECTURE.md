# VANTA Architecture

Status: updated with Phase 11 implementation status (2026-12-16). Phases 0–11
are implemented for their documented scopes; Phase 9's sandbox, permissions,
and site-isolated processes are explicitly not delivered. The winit/GPU window
path compiles and passes clippy but was not executed on the display-less build
VM; headless browser behavior and real-URL headless runs are tested. Layout,
renderer, JavaScript, networking, security, and the shell/storage have explicit
documented gaps in [KNOWN_GAPS.md](KNOWN_GAPS.md).

This document describes the whole browser architecture and clearly separates
what exists in Phase 1 from what is planned. A subsystem described as
"planned" has no claim of implementation.

## 1. Purpose and constraints

VANTA is an independent, lightweight web browser and rendering engine written
in Rust. Every browser-engine subsystem is custom code: HTML, DOM, CSS and
style, layout, rendering pipeline, JavaScript runtime, networking stack,
browser APIs, storage, and browser management.

Hard constraints:

- No Chromium, CEF, WebKit, Blink, Gecko, Servo, Electron, Tauri, or any other
  existing browser engine or embedded browser runtime.
- General-purpose libraries are allowed only when they do not replace a core
  browser-engine subsystem. Approved categories include `wgpu`, `winit`,
  SQLite bindings, and Rust HTTP/TLS crates.
- No `unsafe` Rust without a written necessity review and approval.
- TLS certificate verification is never disabled.
- No hardcoded rendering results or fake compatibility.
- No silent error swallowing.
- No dependency without a stated purpose and an entry in
  [DEPENDENCIES.md](DEPENDENCIES.md).
- Performance claims require measurement.
- Modules communicate only through documented interfaces.
- A working build is maintained at all times.

## 2. Ranked quality attributes

The ranking resolves design conflicts. Higher items win ties.

1. **Safety and security.** Untrusted web content must not corrupt memory,
   read arbitrary local data, bypass TLS, or silently cross origin boundaries.
2. **Correctness and honesty.** Behavior follows named standards where
   implemented. Partial behavior is labeled partial. Errors are reported.
3. **Low memory consumption.** Compact arenas, no per-node reference-counted
   allocations, bounded diagnostics, and no duplicate parse trees.
4. **Fast startup.** Minimal static initialization, no mandatory background
   services, and lazy creation of optional subsystems.
5. **Fast HTML parsing, DOM construction, style, layout, and rendering.**
   Measured on repeatable workloads before and after each optimization.
6. **Low idle CPU.** Event-driven redraw and timers; no polling render loop
   when nothing changes.
7. **Modularity and maintainability.** Strict crate boundaries, typed
   interfaces, and focused source files.
8. **Progressive web compatibility.** Expand supported standards only with
   conformance evidence and honest status reporting.

## 3. Crate and dependency graph

Crates are created only when they contain real code. Planned crates are listed
in the roadmap but are not represented by empty directories.

### Active in Phases 1–8

| Crate | Path | Responsibility | Allowed dependencies |
| --- | --- | --- | --- |
| `vanta` | `/` (`src/lib.rs`, `src/main.rs`) | Umbrella facade, binary entry (`vanta_app::run_cli`), integration tests, and benchmarks. | all workspace crates |
| `vanta-core` | `crates/vanta-core` | Shared low-level value types: byte spans and source locations. | Rust standard library |
| `vanta-dom` | `crates/vanta-dom` | Custom arena-backed document tree: nodes, elements, namespaced attributes, text, comments, doctypes, processing instructions, template fragments, document-tagged `NodeId` handles, read-only DOM views, traversal iterators, checked mutations, attributes/class list, document metadata, quirks mode, and event listener/dispatch foundation. | Rust standard library |
| `vanta-html` | `crates/vanta-html` | Custom HTML input preprocessing, tokenizer (including processing instructions), full named character reference table, tree builder with error recovery (including templates, framesets, and SVG/MathML foreign content), iterative HTML serializer, fragment parsing with context rules, and `innerHTML`/`outerHTML` integration. | `vanta-core`, `vanta-dom` |
| `vanta-css` | `crates/vanta-css` | CSS Syntax Level 3 preprocessing, tokenizer, component values, stylesheet/rule/declaration/at-rule parsing with recovery, An+B, selector parsing, specificity, and DOM selector matching with limits. | `vanta-core`, `vanta-dom` |
| `vanta-style` | `crates/vanta-style` | `@media` subset, stylesheet/inline style conversion, cascade origins/importance/inline/specificity/order, inheritance, CSS-wide keywords, typed computed values for 53 supported longhands (including layout properties), and style computation. | `vanta-css`, `vanta-core`, `vanta-dom` |
| `vanta-layout` | `crates/vanta-layout` | Box tree and box model, block flow and margin collapsing, inline formatting/line breaking/white-space, pluggable font metrics with built-in test metrics, relative/absolute/fixed positioning, flexbox for supported flex properties, overflow/scroll/clip metrics and offsets, basic paint order, layout diagnostics, box-tree snapshot. | `vanta-dom`, `vanta-style` |
| `vanta-renderer` | `crates/vanta-renderer` | Display list from `LayoutTree::paint_order` (fills, borders, text runs, images/placeholders, balanced clips), CPU reference rasterizer with source-over alpha and stats, real-font and built-in 5×7 ASCII bitmap fallback rendering, `FontStore` with embedded default faces, in-house PNG/DEFLATE decoder with limits, wgpu headless + readback renderer with font atlas, `SurfacePresenter` (winit window/surface/resize/present), example viewer. `#![forbid(unsafe_code)]`; all `wgpu` usage is confined to this crate. | `vanta-layout`, `vanta-style`, `vanta-dom`, `vanta-font`, `wgpu 31.0.1`, `winit 0.30.13` |
| `vanta-js` | `crates/vanta-js` | First-party JavaScript subset: tokenizer, spanned AST/parser with early errors, tree-walking interpreter, values/objects/prototypes/closures, exceptions with stack traces, built-ins, DOM bindings over Phase 2 DOM (selector queries via `vanta-css`), deterministic microtask/timer event loop. `#![forbid(unsafe_code)]`; no third-party dependencies. | `vanta-dom`, `vanta-css` |
| `vanta-network` | `crates/vanta-network` | First-party URL subset, HTTP/1.1 client (Content-Length/chunked/close-delimited, keep-alive pool, redirects, limits, typed errors), in-memory cookies/cache, bounded gzip/zlib/DEFLATE decoder, and mandatory rustls TLS verification with OS or explicit trust roots. `#![forbid(unsafe_code)]`; TLS crates are confined to this crate. | `rustls 0.23.49`, `rustls-native-certs 0.8.5` |
| `vanta-loader` | `crates/vanta-loader` | Page resource loader and script execution wiring: fetch document, `vanta-html` parse, fetch/parse linked stylesheets with `vanta-style`, fetch inline/external scripts and run them in document order with `vanta-js::Runtime::run_script`, drain the event loop, and return typed page errors/records; plus Send two-phase fetch helpers for the browser worker (`fetch_document`/`fetch_resources`/`assemble_page`). `#![forbid(unsafe_code)]`; no third-party dependencies. | `vanta-network`, `vanta-html`, `vanta-dom`, `vanta-style`, `vanta-js` |
| `vanta-storage` | `crates/vanta-storage` | SQLite profile schema v1 with only `history` and `session_tabs`: open/version/integrity checks, transactional session replacement, history append/query, typed errors, in-memory profiles. `#![forbid(unsafe_code)]`; bundled `rusqlite` confined here. | `rusqlite =0.39.0` (`bundled`) |
| `vanta-browser` | `crates/vanta-browser` | Toolkit-independent browser session: tabs, URL history/back/forward/reload, address-bar editing, tokenized first-party chrome model (`theme.rs`) + hit testing + hover/pressed/disabled/focus states, frame composition with page clipping, loading indicator, trusted error pages with Retry, unified host event dispatch over DOM/JS hooks, navigation worker channel, SQLite wiring, damage tracking, headless CPU painting. | `vanta-loader`, `vanta-dom`, `vanta-js`, `vanta-style`, `vanta-layout`, `vanta-renderer`, `vanta-network`, `vanta-storage` |
| `vanta-app` | `crates/vanta-app` | Desktop shell: winit event loop/window lifecycle, resize/input/text/shortcut mapping, wake-proxy redraw scheduling, `SurfacePresenter`/`CpuPresenter` calls, `--gpu-selfcheck`, CLI/profile path handling. | `vanta-browser`, `vanta-layout`, `vanta-renderer`, `vanta-style`, `winit =0.30.13` |

Dependency direction is one-way:

```text
vanta (facade + binary)
  ├── vanta-html ──► vanta-dom ──► vanta-core
  ├── vanta-css  ──► vanta-dom ──► vanta-core
  ├── vanta-style ──► vanta-css ──► vanta-dom ──► vanta-core
  ├── vanta-layout ──► vanta-style, vanta-dom
  ├── vanta-renderer ──► vanta-layout, vanta-style, vanta-dom
  │                      └── wgpu 31.0.1, winit 0.30.13
  ├── vanta-js ──► vanta-dom, vanta-css ──► vanta-dom
  ├── vanta-network ──► rustls 0.23.49, rustls-native-certs 0.8.5
  ├── vanta-loader ──► vanta-network, vanta-html, vanta-dom, vanta-style, vanta-js
  ├── vanta-storage ──► rusqlite 0.39.0 (bundled SQLite)
  ├── vanta-browser ──► vanta-loader, vanta-dom, vanta-js, vanta-style,
  │                      vanta-layout, vanta-renderer, vanta-network, vanta-storage
  └── vanta-app ──► vanta-browser, vanta-renderer, winit 0.30.13
```

`vanta-dom` and `vanta-core` never depend on `vanta-html`, the renderer,
network, loader, storage, browser, app, or the facade. Layout never depends on
the renderer; `vanta-js` depends only on `vanta-dom` and `vanta-css` (no
third-party crates). `vanta-network` does not depend on HTML/CSS/DOM/JS;
`vanta-loader` composes network bytes with engine subsystems; `vanta-browser`
has no `winit` or `wgpu` dependency; `vanta-app` has no direct `wgpu`/SQLite/
HTML/CSS/JS access and calls only `SurfacePresenter` and `BrowserSession` public
APIs (plus softbuffer window presentation in the CPU fallback presenter, Phase 16). The workspace has **six direct third-party dependencies**:
`wgpu = "=31.0.1"`, `winit = "=0.30.13"`, and `softbuffer = "=0.4.8"`
(renderer window edge), `rustls = "=0.23.49"` (features `std`, `tls12`, `ring`)
and `rustls-native-certs = "=0.8.5"` (network), and `rusqlite = "=0.44.0"`
(features off, `bundled`; storage). `Cargo.lock` has 281 package entries: 16
workspace crates and 265 registry crates (+7 registry crates in Phase 16 for
softbuffer and its transitives).
See [DEPENDENCIES.md](DEPENDENCIES.md), ADR-0023, ADR-0031, ADR-0032, and
ADR-0036 for purpose, licences, weight measurements, and open transitive audit
items.

### Planned crates (not yet created)

| Crate | Planned phase | Responsibility | Expected general-purpose dependencies |
| --- | --- | --- | --- |
| `vanta-testing` | 3+ | Shared test fixtures, conformance runners, snapshot helpers. Development only. | Test-only crates; never a runtime dependency |

The Phase 8–10 crates (`vanta-security`, `vanta-storage`, `vanta-browser`,
`vanta-font`,
`vanta-app`) are active above; `vanta-security` depends only on
`vanta-network` and has no third-party dependencies. Storage schema is v2
(`web_storage`), MSRV is Rust 1.89, and `vanta-security` enforces CSP/CORS/
mixed-content for loader resources only (no JS fetch). The planned table keeps
only future crates and refinement notes. Any
later split must preserve the dependency rules below.

## 4. Ownership and dependency rules

1. **One owner per crate.** A crate owns its data structures and invariants.
   Other crates use its documented public API only.
2. **Acyclic dependencies.** Production crates form a directed acyclic graph.
   `vanta-testing` may depend on production crates, never the reverse.
3. **No interface bypass.** In particular, `vanta-html` builds and mutates
   documents only through `vanta-dom`'s public API. It does not reach into
   private arena fields.
4. **External libraries at the edges.** `wgpu`, `winit`, SQLite, HTTP, and TLS
   crates are confined to the subsystem that needs them. Core data types
   (`vanta-core`, `vanta-dom`, HTML/CSS/layout representations) stay free of
   external dependencies unless an ADR justifies otherwise.
5. **No browser-engine dependencies.** Any dependency that embeds or wraps an
   existing engine is rejected, regardless of convenience.
6. **Trust boundary at the model boundary.** Network bytes, decoded documents,
   and IPC messages are validated by the receiving subsystem. Internal helper
   types are not a substitute for validation at the boundary.
7. **Documented decisions.** Major boundaries, dependency additions, safety
   policies, and concurrency models require an ADR under `docs/ADR/`.
8. **No empty crates or placeholder modules.** A crate appears when it has real
   code, tests, and a documented purpose.

## 5. Data flow from bytes to pixels

### Phase 1 path (active target)

```text
caller-provided UTF-8 &str
  -> input preprocessing (BOM removal, CRLF/CR normalization)
  -> tokenizer (state machine, character references, tokens including
                processing instructions)
  -> tree builder (insertion modes, open elements, active formatting,
                   tables, select rules in the in-body mode, templates,
                   framesets, foreign content with attribute namespaces,
                   error recovery)
  -> vanta-dom arena Document + bounded diagnostics
  -> serializer (Document/NodeId -> HTML String, explicit work stack)

Phase 3 style path:
  stylesheet text + Origin, inline style attribute text, MediaContext
  -> CSS tokenizer/parser + selector parser
  -> vanta-style @media filtering, shorthand expansion, declaration diagnostics
  -> cascade (origin, importance, inline, specificity, order) + inheritance
  -> StyleTree: NodeId -> ComputedStyle for connected elements

Phase 2 fragment and mutation path:
  fragment HTML + FragmentContext
  -> temporary Document (synthetic html root + detached context element)
  -> detached DocumentFragment + separate fragment diagnostics
  -> vanta-dom checked import/update of target Document (`innerHTML`/`outerHTML`)
```

In Phases 1–2 the caller owns decoding bytes into text. Phase 7 adds
`Response::text` (UTF-8/us-ascii charset check and UTF-8 validation only; no
legacy encoding sniffing). Streaming network input is still absent. The HTML
parser itself never fetches external resources, runs scripts, or resolves
external entities; `vanta-loader` performs resource fetching and script
execution through public APIs after parsing.

### Phase 5 paint path (active)

```text
caller-decoded HTML/CSS + LayoutTree (Phase 4)
  -> build_display_list(tree, ImageTable)
  -> DisplayList { viewport, background, FillRect/Border/TextRun/Image,
                    balanced PushClip/PopClip, diagnostics }
  -> CPU reference: Canvas::paint / paint_dirty (RGBA8, stats, damage repaint)
  -> GPU headless: wgpu offscreen Rgba8Unorm texture -> readback pixels
  -> GPU window: winit surface (Fifo present; event-driven redraw)
```

The renderer never parses HTML/CSS and never performs layout. Image bytes are
decoded separately through `png::decode_png` into `ImageStore`; DOM elements
are mapped to image resources by the caller via `ImageTable`. Full-browser
resource loading and scripted navigation are later phases.

### Phase 7 network and loader path (active)

```text
URL -> vanta-network Client (DNS, TCP, optional rustls TLS, HTTP/1.1 framing,
       redirects, cookies, in-memory cache, gzip/deflate, limits/timeouts)
  -> Response bytes + UTF-8 charset check (Response::text)
  -> vanta-loader PageLoader
       -> vanta-html::parse_document -> DOM (set_url to final URL)
       -> <link rel=stylesheet>: fetch, vanta-style parse
       -> <script>: fetch/inline text -> vanta-js Runtime::run_script
       -> Runtime::run_event_loop
  -> LoadedPage { Document, Runtime, stylesheets, scripts, errors, timing }
  -> caller can run compute_styles + layout_document on the resulting document
```

The loader is synchronous and sequential. It does not fetch images/fonts/
iframes, implement parser-blocking scripts, defer/async, modules, or `@import`,
and does not render the page. HTML/CSS/JS bytes are handed to the owning
subsystems through their public interfaces only.

### Phase 8 browser shell path (active)

```text
vanta-app winit event loop (window events, input, resize, wake proxy)
  <-> vanta-browser BrowserSession (UI thread: tabs, address bar, chrome model,
      damage, unified host events, SQLite profile calls)
        navigation worker thread (vanta-loader two-phase fetch helpers):
          fetch_document -> parse/plan -> fetch_resources -> assemble_page
        active tab PageView (DOM, Runtime, stylesheets, layout, scroll)
          -> vanta-style compute_styles
          -> vanta-layout layout_document
          -> vanta-renderer build_display_list
        compose.rs: chrome commands + page commands translated/clipped to the
          content viewport (+ trusted error page/new-tab text when no page)
          -> DisplayList + DamageRegion
        headless: CPU Canvas paint_scaled / paint_dirty_scaled
        GPU (vanta-app): SurfacePresenter::present -> wgpu surface
```

Details and non-claims are in
[specs/08-browser-shell.md](specs/08-browser-shell.md) and ADRs 0033–0036. The
network worker returns only `Send` fetched data; DOM/JS/layout/SQLite stay on
the UI thread. `vanta-browser` never depends on `winit` or `wgpu`; `vanta-app`
never parses HTML/CSS/JS or accesses SQLite directly. Unified event dispatch
uses the existing `vanta-dom` and `vanta-js` public hooks so one host event
path invokes both listener stores. The path has no process/site isolation yet;
chrome separation is draw order + clipping only.

## 6. Threading and process model (roadmap)

### Phase 1

- Single-threaded parsing. No global mutable state. The API is deterministic
  for a given input and option set.
- A `Document` is owned by its caller; it may be moved between threads when
  its types satisfy `Send`/`Sync` through normal Rust rules. No background
  workers exist in Phase 1.
- No process isolation is claimed in Phase 1.

### Phase 8 (implemented, window path compile/lint-only on this VM)

- **UI thread:** winit event loop (`ControlFlow::Wait`), `vanta-app` event
  mapping, `BrowserSession` (tabs, address-bar editing, chrome hit testing,
  event dispatch), DOM/JS/style/layout, SQLite calls, display-list composition,
  damage tracking, and `SurfacePresenter` calls. Wakeups come through a winit
  event-loop proxy and request a redraw only when state/damage changed.
- **One fetch worker thread:** owns `vanta-network::Client` and runs
  `PageLoader` document and resource fetch phases sequentially; results return
  via channels as `Send` data. There is no cancellation of an in-flight
  blocking fetch and no parallel worker pool yet.
- **Renderer:** `vanta-renderer::SurfacePresenter` owns the wgpu surface and
  presents the composed display list on the UI thread during
  `RedrawRequested`; day-to-day GPU calls and pixel output are unverified here.

### Planned
- **Network and task workers:** asynchronous resource loading, decoding, and
  parsing preparation. Results cross into document ownership through explicit
  messages and validation.
- **Renderer:** GPU work submitted from the main thread or a render worker,
  depending on Phase 5 measurements and platform constraints.
- **Site-isolated renderer processes:** Phase 9 goal. Different origins are
  placed in separate operating-system processes with brokered access to
  network, storage, and platform services. Cross-origin frames do not share an
  address space. A compromised content process must not directly read another
  origin's DOM, cookies, or memory.
- **Sandboxing:** content processes run with least privilege. Any platform
  sandbox or process-spawn mechanism requires its own security review and ADR.

Thread and process architecture will be chosen with measurements and security
review, not assumed here.

## 7. Memory and startup strategy

- **Arena DOM.** Nodes live in one `Vec` inside `Document`. Links use
  document-tagged `NodeId` values (`NonZeroU64`: owner id plus one-based
  arena index) with `Option<NodeId>` niche packing. `NodeId` and
  `Option<NodeId>` are 8 bytes; the owner tag rejects cross-document handles
  (ADR-0010). There is no per-node `Rc`, `RefCell`, or `Box`.
- **No intermediate DOM.** The tree builder creates DOM nodes directly. Tokens
  are transient.
- **Text coalescing.** Adjacent character tokens are appended to one text node
  where the tree-building algorithm inserts into the same place.
- **Input copy avoidance.** Preprocessing borrows the input when it is already
  normalized; it allocates only when BOM or CR/CRLF normalization requires it.
- **Bounded diagnostics.** Parse errors are typed and capped. Truncation is
  reported; it is never hidden.
- **Bounded node creation.** The parser has a node limit and stops with a
  recorded error if it is reached.
- **Zero third-party dependencies.** This reduces binary size, startup work,
  and supply-chain surface.
- **Future subsystems:** lazy GPU initialization, on-demand font and image
  decoding, per-origin storage handles, and no global caches created at
  startup. String interning or compression is introduced only with benchmark
  evidence.

## 8. Error handling policy

- **Untrusted input is recovered, not trusted.** Malformed HTML follows the
  WHATWG recovery rules. Recoverable parse errors are recorded as typed
  diagnostics with byte spans.
- **Every parse reports diagnostics.** APIs return the error list alongside
  the document. If the diagnostics cap is reached, the number of dropped
  errors is reported.
- **No silent failure.** If the node limit is hit, parsing stops early and the
  result records a fatal diagnostic; callers can see that the document is
  incomplete.
- **DOM mutations return `Result`.** Invalid mutations (missing nodes, cycles,
  wrong parent, self-insertion) fail without changing the tree.
- **No panics on untrusted input.** Parser and serializer code avoids
  `unwrap`/indexing on input-derived paths. Indexing is bounded or checked.
- **Allocation failure** remains a process-level abort, as in normal Rust.
- **Errors are specific.** Diagnostic codes are stable identifiers suitable
  for tests and tooling. Free-form text is not the contract.

## 9. Security architecture

Security is ranked first and is detailed in [SECURITY.md](SECURITY.md) and
[specs/10-security.md](specs/10-security.md).

- Memory safety is achieved with safe Rust. `unsafe` is forbidden without a
  documented review, and no `unsafe` block exists in Phase 1.
- HTML parsing treats input as hostile: bounded node count, bounded error
  storage, no external entity expansion, no network or file access, and no
  script execution.
- TLS verification is always enabled in `vanta-network` (rustls 0.23.49,
  `rustls-native-certs` or explicit trust anchors). There is no "insecure"
  browser switch, custom verifier, or verification-disabling API/flag. Tests
  use a real local CA trust path and assert failure for untrusted, mismatched,
  expired, and self-signed certificates.
- Phase 7 provides an in-memory cookie jar with Secure/HttpOnly/SameSite
  storage rules and an in-memory HTTP cache, but no CSP, CORS/same-origin
  enforcement, mixed-content policy, permissions, public-suffix list, or site
  isolation. Those remain Phase 9 (or later) work and are not claimed present.
- Network input is treated as untrusted: URL length, head/header/line/body/
  chunk counts, redirects, decompressed size, cache, cookie jar, and subresource
  counts are bounded, and failures return typed errors. Fuzzing of the HTTP
  parser and inflater and a RustSec/licence audit are still open.
- Parsing, layout, style, JavaScript, network, and renderer code never rely on
  hardcoded page results to appear compatible.
- Dependencies are minimized, documented, pinned, and reviewed for
  reachable vulnerabilities.

## 10. Failure modes

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Malformed or hostile HTML | Parse diagnostics; conformance and fuzz tests | Spec-aligned recovery; record errors; never panic on input |
| Pathological nesting or node explosion | Node limit diagnostic; memory benchmarks | Arena storage; explicit node cap; iterative serializer traversal |
| Tokenizer stall or loop | Tokenizer progress tests; fuzzing | Each state consumes input or changes state; EOF is absorbing |
| Duplicate attributes or broken tags | Typed diagnostics | First attribute wins; recovery per HTML rules |
| Invalid DOM mutation | `DomError` returned | Validate parent/reference/cycles/document rules before any link change |
| Foreign or unknown node handle | Document owner-id and bounds checks | Reject with `ForeignNode`/`UnknownNode`; checked HTML APIs report errors |
| Fragment parse or `innerHTML` failure | Fatal diagnostic / DOM error | Leave target document unchanged; return diagnostics/error |
| Event dispatch wrong order or cancellation | Event order/cancellation tests | Fixed path traversal and phase loops; passive/cancelable checks |
| Diagnostics memory growth | Reported dropped-error count | Cap recorded errors; count dropped errors |
| Input with CRLF/BOM | Preprocessing tests | Normalize before tokenization without corrupting offsets reported for normalized text |
| Existing-engine or oversized dependency | Dependency review and manifest inspection | ADR and `DEPENDENCIES.md` entry; reject engine crates |
| Unsafe code introduction | CI grep/deny policy and review | Forbidden unless reviewed; Phase 1 contains none |
| TLS verification bypass | Network tests and code review in Phase 7 | No bypass API; tests assert verification is enabled |
| GPU driver or surface failure | Error results from wgpu/winit; `SurfacePresenter` setup/present errors | `vanta-app` reports the error and exits; headless CPU path remains testable; never fakes content |
| Storage corruption or unsupported schema | SQLite `integrity_check`, `user_version`, typed `StorageError` | Leave profile untouched; disable storage for the session with a visible status notice; continue in memory |

## 11. Phase 1 through Phase 8 scope and known limits

Phase 1 covers HTML tokenization, parsing, DOM construction, error recovery,
and serialization. Phase 2 adds Rust-level DOM interfaces, traversal, checked
mutations, attributes/class list, document-tagged handles, HTML fragment
parsing with `innerHTML`/`outerHTML`, and the event dispatch foundation. Scope
and contracts are in [specs/01-html.md](specs/01-html.md) and
[specs/02-dom.md](specs/02-dom.md), with ADRs 0010–0013.

Phase 3 adds CSS Syntax tokenization/parsing, a Selectors Level 4 subset with
matching, an `@media` subset, cascade/inheritance/computed styles, and an
optional UA stylesheet as data. Phase 4 extended the property set from 30 to
53 longhands (adding layout-needed box/position/overflow/flex/alignment/gap/
z-index/white-space/line-height properties and shorthands) and adds the
`vanta-layout` crate for the documented layout scope: box model/box tree,
block flow and margin collapsing, inline formatting and line breaking through
`FontMetrics` (`SimpleFontMetrics` for tests), relative/absolute/fixed
positioning, flexbox for the supported flex properties, overflow/clipping/
scroll extents and offsets, and basic paint order. `display: grid` is laid out
with block fallback and `UnsupportedDisplayGrid`; `position: sticky` stays in
normal flow with `UnsupportedPositionSticky`. Scope and contracts are in
[specs/03-css-style.md](specs/03-css-style.md),
[specs/04-layout.md](specs/04-layout.md), ADR-0014 through ADR-0017, and
ADR-0018 through ADR-0021.

Verification (2026-12-16): 225 workspace tests pass, 0 failed, 0 ignored
(including 11 `vanta-renderer` unit tests, 8 Phase 5 integration tests, 17
network tests, 7 loader tests, 7 TLS tests, and one network cache unit test);
the external WPT tree-construction probe reports 1973 total, 1963 passed, 10
failed, and 0 skipped fragment tests (full documents 1757/1767, fragments
206/206); the external CSS parsing probe reports 277 total, 277 passed, 0
failed across 9 files with 14 files skipped for printed reasons. Benchmark
numbers for HTML/DOM, CSS/style, layout, and the Phase 5 CPU reference
rasterizer are in [PERFORMANCE.md](PERFORMANCE.md). The wgpu headless and
winit window paths compile and pass clippy, but were not executed on the
build VM (no GPU adapter, no display server; ADR-0027).

Known limits:

- Input is a caller-decoded UTF-8 `&str`. Byte decoding, encoding sniffing,
  charset handling, and streaming network input are not implemented.
- No script execution or Web IDL bindings. The scripting flag only selects
  `<noscript>` parsing behavior. Scripted WPT cases cannot pass without
  JavaScript.
- DOM interfaces are Rust views plus `Document` mutators, not JavaScript
  objects. Live collections, selectors, shadow DOM, custom elements, mutation
  observers, ranges, `insertAdjacentHTML`, and `document.write` are not present.
- Events are a foundation only: no event loop/timers, predefined UI events,
  default actions, inline handlers, or shadow-DOM retargeting (`composed` is
  stored but has no retargeting effect).
- Processing instructions and folded select parsing follow the WHATWG live
  specification snapshot reviewed on 2026-12-16; other engines/tests may differ
  on experimental features such as `<selectedcontent>`.
- Removed nodes keep their slots and IDs are never reused while the document
  lives; there is no generational reclamation. Handles from another document
  are rejected (`ForeignNode`). Legacy `serialize_node` still returns an empty
  string for unknown handles; checked serializers report errors.
- Serialization and `innerHTML`/`outerHTML` produce HTML text from a DOM
  subtree. They are not sanitizers and guarantee no security property about
  serialized output. Doctypes serialize name-only, and `noscript` text is
  serialized raw without a scripting flag.
- CSS support is the documented subset only: 53 longhand properties and
  listed shorthands, 22 named colors plus hex/rgb/hsl forms, limited `@media`,
  and a selector subset without namespaces/pseudo-elements. Full color
  spaces, `calc()`, cascade layers, animations, custom properties,
  invalidation caching, and exact nested-block token spans are not present.
  See [KNOWN_GAPS.md](KNOWN_GAPS.md).
- Layout support is the documented Phase 4–17 scope. Common CSS grid
  (`px`/`%`/`auto`/`fr`, `min-content`/`max-content`/`fit-content()`,
  `minmax`, dense packing) and sticky clamping within nested scroll containers
  are implemented; inline boxes split around block descendants. Inline
  formatting has no bidi/shaping/justify expansion; flex lacks min/max sizes,
  aspect-ratio,
  baseline alignment, and auto-height column wrapping; absolute auto margins
  are not distributed; deep-tree traversal is recursive; no incremental
  relayout or layout conformance suite exists. Full details are in
  [KNOWN_GAPS.md](KNOWN_GAPS.md).
- Style computation currently recomputes all connected elements on each call
  and does not style detached nodes or template contents.
- Renderer support is the documented Phase 5 scope only: CPU reference
  rasterization (only paint path executed here), basic paint order from
  layout, axis-aligned clipping and source-over alpha, 5×7 bitmap ASCII text
  with non-ASCII not drawn/counted, PNG subset images without loading,
  conservative dirty regions on the CPU path, and compile/lint-verified wgpu
  headless + winit window paths that could not run on the build VM. Full
  details are in [KNOWN_GAPS.md](KNOWN_GAPS.md) and
  [specs/05-renderer.md](specs/05-renderer.md).
- `vanta-js` implements the documented Phase 6 JavaScript subset only (no
  classes, generators, async/await, templates, regex literals, destructuring,
  `for...in`, BigInt, GC, test262 runner, or unified DOM/JS event listener
  system); see `specs/06-javascript.md` and `KNOWN_GAPS.md`.
- `vanta-network` and `vanta-loader` implement the documented Phase 7 subset
  only: HTTP/1.1 (no HTTP/2/3), strict HTTP(S) URL subset (no IDNA/WHATWG
  conformance), in-memory cookies/cache, UTF-8-only text decoding, sequential
  loader with no defer/async/module/import/image/font support, and no
  same-origin/CORS/CSP/mixed-content policy. No TLS insecure mode exists; no
  revocation/CT/ECH/PQ TLS is implemented. See `specs/07-networking.md` and
  `KNOWN_GAPS.md`. Phase 8 adds a single-process browser shell and SQLite history/session
  persistence only; Phase 9 items (permissions, CSP, sandboxing, site/process
  isolation) and additional browser features (bookmarks, downloads, settings,
  private profiles, richer UI) are not present.
- Character encoding errors are not repaired by the HTML parser because input
  is already Unicode text.

Phase 8 adds the browser shell and narrow storage: `vanta-storage` (SQLite
schema v1 with only browsing history and session tabs, bundled `rusqlite`),
`vanta-browser` (toolkit-independent `BrowserSession`, tabs, URL history,
back/forward/reload, address-bar editing, first-party chrome model/composition,
loading indicator, trusted error pages, unified host event dispatch, damage,
and headless CPU paint), and `vanta-app` plus the `vanta` binary (winit event
loop/input mapping and `SurfacePresenter`). The window/GPU presentation path
compiled and passed clippy but was not run on the display-less build VM;
headless behavior, local HTTP/TLS-failure paths, and SQLite persistence were
tested. Phase 8 leaves bookmarks, downloads, private profiles, settings/history
UI, devtools panels, in-flight network cancellation, images/fonts, favicon/
icons, IME composition, accessibility, CSP/sandbox/site isolation, and
idle-CPU/memory measurements unimplemented or unmeasured; see
[specs/08-browser-shell.md](specs/08-browser-shell.md) and
[KNOWN_GAPS.md](KNOWN_GAPS.md).

All known gaps and the classification of the remaining probe failures are
tracked in [KNOWN_GAPS.md](KNOWN_GAPS.md).


## Phase 10 assets path (implemented)

- `vanta-renderer` owns first-party image decoders (`png.rs`, `jpeg.rs`,
  `gif.rs`, `svg.rs`, `webp.rs`), `decode_image`/`sniff_image_format`,
  `ImageTable` intrinsic sizes/backgrounds, `FontStore`, and CPU rasterization
  of decoded images, backgrounds, and web-font glyphs. WebP validates the
  container; Phase 15 decodes lossy VP8 WebP and Phase 17 decodes VP8L
  lossless WebP and VP8L-compressed alpha; animation remains `Unsupported`.
- `vanta-font` is a new safe-Rust crate for TTF/OTF/WOFF parsing, cmap/metrics,
  glyph outlines, and coverage rasterization; it depends on `vanta-network`
  only for `zlib_decompress` (WOFF tables).
- `vanta-style` parses `@import`, `@font-face`, `object-fit`,
  `background-image`, `background-size`, and `background-repeat`.
- `vanta-layout` adds `LayoutBox.alt`, HTML `width`/`height` attributes on
  `<img>`, and `layout_document_with_media` for intrinsic image sizing.
- `vanta-loader` plans image/font/preload fetches, expands external stylesheet
  `@import`/`@font-face`/background dependencies in a second fetch round, and
  returns `LoadedPage.images`/`fonts`/`preloaded_fonts` after the existing
  CSP/CORS/mixed-content checks.
- `vanta-browser` decodes assets into per-page `ImageStore`/`FontStore`, feeds
  `PageFontMetrics` into layout, builds image tables per rebuild, and paints
  with the active page's stores.
- Known limits: WebP pixels, WOFF2/CFF2, complex shaping, inline-`<style>`
  `@font-face`/`@import` fetching, and full CSS remain gaps.

## Phase 11 chrome and default fonts (implemented)

- `vanta-font::bundled` embeds OFL Space Grotesk (Regular/Medium/Bold) and
  JetBrains Mono (Regular/Medium) from `assets/fonts/` with `include_bytes!`
  and per-face `OnceLock` caches; licence files are committed beside them and
  no runtime disk read occurs.
- `vanta-renderer::FontStore::with_bundled_defaults()` installs embedded sans
  and mono faces without counting them as loaded web fonts; named web fonts
  win, unmatched named/generic families fall back to the embedded defaults,
  and the bitmap font remains the last resort. The CPU and GPU text paths use
  the selected `FontFace` glyphs and real advances. `PageView` and
  `BrowserSession` use the bundled defaults; the UA stylesheet selects Space
  Grotesk for `html` and JetBrains Mono for monospace elements.
- `vanta-browser/src/theme.rs` owns all chrome colour, type, spacing, radius
  and motion tokens plus contrast helpers. `compose.rs` (with
  `chrome_bars.rs` and `chrome_paint.rs`) paints the brand rail with orange `V` + ink `ANTA`,
  rounded tab strip, close/new-tab controls, transport/reload icons, rounded
  address field with connection state and focus ring, orange loading bar, dark
  new-tab page, and dark error pages with category, what-happened,
  what-to-do, Retry button and F5 hint. All chrome text uses real font runs.
- `vanta-headless` renders full-window PNGs and adds `--capture loading`,
  `--focus-address`, and `--extra-new-tab`. Phase 11 screenshots for four real
  sites (plain and web-font), the error page, and the loading state are in
  `docs/screenshots/`; the token audit and rationale are in
  [CHROME_DESIGN.md](CHROME_DESIGN.md).
- Verification boundary remains: the CPU headless rasterizer produced and
  inspected the screenshots; the winit/GPU window path compiles and passes
  clippy but was **not executed** on the display-less, adapter-less VM.
