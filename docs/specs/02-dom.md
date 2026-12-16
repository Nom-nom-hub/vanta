# Subsystem specification: DOM (`vanta-dom`)

Status: **Phase 1 subset implemented**; full DOM interfaces planned for Phase 2.
Owner: `vanta-dom`.

## 1. Purpose and ownership

`vanta-dom` is VANTA's custom document object model. It owns node storage,
tree structure, element and attribute data, text, comments, doctypes, quirks
mode, and mutation invariants. In Phase 1 it provides the arena document that
`vanta-html` builds and serializes. In Phase 2 it grows into the document and
node interface layer used by style, layout, JavaScript bindings, and browser
UI code.

It does not own HTML parsing, CSS, events, JavaScript values, or rendering.

## 2. Scope and non-goals

Phase 1 scope:

- Arena `Document` with compact `NodeId` values.
- Node kinds: document, document fragment (for template contents), doctype,
  element, text, comment, and processing instruction.
- Element namespace (HTML, SVG, MathML), local name, attributes, and template
  contents reference.
- Attributes store a local name, optional prefix, optional namespace (XLink,
  XML, XMLNS), value, and a `qualified_name()` helper.
- Processing instructions store a target and data.
- Doctype name, public identifier, and system identifier.
- Document quirks mode.
- Tree operations: create nodes, append, insert before, remove, move,
  shallow-clone an element, append to text, and read-only traversal.
- `DomError` for invalid operations.

Non-goals for Phase 1:

- Web IDL bindings and script-facing `Node`, `Document`, `Element`, and `Text`
  interfaces with all standard members.
- Live `HTMLCollection`/`NodeList`, `querySelector`, `classList`, `style`,
  dataset, shadow DOM, custom elements, mutation observers, or range APIs.
- Event dispatch and propagation (Phase 2).
- Selector matching (Phase 3).
- Thread-safe concurrent mutation or garbage collection.

## 3. Data model and interfaces

### 3.1 Node identity

- `NodeId` is a copyable, hashable, ordered handle wrapping a
  `NonZeroU32`. This gives `Option<NodeId>` the same size as `u32`.
- IDs are valid only in the `Document` that created them. `NodeId` carries
  no owner/document tag in Phase 1.
- Internally a `Document` stores nodes in a contiguous `Vec`. IDs are not
  reused while the document is alive, so removed nodes stay allocated and a
  stale handle refers to the detached node, never to a new node.
- Out-of-range IDs, including most IDs from another document, fail with
  `DomError::UnknownNode` or return `None` from read accessors. An in-range
  `NodeId` from another document is indistinguishable from a local ID and is a
  caller contract violation; ownership validation is deferred to a later
  owner-tag/generation design.

### 3.2 Node contents

A node stores:

- `parent`: optional parent node ID.
- `first_child`, `last_child`, `previous_sibling`, `next_sibling`: optional
  links forming a doubly linked sibling list for O(1) insertion/removal.
- `data`: one of:
  - `Document`
  - `DocumentFragment`
  - `Doctype(Doctype)`
  - `Element(ElementData)`
  - `Text(String)`
  - `Comment(String)`
  - `ProcessingInstruction(ProcessingInstruction)` (target and data)

`ElementData` stores:

- `namespace`: HTML, SVG, or MathML.
- `name`: local name as stored (lowercase for HTML elements; adjusted case
  for foreign elements where the standard requires it).
- `attributes`: ordered `Vec<Attribute>`. Order is insertion order; duplicate
  names are rejected or resolved by the caller (the HTML parser keeps the
  first duplicate).
- `template_contents`: optional `NodeId` of a `DocumentFragment` holding a
  `<template>` element's contents, or `None`.

`Attribute` stores a local `name`, optional `prefix`, optional
`AttributeNamespace` (`XLink`, `Xml`, `XmlNs`), and `value`. The parser stores
foreign attributes such as `xlink:href`, `xml:lang`, and `xmlns:xlink` with
those namespaces; ordinary attributes have no prefix or namespace. `Doctype`
stores a name, optional public identifier, and optional system identifier.
`QuirksMode` is `NoQuirks`, `Quirks`, or `LimitedQuirks`.

