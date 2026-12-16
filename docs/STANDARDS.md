# Standards and Conformance Map

Status date: 2026-12-16.

VANTA targets web standards where they are testable and practical, and records limits instead of hiding them. This file lists the standards that govern each subsystem, the current Phase 1–7 scope, known limitations, and how conformance will be tested. Phases 1–2 have a measured development probe against external WPT tree-construction fixtures (including fragment parsing). Phase 3 has a measured development probe against external `css-parsing-tests` JSON fixtures. Phase 4 layout has deterministic geometry/snapshot tests and benchmarks but no WPT/reftest layout harness. Phase 5 rendering has CPU-reference pixel assertions on small fixtures and a headless wgpu smoke test that skipped with `NoAdapter` on the build VM; it has no screenshot/browser comparison corpus. None of these is a full html5lib-tests, CSS WPT, or web-platform-tests conformance claim.

## Standards map

| Subsystem | Primary standards | Status |
|---|---|---|
| HTML parsing | WHATWG HTML Living Standard: tokenization, tree construction, serialization, fragments, named character references; WHATWG Infra (reviewed 2026-12-16) | Phases 1–2 implemented for HTML documents and fragments; external WPT tree-construction probe: 1963/1973 passed, 0 fragment skips, 10 known failures (fragments 206/206). No full conformance claim. |
| DOM | WHATWG DOM Living Standard; WHATWG HTML document interfaces; Web IDL (for later bindings) | Phase 2 implemented Rust-level interfaces, traversal, checked mutations, attributes/class list, document-tagged `NodeId`, events foundation, and HTML fragment `innerHTML`/`outerHTML`. No Web IDL/JS bindings, live collections, selectors, or shadow DOM yet. |
| Encoding | WHATWG Encoding Standard | Not implemented beyond a UTF-8/us-ascii charset check in `vanta-network::Response::text` (other charset parameters return `UnsupportedCharset`; invalid UTF-8 returns `InvalidText`). No BOM byte sniffing, meta-charset, or legacy encodings. HTML/CSS parsers still take `&str`. |
| CSS and style | CSS Syntax 3, Selectors 4 (subset), CSS Cascading and Inheritance, CSS Values and Units, CSS Color (subset), CSS Media Queries (subset), property specs (Display, Box Model, Positioning, Overflow, Flexbox, Text, Fonts) | Phase 3 implemented for the documented subset, extended in Phase 4: CSS Syntax tokenizer/parser and An+B; selector subset with DOM matching and specificity; `@media` subset; cascade/inheritance/CSS-wide keywords; 53 computed longhands and documented shorthands including layout-needed properties. External CSS parsing probe: 277/277 passed across 9 files, 14 files skipped with reasons (byte-encoding stylesheets and CSS Color 3/4/5). _No full CSS conformance or modern-site compatibility claim._ Grid placement properties, transforms, calc(), and later CSS features are not implemented. |
| Layout | CSS Box Model, CSS Display, CSS Inline Layout, CSS Text, CSS Positioning, CSS Overflow, CSS Flexbox (supported property set); CSS Grid is a known gap | Phase 4 implemented for the documented scope in `vanta-layout`: box model/box tree, block flow/margin collapsing, inline formatting/line breaking/white-space via `FontMetrics` (`SimpleFontMetrics` test metrics), relative/absolute/fixed positioning and basic z-order, flexbox for supported flex properties, overflow/clipping/scroll extents and offsets, and box-tree snapshot. Grid layout (`UnsupportedDisplayGrid` + block fallback) and sticky positioning (`UnsupportedPositionSticky` + normal flow) are explicit known gaps. No WPT/reftest layout suite has run; no full CSS Layout conformance claim. |
| Rendering | PNG (ISO/IEC 15948) subset, zlib RFC 1950, DEFLATE RFC 1951; CSS Compositing/Blending source-over alpha; CSS Color byte values; wgpu API/WebGPU concepts; no browser pixel-output standard | Phase 5 implemented for the documented scope in `vanta-renderer`: display list from layout, CPU reference rasterizer, 5×7 ASCII bitmap text matching `SimpleFontMetrics` advances (non-ASCII counted missing, not drawn), in-house PNG/DEFLATE decoder with limits, clipping/alpha/basic z-order, dirty-region repaint, wgpu headless + winit window paths compiled but not executed on the GPU-less/display-less build VM. Tests: 11 unit + 8 integration (pixel checks on fixtures; GPU test skipped with `NoAdapter`). No screenshot/browser pixel-comparison claim. |
| JavaScript | ECMA-262; WHATWG HTML event loop/timers; Web IDL (subset) | Implemented for a documented Phase 6 subset only (ES grammar, built-ins, DOM bindings, microtasks/timers); no test262 run and no conformance claim. Phase 7 adds loader-level `<script>` execution after parsing, not parser-integrated/defer/async/module scheduling. |
| URL and Fetch | WHATWG URL, WHATWG Fetch, WHATWG Infra | Phase 7 implements a strict http/https URL subset (`Url::parse`/`join`), 301/302/303/307/308 redirect handling, and sequential resource loading of documents, stylesheets, and scripts via `vanta-loader`. No WHATWG URL conformance claim (no IDNA, percent normalization, credentials, non-HTTP schemes); no Fetch API in JS, CORS, or streaming fetch. |
| Networking | RFC 9110 (HTTP semantics), RFC 9111 (caching), RFC 9112 (HTTP/1.1), RFC 9113 (HTTP/2), RFC 9114 (HTTP/3 when feasible); DNS RFCs | Phase 7 implements a first-party HTTP/1.1 client subset (Content-Length/chunked/close-delimited, keep-alive pool, redirects, in-memory cache with freshness/validators/`Vary`, typed errors, limits, timeouts) and gzip/deflate (RFC 1952/1950/1951). No HTTP/2 or HTTP/3, no proxy/auth/streaming/cancellation, no DNS cache/timeout, no RFC conformance suite. |
| TLS | RFC 8446 (TLS 1.3), certificate/hostname validation per RFC 5280 and related PKIX standards; TLS 1.2 for compatibility where required | Phase 7 uses rustls 0.23.49 (TLS 1.2/1.3, `ring` provider) with `rustls-native-certs` OS roots or explicit test/custom roots. Chain, validity, and hostname/IP verification are always enabled; ALPN advertises only `http/1.1`. Local positive/negative tests cover valid CA, untrusted issuer, hostname mismatch, expired, and self-signed certs. No revocation/CT/ECH/PQ/client certificates; no external TLS interop suite run in automated tests. |
| Cookies and web security | RFC 6265bis (cookies), W3C CSP3, Secure Contexts, Permissions; mixed content and same-origin rules from WHATWG HTML/Fetch | Phase 9 implements an in-memory cookie jar with vendored Public Suffix List, SameSite request contexts (subresource + link navigation), `__Secure-`/`__Host-` prefixes, IP/public-suffix Domain rejection, and cache privacy for Cookie/Set-Cookie. `vanta-security` provides a CSP subset (headers/meta/nonces/`upgrade-insecure-requests`), same-origin/CORS checks (loader resources; no JS Fetch), mixed-content blocking, and secure-context helpers. Not implemented: permissions UI/policy, CSP hashes/`strict-dynamic`/report-only/`frame-ancestors`/inline style attributes, partitioned/persistent cookies, HSTS, OS sandbox, site isolation, Trusted Types. No WPT security conformance claim. |
| Testing suites | html5lib-tests, web-platform-tests (WPT), test262, CSS WPT, css-parsing-tests | Development-only probes: `tools/tree_construction_probe.py` (WPT tree construction, full documents and fragments separately) and `tools/css_parsing_probe.py` (external `css-parsing-tests` JSON fixtures). Results and skips are recorded in `docs/KNOWN_GAPS.md`. Full runners are planned for later phases. |

