# Subsystem specification: Security architecture (cross-cutting)

Status: **cross-cutting policy**; Phase 1 implements only the parser-phase
controls listed below. Origin isolation, CSP, permissions, and site isolation
are planned for Phase 9 unless a later phase introduces a scoped subset.

This specification summarizes the security architecture. The full threat
model and security policy live in [SECURITY.md](../SECURITY.md).

## 1. Purpose and ownership

Security is a property of every subsystem, not a single service. The owner
(project owner) sets the security bar; each crate owner is responsible for
validating inputs at its trust boundaries and for meeting the requirements in
this document. Phase 9 owns cross-origin isolation, CSP enforcement,
permissions, sandboxing, and malicious-content testing as an integrated
program.

Security-relevant mechanisms and owners:

| Mechanism | Owner |
| --- | --- |
| Memory-safe parser/DOM limits and diagnostics bounds | `vanta-html`, `vanta-dom` |
| DOM mutation invariants and script binding validation | `vanta-dom`, `vanta-js` |
| TLS verification, URL/header/cookie policy | `vanta-network` |
| Profile isolation, private storage, at-rest boundary | `vanta-storage` |
| Trusted browser UI, origin display, permission prompts | `vanta-browser`, `vanta-app` |
| Trusted rendering boundary and resource limits | `vanta-renderer` |
| Origin isolation, CSP, sandboxing, site isolation | Phase 9 program across crates |
| Dependency policy, unsafe review | Project-wide, enforced in review and AGENTS.md |

## 2. Scope and non-goals

In scope: security requirements, trust-boundary rules, resource-limit policy,
mandatory TLS verification, unsafe-Rust policy, and the Phase 9 isolation
program across all subsystems.

Non-goals: claiming process isolation, sandboxing, CSP enforcement, or
permissions before they are implemented and tested; guaranteeing security of
operating-system, GPU driver, or third-party crates beyond reviewed usage;
providing a compliance certification.

## 3. Assets, adversaries, and trust boundaries

Assets to protect:

- User files, downloads, and local system resources.
- Cookies, session tokens, authentication state, history, bookmarks, and
  private-browsing data.
- Integrity of the browser UI, address bar, TLS indicators, and permission
  prompts.
- Availability of the browser and device (CPU, memory, disk).
- Integrity of the engine and its update/install artifacts (future).

Adversaries considered:

- A malicious or compromised web page (HTML, CSS, JavaScript, images, fonts).
- A network attacker who can observe, delay, drop, or modify traffic.
- A malicious third-party frame/ad or attacker-controlled subresource within a
  page (cross-origin attacker).
- A malicious local file/URL fed to the parser or storage.
- A compromised content process (post-isolation threat model).
- A malicious or compromised dependency in the supply chain.
- A local unprivileged attacker against profile data at rest (limited by OS
  account security; encryption boundary stated honestly).

Trust boundaries:

1. **Network -> browser:** all bytes, headers, URLs, and TLS peer identities
   are untrusted. TLS authenticity is established by mandatory verification.
2. **Page content -> engine:** HTML/CSS/JS/images/fonts are untrusted input to
   parsers and runtimes. They must not cause memory unsafety, panic, hang
   indefinitely, or exhaust memory without bounds.
3. **Origin -> origin:** documents from different origins must not read each
   other's DOM, script objects, cookies, or storage, and must not frame or
   navigate each other outside policy. Logical same-origin checks begin with
   browser APIs; strong isolation is Phase 9 site isolation.
4. **Content -> chrome:** webpage pixels, titles, dialogs, and scripts are
   untrusted and cannot draw trusted browser chrome or fake security UI.
5. **Content process -> OS:** future sandboxed content processes have no direct
   filesystem, network, or device access; they use brokered capabilities.
6. **Stored data -> engine:** SQLite rows can be corrupt or crafted; treat as
   untrusted input on read.
7. **Dependencies -> engine:** third-party crates and native libraries are
   reviewed, pinned, and minimized.

## 4. Security requirements by area

### 4.1 Memory safety and unsafe Rust

- Safe Rust is mandatory for new code. `unsafe` is forbidden unless an ADR
  documents the need, invariants, confinement module, and review.
