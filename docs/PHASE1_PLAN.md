# Phase 1 Implementation Plan — HTML

Status: completed for the documented scope, with deferred items listed at the end.
This is the historical Phase 1 plan. Phase 2 later closed fragment parsing and
replaced the Phase 1 `NodeId` mismatch limitation with document-tagged handles
(ADR-0010); current contracts are in `docs/specs/` and ADRs 0010–0013.

Phase 1 turns an HTML string into a DOM tree, recovers from malformed markup with recorded diagnostics, and serializes the tree back to HTML. It has no dependency on CSS, layout, JavaScript, or networking. The workspace uses the Rust standard library only; there are no external runtime or dev dependencies.

The machine-readable task plan is in [plans/phase-1.json](plans/phase-1.json). It follows the planner contract: ordered tasks with acceptance criteria, acyclic dependencies, and verification commands.

## Public contract

Crates active in Phase 1:

- `vanta-core` — shared byte spans and source-location helpers for diagnostics.
- `vanta-dom` — compact arena-backed document tree and tree mutation API.
- `vanta-html` — input preprocessing, tokenizer, character references, tree construction, error recovery, and serializer.
- Root `vanta` package — thin facade re-exporting the active crates; hosts workspace integration tests, benchmarks, and examples.

Public API (re-exported from the root facade):

```rust
pub fn parse_document(input: &str) -> ParseResult;
pub fn parse_document_with_options(input: &str, options: ParseOptions) -> ParseResult;
pub fn serialize_document(document: &Document) -> String;
pub fn serialize_node(document: &Document, node: NodeId) -> String;
```

- `ParseResult` contains the `Document`, the recorded `Vec<ParseError>`, and a count of diagnostics dropped after the error cap. Dropped errors are visible, never silent.
- `ParseOptions` controls the diagnostic cap, node cap, and the scripting flag used for `<noscript>` parsing.
- `ParseError` contains a typed `ParseErrorCode` and a `ByteSpan` into the preprocessed input. Errors are observations, not panics; parsing recovers where the HTML standard requires it.
- Input is an already-decoded UTF-8 `&str`. CRLF and lone CR are normalized to LF, and a leading UTF-8 BOM is removed before tokenization.
- Public API versioning: pre-1.0 workspace versions use semantic versioning with breaking changes documented in ADRs and release notes. Additive APIs (new options with defaults, new error variants) are non-breaking where exhaustive matching is not promised; any removal, rename, or behavior change to parsing/serialization is documented as breaking. No API stability promise extends beyond the Phase 1 scope.

## Task summary

| ID | Task | Depends on | Status |
|---|---|---|---|
| T1 | Workspace foundation and shared core types | — | Completed |
| T2 | Arena-backed DOM foundation | T1 | Completed |
| T3 | Input preprocessing and character references | T1 | Completed |
| T4 | HTML tokenizer state machine | T2, T3 | Completed |
| T5 | Tree construction and error recovery | T2, T4 | Completed |
| T6 | HTML serializer | T2, T5 | Completed |
| T7 | Integration tests, benchmark, and phase documentation | T5, T6 | Completed |

All tasks are landed and gated by the verification commands below. "Completed" refers to the scope in this plan; the explicit deferrals at the end are not claimed as implemented.

## T1 — Workspace foundation and shared core types

**Owner/area:** Repository foundation; `vanta-core`.

**Dependencies:** None.

