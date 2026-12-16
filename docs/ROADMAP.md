# VANTA Roadmap

Status date: 2026-12-16.

VANTA is an independent browser engine written from scratch in Rust. It does not use Chromium, CEF, WebKit, Blink, Gecko, Servo, Electron, Tauri, or any other browser engine as a foundation. General-purpose libraries are allowed only when they do not replace a core browser-engine subsystem, and every dependency must pass the policy in [DEPENDENCIES.md](DEPENDENCIES.md).

## Status legend

- **Complete** — deliverables exist, tests pass, limitations are documented.
- **In progress** — work has started and the current scope is not finished.
- **Planned** — not started. No compatibility or performance claim exists yet.
- **Deferred** — explicitly outside the current phase. Recorded so it is not mistaken for done.

## Phase status at a glance

| Phase | Name | Status | Notes |
|---|---|---|---|
| 0 | Research and architecture | Complete | Architecture, subsystem specifications, ADRs, dependency evaluation, testing, performance, security, roadmap, and Phase 1 plan are written. |
| 1 | HTML | Complete for the documented scope | HTML tokenizer, tree construction, error recovery, and serializer in `vanta-core`, `vanta-dom`, and `vanta-html`, with zero external dependencies. Fragment parsing was closed in Phase 2; encoding sniffing remains deferred. |
| 2 | DOM | Complete for the documented scope | Rust-level DOM interfaces, traversal, checked mutations, attributes/class list, document-tagged `NodeId` rejection, event foundation, and HTML fragment parsing with `innerHTML`/`outerHTML`. JS bindings, live collections, selectors, and shadow DOM remain later work. |
| 3 | CSS | Complete for the documented scope | Custom CSS Syntax 3 tokenizer/parser and An+B, Selectors 4 subset with matching against Phase 2 DOM, `@media` subset, cascade/inheritance/CSS-wide keywords, and 53 computed longhands with shorthands (30 core plus 23 layout properties added in Phase 4). Known gaps are listed in `docs/KNOWN_GAPS.md`. |
| 4 | Layout | Complete for the documented scope | `vanta-layout`: box model/box tree, block flow and margin collapsing, inline formatting/line breaking/white-space with pluggable `FontMetrics`, relative/absolute/fixed positioning and basic z-order, flexbox for the supported flex property set, overflow/scrolling/clipping, diagnostics, tests, snapshot, and benchmarks. Grid layout and sticky positioning are explicit known gaps. |
| 5 | Rendering | Complete for the documented scope; GPU/window runtime unverified on the build VM | `vanta-renderer`: display list from layout, CPU reference rasterizer, first-party 5×7 ASCII bitmap text, first-party PNG/DEFLATE decoder, axis-aligned clipping, source-over alpha, basic z-order paint, dirty-region repaint, wgpu headless + winit window paths (compile/lint verified; no adapter/display existed to execute them), tests, fixtures, benchmarks, ADRs. Gaps in `docs/KNOWN_GAPS.md`. |
| 6 | JavaScript | Complete for the documented subset | `vanta-js`: custom tokenizer, spanned parser/AST with early errors, tree-walking interpreter, objects/prototypes/closures, exceptions with stack traces, selected built-ins, DOM bindings over Phase 2 DOM, deterministic microtask/timer event loop. Explicit gaps (classes, generators, async/await, templates, regex, destructuring, `for...in`, BigInt, GC, test262, page-load wiring) are in `docs/KNOWN_GAPS.md`. |
| 7 | Networking | Complete for the documented scope | `vanta-network`: first-party URL subset, HTTP/1.1 client, redirects, in-memory cookies/cache, gzip/deflate, keep-alive, limits/timeouts, typed errors; rustls TLS 1.2/1.3 with mandatory verification and OS/explicit trust roots; `vanta-loader` for document/stylesheet/script loading and page-load script execution. HTTP/2/3, streaming, same-origin/CORS/CSP, persistence, and conformance/fuzzing are explicit gaps in `docs/KNOWN_GAPS.md`. |
| 8 | Browser | Complete for the documented Phase 8 scope; window/GPU runtime unverified on the build VM | `vanta-storage` (SQLite history + session tabs only), `vanta-browser` (tabs, address bar, navigation, back/forward/reload, loading indicator, plain error pages, unified host events, headless CPU paint), `vanta-app` + `vanta` binary (winit event loop/input, `SurfacePresenter`). Window compiled/linted but not run (no display/adapter); no bookmarks, downloads, private profiles, settings/history UI, or diagnostics panels. See `docs/specs/08-browser-shell.md` and `docs/KNOWN_GAPS.md`. |
| 9 | Security and compatibility | Implemented for the documented scope; isolation/sandbox not delivered | `vanta-security` (CSP subset, CORS/same-origin, mixed content, secure contexts), SameSite/PSL cookies, cache privacy, request/URL/framing hardening, JS step budget, layout depth limit, origin Web Storage (SQLite v2), dependency audit/deny and fuzz targets, headless real-page run and compatibility report. No sandbox/site-isolated processes, permissions UI, or JS Fetch/XHR; window/GPU unverified. See `docs/specs/09-security-and-real-sites.md`, ADR-0037–0040, `docs/SECURITY_REVIEW_PHASE9.md`. |
| 10 | Images and fonts | Complete for the documented scope | First-party baseline JPEG, GIF first-frame, SVG-for-`<img>`, WebP container validation with honest rejection; `<img>` intrinsic/width/height/alt/object-fit and background-image layout/paint; new `vanta-font` TTF/OTF/WOFF parser/rasterizer with built-in fallback; external CSS `@import`/`@font-face`/background fetching through loader/CSP/CORS/mixed-content; fuzz targets, benchmarks, and seven-site headless run with PNGs in `docs/compat/phase10/`. Gaps: WebP pixels, WOFF2/CFF2, complex shaping, inline-`<style>` asset fetching. See `docs/specs/10-assets.md`, ADR-0041/0042, `docs/COMPATIBILITY_PHASE10.md`. |

