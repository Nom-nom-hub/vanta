# ADR-0008: Testing and Standards Conformance Strategy

- **Status:** Accepted (Phase 1)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

VANTA must earn correctness and compatibility through tests, not claims. The
owner requires unit tests, integration tests, benchmarks, and web-platform
tests where applicable, with tests for every subsystem, no hardcoded
compatibility results, and no claims of modern-website compatibility without
evidence. Phase 1 covers HTML tokenization, parsing, tree construction, error
recovery, and serialization.

## Constraints

- Tests must run deterministically and offline; no test may fetch network
  content to pass.
- No existing browser engine may be embedded as a test oracle.
- Tests assert public behavior, not private implementation details.
- Phase 1 stays dependency-free; do not add a test framework crate unless
  justified later. Rust's built-in test harness and `tests/`/`benches/`
  support are sufficient.
- Performance checks are separate from correctness tests (ADR-0006).
- Missing standards coverage must be visible, not hidden by skipped tests
  that look green.

## Options Considered

### Option A: Manual checks and example pages only

- **Pros:** Lowest upfront effort.
- **Cons:** No regression safety, no evidence, easy to break error recovery
  silently. Rejected.

### Option B: Unit tests only

Test each function in its crate.

- **Pros:** Fast and focused; easy to localize failures.
- **Cons:** Cannot verify end-to-end public parsing and serialization through
  the facade, cross-crate integration, fixture round-trips, or real-world
  input flows.

### Option C: Layered automated testing with standards-derived fixtures

Unit tests in crates, integration tests at the top level, curated fixtures
derived from standards behavior, and a planned path to full web-platform
suites, fuzzing, and property tests.

- **Pros:** Fast feedback plus end-to-end confidence; tests map to the
  standard's observable behavior; gaps are documented; scales to later
  phases (WPT, test262, layout/rendering reftests).
- **Cons:** More tests to maintain; curated fixtures must be sourced and
  reviewed carefully; full standards suites are large and need runners that
  do not exist yet.

## Decision

Use **Option C**.

### Test layers

1. **Unit tests (inside crates):**
   - Tokenizer states, character references (named/numeric/attribute rules),
     comments, DOCTYPE tokens, raw text/RCDATA/script states, duplicate
     attributes, and token spans.
   - DOM tree operations: creation, append, insert-before, remove, sibling
     links, reparenting, template contents, invalid-operation errors, quirks
     mode.
   - Tree-builder behaviors: implied elements, auto-closing, formatting
     recovery, tables, current in-body select rules, templates, framesets,
     foreign content, processing instructions, limits.
   - Serializer rules: escaping, raw-text parents, void elements, attributes,
     comments, doctype, template contents, iterative/robust handling.
   - Each test covers one behavior or edge case and has a clear pass
     condition.
2. **Integration tests (top-level `tests/`):**
   - Use only the public facade API (`parse_document`,
     `parse_document_with_options`, `serialize_document`, `serialize_node`,
     DOM accessors).
   - Current files: `tests/dom.rs`, `tests/tokenizer.rs`,
     `tests/tree_construction.rs`, `tests/error_recovery.rs`,
     `tests/serializer.rs`, and `tests/fixtures.rs` with fixtures under
     `tests/fixtures/`.
   - Cover end-to-end documents, malformed error recovery, parse options and
     dropped-error accounting, serialization/round-trip behavior, foreign
     content, processing instructions, deep nesting, and regression fixtures
     kept under `tests/`.
   - Fixtures are deterministic HTML inputs with expected serializations
     generated from this implementation and reviewed by hand; fixtures derived
     from standards examples state their source.
