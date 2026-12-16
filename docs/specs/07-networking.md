# Subsystem specification: Network (`vanta-network`) and loader (`vanta-loader`)

Status: **implemented for the documented Phase 7 scope** (2026-12-16).
Decisions are recorded in [ADR-0031](../ADR/ADR-0031-tls-rustls-and-trust-store.md)
and [ADR-0032](../ADR/ADR-0032-first-party-http-and-loader.md).

## 1. Purpose and ownership

`vanta-network` owns URL parsing for HTTP(S), HTTP/1.1 framing, redirects,
cookies, an in-memory HTTP cache, gzip/deflate decoding, timeouts, size/header
limits, and TLS client connections with mandatory certificate and hostname
verification. It uses the first-party Rust standard library for sockets, DNS
(`ToSocketAddrs`), HTTP framing, cookies, cache, and compression, and uses
`rustls` only for TLS.

`vanta-loader` is a separate small crate that turns network bytes into engine
state. It fetches a document, parses HTML with `vanta-html`, fetches linked
stylesheets and parses them with `vanta-style`, and executes inline and
external scripts in document order with `vanta-js`. It does not implement
HTTP/TLS itself and talks to the other subsystems through their public APIs.

Neither crate parses HTML/CSS directly (except by calling the owning crate's
public parser), runs scripts directly (except by calling `vanta-js` public
`Runtime::run_script`), renders pixels, stores profile data in SQLite, or
draws UI. No existing browser engine, HTTP framework, URL crate, compression
crate, cookie crate, or cache crate is used.

## 2. Dependencies

`vanta-network`:

- `rustls = "=0.23.49"` (`default-features = false`, features `std`, `tls12`,
  `ring`) — TLS 1.2/1.3 protocol implementation and certificate verification.
  The `ring` provider is selected to avoid `aws-lc-rs` native build weight;
  post-quantum key exchange is not offered (ADR-0031).
- `rustls-native-certs = "=0.8.5"` — loads the operating-system trust store.

`vanta-loader` depends only on workspace crates: `vanta-network`, `vanta-html`,
`vanta-dom`, `vanta-style`, and `vanta-js`. Both new crates use
`#![forbid(unsafe_code)]`. No URL, HTTP, cookie, cache, or compression crate is
used.

## 3. URL subset

`Url::parse` accepts only absolute `http://` and `https://` URLs with an ASCII
host (domain name, IPv4, or bracketed IPv6), optional port, path, query, and
fragment. Rules:

- Scheme and host are ASCII-lowercased.
- Default ports are 80 (`http`) and 443 (`https`); explicit ports must be
  1–65535.
- Authority userinfo (`user@host`) is rejected.
- Hosts must be ASCII; IDNA/Punycode conversion is **not** implemented.
- Path defaults to `/`; empty path segments and dot segments (`.`/`..`) are
  removed; paths and queries must not contain spaces or control characters.
  Percent-encoding normalization is not performed.
- Fragments are stored but never sent on the wire and excluded from cache keys.
- `Url::join` resolves absolute URLs, scheme-relative `//host/...`,
  origin-relative `/...`, query-only, fragment-only, and relative paths
  against the base directory. Non-HTTP(S) schemes return `UnsupportedScheme`.
- `Origin` is `(scheme, host, effective port)`.

This is a strict documented subset, not a WHATWG URL conformance claim.

## 4. HTTP/1.1 client

### 4.1 Requests

`Method` supports `GET`, `HEAD`, `POST`, `PUT`, `DELETE`, and `OPTIONS`.
`Request` carries a parsed `Url`, validated `Headers`, and optional body bytes.
Header names must be HTTP tokens; values reject CR, LF, NUL, DEL, and other
control characters (HTAB is allowed). `encode_request` adds `Host`,
`Connection: keep-alive`, and `Content-Length` when absent, and rejects CR/LF or
spaces in the request target. Request transfer encoding is always
`Content-Length`; chunked request bodies are not supported.

The client adds `User-Agent: VANTA/0.1`, `Accept: */*`, and
`Accept-Encoding: gzip, deflate` when the caller does not provide them.