## Dependency graph

```text
Phase 0 (architecture, standards, threats, benchmarks)
   |
   v
Phase 1 (HTML + minimal arena DOM)
   |
   v
Phase 2 (DOM interfaces, mutations, event foundation)
   |------------------------------+
   v                              v
Phase 3 (CSS + style)         Phase 6 (JavaScript core)
   |                              |
   v                              |
Phase 4 (Layout)                  |
   |                              |
   v                              |
Phase 5 (Rendering)               |
   |                              |
   |      Phase 7 (Networking) <--+--- URL/HTTP/TLS can start after Phase 0;
   |      Phase 8 storage prereq  |    integration needs DOM and browser shell
   |                              |
   +-----------+------------------+
               v
Phase 8 (Browser shell: needs rendering, JS, networking, storage)
               |
               v
Phase 9 (Isolation hardening, CSP, permissions, conformance, malicious content)
               |
               v
Phase 10 (Images, fonts, @import, asset loading; follow-on round)
```

Parallel tracks and hard edges:

- **Phase 1 does not depend on Phase 3–9.** HTML parsing, the minimal DOM arena, error recovery, and serialization need no CSS, layout, JavaScript, or network code.
- **Phase 2 depends on Phase 1.** DOM interfaces sit on the arena tree created by the HTML parser.
- **Phase 3 depends on Phases 1 and 2.** Style calculation consumes parsed elements and attributes and produces computed styles attached to DOM nodes.
- **Phase 4 depends on Phase 3.** Layout consumes the styled box tree and style values. It must not re-parse HTML or CSS.
- **Phase 5 depends on Phase 4's display-list contract.** GPU initialization and window creation can be prototyped in parallel with late Phase 4, but visual output needs layout fragments. Rendering does not parse HTML or CSS.
- **Phase 6 core depends on Phase 2.** The lexer, parser, interpreter, and object model can be built in parallel with Phases 3–5. DOM bindings and the event loop hook into Phase 2 and, later, Phases 7 and 8.
- **Phase 7 can start after Phase 0** for URL, DNS, HTTP, and TLS work because URL and network parsing need only shared core types. Resource loading into the engine depends on Phases 2, 5, and 6; cookies and caching feed Phase 8. Storage work for history/bookmarks/settings can start once Phase 8 data requirements are fixed.
- **Phase 8 depends on Phases 4, 5, 6, and 7 plus storage.** The browser shell composes engine subsystems and must not bypass their public interfaces.
- **Phase 9 depends on all earlier phases** for end-to-end security testing. Threat modeling, resource limits, and dependency review start in Phase 0 and continue in every phase.

## Critical path

`Phase 0 -> Phase 1 -> Phase 2 -> Phase 3 -> Phase 4 -> Phase 5 -> Phase 8 -> Phase 9`

JavaScript (Phase 6) and networking (Phase 7) are the main parallel tracks. They shorten the calendar but do not remove the dependency of Phase 8 on them. A delay in Phase 2 or Phase 3 delays layout and rendering. A delay in Phase 7 delays real navigation but does not block local HTML-to-render work.

## Phase 0 — Research and architecture

**Status:** Complete.

**Goal:** Define boundaries, contracts, quality rules, and plans before implementation grows.

**Prerequisites:** Owner brief and hard limits.

**Deliverables**

- `docs/ARCHITECTURE.md`, subsystem specifications in `docs/specs/`, and ADRs in `docs/ADR/`.
- `docs/DEPENDENCIES.md`, `docs/TESTING.md`, `docs/PERFORMANCE.md`, `docs/SECURITY.md`, `docs/STANDARDS.md`, and `docs/ROADMAP.md`.
- `docs/PHASE1_PLAN.md` and `docs/plans/phase-1.json`.
- `AGENTS.md` coordination rules, repository structure, and MIT license.

**Exit criteria:** Every proposed subsystem has owner, interface, failure modes, standards reference, and test/benchmark expectations. Major decisions have ADRs with alternatives and tradeoffs. Phase 1 has a dependency-ordered plan with acceptance criteria and verification commands.

**Standards:** WHATWG HTML, DOM, Encoding, URL, Fetch, Infra; CSS specifications; ECMA-262; RFC 9110–9114, RFC 8446, RFC 6265bis. See [STANDARDS.md](STANDARDS.md).

**Risks and mitigations**

- Scope explosion: keep a phase DAG, write non-goals, and refuse claims without evidence.
- Accidental engine reuse: dependency allow-list; explicit rejection of engine crates in [DEPENDENCIES.md](DEPENDENCIES.md).
- Unclear ownership: one crate owner per subsystem, documented interfaces in [ARCHITECTURE.md](ARCHITECTURE.md).

## Phase 1 — HTML

**Status:** Complete for the documented Phase 1 scope. Deferred items are listed below and in [PHASE1_PLAN.md](PHASE1_PLAN.md).

**Goal:** Turn an HTML input string into a correct tree under the documented scope, recover from malformed input with recorded parse errors, and serialize a tree back to HTML.

**Prerequisites:** Phase 0.

**Deliverables**

