# ADR-0038: Vendored Public Suffix List, SameSite context, cookie prefixes, and cache privacy

- Status: Accepted (Phase 9, 2026-12-16)
- Related: ADR-0032 (first-party HTTP), ADR-0036 (profile storage)

## Context

Phase 7 stored `SameSite` but never enforced it; domain matching accepted
multi-label public suffixes (`Domain=co.uk`); `__Secure-`/`__Host-` prefixes
were unchecked; the HTTP cache ignored cookies and stored `Set-Cookie`
(findings F-04–F-06, F-10). Correct Site comparison needs a public suffix list;
hardcoding a few suffixes would misclassify sites and weaken SameSite/Cookie
isolation. The build VM has a working network only during development; runtime
must not fetch a PSL.

## Decision

1. Vendor the official Public Suffix List snapshot as data at
   `crates/vanta-network/src/public_suffix_list.dat` (352,550 bytes, 10,600
   rules, MPL-2.0 data licence; source and licence header retained). Parse once
   in `vanta_network::site` into exact/wildcard/exception static-str sets
   (`OnceLock`). No new crate dependency; `cargo-deny` does not treat the data
   file as a crate, and provenance/licence is recorded in `DEPENDENCIES.md`.
   The implementation is ASCII-host only (IDNA/Unicode PSL rules are not
   processed); IP literals are not public suffixes.
2. `CookieContext` carries the initiating schemeful `Site` and top-level safe
   navigation flag. Cookie selection uses: `Strict` same-site only; `Lax`
   same-site or safe top-level navigation; `None` always (requires `Secure` at
   set time). Unspecified defaults to Lax. `Client::request` and redirect hops
   re-evaluate cookies with the same context; loader subresources pass
   `CookieContext::subresource(document_url)` and page link clicks pass a
   top-level safe context from the initiating document. User-typed/history
   navigations use the default top-level context (no initiator).
3. Reject cookie `Domain` equal to a public suffix unless it equals the request
   host, reject `Domain` on IP hosts and single-label non-host domains, and
   enforce RFC 6265bis `__Secure-` (Secure + HTTPS) and `__Host-` (Secure,
   host-only/no Domain, Path=/) prefixes.
4. Cache privacy: skip cached lookup when a request has cookies (explicit
   `Cookie` header or jar according to the request context); never store
   responses containing `Set-Cookie`; strip `Set-Cookie` from stored headers;
   never merge `Set-Cookie` on 304 revalidation; bypass storage for requests
   with `Authorization`. Request cookie omission for anonymous CORS prevents
   cookie reads/writes on those fetches.

## Consequences

- PSL-driven registrable-domain matching is available to SameSite and tests;
  future cookie partitioning/cache partitioning should reuse `Site`.
- Site-list updates require re-vendoring the data file (reproducible builds;
  record snapshot date). IDNA/Unicode PSL rules are not supported yet.
- Browser-initiated or typed navigations intentionally do not use the previous
  page as initiator, which matches user-agent navigation semantics but is
  coarser for forms/scripts not yet implemented. No persistent cookies/cache.