### 3.3 Public operations

The Phase 1 API exposes, at minimum:

- Document construction and capacity reservation.
- Node creation for elements, templates, text, comments, doctypes,
  processing instructions, and fragments. Creation returns
  `Result<NodeId, DomError>` so node-count limits can fail without corrupting
  the tree.
- Element attribute helpers plus read-only element data access;
  `add_attribute` rejects exact duplicates (same local name, prefix, and
  namespace) and returns `Ok(false)`.
- `append_child(parent, child) -> Result<(), DomError>`
- `insert_before(parent, new_child, reference) -> Result<(), DomError>`
- `remove_child(parent, child) -> Result<(), DomError>`
- `remove_from_parent(child) -> Result<(), DomError>`
- Shallow element clone for HTML formatting recovery.
- Text append/coalescing helper (`append_text` used by the parser).
- Template contents accessors: `template_contents` and
  `set_template_contents`. `create_template` creates the template's detached
  contents fragment; `set_template_contents` is a low-level helper that rejects
  a template that already has contents or a fragment already referenced by a
  template.
- Quirks-mode setter and read accessors for parent, children, siblings,
  ancestors, node data, document element, and template contents.
- `check_invariants()` for tests and diagnostics.
- Iterators over children and ancestors/descendants as needed. Iterators are
  read-only and do not expose arena internals.

Phase 2 will add a higher-level interface layer on this arena. The arena is
the storage engine, not a replacement for the standard DOM surface.

## 4. Invariants

All public operations preserve these invariants:

1. **One parent.** A node has at most one parent. A document/fragment child
   list contains each node at most once.
2. **Bidirectional links.** If `b` is the child of `a`, then `b.parent == a`.
   Sibling `next`/`prev` links agree, and the parent's `first_child` and
   `last_child` point to the ends of the list.
3. **No cycles.** A node cannot be inserted into itself or any of its
   descendants. An ancestor cannot become a child of its descendant.
4. **Kind constraints.** Only document, fragment, and element nodes can have
   children. Text, comment, and doctype nodes are leaves. Attribute nodes are
   not part of the tree.
5. **Document structure.** A document has at most one document element.
   Doctype placement and document-level structure are validated by the
   operation or by the parser; Phase 2 adds the full document constraints.
6. **Ownership (partial in Phase 1).** Out-of-range node IDs are rejected.
   `NodeId` has no owner tag, so an in-range ID from another document cannot
   be distinguished from a local node; callers must pass only IDs from the
   same `Document`.
7. **Atomic errors.** Any failed mutation leaves parent and sibling links
   unchanged.
8. **Template contents.** An HTML `<template>` element's contents fragment is
   detached from the main tree (`parent == None`) and referenced by at most
   one template element. It can contain nodes like any fragment.

`DomError` variants are: `UnknownNode`, `NotAContainer`, `NotAnElement`,
`NotATextNode`, `InvalidChildKind`, `HierarchyViolation`,
`DoctypeOutsideDocument`, `DuplicateDocumentElement`, `ReferenceNotChild`,
`NotAChild`, `TemplateContentsAlreadySet`, `NotATemplateElement`,
`TemplateFragmentAttached`, `TooManyNodes`, and `CorruptTree`. There is no
separate foreign-node error. `TemplateFragmentAttached` is a defensive check;
normal public operations create fragments with no possible parent.

## 5. Standards references

- WHATWG DOM Living Standard: node tree concepts, mutation algorithms
  (pre-insert, insert, remove, replace), node kinds, document structure.
- WHATWG HTML Living Standard: element namespaces, template contents
  fragment model, quirks mode modes.
- Phase 1 implements the tree-storage subset only; full conformance is a
  Phase 2+ goal and is recorded from real test runs.

## 6. Error handling

- Mutations return `Result<(), DomError>` (or `Result<NodeId, DomError>` for
  creation). No mutation partially applies on failure.
