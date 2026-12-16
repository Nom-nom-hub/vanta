# ADR-0002: Custom HTML Parsing Architecture

- **Status:** Accepted (Phase 1)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 1 must deliver HTML tokenization, parsing, element and attribute
creation, text nodes, document tree construction, error recovery, and
serialization. HTML is error-tolerant by design: real pages contain unclosed
tags, misnested formatting elements, invalid table structure, duplicate
attributes, and broken markup. The parser must follow the same recovery model
that web content expects, without using an existing browser engine or parser.

The owner requires a custom HTML parser and forbids using an existing engine
as the foundation. Performance, low memory use, and maintainability are
primary objectives.

## Constraints

- No Chromium, WebKit, Blink, Gecko, Servo, Electron, or Tauri code.
- No third-party HTML parser or DOM builder crate for the core pipeline.
- Parser behavior must be deterministic and must never panic on malformed
  input.
- Errors must not be silently swallowed; recovery must be observable through
  diagnostics.
- The implementation must stay small enough to audit and must avoid unsafe
  Rust.
- Input in Phase 1 is a Rust `&str`, which is already valid UTF-8.

## Options Considered

### Option A: Adopt an existing HTML parser crate

Use a community HTML tokenizer and tree builder and adapt its output into the
VANTA DOM.

- **Pros:** Immediate standards coverage; less parser code to maintain.
- **Cons:** Replaces a core browser-engine subsystem, which the brief
  forbids. It also imports another project's tree model, allocation
  behavior, error model, and release cadence, and makes low-memory tuning and
  future integration with the VANTA DOM much harder.

### Option B: Ad-hoc string scanning or regex-based parsing

Scan for tags with string searches or regular expressions and build elements
directly.

- **Pros:** Small initial code; fast for trivial documents.
- **Cons:** Cannot implement HTML's tokenizer states, raw text and script
  escaping, character references, or tree-construction recovery rules.
  Misnested markup and tables break in ways that diverge from the web
  platform. This approach would produce false compatibility claims.

### Option C: Custom spec-aligned two-stage pipeline

Implement a WHATWG-style tokenizer and a separate tree builder, with explicit
tokens, state switching, insertion modes, and a shared diagnostic sink.

- **Pros:** Matches the architecture of the HTML standard; clean ownership;
  provides a reusable token stream for future streaming and tooling; error
  recovery is explicit and testable; zero parser dependencies.
- **Cons:** Large implementation effort; full standards conformance must be
  earned through tests; tokenizer and tree builder must be kept in sync with
  each other and with the published gap list.

## Decision

Use **Option C**: a custom, spec-aligned, two-stage HTML pipeline in
`vanta-html`.

### Tokenizer

- Consumes preprocessed input: UTF-8 text with a leading BOM removed and
  CRLF/CR normalized to LF.
- Implements the WHATWG tokenizer state machine for markup declarations,
  tags, attributes, comments, DOCTYPE, processing instructions, character
  references, CDATA in foreign content, and text content.
- Tracks the "appropriate end tag" using the last emitted start tag.
- Emits explicit tokens: character data, start tag, end tag, comment,
  DOCTYPE, processing instruction, and EOF. Start and end tags carry a name,
  attributes (including foreign attribute namespaces), and a self-closing
  flag. Each token carries a source span in normalized input.
- Supports state switching driven by the tree builder for RCDATA (`title`,
  `textarea`), RAWTEXT (`style`, `xmp`, `iframe`, `noembed`, `noframes`, and
  `noscript` when scripting is enabled), script data (including escaped and
  double-escaped states), and PLAINTEXT.
- Resolves named and numeric character references. Named references use a
  generated static table derived from the WHATWG named character reference
  data, including legacy names without a trailing semicolon and the
  attribute-value exception.
- Drops duplicate attributes after the first occurrence and records a parse
  error.

### Tree builder

