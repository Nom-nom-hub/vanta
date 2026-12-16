# Standards and Conformance Map

Status date: 2026-12-16.

VANTA targets web standards where they are testable and practical, and records limits instead of hiding them. This file lists the standards that govern each subsystem, the current Phase 1 scope, known limitations, and how conformance will be tested. Phase 1 has a measured development probe against external WPT tree-construction fixtures, but it does not claim full html5lib-tests or web-platform-tests conformance.

## Standards map

| Subsystem | Primary standards | Status |
|---|---|---|
| HTML parsing | WHATWG HTML Living Standard: tokenization, tree construction, serialization, named character references; WHATWG Infra (reviewed 2026-12-16) | Phase 1 implemented for HTML documents; external WPT tree-construction probe: 1757/1973 passed, 206 fragment skips, 10 known failures. No full conformance claim. |
| DOM | WHATWG DOM Living Standard; WHATWG HTML document interfaces; Web IDL (for later bindings) | Phase 1 has a minimal arena construction API only. Full DOM is Phase 2. |
| Encoding | WHATWG Encoding Standard | Deferred. Phase 1 accepts decoded UTF-8 `&str`; byte decoding/sniffing arrives with networking and is tracked for Phase 7. |
| CSS and style | CSS Syntax 3, Selectors 4 (subset), CSS Cascading and Inheritance, CSS Values and Units, CSS Color, property specs (Display, Box Model, Inline, Text, Positioning, Flexbox, Grid, Overflow) | Planned for Phases 3–4. No implementation yet. |
| JavaScript | ECMA-262; WHATWG HTML event loop/timers; Web IDL (subset) | Planned for Phase 6. No implementation yet. |
| URL and Fetch | WHATWG URL, WHATWG Fetch, WHATWG Infra | Planned for Phase 7 (URL foundations) and later integration. No implementation yet. |
| Networking | RFC 9110 (HTTP semantics), RFC 9111 (caching), RFC 9112 (HTTP/1.1), RFC 9113 (HTTP/2), RFC 9114 (HTTP/3 when feasible); DNS RFCs | Planned for Phase 7. No implementation yet. |
| TLS | RFC 8446 (TLS 1.3), certificate/hostname validation per RFC 5280 and related PKIX standards; TLS 1.2 for compatibility where required | Planned for Phase 7. Verification always enabled. No implementation yet. |
| Cookies and web security | RFC 6265bis (cookies), W3C CSP3, Secure Contexts, Permissions; mixed content and same-origin rules from WHATWG HTML/Fetch | Planned for Phases 7–9. No implementation yet. |
| Testing suites | html5lib-tests, web-platform-tests (WPT), test262, CSS WPT | Phase 1 has a development-only WPT tree-construction probe (`tools/tree_construction_probe.py`); results are recorded in `docs/KNOWN_GAPS.md`. Full runners are planned for later phases. |

## Phase 1 HTML scope

### Implemented scope

- **Input:** already-decoded UTF-8 text (`&str`). One leading U+FEFF BOM is removed. CRLF and lone CR are normalized to LF before tokenization. Byte spans in diagnostics refer to the preprocessed input.
- **Tokenizer:** WHATWG-aligned state machine for HTML documents: Data; tag open/end tag open/tag name; attribute name and values (double-quoted, single-quoted, unquoted, missing value); self-closing start tag; comment start/comment/end states and bogus comments; DOCTYPE name and PUBLIC/SYSTEM identifier states with force-quirks; processing-instruction open/target/after-target/data/questionable states with `xml`/`xml-stylesheet` target rejection; RCDATA; RAWTEXT; script data, escaped, and double-escaped states; PLAINTEXT; CDATA section states gated on foreign content. Duplicate attributes are dropped with a diagnostic.
- **Character references:** named references from a generated WHATWG `entities.json` table with longest-match behavior, legacy names without semicolons, and the attribute lookahead exception; numeric decimal/hex references with the standard replacement/remapping rules and diagnostics.
- **Tree construction:** insertion-mode state machine for HTML document parsing, including implied `html`/`head`/`body`, DOCTYPE quirks classification, text-mode tokenizer switching, scope checks and implied end tags, active formatting elements with reconstruction and the adoption agency algorithm, table insertion modes with foster parenting, template insertion modes with template contents, frameset modes, processing-instruction insertion, and foreign-content (SVG/MathML) handling with attribute namespaces. The reviewed live specification folds select parsing into the in-body mode; there are no separate `in select` modes.
- **Error recovery:** malformed input recovers where the standard requires it and always produces typed diagnostics rather than panics for parse errors. Diagnostic and node caps are enforced; dropped diagnostics are counted and node-cap exhaustion returns a fatal error with the partial tree.
- **Serialization:** fragment serialization algorithm for a node subtree plus document serialization: element tags, qualified attributes in insertion order, void elements, raw-text elements, text/attribute escaping, comments, processing instructions, name-only doctypes, and template contents. Explicit work-stack implementation.

