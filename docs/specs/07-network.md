# Subsystem specification: Network (`vanta-network`)

Status: **planned — Phase 7**. No implementation exists yet.

## 1. Purpose and ownership

`vanta-network` owns URL parsing, DNS resolution, HTTP transport, TLS
connection security, redirect handling, resource loading policy, HTTP caching,
cookies, and same-origin foundations. It is the only content-facing subsystem
allowed to open network connections.

It does not parse HTML/CSS, run scripts, lay out pages, store profile data in
SQLite, or draw UI. It exposes validated request/response objects and loading
services to `vanta-browser`.

## 2. Scope and non-goals

Phase 7 scope:

- URL parsing and serialization following the WHATWG URL Standard, including
  scheme/host/port/path/query/fragment, percent-encoding, IDNA host handling
  via an evaluated general-purpose crate or custom implementation, and
  opaque-path/blob/data URLs as scheduled.
- DNS resolution with explicit failure reporting and bounded timeouts.
  Caching of DNS results, if added, is owned and bounded here.
- HTTP/1.1 client implementation with method, headers, body framing,
  chunked transfer, connection reuse, and limits. HTTP/2 after HTTP/1.1 is
  stable, and HTTP/3 only when feasible per the roadmap and after ADR.
- TLS via a reviewed Rust TLS library (for example rustls; final choice in a
  Phase 7 ADR). Certificate chain and hostname verification are always on.
- Redirects with method/body rules, redirect count limits, URL policy checks,
  and cross-origin sensitive-header stripping.
- Resource loading service: request scheduling, priority, cancellation,
  response streaming to consumers (HTML parser, image decoders, stylesheets),
  content-type handling, and size/decompression limits.
- HTTP cache following RFC 9111 semantics for the supported feature set,
  keyed by URL/method and respecting `Vary`, freshness, and revalidation.
- Cookie storage and matching following the supported RFC 6265bis rules:
  domain/path matching, `Secure`, `HttpOnly` (for script visibility),
  `SameSite` policy, expiration, and public-suffix handling if scheduled.
  Persistent cookie storage is delegated to `vanta-storage` through an
  interface; `vanta-network` owns cookie policy.
- Same-origin and mixed-content foundations: origin tuple computation,
  CORS preflight/response checks where scheduled, and a single policy point
  for requests.

Non-goals: browser proxy UI, QUIC/HTTP/3 if deferred, certificate pinning
product features, VPN, extension networking, and full web-platform Fetch
conformance claims before tests prove them.

## 3. Inputs, outputs, and interfaces

Inputs:

- Navigation and resource requests from `vanta-browser`/higher layers:
  URL, method, headers, body, destination type, credentials policy, and
  loading context (origin, top-level site, private-profile marker, CSP hooks).
- Decoded/encoded response bytes and network events from the transport.
- Cookie store and cache storage interfaces supplied by `vanta-storage` or
  in-memory equivalents for private profiles.
- TLS trust store from the operating system or a configured bundled store.

Outputs:

- Typed responses: final URL after redirects, status, headers, body stream or
  buffered bytes, timing/error metadata.
- Network errors with stable classes (DNS, connect, TLS validation, protocol,
  timeout, blocked by policy, redirect loop, body limit exceeded, cancelled).
- Resource loading handles with cancellation, progress, and limits.
- Cookie/cache updates through owned interfaces.
- Security decisions recorded as explicit allow/deny results with reason
  codes for diagnostics (without leaking secrets).

Interfaces:

- All requests pass through one policy pipeline: URL/scheme validation,
  private-network/mixed-content checks as scheduled, credentials attachment,
  TLS verification, redirect handling, response validation, and cookie
  handling.
- TLS verification is not configurable off. There is no insecure-skip API,
  debug environment variable, or product setting that disables certificate or
  hostname validation.
- Consumers receive bytes and validated metadata only; they do not hold TLS
  streams or raw sockets.
- Storage access is through interfaces so private profiles can use isolated
  ephemeral stores.

## 4. Invariants

- No connection is established with a URL scheme outside the allowed set
  (`https`, `http` unless policy blocks it, and explicitly scheduled special
  schemes).
- Every `https` connection verifies the certificate chain and hostname
  against the trust store before application data is sent. Failed verification
  aborts the connection and returns a TLS error.
- Redirect loops and excessive redirect chains terminate with an error.
- Responses enforce header-count/size and body-size limits; decompression is
  bounded.
- Cookies are attached only when domain, path, scheme (`Secure`), and
  partition/site rules match. `HttpOnly` cookies are never exposed to script
  bindings.
- Private-profile network state (cookies, cache, connections where relevant)
  does not leak into normal profiles and is cleared when the private session
  ends.
- Cache entries are validated against freshness and `Vary` rules; stale
  entries are revalidated or not used.
- Cancellation stops further body processing and releases resources.
- No credentials (cookies, authorization headers, tokens) are written to
  diagnostics or logs by default.

## 5. Standards references

- WHATWG URL Standard; WHATWG Fetch Standard for request/response concepts and
  CORS as scheduled.
- RFC 9110/9111/9112/9113/9114 for HTTP semantics, caching, HTTP/1.1,
  HTTP/2, and HTTP/3 (implemented scope by phase).
