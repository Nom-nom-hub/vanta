# ADR-0003: Custom DOM Representation

- **Status:** Accepted (Phase 1); amended by ADR-0010 (Phase 2 document-tagged `NodeId`)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 1 must create elements, attributes, text nodes, comments, doctypes, and
a document tree. Phase 2 will build the public DOM interfaces, traversal,
mutation, and events on the same representation. The owner's primary
objectives include extremely low memory consumption, fast HTML parsing and
DOM construction, and safe Rust. An Rc-based tree is the common Rust choice,
but every node pays for reference counts, and parent/child cycles need weak
references and interior mutability.

## Constraints

- No existing DOM or browser engine implementation may be used.
- No `unsafe` Rust without a documented review; Phase 1 uses none.
- Tree operations needed by the HTML tree builder include append, insert
  before a reference node, remove/detach, reparent, shallow clone, and
  attribute and text updates.
- Nodes must support parent, sibling, and child navigation in constant time.
- Deep or malformed documents must not cause uncontrolled memory growth or
  stack-overflow through recursive destruction.
- Phase 2 must be able to expose DOM interfaces without replacing the storage
  model.

## Options Considered

### Option A: Pointer tree with `Rc<RefCell<Node>>` (and `Weak` parents)

Each node is individually heap-allocated and shared.

- **Pros:** Familiar shape; easy to hand a node to multiple owners; matches
  textbook DOM implementations.
- **Cons:** High per-node allocation and pointer overhead; reference-count
  traffic on every access; parent cycles require `Weak`; runtime borrow
  checks can panic; mutable sharing conflicts with Rust ownership; poor
  locality and slow destruction of long trees.

### Option B: Arena with `usize` indices and linked node records

Store nodes in a `Vec<Node>` owned by `Document` and link them with
`Option<usize>` indices.

- **Pros:** Simple, safe, cache-friendly, no per-node allocation, no
  reference counting.
- **Cons:** `usize` links use 8 bytes each on 64-bit targets; six links plus
  the parent link consume substantial space per node. The memory objective
  makes this waste worth removing.

### Option C: Arena with compact `NodeId` indices (`NonZeroU32`)

Store all nodes in one `Vec<Node>` owned by `Document`. Use
`NodeId(NonZeroU32)` and `Option<NodeId>` links.

- **Pros:** `Option<NodeId>` is 4 bytes because of the non-zero niche; six
  links use half the space of `usize` links. No reference counting, no
  per-node allocation, good locality. The single owner (`Document`) makes
  aliasing and mutation rules simple and safe.
- **Cons:** Node identity is document-local; a `NodeId` is not meaningful in
  another document. APIs must take the owning `Document` explicitly. Nodes
  cannot easily carry borrowed references to each other; operations that need
  several views must be written as narrow `Document` methods to satisfy the
  borrow checker.

### Option D: Generational arena with tombstones and reuse

Add a generation counter to each slot and reuse freed slots.

- **Pros:** Detects stale handles after removal; bounds arena growth for
  long-lived mutable documents.
- **Cons:** Larger handles or separate generation storage; generation
  bookkeeping on every access; Phase 1 and Phase 2 builder operations do not
  need slot reuse. It adds complexity before a measured need exists.

## Decision

Use **Option C**, with a documented path to revisit generations if needed.

- `Document` owns `Vec<Node>` and the document metadata (for example, quirks
  mode). All nodes, including the document root itself, the template
  contents fragment, and detached nodes, live in that arena.
- `NodeId` was a compact non-zero 32-bit index in Phase 1. ADR-0010 amends
  it to a `NonZeroU64` packing a process-unique document owner id and a
  one-based arena index, so handles from another document are detected and
  rejected. `NodeId` and `Option<NodeId>` are 8 bytes. Public APIs still take
  the owning `Document`.
- Each `Node` stores index links for `parent`, `first_child`, `last_child`,
  `previous_sibling`, and `next_sibling`. The links implement constant-time
  append, insert-before, remove, and navigation.
