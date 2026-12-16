# ADR-0004: Error Recovery and Diagnostics Model

- **Status:** Accepted (Phase 1)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

HTML parsing is defined to recover from malformed input and still produce a
document tree. Browsers do not abort on a missing end tag, a bad DOCTYPE, or a
duplicate attribute. At the same time, VANTA's rules say: never silently
swallow errors, never panic on untrusted input, and never let resource use
grow without bounds. The parser therefore needs two separate contracts:
recoverable parse errors (reported and recovered from) and fatal resource
errors (reported, with parsing stopped cleanly).

## Constraints

- Behavior must remain deterministic for the same input and options.
- Public parsing accepts valid UTF-8 `&str`; byte decoding is not part of
  Phase 1.
- Errors need machine-readable codes and source spans so tools and tests can
  assert on them.
- Malformed input must not panic, abort, or hang.
- Memory used by diagnostics and the DOM must be bounded by options.
- Recovery must not be mistaken for success: the result must expose that
  errors occurred and whether the error list was truncated.

## Options Considered

### Option A: Return `Result<Document, ParseError>` and stop at the first error

Fail fast on any malformed construct.

- **Pros:** Simple error type; callers cannot ignore an error.
- **Cons:** Not how HTML works; most real documents would fail to parse.
  Produces no tree for error recovery, and is useless for browsing. Rejected.

### Option B: Recover and drop errors silently

Build the tree using browser-like recovery, but do not record parse errors.

- **Pros:** Simple API (`Document` directly); fastest and smallest.
- **Cons:** Violates the "never silently swallow errors" rule; hides
  conformance gaps; makes debugging parser differences hard; tests cannot
  assert that recovery behaved as intended.

### Option C: Recover per WHATWG rules and collect bounded typed diagnostics

Always build the best-effort document, record typed errors with spans, cap
the diagnostic list, and expose the number of dropped diagnostics. Enforce
DOM node and error limits through parse options.

- **Pros:** Matches web behavior, gives observable evidence, protects memory,
  supports testing and future developer tools.
- **Cons:** Slightly larger result type; callers must check error fields;
  deciding the error taxonomy needs maintenance.

## Decision

Use **Option C**.

### Public contract

```rust
pub fn parse_document(input: &str) -> ParseResult;
pub fn parse_document_with_options(input: &str, options: ParseOptions) -> ParseResult;

pub struct ParseResult {
    pub document: Document,
    pub errors: Vec<ParseError>,
    pub dropped_errors: u64,
}

impl ParseResult {
    pub fn is_complete(&self) -> bool;
    pub fn has_fatal_error(&self) -> bool;
}

pub struct ParseOptions {
    pub max_errors: usize,
    pub max_nodes: usize,
    pub scripting_enabled: bool,
}
```

`parse_document` uses `ParseOptions::default()`: `max_errors = 256`,
`max_nodes = 1_000_000`, and `scripting_enabled = true`. Callers that need
different limits use the options-taking entry point. `serialize_document` and
`serialize_node` do not invent missing content.

### Error record

A `ParseError` contains:

- `code`: a typed, stable parse-error code (not a free-form message);
- `span`: the byte span in the normalized input where the error was detected.

No message text is allocated per error unless a later diagnostics layer needs
it. Codes are the machine-readable contract; human wording can be added at
presentation time.

### Recovery rules

- Malformed markup follows the WHATWG recovery rules: implied elements,
  auto-closed elements, adoption-agency repair, foster parenting, ignored
  stray end tags, replacement of NUL in text where specified, and DOCTYPE
  quirks selection.
- Tokenizer and tree builder share one diagnostic sink per parse.
- A parse error never panics, aborts, or silently changes behavior without a
  recorded diagnostic (subject to the cap below).
- Every parse error produced by the implementation has a code and a span.
  Tests assert both behavior and at least the expected error codes.

### Limits and fatal errors

`ParseOptions` includes:

- `max_errors`: maximum number of diagnostics retained (default 256). When more
  errors occur, parsing continues, but additional errors increase
  `dropped_errors` instead of the vector. Truncation is therefore visible,
  never hidden.
- `max_nodes`: maximum number of DOM nodes that may be created (default
  1,000,000). Reaching the limit is a resource failure, not a recoverable
  markup error. Parsing stops cleanly, the fatal `NodeLimitExceeded` error is
  recorded in `errors`, `has_fatal_error()` is true, and the partial document
  is returned. Internal DOM invariant failures use
  `DomInvariantViolation`, also fatal.
- `scripting_enabled`: affects `<noscript>` parsing only (default true); no
  script is executed.

Other limits, such as maximum nesting depth or input size, may be added only
with tests and documented defaults. A panic or unwrap on malformed input is a
defect.

### No silent swallowing

- Internal operations that legitimately cannot fail in a valid state may use
  explicit, reviewed invariants, but external input paths must not rely on
  those invariants for safety.
- DOM mutation errors encountered during tree building are either handled
  according to the algorithm or recorded as fatal parse errors; they are not
  discarded with `let _ =`.
- Unknown or unsupported standard constructs must be documented in
  `docs/KNOWN_GAPS.md` and must not be presented as conforming.

## Consequences

### Positive

- Callers can consume malformed pages and still inspect exactly what went
  wrong.
- Diagnostics have bounded memory use, even for adversarial input with many
  duplicate attributes or stray tags.
- Typed codes plus spans are directly testable and useful for future
  developer tools.
- Fatal resource conditions are distinguishable from recoverable markup
  errors.

### Negative

- Every parser path must decide its error code; the error enum will grow.
- Passing an options object through tokenizer and tree builder adds plumbing.
- A finite default error cap means very noisy documents report only the first
  N errors; the dropped count mitigates but does not replace full logs.

### Follow-up

- Keep the error-code list aligned with the WHATWG parse-error names where
  practical. A few legacy select-mode error variants remain in the public enum
  for API stability even though the live spec folds select parsing into the
  in-body mode and those paths are no longer emitted.
- Add fuzz tests asserting no panics and bounded output for arbitrary input.
- Add presentation-layer messages and developer-tool views in a later phase;
  do not bake user-facing prose into the parser result.

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Diagnostic list grows without bound | Error-flood tests with small `max_errors` | Cap vector and count dropped errors |
| DOM grows without bound | Node-cap tests | Enforce `max_nodes`; stop with a fatal error |
| Fatal error hidden in a partial DOM | Tests for node-cap results | Include fatal error in `errors`; document that a fatal error means incomplete output |
| Panic on malformed input | Unit tests, fuzzing | No unchecked indexing/slicing; test EOF in every state |
| Error code reported at wrong span | Focused diagnostic tests | Store normalized-input spans from the tokenizer/tree-builder location; test line/column mapping separately |
| Recovery behavior drifts from the standard | Standards-derived fixtures | Add a regression fixture for every fixed recovery bug |

## References

- Owner brief: "Never pretend a feature works when it is only partially
  implemented", "Never silently swallow errors", error recovery in Phase 1,
  security requirements.
- WHATWG HTML Standard: parse errors and tree-construction recovery.
- `docs/specs/01-html.md`, `docs/SECURITY.md`, `docs/TESTING.md`,
  `docs/KNOWN_GAPS.md`.
