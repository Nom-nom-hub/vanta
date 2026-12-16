# Subsystem specification: HTML (`vanta-html`)

Status: **Phase 1 implemented; Phase 2 adds fragment parsing and `innerHTML`/`outerHTML`** (reviewed 2026-12-16).
Owner: `vanta-html`.
Depends on: `vanta-core` (spans and locations), `vanta-dom` (document tree).
Standard: WHATWG HTML Living Standard, parsing and serialization sections, as
reviewed on 2026-12-16. That live specification includes
processing-instruction tokens and nodes and folds select parsing into the
in-body insertion mode; this implementation follows that snapshot. Full
conformance is not claimed; see section 11 and
[KNOWN_GAPS.md](../KNOWN_GAPS.md).

## 1. Purpose and ownership

`vanta-html` turns HTML text into a `vanta_dom::Document` using a custom
tokenizer and tree builder. It recovers from malformed markup according to
HTML parsing rules, records diagnostics, serializes DOM subtrees back to HTML
text, and parses HTML fragments with context element rules. It owns input
preprocessing, tokenization, character reference resolution, tree
construction, insertion modes, active formatting elements, serialization, and
the `innerHTML`/`outerHTML`/fragment API boundary.

It does not own the DOM data structure, CSS, layout, rendering, script
execution, network loading, or encoding sniffing.

## 2. Scope and non-goals

In scope (Phase 1 plus Phase 2 fragment work):

- Input preprocessing: BOM removal, CRLF/CR to LF normalization.
- HTML tokenizer: data, tag, attribute, comment, DOCTYPE, processing
  instruction, CDATA, RCDATA, RAWTEXT, script data (including escaped and
  double-escaped states), and PLAINTEXT states.
- Named, decimal, and hexadecimal character references, including the full
  WHATWG named character reference table and legacy no-semicolon rules.
- Tree construction with HTML insertion modes, implied `html`/`head`/`body`,
  optional end-tag recovery, formatting element recovery, tables, the current
  in-body select rules, template contents, framesets, processing instructions,
  and foreign content (SVG/MathML) with integration points and attribute
  namespaces.
- Typed parse diagnostics with byte spans and bounded storage.
- HTML serialization of a document, node, or serialization-ready subtree.
- Phase 2: HTML fragment parsing with `FragmentContext`, context element
  tokenizer state/insertion-mode reset/form/quirks/foreign rules, and
  `innerHTML`/`outerHTML` getters and setters with template contents.

Non-goals:

- Byte decoding, encoding sniffing, or charset selection. Input is UTF-8 `&str`.
- `insertAdjacentHTML`, `document.write`, script-driven parsing, or adoption
  of nodes across documents/windows.
- Executing scripts, loading subresources, resolving external entities, or
  applying CSP.
- A streaming pull parser integrated with the network layer.
- HTML sanitization. Serialization is not a security filter.
- Full web-platform conformance claims. Conformance is reported only from
  actual test runs.

## 3. Inputs, outputs, and public interfaces

Inputs:

- A UTF-8 string slice `&str`.
- `ParseOptions` for parse bounds and the scripting flag.
- A `&Document` and `NodeId` for serialization, fragment contexts, and HTML
  mutation.
- `FragmentContext` for fragment parsing.

Outputs:

- `ParseResult` containing the `Document`, recorded `ParseError` values, and
  the count of diagnostics dropped after the cap.
- `FragmentParseResult` containing a temporary `Document`, a detached
  `DocumentFragment` node, diagnostics, and dropped count.
- `MutationDiagnostics` (recoverable errors) or `HtmlMutationError` on setter
  failure.
- Serialized HTML as `String`.

Public API contract (Phase 1 plus Phase 2 additions):

```rust
pub fn parse_document(input: &str) -> ParseResult;
pub fn parse_document_with_options(input: &str, options: ParseOptions) -> ParseResult;
pub fn serialize_document(document: &Document) -> String;
pub fn serialize_node(document: &Document, node: NodeId) -> String;
pub fn serialize_node_checked(document: &Document, node: NodeId) -> Result<String, DomError>;
pub fn serialize_children_checked(document: &Document, node: NodeId) -> Result<String, DomError>;
pub fn parse_fragment(input: &str, context: &FragmentContext) -> FragmentParseResult;
pub fn parse_fragment_with_options(input: &str, context: &FragmentContext, options: ParseOptions) -> FragmentParseResult;
pub fn inner_html(document: &Document, element: NodeId) -> Result<String, DomError>;
pub fn outer_html(document: &Document, element: NodeId) -> Result<String, DomError>;
pub fn set_inner_html(document: &mut Document, element: NodeId, html: &str, options: ParseOptions) -> Result<MutationDiagnostics, HtmlMutationError>;
pub fn set_outer_html(document: &mut Document, element: NodeId, html: &str, options: ParseOptions) -> Result<MutationDiagnostics, HtmlMutationError>;
```