## Phase 1 HTML scope

### Implemented scope

- **Input:** already-decoded UTF-8 text (`&str`). One leading U+FEFF BOM is removed. CRLF and lone CR are normalized to LF before tokenization. Byte spans in diagnostics refer to the preprocessed input.
- **Tokenizer:** WHATWG-aligned state machine for HTML documents: Data; tag open/end tag open/tag name; attribute name and values (double-quoted, single-quoted, unquoted, missing value); self-closing start tag; comment start/comment/end states and bogus comments; DOCTYPE name and PUBLIC/SYSTEM identifier states with force-quirks; processing-instruction open/target/after-target/data/questionable states with `xml`/`xml-stylesheet` target rejection; RCDATA; RAWTEXT; script data, escaped, and double-escaped states; PLAINTEXT; CDATA section states gated on foreign content. Duplicate attributes are dropped with a diagnostic.
- **Character references:** named references from a generated WHATWG `entities.json` table with longest-match behavior, legacy names without semicolons, and the attribute lookahead exception; numeric decimal/hex references with the standard replacement/remapping rules and diagnostics.
- **Tree construction:** insertion-mode state machine for HTML document parsing, including implied `html`/`head`/`body`, DOCTYPE quirks classification, text-mode tokenizer switching, scope checks and implied end tags, active formatting elements with reconstruction and the adoption agency algorithm, table insertion modes with foster parenting, template insertion modes with template contents, frameset modes, processing-instruction insertion, and foreign-content (SVG/MathML) handling with attribute namespaces. The reviewed live specification folds select parsing into the in-body mode; there are no separate `in select` modes.
- **Error recovery:** malformed input recovers where the standard requires it and always produces typed diagnostics rather than panics for parse errors. Diagnostic and node caps are enforced; dropped diagnostics are counted and node-cap exhaustion returns a fatal error with the partial tree.
- **Serialization:** fragment serialization algorithm for a node subtree plus document serialization: element tags, qualified attributes in insertion order, void elements, raw-text elements, text/attribute escaping, comments, processing instructions, name-only doctypes, and template contents. Explicit work-stack implementation.
- **Fragment parsing (Phase 2):** WHATWG HTML fragment parsing algorithm with `FragmentContext` (namespace, local name, attributes, quirks mode, form ancestor), context-selected tokenizer state, `reset_insertion_mode`, foreign/integration rules, and `innerHTML`/`outerHTML` getters and setters using a temporary document and staging import.

