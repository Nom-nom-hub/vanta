# Subsystem specification: DOM (`vanta-dom`)

Status: **Phase 2 implemented for the documented scope** (Rust-level DOM
interfaces, checked mutations, traversal, attributes/class list, event
foundation, and document-tagged handles). Later browser-facing layers (Web
IDL/JavaScript bindings, live collections, selectors, shadow DOM, event loop)
are not present.

Owner: `vanta-dom` (with HTML fragment and `innerHTML`/`outerHTML` operations
in `vanta-html`).

## 1. Purpose and ownership

`vanta-dom` is VANTA's custom document object model. It owns node storage,
tree structure, element and attribute data, text, comments, doctypes, quirks
mode, document metadata, mutation invariants, and the event listener/dispatch
foundation. `vanta-html` consumes this API to build documents, serialize
them, parse HTML fragments, and implement `innerHTML`/`outerHTML`.

It does not own HTML parsing, CSS, selectors, JavaScript values, Web IDL
bindings, rendering, or the browser event loop.

## 2. Scope and non-goals

Implemented in Phase 2:

- Arena `Document` with document-tagged `NodeId` values that reject handles
  from other documents.
- Node kinds: document, document fragment, doctype, element, text, comment,
  processing instruction (`document`, `document-fragment`, `doctype`,
  `element`, `text`, `comment`, `processing-instruction`).
- Script-facing read views: `Node`, `Element`, `Text`, `Comment`,
  `DocumentType`, `DocumentFragment`, `ProcessingInstructionView`, and
  `NodeType`.
- Parent, child, sibling, element sibling, ancestor, and descendant traversal
  iterators (`Children`, `ElementChildren`, `Descendants`, `Ancestors`,
  `FollowingSiblings`, `PrecedingSiblings`) plus `contains`.
- Checked tree mutations: create, append, insert before, replace, remove,
  detach, shallow/deep clone, cross-document import, text content, and
  `DocumentFragment` insertion/replacement.
- Attributes with optional prefix/namespace (XLink, XML, XMLNS), attribute
  helpers, and `ClassList` (`DOMTokenList`-style class editing).
- Template contents fragment handling, doctype data, document metadata (URL,
  ready state, quirks mode, title), and standard DOMException-name mapping.
- Event types, listeners (`capture`, `once`, `passive`), capture/target/bubble
  dispatch order, stopping, cancellation, and listener removal.
- HTML fragment parsing and `innerHTML`/`outerHTML` integration in
  `vanta-html`, with context element rules and separate fragment probe counts.

Non-goals for Phase 2:

- Web IDL/JavaScript wrapper objects, `window`, script execution, and event
  loop/timers (Phase 6).
- Live cached `NodeList`/`HTMLCollection`, `querySelector`/`querySelectorAll`,
  selector matching (Phase 3), shadow DOM, custom elements, mutation
  observers, ranges, and adoption across documents/windows.
- Predefined UI event interfaces (`MouseEvent`, keyboard events, etc.),
  default actions, inline event handler attributes, and shadow-DOM
  retargeting.
- HTML sanitization, encoding sniffing, streaming parsing, or rendering.

## 3. Data model and interfaces

### 3.1 Node identity

- `NodeId` is a `NonZeroU64` packing a document owner id in the high 32 bits
  and a one-based arena index in the low 32 bits. `NodeId` and
  `Option<NodeId>` are each 8 bytes (see ADR-0010).
- Each `Document` gets a process-unique owner id from an atomic counter.
  Handles from another document are detected before indexing and return
  `DomError::ForeignNode` (or `None` from lookup helpers). Same-document
  missing slots return `DomError::UnknownNode`.
- Nodes live in a contiguous `Vec` owned by `Document`. Removed nodes keep
  their slot and remain valid detached handles until the document is dropped;
  slots are never reused.
- `Document::clone` allocates a new owner id and remaps all internal links and
  template-contents handles. Old handles are foreign to the clone. Listeners
  are not cloned.
