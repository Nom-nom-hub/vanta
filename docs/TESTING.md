# VANTA Testing Strategy

This document defines how VANTA proves behavior. Tests exist to catch defects
and to make contracts explicit. A test never fakes compatibility, and a failing
test is never weakened or skipped to get a green run.

## 1. Principles

1. **Test behavior through public contracts.** Assert observable output, errors,
   and invariants, not private fields.
2. **One reason to fail per test.** Name tests after the behavior:
   `should_recover_from_missing_end_tag_when_parsing_paragraph`.
3. **Edge cases are part of the feature.** Empty input, EOF in every state,
   malformed bytes-as-text, duplicate attributes, boundary numbers, and
   resource limits each get coverage.
4. **Bug fixes start with a failing test.** Add the smallest input that
   reproduces the defect, confirm it fails for the right reason, then fix it.
5. **Never hide failures.** Do not ignore errors, delete assertions, mark tests
   `#[ignore]` without a tracked reason, or lower limits so a check passes.
   If an expected behavior is not implemented, record it in
   `docs/KNOWN_GAPS.md` and do not write a fake pass.
6. **Tests do not need network access.** Unit and integration tests run offline.
7. **Benchmarks are not tests.** Performance numbers belong in
   `docs/PERFORMANCE.md`; tests only assert correctness.

## 2. Test levels

| Level | Location | Purpose |
| --- | --- | --- |
| Unit tests | `#[cfg(test)]` modules inside crates | State-machine transitions, helper rules, DOM invariants, serializer details |
| Crate integration tests | `crates/<crate>/tests/` when needed | Public API of one crate without private access |
| Workspace integration tests | top-level `tests/` | End-to-end parse -> DOM -> serialize behavior through the public facade |
| Standards-derived fixtures | `tests/fixtures/` and inline fixtures | Expected serialized output for reviewed inputs |
| Conformance probe (dev only) | `tools/tree_construction_probe.py` | External WPT tree-construction `.dat` fixtures through `examples/dump_tree` |
| CSS parsing probe (dev only) | `tools/css_parsing_probe.py` | External `css-parsing-tests` JSON fixtures through `examples/dump_css` |
| Conformance runners (later) | `vanta-testing` / `tests/conformance/` | Full html5lib tokenizer/tree-construction data, WPT, test262 |
| Fuzzing (later) | `fuzz/` with `cargo-fuzz` | Crash, hang, and panic discovery on malformed input |
| Benchmarks | top-level `benches/` | Throughput and memory measurements, separate from correctness |
| Examples | `examples/` | Small runnable programs checked by compilation; sample inputs |

### Unit tests

Put tests beside the code when they check one module's behavior: tokenizer
states, character reference decoding, DOCTYPE handling, comment parsing, quirks
classification, open-element stack rules, adoption agency, serializer escaping.
Use small private helpers only inside the test module; drive the public API
where practical.

### Integration tests

Top-level `tests/` uses only the public `vanta` facade (or documented public
crate APIs). Integration tests cover realistic documents: full parse to DOM,
inspect tree shape via public DOM methods, serialize, and compare. They also
cover public options and limits.

### Standards-derived fixtures

The HTML standard is the source of truth for Phase 1. Expected trees in tests
are written from the standard algorithms, not copied from another engine. When
a fixture comes from a public test suite, record its name, source URL, licence,
and any local changes in the fixture or a nearby README. Prefer several focused
fixtures over one giant opaque file.

Standards coverage is tracked honestly. Phase 1 includes a development-only
probe, `tools/tree_construction_probe.py <fixture-dir>`, that runs externally
supplied WPT tree-construction `.dat` fixtures against
`examples/dump_tree`, with fragment cases enabled through
`VANTA_FRAGMENT_CONTEXT` and reported separately. Its last recorded result is
1973 total, 1963 passed, 10 failed, 0 skipped fragment tests (full documents
1757/1767; fragments 206/206). Six failures require script execution and four
expect `<selectedcontent>` behavior absent from the reviewed live
specification. Passing this subset is not full compliance; see
`docs/KNOWN_GAPS.md`.

Phase 3 adds a second development-only probe,
`tools/css_parsing_probe.py <fixture-dir>`, that runs external
`css-parsing-tests` JSON fixtures through `examples/dump_css` (built with
`cargo build --example dump_css`). Last recorded result: 9 files, 277 total,
277 passed, 0 failed; 14 files skipped with printed reasons (byte-encoding
stylesheets and CSS Color 3/4/5 fixtures). Supported files are reported
per-file. Passing these fixtures is not full CSS conformance; see
`docs/KNOWN_GAPS.md`.

## 3. Naming and structure

- Test function names use `should_<expected>_when_<condition>` or a close
  behavior-first phrasing. Examples:
  - `should_lowercase_tag_names_when_tokenizing_start_tag`
  - `should_insert_implied_html_head_body_when_document_lacks_them`
  - `should_close_open_paragraph_when_new_paragraph_starts`
  - `should_escape_ampersand_and_angle_brackets_when_serializing_text`
- Group related tests in a `mod` named after the behavior area (for example
  `mod character_references`).
- Use helper functions to build input/expected values, but keep assertions
  visible in each test.
- One assertion family per test. If a test checks multiple details of one
  output, use a single structural comparison of the expected serialized string
  or tree dump.
- Keep tests deterministic. No time, randomness, network, or environment
  dependence except through explicit options.

## 4. Commands

Run from the workspace root with a Rust toolchain installed.