- Phase 1 contains no `unsafe` code.
- Parsing, serialization, DOM operations, and future style/layout/bindings must
  not panic on untrusted input; use checked indexing and explicit error paths.
- FFI or platform calls required later (window/sandbox integration) are
  isolated and reviewed; prefer safe wrapper crates only after review.

### 4.2 Transport security

- TLS certificate chain and hostname verification are always on for HTTPS.
- There is no command-line flag, environment variable, setting, or API to
  disable verification. Tests enforce this absence.
- Verification failures abort the connection with a distinct error and are
  never downgraded to HTTP automatically.
- Mixed content policy, HSTS, certificate error UX, and trust-store handling
  are specified in Phase 7/9; no insecure bypass is introduced before them.

### 4.3 Origin isolation and site isolation

- Same-origin policy is enforced in the layer that exposes DOM/storage/network
  capabilities to script and frames. The origin is an immutable tuple from
  the document's URL and policy (scheme, host, port; opaque origins as
  applicable).
- Cross-origin reads of DOM, script objects, cookies, and storage are denied by
  default. Framing and navigation policies (`X-Frame-Options`, CSP
  `frame-ancestors`) are enforced in the browser/loading layer when frames
  exist.
- **Phase 9 goal:** site-isolated renderer processes. Cross-site documents run
  in separate OS processes with brokered IPC; compromised content cannot read
  another site's memory. Until that exists, VANTA makes no claim of
  process-level isolation.

### 4.4 Content Security Policy (CSP)

- CSP parsing and enforcement are planned for Phase 9 (or a scoped subset when
  script/network loading exists). Enforcement points: script execution, inline
  handlers/eval, stylesheets/inline styles if covered, resource loading, frame
  ancestors, and form/navigation actions as supported.
- CSP applies centrally in the loading/execution/binding pipeline; a parser or
  engine shortcut must not bypass it.
- Violation reporting, if implemented, is subject to network privacy rules and
  never disables enforcement.
- Unsupported CSP directives are reported as unsupported, not silently treated
  as permissive without a record.

### 4.5 Cookies, storage, and private profiles

- `Secure`, `HttpOnly`, `SameSite`, domain/path rules, expiration, and
  prefix rules follow the supported cookie standard.
- `HttpOnly` cookies are never exposed to script; private-profile cookies,
  cache, and history are isolated and discarded at session end.
- At-rest storage is protected by OS file permissions/account security.
  Encryption at rest is not claimed unless an approved design exists.
- All SQL uses bound parameters; secrets are excluded from logs and
  diagnostics.

### 4.6 Permissions

- Capability APIs (camera, microphone, geolocation, notifications, clipboard,
  etc.) are only added with explicit browser-UI permission prompts bound to an
  origin and a documented decision model.
- Pages cannot grant themselves permissions, fake prompts, or silently reuse a
  grant for a different origin. Persistent deny/allow state is stored per
  origin and profile.
- No such APIs exist in Phase 1; this policy constrains future phases.

### 4.7 Sandboxing and process isolation

- Phase 9 content processes run with least privilege and no ambient authority
  to network, filesystem, or devices; privileged operations go through
  validated broker IPC.
- Platform sandbox mechanisms require platform-specific security review and
  must not rely on undocumented disable switches in production.
- IPC messages are validated as untrusted data: bounded sizes, typed schemas,
  version checks, and no raw pointer sharing across trust domains.
- Renderer/GPU process separation and font/image decoder isolation are
  evaluated with the threat model; no claim is made before implementation.

### 4.8 Untrusted input resource limits

- HTML parser: node creation cap, bounded diagnostics, iterative traversal,
  full static entity table (no external entity expansion), no network/file/
  script side effects.
- Future CSS/JS parser, style, layout: bounded recursion, token/node limits,
  finite numeric geometry, and work limits informed by measurements.
- Network: URL/header/body/decompression limits, redirect limits, timeouts,
  cancellation.
- Renderer: image/font dimension and memory limits before allocation, bounded
  GPU textures/caches.
- Storage: bounded query results and validated schema versions.
- Limit hits are reported; they are never silently treated as success.

### 4.9 Trusted UI and user deception

- Browser chrome, URL/origin display, TLS state, private indicators, error
  pages, and permission prompts are rendered by trusted VANTA UI, never by
  page content.
