# Phase 9 — Security and real sites (implemented scope)

Status date: 2026-12-16. This spec records what Phase 9 actually implemented
and enforced, and what remains a documented gap. It is not a claim of browser
security conformance or process isolation.

## 1. Policy layer (`vanta-security`, new first-party crate)

`vanta-security` depends only on `vanta-network` and is `#![forbid(unsafe_code)]`.
It owns:

- **Same-origin / CORS** (`cors`): `same_origin`, `CorsMode` (`NoCors`,
  `Cors`, `SameOrigin`), `CorsCredentials` (`Omit`, `SameOrigin`, `Include`),
  `check_cors_response` (ACAO `*`/exact origin, `Access-Control-Allow-Credentials`
  with credential mode), `check_cors_preflight` (method + header allow lists),
  and `is_cors_safelisted_request`.
- **CSP** (`csp`): `parse_csp_header` / `CspPolicyList` and source-list matching
  for `default-src`, `script-src`, `script-src-elem`, `style-src`,
  `style-src-elem`, `img-src`, `connect-src`, `font-src`, `media-src`,
  `frame-src`/`child-src`, `worker-src`, `object-src`, `base-uri`,
  `form-action`; `'self'`, `'none'`, `'unsafe-inline'`, nonce sources, scheme,
  host, wildcard host, port, and path sources; `upgrade-insecure-requests` and
  `block-all-mixed-content`. Multiple enforcing policies all must allow.
  Unsupported directives/sources (hashes, `'strict-dynamic'`, `report-uri`,
  `report-to`, `sandbox`, `frame-ancestors`, Trusted Types) are recorded on the
  parsed policy instead of silently treated as permissive. Hashes are
  recognized but not enforced; `Content-Security-Policy-Report-Only` is not
  enforced.
- **Mixed content and secure contexts** (`mixed`): active mixed-content block
  for HTTPS document -> non-loopback HTTP subresource, `upgrade-insecure-requests`
  URL upgrade in the loader, `secure_context` (HTTPS or loopback HTTP),
  `require_secure_context` helper, and the JS global `isSecureContext`.

## 2. Loader and browser integration

- `FetchedDocument`/`FetchedResource` now carry response `Headers`;
  `prepare_document` parses enforcing CSP from HTTP headers and
  `<meta http-equiv="Content-Security-Policy">` and records the document's
  `secure_context` flag.
- `plan_resources_with_policy` screens stylesheet/script targets for mixed
  content and CSP (including inline-script CSP and nonce attributes) before
  fetching; blocked items produce typed `PageError::MixedContent/Csp/Cors`,
  are skipped, and are reported as console warnings by `assemble_page`.
- `crossorigin` attributes choose CORS mode (`anonymous` default omits
  credentials; `use-credentials` includes credentials and requires
  `Access-Control-Allow-Credentials: true`). Cross-origin CORS requests send
  `Origin`; anonymous CORS fetches omit stored cookies and ignore response
  `Set-Cookie` via `Request::omit_cookies`. Post-fetch/post-redirect mixed
  content, CSP, and CORS checks run again before a resource is accepted.
- `PageView` skips inline `<style>` elements blocked by CSP (nonce-aware) and
  records a CSP console warning/error.
- Subresource fetches pass `CookieContext::subresource(document_url)`. Link
  clicks started from a loaded page pass a top-level safe-navigation context
  with the initiating document's site into the worker; user-typed/back/forward
  navigations use the default top-level context.
- `vanta-js` exposes `window.isSecureContext`, executes under a deterministic
  step budget (`Runtime::set_step_limit`, default 1,000,000 steps; test can
  lower it), caps console entries/bytes, and exposes `localStorage` and
  `sessionStorage` bindings through the `WebStorageHost` trait. There is still
  no JS `fetch`/XHR, no browser sandbox, no site isolation, and no permission
  prompts.

## 3. Cookies, PSL, and cache privacy

- A vendored Public Suffix List snapshot (`vanta-network/src/public_suffix_list.dat`,
  352,550 bytes, 10,600 rules, MPL-2.0 data) backs `public_suffix`,
  `is_public_suffix`, `registrable_domain`, and schemeful `Site` comparison.