| Purpose | Command |
| --- | --- |
| Build all crates | `cargo build --workspace` |
| Run all tests | `cargo test --workspace` |
| Run one crate | `cargo test -p vanta-html` |
| Run one test filter | `cargo test -p vanta-html should_escape_ampersand` |
| Run top-level integration tests only | `cargo test --test layout_phase4` (or `tree_construction`, `dom`, `tokenizer`, `error_recovery`, `serializer`, `fixtures`) |
| Doc tests | `cargo test --doc --workspace` (included in workspace tests) |
| Lint (if installed) | `cargo clippy --workspace --all-targets -- -D warnings` |
| Format check (if installed) | `cargo fmt --all -- --check` |
| Phase 1 benchmark | `cargo bench --bench phase1` |
| Phase 3 benchmark | `cargo bench --bench phase3` |
| Phase 4 benchmark | `cargo bench --bench phase4` |
| Phase 5 benchmark | `cargo bench --bench phase5` |
| Phase 6 benchmark | `cargo bench --bench phase6` |
| Phase 7 benchmark | `cargo bench --bench phase7` |
| Top-level network tests | `cargo test --test network_phase7` |
| Top-level loader tests | `cargo test --test loader_phase7` |
| Headless browser shell tests | `cargo test --test browser_phase8` |
| SQLite storage tests | `cargo test --test storage_phase8` and `cargo test -p vanta-storage` |
| Phase 8 benchmarks (headless) | `cargo bench --bench phase8` |
| Phase 10 asset benchmarks | `cargo bench --bench phase10` |
| TLS tests (local CA fixture) | `cargo test -p vanta-network --test tls_phase7` |
| Fetch one URL example | `cargo run --example fetch_url -- [--page] <url>` |
| Top-level CSS tests | `cargo test --test css_tokenizer --test css_parser --test css_selectors --test css_style` |
| Top-level layout tests | `cargo test --test layout_phase4` |
| Top-level renderer tests | `cargo test --test render_phase5` |
| Top-level JavaScript tests | `cargo test --test js_phase6 --test js_node_diff` |
| Run a JS fixture | `cargo run --example run_js -- tests/fixtures/phase6_core.js` |
| Renderer unit tests | `cargo test -p vanta-renderer --lib` |
| Open an HTML file in a window (needs a display and GPU adapter) | `cargo run --example render_window -- tests/fixtures/simple.html` |
| Dump CSS parse output | `cargo run --example dump_css -- <mode> < input.css` (modes listed in `examples/dump_css.rs`) |
| External CSS parsing probe | `cargo build --example dump_css && python3 tools/css_parsing_probe.py <fixture-dir>` |
| Parse a file or stdin | `cargo run --example parse_html -- tests/fixtures/simple.html` |
| Dump a tree | `cargo run --example dump_tree < input.html` |
| External WPT tree-construction probe | `cargo build --example dump_tree && python3 tools/tree_construction_probe.py <fixture-dir>` |

Use the smallest command that covers the change while developing. Before
hand-off, run the workspace build and workspace tests; run clippy when the
component is installed. Report missing tools instead of claiming the check ran.

## 5. CI expectations

When CI is configured it must run, on every push and pull request:

1. `cargo build --workspace --locked` (or plain build while the lockfile is
   being established; `--locked` once committed).
2. `cargo test --workspace --locked`.
3. `cargo fmt --all -- --check`.
4. `cargo clippy --workspace --all-targets -- -D warnings`.
5. The benchmark in release mode as a non-gating smoke run (numbers are
   recorded; large regressions are reviewed, not silently accepted).

CI must not need network access during tests. Dependency and licence checks
(`cargo deny`, audit) join CI when third-party dependencies are introduced.
A red CI run blocks merge. Do not rerun flaky tests as a fix; diagnose and fix
the flake.

## 6. Coverage expectations by phase

Coverage means behavior coverage, not only line percentage.

| Phase | Minimum test evidence |
| --- | --- |
| 0 (docs) | Docs reviewed against code contracts; no fake implementation claims |
| 1 (HTML) | Tokenizer states, character references, comments, DOCTYPE, tree builder modes, error recovery, serializer, diagnostics, limits, no-panic corpus |
| 2 (DOM) | Every public DOM method, tree mutation invariants, traversal order, cycle rejection, events foundation |
| 3 (CSS/style) | Tokenizer/parser, selector matching, specificity, cascade, inheritance, computed values, invalid input recovery |
| 4 (layout) | Box model, block/inline formatting, text measurement, positioning, flexbox, overflow/scroll, snapshot; grid and sticky are explicit known gaps |
| 5 (renderer) | Display list, clipping, text/image decode, dirty regions, GPU smoke tests with headless adapters where possible |
| 6 (JS) | Lexer/parser/AST, runtime semantics, closures, exceptions, promises/timers, DOM bindings, test262 subset |
| 7 (network) | URL parsing, HTTP/1.1 framing, TLS verification (positive and negative), redirects, cache, cookies, origin checks |
| 8 (browser) | Navigation, history, tabs, bookmarks, downloads, private profiles, settings, diagnostics |
| 9 (security/compat) | Origin isolation, CSP, permissions, sandbox tests, malicious-content corpus, WPT and conformance reports |

Every public behavior has at least one test. Every fixed defect has a
regression test.

## 7. Phase 1 test plan (HTML + DOM foundation)

### 7.1 Tokenizer

- Data state text runs, `<` handling, `&` character references, NUL handling,
  EOF.
- Start and end tags: lowercase ASCII conversion, attributes without values,
  double-quoted, single-quoted, unquoted, whitespace variants, `/` before `>`,
  self-closing flag, duplicate attributes (first wins, error recorded).
- Tag/attribute edge cases: `=` before attribute name, missing value, missing
  whitespace between attributes, unexpected solidus, EOF inside tag/open tag.
- Comments: normal, empty (`<!-->`), abrupt (`--!>`, `<!--->`), nested
  `<!--`, EOF in comment, bogus comments (`<?...>`, `</...>` invalid).
- DOCTYPE: `<!DOCTYPE html>`, missing whitespace, public/system identifiers,
  single and double quotes, bogus doctype, EOF, force-quirks cases.
- Raw text and RCDATA modes: `title`, `textarea`, `style`, `xmp`, `iframe`,
  `noembed`, `noframes`, `noscript` (scripting enabled/disabled), `script`
  including escaped and double-escaped script data, `plaintext`.
