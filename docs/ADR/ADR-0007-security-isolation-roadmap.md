# ADR-0007: Security Isolation Roadmap

- **Status:** Accepted (Phase 1 parser safeguards); **Proposed** (process-per-site isolation and sandboxing — design direction, not yet implemented)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

A browser parses and executes attacker-controlled content from the network.
VANTA's security objective is a secure browsing architecture. Phase 1 has no
network stack, renderer, or JavaScript engine; its only untrusted-input path
is HTML parsing (and serialization of the resulting tree). Later phases add
TLS networking, JavaScript execution, rendering, storage, permissions, and
multi-tab browsing, where a single-engine-process design would put all sites
and credentials at risk of memory-safety or logic flaws.

The owner requires: no `unsafe` Rust without documented review, never disable
TLS verification, never sacrifice security for benchmark performance, and
never claim features that are not implemented. This ADR separates what is
decided and enforced now from what is a proposed architecture for later.

## Constraints

- No embedded browser engine or engine-provided sandbox may be used as the
  foundation.
- Phase 1 must remain `unsafe`-free and dependency-free.
- Later phases must use Rust plus allowed general-purpose libraries (wgpu,
  winit, SQLite, Rust HTTP/TLS crates); GPU processes and platform sandbox
  primitives must integrate with OS facilities, not a browser runtime.
- Security mechanisms must be testable and documented; proposed designs are
  not to be described as shipped.
- Performance measurements must not be obtained by weakening security
  controls.

## Options Considered

### Option A: Single process for browser UI, network, storage, and rendering

- **Pros:** Simplest architecture; lowest IPC overhead; fastest initial
  implementation; easiest shared memory and GPU access.
- **Cons:** A memory-corruption or logic bug in the parser, layout, renderer,
  image decoder, or JavaScript engine compromises all tabs, cookies, and the
  browser process. One hostile page can exhaust memory or CPU for the whole
  browser. Not acceptable as the long-term secure architecture.

### Option B: Threads-only isolation inside one process

Run site content on separate threads with message passing and restricted
APIs.

- **Pros:** Lower overhead than processes; shared address space simplifies
  some data passing; helps with responsiveness and CPU scheduling.
- **Cons:** Threads do not isolate memory faults, unsafe code in third-party
  graphics/decoding libraries, or address-space limits. A single corrupt
  pointer can read other sites' data. Resource limits are harder to enforce
  per site. Useful as a concurrency model, but not a sufficient security
  boundary for untrusted content.

### Option C: Capability-separated components with process-per-site content isolation

Keep privileged components (browser UI, network, storage, permissions) in
separate processes from content renderers. Give each site instance its own
process and OS sandbox. Use brokered IPC for network, storage, and platform
capabilities. Use this as the target architecture while shipping safe Phase 1
parser safeguards now.

- **Pros:** Strong fault and privilege isolation; per-site resource limits;
  aligns with modern browser security practice; limits the impact of a
  renderer compromise and blocks direct cross-site data access; makes
  permission checks explicit at IPC boundaries.
- **Cons:** More complex architecture, IPC design, startup cost, and
  cross-process coordination; process-per-site can use more memory, so
  process sharing policy and lifecycle need care; platform sandboxing has
  per-OS complexity.

## Decision

### Accepted now (Phase 1 parser safeguards — implemented scope)

The Phase 1 HTML pipeline and DOM crate must satisfy these safeguards:

1. **Memory safety:** no `unsafe` Rust anywhere in Phase 1 crates. Safe Rust
   only; no raw pointers, no unchecked indexing on input-derived offsets.
2. **Validated input boundary:** the public parser accepts `&str`, so input is
   valid UTF-8. Byte decoding and charset detection belong to a later
   networking layer and must validate before entering the parser.
3. **No panics on untrusted input:** malformed HTML must recover or return a
   typed error, never panic, abort, or hang.
4. **Bounded resources:** `ParseOptions.max_nodes` caps DOM node creation;
   `ParseOptions.max_errors` caps retained diagnostics and reports
   `dropped_errors`. Reaching the node cap stops parsing cleanly with a fatal
   error rather than returning a seemingly complete document.
5. **No ambient authority:** `vanta-html` and `vanta-dom` perform no network,
   file-system, environment, process, or clock access. The parser cannot
   fetch external entities, load resources, or execute scripts. DOCTYPE
   parsing does not resolve external DTDs or entities.
6. **No hidden execution:** scripts are tokenized and placed in the tree as
   text; no JavaScript is executed in Phase 1. `noscript` parsing follows an
   explicit scripting-enabled option, not host state.
7. **Diagnostics are observable:** no silent swallowing of parse errors; the
   error cap reports dropped errors.
8. **Future TLS rule recorded now:** any later networking code must verify
   TLS certificates; verification must never be disabled for development,
   tests, or benchmarks. Tests may use a test-only trust anchor, never
   "disable verification".