### Known limitations and explicit non-claims

- **No `insertAdjacentHTML`, `document.write`, or script-driven parsing.** `innerHTML`/`outerHTML` and context element fragment parsing exist; other HTML mutation entry points are not implemented.
- **No encoding detection or decoding.** No WHATWG Encoding implementation yet. Input must already be text; meta charset, BOM-based byte sniffing, and legacy encodings are out of scope.
- **No streaming parser.** The full input string must be available; incremental input is future work.
- **Scripting flag, not scripting.** `ParseOptions` exposes a scripting flag used for `<noscript>` handling. No script executes, and DOM state that depends on scripts is not modeled.
- **Frameset behavior** is implemented to the extent covered by the tree-construction probe and integration tests; legacy browsing-context behavior is outside Phase 1.
- **External WPT tree-construction probe:** 1973 total, 1963 passed, 10 failed, 0 fragment tests skipped; full documents 1757/1767, fragments 206/206. Six failures are `scripted_*` cases requiring JavaScript; four are `webkit02.dat` `<selectedcontent>` cases not present in the reviewed live specification. No full html5lib-tests tokenizer or WPT browser suite has been run, and no full conformance pass rate is claimed.
- **Processing instructions** follow the reviewed live specification snapshot; upstream tests or other engines may lag or diverge on newer changes.
- **Serializer limits:** doctypes emit only `<!DOCTYPE name>`; `noscript` text is always treated as raw text regardless of the scripting flag; legacy `serialize_node` returns an empty string for an unknown handle, while checked serializers reject foreign/unknown handles. Serialization is not byte-identical for malformed input.
- **No HTML sanitizer contract.** Serializer output is for tree round-tripping and diagnostics; it is not a security boundary for untrusted HTML embedding.
- **No full conformance claim.** Passing VANTA's own tests and the external tree-construction probe proves only the covered cases.