**Files:** `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `crates/vanta-core/Cargo.toml`, `crates/vanta-core/src/lib.rs`, repository hygiene files.

**Work**

- Create the Cargo workspace with the root facade package and active member crates; no placeholder crates for later phases.
- Pin the workspace metadata (edition, version, license = MIT, repository URL).
- Add `ByteSpan` and source-location helpers in `vanta-core`: byte offsets into the input, line/column calculation for human diagnostics, and checked span construction.
- Keep the dependency graph acyclic: `vanta-core` depends on nothing; `vanta-dom` depends on `vanta-core`; `vanta-html` depends on both.

**Acceptance criteria**

- `cargo build --workspace` succeeds with zero external dependencies in `Cargo.lock`.
- `ByteSpan` handles empty spans, multi-byte UTF-8 offsets, and rejects inverted spans without panicking.
- Location helpers report 1-based line and character column values for ASCII and non-ASCII input.

**Verification:** `cargo test -p vanta-core && cargo build --workspace`.

**Status:** Completed.

## T2 — Arena-backed DOM foundation

**Owner/area:** DOM storage and tree operations; `vanta-dom`.

**Dependencies:** T1.

**Files:** `crates/vanta-dom/src/lib.rs`, `node.rs`, `document.rs`, `iter.rs`, `error.rs` (or equivalent module split), crate unit tests.

**Work**

- Store nodes in a single `Vec<Node>` arena owned by `Document`. Use compact `NodeId` values (non-zero `u32` index) so `Option<NodeId>` stays small. No `Rc`, `RefCell`, or per-node heap allocation for links.
- Node data: document, document fragment, doctype, element (namespace, local name, attributes, optional template contents), text, comment, processing instruction (target and data).
- Attribute data: local name, optional prefix, optional namespace (XLink/XML/XMLNS), value, and qualified-name helper.
- Links: parent, first child, last child, previous sibling, next sibling, with O(1) append and detach.
- Operations: create nodes, append child, insert before reference, remove child, move an existing node safely, shallow-clone an element, create fragment/template contents, attribute lookup/merge, add attributes without duplicates, append to text, set quirks mode.
- Reject cycles, unknown/out-of-range IDs, invalid references, and absent nodes with typed `DomError`s. Do not panic on caller error. `NodeId` has no owner tag, so in-range IDs from another document are a documented caller-contract limitation.
- Iterators for children and ancestors; flat arena drop and iterative invariant checking.

**Acceptance criteria**

- Unit tests cover append, insert before (first/middle/last), remove only child, move within a tree, cycle rejection, invalid reference rejection, and node lookup after detach.
- Parent/sibling links stay consistent after every mutation, including move and remove.
- Deep trees (a 4,000-node chain) can be built and dropped without stack overflow, and node ID size is asserted.
- Element attributes preserve insertion order; duplicate attribute names are not introduced by DOM operations.

**Verification:** `cargo test -p vanta-dom`.

**Status:** Completed.

## T3 — Input preprocessing and character references

**Owner/area:** HTML input preparation and character reference decoding; `vanta-html` (`input.rs`, `char_ref.rs`, generated `entities.rs`).

**Dependencies:** T1.

**Files:** `crates/vanta-html/src/input.rs`, `char_ref.rs`, `entities.rs`, related unit tests.

**Work**

- Preprocess input without copying when no normalization is needed: strip one leading U+FEFF BOM; convert CRLF and lone CR to LF; leave other characters untouched. Token and diagnostic spans refer to byte offsets in the normalized input; a mapping back to original offsets is not provided.
- Generate the named character reference table from the WHATWG `entities.json` source used by the HTML standard. Keep the generated file clearly marked as generated data and record its source.
- Implement longest-match named character references for text and attribute values, including legacy names without a semicolon, the attribute-value lookahead exception (`=` or ASCII alphanumeric after a legacy name), and unknown-reference errors.
- Implement numeric character references: decimal and hexadecimal forms, optional semicolon with error when absent, overflow/out-of-range handling, surrogate and null replacement, C1 control remapping (Windows-1252 table), and noncharacter parse errors.
- Character references never panic on incomplete or huge digit sequences.

**Acceptance criteria**

- CRLF, CR, LF, and BOM behavior match tests, including input with no BOM and input with a BOM not at the start (not stripped).
- Named references cover common names (`amp`, `lt`, `gt`, `quot`, `apos`, `nbsp`), multi-codepoint names, semicolonless legacy names, and the attribute exception.
- Numeric references cover `&#65;`, `&#x41;`, missing semicolon, zero, surrogate values, values above U+10FFFF, and C1 remapping.
- No `unwrap`/panic path is reachable from attacker-controlled reference text.

**Verification:** `cargo test -p vanta-html char_ref` plus `cargo test -p vanta-html input`.

**Status:** Completed.

## T4 — HTML tokenizer state machine

**Owner/area:** HTML tokenization; `vanta-html` tokenizer modules and diagnostics.

**Dependencies:** T2, T3.

**Files:** `crates/vanta-html/src/tokenizer.rs`, `token.rs`, `errors.rs`, `lib.rs` exports, and integration tests in `tests/tokenizer.rs`.

**Work**