- Workspace with zero external dependencies: `vanta-core`, `vanta-dom`, `vanta-html`, and a thin root facade.
- `vanta-core`: byte spans and source locations shared by diagnostics.
- `vanta-dom`: compact arena tree with element, text, comment, doctype, processing-instruction, document, and fragment nodes; parent/child/sibling links; namespaced attributes; template contents; insert, append, remove, move, and clone operations; quirks mode.
- `vanta-html` tokenizer: input preprocessing (BOM removal and newline normalization), data/RCDATA/RAWTEXT/script-data/plaintext states, tags, attributes with duplicate detection, comments, DOCTYPE, processing instructions, CDATA gating in foreign content, and named/numeric character references using a generated WHATWG named-reference table.
- `vanta-html` tree builder: WHATWG insertion-mode state machine for HTML documents (reviewed 2026-12-16), including implied `html`/`head`/`body`, quirks-mode classification, text-mode elements, active formatting elements and the adoption agency algorithm, table insertion modes with foster parenting, current in-body select rules (no separate `in select` modes), template insertion modes, frameset modes, processing-instruction insertion, and foreign content (SVG/MathML) with attribute namespaces.
- Error recovery: parsing continues where the standard requires it. Tokenizer and tree-builder errors are reported as typed `ParseError` records with byte spans. The error list has a cap; dropped errors are counted, not hidden.
- Serializer: `serialize_document` and `serialize_node`; void elements, raw-text elements, qualified attributes, text escaping, comments, processing instructions, name-only doctypes, and template contents, using an explicit work stack.
- Unit tests, workspace integration tests with fixtures, a development-only external WPT tree-construction probe (`tools/tree_construction_probe.py`), and a reproducible benchmark harness (`cargo bench --bench phase1`). Measured numbers are recorded in [PERFORMANCE.md](PERFORMANCE.md); probe results and known failures are in [KNOWN_GAPS.md](KNOWN_GAPS.md).

**Explicitly deferred from Phase 1**

- Fragment parsing (`innerHTML`/`outerHTML` contexts and context-element algorithms). **Closed in Phase 2** (206/206 fragment WPT probe cases pass).
- Character-encoding sniffing and decoding from bytes. Phase 1 accepts an already-decoded `&str`.
- Streaming/incremental parsing of a network byte stream.
- Script execution. The scripting flag is a parse option that affects `<noscript>` handling only.
- Full DOM API surfaces (Phase 2). The Phase 1 DOM is an arena and construction API; Phase 2 added Rust-level interfaces, mutations, events foundation, and fragment parsing.
- Full html5lib-tests or WPT conformance claims. Initially a dev-only tree-construction probe measured 1973 cases: 1757 passed, 10 failed, 206 fragment skips. Phase 2 enabled the fragment cases: 1963 passed, 10 failed, 0 skipped (fragments 206/206); see [KNOWN_GAPS.md](KNOWN_GAPS.md). Full runners are wired in later phases.
- `<selectedcontent>` experimental select behavior absent from the reviewed live parsing specification.

**Exit criteria:** Workspace builds in debug and release. All unit and integration tests pass. Tokenizer, tree-builder, error-recovery, and serializer behaviors in the Phase 1 plan have tests. Errors are observable. Benchmark method and baseline numbers exist. No external browser engine or runtime dependency exists. Known gaps are listed instead of hidden.

**Standards:** WHATWG HTML (tokenizer, tree construction, serialization, named character references), WHATWG Infra where shared. See [STANDARDS.md](STANDARDS.md) for the exact scope and limitations.

**Risks and mitigations**

- Parser edge cases: spec-aligned state machines, typed error codes, fixtures for malformed input, and an external WPT probe with recorded known failures.
- Deep or malformed input causing memory or stack problems: arena storage, explicit work-stack serialization, node and error caps, and error counts for dropped diagnostics.
- Silent divergence from the standard: document limitations in [KNOWN_GAPS.md](KNOWN_GAPS.md), keep error codes visible, and avoid full conformance claims beyond measured probe results.
- Scope creep into CSS/JS: enforce crate dependency direction; `vanta-html` depends only on `vanta-core` and `vanta-dom`.

## Phase 2 — DOM

**Status:** Complete for the documented scope (2026-12-16). Later browser-facing layers remain planned.

**Goal:** Provide web-facing DOM interfaces and tree mutation semantics on top of the Phase 1 arena, plus the event foundation needed by CSS selectors and JavaScript.

**Prerequisites:** Phase 1.

**Delivered**

- Rust-level read views `Node`, `Element`, `Text`, `Comment`, `DocumentType`, `DocumentFragment`, and `ProcessingInstructionView`, with parent/child/sibling/element-sibling/ancestor/descendant traversal iterators, node creation, document metadata (URL, ready state, quirks mode, title), and template contents.
- Checked mutation operations: append, insert before, replace, remove, detach, shallow/deep clone, cross-document import, `DocumentFragment` insertion/replacement, text content, attribute operations, and `ClassList`.
- Document-tagged 8-byte `NodeId` handles that reject handles from another document (`ForeignNode`) across DOM, serializer, event, fragment, and HTML mutation APIs.
- HTML fragment parsing with `FragmentContext` and context element rules in `vanta-html`, plus `innerHTML`/`outerHTML` getters/setters, template contents handling, recoverable diagnostics, and atomic failure behavior. All 206 fragment WPT probe cases are enabled and pass.
- Event foundation: `Event`, `EventInit`, `EventPhase`, listener ids/options (`capture`, `once`, `passive`), capture/target/bubble dispatch order, stopping, cancellation, and removal. No event loop or timers yet.
- DOM errors mapped to standard DOMException names for later JavaScript bindings.