3. **Standards conformance:**
   - Phase 1 fixtures are curated from WHATWG HTML tokenizer and tree
     construction behavior, including error-recovery cases.
   - A development-only probe, `tools/tree_construction_probe.py <fixture-dir>`,
     runs the WPT `html/syntax/parsing/resources/tree-construction` `.dat`
     fixtures against `examples/dump_tree`. Fixtures are supplied externally
     and are not vendored. Phase 2 enabled the fragment cases and reports them
     separately. The latest recorded probe result is 1973 total, 1963 passed,
     10 failed, 0 fragment tests skipped (full documents 1757/1767; fragments
     206/206). Failures: six `scripted_*` cases need JavaScript execution;
     four `webkit02.dat` cases expect upstream `<selectedcontent>` behavior not
     present in the reviewed live specification. This is not a full
     conformance claim and the probe is not part of the normal test suite.
   - Full html5lib/html5lib-tests tokenizer or WPT browser runners are not
     claimed in Phase 1. Add them when the DOM and parser surface can support
     the harness, and report actual pass/fail counts with any skips named.
   - Later phases use WPT for DOM/CSS/HTML behaviors, test262 for JavaScript,
     and reftest/golden-image tests for rendering where appropriate.
   - No test oracle may be an existing engine embedded in the product. Test
     expectations are curated from standards or independently derived.
4. **Fuzzing and property testing (planned, not Phase 1):**
   - Fuzz tokenizer/tree builder/serializer for panic freedom, termination,
     and bounded memory.
   - Property tests for DOM tree invariants (parent/sibling consistency,
     acyclicity) and parse/serialize properties.
   - Any fuzz harness using `cargo-fuzz`/nightly stays outside the normal
     build and must not introduce `unsafe` in production crates.
5. **Benchmarks:**
   - Separate from correctness tests, governed by ADR-0006.

### Working rules

- Write a failing test for a bug or acceptance criterion before fixing or
  implementing where practical. A bug fix includes a regression test.
- Test public behavior; do not assert private fields, internal call counts,
  or implementation structure.
- Assert both the resulting document/serialization and the relevant error
  codes/spans for error-recovery cases. Recovery without observable
  diagnostics is incomplete.
- No test may pass by skipping silently. If a suite cannot run in an
  environment, it is reported as not run, not as passed.
- No claim of website compatibility or standards conformance is made from
  unit tests alone. Claims cite the executed suite, input set, pass/fail
  counts, and known gaps in `docs/KNOWN_GAPS.md`.
- Tests must not disable security limits or use hidden privileged hooks to
  pass.
- Keep test inputs short and readable; large fixtures must be justified and
  documented.

### Required checks for a change

At minimum, a change must pass formatting (when rustfmt is available),
compilation, and the workspace test suite. Test-only helpers stay in test
modules or `tests/`, not in public production APIs.

## Consequences

### Positive

- Correctness evidence is layered from fast unit tests to end-to-end public
  API tests.
- Error recovery and diagnostics are tested explicitly, supporting the
  no-silent-swallow rule.
- Curated fixtures keep Phase 1 dependency-free and auditable.
- The strategy extends naturally to WPT, test262, fuzzing, and rendering
  tests in later phases.

### Negative

- A curated fixture set is not the full web-platform test suite; conformance
  coverage is narrower until larger runners exist.
- Maintaining expected trees and serialized outputs takes effort.
- Deterministic offline tests cannot cover live-network behavior (reserved
  for later phases with local test servers).

### Follow-up

- Add fuzz targets and property tests after Phase 1 stabilizes.
- Turn the external WPT probe into a reproducible runner in later phases and
  publish honest pass counts and skip lists.
- Add CI to run the required checks on every change.

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Tests coupled to internals break on refactor | Review | Assert public APIs and observable tree/output |
| Tests pass but recovery is wrong | Error-code assertions plus fixtures | Assert diagnostics and tree together for malformed inputs |
| Hidden skips make a suite look green | Test-report review | No silent skip; report not-run suites explicitly |
| Fixture oracle copied from an engine or invented | Review and provenance notes | Derive expectations from standards or this implementation's reviewed output; cite external sources; WPT fixtures stay external |
| Network or environment flakiness | Offline deterministic tests | No network in unit/integration tests; local servers only in later opt-in tests |
| Performance regressions unnoticed | Benchmarks in PERFORMANCE.md | Run benchmarks separately for optimization changes (ADR-0006) |

## References

- Owner brief: testing strategy, "Every subsystem must have tests",
  "Never claim modern website compatibility without evidence", Phase 0
  testing strategy deliverable.
- ADR-0004 (diagnostics), ADR-0006 (benchmarking), ADR-0009 (serializer
  contract).
- `docs/TESTING.md`, `docs/STANDARDS.md`, `docs/KNOWN_GAPS.md`.