- Consumes tokens and constructs the document in `vanta-dom` through public
  DOM operations.
- Implements insertion modes for document structure (`initial`, `before
  html`, `before head`, `in head`, `in head noscript`, `after head`, `in
  body`, `text`, `after body`, `after after body`), tables, templates,
  framesets, and foreign content. The live 2026-12-16 specification folds
  select parsing into the in-body mode; there are no separate `in select`
  modes in this implementation.
- Handles processing instructions across document, table, template, and
  foreign-content modes and creates processing-instruction DOM nodes.
- Creates implied `html`, `head`, and `body` elements; closes elements
  according to scope and implied-end-tag rules; applies formatting-element
  recovery; applies table foster parenting; stores foreign attributes with
  optional prefix and namespace; and sets the document quirks mode.
- Owns the stack of open elements, the list of active formatting elements,
  the insertion mode, the original insertion mode for text, the form element
  pointer, and template insertion modes.
- Switches tokenizer content states when entering raw-text, RCDATA, script,
  and plaintext elements, and returns the tokenizer to the data state when
  the matching end tag is processed.

### Diagnostics and orchestration

- Tokenizer and tree builder report typed parse errors into one bounded
  diagnostic sink.
- `parse_document(&str) -> ParseResult` runs the full pipeline and returns
  `document`, `errors`, and `dropped_errors`.
- No third-party parser, tokenizer, or HTML crate is used.
- Known deviations from the standard are listed honestly in
  `docs/KNOWN_GAPS.md`; they are not hidden behind compatibility claims.
- A development probe (`tools/tree_construction_probe.py <fixture-dir>`) runs
  the WPT tree-construction `.dat` fixtures when supplied externally. Its last
  recorded run passed 1757 of 1973 cases, skipped 206 fragment cases, and
  failed 10 known cases (six requiring script execution, four upstream
  `<selectedcontent>` cases).

## Consequences

### Positive

- VANTA owns the full parsing pipeline and can tune allocation, token shape,
  and DOM operations for memory and speed.
- Error recovery matches the shape of the HTML standard and can be tested
  case by case.
- The tokenizer is usable independently for tooling and future streaming
  input.
- Zero external dependencies reduces supply-chain and startup cost.

### Negative

- VANTA must maintain a large state machine and tree builder and keep them
  aligned with standards changes.
- Full edge-case conformance will take multiple iterations; the gap list must
  stay current.
- A custom parser can silently diverge from browsers if tests are weak, so
  standards-derived fixtures are mandatory.

### Follow-up

- Expand the external WPT probe into a reproducible conformance runner and
  keep the known-failure list current.
- Add property and fuzz testing for panic freedom and bounded resource use.
- Profile tokenizer and tree builder hot paths before optimizing, and record
  results in `docs/PERFORMANCE.md` (baseline recorded; no optimization claims
  yet).

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Infinite loop in a tokenizer or tree-builder state | Hanging tests; input-progress assertions; fuzzing | Every loop must consume input or change state; keep explicit EOF paths; add regression tests |
| Panic on malformed input | Panic tests and fuzzing | No unchecked indexing or slicing on untrusted offsets; handle EOF in every state |
| Silent divergence from browser parsing | Curated standards fixtures; later WPT/html5lib suites | Record known gaps; add a failing regression fixture before fixing |
| Unbounded memory use from hostile input | Node-cap and diagnostics-cap tests | Enforce `ParseOptions` limits and report dropped diagnostics |
| Tokenizer content state desynchronizes from tree builder | Raw-text, RCDATA, script, and plaintext tests | Tree builder is the only component that changes content states; test each pair |

## References

- Owner brief: "HTML: custom parser", Phase 1 definition, engineering rules.
- WHATWG HTML Standard, tokenization and tree construction sections.
- `docs/specs/01-html.md`, `docs/PHASE1_PLAN.md`, `docs/KNOWN_GAPS.md`.