**Exit criteria met:** DOM tree and mutation tests pass, including hierarchy, cycle, fragment, and cross-document handle rejection; events dispatch in the correct order; no JavaScript engine is required.

**Deferred beyond Phase 2:** Web IDL/JavaScript bindings, live `NodeList`/`HTMLCollection`, selectors (Phase 3), shadow DOM, custom elements, mutation observers, ranges, `insertAdjacentHTML`, `document.write`, predefined UI events, default actions, retargeting, and event loop/timers.

**Standards:** WHATWG DOM Living Standard, WHATWG HTML document interfaces, WHATWG Infra.

**Risks and mitigations**

- Interface/arena impedance mismatch: keep the arena private behind DOM handles; expose stable IDs only through engine-internal APIs.
- Mutation complexity and memory leaks: use arena ownership and explicit remove semantics; test detached subtrees.
- Scope creep into selectors or JS: CSS and JS adapters belong to Phases 3 and 6.

## Phase 3 — CSS

**Status:** Complete for the documented scope (2026-12-16). Later CSS features remain deferred and are tracked in [KNOWN_GAPS.md](KNOWN_GAPS.md).

**Goal:** Parse CSS and compute cascaded, inherited, and computed styles for DOM elements.

**Prerequisites:** Phases 1 and 2.

**Delivered**

- `vanta-css`: custom CSS Syntax Level 3 preprocessing, tokenizer, component values, stylesheet/rule/declaration/at-rule/block-contents parsers, An+B parser, selector parser, specificity, and DOM matching, with no third-party dependencies and bounded diagnostics/spans.
- Selector subset: type/universal/class/ID, attributes (`=`, `~=`, `|=`, `^=`, `$=`, `*=`, `i`/`s`), descendant/child/next-sibling/subsequent-sibling combinators, dynamic `:hover`/`:focus`/`:active`/`:visited` via explicit `MatchContext`, structural `:root`/`:empty`/child/type `:nth-*` and `:first-*`/`:last-*`/`:only-*`, logical `:not()`/`:is()`/`:where()`, and `:disabled`/`:enabled`/`:checked`/`:link`/`:any-link`; Selectors Level 4 specificity; default match visit budget 1,000,000 and selector depth cap 32.
- `vanta-style`: `@media` subset (type/`not`/`only`/comma OR/`and` with width/height min/max/equality and orientation) flattened into style rules; other at-rules parsed by syntax and skipped with `UnsupportedAtRule`; bounded style diagnostics.
- Cascade: UA/user/author normal and important order, inline styles as author inline, specificity, source order; inheritance and `inherit`/`initial`/`unset`; computed values for 53 longhands (the original 30 core properties plus Phase 4 layout properties: box-sizing, position/inset, overflow, flex properties, gaps, order, z-index, white-space, line-height) plus shorthands `margin`, `padding`, `border`, `border-width/style/color`, per-side border shorthands, `inset`, `overflow`, `flex`, `flex-flow`, and `gap`. No stub properties.
- Optional user-agent stylesheet as data (`DEFAULT_USER_AGENT_CSS`/`default_user_agent_stylesheet()`), `display: none` layout-exclusion marking, connected-tree iterative computation, and automatic recomputation after DOM mutations.
- Tests: `tests/css_tokenizer.rs` (8), `tests/css_parser.rs` (6), `tests/css_selectors.rs` (7), `tests/css_style.rs` (13). Development probe against external `css-parsing-tests` JSON fixtures via `examples/dump_css` + `tools/css_parsing_probe.py`: **277/277 passed, 0 failed across 9 files**, with 14 files skipped for printed reasons (byte-encoding stylesheets and CSS Color 3/4/5 files). Benchmarks: `cargo bench --bench phase3` with measured numbers in [PERFORMANCE.md](PERFORMANCE.md).

**Explicitly deferred from Phase 3**

- Full CSS Color named-color table and CSS Color 4/5 spaces/functions (`lab`/`lch`/`oklab`/`oklch`/`hwb`/`color()`); `font-style: oblique`; `calc()`/`min()`/`max()`/`clamp()`; `revert`/`revert-layer`.
- Cascade layers, animations/transitions, custom properties, selector namespaces, column combinator, pseudo-elements, `:nth-child(... of ...)`, live form state, fieldset legend exception, and element-level invalidation caching.
- `@supports`, `@import`, `@font-face`, `@keyframes`, `@layer`, `@container`, `@scope`, `@charset`, `@namespace` application; unknown media features skip the entire `@media` rule conservatively.
- Byte/streaming stylesheet input, `querySelector`/`querySelectorAll` script APIs, and exact per-token spans inside nested at-rule blocks.

**Exit criteria met:** For the documented property set, stylesheets + DOM produce computed styles matching the documented cascade rules in tests. Unsupported properties, values, selectors, and at-rules are reported as diagnostics/errors and not treated as success. No layout or rendering code exists in the style engine.

**Standards:** CSS Syntax Level 3, Selectors Level 4 (implemented subset documented in ADR-0015), CSS Cascading and Inheritance, CSS Values and Units, CSS Color (documented subset), CSS Media Queries (subset), CSS Display/Box Model/Text/Fonts for the supported properties. ADR-0014 through ADR-0017 record the decisions.

## Phase 4 — Layout

**Status:** Complete for the documented scope (2026-12-16). Grid layout and sticky positioning are explicit known gaps tracked in [KNOWN_GAPS.md](KNOWN_GAPS.md).

**Goal:** Convert styled DOM into a geometry tree and produce the display-list input without rendering.

**Prerequisites:** Phase 3 (and Phase 2 DOM).

**Delivered**