- Implement the tokenizer as an explicit state machine aligned with the WHATWG HTML tokenizer for HTML documents.
- Token types: DOCTYPE with name/public id/system id/force-quirks, start tag, end tag with self-closing flag, comment, processing instruction (target and data), character run, EOF. Tag and attribute names are lowercased for HTML; values are decoded.
- States/capabilities:
  - Data state with `<`, `&`, and NUL handling.
  - Tag open, end-tag open, tag name, attribute name/value states (double-quoted, single-quoted, unquoted), self-closing start tag, bogus comment fallback.
  - Comment and bogus-comment states, including abrupt closing and nested-comment errors.
  - Processing-instruction states (open, target, after target, data, questionable end) with `xml`/`xml-stylesheet` target rejection and bogus-comment fallback.
  - DOCTYPE states including name, PUBLIC/SYSTEM identifiers, force-quirks, and bogus DOCTYPE recovery.
  - RCDATA, RAWTEXT, script data (including escaped and double-escaped states), and PLAINTEXT, with appropriate-end-tag matching against the last start tag.
  - CDATA section states, gated by a parser-provided flag so HTML content treats CDATA as a bogus comment while foreign content can receive CDATA text.
- Drop duplicate attributes on a tag and record a duplicate-attribute error.
- Expose tokenizer state switching for the tree builder (RCDATA/RAWTEXT/script/plaintext) and reset to Data.
- Report tokenizer errors to the shared diagnostic sink with typed codes and spans. Drain tokenizer errors after each token so memory stays bounded by the diagnostic cap.
- Handle EOF in every state by emitting the required token(s) and parse error, then EOF.

**Acceptance criteria**

- Tests cover every state family listed above, including NUL replacement, uppercase tag/attribute lowercasing, quoted and unquoted attributes, duplicate attributes, and self-closing tags.
- Script-data tests cover `</script>`, escaped `<!-- ... -->`, and double-escaped sequences.
- DOCTYPE tests cover `<!DOCTYPE html>`, public/system identifiers, missing name, and bogus trailing content.
- Processing-instruction tests cover valid targets/data, empty data, disallowed targets, invalid characters, and CDATA gating.
- Tokenizer diagnostics are recorded for malformed constructs; valid input produces no spurious errors.
- Tokenizer produces character runs efficiently and never loops forever at EOF.

**Verification:** `cargo test -p vanta-html char_ref && cargo test --test tokenizer`.

**Status:** Completed.

## T5 — Tree construction and error recovery

**Owner/area:** HTML tree builder; `vanta-html` tree-builder modules and quirks classification.

**Dependencies:** T2, T4.

**Files:** `crates/vanta-html/src/tree_builder/mod.rs`, `head.rs`, `body.rs`, `tables.rs`, `formatting.rs`, `foreign.rs`, `quirks.rs`, `lib.rs` entry points, and integration tests `tests/tree_construction.rs` and `tests/error_recovery.rs`.

**Work**

- Drive the tokenizer from a WHATWG-style tree builder with a stack of open elements, active formatting elements (with markers), insertion mode plus original mode for text handling, head/form pointers, frameset-ok flag, foster-parenting flag, and pending table character tokens.
- Document-level insertion modes: initial, before html, before head, in head, after head, in body, text, after body, after after body. Create implied `html`, `head`, and `body` elements. Handle comments and whitespace in the right places.
- DOCTYPE handling and quirks-mode classification; record missing/duplicate/unexpected doctype errors.
- Text handling: switch the tokenizer for RCDATA (title, textarea), RAWTEXT (style, xmp, iframe, noembed, noframes, noscript when scripting is enabled), script data, and plaintext; restore Data on the matching end tag.
- In-body rules for the core HTML element set: headings, paragraphs, lists (`ul`, `ol`, `li`, `dl`, `dt`, `dd`), formatting elements (`a`, `b`, `big`, `code`, `em`, `font`, `i`, `nobr`, `s`, `small`, `strike`, `strong`, `tt`, `u`), blocks, inline elements, void elements, `<button>`, `<hr>`, `<br>`, `<image>` → `<img>`, `<input>` hidden/form handling, and generic unknown elements.
- Implied end tags and scope checks (default, button, list item, table scopes with their boundary lists). Auto-close `<p>` for block starts and `</p>` behavior with no open paragraph. Current live-spec heading/paragraph interactions and select/input/hr rules.
- Active formatting elements and the adoption agency algorithm for misnested formatting tags, including reconstruction of active formatting elements.
- Table insertion modes: in table, in table text, in caption, in column group, in table body, in row, in cell; implied `tbody`/`tr`/`colgroup`; foster parenting for misplaced content; table-scope end tags; closing cells/rows/captions correctly.
- Current in-body select rules for `select`, `option`, `optgroup`, `hr`, `input`, nested select/option/optgroup closure, and content such as `div`/`button` inside select. The live specification reviewed on 2026-12-16 has no separate `in select` or `in select in table` modes; legacy select error-code variants remain in the public enum only for API stability.
- Processing-instruction insertion across document, table, template, and foreign-content insertion modes.
- Template insertion modes: `<template>` in head, template insertion-mode stack, reset of insertion mode, template contents on the template element, and table/form template interactions. Contents are stored in a fragment node and serialized as template contents.
- Foreign content: SVG and MathML namespace switches, SVG tag-name and attribute adjustments, MathML attribute adjustment, namespaced attributes (XLink/XML/XMLNS), self-closing handling, breakout HTML tags, integration points (SVG `foreignObject`/`desc`/`title`; MathML text integration points and HTML `annotation-xml`), and matching end tags.
- Frameset-related insertion modes (`in frameset`, `after frameset`, `after after frameset`) and `frameset-ok` handling; legacy browsing-context behavior is out of Phase 1 scope.
- Error recovery: every spec-required recovery emits a typed error with a span and continues. A fatal node-limit condition stops parsing and returns the partial tree plus the error.
- DOM insertion respects Phase 1 DOM API only; no direct access to arena internals from `vanta-html`.