- `Document::import_node` copies a node subtree from another document into the
  destination document with new handles.

### 3.2 Node contents

A node record stores:

- `parent`: optional parent node ID.
- `first_child`, `last_child`, `previous_sibling`, `next_sibling`: optional
  links forming a doubly linked sibling list for O(1) insertion/removal.
- `data`: `Document`, `DocumentFragment`, `Doctype(Doctype)`,
  `Element(ElementData)`, `Text(String)`, `Comment(String)`, or
  `ProcessingInstruction(ProcessingInstruction)`.

`ElementData` stores namespace (HTML, SVG, MathML), local name as stored
(lowercase for HTML; adjusted case where required for foreign elements),
ordered attributes, and optional `template_contents` fragment handle.

`Attribute` stores a local name, optional prefix, optional
`AttributeNamespace`, and value; `qualified_name()` returns prefix:local when
prefixed. `Doctype` stores name, public identifier, and system identifier.
`QuirksMode` is `NoQuirks`, `Quirks`, or `LimitedQuirks`.

### 3.3 Public operations

Read views (borrow `&Document`, read-only, compare by handle):

- `Document::node`, `element_node`, `text_node`, `comment_node`,
  `doctype_node`, `fragment_node` return typed views for a valid handle.
- `Node`: `node_type`, `node_type_value`, `node_name`, `node_value`, parent
  and first/last child, siblings, element sibling helpers,
  `has_child_nodes`, `child_element_count`, `child_nodes`, `children`,
  `ancestors`, `inclusive_ancestors`, `descendants`, `text_content`,
  `contains`, and `as_element`/`as_text`/`as_comment`/`as_doctype`/
  `as_processing_instruction`/`as_document_fragment`.
- `Element`: namespace/local/qualified tag name, `attributes`,
  `get_attribute`, `has_attribute`, `id_attribute`, `class_name`,
  `class_names`, `children`, `descendants`.
- `Text`/`Comment`: `data`; `Text::length`; `DocumentType`: `name`,
  `public_id`, `system_id`; `ProcessingInstructionView`: `target`, `data`;
  `DocumentFragment`: `child_nodes`, `children`, `descendants`.

Document mutation and metadata:

- Construction (`new`, `with_capacity`), `document_id`, `len`, `root`.
- Metadata: `quirks_mode`/`set_quirks_mode`, `url`/`set_url`,
  `ready_state`/`set_ready_state`, `title`/`set_title` (HTML title style),
  `document_element`.
- Creation: `create_element`, `create_template`, `create_text`,
  `create_comment`, `create_doctype`, `create_processing_instruction`,
  `create_fragment`. Creation returns `Result<NodeId, DomError>`.
- Attributes: `add_attribute` (exact duplicate returns `Ok(false)`),
  `get_attribute`, `has_attribute`, `set_attribute`, `remove_attribute`,
  `attribute_names`, `class_list`.
- Tree: `append_child`, `insert_before`, `replace_child`, `remove_child`,
  `remove_from_parent`, `clone_node(deep)`, `import_node`,
  `shallow_clone_element`, `append_text`, `text_content`,
  `set_text_content`.
- Traversal helpers over `&Document` mirror the view iterators:
  `parent`, `first_child`, `last_child`, `next_sibling`, `previous_sibling`,
  `children`, `element_children`, `ancestors`, `descendants`,
  `following_siblings`, `preceding_siblings`, `contains_node`.
- Template helpers: `template_contents`, `set_template_contents`,
  `create_template`.
- `check_invariants()` validates links, reachability, cycles, and node kinds
  for tests and diagnostics.

`DocumentFragment` insertion semantics:

- `append_child(parent, fragment)` or `insert_before(parent, fragment, ref)`
  validates ownership and all children first, then moves the fragment's
  children in order into `parent` (before `ref` when given) and leaves the
  fragment empty and parentless. An empty fragment is a successful no-op.