### 4.2 Response parsing

- Status line: `HTTP/1.1` or `HTTP/1.0`, three-digit status 100–599, reason
  phrase. Informational 1xx responses (except 101) are skipped up to 4; 101 is
  rejected.
- Headers: CRLF-only lines, no obsolete line folding, no non-UTF-8 bytes,
  case-insensitive lookup, duplicate values preserved. `obs-text` bytes above
  0x7F are rejected by UTF-8 conversion.
- Limits (defaults): 64 KiB head, 100 header fields, 16 KiB per header line,
  8 MiB encoded and decoded body.
- Framing:
  - `Transfer-Encoding: chunked` with optional chunk extensions and trailers
    (trailers are consumed and discarded). Stacked transfer codings are
    rejected. Chunk sizes are hexadecimal with 16-byte text cap and 200,000
    chunk-line cap.
  - `Content-Length`: digits only; duplicate values must match; a value over
    the body limit fails before reading bytes.
  - Both `Transfer-Encoding` and `Content-Length` present is a protocol error.
  - HEAD, 204, and 304 responses have no body; HEAD keeps response headers.
  - Close-delimited bodies are accepted only when the response has
    `Connection: close` or is HTTP/1.0 without keep-alive; HTTP/1.1 without
    framing or close is a protocol error.
- Keep-alive: HTTP/1.1 defaults to reuse unless `Connection: close`; HTTP/1.0
  requires `Connection: keep-alive`. A connection is pooled only after a
  fully framed body with no leftover buffered bytes. The pool is bounded by
  `max_idle_connections` (default 4), expires idle sockets after 60 seconds,
  and is keyed by `(tls, host, port)`. A reused connection that fails before a
  response is retried once on a fresh connection only for idempotent `GET` and
  `HEAD` requests.
- Timeouts: `connect_timeout` (default 5 s), `read_timeout` (default 10 s per
  socket read/write), and `request_timeout` (default 30 s deadline per hop).
  Socket timeouts are set to the smaller of the read timeout and remaining
  deadline; the deadline is re-checked between phases and redirects. DNS
  resolution via `ToSocketAddrs` has no separate timeout and can block on the
  OS resolver.

### 4.3 Content decoding

- `Content-Encoding` is parsed as a comma-separated token list (maximum 4
  codings), decoded in reverse order applied.
- Supported: `gzip`/`x-gzip` (RFC 1952 header including FEXTRA/FNAME/FCOMMENT/
  FHCRC, CRC-32 and ISIZE verification), `deflate` (RFC 1950 zlib wrapper with
  Adler-32 verification; raw DEFLATE fallback when a zlib header is not
  present), and `identity`. Unknown codings return `UnsupportedEncoding`.
- First-party bounded inflater (`inflate_raw`, `zlib_decompress`, `gunzip`)
  supports stored, fixed-Huffman, and dynamic-Huffman DEFLATE blocks. Output
  is bounded by `max_body_bytes`; malformed streams return `Decompression`,
  and oversize output returns `BodyLimit` (stage `decoded`).
- Decoded bytes replace the body; `Response.headers` still shows the wire
  headers, while cache entries store decoded bodies with `Content-Encoding`
  removed and `Content-Length` set to the decoded length.

### 4.4 Redirects

- Follows 301, 302, 303, 307, 308 with a `Location` header. Maximum redirects
  defaults to 10 (`Redirect` error when exceeded).
- Relative and absolute `Location` values resolve with `Url::join`.
  Non-HTTP(S) schemes fail closed with `UnsupportedScheme`; invalid locations
  return `Redirect`.
- 303 changes the method to GET and drops the body. 301/302 change POST to GET
  and drop the body; other methods keep their method. 307/308 preserve method
  and body.
- Each visited URL is tracked; repeats return `RedirectLoop`.
- `Host`, `Cookie`, `If-None-Match`, and `If-Modified-Since` are removed before
  the next hop. On cross-origin redirects, `Authorization` and
  `Proxy-Authorization` are also removed. Cookies are recomputed per URL.

### 4.5 Cookies