- `vanta-layout` (zero third-party dependencies, `#![forbid(unsafe_code)]`): `LayoutTree`/`LayoutBox` arena, `Point`/`Size`/`Edges`/`Rect` geometry, DOM+style box-tree construction with anonymous block wrapping for inline runs, root/out-of-flow blockification, and text/anonymous style normalization.
- Box model: content/padding/border/margin, `content-box` and `border-box`, percentages resolved against containing blocks where defined, auto widths, horizontal auto-margin centering, and definite-height percentage rules.
- Block formatting: normal block flow, auto heights, sibling and parent/first/last-child margin collapsing, negative-margin collapse formula, empty-block collapse-through, and BFC boundaries.
- Inline formatting: line boxes, inline elements with horizontal edges, atomic inline-blocks, greedy line breaking, `white-space: normal/nowrap/pre/pre-wrap/pre-line`, text alignment (justify falls back to start with diagnostic), and pluggable `FontMetrics` with built-in deterministic `SimpleFontMetrics`.
- Positioning: relative visual offsets, absolute/fixed containing blocks, inset and opposite-inset stretch, static-position fallback, viewport fixed positioning, basic stacking contexts/z-index paint order. Sticky is parsed/computed but emits `UnsupportedPositionSticky` and stays in normal flow.
- Flexbox: direction, wrap, justify-content, align-items/align-self, align-content, grow, shrink, basis, order, gaps, auto margins, and reversal for the full flex property set in `vanta-style`; column wrap with auto height is disabled; min/max sizes and aspect-ratio are not in the style set.
- Grid: `display: grid` builds `GridFallback` and emits `UnsupportedDisplayGrid`; laid out as a block container. Grid tracks/placement/alignment are not implemented.
- Overflow and scrolling: scrollable overflow extents, padding-box clipping, `overflow: visible/hidden/clip/scroll/auto`, clamped caller-supplied scroll offsets by `NodeId`, fixed-subtree scroll exclusion, and scroll metrics.
- Diagnostics: `unsupported-display-grid`, `unsupported-position-sticky`, `unsupported-text-align-justify`, `unsupported-block-inside-inline`; typed `LayoutError::MissingStyle`/`MissingBox`.
- Tests: `tests/layout_phase4.rs` (9 tests) covering box sizing/auto margins, block margin collapsing, line breaking/white-space/alignment, relative/absolute/fixed positioning and z-order, flex row/column/wrap/grow/shrink/order/gaps/reverse/auto margins, overflow/clipping/scroll offsets, grid/sticky diagnostics/fallback, and a golden box-tree snapshot test.
- Benchmarks: `benches/phase4.rs` on the same tiny, medium, and inline-only fixtures as the Phase 3 style benchmarks, with precomputed style trees. Measured numbers in [PERFORMANCE.md](PERFORMANCE.md).
- Docs: layout spec, ADR-0018 through ADR-0021, updated architecture/known gaps/testing/standards/security/dependency docs.

**Explicitly deferred / known gaps**

- Grid layout (explicit `UnsupportedDisplayGrid` + block fallback), sticky positioning (explicit `UnsupportedPositionSticky` + normal flow).
- Floats/clearance, min/max sizes, aspect-ratio, bidi/shaping, vertical-align, inline vertical edges in line height, justify expansion, flex baseline/safe alignment/percentage gaps, absolute auto-margin distribution, scrollbars, full CSS stacking order, incremental relayout, recursive-depth limits, and finite-value saturation. See [KNOWN_GAPS.md](KNOWN_GAPS.md).

**Exit criteria met:** Documented layout cases produce expected geometry in tests with deterministic metrics; unsupported grid/sticky/justify/block-inline cases are reported as diagnostics rather than fake support; layout never parses HTML/CSS/JS; text measurement is abstracted behind `FontMetrics` and does not depend on GPU or system fonts.

**Standards:** CSS Box Model, CSS Display, CSS Inline Layout, CSS Text, CSS Positioning, CSS Flexbox, CSS Overflow for the documented subset; CSS Grid is a known gap.

**Risks and mitigations**

- Deep trees and cycles: DOM acyclicity is enforced by Phase 2; layout traversal is still recursive and an explicit depth/stack guard is future work.
- Font metrics: `FontMetrics` isolates metrics; real shaping/font parsing is deferred to Phase 5.
- Extreme numeric values: CSS parsing is finite-aware but layout sums are not saturation-clamped yet; tracked as a gap.

## Phase 5 — Rendering

**Status:** Complete for the documented scope (2026-12-16). The CPU reference
pipeline and pixel tests run headlessly; the wgpu headless and winit window
paths compile and pass clippy, but were not executed on the build VM because
it had no GPU adapter and no display server (ADR-0027).

**Goal:** Display layout output using wgpu and winit with low idle CPU and bounded memory.

**Prerequisites:** Phase 4 display-list contract; wgpu/winit dependency review. Early GPU/window bring-up may run in parallel with late Phase 4.

**Delivered**