- `replace_child(parent, fragment, old)` validates all fragment children
  first, removes `old`, inserts the fragment children in order, and empties
  the fragment. `replace_child(parent, old, old)` is a no-op.
- Validation rejects cycles (including inserting a fragment into itself or
  its descendant), non-container parents, invalid reference nodes, invalid
  child kinds, doctype outside the document, text directly under the
  document, and multiple document elements. Validation covers the whole
  fragment before any link changes.

`ClassList` methods (`length`, `item`, `contains`, `add`, `remove`, `toggle`,
`replace`, `value`, `set_value`, `to_vec`) view tokens as an ordered unique
set parsed from ASCII whitespace, serialize tokens with single spaces, remove
the `class` attribute when the set becomes empty, and reject empty tokens or
tokens containing ASCII whitespace with `DomError::InvalidCharacter`.
`set_value` stores the raw attribute value; token views parse and deduplicate
it.

Event APIs on `Document` (`add_event_listener`, `remove_event_listener`,
`dispatch_event`) are specified in section 4.4 and ADR-0013.

HTML-specific operations are in `vanta-html`:

- `FragmentContext`, `FragmentParseResult`, `parse_fragment`,
  `parse_fragment_with_options`.
- `inner_html`, `outer_html`, `set_inner_html`, `set_outer_html`,
  `HtmlDocumentExt`, `MutationDiagnostics`, `HtmlMutationError`.
- `serialize_node_checked`, `serialize_children_checked`.

## 4. Invariants and contracts

All public operations preserve these invariants:

1. **One parent.** A node has at most one parent; each node appears at most
   once in a child list.
2. **Bidirectional links.** Child parent and sibling `next`/`prev` links
   agree; parent `first_child`/`last_child` point to list ends.
3. **No cycles.** No node can be inserted into itself or a descendant; an
   ancestor cannot become a child of its descendant.
4. **Kind constraints.** Only document, fragment, and element nodes hold
   children. Text, comment, and doctype nodes are leaves. A document or
   fragment cannot be inserted as a child (fragments are expanded instead).
5. **Document structure.** A document has at most one document element;
   doctypes are only children of the document; text cannot be inserted
   directly under the document. Invalid insertions return errors.
6. **Ownership.** Every handle is checked against the document owner id and
   bounds before access. Foreign handles are rejected, never redirected.
7. **Atomic errors.** Any failed mutation leaves parent and sibling links
   unchanged. Fatal fragment parses and failed `innerHTML`/`outerHTML`
   setters leave the target document unchanged.
8. **Template contents.** An HTML `<template>` element's contents fragment is
   detached (`parent == None`) and referenced by at most one template
   element. It can contain nodes like any other fragment. `innerHTML` on a
   template reads and writes its contents fragment.
9. **Events.** Dispatch does not change the tree. Listener callbacks receive
   only `&mut Event`; dispatch state is reset after completion.

`DomError` variants: `UnknownNode`, `ForeignNode`, `NotAContainer`,
`NotAnElement`, `NotATextNode`, `NotADocumentType`, `NotADocumentFragment`,
`InvalidChildKind`, `HierarchyViolation`, `DoctypeOutsideDocument`,
`DuplicateDocumentElement`, `ReferenceNotChild`, `NotAChild`,
`NoModificationAllowed`, `InvalidCharacter`, `NotCloneable`,
`TemplateContentsAlreadySet`, `NotATemplateElement`,
`TemplateFragmentAttached`, `EventDispatchInProgress`, `TooManyListeners`,
`TooManyNodes`, and `CorruptTree`. `exception_name()` maps these to standard
DOMException names (`HierarchyRequestError`, `WrongDocumentError`,
`NotFoundError`, `TypeError`, `InvalidStateError`, `QuotaExceededError`, and
so on) for later JavaScript bindings.

## 4.1 Event dispatch contract

- `Event::new(event_type, EventInit { bubbles, cancelable, composed })`
  creates an event. Getters expose type, flags, `target`, `current_target`,
  phase, and default-prevented state. `event_phase_value()` returns
  `0` (none), `1` (capturing), `2` (at target), or `3` (bubbling).