`CookieJar` is in-memory, bounded (1024 cookies total, 64 per domain), and not
persisted. It parses `Set-Cookie` headers:

- Name/value validation; attributes `Domain`, `Path`, `Secure`, `HttpOnly`,
  `SameSite=Lax|Strict|None`, `Max-Age`, `Expires` (IMF-fixdate).
- Host-only cookies when `Domain` is absent. `Domain` must domain-match the
  request host; single-label domains not equal to the host are rejected.
- Default path is the request directory. Path matching follows RFC 6265
  prefix/boundary rules. Matching cookies are ordered by longer path first,
  then creation order.
- `Secure` cookies are rejected when set from a non-HTTPS origin and sent only
  over HTTPS. `SameSite=None` without `Secure` is rejected. `HttpOnly` cookies
  are excluded when `cookies_for_url(url, false)` or
  `cookie_header(url, false)` is used; network requests include them.
- `Max-Age <= 0` or past `Expires` removes matching cookies; expired cookies
  are pruned. Jar eviction removes expired cookies and then the oldest
  entries when over bound.
- There is **no public suffix list**, no partitioned cookies (CHIPS), no
  cross-site request context enforcement, and no persistence. Prefix rules
  (`__Host-`, `__Secure-`) are not enforced.

### 4.6 HTTP cache

`HttpCache` is an in-memory bounded cache (128 entries default, 8 MiB per
entry, total bound by `max_entry_bytes * min(max_entries, 32)` with oldest
eviction). It stores only `GET` final non-redirect responses with status 200,
203, 300, 301, 404, or 410, or other statuses with explicit freshness, and
only when `Cache-Control: no-store` is absent and `Vary` does not contain `*`.
`Authorization` requests are not stored; `206` and `304` are not stored.

- Freshness: `Cache-Control: max-age` (clamped to 365 days) or `Expires` minus
  `Date` (or now when `Date` is absent). The `Age` header reduces remaining
  freshness. Invalid `max-age` makes the entry stale. No heuristic freshness
  from `Last-Modified` is used.
- `no-cache` entries are stored but always stale and require revalidation.
  `private` is allowed because this is a private client cache. `public` is
  accepted. `must-revalidate` is recorded on the entry; stale entries are
  only revalidated or refetched, never served stale.
- Validators: `ETag` and `Last-Modified` are sent as `If-None-Match` and
  `If-Modified-Since`. A `304` updates stored headers from the 304 response
  (excluding `Content-Length`, `Content-Encoding`, `Set-Cookie`, `Connection`,
  `Transfer-Encoding`), refreshes freshness, and returns the cached body with
  status 200 and `CacheStatus::Revalidated`. A 304 with no cached entry
  returns `Protocol`.
- `Vary` stores request header values for listed names and requires all to
  match on lookup. Multiple variants for a URL are kept.
- Request `Cache-Control: no-cache`, `no-store`, or `max-age=0` bypasses
  fresh-hit reuse; `no-store` also prevents storing. Unsafe methods do not
  invalidate cached entries (gap).
- Cache hits return zeroed phase timings except `total`; `cache_status`
  reports `Miss`, `Hit`, or `Revalidated`. `HttpCache::set_enabled(false)`
  disables storage and lookup.

## 5. TLS

- `TlsConfig::system()` loads the operating-system trust store through
  `rustls-native-certs`. **Phase 16:** individual malformed/unusable platform
  certificates and partial store load errors are skipped while at least one
  usable root remains; an empty store or a store with no usable roots returns a
  typed `TrustStore` error. Verification never proceeds without roots, and no
  certificate check is weakened. This fixes Windows stores that contain
  legacy/unparsable entries from disabling all HTTPS. Regression test:
  `vanta-network::tls::tests::should_skip_malformed_certificates_but_keep_valid_roots`.
- `TlsConfig::from_root_certificates` and
  `Client::with_root_certificates` install explicit DER trust anchors (used by
  tests with a local test CA, or by callers with a custom reviewed trust
  store). Full chain, validity date, key usage, and hostname/IP SAN
  verification remain enabled.
