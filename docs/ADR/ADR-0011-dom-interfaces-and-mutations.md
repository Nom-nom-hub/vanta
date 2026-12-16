# ADR-0011: Script-Facing DOM Views and Checked Mutations

- **Status:** Accepted (Phase 2)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 1 exposed an arena construction API tailored to the HTML tree builder.
Phase 2 needs the read interfaces and mutations that page scripts and later
CSS/JavaScript phases expect, while keeping the arena private and preserving
Rust safety without `unsafe` or per-node `Rc<RefCell<_>>`.

## Decision

The arena remains the only storage. Phase 2 adds a Rust-level interface layer
on top of it:

### Read interfaces

- `Node<'a>` borrows `&Document`, a `NodeId`, and the node record. Typed views
  `Element<'a>`, `Text<'a>`, `Comment<'a>`, `DocumentType<'a>`,
  `DocumentFragment<'a>`, and `ProcessingInstructionView<'a>` come from
  checked constructors or `Document` accessor methods.
- Views expose node type/value/name, parent/child/sibling navigation, element
  sibling helpers, `child_nodes`, `children`, `descendants`, `ancestors`,
  `inclusive_ancestors`, `contains`, `text_content`, element namespace/local
  and qualified names, attribute reads (`get_attribute`, `has_attribute`,
  `attributes`, `id_attribute`, `class_name`, `class_names`), and template
  and doctype data.
- Views are read-only and compare by node handle (`PartialEq`/`Eq`).
  Mutations go through `&mut Document` methods; this avoids interior
  mutability and borrow-checker conflicts.
- Traversal iterators are borrow-based and iterative (`Children`,
  `ElementChildren`, `Descendants`, `Ancestors`, `FollowingSiblings`,
  `PrecedingSiblings`); `Descendants` is an explicit-stack pre-order walk, not
  recursion.

### Mutations and checks

- Creation: element, template, text, comment, doctype, processing
  instruction, fragment. Creation returns `Result<NodeId, DomError>` so the
  node cap can fail cleanly.
- Tree operations: `append_child`, `insert_before`, `replace_child`,
  `remove_child`, `remove_from_parent`, `clone_node(deep)`, `import_node`,
  and legacy `shallow_clone_element`.
- Inserting a `DocumentFragment` moves its children in order into the parent
  and empties the fragment. Replacing a child with a fragment inserts all
  fragment children and removes the old child. Validation runs before any
  link changes, covering cycles, reference parentage, leaf/container kinds,
  doctype placement, document element uniqueness, and fragment cycles.
- Failed operations return typed `DomError` values and leave the tree
  unchanged. `DomError::exception_name` maps variants to standard DOMException
  names for later Web IDL bindings.
- Attributes: get/has/set/remove/names, `add_attribute` exact duplicate
  handling, namespaced attribute identity. `ClassList` parses and edits
  ASCII-whitespace-separated class tokens, deduplicates in its token view,
  removes the `class` attribute when empty, and rejects empty or
  whitespace-containing tokens with `InvalidCharacter`.
- `text_content` / `set_text_content` follow DOM rules for each node kind.
  `clone_node` clones attributes and, when deep, descendants and template
  contents; Document cloning is handled by `Document::clone` with a new owner
  id. `import_node` copies into another document with new ids.
- Document metadata includes quirks mode, URL, ready state, and
  HTML-title-style `title`/`set_title`. Template contents stay detached and
  uniquely referenced.
- Not added in this phase: Web IDL/JavaScript objects, live cached
  `NodeList`/`HTMLCollection`, selector queries, shadow DOM, mutation
  observers, ranges, custom elements, or adoption across windows. Those need
  later interfaces and are listed in `docs/KNOWN_GAPS.md`.

## Consequences

- The arena stays compact and safe; DOM views cannot outlive their document
  borrow.
- Mutations are centralized and consistently checked, with one error type and
  explicit standard exception names.
- The API is a Rust interface layer, not yet a JavaScript binding; Phase 6
  must still wrap every handle and validate values at the script boundary.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Cycle or self-insertion | Pre-validate parent/descendant chain | `HierarchyViolation`; no links changed |
| Foreign or missing handle | Owner-tag and bounds checks | `ForeignNode`/`UnknownNode`; no mutation |
| Fragment insertion breaks document rules | Validate all fragment children before moving any | Error and fragment left intact |
| Partial mutation on error | Pre-validation; atomic tests | Tree unchanged after every failed operation |
| Class token contains whitespace/empty | `validate_token` | `InvalidCharacter`; attribute unchanged |
| Deep tree stack overflow | Iterative iterator, clone, drop and serialization | No recursive traversal |

## References

- WHATWG DOM Living Standard: node tree, mutation algorithms, attributes,
  `DOMTokenList`, `DocumentFragment`, `textContent`, cloning.
- ADR-0003, ADR-0010, ADR-0012.
- `docs/specs/02-dom.md`, `tests/dom_interfaces.rs`.