9. **Dependencies:** Phase 1 uses zero third-party crates (ADR-0005); later
   dependencies require security review, including their `unsafe` and native
   code.

### Proposed for later phases (not implemented in Phase 1)

The following is the target security architecture. It is **Proposed** and
must not be described as present in VANTA until implemented, tested, and
recorded in a superseding ADR:

1. **Process separation:** browser/UI process, network service, storage
   service, and content renderer processes. The browser process never parses
   untrusted HTML or runs JavaScript.
2. **Process-per-site isolation:** content for different sites runs in
   different renderer processes, with a defined site key (scheme plus
   registrable domain, treating `http`/`https` as related where appropriate).
   Cross-site frames use separate processes consistent with the same policy.
3. **OS sandboxing:** each renderer runs with the smallest OS sandbox
   available on its platform (for example, seccomp-bpf on Linux, AppContainer
   or equivalent on Windows, seatbelt-style profiles on macOS). Network and
   file-system access is denied by default and granted only through brokered
   channels.
4. **Brokered capabilities:** network, storage, clipboard, file pickers,
   downloads, permissions, and GPU access are requested over typed IPC. The
   privileged side validates every request: scheme allow-lists where
   applicable, origin checks, size and rate limits, path containment, and
   explicit user permission for sensitive capabilities.
5. **IPC validation:** messages are length-prefixed and schema-validated
   before use; shared memory handles are capability-checked; no untrusted
   pointer or handle is trusted across the boundary.
6. **Resource governance:** per-renderer memory and CPU limits, OOM handling
   that terminates only the offending renderer, and graceful tab recovery.
7. **GPU and media isolation:** GPU work runs in a separate GPU process or
   restricted context where feasible; image/media decoding of untrusted data
   is isolated and fuzzed.
8. **Origin and site boundaries:** storage and cookies are partitioned by
   origin/top-level site; CSP, secure cookie rules, permissions, and
   same-origin policy are enforced in the appropriate process with tests.
9. **Sandbox and isolation tests:** tests that attempt cross-site data
   access, sandbox escape via forbidden syscalls, IPC malformed-message
   handling, and resource exhaustion.

### Alternatives rejected for the target state

Single-process (Option A) and threads-only (Option B) designs are rejected
as the long-term security boundary for untrusted web content. Option B may
still be used inside a renderer for concurrency (for example, a dedicated
GPU or IO thread), but never as the cross-site security boundary.

## Consequences

### Positive

- Phase 1 ships concrete, testable safeguards with zero unsafe code and
  bounded resources.
- Later phases have a clear security direction and can allocate interfaces
  (for example, network broker boundaries) consistently.
- The distinction between accepted safeguards and proposed isolation prevents
  false security claims.

### Negative

- Process-per-site and OS sandboxing add substantial implementation cost,
  IPC complexity, and startup/memory overhead that must be measured and
  budgeted.
- Cross-platform sandboxing requires platform-specific code and careful
  unsafe review for FFI/system bindings.
- Strict capability brokering can slow feature development and exposes
  missing permission checks earlier.

### Follow-up

- Write a dedicated ADR superseding the Proposed status when the process
  model and IPC protocol are implemented.
- Complete the threat model in `docs/SECURITY.md` per phase, including
  spoofing, tampering, information disclosure, denial of service, and
  elevation of privilege.
- Add isolation, IPC-fuzz, and sandbox-escape test suites in Phases 7-9.
- Ensure every network/TLS review confirms certificate verification remains
  enabled and testable.

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Parser panic or hang on hostile HTML | Panic/loop tests, fuzzing | Total EOF handling, no unchecked input indexing, bounded loops |
| Node or error flooding exhausts memory | Limit tests | `max_nodes` fatal stop; `max_errors` cap with dropped count |
| External entity or resource fetch from HTML | Code review; no network/file APIs in parser | Parser performs no I/O and resolves no external entities |
| Script executes unexpectedly during parsing | Code review; tests | Phase 1 has no JS execution path; scripts stay text nodes |
| TLS verification disabled in later networking code | Security review and tests | Non-negotiable verification; test trust anchors only |
| Proposed isolation mistaken for shipped behavior | Documentation review | ADR status and docs explicitly label process isolation as Proposed |
| Cross-site data leak in future renderer | Isolation tests; threat-model review | Separate site processes, brokered IPC with origin checks |
| Unsafe FFI for sandboxing unreviewed | Dependency/unsafe review | Document necessity, safety invariants, and tests before merge |

## References

- Owner brief: "Secure browsing architecture", forbidden engines, "Never
  disable TLS verification", "Never use unsafe Rust without documenting and
  reviewing its necessity", "Never sacrifice security for benchmark
  performance", Phase 9 security and compatibility.
- ADR-0004 (diagnostics and limits), ADR-0005 (dependency policy).
- `docs/SECURITY.md`, `docs/specs/10-security.md`.
