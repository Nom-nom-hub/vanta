# VANTA Architecture

Status: updated with Phase 4 implementation status (2026-12-16). Phases 0–4
are implemented for their documented scopes; later phases are planned. Phase
4 layout is complete for the documented scope; grid layout and sticky
positioning are explicit known gaps.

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

### Active in Phases 1–5

| Crate | Path | Responsibility | Allowed dependencies |
| --- | --- | --- | --- |
| `vanta` | `/` (`src/lib.rs`) | Umbrella facade and integration surface. Re-exports the public API. Holds top-level integration tests and benchmarks. | `vanta-html`, `vanta-dom`, `vanta-css`, `vanta-style`, `vanta-layout`, `vanta-renderer` |
| `vanta-core` | `crates/vanta-core` | Shared low-level value types: byte spans and source locations. | Rust standard library |
| `vanta-dom` | `crates/vanta-dom` | Custom arena-backed document tree: nodes, elements, namespaced attributes, text, comments, doctypes, processing instructions, template fragments, document-tagged `NodeId` handles, read-only DOM views, traversal iterators, checked mutations, attributes/class list, document metadata, quirks mode, and event listener/dispatch foundation. | Rust standard library |
| `vanta-html` | `crates/vanta-html` | Custom HTML input preprocessing, tokenizer (including processing instructions), full named character reference table, tree builder with error recovery (including templates, framesets, and SVG/MathML foreign content), iterative HTML serializer, fragment parsing with context rules, and `innerHTML`/`outerHTML` integration. | `vanta-core`, `vanta-dom` |
| `vanta-css` | `crates/vanta-css` | CSS Syntax Level 3 preprocessing, tokenizer, component values, stylesheet/rule/declaration/at-rule parsing with recovery, An+B, selector parsing, specificity, and DOM selector matching with limits. | `vanta-core`, `vanta-dom` |
| `vanta-style` | `crates/vanta-style` | `@media` subset, stylesheet/inline style conversion, cascade origins/importance/inline/specificity/order, inheritance, CSS-wide keywords, typed computed values for 53 supported longhands (including layout properties), and style computation. | `vanta-css`, `vanta-core`, `vanta-dom` |
| `vanta-layout` | `crates/vanta-layout` | Box tree and box model, block flow and margin collapsing, inline formatting/line breaking/white-space, pluggable font metrics with built-in test metrics, relative/absolute/fixed positioning, flexbox for supported flex properties, overflow/scroll/clip metrics and offsets, basic paint order, layout diagnostics, box-tree snapshot. | `vanta-dom`, `vanta-style` |
| `vanta-renderer` | `crates/vanta-renderer` | Display list from `LayoutTree::paint_order` (fills, borders, text runs, images/placeholders, balanced clips), CPU reference rasterizer with source-over alpha and stats, dirty-region repaint, built-in 5×7 ASCII bitmap font, in-house PNG/DEFLATE decoder with limits, wgpu headless + readback renderer, winit window runner, example viewer. `#![forbid(unsafe_code)]`; third-party crates are confined to this crate. | `vanta-layout`, `vanta-style`, `vanta-dom`, `wgpu 31.0.1`, `winit 0.30.13` |
| `vanta-js` | `crates/vanta-js` | First-party JavaScript subset: tokenizer, spanned AST/parser with early errors, tree-walking interpreter, values/objects/prototypes/closures, exceptions with stack traces, built-ins, DOM bindings over Phase 2 DOM (selector queries via `vanta-css`), deterministic microtask/timer event loop. `#![forbid(unsafe_code)]`; no third-party dependencies. | `vanta-dom`, `vanta-css` |

Dependency direction is one-way:

```text
vanta (facade)
  ├── vanta-html ──► vanta-dom ──► vanta-core
  ├── vanta-css  ──► vanta-dom ──► vanta-core
  ├── vanta-style ──► vanta-css ──► vanta-dom ──► vanta-core
  ├── vanta-layout ──► vanta-style, vanta-dom
  ├── vanta-renderer ──► vanta-layout, vanta-style, vanta-dom
  │                      └── wgpu 31.0.1, winit 0.30.13 (edge only)
  ├── vanta-js ──► vanta-dom, vanta-css ──► vanta-dom
  └── vanta-dom
```