**Acceptance criteria**

- Structural tests: implied html/head/body; title/meta/link placement; paragraph auto-closing; heading auto-closing; list item auto-closing; button nesting; anchors and formatting reconstruction.
- Error-recovery tests: `<b><i>x</b>y</i>`, `<p>a<div>b</div>`, `<table>text<tr><td>cell`, misnested tables, stray end tags, duplicate html/body tags merge attributes, and EOF inside elements.
- Table tests cover implicit tbody/tr, foster parenting text and elements before a table, caption/colgroup/col, cells, and nested tables.
- Select/template/foreign-content tests cover basic documented cases.
- Parse errors are recorded for malformed inputs and not for valid baseline documents (aside from documented parser quirks).
- Node limit and diagnostic cap tests show truncation is visible (dropped count/fatal error) and no panic occurs.
- Deeply nested inputs parse without stack overflow.

**Verification:** `cargo test --test tree_construction && cargo test --test error_recovery`.

**Status:** Completed for core HTML document parsing. Known limits: fragment parsing is deferred; character-encoding sniffing is deferred; six scripted and four `<selectedcontent>` WPT tree-construction cases fail and 206 fragment cases are skipped in the external probe (see [KNOWN_GAPS.md](KNOWN_GAPS.md)). No full html5lib/WPT conformance claim is made.

## T6 — HTML serializer

**Owner/area:** Tree serialization; `vanta-html` serializer.

**Dependencies:** T2, T5.

**Files:** `crates/vanta-html/src/serializer.rs`, integration tests `tests/serializer.rs` and `tests/fixtures.rs`.

**Work**

- Implement the HTML fragment serialization algorithm for a node and its children, and a document serializer that serializes doctype + document children.
- Elements: `<` + tag name with correct casing (HTML lowercase; preserved SVG adjusted names), attributes in insertion order as `name="value"` with attribute escaping, `>`, children, end tag. Omit end tags for HTML void elements.
- Raw-text parents (`style`, `script`, `xmp`, `iframe`, `noembed`, `noframes`, `plaintext`, and `noscript`) serialize text children without escaping; other text escapes `&`, U+00A0, `<`, and `>`. `noscript` is always raw in Phase 1 because the serializer has no scripting flag.
- Comments serialize as `<!--data-->`; processing instructions serialize as `<?target data?>`; doctypes serialize as `<!DOCTYPE name>` only (public/system identifiers stay in the DOM).
- Attributes serialize using their qualified names (`prefix:local` when present) in insertion order.
- Template elements serialize their template contents fragment, not an empty body.
- Use an explicit work stack, not recursion, so serializing a very deep tree does not consume native stack frames. An unknown `NodeId` returns an empty string.

**Acceptance criteria**

- Tests cover elements, void elements, attributes with quotes/ampersands/NBSP, foreign qualified attributes, text escaping in normal and raw-text contexts, comments, processing instructions, name-only doctypes (DOM keeps public/system ids), and template contents.
- Parse → serialize → parse produces equivalent trees for the covered fixtures (structural round-trip), with documented exceptions where HTML serialization is not identity-preserving.
- Deep tree parse and serialization (4,000 nested elements) completes without recursive serializer traversal or stack overflow.
- Serializer does not panic on empty documents, detached nodes, non-element roots, or unknown node IDs (which produce an empty string).

