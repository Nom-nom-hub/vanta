# ADR-0032: First-Party HTTP/1.1, Codecs, and Separate Loader Crate

- **Status:** Accepted (Phase 7)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

The Phase 7 brief requires a **first-party HTTP/1.1 client** (request/response
parsing, chunked and content-length bodies, redirects, cookies with a jar,
gzip/deflate decoding), HTTPS via rustls, resource loading that hands bytes to
HTML/CSS/JS subsystems, caching, connection reuse, limits, typed errors, and
page-load script execution. VANTA policy allows general-purpose crates only
when they do not replace a core browser subsystem. Existing candidate notes
listed hyper, httparse, `url`, `flate2`, and async runtimes for evaluation.

## Options Considered

### HTTP protocol

1. **First-party blocking HTTP/1.1 over `std::net`** — implements only what
   Phase 7 needs (GET/HEAD/POST/PUT/DELETE/OPTIONS, Content-Length, chunked,
   close-delimited, keep-alive pooling, redirects, limits). No async runtime,
   no `tokio`, no large dependency tree, no background tasks; single-threaded
   and deterministic for tests and low startup memory.
2. **`hyper` (+ `tokio`/`hyper-util`)** — well-tested, supports HTTP/2, but
   brings an async runtime and many transitive crates, conflicts with the
   low-memory/fast-start goals, and would replace the exact protocol layer the
   brief asks us to build first-party. Rejected.
3. **`ureq`** — blocking client, but owns redirect/cookie/TLS policy choices
   and would replace the first-party HTTP/cookie/cache/redirect logic.
   Rejected.
4. **`httparse` for head parsing** — small and fuzz-tested, but custom header
   limits, duplicate-header policy, and status handling are small and already
   tested here; adding a crate for ~150 lines of parsing was not justified.
   Rejected for Phase 7 (revisit with fuzzing evidence).

HTTP/2 and HTTP/3 are explicitly out of scope for Phase 7. Adding them later
needs a new ADR; `h2` remains the likely candidate when that work starts.

### URL parsing

- **First-party strict HTTP(S) subset** (`vanta-network::url`) handles
  scheme/host/port/path/query/fragment, IPv4/IPv6 literals, dot-segment
  removal, and relative resolution for redirects and resource attributes.
  IDNA, percent-encoding normalization, credentials, special schemes, and
  WHATWG edge cases are documented gaps.
- **`url` crate** gives fuller WHATWG behavior and IDNA but adds Unicode/IDNA
  transitives and a larger dependency surface. For Phase 7's ASCII host/service
  scope, the strict subset fails closed on unsupported input with typed errors.
  Rejected for now; re-evaluate when IDNA/WHATWG conformance matters.

### Compression

- **First-party bounded inflater/gzip/zlib** (`compress.rs`) supports stored,
  fixed, and dynamic DEFLATE, CRC-32, Adler-32, gzip header flags, and output
  limits. Phase 5 already built a first-party DEFLATE decoder for PNG; HTTP
  decoding is a core networking responsibility and avoids adding `flate2`/
  `miniz_oxide` to the network dependency set. Raw-deflate fallback handles
  old servers for `Content-Encoding: deflate`.
- **`flate2`** is general-purpose and battle-tested, but adds a crate for a
  codec we already implement and need bounded; rejected for Phase 7. Fuzzing
  the first-party inflater remains a gap.

### Cookies and cache

Both are first-party because matching rules (domain/path/Secure/HttpOnly/
SameSite, expiry) and HTTP cache freshness/validators/`Vary` are core browser
policy, not generic utilities. Storage persistence is deferred to Phase 8
(`vanta-storage`).

### Loader crate split

- **New `vanta-loader` crate** owns page orchestration: fetch document ->
  `vanta-html` parse -> stylesheet fetches + `vanta-style` parse -> script
  fetches/inline execution through `vanta-js::Runtime::run_script` -> event
  loop. It depends on `vanta-network`, `vanta-html`, `vanta-dom`,
  `vanta-style`, and `vanta-js`; `vanta-network` stays free of parser/JS
  dependencies and cannot bypass their interfaces.
- **Putting loader logic in `vanta-network`** would couple protocol tests to
  the whole engine stack and blur the spec boundary ("does not parse HTML/CSS,
  run scripts").
- **Putting loader logic in the root `vanta` facade** violates the rule that
  the facade contains re-exports only, no engine logic.
- Chosen: separate `vanta-loader` crate. `vanta-network` remains independent
  of HTML/CSS/JS; the loader uses only public subsystem APIs.

### TLS

See ADR-0031: only `rustls` and `rustls-native-certs` are new third-party
dependencies.

## Decision

- Implement URL parsing, HTTP/1.1 framing, connection pooling, redirects,
  cookies, HTTP cache, gzip/deflate decoding, and typed errors in
  `crates/vanta-network` with no third-party dependencies beyond rustls and
  rustls-native-certs.
- Implement page resource loading and script execution wiring in the new
  `crates/vanta-loader` crate, using public interfaces of existing crates only.
- Add `examples/fetch_url.rs` (fetch metadata, or `--page` for loader output)
  and `benches/phase7.rs`.

## Consequences

- Positive: first-party HTTP/1.1, cookies, cache, compression, and URL logic
  meet the brief; no async runtime or HTTP framework enters the dependency
  graph; subsystem interfaces remain one-way; loader behavior is testable
  against local HTTP servers without external network.
- Negative: no HTTP/2/3, no streaming response/request API, no parallel
  resource fetch, no connection cancellation; URL subset and cookie/cache
  rules are not full standards conformance; inflater and HTTP parser need
  fuzzing; loader's synchronous parser/script model does not implement
  defer/async/module semantics.
- Follow-ups: HTTP/2 ADR when needed; streaming resource API and browser shell
  integration (Phase 8); SameSite/CORS/CSP/mixed-content policy (Phase 9);
  persistent cache/cookies through `vanta-storage`; fuzz targets and
  conformance/harness review.

## References

- `docs/specs/07-networking.md`, `docs/DEPENDENCIES.md`, ADR-0005, ADR-0031.
- `crates/vanta-network/`, `crates/vanta-loader/`, `benches/phase7.rs`,
  `examples/fetch_url.rs`.
