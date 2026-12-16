# Known Gaps — Phase 1

Status date: 2026-12-16. This file lists what Phase 1 does not do and where it
fails measured cases. Nothing here is claimed as working.

## 1. Missing capabilities

| Area | Gap | Effect |
| --- | --- | --- |
| Fragment parsing | No HTML fragment parsing algorithm, context element, or `innerHTML`/`outerHTML` support. | 206 WPT tree-construction fixture cases marked `#document-fragment` are skipped by the probe. Only full document parsing exists. |
| Script execution | No JavaScript engine. `ParseOptions::scripting_enabled` only changes `<noscript>` parsing. | Six `scripted_*` WPT fixture cases that need scripts to mutate the document during parsing fail. |
| `<selectedcontent>` | Experimental select behavior is not implemented; the reviewed live parsing specification snapshot does not describe it. | Four `webkit02.dat` fixture cases (`#44`–`#47`) fail. Revisit when the specification and upstream fixtures align. |
| Encoding | Input is already-decoded UTF-8 `&str`. No WHATWG Encoding sniffing/decoding, BOM byte detection, meta charset, or legacy encoding conversion. | Callers must decode bytes before parsing. Token/diagnostic spans refer to normalized input. |
| Streaming | No incremental/pull parser tied to network input. | The complete `&str` must be available. |
| Sanitizer | Serialization is not an HTML sanitizer and makes no safety guarantee for embedding serialized output in HTML. | Do not treat output as sanitized HTML. |
| Fuzzing/property tests | No cargo-fuzz targets or property test suite are present. | Panic freedom is covered by hand-written edge cases and the external fixture probe, not exhaustive fuzzing. |
| Full DOM | No Web IDL/script-facing DOM, live collections, events, selectors, or CSS integration. | Phase 2 work; the DOM is an arena construction API. |
| Later subsystems | CSS/style, layout, renderer, JavaScript, networking, storage, browser UI, CSP, permissions, sandboxing, and site isolation do not exist. | Planned Phases 3–9; no compatibility claim exists. |

## 2. External WPT tree-construction probe

Probe command (development-only, not part of `cargo test`):

```sh
cargo build --example dump_tree
python3 tools/tree_construction_probe.py <fixture-directory>
```

Fixtures are the WPT `html/syntax/parsing/resources/tree-construction` `.dat`
files, supplied externally and not vendored. Last measured run on 2026-12-16
with 62 fixture files:

```text
total=1973 passed=1757 failed=10 skipped_fragment=206
```

All non-scripted full-document cases pass except the four `<selectedcontent>`
cases below. The 10 failures are:

| Fixture cases | Count | Category |
| --- | --- | --- |
| `scripted_adoption01.dat#0`; `scripted_ark.dat#0`; `scripted_foster01.dat#0`, `#1`; `scripted_webkit01.dat#0`, `#1` | 6 | Require JavaScript execution / `document.write` during parsing. Out of Phase 1 scope. |
| `webkit02.dat#44`–`#47` | 4 | Upstream experimental `<selectedcontent>` expectations not present in the reviewed live parsing specification. |

Limits of this evidence:

- It covers tree construction only, not the separate html5lib tokenizer `.dat`
  format or normalized parse-error matching.
- It is a development probe against external fixtures, not a full html5lib or
  WPT browser test suite.
- It is not a claim of full conformance or modern-website compatibility.

## 3. Serializer notes

- **Doctype identifiers:** the serializer emits `<!DOCTYPE name>` only. Public
  and system identifiers remain in the DOM but are not emitted, matching the
  HTML fragment serialization algorithm.
- **`noscript` raw text:** text whose parent has local name `noscript` is
  always emitted raw because the Phase 1 serializer has no scripting flag. This
  round-trips a scripting-enabled parse; a scripting-disabled tree with direct
  text in `noscript` may serialize differently from a scripting-flag-aware
  serializer.
- **Raw-text parent rule:** raw-text detection uses the parent's local name
  only, without a namespace check or scripting option.
- **Processing instructions:** parser-created PI data cannot contain `?>`, but a
  programmatically built PI node's target/data is emitted unescaped. The
  serializer is not a sanitizer; callers must not construct hostile markup and
  then treat serialization as sanitization.
- **Unknown node ID:** `serialize_node` returns an empty string for an unknown
  `NodeId`; it does not return an error.
- **Not byte-identical:** normalization (BOM/newline removal, attribute quoting
  and case, implied elements, error recovery, escaping) means parse → serialize
  is canonical output, not a copy of malformed source.
- **In-range foreign `NodeId`:** serialization and DOM APIs trust that an
  in-range ID belongs to the supplied `Document`; `NodeId` has no owner tag.

## 4. DOM and parser limits

- `NodeId` is an arena index without an owner/document tag or generation
  counter. Out-of-range IDs fail with `UnknownNode`/`None`, but an in-range ID
  from another document cannot be detected. Removed nodes stay allocated and
  IDs are never reused while the document lives.
- `set_template_contents` cannot replace existing template contents because
  template creation already installs a detached fragment. There is no
  cross-document adoption or deep subtree cloning API.
- Text nodes created by parsing are coalesced at the insertion location, but
  there is no general script-facing text mutation API yet.
- A few legacy parse-error variants remain in the public `ParseErrorCode` enum
  for API stability even though the reviewed live specification no longer
  emits those paths (notably `UnexpectedStartTagInSelect`,
  `UnexpectedEndTagInSelect`, and `UnexpectedQuestionMarkInsteadOfTagName`).
- The implementation follows the WHATWG HTML Living Standard snapshot reviewed
  on 2026-12-16 (including processing instructions and folded select parsing).
  Future specification changes require new work and tests.
- The parser has a configurable `max_nodes` cap (default 1,000,000) that stops
  parsing fatally, and a `max_errors` cap (default 256) that counts dropped
  diagnostics. There is no separate maximum input-size or nesting-depth option;
  DOM mutation ancestor checks are linear in ancestor depth, so an extremely
  deep chain can be slow in debug builds.
- Serialization deep-nesting evidence is a 4,000-element integration test; the
  serializer itself uses an explicit work stack.

## 5. Measurement gaps

- `benches/phase1.rs` uses synthetic deterministic pages (33 B, 3,221 B,
  4,359 B malformed, and 275,001 B medium) on one shared cloud VM with two
  logical CPUs. Numbers are a baseline, not a cross-machine guarantee.
- There are no memory/allocation-counter, startup-time, or tokenizer-only
  benchmark measurements yet. Parse benchmarks include full DOM construction
  and result drop; serialize benchmarks measure string generation only.
- No before/after optimization comparison exists yet, so no speedup is claimed.

## 6. Verification not present yet

- No CI configuration is committed yet.
- No fuzzing or property-based tests are active.
- No browser harness, screenshot comparison, or webpage compatibility corpus
  exists yet.
