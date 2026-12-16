# ADR-0014: CSS Syntax Parser and External Fixture Oracle

- **Status:** Accepted (Phase 3)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 3 needs a custom CSS Syntax Level 3 tokenizer and parser that recovers
from malformed input, keeps spans and diagnostics observable, and can be
checked against public test data without depending on an existing CSS engine
or parser crate.

## Decision

- `vanta-css` implements preprocessing, the CSS Syntax tokenizer, component
  values, rule/declaration/at-rule parsing, and An+B parsing in-house with no
  third-party dependencies and `#![forbid(unsafe_code)]`.
- Component values do not retain per-token spans. Diagnostics carry the span of
  the enclosing top-level construct; top-level rule/declaration spans are
  exact, while constructs nested inside at-rule blocks use the enclosing
  at-rule span. This is a documented limitation, not hidden.
- The parser exposes both high-level entry points (`parse_stylesheet`,
  `parse_rule_list`, `parse_declaration_list`, `parse_block_contents`,
  `parse_component_value_list`, `parse_one_component_value`,
  `parse_one_declaration`, `parse_one_rule`) and `_with` variants that accept
  `ParseOptions`. Defaults are a nesting depth cap of 256 and a diagnostic cap
  of 256 with dropped diagnostics counted.
- Error recovery follows CSS Syntax 3: invalid rules/declarations are skipped,
  parse errors are recorded as `CssDiagnostic` with a stable `CssErrorKind`
  code and `ByteSpan`, and malformed blocks are closed at EOF or matching
  delimiters as the grammar requires.
- The development-only oracle is the external `css-parsing-tests` repository's
  JSON fixtures, run through `examples/dump_css` by
  `tools/css_parsing_probe.py`. VANTA's JSON representation mirrors the
  fixture format, including explicit error/marker entries, so comparisons are
  meaningful. Fixtures are not vendored.
- Nine fixture files covering syntax, component values, rules, declarations,
  block contents, and An+B are enabled. Fourteen files are skipped with
  printed reasons: `stylesheet_bytes.json` (byte encoding) and CSS Color 3/4/5
  color function files (outside the syntax scope of these fixtures and not
  implemented as CSS Color 4/5 syntax in this phase).

## Consequences

- The parser is independent, auditable, and deterministic, with no supply-chain
  dependency.
- Exact per-token spans inside nested blocks are unavailable until the
  representation is extended; callers get enclosing spans today.
- The probe gives measured evidence for covered fixtures only. It is not a
  claim of full CSS conformance, and skipped files remain outside the pass
  count.
- Future parser work (nested style rules, more at-rules, byte input) can extend
  the same representation and probe without changing the facade contract.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Invalid or hostile CSS | Parser diagnostics and unit tests | Recover at defined points; record typed diagnostics with spans; never panic |
| Deeply nested blocks/functions | `ParseOptions::max_depth` | Stop at cap with `LimitExceeded`/nesting diagnostic |
| Diagnostic flooding | `ParseOptions::max_diagnostics` | Bound stored list; count dropped diagnostics |
| Silent divergence from fixture format | Development probe against external JSON fixtures | Compare full structured output; failures printed; skipped files listed with reasons |
| Non-UTF-8 byte stylesheets | Not accepted; input is `&str` | Byte decoding belongs to a later network/encoding layer |

## References

- CSS Syntax Module Level 3.
- css-parsing-tests JSON fixtures (external; commit
  `203ce36bffd617db7f118c551e32794561fb273d` measured).
- `crates/vanta-css`, `examples/dump_css.rs`, `tools/css_parsing_probe.py`,
  `docs/KNOWN_GAPS.md`.