- CDATA sections in foreign content and bogus-comment fallback in HTML content.
- Character references: named entities with and without semicolons, legacy
  attribute rule when followed by `=` or alphanumeric, unknown named
  references, decimal and hexadecimal numeric references, missing semicolon,
  C1 control mapping, out-of-range, surrogates, NUL, noncharacters.

### 7.2 Tree construction and recovery

- Document scaffolding: implied `html`, `head`, `body`; doctype placement;
  attributes merged onto implied elements; content before `html`/`head`.
- Text and comments in head/body, whitespace handling before/after head.
- Structural auto-closing: paragraphs closed by block elements; `li`, `dt`,
  `dd`; headings; `option`/`optgroup`; `button`; `a` and active formatting
  elements.
- Formatting elements and the adoption agency algorithm: misnested `<b><i>`,
  `<a>` inside `<a>`, blocks inside formatting elements, Noah's Ark clause
  limits.
- Tables: implied `tbody`, `tr`, `td`/`th`; caption/colgroup/col; foster
  parenting of misplaced content before a table; table text mode; nested
  tables; cell closure by table structure tags.
- Select: current in-body rules for select/option/optgroup/hr/input and
  nested select/option/optgroup closure, including div/button content and
  SVG inside select. There are no separate `in select` insertion modes in the
  reviewed live specification.
- Templates: template element contents, head/body placement, nested templates,
  and table/form template interactions.
- Frameset: frameset/after-frameset/after-after-frameset modes and
  `frameset-ok` behavior.
- Processing instructions: valid targets and data, empty data, disallowed or
  invalid targets falling back to comments, and insertion in document, body,
  table, template, and foreign-content modes.
- Foreign content: SVG and MathML namespaces, SVG tag/attribute case
  adjustment, self-closing foreign elements, breakout tags back to HTML,
  integration points (`foreignObject`, `desc`, `title`, MathML text elements,
  `annotation-xml`).
- Quirks mode classification from doctypes.

### 7.3 DOM invariants

- Create element/text/comment/doctype/fragment nodes; ids are stable.
- `append_child`, `insert_before`, `remove_child` link updates in both
  directions; moving a node detaches it first; inserting before a reference
  child; cycle/ancestor rejection returns an error; wrong-parent removal fails
  cleanly.
- Template contents are separate from child list when template support is
  present.
- Node cap is enforced with a typed error, not a panic.

### 7.4 Serializer

- Element tags, attributes with double quotes, boolean/empty attributes,
  void elements, comments, processing instructions, doctypes (serializer emits
  only `<!DOCTYPE name>`; DOM retains public/system ids).
- Text escaping: `&`, U+00A0, `<`, `>` in normal text; raw pass-through in
  raw-text elements; attribute escaping of `&`, U+00A0, `"`.
- Foreign namespace names and qualified attributes (`xlink:href`, `xml:lang`,
  `xmlns:xlink`) serialize with their stored names and casing.
- Deep tree parse and serialization (4,000 nested elements) completes without
  recursive serializer traversal.
- Parse -> serialize -> parse stability for supported documents. Note that
  serialization does not promise byte-for-byte round trips of the original
  source; it promises a stable tree after reparse.

### 7.5 Diagnostics and limits

- Each parse-error class has at least one test that checks the error code and
  that parsing still recovers where the spec requires recovery.
- Errors have spans that lie on UTF-8 boundaries and point into normalized
  input.
- `max_errors` caps stored diagnostics and reports `dropped_errors`; parsing
  continues.
- `max_nodes` stops node creation, reports a fatal/limit error, and returns a
  consistent partial tree without panics.
- Empty input, whitespace-only input, lone `<`, lone `&`, truncated tags,
  truncated comments, truncated doctypes, and unterminated raw-text elements.
- Malformed corpus test: a list of hostile/degenerate inputs (deep nesting,
  many attributes, many `<`, long entity-like runs, mixed invalid constructs)
  must parse and serialize without panic or unbounded time.

### 7.6 UTF-8 and input preprocessing

- BOM removal, CRLF/CR normalization, preservation of non-ASCII characters.
- Multi-byte characters in text, tag names (not ASCII-lowered), attribute
  names/values, comments, and error spans.

### 7.7 Phase 2 DOM, events, and fragments

- `tests/dom_interfaces.rs`: interface views and node names/types/values,
  document URL/ready-state/quirks/title, parent/child/sibling/element-sibling/
  ancestor/descendant traversal order, attributes and `ClassList` (dedup,
  toggle/replace, validation, removal of empty class), replace/reference/cycle
  error ordering, `DocumentFragment` append/insert/replace semantics and
  atomic validation, `textContent` for each node kind, shallow/deep clone and
  template cloning, cross-document handle rejection in every operation,
  `Document::clone` owner-id remapping, and exception-name mapping.
- `tests/events.rs`: capture/target/bubble order over a tree, phase/target/
  current-target recording, non-bubbling capture, `stop_propagation` versus
  `stop_immediate_propagation`, cancelable/non-cancelable/passive
  cancellation, `once` and removal, sequential redispatch, and foreign handle
  rejection.
- `tests/fragments.rs`: tokenizer state selection from context names,
  table/select/template/html/foreign/integration-point contexts,
  `FragmentContext::from_element` (attributes, quirks, form ancestor, errors),
  `innerHTML`/`outerHTML` getters and setters, recoverable diagnostics,
  template contents, `outerHTML` invalid positions, fatal node-limit
  atomicity, and cross-document rejection in fragment/HTML/serializer APIs.
- The WPT probe runs fragment cases with `VANTA_FRAGMENT_CONTEXT` and reports
  the fragment count separately from full-document cases.

### 7.8 Phase 3 CSS and style