- `parse_document` uses `ParseOptions::default()`;
  `parse_document_with_options` applies explicit bounds and flags.
- `serialize_document` serializes the document's children (doctype and
  document element) in tree order.
- `serialize_node` serializes the given node and its descendants. Serializing
  a document node is equivalent to `serialize_document`. For legacy
  compatibility an unknown `NodeId` returns an empty string.
- `serialize_node_checked` and `serialize_children_checked` reject unknown or
  foreign handles with `DomError::UnknownNode`/`DomError::ForeignNode`.
- Fragment parsing returns a temporary document and a detached
  `DocumentFragment` holding the synthetic root's children. Callers import
  nodes into a target document through `vanta-dom`; the HTML setters do this
  atomically.
- `inner_html`/`outer_html` validate the element handle and return `Result`.
  `innerHTML` on an HTML `<template>` reads/writes its template contents
  fragment. `set_inner_html` and `set_outer_html` return recoverable parse
  diagnostics; fatal parse errors return `HtmlMutationError::ParseFailure`
  and DOM errors return `HtmlMutationError::Dom`. Failed setters leave the
  target document unchanged. `set_outer_html` rejects a detached node or a
  document-element target with `NoModificationAllowed`.
- `HtmlDocumentExt` exposes the same four operations as methods on
  `Document`.

`ParseOptions` controls at least:

- the maximum number of diagnostics kept (`max_errors`);
- the maximum number of DOM nodes the parser may create (`max_nodes`);
- whether scripting is enabled for `<noscript>` parsing behavior.

`ParseResult` exposes the document, the retained diagnostics, and a count of
dropped diagnostics. A fatal limit diagnostic marks an incomplete parse.

The tokenizer is also exposed as a low-level module for tests and future
consumers. Its public surface is `Tokenizer`, `Token`, `TokenKind`,
`TagToken`, `DoctypeToken`, `ProcessingInstructionToken`, `TokenizerMode`
(data, RCDATA, RAWTEXT, script data, PLAINTEXT), token spans, and drained
diagnostics. Internal state names and temporary buffers are not public API.

## 4. Pipeline

1. **Preprocess.** Remove a leading U+FEFF BOM. Normalize CRLF and lone CR to
   LF. Borrow the input when no change is needed; otherwise allocate a
   normalized copy.
2. **Tokenize.** Run the state machine over the normalized input. Tokens are
   doctype, start tag, end tag, comment, processing instruction, character
   run, and EOF. Each token carries a byte span in the normalized input.
3. **Tree construct.** The tree builder consumes tokens, manages insertion
   modes and stacks, creates DOM nodes through `vanta-dom`, and may switch the
   tokenizer mode (`RCDATA`, `RAWTEXT`, script data, `PLAINTEXT`).
4. **Return.** Return the document with diagnostics. On a node-limit failure,
   stop and return the partial document with a fatal diagnostic.
5. **Fragment path (Phase 2).** Preprocess and tokenize with the tokenizer
   state selected by `FragmentContext`. Build in a temporary `Document` with
   a synthetic `html` root and a detached clone of the context element; the
   builder uses the context for reset insertion mode, foreign/integration
   rules, form pointer, and quirks mode. Move the synthetic root's children
   into a detached `DocumentFragment` and return it with diagnostics.
6. **`innerHTML`/`outerHTML` (Phase 2).** Parse into a temporary document,
   reject fatal parses, import descendants into a staging fragment owned by
   the target document, then replace the target's children or node. Get
   operations use checked serialization (children for `innerHTML`, the node for
   `outerHTML`).

### 4.1 Tokenizer states

The tokenizer covers these state families:

- Data and tag-open; end-tag-open; tag-name.
- Attribute name, after-attribute-name, before-attribute-value, double-quoted,
  single-quoted, unquoted, after-quoted-value, and self-closing-start-tag.
- Markup declaration open, bogus comment, and comment states: start, start
  dash, comment, less-than sign, less-than sign bang, less-than sign bang
  dash, less-than sign bang dash dash, end dash, end, end bang.