### Conformance test approach

- Phase 1 uses unit tests per tokenizer state family, character-reference tables, DOM invariants, tree-builder insertion modes, error recovery, and serializer behavior.
- Workspace integration tests parse fixtures through the public API, serialize them, and check structural round-trip.
- Development probe: `tools/tree_construction_probe.py <fixture-dir>` runs external WPT tree-construction `.dat` fixtures through `examples/dump_tree`, enables fragments with `VANTA_FRAGMENT_CONTEXT`, and reports full-document and fragment counts separately. It is not part of the normal test suite; fixtures are not vendored. Last result: 1973 total, 1963 passed, 10 failed, 0 skipped (fragments 206/206).
- Future conformance runners:
  1. **html5lib-tests** tokenizer and tree-construction `.dat` files, with a harness implementing their JSON tree format and normalized parse-error matching. Report pass/fail/skip counts per file with the suite commit.
  2. **web-platform-tests** HTML parsing, DOM, CSS, and other areas, using a real browser test harness once the browser shell exists. Report exact test/skip counts; never generalize from a subset.
- Encodings require a separate byte-input decode step before the tokenizer; tests for Encoding are added with networking.

## Standards per future subsystem

### DOM (Phase 2)

- **Status:** implemented for the documented Rust API scope in Phase 2.
- **Standards:** WHATWG DOM (node hierarchy, mutation algorithms, traversal, `DOMTokenList`, events), WHATWG HTML for `Document`, `Element`, `HTMLElement`-style metadata, fragment parsing, and `innerHTML`/`outerHTML`, WHATWG Infra for ordered maps/lists/strings, Web IDL for later JS binding signatures.
- **Approach:** unit and integration tests for interfaces, traversal order, mutation algorithms and hierarchy/cycle errors, cross-document handle rejection, fragment contexts and `innerHTML`/`outerHTML`, and event dispatch order/cancellation. WPT DOM tests require a browser/JS harness and are deferred.
- **Non-claims:** no Web IDL/JS bindings, live collections, selectors, shadow DOM, mutation observers, ranges, predefined UI events, or event-loop timers yet.

### CSS and style (Phase 3, extended in Phase 4)

- **Status:** implemented for the documented subset (ADR-0014 through
  ADR-0017, amended by ADR-0018 through ADR-0021).
- **Standards:** CSS Syntax Level 3; Selectors Level 4 subset; CSS Cascading
  and Inheritance with the documented origin/importance order; CSS Values and
  Units subset; CSS Color subset; CSS Media Queries subset; CSS Display, Box
  Model, Positioning, Overflow, Flexbox, Text, and Fonts for the supported
  properties.
- **Implemented evidence:** custom tokenizer/parser with recovery and bounded
  diagnostics; An+B official cases 128/128; selector parsing/specificity/
  matching tests; cascade/inheritance/computed-value tests; external
  `css-parsing-tests` probe 277/277 across component values, declarations,
  blocks, rules, stylesheets, and An+B; 14 skipped files printed with reasons;
  computed values for all 53 longhands (30 core + 23 layout properties added
  for Phase 4).
- **Approach:** parser tokenizer/error-recovery tests; selector matching and
  specificity tables; cascade/inheritance tests; computed values for all 53
  longhands; external CSS parsing probe; benchmarks in `benches/phase3.rs`.
- **Limits / non-claims:** no full CSS Color 4/5 functions or full named-color
  table; no `calc()`/`min()`/`max()`/`clamp()`; no `revert`/`revert-layer`;
  no cascade layers, animations, transitions, custom properties, selector
  namespaces, pseudo-elements, `:nth-child(... of ...)`, or live form state;
  unsupported `@media` features skip the whole rule; no pixel compatibility
  claims; no WPT CSS browser harness exists.

