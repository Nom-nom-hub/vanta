# ADR-0001: Workspace and Crate Boundaries

- **Status:** Accepted (Phase 1)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

VANTA is a multi-phase browser engine. It will eventually own HTML, DOM, CSS,
style, layout, rendering, JavaScript, networking, storage, and browser shell
code. Phase 1 implements only the HTML parsing pipeline and the DOM storage it
needs. The repository must stay easy to build, review, and extend without
creating empty crates that suggest unwritten functionality.

The owner brief requires modular Rust code, clear ownership, and strict
interfaces. Modules must not bypass their documented interfaces.

## Constraints

- No browser engine or rendering runtime is allowed as a dependency.
- Later phases will add many crates; the workspace must accommodate them.
- Empty placeholder crates are forbidden; a crate exists only when it has
  real code and tests.
- Dependencies between crates must point in one direction and must use only
  public crate APIs.
- The build must remain green after every change.

## Options Considered

### Option A: One crate for the whole engine

All modules live in a single `vanta` crate.

- **Pros:** Simple Cargo setup; no cross-crate visibility rules; fast initial
  refactoring.
- **Cons:** Compile times grow with the whole engine; ownership becomes
  unclear; it is too easy for layout or rendering code to reach into parser
  internals; independent testing and reuse are harder.

### Option B: Create every planned crate up front

Create all crates from the brief (`vanta-css`, `vanta-layout`,
`vanta-renderer`, and so on) as empty libraries.

- **Pros:** Final directory shape is visible immediately.
- **Cons:** Empty crates compile without meaning, hide the true completion
  status, add manifest churn, and invite placeholder APIs. This violates the
  rule against empty modules and honest status reporting.

### Option C: Root workspace plus a facade package; crates appear with real code

The workspace root is the `vanta` facade package. Phase 1 workspace members
are `crates/vanta-core`, `crates/vanta-dom`, and `crates/vanta-html`. Later
crates are added only when their first real implementation and tests land.

- **Pros:** Small, honest Phase 1 tree; `vanta` gives users one stable entry
  point; crate boundaries are enforced by Cargo; future crates slot into the
  same pattern.
- **Cons:** The root package must be updated whenever a new crate is added;
  the crate graph needs active review to prevent cycles.

## Decision

Use **Option C**.

The workspace root is a package named `vanta` that re-exports the public API of
the active engine crates. It is the facade and integration-test home. The
Phase 1 workspace members are:

| Crate | Path | Ownership |
| --- | --- | --- |
| `vanta-core` | `crates/vanta-core` | Shared low-level value types such as source spans and source locations. No DOM, HTML, or policy logic. |
| `vanta-dom` | `crates/vanta-dom` | The document arena, node data, attributes, namespaces, tree links, quirks mode, and tree mutation operations. |
| `vanta-html` | `crates/vanta-html` | HTML input preprocessing, tokenizer, character references, tree construction, parse diagnostics, and HTML serialization. |

The required dependency direction is:

```text
vanta (facade)
  -> vanta-html -> vanta-dom -> vanta-core
```

Rules for all phases:

1. An arrow means "may depend on". Dependencies must form a directed acyclic
   graph. Cycles are forbidden.
2. A crate may use another crate only through that crate's public API.
   Reaching into private modules or adding cross-crate `pub(crate)` tricks is
   forbidden.
3. A lower layer never depends on a higher layer. For example, `vanta-dom`
   never depends on `vanta-html`.
4. Future crates (`vanta-css`, `vanta-style`, `vanta-layout`,
   `vanta-renderer`, `vanta-js`, `vanta-network`, `vanta-storage`,
   `vanta-browser`, `vanta-app`, `vanta-testing`) are added only when they
   contain real, tested code. Their planned boundaries are defined in
   `docs/ARCHITECTURE.md` and the subsystem specifications.
5. The facade crate `vanta` re-exports public items; it does not implement
   engine behavior of its own.
6. The top-level `tests/` directory holds cross-crate integration tests
   against the facade. Benchmarks live in `benches/` and use public APIs.

## Consequences

### Positive

- Phase 1 contains only crates that do real work and have tests.
- Ownership is explicit and enforced by Cargo's dependency graph.
- Replacing or testing one layer is possible without compiling the whole
  browser shell.
- Future crates have a clear pattern to follow.

### Negative

- Adding a subsystem requires manifest and facade updates.
- API boundaries slow down quick cross-layer experiments, which is desired
  for maintainability but costs some initial convenience.

### Follow-up

- Add a CI check later that rejects dependency cycles and unauthorized edges
  (for example, via `cargo metadata`).
- Revisit crate splitting if a crate develops unrelated responsibilities or
  compile times become a problem.

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Dependency cycle between crates | Cargo rejects the build; dependency graph review | Keep shared types in lower crates; never depend upward |
| Facade becomes a second implementation | Code review of root `src/lib.rs` | Facade contains re-exports only |
| Placeholder crate added before code exists | Pull-request review against AGENTS.md | Require implementation and tests in the same change |
| A layer bypasses a public contract | Review of imports and `pub` API | Only documented public items; no cross-crate private access |

## References

- Owner brief: modular Rust architecture, planned `crates/` layout, rule
  "Do not create empty modules merely to fill this structure".
- Owner brief: "Never allow modules to bypass their documented interfaces."
- `docs/ARCHITECTURE.md`, `AGENTS.md`.