- `crates/vanta-renderer` (`#![forbid(unsafe_code)]`): display list (`FillRect`, `Border`, `TextRun`, `Image`, `PushClip`/`PopClip`), CPU reference rasterizer (`Canvas::paint`, `paint_dirty`, scaled variants, `PaintStats`), `DirtyRegion`/`DamageTracker`, built-in 5×7 ASCII bitmap font matching `SimpleFontMetrics` advances, in-house PNG decoder + bounded zlib/DEFLATE inflater + `ImageStore`/`ImageTable` with limits, wgpu headless offscreen/readback renderer, winit window runner, typed errors.
- Dependencies `wgpu = "=31.0.1"` and `winit = "=0.30.13"` with minimal features (ADR-0023); weight recorded in `docs/DEPENDENCIES.md`.
- Display list built from `LayoutTree::paint_order` with balanced ancestor clips, z-order, per-side borders, text fragments, image resources or visible placeholders.
- Headless end-to-end pixel tests on HTML fixtures (`simple.html`, `malformed.html`), direct display-list clip/alpha tests, PNG variants and malformed inputs, dirty redraw, and a GPU smoke test that skips with a message when no adapter exists. `examples/render_window.rs` opens an HTML file in a window.
- Benchmarks: `benches/phase5.rs` (display list, full CPU paint, dirty-only CPU paint, frame-medium); results in `docs/PERFORMANCE.md`.
- Docs: `docs/specs/05-renderer.md`, ADR-0022 through ADR-0027, updated known gaps, performance, dependencies, architecture, testing, README.

**Deferred / not delivered (documented gaps)**

- Real font stack/loading (`@font-face`, system fonts), non-ASCII glyphs, shaping/bidi/kerning, bold/italic, antialiasing; non-ASCII characters are counted in `missing_glyphs` and not drawn.
- Image formats beyond the PNG subset (16-bit/interlaced PNG, JPEG/GIF/WebP/SVG), image resource loading/fetching, `<img>` intrinsic sizing and alt text.
- Full CSS stacking contexts, opacity layers, transforms, blend modes, rounded corners/paths, background images/gradients, background propagation from `body`; canvas is white by default.
- Layout-driven damage tracking, GPU partial redraw, window incremental damage, retained layers, glyph/atlas caching (atlas rebuilt per frame; 2048×2048 cap).
- Runtime verification on a real GPU adapter and a real display server; GPU-vs-CPU pixel comparison; screenshots/visual review.
- Frame timing/GPU benchmarks, idle CPU/wakeup measurement, binary-size/startup memory measurements, `cargo deny`/RustSec transitive audit, PNG/inflate fuzzing.

**Exit criteria:** A test page from local HTML + CSS + layout renders through the display list (CPU reference path executed and asserted; GPU smoke test reports skip without adapter). Dirty-region redraw has measured CPU benefit (dirty-only 64×32 medium 83,698.4 ns vs full 1,250,238.6 ns). The renderer has no HTML/CSS parser. No hardcoded rendering results. No `unsafe` in VANTA code.

**Standards:** wgpu API, WebGPU concepts where useful, CSS Compositing/Blending and CSS Color for semantics. Pixel-perfect browser comparison is not claimed until Phase 9 conformance work.

**Risks and mitigations**

- GPU portability and driver bugs: validate limits, handle surface statuses, keep a CPU reference for display-list tests. Device-lost handling, adapter execution, and readback verification are still open (no GPU on the build VM).
- Dependency weight (wgpu): measured 238 transitive registry crates, 1m04s scratch debug build, 1,003 MB probe target, 2.9 GB workspace `target/` during work; release binary size/startup/memory not yet measured. Keep minimal features and re-measure at upgrades.
- Idle CPU: window path uses `ControlFlow::Wait` and redraws only on events; idle CPU is not measured yet.

## Phase 6 — JavaScript

**Status:** Complete for the documented subset (2026-12-16). ADR-0028 (value
model), ADR-0029 (parser/interpreter), ADR-0030 (DOM bindings/event loop).
Delivered in `crates/vanta-js` with spec `docs/specs/06-javascript.md`,
12 integration tests plus a Node differential check, and `benches/phase6.rs`.
Not delivered: GC (Rc cycles leak until runtime drop), test262 runner,
parser-integrated HTML script scheduling (Phase 7 adds `PageLoader` wiring
after parsing), classes/generators/async/await,
templates, regex literals, destructuring/spread/rest, `for...in`, BigInt,
Date/RegExp/Map/Set, unhandled-rejection reporting, and Web IDL/live
collections; see `docs/KNOWN_GAPS.md`.

**Goal:** Execute JavaScript for web pages with a custom engine, initially an interpreter, and connect it to the DOM and event loop.

**Prerequisites:** Phase 2 for DOM/event foundation; Phase 1 for parsing infrastructure patterns. Core JS work can start after Phase 2 and proceed in parallel with Phases 3–5.

**Deliverables**

- `vanta-js`: lexer, parser, AST, bytecode or tree-walking interpreter (decision recorded in an ADR before implementation), primitive values, objects and property semantics, functions, scope/closures, `this`, prototypes, exceptions, and built-in objects for a documented subset.
- Memory model: GC or reference strategy with measured memory behavior; no unbounded leaks.
- DOM bindings: wrappers for Phase 2 interfaces, property/attribute reflection, event handler registration.
- Event loop, jobs/microtasks, timers, and promises.
- Tests: parser and interpreter unit tests, conformance subset from test262 (with a runner, no pass rate claimed before measurement), DOM binding integration tests.
- Benchmarks: startup, script parse/execute time, memory per object.

**Exit criteria:** Documented language subset runs tests, errors report locations, promises/timers work with the event loop, DOM bindings use only public Phase 2 interfaces. No claim of full ECMAScript compatibility until test262 results are measured and published.

**Standards:** ECMA-262 (current edition at implementation time), WHATWG HTML event loop and timers, WHATWG Web IDL semantics for bindings (subset).

**Risks and mitigations**

- Language size: stage a documented subset, track known gaps, and avoid claiming browser-grade JS early.
- Memory safety and GC pauses: pure safe Rust; measure before optimizing; cap heap growth with clear errors.
- Reusing an existing engine (V8, QuickJS, Boa) is rejected for the custom interpreter deliverable; general-purpose parser helpers are not needed.