### Layout (Phase 4)

- **Status:** implemented for the documented Phase 4 scope (ADR-0018 through
  ADR-0021).
- **Standards:** CSS Box Model, CSS Display, CSS Inline Layout, CSS Text,
  CSS Positioning, CSS Overflow, CSS Flexbox for the supported property set;
  CSS Grid Layout is an explicit known gap (block fallback plus
  `UnsupportedDisplayGrid`); sticky positioning is a known gap (normal flow
  plus `UnsupportedPositionSticky`).
- **Implemented evidence:** `tests/layout_phase4.rs` (9 deterministic tests)
  covers box sizing/auto margins, block margin collapsing, line breaking/
  white-space/alignment, relative/absolute/fixed positioning and basic
  z-order, flex row/column/wrap/grow/shrink/order/gaps/reverse/auto margins,
  overflow/clipping/scroll offsets, grid/sticky diagnostics, and a golden
  box-tree snapshot. Benchmarks in `benches/phase4.rs` on the same fixtures
  as the Phase 3 style benchmarks; numbers in `docs/PERFORMANCE.md`.
- **Approach:** deterministic geometry tests with injected `FontMetrics`
  (`SimpleFontMetrics` built in); snapshot test prints the box tree; future
  work includes a WPT/reftest layout harness.
- **Non-claims:** no grid layout, sticky positioning, floats, bidi/shaping,
  vertical-align, min/max sizes, aspect-ratio, justify expansion, full CSS
  stacking order, scrollbars, incremental relayout, or deep-tree/overflow
  hardening. Text widths use test metrics, not real font shaping. No claim of
  pixel-accurate rendering or full CSS Layout conformance.

### Rendering (Phase 5)

- **Status:** implemented for the documented Phase 5 scope (ADR-0022 through
  ADR-0027); see [specs/05-renderer.md](specs/05-renderer.md) and
  [KNOWN_GAPS.md](KNOWN_GAPS.md).
- **Standards:** PNG (ISO/IEC 15948) for the supported non-interlaced 8-bit
  subset, zlib RFC 1950 and DEFLATE RFC 1951 for decompression, CSS
  Compositing/Blending source-over alpha and CSS Color byte values as consumed
  from Phase 3/4, wgpu/WebGPU concepts for the GPU pipeline. There is no
  single standard for browser pixel output; compatibility is measured by test
  corpora, not by an engine standard.
- **Implemented evidence:** `tests/render_phase5.rs` (8 integration tests,
  CPU-reference pixel assertions on `simple.html`, `malformed.html`, a layout
  fixture, direct display lists, PNG/placeholder draw, dirty repaint, PNG
  variants and corrupt/limited inputs) and 11 `vanta-renderer` unit tests.
  Text is a first-party 5×7 bitmap font for printable ASCII; non-ASCII
  characters are not drawn and are counted in `missing_glyphs` (no real font
  shaping). The wgpu headless and winit window paths compile and pass clippy
  but were not executed on the build VM (no adapter, no display server).
- **Approach / non-claims:** CPU-side display-list and pixel tests; GPU smoke
  tests skip clearly with a message when no adapter exists and never fake a
  pass. No visual regression baseline, GPU-vs-CPU comparison, screenshot
  corpus, or browser/website visual compatibility claim exists yet. Full CSS
  stacking/opacity/transforms, non-PNG formats, image loading, font shaping,
  antialiasing, and GPU partial redraw are known gaps.

### JavaScript (Phase 6)

- **Standards:** ECMA-262 language semantics (documented subset), WHATWG HTML
  event loop/timers ordering model adapted to a deterministic virtual clock,
  WHATWG Console diagnostics, and a narrow hand-written DOM binding subset
  (not Web IDL generated).