- DOCTYPE states: before name, name, after name, public/system keywords,
  before/inside quoted public and system identifiers, between identifiers,
  after system identifier, and bogus DOCTYPE.
- CDATA section, bracket, and end states when the adjusted current node is in a
  foreign namespace; otherwise CDATA syntax falls back to a bogus comment with
  a parse error.
- Processing-instruction states: open, target, after target, data, and
  questionable end. A target starts with an ASCII letter or `_`, continues
  with ASCII letters, digits, `-`, or `_`, and is matched case-insensitively
  against the disallowed targets `xml` and `xml-stylesheet`. Invalid or
  disallowed targets become bogus comments whose data starts with `?`, with a
  typed diagnostic. A valid instruction ends at `?>` or `>`, and EOF records
  an EOF diagnostic.
- RCDATA, RAWTEXT, script data, script data escaped/double-escaped, and
  PLAINTEXT states, including appropriate-end-tag checks against the last
  emitted start tag.

Tag and attribute names are ASCII-lowercased in the HTML namespace. Duplicate
attributes are dropped (the first occurrence wins) with a diagnostic. NUL in
tag names, attribute names, attribute values, comments, and raw text is
replaced with U+FFFD where required by the parsing rules; NUL in data is
emitted as a parse error and then handled by the tree builder per spec.

### 4.2 Character references

- Named references use the full WHATWG named character reference table,
  generated into a static sorted Rust table from the standards entity data.
  Longest-match lookup is used. Legacy names without a semicolon are supported
  only where the standard permits them and follow the attribute exception for
  a following `=` or alphanumeric character.
- Numeric references support decimal and hexadecimal forms, optional leading
  zeros, and the semicolon rules. Invalid code points, surrogates, control
  references, noncharacters, and out-of-range values are handled with the
  standard replacement and diagnostic rules, including the Windows-1252
  mapping for C1 controls.
- An ampersand that does not begin a valid reference is emitted literally.
  No external DTD or network lookup is used.

### 4.3 Tree construction

The tree builder owns:

- The stack of open elements, active formatting elements with scope markers,
  template insertion modes, template contents fragments, head/form pointers,
  frameset-ok flag, foster-parenting flag, and pending table text.
- Insertion modes: initial, before html, before head, in head, in head
  noscript, after head, in body, text, in table, in table text, in caption,
  in column group, in table body, in row, in cell, in template, after body,
  in frameset, after frameset, after after body, and after after frameset.
  The current live specification no longer has separate `in select` or
  `in select in table` modes; select parsing uses the current in-body rules.
- Implied document structure (`html`, `head`, `body`), implied end tags,
  scope checks (default, button, list item, table) with their standard
  boundary-element lists, special elements, optional closing behavior, and
  reconstruction of active formatting elements.
- Processing instructions are inserted as PI nodes in the document modes,
  table modes, template mode, and foreign content, following the live
  specification's insertion-mode rules.
- The adoption agency algorithm for misnested formatting elements.
- Table recovery: implied `tbody`/`tr`, foster parenting of misplaced content,
  caption/column/cell closure, table text buffering, `form` handling inside
  template/table contexts, and cell closure based on matching end-tag names.
- Select handling in the in-body mode: current rules for `select`, `option`,
  `optgroup`, `hr`, `input`, and nested select/option/optgroup closure
  (including content such as `div` and `button` inside select).
- `<template>` contents stored in a separate document fragment reachable from
  the template element, with template insertion modes and markers.
- Frameset insertion modes (`in frameset`, `after frameset`, `after after
  frameset`) and `frameset-ok` handling.
- Foreign content for SVG and MathML: namespace insertion, SVG tag-name and
  MathML/SVG attribute adjustments, integration points (`foreignObject`,
  `desc`, `title`, MathML text integration points, `annotation-xml`),
  self-closing handling, breakout tags, and HTML re-entry. Foreign attributes
  are stored with optional prefix and namespace (XLink, XML, XMLNS).
- Quirks-mode classification from the DOCTYPE (no-quirks, quirks,
  limited-quirks) using the standard public/system identifier rules.

Tokenizer switching is driven by the tree builder when it enters text mode:
`title`/`textarea` use RCDATA; `style`, `xmp`, `iframe`, `noembed`,
`noframes`, and scripting-enabled `noscript` use RAWTEXT; `script` uses script
data; `plaintext` uses PLAINTEXT. The tokenizer returns to data after the
appropriate end tag is processed in the text insertion mode, or at EOF.