- `add_event_listener` attaches a `FnMut(&mut Event) + 'static` callback to a
  node and event type with `AddEventListenerOptions { capture, once, passive }`
  and returns an `EventListenerId`. `remove_event_listener` checks the target
  and removes by id and event type; absent listeners are ignored.
- `dispatch_event(target, &mut Event) -> Result<bool, DomError>` builds the
  ancestor path before invoking listeners. Order:
  1. capture listeners from root down to the target's parent;
  2. target capture listeners, then target non-capture listeners;
  3. bubble listeners from target's parent up to root when `bubbles` is true.
- Capture listeners still run for non-bubbling events. `stop_propagation`
  stops later path nodes while allowing other listeners at the current node;
  `stop_immediate_propagation` also stops remaining current-node listeners.
- `prevent_default` cancels only cancelable events and is suppressed while a
  passive listener runs. Dispatch returns `Ok(!default_prevented())`.
- `once` listeners are removed after invocation. A completed event may be
  dispatched again; an event already being dispatched returns
  `EventDispatchInProgress`. Foreign/unknown targets return the corresponding
  `DomError`.
- Limits: no JavaScript callback semantics, no event loop/timers, no
  predefined UI event classes, no default actions, no inline handler
  attributes, no shadow-DOM/composed retargeting. `composed` is stored but
  has no retargeting effect.

## 5. Standards references

- WHATWG DOM Living Standard: node tree concepts, mutation algorithms
  (pre-insert, insert, remove, replace), `DocumentFragment`, attributes,
  `DOMTokenList`, `textContent`, cloning, events and dispatch.
- WHATWG HTML Living Standard: element namespaces, template contents
  fragment model, quirks mode, fragment parsing, `innerHTML`/`outerHTML`,
  serialization.
- Phase 2 implements the documented Rust API surface; it is not a full
  Web IDL/JavaScript conformance claim.

## 6. Error handling

- Mutations and creation return `Result<_, DomError>`. No mutation partially
  applies on failure.
- Read accessors return `None` for missing or foreign handles; checked
  mutation/HTML APIs return `ForeignNode` or `UnknownNode`.
- HTML fragment setters return recoverable diagnostics in
  `MutationDiagnostics`; fatal parse errors return
  `HtmlMutationError::ParseFailure` with diagnostics and leave the DOM
  unchanged.
- Parser-driven creation failures map to fatal parse diagnostics.
- No `unsafe` code. No `unwrap` on untrusted handles in public operations.

## 7. Security considerations

- Structural invariants prevent malformed page content from creating corrupt
  graphs or cycles that traversal would follow indefinitely.
- The arena contains no executable data and performs no I/O.
- IDs are packed integers, not pointers. Owner tags reject cross-document
  handles in every checked operation; stale detached handles still refer to
  their own detached node by design (no slot reuse).
- Fragment and `innerHTML` parsing use a temporary document and check all
  handles; no nodes from another document are inserted directly.
- Serialization and `innerHTML` are not sanitizers. Callers must not treat
  serialized output as safe HTML.
- Phase 6 script bindings must still wrap validated handles and enforce
  script-boundary argument conversion; raw engine handles are not script
  objects.

## 8. Dependencies

- Rust standard library only (zero third-party crates).
- `vanta-dom` depends on no other workspace crate. `vanta-html` depends on
  `vanta-core` and `vanta-dom`.
- Future consumers (`vanta-style`, `vanta-layout`, `vanta-js`,
  `vanta-browser`) use `vanta-dom` public APIs only.

## 9. Test strategy

- `crates/vanta-dom` unit tests: `NodeId`/`Option<NodeId>` layout and basic
  arena tests.
- `tests/dom.rs`: Phase 1 tree operations, atomic hierarchy/cycle errors,
  template contents, deep-chain drop.