- Lookup/read accessors for an out-of-range ID fail gracefully (return `None`
  or `Err` depending on the operation); they never index out of bounds. An
  in-range ID from another document is a caller contract violation (see
  invariant 6).
- Parser-driven creation failures (the node cap) are mapped by `vanta-html`
  to a fatal parse diagnostic.
- No `unsafe` code. No `unwrap` on untrusted IDs in public operations.

## 7. Security considerations

- The DOM is the central representation of untrusted page content. Structural
  invariants prevent a malformed page from creating corrupt graphs or cycles
  that later traversal would follow indefinitely.
- The arena contains no executable data and performs no I/O.
- IDs are not pointers; out-of-range or stale IDs cannot cause memory
  unsafety. In-range handles from another document are not detected and must
  not cross a trust boundary without an owner check.
- Phase 2 script bindings must validate every argument crossing from script
  into DOM code. Script-visible objects wrap validated `NodeId`s; they do not
  expose raw memory.
- Serialization, rendering, and bindings must treat DOM strings as untrusted
  text, not as markup or commands.

## 8. Dependencies

- Rust standard library only in Phase 1 (no third-party crates).
- Consumers: `vanta-html` now; `vanta-style`, `vanta-layout`, `vanta-js`,
  `vanta-browser` later. `vanta-dom` depends on none of them.

## 9. Test strategy

- Unit tests for every tree operation on empty, single-child, and multi-child
  trees; first/middle/last insertion; moving nodes within the same parent;
  moving nodes between parents; removing and re-inserting.
- Negative tests for cycles (self and deep descendant), unknown/out-of-range
  IDs, non-container parents, invalid references, and atomic failure (tree
  unchanged after every error).
- Invariant checker run over documents produced by parser fixtures: verify
  parent/sibling consistency, no cycles, reachability from the document, and
  valid node kinds.
- Serialization integration tests in `vanta-html` exercise the public DOM
  API and catch accidental private coupling.
- Memory-layout assertions for `NodeId`/`Option<NodeId>` size and benchmark
  checks for node construction cost where practical.

## 10. Phase status and known limits

- **Phase 1 (implemented):** arena document plus parser/serializer-facing
  subset described above, covered by `crates/vanta-dom` unit tests and
  `tests/dom.rs`.
- **Phase 2 (planned):** full `Document`, `Element`, `Text`, `Comment`, and
  node traversal interfaces; mutation algorithms matching the DOM standard;
  attribute APIs; name/ID lookup; event foundation; document structure
  enforcement; template/content integration.
- Known Phase 1 limits: no script-visible DOM, no live collections, no event
  listeners, no selectors, no style integration, no sanitizer, no
  cross-document adoption, no owner tag or generation check for in-range
  foreign IDs, no node-ID reuse/reclamation strategy for long-lived edits, and
  no text mutation helpers beyond parser coalescing. Full document-level
  constraint checks are limited to what `check_invariants` and the mutation
  methods enforce.

## 11. Failure modes

| Failure | Detection | Handling |
| --- | --- | --- |
| Cycle or self-insertion | `DomError` from validation; negative tests | Reject before changing links |
| Out-of-range or stale `NodeId` | Bounds checks and parent/sibling checks | Return error or `None`; removed nodes stay detached and are never reused |
| In-range `NodeId` from another document | Caller contract; not detectable without an owner tag | Documented limitation; APIs take the owning `Document`, and an owner tag is a later design option |
| Corrupted sibling links | Invariant checker in tests/debug builds | Fix mutation implementation; assertions in debug builds |
| Node-limit exceeded | `DomError` mapped to fatal parse diagnostic | Stop parse, return partial document with error |
| Failed mutation leaves partial changes | Atomicity tests | Pre-validate all conditions before pointer updates |
| Text node fragmentation | Parser coalescing tests | Append character runs to the existing trailing text node |
| Template contents lost or attached to main tree | Template serialization/tree tests | Dedicated fragment node referenced by element; serializer includes it at the template position |