- Fullscreen, popup, or dialog behavior that could hide trusted UI requires
  explicit design and user-visible controls.
- Download/open actions require explicit user intent; external protocol
  launches and file execution require confirmation/policy.

### 4.10 Dependencies and supply chain

- Dependencies require a stated purpose and an entry in `DEPENDENCIES.md`;
  major choices get an ADR.
- No browser-engine, JS-engine, or renderer-engine dependency is allowed.
- Lockfile commits pin exact versions. New dependencies are reviewed for
  maintenance, license, transitive size, build scripts/proc macros, and
  security history.
- Vulnerabilities are triaged by reachability and exploitability in VANTA's
  usage, not CVSS score alone; fixes are recorded.
- Phase 1 has zero third-party crates, minimizing supply-chain exposure.

### 4.11 Diagnostics, logging, and privacy

- No telemetry or crash upload without explicit user consent and a separate
  privacy design.
- Logs/diagnostics must not include cookies, authorization headers, passwords,
  private-profile URLs by default, or full local file paths exposed to pages.
- Error text shown to users is generated by trusted UI and distinguishes
  browser errors from page content.

## 5. Inputs, outputs, interfaces, and invariants

Inputs: subsystem designs and diffs, dependency manifests and lockfiles,
threat reports, fuzzing/test results, and security review requests.

Outputs: security requirements applied in code, review verdicts with concrete
corrections, regression tests, documented limitations, and diagnostics that do
not leak secrets.

- Every trust boundary has a single validation point owned by the receiving
  crate: HTML tokenizer/input limits, network request pipeline, DOM mutation
  checks, script binding conversions, storage SQL binding, IPC decoding.
- Security decisions are explicit and testable (for example verification
  enabled, policy block reason) rather than implied by absence of checks.
- No subsystem may bypass another's documented interface to gain network,
  storage, filesystem, or DOM access.
- Security-relevant invariants are covered by tests: TLS verification cannot
  be turned off, out-of-range node IDs are rejected (in-range IDs from another
  document require an owner tag that Phase 1 does not have and are a
  documented limitation), parser limits terminate with diagnostics, private
  storage isolation, SQL parameter binding, and chrome/content separation when
  those systems exist.

## 6. Standards references

- WHATWG HTML (origin, sandboxing, CSP hooks, mixed content, navigation).
- WHATWG DOM (same-origin concepts at the binding boundary).
- WHATWG Fetch (CORS and request policies when implemented).
- W3C Content Security Policy Level 3, Permissions Policy, Referrer Policy,
  Secure Contexts, Subresource Integrity as scheduled.
- RFC 6265bis (cookies), RFC 9111 (caching), TLS/PKI standards.
- OWASP-style threat modeling practices for review structure (not as a
  standards conformance claim).

## 7. Error handling and security failures

- Security denials are explicit errors with a reason code (policy blocked,
  TLS failure, cross-origin denial, permission denied). They are never logged
  as success.
- Fail closed at trust boundaries: unknown URL scheme, invalid certificate,
  failed CSP parse policy where fail-closed is required, malformed IPC, or
  unsupported permission state denies the action unless the specification
  explicitly defines a safe ignore.
- Resource-limit exhaustion returns an error/diagnostic and stops unsafe work.
- Internal invariant violations in debug builds trip assertions; in release
  builds they produce explicit errors and diagnostics, not silent corruption.
- Suspected vulnerability handling follows `SECURITY.md`; no secrets in issue
  reports or logs.

## 8. Dependencies on other specs

This policy applies to every subsystem specification:
[HTML](01-html.md), [DOM](02-dom.md), [CSS/style](03-css-style.md),
[layout](04-layout.md), [renderer](05-renderer.md),
[JavaScript](06-javascript.md), [networking](07-networking.md),
[storage](08-storage.md), and [browser shell](09-browser.md).

## 9. Test strategy

- Security unit tests per subsystem: parser limits/panics/fuzzing, DOM invalid
  mutations, TLS verification failure cases and absence of bypass switches,
  URL/header/cookie policy, SQL injection, download path containment, private
  profile isolation.
- Adversarial corpus and fuzzing for parsers, network framing, image/font
  decoders, and IPC (when present).