### 4.4 Error recovery and diagnostics

- Every recoverable parse error is represented by a typed diagnostic code and
  a byte span in the normalized input. Messages are not the stable contract;
  codes are.
- Errors are recorded in a bounded list. When the cap is reached, later errors
  increment a dropped count instead of allocating without bound.
- Parse errors never abort parsing unless a resource limit is hit.
- A node-limit failure is fatal: tree construction stops, a fatal diagnostic
  is recorded, and the partial document is returned. Callers must inspect the
  result before treating the document as complete.
- The parser must not panic on arbitrary `&str` input.

### 4.5 Serialization

`serialize_document` and `serialize_node` implement tree serialization:

- Elements emit `<name`, attributes in insertion order as ` name="value"`,
  and `>`. Attribute names use the qualified name (`prefix:local` when a
  prefix is present, otherwise the local name). Attribute values escape `&`,
  U+00A0, and `"` with named references.
- HTML void elements emit no end tag.
- Text whose parent has local name `style`, `script`, `xmp`, `iframe`,
  `noembed`, `noframes`, `plaintext`, or `noscript` is emitted literally;
  other text escapes `&`, U+00A0, `<`, and `>`.
- Comments emit `<!--data-->` without escaping.
- Processing instructions emit `<?target data?>` (with one space before
  empty data, for example `<?pi ?>`).
- Doctypes emit only `<!DOCTYPE name>`, as in the HTML serialization
  algorithm; public and system identifiers remain available in the DOM.
- Template elements serialize their template contents.
- Foreign elements use their stored local name and qualified attribute names
  and serialize normally (not as HTML void elements).
- Traversal uses an explicit work stack, so deeply nested trees do not
  consume native call-stack frames.

Serialization does not sanitize content and does not promise byte-identical
round trips for malformed input. Serializing then reparsing must produce an
equivalent DOM for well-formed input; tests assert this on fixtures.

## 5. Invariants

- Every `NodeId` referenced by tokens or builder stacks belongs to the
  document being built.
- The open-elements stack and active-formatting list contain only element
  nodes from the current document.
- A node has exactly one parent; sibling links are consistent in both
  directions; child order matches insertion order.
- Text nodes are never empty when created by character tokens; adjacent
  character tokens inserted in the same location coalesce into one text node.
- Duplicate attributes are not present on an element created by the parser.
- Serialization never borrows mutable DOM state and never panics on a valid
  `Document` and an existing `NodeId`. Legacy `serialize_node` returns an
  empty string for an unknown ID; checked variants return an error.
- Parsing is deterministic: the same normalized input and options yield the
  same tree, diagnostics, and dropped count.

## 6. Standards references

- WHATWG HTML Living Standard: infrastructure (preprocessing, tokens, named
  character references), tokenization, tree construction, and serializing
  HTML fragments.
- WHATWG Infra and Encoding standards only where referenced by the HTML
  parsing rules (ASCII case-insensitivity, code point handling). Encoding
  detection itself is out of scope for Phase 1.

## 7. Error handling

- Recoverable syntax errors follow the HTML parsing rules and become typed
  diagnostics; the parser does not abort for them.
- The node cap is fatal and returns a partial document with a fatal
  diagnostic. The diagnostics cap increments a dropped count.
- The serializer and tokenizer must not return a misleading success result
  after an error; diagnostics and the partial-document status are the
  caller-visible contract.

## 8. Security considerations

- HTML is untrusted input. The parser never executes content, loads URLs,
  reads files, or expands external entities.
- Entity expansion is static table lookup only. Named references cannot cause
  exponential expansion because they resolve to at most two code points per
  reference.
- The node cap, diagnostics cap, and non-recursive serialization protect
  against memory and stack denial of service.
- Malformed UTF-8 cannot reach the parser through `&str`, but NUL, lone
  surrogates (impossible in Rust `char`), noncharacters, and hostile nesting
  are handled by the tokenizer/tree builder rules.
- Diagnostics may include byte spans and structural details; they must not
  include secrets because the parser receives only page content.
- Serialized output and `innerHTML`/`outerHTML` output are not sanitized.
  Callers must not inject them into another HTML context without additional
  escaping; this is a documented non-goal.
- Fragment parsing and `innerHTML`/`outerHTML` reject foreign/unknown handles
  through document-tagged `NodeId` checks and use a temporary document before
  importing nodes.

## 9. Dependencies