- **There is no API, option, environment variable, or example flag that
  disables certificate or hostname verification.** `rustls` is built with only
  the `ring` provider (no `dangerous()` custom verifier, no
  `ServerCertVerifier` implementation, no `webpki-roots` bypass fallback).
- ALPN advertises only `http/1.1`; if the server selects another protocol or
  the handshake fails, the request returns a `Tls` error before application
  data is sent. Timeouts during handshake map to `Timeout`.
- TLS 1.2 and TLS 1.3 are enabled. `ring` is used with the upstream deprecation
  allowance documented in ADR-0031 because post-quantum key exchange is not
  required for this phase. Certificate revocation checking (OCSP/CRL),
  certificate transparency enforcement, client certificates, ECH, key pinning,
  and TLS session cache tuning are not implemented.

## 6. Resource loader and script execution wiring

`PageLoader::load(url)` / `load_url(url)` performs:

1. `Client::get(document_url)` with redirects, cookies, cache, limits, and
   content decoding. Failure returns a typed `NetworkError`.
2. `Response::text()` checks the `Content-Type` charset (absent, `utf-8`,
   `utf8`, `us-ascii`, `ascii`) and UTF-8 validity, strips a leading BOM, and
   returns `UnsupportedCharset`/`InvalidText` otherwise.
3. `vanta_html::parse_document` builds the DOM. HTML diagnostics and
   `dropped_errors` are returned in `LoadedPage`. The final URL after redirects
   is set on the document with `Document::set_url`.
4. Stylesheets: all HTML `<link rel="... stylesheet ..." href="...">` elements
   are collected in document tree order. Each href resolves against the final
   document URL. Fetching/parsing runs sequentially in that order:
   - network/text failures are recorded as `PageError::Network`;
   - non-2xx responses are recorded as `PageError::HttpStatus` and not parsed;
   - success parses with `vanta_style::parse_stylesheet(text, Origin::Author)`
     and is stored in `LoadedPage.stylesheets` with diagnostics and URL;
   - `max_subresources` limits total subresource fetches; skipped URLs are
     recorded as `PageError::SubresourceLimit`.
5. Scripts: all HTML `<script>` elements are collected in tree order. Before
   the first script, all stylesheet loading has completed (stylesheets block
   scripts in this loader).
   - `type` absent/empty or JavaScript MIME essence (`text/javascript`,
     `application/javascript`, `application/ecmascript`, `text/ecmascript`,
     `text/jscript`, `text/livescript`, parameters ignored) runs. Other types,
     including `module`, are skipped and recorded in `LoadedPage.scripts` with a
     reason, not executed.
   - External `src` resolves against the final document URL, is fetched with
     the same client, requires 2xx, decodes as UTF-8 text, and runs through
     `Runtime::run_script(&mut document, source, origin)` where origin is the
     final script URL. Inline scripts use the element's text content and the
     final document URL as origin; `src` scripts ignore inline fallback text.
   - Each top-level syntax/runtime error is recorded as `PageError::Script`
     with a `JsError` stack trace; later scripts still run. HTTP/network/text
     failures record errors and skip that script.
   - `defer` and `async` are **not** implemented as scheduling flags: every
     external script is fetched and executed synchronously in document order
     after parsing.
   - If `execute_scripts` is false, scripts are not fetched or run and records
     carry `skip_reason`.
6. After all scripts, `Runtime::run_event_loop` drains timers/microtasks
   (virtual clock). A loop-cap error becomes `PageError::EventLoop`; uncaught
   script/timer/microtask errors remain accessible through
   `LoadedPage::uncaught_errors()`/`runtime.uncaught_errors()`. Console entries
   remain in `LoadedPage::console_entries()`/`console_text()`.
7. `LoadedPage` returns the `Document`, `Runtime`, final URL, status, document
   body byte count, timing, stylesheets, script records, page errors, and HTML
   diagnostics. Callers can then call Phase 3 `compute_styles` and Phase 4
   layout on the resulting document; script DOM mutations are ordinary Phase 2
   DOM writes and are visible to later style/layout recomputation.