`vanta-dom` and `vanta-core` never depend on `vanta-html`, the renderer, or
the facade. Layout never depends on the renderer; `vanta-js` depends only on
`vanta-dom` and `vanta-css` (no third-party crates). The workspace has **two
direct third-party dependencies** (`wgpu = "=31.0.1"`, `winit = "=0.30.13"`),
both confined to `vanta-renderer`; `Cargo.lock` has 238 registry packages
pulled by their feature sets. See [DEPENDENCIES.md](DEPENDENCIES.md) and
ADR-0023 for purpose, licences, weight measurements, and open transitive
audit items.

### Planned crates (not yet created)

| Crate | Planned phase | Responsibility | Expected general-purpose dependencies |
| --- | --- | --- | --- |
| `vanta-network` | 7 | URL, DNS, HTTP, TLS, loading, cache, cookies | Evaluated Rust HTTP/TLS crates at the edge |
| `vanta-storage` | 8 | SQLite-backed profiles, history, bookmarks, settings, cache metadata, cookies | SQLite binding crate at the edge |
| `vanta-browser` | 8 | Sessions, tabs, navigation, history, bookmarks, downloads, settings, private profiles, diagnostics | Engine crates and storage/network interfaces |
| `vanta-app` | 8 | Desktop shell, window events, browser chrome, input routing | `vanta-browser`, `vanta-renderer`, `winit` |
| `vanta-testing` | 3+ | Shared test fixtures, conformance runners, snapshot helpers. Development only. | Test-only crates; never a runtime dependency |

The exact crate split for CSS/layout and browser/UI may be refined by later
ADRs. Any split must preserve the dependency rules below.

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

The caller owns decoding bytes into text. Encoding sniffing and streaming
network input are not part of Phases 1–2. The parser never fetches external
resources, runs scripts, or resolves external entities.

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

### Full-browser path (planned)

```text
network response bytes
  -> response validation, decoding, encoding conversion
  -> HTML tokenizer and tree builder
  -> DOM tree
  -> CSS tokenizer/parser + style engine (cascade, inheritance, computed style)
  -> layout tree (box model, line breaking, geometry)
  -> display list (draw commands, clips, layers)
  -> GPU renderer (textures, glyph atlases, compositing)
  -> presented frame
```

JavaScript (Phase 6) mutates the DOM through `vanta-js` bindings, so styles
and layout can be recomputed between tasks. The browser layer coordinates
navigation, history, storage, and UI.

## 6. Threading and process model (roadmap)

### Phase 1

- Single-threaded parsing. No global mutable state. The API is deterministic
  for a given input and option set.
- A `Document` is owned by its caller; it may be moved between threads when
  its types satisfy `Send`/`Sync` through normal Rust rules. No background
  workers exist in Phase 1.
- No process isolation is claimed in Phase 1.

### Planned

- **Main/UI thread:** window events, browser chrome, input routing, and frame
  presentation. Owns UI state and submits render work.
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
- TLS verification will always be enabled in the network layer. There will be
  no "insecure" browser switch.
- Origins, CSP, cookies, permissions, and site isolation are planned security
  mechanisms. They are not claimed as present in Phase 1.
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
| GPU driver or surface failure (planned) | Error results from wgpu/winit | Report to browser layer; fall back safely without faking content |
| Storage corruption (planned) | SQLite integrity checks and migrations | Per-profile database; recover or disable affected feature with diagnostics |

## 11. Phase 1 through Phase 5 scope and known limits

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

Verification (2026-12-16): 180 workspace tests pass, 0 failed, 0 ignored
(including 11 `vanta-renderer` unit tests and 8 Phase 5 integration tests);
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
- Layout support is the documented Phase 4 scope only. Grid layout is not
  implemented (block fallback plus `UnsupportedDisplayGrid`); sticky
  positioning is not implemented (normal flow plus
  `UnsupportedPositionSticky`); inline formatting has no bidi/shaping/
  vertical-align/justify expansion; flex lacks min/max sizes, aspect-ratio,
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
  `for...in`, BigInt, GC, test262 runner, page-load script wiring, or unified
  DOM/JS event listener system); see `specs/06-javascript.md` and
  `KNOWN_GAPS.md`. Networking, storage, browser UI, permissions, CSP,
  sandboxing, and process isolation are planned phases and are not present.
- Character encoding errors are not repaired by the HTML parser because input
  is already Unicode text.

All known gaps and the classification of the remaining probe failures are
tracked in [KNOWN_GAPS.md](KNOWN_GAPS.md).
