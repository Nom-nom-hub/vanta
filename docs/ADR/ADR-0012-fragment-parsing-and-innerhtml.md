# ADR-0012: HTML Fragment Parsing and `innerHTML`/`outerHTML` Boundary

- **Status:** Accepted (Phase 2)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 1 parsed complete HTML documents only. Phase 2 must parse HTML fragments
with the WHATWG context-element rules and provide DOM `innerHTML`/`outerHTML`
getters and setters. `vanta-dom` must not depend on `vanta-html` (that would
create a cycle); the HTML-specific algorithm therefore belongs to
`vanta-html`.

## Decision

- **Algorithm location:** `vanta-html::fragment` owns
  `FragmentContext`, `FragmentParseResult`, `parse_fragment`, and
  `parse_fragment_with_options`. `vanta-html::html_mutation` owns
  `inner_html`, `outer_html`, `set_inner_html`, `set_outer_html`,
  `HtmlDocumentExt`, `MutationDiagnostics`, and `HtmlMutationError`.
- **Context element:** `FragmentContext` stores namespace, local name,
  attributes, quirks mode, and whether a `form` ancestor exists. Constructors
  are `FragmentContext::html`, `new`, and `from_element(&Document, NodeId)`;
  the last validates ownership/element kind and walks ancestors for `form`.
  Builder methods set attributes, quirks mode, and form ancestor.
- **Parser execution:** The fragment parser creates a temporary `Document`
  with a synthetic `html` root and a detached clone of the context element.
  The context selects the initial tokenizer state (RCDATA, RAWTEXT, script
  data, PLAINTEXT, or data; foreign contexts use data), feeds
  `reset_insertion_mode`, foreign-content/integration-point decisions, the
  form pointer, and quirks mode. After the complete parse, the synthetic root's
  children are moved into a detached `DocumentFragment` in the result. The
  result carries retained diagnostics and dropped-error count.
- **DOM import:** Nodes from the temporary document are never inserted
  directly into the caller's document. Getters serialize the target; setters
  parse into the temporary document, import descendants into a staging
  fragment owned by the target document, and only then replace the target
  children or node. Fatal parse errors (`ParseFailure`, including
  node-limit) and DOM errors leave the target document unchanged.
- **Error reporting:** Recoverable parse errors are returned in
  `MutationDiagnostics`; they are not swallowed. Fatal errors return
  `HtmlMutationError::ParseFailure` with the diagnostics. DOM failures return
  `HtmlMutationError::Dom(DomError)`.
- **Targets and positions:** `innerHTML` targets elements; for an HTML
  `<template>` element it reads and writes the template contents fragment.
  `outerHTML` set fails with `NoModificationAllowed` for a node with no parent
  or whose parent is the Document node. Serialization escapes text and
  attributes as HTML and is still not a sanitizer.
- **Serialization helpers:** `serialize_node_checked` and
  `serialize_children_checked` reject foreign/unknown handles with
  `ForeignNode`/`UnknownNode`. Legacy `serialize_node` keeps its documented
  empty-string behavior for unknown handles; new Phase 2 APIs use checked
  variants. `inner_html` serializes children (the template fragment for
  templates); `outer_html` serializes the element itself.

## Consequences

- All 206 fragment WPT tree-construction cases now run and pass in the probe.
- Crate dependency direction remains acyclic: `vanta-html` depends on
  `vanta-dom`, never the reverse.
- A failed `innerHTML`/`outerHTML` setter leaves the caller document intact;
  temporary parse nodes are dropped with their temporary document.
- Fragment parsing is synchronous and UTF-8 `&str` based, consistent with the
  Phase 1 parser limits (no encoding sniffing, no script execution).

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Foreign/unknown target handle | Checked DOM accessors and serializer | `DomError::ForeignNode`/`UnknownNode`; no change |
| Fatal node limit during fragment parse | `FragmentParseResult::is_complete` | `ParseFailure` with diagnostics; target unchanged |
| Recoverable parse error | Parser diagnostics | Returned in `MutationDiagnostics`; tree updated |
| Template target | Template check in `inner_target` | Operates on template contents fragment |
| Detached or document-child `outerHTML` target | Parent/type check | `NoModificationAllowed`; no change |
| Fragment context wrong state | Context unit/integration tests and WPT fragment probe | Context construction and parser reset logic covered; 206/206 pass |

## References

- WHATWG HTML Living Standard: parsing HTML fragments, fragment serialization,
  `innerHTML`/`outerHTML` setters and getters.
- ADR-0004, ADR-0009, ADR-0010, ADR-0011.
- `docs/specs/01-html.md`, `docs/specs/02-dom.md`,
  `tests/fragments.rs`.
