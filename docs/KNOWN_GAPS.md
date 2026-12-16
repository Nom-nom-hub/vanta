# Known Gaps — Phase 2

Status date: 2026-12-16. This file lists what Phase 2 does not do and where it
still fails measured cases. Nothing here is claimed as working.

## 1. Missing capabilities

| Area | Gap | Effect |
| --- | --- | --- |
| Script execution and Web IDL | No JavaScript engine or Web IDL bindings. DOM interfaces are Rust views and `Document` methods. | Page scripts cannot run or access nodes yet. Six `scripted_*` WPT fixture cases that need scripts during parsing still fail. |
| Live collections and selectors | No live `NodeList`/`HTMLCollection`, `querySelector`/`querySelectorAll`, `getElementById`/`getElementsByTagName`, selector matching, or caching. | Callers use traversal iterators and element lookups over the tree. Selectors belong to Phase 3. |
| Advanced DOM APIs | No shadow DOM, custom elements, mutation observers, ranges, `insertAdjacentHTML`, `document.write`, or cross-window adoption. | Not available; `Document::import_node` and `innerHTML`/`outerHTML` are the available copy/replacement operations. |
| Full event plumbing | Event foundation only: no event loop, timers, predefined `MouseEvent`/input event classes, default actions, inline event handler attributes, JavaScript `this`/callback semantics, or shadow-DOM retargeting. `composed` is stored but unused. | Events are dispatched synchronously from Rust callbacks; later browser/JS layers must add plumbing. |
| `<selectedcontent>` | Experimental select behavior is not implemented; the reviewed live parsing specification snapshot does not describe it. | Four `webkit02.dat` fixture cases (`#44`–`#47`) fail. Revisit when specification and upstream fixtures align. |
| Encoding | Input is already-decoded UTF-8 `&str`. No WHATWG Encoding sniffing/decoding, BOM byte detection, meta charset, or legacy encoding conversion. | Callers must decode bytes before parsing. Token/diagnostic spans refer to normalized input. |
| Streaming | No incremental/pull parser tied to network input. | The complete `&str` must be available; fragment parsing is also synchronous. |
| Sanitizer | Serialization, `innerHTML`, and `outerHTML` are not HTML sanitizers and make no safety guarantee for embedding output in HTML. | Do not treat output as sanitized HTML. |
| Fuzzing/property tests | No cargo-fuzz targets or property test suite are present. | Panic freedom is covered by hand-written edge cases and the external fixture probe, not exhaustive fuzzing. |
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
total=1973 passed=1963 failed=10 skipped_fragment=0
full_document total=1767 passed=1757 failed=10
fragment total=206 passed=206 failed=0
```

The parser example and probe run fragment cases with `VANTA_FRAGMENT_CONTEXT`
and report fragment counts separately. All 206 previously skipped fragment
cases now pass. The 10 remaining failures are:

| Fixture cases | Count | Category |
| --- | --- | --- |
| `scripted_adoption01.dat#0`; `scripted_ark.dat#0`; `scripted_foster01.dat#0`, `#1`; `scripted_webkit01.dat#0`, `#1` | 6 | Require JavaScript execution / `document.write` during parsing. Out of Phase 2 scope. |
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
  always emitted raw because the serializer has no scripting flag. This
  round-trips a scripting-enabled parse; a scripting-disabled tree with direct
  text in `noscript` may serialize differently from a scripting-flag-aware
  serializer.
- **Raw-text parent rule:** raw-text detection uses the parent's local name
  only, without a namespace check or scripting option.
- **Processing instructions:** parser-created PI data cannot contain `?>`, but a
  programmatically built PI node's target/data is emitted unescaped. The
  serializer is not a sanitizer; callers must not construct hostile markup and
  then treat serialization as sanitization.
- **Unknown or foreign node ID:** legacy `serialize_node` returns an empty
  string for an unknown or foreign `NodeId`. Use `serialize_node_checked` or
  `serialize_children_checked` to get `DomError::UnknownNode` or
  `DomError::ForeignNode`. Phase 2 `innerHTML`/`outerHTML` APIs use the checked
  helpers.
- **Not byte-identical:** normalization (BOM/newline removal, attribute quoting
  and case, implied elements, error recovery, escaping) means parse → serialize
  is canonical output, not a copy of malformed source.

## 4. DOM and parser limits

- `NodeId` is 8 bytes: a 64-bit packed handle with a document owner id in the
  high 32 bits and a one-based arena index in the low 32 bits. `Option<NodeId>`
  is also 8 bytes. Handles from another document are rejected with
  `ForeignNode` or `None`; same-document missing slots return `UnknownNode`.
- Removed nodes stay allocated and IDs are never reused while the document
  lives. There is no generation counter or slot reclamation.
- `set_template_contents` cannot replace existing template contents because
  template creation already installs a detached fragment. `clone_node` copies
  template contents; `innerHTML` on a template replaces its contents through
  the fragment.
- DOM views are read-only borrow-based handles; mutations use `&mut Document`
  methods. There are no Web IDL/JavaScript objects, live collections, or
  selector APIs yet.
- The DOM enforces parentage, acyclicity, child-kind, doctype placement,
  document-element uniqueness, and document text constraints, and rejects
  `Document`/`DocumentFragment` insertion as child nodes while expanding
  fragment children. It does not implement every advanced DOM mutation
  algorithm (for example ranges, shadow trees, or adoption across windows).
- Events are synchronous and callback-based. Listener callbacks cannot mutate
  the same `Document` while dispatch is in progress because dispatch holds
  `&mut Document`; there is no event loop, default action, retargeting, or
  predefined event interface hierarchy.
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
- A Phase 2 benchmark run with document-tagged 8-byte `NodeId` is recorded in
  `docs/PERFORMANCE.md`; no speedup is claimed and run-to-run VM noise is
  significant.
- There are no memory/allocation-counter, startup-time, or tokenizer-only
  benchmark measurements yet. Parse benchmarks include full DOM construction
  and result drop; serialize benchmarks measure string generation only.
- DOM interface traversal, mutation, event dispatch, and fragment parsing are
  covered by functional tests, not dedicated benchmarks yet.

## 6. Verification not present yet

- No CI configuration is committed yet.
- No fuzzing or property-based tests are active.
- No browser harness, screenshot comparison, or webpage compatibility corpus
  exists yet.