- `tests/css_tokenizer.rs`: preprocessing (newline/NUL), numbers/percentages/
  dimensions, identifiers/hashes/at-keywords/match operators, escapes and
  invalid escapes, comments and unclosed comments, bad strings, URLs and
  bad-URL EOF handling, and clean EOF in every construct state.
- `tests/css_parser.rs`: component value lists/blocks; stylesheet rules,
  declarations, at-rules and recovery; one-component/one-declaration/one-rule
  entry points and extra input; block contents and `</style>`-style markers;
  An+B parsing; nesting-depth and diagnostic caps.
- `tests/css_selectors.rs`: specificity rules including `:where()`/`:is()`/
  `:not()`; invalid/unsupported selectors and forgiving lists; type/class/ID/
  attribute matching (operators and `i`/`s`); all four combinators;
  dynamic/structural/logical/form/link pseudo-classes; depth cap, visit
  budget, and foreign/non-element handles.
- `tests/css_style.rs`: initial values for all supported properties; every supported
  shorthand/longhand; color forms and invalid values; font family/size/weight/
  style and relative keywords; lengths/percentages/auto/border widths;
  `inherit`/`initial`/`unset` and inheritance; origin/importance/specificity/
  source order; inline styles and `!important`; `@media` matching and skipped
  at-rules; invalid declaration recovery/diagnostics; `display: none`
  exclusion and inline diagnostics; DOM mutation recomputation and optional UA
  stylesheet; standalone inline parse and diagnostic cap.
- External CSS probe: `tools/css_parsing_probe.py` + `examples/dump_css`;
  results and skipped files are in `docs/KNOWN_GAPS.md`.

### 7.9 Phase 4 layout

- `tests/layout_phase4.rs` (9 tests) uses the public facade and
  `SimpleFontMetrics` to check deterministic geometry:
  - box model: content-box vs border-box widths/heights, padding/border,
    `margin: 0 auto` centering;
  - block flow: auto height, sibling margin collapsing, parent/first-child
    top collapse, bottom-margin collapse into the next sibling;
  - inline formatting: greedy wrapping at spaces, `normal` line height,
    center alignment, `pre` preserved spaces and forced line breaks,
    `nowrap` no wrapping;
  - positioning: relative visual offsets with reserved flow space, absolute
    insets against a positioned ancestor's padding box, right/bottom corner
    insets, fixed coordinates against the viewport, and basic z-index paint
    ordering (negative context, normal boxes, positive context);
  - flexbox: row `space-between`, `align-items: center`, `align-self:
    flex-end`, `order`, `column-gap`, main auto margin, grow distribution,
    shrink distribution, wrap with `row-gap`, column `space-between`, and
    `row-reverse`;
  - overflow: scroll width/height and max offsets, padding-box clip
    rectangle, hidden overflow clipping, and caller scroll offsets clamped
    with fixed positioning excluded from scroll translation;
  - grid and sticky diagnostics plus honest fallback geometry;
  - golden layout snapshot test asserting exact `LayoutTree::snapshot()`
    output (box tree with border/content rects, margins, line box, text box,
    and paint order).

### 7.10 Phase 5 renderer

- `vanta-renderer` unit tests (11):
  - `font`: 7×5 glyph table completeness for printable ASCII, non-ASCII
    missing, advance parity with `SimpleFontMetrics`;
  - `dirty`: merge overlapping/adjacent rectangles, keep disjoint separate,
    ignore non-positive/non-finite rectangles;
  - `inflate`: stored block inflates, output cap rejects overflow, Adler-32
    mismatch rejected;
  - `raster`: partial-alpha source-over blend, invalid canvas size/scale
    rejected.
- `tests/render_phase5.rs` (8 integration tests through the public facade):
  - layout -> display list -> headless CPU paint on a fixture page: known
    background pixels, four border strips, text ink pixels inside the line
    band and none outside, clipped oversized child, z-order overlap, missing
    non-ASCII glyph not drawn, display-list command kinds and balanced clip
    stack;
  - `tests/fixtures/simple.html` with UA + author CSS: `html`/`body`
    background pixels, blue `h1` glyph pixels in the heading band, black
    paragraph glyph pixels, zero missing glyphs;
  - `tests/fixtures/malformed.html`: recovery parse, style, layout, and paint
    without panic; text pixels present;
  - decoded PNG (`png_rgba_4x4.png`) placed through `ImageTable` plus a
    missing-resource placeholder with diagnostic/counter;
  - direct display-list clip stack and 50% alpha blend check;
  - dirty-region repaint (outside damage keeps old pixels, inside updates)
    and `DamageTracker`/`DirtyRegion` behavior;
  - PNG decoder variants (`png_rgba_4x4.png`, `png_indexed_4x2.png`,
    `png_gray_2x2.png`, `png_rgb_2x2.png`) with exact pixel checks; corrupt
    signature/truncation/CRC, limits, unknown critical chunk, bad zlib, and
    unsupported 16-bit/interlaced inputs rejected with typed errors;
  - headless wgpu smoke test (`should_match_cpu_reference_or_report_no_adapter_on_headless_gpu`):
    on this VM no adapter exists, so the test prints "GPU headless test
    skipped: no wgpu adapter on this machine" (visible with `--nocapture`) and
    returns without rendering. On a machine with an adapter it would compare
    readback with the CPU reference.
- Fixtures: `tests/fixtures/png_*.png` were generated with Python's standard
  `zlib` (4×4 RGBA with filter coverage, 4×2 2-bit indexed palette + tRNS, 2×2
  grayscale + tRNS, 2×2 RGB + tRNS); they are test inputs, not copied
  from another engine.
- Not executed here: any wgpu render with a real adapter, winit window
  presentation, GPU-vs-CPU pixel equivalence, PNG/inflate fuzzing, and
  screenshot tests (no adapter or display server on the build VM).

### 7.11 Phase 6 JavaScript