### Known limitations and explicit non-claims

- **No fragment parsing.** `innerHTML`/`outerHTML`, context elements, and the fragment case of the tree builder are deferred to Phase 2.
- **No encoding detection or decoding.** No WHATWG Encoding implementation yet. Input must already be text; meta charset, BOM-based byte sniffing, and legacy encodings are out of scope.
- **No streaming parser.** The full input string must be available; incremental input is future work.
- **Scripting flag, not scripting.** `ParseOptions` exposes a scripting flag used for `<noscript>` handling. No script executes, and DOM state that depends on scripts is not modeled.
- **Frameset behavior** is implemented to the extent covered by the tree-construction probe and integration tests; legacy browsing-context behavior is outside Phase 1.
- **External WPT tree-construction probe:** 1973 total, 1757 passed, 10 failed, 206 fragment tests skipped. Six failures are `scripted_*` cases requiring JavaScript; four are `webkit02.dat` `<selectedcontent>` cases not present in the reviewed live specification. No full html5lib-tests tokenizer or WPT browser suite has been run, and no full conformance pass rate is claimed.
- **Processing instructions** follow the reviewed live specification snapshot; upstream tests or other engines may lag or diverge on newer changes.
- **Serializer limits:** doctypes emit only `<!DOCTYPE name>`; `noscript` text is always treated as raw text regardless of the scripting flag; `NodeId` values are trusted once valid. Serialization is not byte-identical for malformed input.
- **No HTML sanitizer contract.** Serializer output is for tree round-tripping and diagnostics; it is not a security boundary for untrusted HTML embedding.
- **No full conformance claim.** Passing VANTA's own tests and the external tree-construction probe proves only the covered cases.

### Conformance test approach

- Phase 1 uses unit tests per tokenizer state family, character-reference tables, DOM invariants, tree-builder insertion modes, error recovery, and serializer behavior.
- Workspace integration tests parse fixtures through the public API, serialize them, and check structural round-trip.
- Phase 1 development probe: `tools/tree_construction_probe.py <fixture-dir>` runs external WPT tree-construction `.dat` fixtures through `examples/dump_tree` and reports pass/fail/skip counts. It is not part of the normal test suite; fixtures are not vendored. Last result: 1973 total, 1757 passed, 10 failed, 206 fragment skips.
- Future conformance runners:
  1. **html5lib-tests** tokenizer and tree-construction `.dat` files, with a harness implementing their JSON tree format and normalized parse-error matching. Report pass/fail/skip counts per file with the suite commit.
  2. **web-platform-tests** HTML parsing, DOM, CSS, and other areas, using a real browser test harness once the browser shell exists. Report exact test/skip counts; never generalize from a subset.
- Encodings require a separate byte-input decode step before the tokenizer; tests for Encoding are added with networking.

## Standards per future subsystem

### DOM (Phase 2)

- **Standards:** WHATWG DOM (node hierarchy, mutation algorithms, traversal), WHATWG HTML for `Document`, `Element`, `HTMLElement`, and document metadata, WHATWG Infra for ordered maps/lists/strings, Web IDL for later JS binding signatures.
- **Approach:** unit tests for mutation algorithms and hierarchy errors; event dispatch ordering tests; adapter tests that parse HTML via Phase 1 and compare tree structure through public DOM APIs. WPT DOM tests require a browser/JS harness and are deferred.
- **Non-claims:** no full DOM API until implemented; no event-loop timers until Phase 6.

### CSS and style (Phases 3–4)

