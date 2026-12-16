# ADR-0009: HTML Serializer Contract

- **Status:** Accepted (Phase 1); extended in Phase 2 with checked helpers and `innerHTML` use
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 1 must serialize the document tree back to HTML. There are two possible
products: return the original source text, or generate markup from the parsed
DOM. Browsers and the DOM standard serialize the current tree, not the
original byte stream, because the tree may be mutated and because malformed
source is normalized during parsing. VANTA also needs serialization for
testing, `innerHTML`-style operations later, and diagnostics. The serializer
must not use hardcoded output for known inputs.

## Constraints

- No third-party HTML serializer or browser engine.
- Output must be derived solely from the DOM tree and namespace/name data.
- Serialization must be deterministic and free of panics on any tree built
  through public APIs.
- Escaping must follow HTML rules so that text and attribute values cannot
  break out of their context and raw-text elements behave correctly.
- Template contents must be serialized from their separate fragment, not lost
  or confused with ordinary children.
- Deep trees must not overflow the call stack.
- The limitations of round-tripping malformed input must be stated honestly.

## Options Considered

### Option A: Return the original input slice

Store the original source on the document or node and return it verbatim.

- **Pros:** Trivially byte-identical round-trip; no escaping logic.
- **Cons:** Does not reflect tree mutations or normalization; impossible for a
  DOM built programmatically or from a fragment; wrong for `innerHTML`-style
  use; hides parsing errors instead of exposing them. Rejected.

### Option B: Store source spans for each node and reproduce them

Keep source text ranges and emit them in tree order.

- **Pros:** Preserves original formatting and byte spelling for unchanged
  subtrees.
- **Cons:** Breaks after mutations and implied elements; extra memory and
  bookkeeping for every node; still must generate markup for synthetic nodes;
  not the browser/DOM contract. Rejected.

### Option C: Generate markup from the DOM using the WHATWG fragment serialization algorithm

Walk the tree and emit element tags, attributes, text, comments, and
doctypes with HTML escaping rules.

- **Pros:** Reflects the actual tree; works for parsed, mutated, and
  programmatically built trees; matches the standard's serialization model;
  testable against standards-derived expectations.
- **Cons:** Output is not byte-identical to malformed input (by design);
  escaping and namespace/void-element details require careful conformance
  work and tests.

## Decision

Use **Option C**: serialization is defined on the DOM tree, following the
WHATWG HTML fragment serialization algorithm.

### APIs

- `serialize_document(&Document) -> String` serializes the document children
  (doctype and document element) using the fragment serialization rules.
- `serialize_node(&Document, NodeId) -> String` serializes a single node and
  its subtree, using the same rules. A template element serializes its
  template contents fragment, not an ordinary child list. An unknown
  `NodeId` returns an empty string for legacy compatibility.
- `serialize_node_checked(&Document, NodeId) -> Result<String, DomError>` and
  `serialize_children_checked(&Document, NodeId) -> Result<String, DomError>`
  validate the handle first and return `DomError::UnknownNode` or
  `DomError::ForeignNode` when it does not belong to the document. Phase 2
  `innerHTML`/`outerHTML` getters and `vanta-html` APIs use the checked
  helpers; `inner_html` serializes children of the target (or template
  contents) and `outer_html` serializes the element itself.

### Output rules

1. **Elements:**
   - Emit `<` + stored local tag name (HTML names as stored by the parser;
     foreign names preserve adjusted casing), followed by attributes in order.
   - Each attribute is emitted as ` name="value"` using its qualified name
     (`prefix:local` when a prefix exists, otherwise the local name), with the
     value escaped: `&` becomes `&amp;`, U+00A0 becomes `&nbsp;`, and `"`
     becomes `&quot;`.
   - Emit `>` and then the element's serialized children, except as noted
     below.
   - HTML void elements (`area`, `base`, `basefont`, `bgsound`, `br`, `col`,
     `embed`, `frame`, `hr`, `img`, `input`, `keygen`, `link`, `meta`,
     `param`, `source`, `track`, `wbr`) have no end tag.
   - Non-void elements end with `</name>`.
2. **Template elements:** A `<template>` element's contents are serialized
   from its template contents fragment. The serializer does not serialize
   unrelated children of the template element as template content.