- `tests/dom_interfaces.rs`: interface views and node names, document
  metadata/title, full traversal order, attributes and `ClassList`, `replace`
  reference/cycle/error-order cases, `DocumentFragment` insertion and
  replacement, `textContent`, shallow/deep cloning and template cloning,
  cross-document handle rejection across all operations, `Document::clone`
  remapping, and exception-name mapping.
- `tests/events.rs`: order of capture/target/bubble phases, target recording,
  non-bubbling capture, `stop_propagation`/`stop_immediate_propagation`,
  cancelable/non-cancelable/passive cancellation, `once` and removal,
  sequential dispatch, foreign-target validation.
- `tests/fragments.rs`: tokenizer state selection by context, table/select/
  template/html/foreign/integration-point contexts, `FragmentContext` from an
  element (attributes, quirks, form ancestor, errors), `innerHTML`/
  `outerHTML` getters and setters with recoverable diagnostics and template
  contents, `outerHTML` invalid positions, fatal node-limit atomicity, and
  cross-document handle rejection in fragment/HTML/serializer APIs.
- `tests/serializer.rs` and existing parser tests cover serialization and
  tree construction. Invariant checks run over constructed trees and fragment
  results.
- External WPT tree-construction probe reports full-document and fragment
  counts separately; see `docs/KNOWN_GAPS.md`.

## 10. Phase status and known limits

- **Phase 1 (implemented):** arena document and parser/serializer-facing
  subset, covered by `crates/vanta-dom` tests and `tests/dom.rs`.
- **Phase 2 (implemented for documented scope):** Rust-level DOM interfaces,
  traversal, checked mutations, attributes/class list, tagged `NodeId`
  rejection, events foundation, HTML fragment parsing and `innerHTML`/
  `outerHTML`.
- Known limits:
  - no Web IDL/JavaScript bindings; views are Rust borrow-based handles;
  - no live `NodeList`/`HTMLCollection` caching, selectors, shadow DOM,
    mutation observers, ranges, custom elements, or window adoption;
  - no predefined UI event classes, default actions, inline handlers,
    shadow-DOM retargeting, event loop, or timers;
  - no sanitizer; serializer emits HTML text and does not guarantee safe
    embedding;
  - removed nodes keep slots; no generational reuse/reclamation yet;
  - fragment parsing is synchronous `&str` input with no encoding sniffing or
    script execution;
  - legacy `serialize_node` returns an empty string for an unknown handle;
    use checked variants when errors must be reported;
  - `Document::title` follows HTML title-style behavior in a simplified form
    (see implementation and tests), not a full browser document UI.
- Measured results: 118 workspace tests pass; WPT probe 1973 total, 1963
  passed, 10 failed, 0 skipped fragment; fragment subset 206/206; benchmark
  numbers in `docs/PERFORMANCE.md`.

## 11. Failure modes

| Failure | Detection | Handling |
| --- | --- | --- |
| Cycle or self-insertion | Pre-validation; negative tests | Reject before changing links |
| Out-of-range or stale `NodeId` | Bounds check | Error or `None`; removed nodes stay detached, slots not reused |
| Handle from another document | Owner-id comparison | `ForeignNode`/`None` across all checked APIs; tested |
| Corrupted sibling links | Invariant checker in tests | Fix mutation code; assertions in debug/tests |
| Node-limit exceeded | `DomError` mapped to fatal parse diagnostic | Stop parse, return partial document with error; fragment setter leaves DOM unchanged |
| Partial mutation on error | Atomicity tests and staged validation | Pre-validate all conditions; no link changes before success |
| Text node fragmentation | Parser coalescing tests | Append character runs to trailing text node |
| Template contents lost/attached | Template/serializer tests | Dedicated detached fragment; serializer emits contents at template position |
| Fragment insertion violates document rules | Fragment validation; tests | Validate all children first; error leaves tree and fragment intact |
| Events wrong order or cancellation | Event order/cancellation tests | Fixed path, phase loops, passive/cancelable checks |