## Phase 7 — Networking

**Status:** Complete for the documented scope (2026-12-16). ADR-0031 (rustls
with ring + native trust store), ADR-0032 (first-party HTTP/1.1/codecs and
separate loader crate). Spec: [specs/07-networking.md](specs/07-networking.md).
Delivered in `crates/vanta-network` and `crates/vanta-loader`, with 31 new
integration/TLS tests plus one cache unit test and `benches/phase7.rs`.

**Goal:** Fetch web resources securely and correctly over HTTP/TLS.

**Prerequisites:** Phase 0 for URL/HTTP design. URL/DNS/HTTP/TLS core can start in parallel with Phases 2–5. Engine resource loading integrates after DOM, renderer, and JS exist.

**Delivered**

- `vanta-network` first-party URL subset (http/https, IPv4/IPv6 host, ports, dot-segment removal, relative join, origin) and HTTP/1.1 client over `std::net`: request encoding/validation, Content-Length/chunked/close-delimited bodies, trailer consumption, HEAD/204/304 handling, keep-alive connection pool, redirects (301/302/303/307/308, loop detection, cross-origin Authorization stripping), cookie jar (domain/path/Secure/HttpOnly/SameSite/expiry with bounds), HTTP cache (200/203/300/301/404/410 + explicit freshness, max-age/Expires/Age, no-store/no-cache/must-revalidate, ETag/Last-Modified 304 revalidation, Vary, bounds), bounded first-party gzip/zlib/raw DEFLATE decoding with CRC-32/Adler-32 verification, typed `NetworkError`/`ErrorClass`, header/body/count limits, and connect/read/request timeouts with idempotent retry on stale reused connections.
- TLS through `rustls = "=0.23.49"` (features `std`, `tls12`, `ring`) and `rustls-native-certs = "=0.8.5"` system roots with optional explicit trust anchors. Certificate, date, chain, and hostname/IP verification are always enabled; no insecure API, flag, custom verifier, or plaintext fallback exists. ALPN advertises only `http/1.1`.
- `vanta-loader`: `PageLoader` fetches a document, checks UTF-8 charset subset, parses with `vanta-html`, fetches/parses linked stylesheets with `vanta-style`, fetches and executes inline/external scripts in document order through `vanta-js::Runtime::run_script`, runs the event loop, and returns typed page errors, script records, console output, stylesheets, diagnostics, and timing.
- Tests: `tests/network_phase7.rs` (17), `tests/loader_phase7.rs` (7), `crates/vanta-network/tests/tls_phase7.rs` (7, local rustls server + test CA fixture: valid DNS/IP SAN, untrusted issuer, hostname mismatch, expired certificate, self-signed, insecure-API source guard), and one cache unit test. No test uses the public internet.
- Example `examples/fetch_url.rs` (status/bytes/timing, or `--page` for loader output); benchmarks `benches/phase7.rs` with measured numbers in [PERFORMANCE.md](PERFORMANCE.md): request build 54.3 ns, Content-Length parse 1.93 µs, chunked parse 1.47 µs, gzip decode 9.49 µs (270.1 MB/s), deflate decode 10.69 µs (239.8 MB/s), loopback keep-alive GET 22.32 µs/request.

**Not delivered / explicit gaps**

- No HTTP/2 or HTTP/3, no streaming request/response API, cancellation, proxy, HTTP authentication, Brotli/Zstandard, or DNS timeout/cache.
- No WHATWG URL/IDNA conformance, no WHATWG Encoding sniffing (UTF-8/us-ascii only), no public suffix list, no SameSite cross-site enforcement, no persistent cookies/cache, and no cache invalidation on unsafe methods.
- No TLS revocation/CT/ECH/post-quantum/client certificates; `ring` provider deprecation recorded.
- Loader is sequential/synchronous: no parser-blocking scripts, defer/async, modules, `document.write`, `@import`, images/fonts/iframes, Fetch/XHR, CORS/CSP/same-origin/mixed-content enforcement, or rendering integration.
- No Fetch/WPT conformance suite or fuzzing of HTTP/inflate; no memory-per-connection/startup measurements; `cargo deny`/`cargo audit` still open. See [KNOWN_GAPS.md](KNOWN_GAPS.md) section 12.

**Exit criteria met (documented scope):** HTTPS fetch verifies certificates by default and fails closed in local positive/negative tests; malformed and oversized responses, chunk counts, redirects, decompression output, and slow/socket timeouts are bounded and return typed errors; no plaintext fallback exists for TLS. Same-origin/CSP policy and cookie cross-site enforcement are explicitly deferred to Phase 9, so no conformance claim is made for them.

**Standards:** Implemented subset only: RFC 9110/9111/9112 concepts, RFC 9112 HTTP/1.1 framing, RFC 1952/1950/1951 gzip/zlib/DEFLATE, RFC 6265bis cookie syntax/subset, RFC 8446/5280 via rustls and rustls-webpki. WHATWG URL/Fetch/Encoding, HTTP/2 (RFC 9113), HTTP/3 (RFC 9114), HSTS, CORS/CSP, and mixed-content rules are not implemented or claimed.

**Risks and mitigations**

- TLS and validation mistakes: reviewed rustls verifier only; no insecure switch; positive/negative local tests; source guard test; trust-store errors fail closed.
- SSRF/internal-network access: only http/https schemes accepted; no raw fetch API is exposed to pages yet (no JS network API); browser-level private-network policy remains Phase 9.
- Dependency/CVE risk: exact-pinned rustls/native-certs with recorded licences and tree; RustSec/cargo-deny audit and HTTP/inflate fuzzing remain open CI/Phase 9 work.
- API/script integration limits: synchronous loader keeps phase scope small and testable; streaming, defer/async, parallel fetch, and browser event-loop integration are future work.