- `NodeData` distinguishes document, document fragment, DOCTYPE, element,
  text, comment, and processing-instruction nodes. Element data stores
  namespace, local name, attributes, and optional template contents.
- Element attributes are stored in a `Vec<Attribute>` preserving source order
  (with duplicate names removed by the tokenizer). Each attribute stores a
  local name, optional prefix, optional namespace (`XLink`, `Xml`, or `XmlNs`),
  and value, so foreign attributes survive parsing and serialization.
- A `<template>` element's contents live in a separate document-fragment node,
  referenced from the element's `template_contents` field. The fragment's
  children are the template contents, not ordinary children of the template
  element.
- Tree mutation goes through checked `Document` methods that return a
  `Result` or `Option` on invalid operations (unknown node, reference not a
  child of the parent, or a cycle). Parsing must not create a cycle.
- The representation uses no `Rc`, no `RefCell`, no raw pointers, and no
  `unsafe` code.
- The document keeps slots stable for the lifetime of the document and does
  not reuse removed slots. Generational handles and node reclamation are
  follow-up work, adopted only with benchmark evidence.
- `Document::clone` assigns a new owner id and remaps links; cross-document
  copy uses `import_node` with fresh handles in the destination document.

## Consequences

### Positive

- Small nodes and good cache locality support the low-memory and fast-parse
  objectives.
- Ownership is explicit: `Document` uniquely owns the tree, so Rust enforces
  safe access.
- Destruction of a deep document is a flat `Vec` drop, not recursive
  reference-count teardown.
- Tree builder operations such as reparenting during formatting recovery are
  direct index updates.

### Negative

- A `NodeId` is meaningful only with its owning `Document`. Handles from
  another document are rejected through the owner tag (`ForeignNode` or
  `None`). The tag doubles handle and link size from 4 to 8 bytes, an
  accepted correctness trade recorded in ADR-0010 and the benchmark notes.
- Long-lived documents that remove many nodes keep their slots until the
  document is dropped.
- Holding a borrowed node while mutating the same `Document` is rejected by
  the borrow checker, so APIs must be designed around short-lived borrows.

### Follow-up

- Phase 2 implements the public DOM interfaces (`Document`, `Element`,
  `Text`, events, and traversal) on top of the arena through vanta-dom APIs,
  without exposing raw arena storage (ADR-0011, ADR-0013).
- Document owner tags are implemented (ADR-0010). Evaluate generational IDs
  and slot reclamation only if long-lived mutation workloads need them and
  benchmark evidence supports the cost.
- Revisit node-size layout with size assertions and benchmarks; measure
  before changing the representation.

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Invalid or unknown `NodeId` used with a document | Checked accessors return `None`/`Err`; unit tests | Never index unchecked; tree operations validate parent/reference relationships |
| Cycle introduced by a move or insert | Unit tests for ancestor insertion | Reject insertion of an ancestor of the target parent |
| `NodeId` from another document used with a document | Owner-id comparison in checked accessors and mutations | Reject with `DomError::ForeignNode`/`None` before any arena access; legacy `serialize_node` returns empty for unknown handles |
| Arena index exceeds 32-bit range | Node-cap tests and `ParseOptions.max_nodes` | Return a typed error; enforce configurable node cap; treat overflow as fatal parse error |
| Deep tree causes stack overflow during traversal/serialization/drop | Deep-nesting tests | Flat arena drop; iterative traversal and serialization in consumers |
| Borrow conflicts force poor APIs | Compiler errors during implementation | Keep `Document` mutation methods small and scoped; expose read-only node views |

## References

- Owner brief: primary objectives 1, 3, 4, 9; custom DOM requirement;
  no-unsafe rule; Phase 1 DOM tree deliverables.
- ADR-0010 (document-tagged `NodeId`), ADR-0011 (DOM interfaces and
  mutations), ADR-0013 (events).
- `docs/ARCHITECTURE.md`, `docs/specs/02-dom.md`, `docs/specs/01-html.md`.
