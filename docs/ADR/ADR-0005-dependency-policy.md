# ADR-0005: Dependency Policy

- **Status:** Accepted (Phase 1 policy)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

VANTA must implement its own browser-engine subsystems while allowing
general-purpose libraries for graphics, windowing, persistence, networking,
and similar infrastructure. Dependencies affect binary size, startup time,
memory, compile time, attack surface, license obligations, and maintenance.
The owner requires that no dependency is introduced without an explanation,
that no existing engine or embedded browser runtime is used, and that
security is never traded for benchmark results.

## Constraints

- Forbidden foundations: Chromium, Chromium Embedded Framework, WebKit, Blink,
  Gecko, Servo, Electron, Tauri, or any other existing browser/rendering
  engine or embedded browser runtime.
- Core browser-engine subsystems (HTML, DOM, CSS, style, layout, rendering
  pipeline, JavaScript interpreter, browser APIs, storage management) are
  built in-house.
- Allowed categories: general-purpose libraries, explicitly including wgpu,
  winit, SQLite bindings, and Rust HTTP/TLS crates, when they do not replace
  a core subsystem.
- Never disable TLS verification.
- No `unsafe` Rust without documented review, including unsafe introduced by
  dependencies that VANTA directly wraps or enables.
- No dependency without a stated purpose and tradeoff analysis.

## Options Considered

### Option A: No dependencies in any phase (std only forever)

- **Pros:** Smallest supply chain, fastest builds, no license interactions.
- **Cons:** Re-implementing GPU APIs, window-system integration, SQLite, and
  TLS would be enormous and error-prone. The brief explicitly allows
  general-purpose libraries for these areas. Rejected as a permanent rule.

### Option B: Broad, permissive use of convenient libraries

Adopt crates whenever they save time, including parser generators, DOM
helpers, or browser-like toolkits.

- **Pros:** Fast initial development.
- **Cons:** Violates the ownership rules, risks importing an engine-like
  foundation, bloats binaries and memory, expands the attack surface, and
  makes the "independent engine" claim false. Rejected.

### Option C: Minimal, individually justified, reviewed dependencies

Default to the Rust standard library. Add a dependency only when a
general-purpose library is the right tool, after documenting its purpose and
alternatives. Start Phase 1 with zero external crates.

- **Pros:** Strong independence claim, tiny Phase 1 supply chain, deliberate
  review, easy security tracking.
- **Cons:** More implementation work for engine subsystems (intended); each
  future infrastructure dependency needs an approval record and periodic
  review.

## Decision

Use **Option C**.

### Phase 1

- VANTA uses **zero external crates** (Rust `std` only) for `vanta-core`,
  `vanta-dom`, `vanta-html`, the facade, tests, and benchmarks.
- No third-party HTML parser, DOM, tokenizer, serialization, regex, or
  benchmarking crate is used. Error handling and benchmark timing use `std`.
- `Cargo.lock` is committed for reproducible builds of the workspace. (The
  lockfile has no third-party packages in Phase 1.)

### Rules for adding any future dependency

Every proposed dependency must have a written evaluation covering:

1. **Purpose and boundary:** which non-core problem it solves and why it does
   not replace an in-house core subsystem.
2. **Alternatives:** at least one simpler or smaller alternative, including
   writing it in-house when small enough, and reasons for rejection.
3. **Forbidden-use check:** confirmation that it is not an existing browser
   engine, browser runtime, or engine component used as the foundation.
4. **License:** OSI-approved license compatible with MIT distribution and
   attribution requirements.
5. **Maintenance and maturity:** recent releases, responsive maintainers,
   acceptable issue/security history, acceptable MSRV and platform support.
6. **Security:** known advisories, reachable vulnerable code, `unsafe` usage,
   build scripts, proc macros, native code, and network behavior. CVEs are
   triaged by exploitability in VANTA's usage, not by score alone.
7. **Resource impact:** expected binary-size, startup, memory, and compile-time
   cost; feature flags trimmed to the minimum needed (`default-features =
   false` where practical).
8. **Unsafe review:** any `unsafe` in direct dependencies or in code VANTA
   wraps needs a documented review; VANTA-authored `unsafe` additionally
   follows the repository unsafe policy.
9. **Version and pinning:** a specific compatible version and committed
   `Cargo.lock`; no "latest" or open-ended ranges; no silent major upgrades.
10. **Exit plan:** how the dependency could be replaced if abandoned or
    compromised.

Approved general-purpose candidates for later phases, each still requiring
its own evaluation at adoption time, include wgpu (GPU), winit (windowing),
SQLite bindings (persistence), and Rust HTTP/TLS crates (networking). Naming
them here does not add them to the build.

### Upgrade and CVE handling

- Review changelogs and migration notes before upgrading.
- Upgrade one major version at a time and run the full test suite after each
  step.
- Prefer patch/minor security fixes; do not widen version ranges casually.
- Record security triage decisions; a vulnerability that is not reachable in
  VANTA's usage is still tracked with its rationale.
- TLS certificate verification is non-negotiable; no feature flag may disable
  it in production code.

### Forbidden dependencies

- Chromium, CEF, WebKit, Blink, Gecko, Servo, Electron, Tauri, WRY/TAO-based
  embedded browser runtimes, or any crate that embeds or wraps a browser
  engine as the rendering or execution foundation.
- Third-party HTML, DOM, CSS, style, layout, or JavaScript engines used to
  implement VANTA's core subsystems.

## Consequences

### Positive

- Phase 1 has no supply-chain risk from third-party crates and fast builds.
- The independence and zero-engine rules are easy to audit.
- Future dependency decisions have a consistent review bar and documented
  rationale in `docs/DEPENDENCIES.md` and ADRs where architectural.

### Negative

- Some utility code (for example, custom benchmark timing) is maintained in
  the repository.
- Reviewing and upgrading dependencies adds process overhead later.
- Avoidance of proc-macro-heavy crates may cost some convenience.

### Follow-up

- Maintain `docs/DEPENDENCIES.md` as the live register of approved, rejected,
  and deferred dependencies.
- Add an automated license/advisory/duplicate check in CI once CI is set up.
- Re-evaluate benchmark tooling (for example, Criterion or instruction-count
  tools) when deeper measurement is required.

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Unreviewed dependency added | Manifest diff review; lockfile check | Require evaluation record and code-owner approval |
| Engine or engine-wrapper dependency enters the tree | Dependency and license review; architecture audit | Explicit forbidden list; reject in review |
| Vulnerable dependency not reachable but missed | Periodic advisory scan | Triage by exploitability; track decisions; upgrade one major at a time |
| Feature flags pull in oversized or native code | Build-size and dependency-tree review | `default-features = false`; trim features; measure binary impact |
| TLS verification weakened to fix a failure | Security review and tests | Verification cannot be disabled; fix trust configuration instead |

## References

- Owner brief: "Must NOT use", technology stack, engineering rules
  ("Never introduce a dependency without explaining its purpose", "Never
  disable TLS verification", "Never use unsafe Rust without documenting and
  reviewing its necessity").
- ADR-0001 (workspace boundaries), ADR-0007 (security isolation).
- `docs/DEPENDENCIES.md`.