- Unit/parser tests in `tests/js_phase6.rs`: spanned AST parsing, parser depth
  limits (`ParserOptions`), negative syntax error table (templates, regex
  literals, classes, generators, destructuring, spread, `for...in`, optional
  chaining, unterminated tokens/literals), early-error table (const
  initializer, duplicate lexical/var collisions, duplicate params, return/break/
  continue context and labels, invalid assignment target, strict delete,
  duplicate `switch` default). `parse_script` errors are asserted for kind
  (`Syntax` vs `Early`) and message fragment.
- Fixture scripts: `tests/fixtures/phase6_core.js` (100+ runtime assertions
  over operators, numbers, strings, arrays, objects, JSON, Math, closures,
  `this`, prototypes, classes absent, try/catch/finally, loops, for-of, switch,
  arrows, default parameters, `arguments`, parseInt/parseFloat),
  `phase6_dom.html` + `phase6_dom.js` (getElementById/querySelector/
  querySelectorAll, `textContent`, attributes, `classList` add/toggle/replace/
  length/item, `style` properties, createElement/appendChild, Event listeners),
  `phase6_events.js` (microtask vs timeout FIFO ordering, promise chain,
  rejection catch, queueMicrotask, clearTimeout, timer arguments),
  `phase6_errors.js` (caught TypeError stack, timer callback throw), and
  `phase6_differential.js` (deterministic JSON output for Node comparison).
- DOM assertion path: run script on a document parsed from the HTML fixture,
  assert DOM mutations directly through `Document` getters, then recompute
  Phase 3 styles (`compute_styles`) and Phase 4 layout (`layout_document`) and
  assert computed color/width/background/font-weight and that the appended
  node has a layout box with its text.
- Events: host `Runtime::dispatch_event` and JS `dispatchEvent` assert
  capture/target/bubble order with `eventPhase`, `target`, `preventDefault`
  cancellation, `stopPropagation`, `removeEventListener`, `once`, and passive
  listeners that cannot cancel. Listener exceptions are asserted to land in
  `uncaught_errors` while later listeners still run.
- Scheduling: exact console line order proves sync code -> microtasks (FIFO
  chains) -> 0 ms timers -> 10 ms timers, `advance_time` partial steps,
  `clearTimeout`, and loop starvation cap via >10,000 timer tasks.
- Stack traces: caught error `stack` includes function names; uncaught throw
  frames include `inner`, `middle`, and top-level with line numbers.
- Node differential: `tests/js_node_diff.rs` runs `node` on
  `phase6_differential.js` and compares stdout byte-for-byte with the engine;
  if `node` is absent it prints a skip message and returns without failing.
  Node is only a test expectation oracle, never a dependency.

### 7.12 Phase 7 networking and loader

- **Local HTTP test server:** `tests/support/mod.rs` provides a loopback
  HTTP/1.1 keep-alive `TestServer` that records requests, supports route
  handlers and custom raw replies, and binds an ephemeral port. No test uses
  the public internet.
- **`tests/network_phase7.rs` (17 tests):** URL parse/join/unsupported schemes/
  invalid host/port/credentials; GET status/headers/body/timing; keep-alive
  reuse proof (server sees one connection for two requests); chunked bodies
  with extensions and trailers; HEAD/204 body suppression; 303/307/302 method
  and body rules, redirect limit, loop detection, cross-origin `Authorization`
  stripping; cookie domain/path/Secure/HttpOnly/SameSite/expiry/deletion;
  cache fresh hit, `no-store`, conditional 304 revalidation, `no-cache`,
  `Vary`, disabled cache; gzip, zlib, and raw deflate response decoding and
  corrupt CRC/length/oversize errors; malformed status/headers/Content-Length/
  chunk framing; head/header/line/body limits; read timeout; close-delimited
  HTTP/1.0/Connection: close bodies; charset and invalid UTF-8 errors; header
  injection rejection; direct decompressor CRC/length/output-cap tests.
- **`crates/vanta-network/tests/tls_phase7.rs` (7 tests):** spawns a local
  rustls server using public test-only fixtures in `tests/fixtures/tls/`
  (test CA, `localhost` cert with DNS+IP SAN, wrong-host cert, expired cert,
  self-signed cert). Tests assert valid CA succeeds over DNS and IP SAN;
  untrusted issuer, hostname mismatch, expired certificate, and self-signed
  certificate each fail with a typed TLS error; a source scan asserts no
  insecure verification API/option is present. Verification stays enabled for
  every test via `Client::with_root_certificates`.
- **`tests/loader_phase7.rs` (7 tests):** document -> stylesheet -> external
  script -> inline script request order; parsed CSS applied through
  `compute_styles`; final URL after redirect used for relative resources;
  page event-loop microtask/timer ordering and console output; script syntax/
  runtime errors record `PageError::Script` with stack frames while later
  scripts still execute; unsupported script types skipped with reasons;
  missing subresource/failed HTTP status errors and subresource limit;
  HTML diagnostics preserved; malformed charset/UTF-8 returns typed errors.
- **Fixtures:** `tests/fixtures/network/` (gzip/zlib/raw/fixed/stored/zeros
  binaries and expected text) and `tests/fixtures/tls/` (test certificates and
  keys with README; public fixtures only, never production trust).
- **Example (manual):** `cargo run --example fetch_url -- <url>` prints
  status, final URL, bytes, redirects, cache status, and total/DNS/connect/
  TLS/read/write timings; `--page` prints loader status, document bytes,
  timing, title, stylesheet/script counts, diagnostics, page errors, and
  console lines. The example has no verification-disabling flag.

### 7.13 Phase 8 browser shell and storage

All Phase 8 tests are headless; no display or GPU adapter is needed.

- **`crates/vanta-storage` unit tests (6):** in-memory schema creation,
  history append/order/limit, session replacement/ordering/active flag
  validation, schema version reporting, invalid input rejection, and
  integrity/error behavior; `#![forbid(unsafe_code)]`.
- **`tests/storage_phase8.rs` (2):** file-backed profile history and session
  tabs persist across reopen; corrupt files and unsupported newer schema are
  rejected without overwriting data; SQL-injection-like URL/title strings are
  stored as literal text via bound parameters.