- `CookieContext` (initiator site, top-level safe navigation flag) is applied
  in `Client::request` and on redirects: `SameSite=Strict` requires same-site,
  `SameSite=Lax` requires same-site or a safe top-level navigation,
  `SameSite=None` requires `Secure` at set time. Unspecified defaults to Lax.
- Cookie `Domain` attributes that equal a public suffix (unless equal to the
  request host), target IP hosts, or fail suffix matching are rejected.
  `__Secure-` requires `Secure` on HTTPS; `__Host-` requires `Secure`, no
  `Domain`, and `Path=/`.
- The HTTP cache skips lookup/storage when the request carries cookies (header
  or jar under the request context) and does not store responses with
  `Set-Cookie`; cached headers are sanitized and 304 revalidation never merges
  `Set-Cookie`. These rules reduce shared-cache cookie leakage; the cache is
  still in-memory only and has no partition-key cache.

## 4. Origin-keyed Web Storage and profile

- `vanta-storage` schema version is 2, adding `web_storage(origin, key, value)`
  with bound parameters, key/value length limits, schema v1→v2 transactional
  migration, integrity/version checks, and `0700` directory / `0600` file modes
  on Unix (existing directories that cannot be narrowed, such as a shared temp
  dir, are tolerated while the files stay `0600`).
- `vanta-browser` owns a shared `SharedWebStorage` host: keys are namespaced by
  canonical origin (`scheme://host[:port]`) and storage kind. `localStorage`
  loads from and flushes to the profile database; `sessionStorage` is in-memory
  for the browser session. Different ports/schemes/hosts are isolated origins.
  Not implemented: storage quota/eviction beyond DB key/value limits, storage
  events, IndexedDB, persistent sessionStorage across sessions.

## 5. Other Phase 9 hardening

- Layout rejects DOM/box nesting deeper than 256 with typed
  `LayoutError::DepthLimitExceeded` instead of recursing without bound.
- JS array methods are bounded and use a stable merge sort; console output is
  capped with a dropped counter; infinite loops hit the step budget including
  inside `try/catch`.
- HTTP fixes: shared 1xx head byte budget, bodyless response TE/CL validation,
  checked chunk-size addition, shared trailer byte/line budget; URL join
  query/fragment validation and real IPv6 parsing.
- Fuzz targets and short runs are recorded in `docs/FUZZING.md`; dependency
  audit/deny results are recorded in `docs/DEPENDENCY_AUDIT.md` (final run
  passes after upgrading SQLite bindings).
- Headless real-URL PNG/text tool `src/bin/vanta-headless.rs` and the final
  seven-page run are recorded in `docs/COMPATIBILITY_PHASE9.md`.

## 6. Honest isolation statement

VANTA is a single-process browser. Tabs, pages, the DOM, JavaScript runtime,
network client/cookie jar/cache, and profile database share one process and,
for UI/page state, one thread. There is **no OS/process sandbox, no renderer
site isolation, no seccomp/pledge/AppContainer, no per-origin process model,
and no JS network API**. Security relies on safe Rust (`#![forbid(unsafe_code)]`
in all first-party crates), bounded parsing/JS/layout limits, the policy checks
above, TLS verification with no insecure switch, and SQLite parameterization.
A memory-safety or logic vulnerability in a first-party parser/runtime or in a
linked dependency could still affect the whole browser process. This statement
must not be read as sandboxing.

## 7. Tests

`tests/security_phase9.rs` covers CSP parsing/enforcement/nonces/meta/headers,
typed errors and console warnings, mixed content and upgrade-insecure-requests,
secure context, CORS allow-origin/credentials/preflight/wildcard rejection with
real local servers, PSL wildcard/exception rules, SameSite contexts, cookie
prefixes, cache privacy, layout depth rejection, loader storage install,
browser localStorage persistence/origin isolation/sessionStorage reset, and
CSP-blocked inline style in `PageView`. `crates/vanta-js/tests/phase9_js.rs`
covers JS budget/console/storage limits; storage unit tests cover schema v2,
migration, permissions, and injection. Fuzzing is a separate short smoke run,
not part of `cargo test`.