**Verification:** `cargo test --test serializer`.

**Status:** Completed.

## T7 — Integration tests, benchmark, and phase documentation

**Owner/area:** Cross-crate verification, performance method, and documentation.

**Dependencies:** T5, T6.

**Files:** `tests/` (workspace integration tests and fixtures), `benches/phase1.rs`, example inputs/code, `docs/PERFORMANCE.md` baseline, `docs/PHASE1_PLAN.md`, `docs/ROADMAP.md`, `docs/STANDARDS.md`, `README.md`.

**Work**

- Workspace integration tests through the public API only: parse full documents, recover from malformed HTML, serialize, structural round-trip, and check that errors are reported.
- Commit small fixtures (`examples/` or `tests/fixtures/`) representing a simple page, malformed markup, tables, formatting recovery, and non-ASCII text.
- Add `benches/phase1.rs` as a dependency-free benchmark harness (`harness = false`) run with `cargo bench --bench phase1`. It measures tokenizer/tree-building throughput and serialization on representative inputs, with warmup, repeated samples, and reported median/mean/p95 and throughput. It avoids synthetic hardcoded results; inputs are real HTML fixtures generated or embedded in the bench.
- Record the benchmark environment, command, measured baseline, and caveats in `docs/PERFORMANCE.md`. Numbers must come from an actual run on this machine and must not be extrapolated to other hardware.
- Document Phase 1 scope and limitations honestly in README, roadmap, standards map, and this plan.
- Run the full gate: `cargo test --workspace`, `cargo bench --bench phase1`, `cargo build --release --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings` when clippy is installed.

**Acceptance criteria**

- All workspace and crate tests pass.
- Benchmark command runs to completion and writes real measurements; docs report the same numbers.
- Release build succeeds.
- Clippy run (if available) passes with warnings denied; if unavailable, the final report says so.
- Documentation names every known limitation and claim without evidence is avoided.

**Verification:** `cargo test --workspace && cargo build --release --workspace && cargo bench --bench phase1` (and clippy when installed).

**Status:** Completed: code, tests, fixtures, examples, benchmark harness, `docs/PERFORMANCE.md`, README, and `docs/KNOWN_GAPS.md` are present; measured numbers are in `docs/PERFORMANCE.md`. External WPT probe result: 1973 total, 1757 passed, 10 failed, 206 fragment skips.

## Deferred and known gaps

These are not implemented in Phase 1 and must not be described as working:

- **Fragment parsing** (`innerHTML`/`outerHTML`, context elements, fragment case of the tree builder). Deferred to Phase 2.
- **Encoding sniffing/decoding** (WHATWG Encoding, BOM/meta charset detection from bytes). Phase 1 accepts `&str`; byte-to-text decoding arrives with networking in Phase 7.
- **Streaming/incremental parse input.** The tokenizer consumes a complete `&str`.
- **Script execution.** The scripting flag only changes `<noscript>` parsing. No JavaScript runs.
- **Full DOM interfaces, mutations, events, and live collections.** Phase 1 provides an arena construction API; Phase 2 adds the web-facing DOM.
- **CSS, style, layout, rendering, networking, storage, browser UI.** None are part of Phase 1.
- **Frameset edge cases:** handled only to the extent covered by tree-builder tests; not a full legacy frameset implementation.
- **Full conformance:** html5lib-tests and web-platform-tests are not wired into a full reproducible runner. A development-only external tree-construction probe measured 1973 cases: 1757 passed, 10 failed (six scripted, four `<selectedcontent>`), 206 fragment skips. Details are in [KNOWN_GAPS.md](KNOWN_GAPS.md).
- **Experimental `<selectedcontent>` select behavior:** absent from the reviewed live parsing specification; four upstream `webkit02.dat` cases fail. Revisit when the specification and upstream tests align.
- **Serializer nuance:** `noscript` text is always emitted raw (no scripting flag); doctypes serialize name-only; serialization is not a sanitizer.
- **Security hardening beyond parser limits:** CSP, sandboxing, origin isolation, and malicious-resource limits belong to later phases; Phase 1 has bounded errors, a node cap, no `unsafe`, and no silent errors.