- **Implemented evidence:** `tests/js_phase6.rs` (12 integration tests:
  core fixture with 100+ assertions, parser/AST and depth limits, negative
  syntax and early-error tables, DOM mutation visible after `compute_styles`
  and `layout_document`, capture/target/bubble event dispatch, once/passive/
  removal, deterministic microtask-vs-timeout ordering, `advance_time`,
  stack traces/uncaught callback errors, exception unwinding, loop caps) and
  `tests/js_node_diff.rs` (byte-for-byte console output check against Node
  for `tests/fixtures/phase6_differential.js`, skipped with a printed message
  when Node is absent; Node is never a dependency).
- **Deliberate deviations:** UTF-8 scalar-value string indexing/length
  instead of UTF-16 code units; reference counting without cycle collection;
  deterministic virtual clock with no HTML timer nesting clamp; JS event
  listeners stored in the runtime rather than the Phase 2 DOM.
- **Non-claims:** no test262 run or ECMAScript conformance percentage; no
  real-website compatibility. Phase 7 provides loader-level page-load script
  execution only (no parser-integrated scheduling, defer/async, or modules).
  Full subset and gaps are in `docs/specs/06-javascript.md`,
  `docs/specs/07-networking.md`, and `docs/KNOWN_GAPS.md`.

### Networking, URL, TLS, cookies (Phase 7)

- **Status:** implemented for the documented Phase 7 subset (ADR-0031, ADR-0032; spec `docs/specs/07-networking.md`).
- **Standards referenced:** WHATWG URL/Fetch/Encoding models, RFC 9110/9111/9112, RFC 9113/9114 (not implemented), RFC 8446, RFC 5280/PKIX, RFC 6265bis, RFC 1952/1950/1951.
- **Implemented evidence:** `tests/network_phase7.rs` (17 tests, local HTTP/1.1 server): URL parse/join/rejections, GET/timing, keep-alive reuse (one connection for two requests), chunked bodies/extensions/trailers, HEAD/204 body suppression, redirects/method/body rules/loops/cross-origin `Authorization` stripping, cookie attributes/matching, cache fresh hit/no-store/304 revalidation/no-cache/`Vary`, gzip/zlib/raw deflate decoding and CRC/length corruption, header/body/decompression limits, timeout, close-delimited bodies, charset/UTF-8 errors, header-injection rejection. `crates/vanta-network/tests/tls_phase7.rs` (7 tests, local rustls server + test CA fixture): valid DNS/IP SAN success, untrusted issuer, hostname mismatch, expired, self-signed, and source guard for no insecure verification API. `tests/loader_phase7.rs` (7 tests): resource dependency order, CSS applied, final-URL relative resolution, microtask/timer ordering, script errors with stack frames while later scripts run, skipped script types, missing subresource errors, limits, HTML diagnostics, malformed text rejection. One cache unit test. No test accesses the public internet.
- **Manual example evidence (not automated tests):** `cargo run --example fetch_url -- https://example.com/` returned HTTP 200 (577 bytes, 27.494 ms) with the system trust store; also local `--page` load of 1 stylesheet and 2 scripts with expected console output and 0 page errors.
- **Benchmark evidence:** `cargo bench --bench phase7`: request build 54.3 ns/request; Content-Length parse 1.93 µs; chunked parse 1.47 µs; gzip 9.49 µs (270.1 MB/s); deflate 10.69 µs (239.8 MB/s); loopback keep-alive GET 22.32 µs/request.
- **Non-claims:** no HTTP/2/3, no WHATWG URL/Encoding/Fetch conformance, no RFC-complete HTTP/cookie/cache claim, no HSTS/CORS/CSP/mixed-content enforcement, no same-origin policy test (no origin policy exists yet), no fuzzing, and no modern-site compatibility claim. There is no insecure TLS mode.

### Storage and browser (Phase 8)