What is **not** wired: HTML parser-blocking scripts during tree construction
(scripts run only after the complete document is parsed), `document.write`,
event handlers/events during load (`DOMContentLoaded`/`load`), inline event
handler attributes, `<noscript>` scripting state changes after loading,
stylesheet `media` evaluation, `disabled` links, `@import`, image/font/iframe
fetching, CSS `url()` resources, iframes, workers, modules, and network APIs
inside JavaScript (`fetch`/`XMLHttpRequest`/WebSocket do not exist). The
loader does not enforce same-origin/CORS/CSP/mixed-content policy (Phase 9) and
does not drive a browser event loop or rendering.

## 7. Errors and limits

Every failure is a typed `NetworkError` with a stable `ErrorClass`:
`invalid_url`, `unsupported_scheme`, `invalid_header`, `dns`, `connect`,
`timeout`, `tls`, `protocol`, `header_limit`, `body_limit`, `decompression`,
`unsupported_encoding`, `redirect`, `redirect_loop`, `unsupported_charset`,
`invalid_text`, `io`, `trust_store`. Messages never include cookie or
authorization header values. `PageError` distinguishes `SubresourceLimit`,
`Url`, `Network`, `HttpStatus`, `Dom`, `Script`, and `EventLoop`; no loader
failure is silently discarded.

| Limit | Default |
| --- | --- |
| URL input length | 16 KiB |
| Request/response head size | 64 KiB |
| Header fields | 100 |
| Single header line | 16 KiB |
| Chunk line | 4 KiB; 200,000 chunk lines |
| Encoded and decoded body | 8 MiB each |
| Stacked content codings | 4 |
| Redirects | 10 |
| Idle connections | 4 (60 s idle expiry) |
| Cache | 128 entries, 8 MiB/entry, oldest eviction |
| Cookie jar | 1024 total, 64/domain |
| Subresources per page | 128 |
| Connect / read / request timeouts | 5 s / 10 s / 30 s per hop |
| DNS timeout | none (OS resolver, gap) |

## 8. Public API

`vanta::network` re-exports: `Client`, `ClientOptions`, `Request`,
`RequestTiming`, `Response`, `CacheStatus`, `CacheEntry`, `HttpCache`, `Cookie`,
`CookieJar`, `SameSite`, `ErrorClass`, `NetworkError`, `Header`, `Headers`,
`HttpLimits`, `Method`, `TlsConfig`, `build_client_config`,
`system_trust_store`, `Origin`, `Scheme`, `Url`, `crc32`, `gunzip`,
`inflate_raw`, `zlib_decompress`. Submodules `http`, `compress`, `cookie`,
`cache`, `tls`, `url`, and `error` expose the lower-level public types (including
`encode_request`, `read_response_head`, `read_response_body`).

`Client` methods: `new`, `with_options`, `with_root_certificates`, `get`,
`request`, `cookies`, `cookies_mut`, `cache`, `cache_mut`, `clear_cache`,
`idle_connection_count`, `close_idle_connections`. `Response::text` enforces
the UTF-8 charset subset.

`vanta::loader` exports `PageLoader`, `PageLoadOptions`, `LoadedPage`,
`LoadedStylesheet`, `LoadedScript`, and `PageError`.

## 9. Verification and benchmarks

- `tests/network_phase7.rs` (17 tests) with a local HTTP/1.1 test server
  (`tests/support/mod.rs`): URL parsing/joining/rejections; basic GET, timing,
  keep-alive connection reuse (one TCP connection for two requests); chunked
  bodies with extensions/trailers; HEAD/204 body suppression; redirects
  (303/307 method/body rules, loops, limits, cross-origin `Authorization`
  stripping); cookie attributes and matching; fresh cache hit, `no-store`,
  conditional `304` revalidation, `no-cache`, `Vary`; gzip/zlib/raw-deflate
  response decoding; malformed/oversized framing, header/body/decompression
  limits; timeout; close-delimited bodies and charset/UTF-8 errors; header
  injection rejection; direct decompressor tests with CRC/length corruption
  and output caps.