3. **Text nodes:**
   - If the parent has local name `style`, `script`, `xmp`, `iframe`,
     `noembed`, `noframes`, `plaintext`, or `noscript`, emit the text data
     verbatim without escaping. The Phase 1 serializer applies this rule by
     parent local name without a scripting flag; `noscript` is included so a
     scripting-enabled parse round-trips. The always-raw `noscript` behavior
     for scripting-disabled trees is recorded in `docs/KNOWN_GAPS.md`.
   - Otherwise escape `&` as `&amp;`, U+00A0 as `&nbsp;`, `<` as `&lt;`, and
     `>` as `&gt;`.
4. **Comments:** Emit `<!--` + comment data + `-->` without escaping.
5. **Processing instructions:** Emit `<?` + target + one space + data + `?>`.
   Empty data therefore emits `<?target ?>`.
6. **DOCTYPE:** Emit `<!DOCTYPE ` + name + `>`, matching the HTML fragment
   serialization algorithm. Public and system identifiers stay in the DOM but
   are not serialized.
7. **Document fragments:** Serialize their children in order. Detached nodes
   can be serialized with `serialize_node`.
8. **No hardcoded results:** Output is always computed from tree contents.
   The serializer never returns a canned string for a known input.
9. **Robustness:** Traversal uses an explicit work stack, not recursion, so
   deep trees serialized through the API do not overflow the native call
   stack. Legacy `serialize_node` returns an empty string for an unknown
   `NodeId`; checked helpers return a typed error instead. Foreign handles
   are rejected by checked helpers.

### Round-trip contract

- `parse_document(serialize_document(&doc))` must produce an equivalent
  normalized DOM for documents produced by the parser, subject to documented
  serialization non-round-trippable cases (for example, attributes or text
  that require special escaping, or parser-created structures that cannot be
  represented literally).
- Parse → serialize is **not** guaranteed to be byte-identical to the input.
  Parsing normalizes newlines, attribute quoting/case, implied tags, and
  error recovery; serialization emits the normalized tree in a canonical
  form. Tests assert canonical output and, where valid, stable reparse
  equivalence rather than raw byte equality with malformed source.
- Serialization is not a sanitizer. It does not make untrusted markup safe;
  callers must not treat escaped-by-serialization output as sanitized HTML
  without a separate sanitization design.

## Consequences

### Positive

- Serialized output reflects DOM state and works for mutated and synthetic
  trees.
- One serialization contract serves tests, tooling, and later `innerHTML`
  support.
- Escaping rules protect text and attribute boundaries and keep raw-text
  elements verbatim.
- Template contents remain inspectable and serializable.

### Negative

- Serialization cannot reproduce original malformed source byte-for-byte.
- The serializer must track namespace and HTML element exceptions, which adds
  rule complexity.
- Serializer output can still be dangerous HTML if emitted directly without
  a sanitizer; this must be documented for API users.
- Doctype public/system identifiers, attribute quote normalization, and a
  scripting-conditional `noscript` rule are known round-trip/normalization
  limits recorded in `docs/KNOWN_GAPS.md`.

### Follow-up

- Round-trip, deep-tree, and invalid-input tests exist; Phase 2 added
  checked-handle and `innerHTML`/`outerHTML` coverage (`tests/fragments.rs`).
- Revisit sanitization as a separate, explicitly designed mechanism; do not
  conflate serialization with sanitization.

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Text or attribute value breaks out of context | Escaping tests for `&`, `<`, `>`, `"`, U+00A0 | Follow WHATWG escaping rules; raw-text elements handled explicitly |
| Void element receives an end tag | Void-element tests | Explicit void-element list; no end tag emitted |
| Template contents lost or duplicated | Template serialization tests | Serialize from the template contents fragment only |
| Stack overflow on deep trees | Deep-tree parse/serialize integration test (4,000 nested elements) | Explicit work stack; no recursive serializer traversal |
| Output assumed safe for untrusted insertion | Security review and docs | State clearly that serialization is not sanitization |
| Invalid or foreign handle passed to serializer | Owner-tag and bounds checks | Checked helpers return `UnknownNode`/`ForeignNode`; legacy `serialize_node` returns an empty string for unknown handles |
| False claim of byte-identical round-trip | Round-trip tests with malformed input | Document canonical normalization and test reparse equivalence |

## References

- Owner brief: serialization in Phase 1, "Never use hardcoded rendering
  results to fake compatibility", security requirements.
- WHATWG HTML Standard, serializing HTML fragments.
- ADR-0003 (DOM/template contents), ADR-0004 (error recovery).
- `docs/specs/01-html.md`, `docs/TESTING.md`.