- **`tests/browser_phase8.rs` (10):** uses local loopback HTTP/raw TCP servers
  only (including a TLS-handshake-failure server), a temporary SQLite profile,
  and the toolkit-independent `BrowserSession`.
  - Headless navigation renders real fetched HTML/CSS through layout and CPU
    paint; page JS mutates DOM, styles update; chrome composition and page
    viewport clip/translation; loading/final pixels differ appropriately.
  - Unified host event dispatch invokes Rust DOM and JS listeners with shared
    target/phase, cancellation and stop-propagation behavior.
  - Window-coordinate click reaches page JS and Rust listeners; link click
    navigates; canceled link click is suppressed; text input focuses an input,
    emits `input` with `data`, and updates rendered value.
  - Chrome buttons: back/forward traverse per-tab history, reload refetches;
    address-bar editing/navigation, invalid-address error page; new tab,
    select, close; loading indicator visible while fetching and gone after.
  - Plain error pages for connection refusal and TLS handshake failure include
    typed error classes, plain headings, and URL/error detail.
  - SQLite session restore recreates saved tabs lazily (selecting a restored
    tab loads it) and successful loads append history; corrupt profile leaves
    an in-memory working session with a status notice.
  - Wheel scroll updates `scroll_y` unless canceled; partial address damage
    repaints only the dirty rect; resize and full repaint update geometry.
- **Binary/CLI checks (manual, verified):** `cargo run -- --help` prints
  usage/options and exits 0. Running the binary in this display-less VM exits
  1 with the winit error that neither `WAYLAND_DISPLAY`, `WAYLAND_SOCKET`, nor
  `DISPLAY` is set. **The window path, input mapping in `vanta-app`, and GPU
  presentation were not executed or visually verified.**
- **Benchmarks:** `cargo bench --bench phase8` measures headless startup work,
  navigation to first layout over loopback, and full/dirty repaint; see
  `docs/PERFORMANCE.md`.

## 8. Fuzzing and property testing (planned)

- **Fuzzing:** `cargo-fuzz` targets for `parse_document`, `Tokenizer`, and
  `serialize_document`; also `png::decode_png` and `inflate::zlib_decompress`
  (Phase 5) for untrusted image bytes. Goals: no panics, no aborts, no
  excessive allocation, and every error span valid. Run locally and in
  scheduled CI. Add crashing inputs as regression tests. No fuzz target exists
  yet.
- **Properties:** parse -> serialize -> parse must yield an equivalent
  serialized tree for supported inputs; tokenizing must always consume input or
  reach EOF; DOM operations preserve acyclic parent/sibling links.
- **Limits under fuzzing:** run with small `max_nodes` and `max_errors` values
  to exercise limit paths cheaply.

## 9. Test data policy

- UTF-8 source files. Declare unusual characters clearly or use escapes.
- Small, focused inputs inline in tests; larger real-world-like samples in
  `tests/fixtures/`.
- Record source and licence for any third-party test data. Never copy tests
  from a browser engine that conflicts with our licence or independence rules.
- Do not commit personal data, real credentials, or live tracking identifiers.

## 10. Adding a regression test

1. Reduce the defect to the smallest input and observable wrong behavior.
2. Add a test in the lowest layer that exposes the defect, named for the
   expected behavior.
3. Run it and confirm it fails for the expected reason.
4. Fix the implementation.
5. Re-run the focused test, then `cargo test --workspace`.
6. If the defect was a security issue, update `docs/SECURITY.md` if a new
   threat class or control changed.

## 11. What tests must not do

- Call the network, read environment-specific absolute paths, or depend on
  wall-clock time.
- Assert through private fields to make a public-contract bug pass.
- Use `unwrap()` on a result that might reveal a real failure without a useful
  message; prefer assertions with context.
- Weaken an assertion, delete a test, or widen a tolerance to hide a regression.
- Claim standards compliance from a small fixture set.

## 12. Current Phase 8 results

Last run: 2026-12-16, Rust 1.100.1 (cargo 1.100.1), Node v24.22.1 present for
the differential check; no display server or GPU adapter on the VM.

- `cargo test --workspace`: **243 tests passed, 0 failed, 0 ignored**.
  Breakdown: `vanta-core` 6 unit tests, `vanta-dom` 2 unit tests,
  `vanta-html` 32 unit tests, `vanta-network` 1 unit test,
  `vanta-renderer` 11 unit tests, `vanta-storage` 6 unit tests,
  `tests/dom.rs` 9, `tests/dom_interfaces.rs` 10, `tests/events.rs` 7,
  `tests/error_recovery.rs` 8, `tests/fixtures.rs` 2, `tests/fragments.rs` 8,
  `tests/serializer.rs` 9, `tests/tokenizer.rs` 9,
  `tests/tree_construction.rs` 16, `tests/css_tokenizer.rs` 8,
  `tests/css_parser.rs` 6, `tests/css_selectors.rs` 7,
  `tests/css_style.rs` 13, `tests/layout_phase4.rs` 9,
  `tests/render_phase5.rs` 8, `tests/js_phase6.rs` 12,
  `tests/js_node_diff.rs` 1, `tests/network_phase7.rs` 17,
  `tests/loader_phase7.rs` 7, `crates/vanta-network/tests/tls_phase7.rs` 7,
  `tests/browser_phase8.rs` 10, and `tests/storage_phase8.rs` 2. The headless
  GPU test reports `ok` by skipping with a printed message because this VM has
  no wgpu adapter; it did not execute a GPU render (ADR-0027).
- `cargo fmt --all -- --check`: pass (rustfmt 1.11.0).
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
  (clippy 0.1.100).
- Focused Phase 8 runs during development:
  `cargo test --test browser_phase8 --test storage_phase8` 12 passed;
  `cargo test -p vanta-storage` 6 unit tests passed.
