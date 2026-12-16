# ADR-0010: Document-Tagged `NodeId` Handles

- **Status:** Accepted (Phase 2); amends ADR-0003
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 1 used a 32-bit arena index as `NodeId` and documented that an
in-range handle from another document was a caller-contract violation. Phase 2
adds checked DOM, mutation, serialization, and HTML fragment APIs that receive
handles from callers. A handle from document A must be rejected when used with
document B, never redirected to a node with the same arena index.

## Options Considered

1. **Keep a 32-bit local index.** Smallest handles, but in-range foreign
   handles silently address the wrong node. Rejected: Phase 2 requires
   detection.
2. **Generational arena with slot reuse.** Detects stale handles after
   removal, but adds generation bookkeeping and still needs a document owner or
   globally unique ids to reject foreign handles. Deferred until reclamation
   is needed.
3. **Packed 64-bit handle with owner id and one-based index.** Self-describing
   handles detect foreign documents in O(1) with no side table. Chosen.

## Decision

- `NodeId` wraps `NonZeroU64`. The high 32 bits hold the document owner id;
  the low 32 bits hold a one-based arena index. `NodeId` and
  `Option<NodeId>` are both 8 bytes.
- Each `Document` receives a process-unique `u32` owner id from an atomic
  counter (starting at 1). The document root uses arena index 0, stored as
  one-based index 1.
- All checked document operations validate ownership before indexing. A
  same-document missing slot returns `DomError::UnknownNode`; a handle from
  another document returns `DomError::ForeignNode` (`WrongDocumentError` for
  future bindings). Read accessors such as `Document::node` return `None` for
  both.
- Removing a node keeps its slot allocated. Handles to detached nodes remain
  valid within the same document; slots are not reused.
- `Document::clone` allocates a fresh owner id and remaps every internal link
  and template-contents handle. Listeners are not cloned. Old handles are
  rejected as foreign by the clone.
- `Document::import_node` checks the source handle against the source document
  and creates fresh handles owned by the destination document.
- The per-document node limit is bounded by the 32-bit index portion; the
  existing `max_nodes` cap and `TooManyNodes` error remain in force.

## Consequences

- **Positive:** Foreign handles are rejected consistently in DOM read/write,
  event listener, serializer, fragment context, and HTML mutation APIs. No
  caller can silently address a same-index node in another document.
- **Negative:** `NodeId` grew from 4 to 8 bytes, and each optional tree link
  from 4 to 8 bytes. This is a deliberate memory trade for correctness.
  Removal still does not reclaim slots; generational reuse remains future work.
- **Compatibility:** Internal code that constructs handles must supply an
  owner id; `NodeId::new`/`index` are crate-private. Public raw accessors
  `raw`, `document_id`, and `index_part` are diagnostic only.
- **Measurement:** The Phase 1 benchmark was rerun on the Phase 2 worktree;
  results are recorded in `docs/PERFORMANCE.md`. No speedup is claimed.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Foreign handle used in any API | Owner-id comparison before arena access | `ForeignNode`/`None`; no mutation |
| Missing node in the owning document | Index bounds check | `UnknownNode` or `None` |
| Clone mixes old and new handles | Clone remaps all links; tests use old handle against clone | Old handle rejected as foreign |
| Owner-id counter exhaustion | Atomic counter allocation | Treated as a hard process limit; not reachable in normal engine use |
| Link size cost | Layout assertions and rerun benchmark | Recorded as an accepted tradeoff in ADR and performance docs |

## References

- ADR-0003 (DOM arena representation), ADR-0004 (error diagnostics).
- WHATWG DOM Living Standard: nodes have an associated node document.
- `docs/specs/02-dom.md`, `docs/KNOWN_GAPS.md`.