- **Standards:** SQLite file format and SQL semantics; WHATWG HTML session history/navigation where applicable; web storage standards (later) when exposed to pages.
- **Approach:** migration tests, crash-safe write tests (temp file + rename where applicable), private-profile isolation tests, navigation state-machine tests. Browser UI smoke tests depend on available display/GPU environment and must report skips rather than false passes.
- **Implemented (Phase 8, verified scope):** first-party browser chrome model
  and display-list composition; URL-to-loader-to-DOM/style/layout/display-list
  navigation; winit window/event-loop/input mapping code; typed plain error
  pages for network/TLS/HTTP/invalid-address failures; host-coordinated event
  dispatch shared by Rust DOM listeners and JS listeners; SQLite schema v1
  (history and session tabs only) with parameterized SQL and integrity checks.
  Window/GPU presentation is **not** runtime-verified on the display-less
  build VM; only headless session, CPU paint, and real local HTTP/TLS failure
  paths were executed. No claim of platform window-convention conformance.
- **Non-claims:** no WHATWG navigation/session-history conformance, no session
  history traversal across pages beyond the shell's per-tab URL stack, no
  bookmarks/settings/downloads/cookies/cache persistence, no private-profile
  isolation, no CSP/sandbox, no accessibility conformance, no SQLite migration
  test suite beyond version rejection/creation, and no storage encryption.

### Security and compatibility (Phase 9 and continuous)

- **Standards and suites:** W3C CSP3, Secure Contexts, Permissions, Referrer Policy, Mixed Content; WHATWG HTML/Fetch/URL/Encoding security requirements; web-platform-tests security and DOM/CSS/HTML areas; html5lib-tests; test262; RustSec advisories for dependencies.
- **Approach:** threat-model-driven tests for every mitigation; malicious-content corpus; fuzzing of parsers and decoders; isolation/crash tests; reproducible conformance reports with suite commit, platform, pass/fail/skip counts, and known failures.
- **Phase 9 status (2026-12-16):** implemented policy subset and tests listed in `docs/specs/09-security-and-real-sites.md` and `docs/SECURITY_REVIEW_PHASE9.md` §4; 12 integration security tests, 8 JS Phase 9 tests, short fuzz runs (`docs/FUZZING.md`), clean `cargo audit`/`cargo deny check`, and a seven-site headless real-URL run (`docs/COMPATIBILITY_PHASE9.md`). The CSP/CORS/mixed-content rules are a scoped subset, not full WPT conformance; no sandbox/site-isolation/permissions implementation.
- **Non-claims:** no full html5lib/WPT/test262 conformance pass rate and no modern-site compatibility claim (the seven-site headless report is evidence of reachability and failure causes, not compatibility certification).

## Conformance reporting rules

1. State the suite name, exact commit/version, platform, command, date, and pass/fail/skip counts. Never report a vague "mostly passes".
2. Tests skipped because a capability is unimplemented stay in the skip count and are explained; they are not counted as passes.
3. Known failures are listed. A feature with any failing required test is not described as complete.
4. "Works on modern websites" is not a valid claim without a documented corpus and measured results. Phase 1 makes no such claim.
5. Standards compliance is scoped by feature and version; when specifications change, re-run affected tests and update the map.


### Images and fonts (Phase 10)

- **Standards:** JPEG baseline (ITU-T T.81 subset), GIF87a/89a first frame,
  SVG 1.1 subset for `<img>`, WebP RIFF container (RFC 9649) validation only,
  OpenType/TrueType SFNT, WOFF 1.0, CSS Images/Backgrounds (`object-fit`,
  `background-image`, `background-size`, `background-repeat`), CSS Fonts
  `@font-face`, CSS `@import`.
- **Implemented evidence:** unit tests in `vanta-renderer` and `vanta-font`,
  `tests/assets_phase10.rs` (5 integration tests), fuzz targets for JPEG/GIF/
  SVG/WebP/font with short runs in `docs/FUZZING.md`, benchmarks in
  `benches/phase10.rs`, and the seven-site run in
  `docs/COMPATIBILITY_PHASE10.md`.
- **Non-claims:** no JPEG progressive/arithmetic, animated GIF, WebP pixel
  decoding, SVG text/gradients/CSS/filters, WOFF2/CFF2, variable fonts,
  complex shaping/bidi/ligatures, or full OpenType/CSS conformance. No WPT
  image/font suite was run.