- Browser-engine integration tests for same-origin checks, CSP enforcement,
  mixed content, and sandbox behavior once those layers exist, using local
  test servers and fixtures only.
- Regression tests accompany every security fix.
- Manual security review is required for new `unsafe`, sandbox/IPC, TLS
  configuration, permission APIs, and dependency changes touching trust
  boundaries.
- Results are reported honestly: partial coverage is labeled partial; no
  "secure" claim is made from a test suite alone.

## 10. Phase status

- **Phase 1:** safe-Rust HTML parser/DOM/serializer with node and diagnostic
  limits, no script execution, no network/file access, no `unsafe`, zero
  third-party dependencies. No origin, CSP, permission, sandbox, or process
  isolation claims.
- **Phases 2-8:** each phase must implement the security requirements for its
  subsystem before claiming the feature works (for example TLS verification in
  Phase 7, parameterized storage in Phase 8, trusted UI separation in Phase 8).
- **Phase 9:** integrated origin isolation, CSP, permission program, sandboxing,
  site-isolated processes, and malicious-content conformance testing.

## 11. Failure modes

| Threat/failure | Detection | Mitigation |
| --- | --- | --- |
| Parser memory/CPU exhaustion | Limits, fuzz tests, benchmarks | Node/error caps, iterative traversal, no panic paths |
| TLS interception/downgrade | TLS verifier tests, error classes | Mandatory verification; no bypass; no silent downgrade |
| Cross-origin data access | Origin/binding tests (future) | Central same-origin checks; Phase 9 process isolation |
| Page spoofs chrome or prompts | UI separation tests (future) | Trusted chrome layer above content; trusted prompt rendering |
| Script escapes sandbox | Sandbox review/tests (future) | Least-privilege process, broker IPC, validated messages |
| Dependency vulnerability | Dependency review/monitoring | Pin, triage by reachability, patch/mitigate, document |
| Secret leakage in logs/storage | Review/tests | Redaction rules; no secret logging; parameterized storage |
| Memory corruption | Safe Rust, `unsafe` policy | Forbid unreviewed unsafe; isolated review for exceptions |
| Limit exceeded silently | Explicit limit diagnostics | Fail the operation and report; never mask as success |

## 12. Phase 9 implementation update (2026-12-16)

Implemented, tested security policy (see
[09-security-and-real-sites.md](09-security-and-real-sites.md), ADR-0037–0040,
and `docs/SECURITY_REVIEW_PHASE9.md` §4 for findings status):

- First-party `vanta-security` crate: CSP parser/source-list enforcement
  (documented subset, nonces, `upgrade-insecure-requests`), same-origin/CORS
  response and preflight checks, mixed-content blocking, secure-context
  helpers. No third-party dependencies.
- Loader/browser enforcement: CSP headers+meta, `crossorigin` CORS with
  credential-mode checks, active mixed-content blocking, `isSecureContext`,
  inline `<style>` CSP filtering, typed page errors + console warnings.
- Cookies/network: SameSite request contexts, vendored PSL, `__Secure-`/
  `__Host-` prefixes, IP Domain rejection, cache privacy for Cookie/Set-Cookie,
  framing/URL/request-encoder hardening.
- Availability: JS step budget and console/array bounds, layout nesting depth
  limit, trailer/1xx/chunk limits.
- Storage: origin-keyed localStorage (SQLite schema v2) + in-memory
  sessionStorage; profile permissions 0700/0600; rusqlite 0.44/libsqlite3-sys
  0.41 advisory fix; MSRV 1.89.
- Verification: `tests/security_phase9.rs` + `crates/vanta-js/tests/phase9_js.rs`,
  short fuzz runs (`docs/FUZZING.md`), `cargo audit` + `cargo deny check`
  passing (`docs/DEPENDENCY_AUDIT.md`), real-page headless run
  (`docs/COMPATIBILITY_PHASE9.md`).

**Still not implemented / not claimed:** OS sandbox, site-isolated processes,
permissions UI/prompts, JS `fetch`/XHR, CSP hash/`strict-dynamic`/report-only/
`frame-ancestors`/inline-style-attribute enforcement, Trusted Types, storage
quotas/events, process isolation, crash recovery. The browser remains a single
process; see the isolation statement in the Phase 9 spec.