- `cargo build --bin vanta` succeeded. `./target/debug/vanta --help` printed
  usage and exited 0. With no display, running the binary exited 1 with
  `vanta: cannot create window event loop: ... neither WAYLAND_DISPLAY nor
  WAYLAND_SOCKET nor DISPLAY is set.` No window or GPU frame was observed.
- Phase 8 benchmark medians (`cargo bench --bench phase8`, headless CPU path,
  AMD Ryzen 7 3800X, 2 logical CPUs, rustc 1.100.1): startup to first full
  frame (blank tab, in-memory profile) **1.302 ms**; navigation to first layout
  (loopback HTTP + CSS + layout) **4.559 ms**; full-window repaint 1024×768
  **2.298 ms**; dirty address-field repaint **0.069 ms**; dirty page-viewport
  repaint (scroll) **2.327 ms**. Details and methodology are in
  `docs/PERFORMANCE.md`.
- Phase 7 benchmark medians (unchanged, `cargo bench --bench phase7`): request
  build 54.3 ns/request; Content-Length response parse 1.93 µs; chunked parse
  1.47 µs; gzip decode 9.49 µs (76 → 2564 bytes, 270.1 MB/s); deflate decode
  10.69 µs (64 → 2564 bytes, 239.8 MB/s); loopback keep-alive HTTP GET
  22.32 µs/request.
- Earlier phase results remain valid: Phase 6 Node differential matched
  byte-for-byte; external WPT tree-construction probe 1963/1973; external CSS
  parsing probe 277/277. No claim of full conformance is made.
- Phase 8 tests use only local loopback servers and temporary SQLite files; no
  test uses the public internet. HTTPS success through the browser session is
  not covered by these tests (Phase 7 covers TLS success in network/loader
  tests).

## 13. Phase 9 results (2026-12-16)

- `cargo fmt --all -- --check`: pass (rustfmt 1.11.0).
- `cargo clippy --workspace --all-targets -- -D warnings`: pass (clippy 0.1.100).
- `cargo test --workspace`: **269 tests passed, 0 failed, 0 ignored**.
  - Unit tests (64): `vanta-core` 6, `vanta-dom` 2, `vanta-html` 32,
    `vanta-network` 1, `vanta-renderer` 14, `vanta-storage` 9.
  - Integration tests (205): `browser_phase8` 10, `css_parser` 6,
    `css_selectors` 7, `css_style` 13, `css_tokenizer` 8, `dom` 9,
    `dom_interfaces` 10, `error_recovery` 8, `events` 7, `fixtures` 2,
    `fragments` 8, `js_node_diff` 1, `js_phase6` 12, `layout_phase4` 9,
    `loader_phase7` 7, `network_phase7` 17, `render_phase5` 8,
    `security_phase9` 12, `serializer` 9, `storage_phase8` 2, `tokenizer` 9,
    `tree_construction` 16, `phase9_js` 8, `tls_phase7` 7.
  - Phase 9 adds `tests/security_phase9.rs` (12: CSP, CORS, mixed content,
    SameSite/PSL/prefix cookies, cache privacy, layout depth, web storage,
    profile permissions), `crates/vanta-js/tests/phase9_js.rs` (8: step
    budget, console/array bounds, merge sort, Web Storage, secure context),
    and 3 `vanta-storage` origin storage/migration tests. The headless GPU
    test still skips with a printed message (no adapter on the VM).
- `cargo audit`: exit 0 (273 lockfile packages, 0 vulnerabilities).
- `cargo deny check`: exit 0 (`advisories ok, bans ok, licenses ok, sources ok`).
- Fuzzing: 5 cargo-fuzz targets built and short 10-second runs completed
  (see `docs/FUZZING.md`).
- Real-page tool: `vanta-headless` loaded 7 real HTTPS/HTTP sites; all exited
  0 and produced 1024×768 PNG output (`docs/COMPATIBILITY_PHASE9.md`).
- Standalone checks: network/TLS/loader tests, storage tests, and the final
  security suite pass; see logs summarized in `docs/COMPATIBILITY_PHASE9.md`.


## 14. Phase 10 results (2026-12-16)

- `cargo test --workspace`: **303 tests passed, 0 failed, 0 ignored**.
- New Phase 10 coverage:
  - `vanta-renderer` unit tests: JPEG (including a real 250×187 baseline 4:2:0
    fixture), GIF, SVG (including the fuzz-found `viewBox` regression), WebP
    container validation/rejection, and `FontStore`/rasterizer tests.
  - `vanta-font`: 7 unit tests for TTF/OTF/WOFF parsing, metrics, cmap,
    rasterization, and limits.
  - `vanta-style`: 15 `css_style` tests (up from 13) covering `@import`,
    `@font-face`, `object-fit`, and background properties.
  - `tests/assets_phase10.rs`: 5 integration tests covering all decoders,
    loader `@import`/font/image fetching and ordering, `<img>` layout/paint,
    alt/object-fit/background, WOFF fallback, CSP, mixed content, and CORS.
- Fuzz targets: `jpeg_decoder`, `gif_decoder`, `svg_decoder`, `webp_decoder`,
  `font_parser`; short runs and the SVG crash fix are recorded in
  `docs/FUZZING.md`.
- Benchmarks: `cargo bench --bench phase10`; numbers in
  `docs/PERFORMANCE.md`.