- **Standards:** CSS Syntax Level 3, Selectors Level 4 (documented subset), CSS Cascading and Inheritance, CSS Values and Units, CSS Color, CSS Box Model, CSS Display, CSS Inline Layout, CSS Text, CSS Positioning, CSS Flexbox, CSS Grid, CSS Overflow (scope decided per ADR).
- **Approach:** parser tokenizer/error-recovery tests; specificity and selector matching tables; cascade/inheritance tests with computed values; WPT CSS tests once a browser harness exists. Report supported properties explicitly.
- **Non-claims:** no CSS support currently; unsupported properties/selectors must not be treated as implemented. No layout or pixel compatibility claims before Phase 5/9 measurements.

### Layout (Phase 4)

- **Standards:** the CSS specifications above that define geometry and formatting contexts; CSS Writing Modes where in scope; CSS Sizing.
- **Approach:** deterministic geometry tests with a mock font-metrics provider; tests for box model, block/inline formatting, positioning, flex, grid, and overflow; property-based/edge-case tests later.
- **Non-claims:** layout is not implemented. Text shaping and font metrics are abstracted; no claim of pixel-accurate rendering until measured against a reference set in later phases.

### Rendering (Phase 5)

- **Standards:** wgpu API; CSS Color and CSS Compositing/Blending semantics for display-list construction. There is no single standard for browser pixel output; compatibility is measured by test corpora, not by an engine standard.
- **Approach:** CPU-side display-list tests; GPU smoke tests that skip clearly without a device; visual regression harness added later with explicit tolerances. Never fake a pass when no GPU is available.
- **Non-claims:** rendering is not implemented. No website visual compatibility claim without evidence.

### JavaScript (Phase 6)

- **Standards:** ECMA-262 (current edition at implementation), WHATWG HTML event loop, timers, and scripting interfaces, Web IDL for bindings; WHATWG Console for diagnostics if in scope.
- **Approach:** unit tests for lexer/parser/interpreter; test262 runner with reported pass/fail/skip counts by edition and feature once the engine supports enough of the harness; integration tests for DOM bindings, promises, timers, and event loop ordering.
- **Non-claims:** no JS engine exists yet. No claim of ECMAScript conformance before measured test262 results.

### Networking, URL, TLS, cookies (Phase 7)

- **Standards:** WHATWG URL, WHATWG Encoding where response bytes are decoded, WHATWG Fetch as the resource-loading model, RFC 9110–9114 for HTTP, RFC 8446 for TLS 1.3, RFC 5280/PKIX for certificate validation, RFC 6265bis for cookies, DNS RFCs.
- **Approach:** unit tests for URL and HTTP parsing; local test servers; TLS positive and negative tests (untrusted chain, expired certificate, hostname mismatch, protocol mismatch); redirect, cache, and cookie tests. Interoperability tests against real servers use explicit trust configuration and never disable verification.
- **Non-claims:** no network stack exists yet. HTTP/3 is conditional on feasibility after HTTP/1.1 and HTTP/2. There is no insecure TLS mode.

### Storage and browser (Phase 8)

- **Standards:** SQLite file format and SQL semantics; WHATWG HTML session history/navigation where applicable; web storage standards (later) when exposed to pages.
- **Approach:** migration tests, crash-safe write tests (temp file + rename where applicable), private-profile isolation tests, navigation state-machine tests. Browser UI smoke tests depend on available display/GPU environment and must report skips rather than false passes.
- **Non-claims:** no browser shell or storage layer yet.

### Security and compatibility (Phase 9 and continuous)

- **Standards and suites:** W3C CSP3, Secure Contexts, Permissions, Referrer Policy, Mixed Content; WHATWG HTML/Fetch/URL/Encoding security requirements; web-platform-tests security and DOM/CSS/HTML areas; html5lib-tests; test262; RustSec advisories for dependencies.
- **Approach:** threat-model-driven tests for every mitigation; malicious-content corpus; fuzzing of parsers and decoders; isolation/crash tests; reproducible conformance reports with suite commit, platform, pass/fail/skip counts, and known failures.
- **Non-claims:** no conformance pass rate or modern-site compatibility claim exists yet. Such claims require published, reproducible measurements.

## Conformance reporting rules

1. State the suite name, exact commit/version, platform, command, date, and pass/fail/skip counts. Never report a vague "mostly passes".
2. Tests skipped because a capability is unimplemented stay in the skip count and are explained; they are not counted as passes.
3. Known failures are listed. A feature with any failing required test is not described as complete.
4. "Works on modern websites" is not a valid claim without a documented corpus and measured results. Phase 1 makes no such claim.
5. Standards compliance is scoped by feature and version; when specifications change, re-run affected tests and update the map.