- RFC 6265bis (cookies), RFC 6125/5280 and the TLS library's verification
  rules for certificates.
- WHATWG HTML mixed-content and origin concepts where applicable.
- WPT URL/fetch/cookie/cache suites for future conformance evidence.

## 6. Error handling

- Every failure is returned as a typed `NetworkError` with cause class and
  safe context. TLS verification failures are distinct from generic connect
  errors and are never retried by disabling verification.
- Malformed HTTP framing, invalid chunk sizes, oversized headers, and
  truncated bodies are protocol errors, not silently accepted data.
- DNS errors, timeouts, and connection resets are surfaced to the loader;
  retry policy is explicit and bounded (for example idempotent requests only).
- Redirect responses with invalid locations produce a navigation error.
- Cookies with invalid domain/path/expiry are rejected per cookie rules with
  no crash.
- Loading cancellation is a normal outcome, not logged as an internal error.
- Storage access failures for cookies/cache are reported; network requests do
  not silently continue with policy assumptions that depend on stored state
  (for example, a failed cookie write is surfaced as a diagnostic).

## 7. Security considerations

- **TLS verification is mandatory.** Trust store loading, SNI, hostname
  verification, validity dates, and chain validation are required for every
  HTTPS connection. No override API exists.
- URL parsing is hostile-input parsing: normalize and validate before any
  socket operation, block unexpected schemes, and never pass raw user strings
  to DNS without parsing.
- SSRF/private-network risk: navigation to localhost/private IPs is a
  browser-policy question (Phase 9). The policy point must exist in the single
  request pipeline before subresource fetch capabilities are exposed to pages.
- Header injection: reject CR/LF in header names/values and validate response
  framing.
- Decompression bombs, huge headers/bodies, slowloris-style stalls, and
  unbounded redirects are bounded with timeouts and size limits.
- Cookie confidentiality/integrity: `Secure`, `HttpOnly`, `SameSite`,
  domain scoping, and private-profile isolation. Cookie values are treated as
  secrets in diagnostics.
- Same-origin checks are enforced centrally; scripts and HTML/CSS consumers
  cannot bypass the loader to open sockets.
- DNS rebinding and connection coalescing across origins require Phase 9
  review; HTTP/2 connection reuse must respect certificate/SAN and origin
  constraints.
- TLS and HTTP library choices require dependency/CVE review. No OpenSSL
  configuration hacks that turn off validation.
- No `unsafe` without documented review.

## 8. Dependencies

- Planned general-purpose Rust TLS library (evaluated at Phase 7; `rustls` is
  a candidate, not yet selected). HTTP client/protocol crates may be evaluated
  per the brief's allowance for Rust HTTP/TLS libraries; VANTA still owns URL
  policy, redirects, cookies, cache, loading, and origin checks. Any chosen
  crate is documented in `docs/DEPENDENCIES.md` and an ADR.
- `vanta-core` for spans/errors if shared; `vanta-storage` interface for
  persistent cookies/cache.
- No browser engine networking stack (no Chromium/Necko/WebKit network code).

## 9. Test strategy

- Unit tests for URL parsing/serialization vectors, origin computation,
  cookie matching, cache freshness/Vary, header validation, redirect policy,
  and error classification.
- Local deterministic test servers (HTTP/1.1, later HTTP/2) for framing,
  chunking, redirects, compression, cancellation, timeouts, and limit tests.
  Tests never depend on the public internet.
- TLS tests with generated test CAs: valid chain succeeds; expired, wrong-host,
  self-signed, and incomplete-chain certificates fail. A dedicated test asserts
  that no API/setting can disable verification.
- Fuzz/robustness tests for URL parsing, header parsing, chunked decoding, and
  cookie parsing. Size/decompression limits verified under hostile inputs.
- Future conformance: WPT URL and Fetch/cookie/cache subsets with recorded
  results. Network behavior on modern sites is claimed only with evidence.
- Benchmarks: request overhead, TLS handshake share, parsing throughput, cache
  lookup latency, memory per connection, and startup cost of network state.

## 10. Phase status and failure modes

Phase status: **not started**. Phase 7 begins after browser/navigation needs are
specified in Phase 8 planning and dependencies are evaluated. Phase 1 has no
network code.

| Failure | Detection | Handling |
| --- | --- | --- |
| TLS certificate/hostname mismatch | TLS verifier error | Abort connection with explicit TLS error; no bypass |
| Redirect loop/limit | Redirect counter/policy | Return navigation error |
| Malformed HTTP framing | Protocol parser checks | Abort response with protocol error |
| Oversized headers/body/decompression | Limit checks | Abort, release resources, report limit error |
| Cookie leakage across profiles/origins | Cookie policy tests | Enforce domain/path/scheme/partition rules and isolated stores |
| Slow or stalled server | Timeouts and cancellation | Abort/release; surface timeout/cancel status |
| Library CVE | Dependency monitoring/triage | Patch or mitigate by reachability; record in dependency log |
| Credential leak in logs | Review and tests of diagnostics | Redact cookie/auth headers; never log raw secrets |