- `vanta-core`: `ByteSpan` and source location helpers for diagnostics.
- `vanta-dom`: document arena, DOM interfaces, mutation API, and events.
- No third-party crates.

## 10. Test strategy

- **Unit tests:** tokenizer state families (including processing instructions),
  character reference classes, tag/attribute edge cases, comment and DOCTYPE
  edge cases, tokenizer switching and script escaping, quirks classification,
  and DOM layout invariants.
- **Integration tests:** `tests/dom.rs`, `tests/tokenizer.rs`,
  `tests/tree_construction.rs`, `tests/error_recovery.rs`,
  `tests/serializer.rs`, `tests/fixtures.rs`, and `tests/fragments.rs` cover
  full document parse-to-DOM checks, malformed-input recovery fixtures, option
  limits (error cap, node cap, scripting flag), foreign content, processing
  instructions, serializer escaping/void elements/deep nesting, fragment
  context rules, `innerHTML`/`outerHTML` diagnostics/atomicity, and invariant
  checks on produced documents.
- **Conformance:** `tools/tree_construction_probe.py <fixture-dir>` runs the
  WPT `html/syntax/parsing/resources/tree-construction` `.dat` fixtures
  against `examples/dump_tree`, with fragment cases enabled via
  `VANTA_FRAGMENT_CONTEXT` and reported separately. Latest measured result:
  1973 total, 1963 passed, 10 failed, 0 fragment skipped; full-document 1757/
  1767 and fragments 206/206. Six failures need script execution; four are
  upstream `<selectedcontent>` cases not present in the reviewed live
  specification. See [KNOWN_GAPS.md](../KNOWN_GAPS.md).
- **Fuzzing:** not yet implemented; planned for later phases.
- **Security checks:** hostile nesting, duplicate attributes, diagnostics
  truncation, malformed input corpora.
- **Performance:** `cargo bench --bench phase1` measures parse and serialize
  throughput and round-trip latency with results in
  [PERFORMANCE.md](../PERFORMANCE.md).

A test passes only when it asserts observable DOM structure, diagnostic codes,
or serialized output. Test counts and known failing conformance areas are
reported from real runs, not estimated.

## 11. Phase status and known limits

- **Phase 1 (implemented for this scope):** tokenizer, character references,
  tree builder, error recovery, processing instructions, foreign content,
  and serializer are implemented and covered by unit and workspace integration
  tests.
- **Phase 2 additions (implemented):** fragment parsing with context element
  rules, `innerHTML`/`outerHTML` getters and setters with template contents,
  checked serialization helpers, and all 206 fragment WPT probe cases enabled
  and passing.
- Known limits: `&str` input only; no encoding sniffing; no script execution;
  no streaming parser; no `insertAdjacentHTML`/`document.write`; no full
  conformance claim; token and diagnostic spans refer to normalized input, not
  original byte offsets when normalization changes length. Six scripted and
  four `<selectedcontent>` WPT tree-construction fixture cases fail. Full
  details are in [KNOWN_GAPS.md](../KNOWN_GAPS.md).

## 12. Failure modes

| Failure | Detection | Handling |
| --- | --- | --- |
| Unterminated tag, comment, DOCTYPE, or raw text | Tokenizer tests and diagnostics | Emit EOF per spec, record EOF diagnostic, finish with partial tree |
| Bad character reference | Character reference tests | Literal text plus specific diagnostic or replacement per spec |
| Duplicate attribute | Duplicate-attribute diagnostic | Keep first value, drop later duplicate |
| Misnested formatting elements | Adoption recovery tests | Adoption agency algorithm; record parse error where required |
| Misplaced table content | Foster-parenting tests | Foster parent text/elements; record parse error |
| Deep or huge input | Node limit and diagnostics cap | Stop with fatal diagnostic or count dropped errors; bounded memory |
| Unexpected parser state | Debug assertions and fuzz tests | No panic on valid `&str`; fix state handling in code |
| Serializer or HTML API called with an invalid or foreign `NodeId` | Owner-tag/bounds checks in checked APIs | `ForeignNode`/`UnknownNode` error; legacy `serialize_node` returns an empty string for unknown IDs |
| `innerHTML`/`outerHTML` setter parse failure | Fragment parse completeness check | Recoverable errors returned in diagnostics; fatal errors return `ParseFailure` and leave DOM unchanged |
| Tokenizer switched to wrong text mode | Integration tests | Tree builder drives mode exclusively; text-mode exit restores data state |