- Real-site run: release `vanta-headless` on the same seven sites; PNGs and
  summaries in `docs/compat/phase10/`, comparison in
  `docs/COMPATIBILITY_PHASE10.md`.
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`: pass.


## 15. Phase 11 results (2026-12-16)

- `cargo fmt --all -- --check`: pass (rustfmt 1.11.0).
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
  (clippy 0.1.100).
- `cargo test --workspace`: **313 tests passed, 0 failed, 0 ignored**.
  - Phase 11 additions:
    - `tests/chrome_phase11.rs` (4): embedded Space Grotesk/JetBrains Mono
      defaults on a plain page with no web font, named font families on every
      text run, real text advances vs bitmap metrics, zero missing glyphs;
      dark error page tokens, what-happened/what-to-do/Retry content, Retry
      hit-testing and click-to-reload; loading bar accent pixel and focused
      address ring pixel; public token contrast/geometry checks.
    - `vanta-font` bundled tests (2): all embedded faces parse and rasterize
      Latin glyphs; OFL licence files are present with the font assets.
    - `vanta-renderer` bundled store test (1): embedded defaults are not
      counted as web entries, unmatched/generic fallback and web-font
      precedence work, and weights select available bundled faces.
    - `vanta-browser` unit tests (3): theme contrast targets, chrome grid and
      bounds, error-only Retry hit testing.
  - Existing browser tests updated to the new theme colours for the window
    background, address field, accent loading bar and error-page background;
    no assertion was removed or weakened.
- Headless screenshots: six full-window PNGs + `.txt` summaries under
  `docs/screenshots/` for four real HTTPS sites (plain and web-font), a
  refused-connection error page (exit 1 after writing the PNG), and an
  in-flight loading capture against a local 4 s-delay server. Every PNG was
  opened and inspected; see `docs/CHROME_DESIGN.md`.
- Window/GPU path: compiled and clippy-clean only; not executed on this VM.

## 16. Phase 16 results (2026-12-16)

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --workspace --all-targets -- -D warnings`: pass.
- `cargo test --workspace`: **385 tests passed, 0 failed, 0 ignored**
  (including new Phase 16 tests below).
- `tests/render_phase16.rs` (2 tests): compares the shared atlas packing,
  padded upload layout, UV math, vertex builder, nearest sampling, clip, and
  blend path (`software_gpu_render`) against the CPU reference rasterizer for
  bundled-font strings and a colored image; failed with 9,064 mismatched
  pixels on the old double-divided UV code and passes with 0 mismatches after
  the fix (channel tolerance 2). Also verifies the 1024×768 self-check frame
  has 0 mismatches through the software shader path.
- `vanta-renderer` unit tests: UV half-texel values normalized once; upload
  row padding to 256-byte copy alignment (`atlas_row_pitch(100) == 512`);
  comparison detects wrong upload pitch, swapped glyph channels, and offset
  glyph rectangles. `png_encode`/existing renderer tests unchanged.
- `tests/browser_phase16.rs` (2 tests): error page shows the real trust-store
  and DNS reasons (not the old generic placeholder) and address normalization
  uses the same parser as headless.
- `vanta-network` unit test: malformed certificates are skipped while a valid
  root remains; all-malformed roots produce an empty store (typed trust-store
  error path).
- `vanta --gpu-selfcheck` on the cloud VM prints `SKIPPED - no wgpu GPU adapter`
  and writes no PNG (honest skip, no fake frame). Real GPU/window run is pending
  on Windows per `docs/WINDOW.md`.
- `docs/screenshots/error-page.png` refreshed and opened: `WHAT HAPPENED` shows
  `connection to '127.0.0.1:1' failed: Connection refused (os error 111)`.

## 17. Phase 17 results (2026-12-16)

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --workspace --all-targets -- -D warnings`: pass.
- `cargo test --workspace`: **421 tests passed, 0 failed, 0 ignored**.
- New Phase 17 tests:
  - `tests/grid_phase17.rs` (8): `min-content`/`max-content`/`fit-content()`
    tracks, intrinsic `minmax()`, dense packing, sticky clamping in scroll
    containers, and content-sized auto-height `minmax(..., 1fr)` rows.
  - `tests/layout_phase17.rs` (3): sticky header at scroll zero, inline box
    splitting around block children, and card width containment.
  - `crates/vanta-js/tests/js_phase17.rs` (7): `WeakMap`/`WeakSet`,
    `Function` constructor, `Proxy`/`Reflect`, `ArrayBuffer`/`DataView`/
    `Uint8Array`/`Int32Array`/`Float64Array`, and BigInt.
  - `crates/vanta-js/tests/dom_phase17.rs` (5) and
    `tests/browser_phase17.rs` (2): live collections, `DocumentFragment`,
    `append`/`prepend`/`before`/`after`/`replaceWith`, `classList.toggle`/
    `replace`, `FormData`, form POST, and `scrollIntoView` host scrolling.
  - `vanta-renderer` WebP tests: VP8L lossless RGB/RGBA real fixtures with
    exact pixels, VP8L-compressed alpha, transforms/LZ77/color cache/
    meta-Huffman groups, and malformed/bounds cases.
- Headless real-site runs (release `vanta-headless`, 1024x768):
  - example.com: `scripts_executed: 1`, `page_errors: 0`,
    `images_loaded: 0`, `layout_diagnostics: 0` (unchanged).
  - Hacker News: `scripts_executed: 1`, `page_errors: 0`,
    `images_loaded: 3`, `layout_diagnostics: 0` (unchanged).
  - rust-lang.org: `scripts_executed: 4`, `page_errors: 0`,
    `images_loaded: 13`, `layout_diagnostics: 0` (unchanged).
  - Wikipedia "Web browser": `scripts_executed: 4`, `page_errors: 0`,
    `images_loaded: 23`, `layout_diagnostics: 0` (down from 2).
  - BBC News: `scripts_executed: 55` of 58, `page_errors: 0` (down from 4),
    `images_loaded: 21` (from 20), `layout_diagnostics: 0` (down from 55).
  - GNU software: `www.gnu.org` timed out from the sandbox; no refreshed run.
    The Phase 15 local-mirror screenshot was retained.
- Refreshed screenshots opened and inspected: `plain-example.png`,
  `plain-hacker-news.png`, `webfont-rust-lang.png`,
  `plain-wikipedia-web-browser.png`, `plain-bbc-news.png`; unchanged
  `error-page.png`, `loading-state.png`, and retained `plain-gnu.png` also
  opened.
