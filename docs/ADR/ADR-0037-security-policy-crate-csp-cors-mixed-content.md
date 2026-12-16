# ADR-0037: First-party security policy crate; CSP/CORS/mixed-content enforcement

- Status: Accepted (Phase 9, 2026-12-16)
- Supersedes: none
- Related: ADR-0007 (security/isolation roadmap), ADR-0031 (TLS), ADR-0032
  (network/loader)

## Context

Phase 9 requires real same-origin/CORS, CSP, mixed-content, and secure-context
rules. The Phase 8 threat review (`docs/SECURITY_REVIEW_PHASE9.md`, F-07–F-09)
found no enforcement. Browser-engine policy crates are forbidden substitutes;
the parse trees and policy data are small enough to own. Enforcing policy in
`vanta-network` would mix transport and document policy; enforcing only in the
browser UI would miss `PageLoader` users and worker fetches.

## Decision

1. Add the first-party crate `vanta-security` (safe Rust, only depends on
   `vanta-network`) with modules `cors`, `csp`, `mixed`. It owns policy parsing
   and decisions, not sockets, DOM, or JS.
2. `vanta-loader` applies policy in both phases: pre-fetch screening in
   `plan_resources_with_policy` (CSP from headers + meta, inline script CSP,
   mixed content, `upgrade-insecure-requests`) and post-fetch/post-redirect
   re-checking before parsing styles or executing scripts. Violations are typed
   `PageError::{Csp,Cors,MixedContent}` and console warnings.
3. CSP enforcement is a documented subset: source lists for script/style/img/
   connect/font/media/frame/worker/object/base-uri/form-action, nonces,
   `'self'`, `'none'`, `'unsafe-inline'`, wildcard/scheme/host/port/path,
   `upgrade-insecure-requests`, `block-all-mixed-content`. Unsupported
   directives/sources are recorded, not treated as permissive. Hash sources,
   `strict-dynamic`, report-only headers, `frame-ancestors`, and Trusted Types
   are not enforced and are listed as gaps.
4. Same-origin/CORS: classic scripts/styles remain no-CORS loads; the
   `crossorigin` attribute switches to CORS with credential mode from
   `anonymous`/`use-credentials`. Loader sends `Origin` for CORS requests,
   omits stored cookies/accepts no `Set-Cookie` for cross-origin anonymous
   fetches, and validates ACAO/ACAC after redirects. Preflight validation is
   exposed in `vanta-security` but the loader only performs GET/HEAD simple
   requests, so it does not issue preflights; no JS `fetch`/XHR exists yet.
5. Mixed content blocks HTTPS document -> non-loopback HTTP active subresources;
   loopback HTTP stays potentially trustworthy. `window.isSecureContext` is
   exposed and `require_secure_context` is available; no currently exposed
   capability other than that flag is gated on secure contexts.

## Consequences

- Policy is testable without sockets and shared by loader/browser; no new
  third-party dependency.
- Inline style attributes and JS network APIs remain outside enforcement scope;
  a future fetch API must call the same CORS/preflight engine. CSP hash
  sources currently block matching inline content (conservative unsupported
  source), which must be documented for sites using hashes.
- Single-process policy does not provide sandboxing or site isolation.