- `crates/vanta-network/tests/tls_phase7.rs` (7 tests) against a local rustls
  server with test-only certificates in `tests/fixtures/tls/`: valid local CA
  success (DNS and IP SAN), untrusted issuer, hostname mismatch, expired
  certificate, self-signed untrusted certificate, and a source guard test that
  no insecure verification API or option exists.
- `tests/loader_phase7.rs` (7 tests): dependency order of document, stylesheet,
  external scripts, inline scripts; CSS handed to `vanta-style` and applied by
  `compute_styles`; final URL after redirect used for relative resources;
  microtask/timer ordering in the page event loop; script errors recorded with
  stack frames while later scripts run; skipped unsupported script types;
  missing subresource errors; subresource limit; HTML diagnostics; malformed
  document decode errors.
- No test depends on the public internet. The example
  `cargo run --example fetch_url -- https://example.com/` was run manually on
  the build VM against the real network and returned HTTP 200 (577 bytes,
  27.5 ms total including TLS) using the system trust store; this manual check
  is not part of the automated test suite.
- Benchmarks: `cargo bench --bench phase7` on the build VM (AMD Ryzen 7
  3800X, 2 logical CPUs, rustc 1.100.1, release/bench profile, 2026-12-16):
  request build median **54.3 ns/request**; Content-Length response parse
  **1.93 µs/response**; chunked response parse **1.47 µs/response**; gzip
  decode **9.49 µs** for 76 → 2564 bytes (**270.1 MB/s**); deflate decode
  **10.69 µs** for 64 → 2564 bytes (**239.8 MB/s**); loopback HTTP GET on one
  reused keep-alive connection **22.32 µs/request**. Method and full conditions
  are in [PERFORMANCE.md](../PERFORMANCE.md).

## 10. Known gaps

See [KNOWN_GAPS.md](../KNOWN_GAPS.md) section 12 for the full Phase 7 gap
table: no HTTP/2 or HTTP/3, no streaming request/response API or cancellation,
no proxy/authentication/HTTP cache disk storage, no WHATWG URL conformance or
IDNA, no DNS cache/timeout, no public suffix list or SameSite cross-site
enforcement, no persistence for cookies/cache, no HTTP cache invalidation on
unsafe methods, no Brotli/Zstandard, no revocation/CT/ECH/PQ TLS, no loader
parallelism/priority/defer/async/module/import/image/font support, no
same-origin/CORS/CSP/mixed-content enforcement, no fuzzing or WPT/Fetch
conformance suite, and no browser/render integration. No conformance or
modern-site compatibility claim is made.

## 11. Phase 9 networking update (2026-12-16)

- Cookies: `CookieContext` (schemeful `Site` initiator + top-level safe
  navigation) drives SameSite Strict/Lax/None selection in `Client::request`
  and across redirects; subresources use `CookieContext::subresource(doc_url)`
  and link clicks pass an initiating-document context. Public Suffix List data
  (`site.rs`, vendored MPL-2.0 snapshot) backs `public_suffix`,
  `registrable_domain`, `Site`, and public-suffix `Domain` rejection; IP-host
  Domain rejection and `__Secure-`/`__Host-` prefix rules are enforced.
- Cache privacy: requests carrying cookies (header or jar) skip cache lookup
  and storage; responses with `Set-Cookie` are not stored; cached headers are
  sanitized and 304 revalidation excludes `Set-Cookie`. `Request::omit_cookies`
  supports anonymous CORS fetches.
- Framing/URL/request hardening: checked chunk-size addition, shared 1xx and
  trailer budgets, bodyless TE/CL validation, join query/fragment validation,
  real IPv6 parsing via `Ipv6Addr`, and request encoder rejection of
  caller `Transfer-Encoding`/hop-by-hop headers/mismatched Host or
  Content-Length/non-ASCII header values.
- Exports add `CookieContext`, `Request::omit_cookies`, `Request::send_cookies`,
  and `vanta_network::site` helpers. HTTP/2/3, async, persistent cookies/cache,
  and partition-key cache remain out of scope. Security policy (CSP/CORS/mixed
  content) lives in the new `vanta-security` crate, not here.