## Phase 8 — Browser

**Status:** Complete for the documented Phase 8 scope (2026-12-16); window/GPU
runtime is compile/lint-verified only on the display-less build VM. Scope and
non-claims: `docs/specs/08-browser-shell.md`, ADR-0033 to ADR-0036.

**Delivered:** winit window/event-loop shell with damage-driven redraw and
input mapping; first-party chrome (tab strip, address bar, back/forward,
reload, loading indicator, status strip); trusted error pages for network/TLS/
HTTP/invalid-address failures; URL -> loader -> DOM/CSS/layout/display-list
navigation with background fetch worker; unified host event dispatch for Rust
DOM and JS listeners plus link activation, scrolling, focus, and address
editing; SQLite persistence for history and session tabs only (bundled
rusqlite); headless `BrowserSession` tests and a `vanta` CLI binary; benchmarks
for startup work, navigation to first layout, and repaint cost.

**Not delivered (deferred, tracked in KNOWN_GAPS):** bookmarks, downloads and
metadata, private profiles, settings UI, history UI, developer diagnostics
panels, in-flight network cancellation, favicons/images, IME composition,
platform window backend validation, idle-CPU/memory-per-tab measurements.

The original broader Phase 8 deliverables and exit criteria below remain the
long-term target and are not met in full:

**Goal:** Turn engine subsystems into a usable browser application with navigation and user data.

**Prerequisites:** Phases 4, 5, 6, 7, and storage. Browser UI depends on rendering and windowing.

**Deliverables**

- `vanta-browser`: tabs, navigation, session history, back/forward, address bar input and search policy, error pages.
- `vanta-storage`: SQLite-backed history, bookmarks, settings, downloads metadata, and profiles; private profile data kept in memory or deleted on exit per documented policy.
- Downloads with safe temp-file handling, filename sanitization, and explicit user action.
- Settings UI and developer diagnostics (DOM tree, style, layout boxes, console, network log, parse errors).
- Tests: navigation state machine tests, storage migration tests, private-profile isolation tests, UI smoke tests where the environment supports them.
- Benchmarks: cold and warm startup, idle CPU, memory per tab, storage query time.

**Exit criteria:** End-to-end local and HTTPS page load through the browser shell. History, bookmarks, and settings survive restart as specified; private profiles leave no persistent trace in the documented storage locations. Diagnostics expose errors instead of hiding them.

**Standards:** WHATWG HTML navigation/history where applicable, HTML Living Standard session history, SQLite file format, platform window conventions.

**Risks and mitigations**

- Shell bypassing crate interfaces: enforce dependency rules and public APIs.
- Data loss and schema changes: migrations with backups and reversible steps; never silently delete user data.
- Startup and memory regressions: measure at every milestone; keep heavy UI dependencies out unless evaluated.

## Phase 9 — Security and compatibility

**Status:** Implemented for the documented Phase 9 scope (2026-12-16). Process/site isolation, sandboxing, and permissions UI are explicitly not delivered and documented as gaps; security work continues from Phase 1. See `docs/specs/09-security-and-real-sites.md` and `docs/SECURITY_REVIEW_PHASE9.md` §4.

**Goal:** Enforce strong isolation, web security policies, and measured standards compatibility, including hostile content.

**Prerequisites:** Phases 0–8.

**Deliverables**

- Origin isolation and the process/task isolation strategy decided in Phase 0 architecture: site-scoped renderer processes where supported, clear IPC contracts, validated messages, and graceful crash recovery.
- CSP, secure cookies, permissions UI and policy, sandboxing, mixed content, cross-origin restrictions, and navigation policy.
- Malicious-content test corpus: deeply nested markup, huge attributes/text, entity floods, pathological tables, decompression bombs, malformed images/fonts/HTTP, TLS failures, origin escapes.
- Conformance harnesses for html5lib-tests, web-platform-tests (selected areas), and test262; results published as measured pass/fail counts with versions and skips. No pass rate is claimed before it is measured.
- Fuzzing targets for tokenizer, tree builder, serializer, CSS, layout, image decoding, URL, and HTTP parsing.
- Security review of every `unsafe` block and every dependency.

**Exit criteria:** Documented threat model mitigations have tests. Isolation and permission tests pass. Conformance reports are reproducible and honest. Open critical/high security defects are zero for the release scope. No unregistered `unsafe`.

**Standards:** WHATWG HTML, DOM, Fetch, URL, Encoding, Infra; W3C CSP3, Secure Contexts, Permissions; RFC 6265bis; web-platform-tests; html5lib-tests; test262; relevant CSS test suites.

**Risks and mitigations**

- Compatibility expectations outrunning evidence: publish measured results and scope per feature; never claim modern-site compatibility without evidence.
- Sandboxing complexity: design IPC and process boundaries early (Phase 0 architecture), implement incrementally, test crash and escape cases.
- Security regressions: continuous review, fuzzing, dependency audits, and TLS tests in CI.

## Cross-phase rules

- Keep a working build at all times.
- Every optimization needs benchmark evidence before it is called an improvement.
- Every dependency needs documented purpose and review; never bypass crate interfaces.
- Never hardcode rendering results or compatibility shims that fake behavior.
- Never disable TLS verification, even in tests for production code paths.
- Never use `unsafe` Rust without documented review and tests.
- Update this roadmap when a phase starts, finishes, or changes scope. Do not mark a phase complete while a known critical gap is hidden.
