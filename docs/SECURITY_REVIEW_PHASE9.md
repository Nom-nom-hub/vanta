# VANTA Phase 9 security and threat-model review

Date: 2026-12-16
Scope: current `main` code (Phases 1–8, commit `d874730`) before Phase 9 changes.
Method: manual code review of every crate at the current tree, searching for
trust-boundary checks, panic/overflow paths, unbounded resource use, policy
gaps, and unsafe/FFI. No exploit or test was executed for this review; line
references are code evidence from the current tree. This report changes no
engine code.

## 1. Executive summary

VANTA's first-party code is memory-safe Rust (`#![forbid(unsafe_code)]` on
all 14 first-party crate/binary roots, no first-party `unsafe`), TLS
verification is enabled without an insecure switch, SQL uses bound parameters,
SQLite corruption is fail-closed, and PNG/DEFLATE decoding has explicit
bounds checks. The biggest risks are not memory corruption in first-party
parsers; they are:

1. **Availability against hostile pages:** JavaScript execution has no time or
   instruction budget, and recursive layout has no DOM depth guard. A page
   can hang or abort the single browser process.
2. **HTTP body parsing arithmetic:** chunked framing has unchecked
   `usize` addition on an attacker-controlled 64-bit chunk size.
3. **Missing browser security policy layer:** there is no SameSite request
   context, public-suffix check, cookie prefix enforcement, CSP, CORS,
   mixed-content policy, secure-context rule, or origin-keyed web storage.
4. **Cache/cookie isolation:** the HTTP cache ignores cookie state and caches
   `Set-Cookie`/personalized responses; cookies are shared by one client
   without SameSite enforcement.
5. **Local profile privacy:** the SQLite profile and parent directory are
   created with default OS permissions (typically world-readable), not
   `0600`/`0700`.
6. **No sandbox/site isolation:** all tabs share one process, one network
   worker client/cookie jar/cache, and one UI thread with DOM/JS/SQLite.

There is no active cross-site scripting execution of inline event handler
attributes (not implemented), no JS network API, no file/process API exposed
to scripts, and no first-party unsafe code. Those are real, limited controls.
They do not replace Phase 9 policy or sandboxing.

## 2. Findings

Severity uses: critical = memory corruption/remote escape; high = security
bypass or easy process-wide denial of service; medium = policy/privacy flaw
requiring conditions or missing required control; low = hardening/correctness
with limited impact on its own.

| ID | Severity | Subsystem | Finding | Status |
| --- | --- | --- | --- | --- |
| F-01 | High | JavaScript | No execution budget or interrupt: `while(true){}` freezes the UI/load forever | Fixed (step budget + console/array bounds; tests) |
| F-02 | High | Layout/HTML | Recursive layout with no DOM depth cap; deeply nested HTML can stack-overflow abort | Fixed (typed layout depth limit 256) |
| F-03 | High | HTTP | Chunk-size unchecked addition can panic in debug or wrap in release | Fixed (checked addition) |
| F-04 | High | Cookies | SameSite is parsed/stored but never enforced on requests | Fixed (CookieContext subresource + link navigation; tests) |
| F-05 | High | Cookies | Public-suffix check only rejects single-label domains; `Domain=co.uk` accepted | Fixed (vendored PSL; tests) |
| F-06 | Medium | Cookies | `__Host-`/`__Secure-` cookie prefix rules are not enforced | Fixed (prefix checks; tests) |
| F-07 | Medium | Loader/JS | No Content-Security-Policy parser or enforcement | Fixed for documented subset (headers/meta, scripts/styles; tests) |
| F-08 | Medium | Loader/JS | No same-origin/CORS enforcement; loader fetches any subresource URL | Fixed for loader/crossorigin/CORS engine; no JS fetch/XHR yet |
| F-09 | Medium | Loader/Network | No mixed-content blocking or secure-context rules | Fixed (active mixed content, upgrade, `isSecureContext`; tests) |
| F-10 | Medium | Network cache | Cache ignores Cookie state and stores/returns `Set-Cookie` headers | Fixed (cookie bypass, no Set-Cookie storage/replay; tests) |
| F-11 | Medium | Storage | Profile dir/DB created with default (world-readable) permissions | Fixed (0700/0600; tests) |
| F-12 | Medium | JS availability | Array methods use a 10M length cap and insertion-sort; easy UI freeze/huge allocation | Fixed (bounded arrays, merge sort; tests) |
| F-13 | Low/Medium | HTTP | Chunked trailer count/byte limit is reset per line | Fixed (shared trailer budget) |
| F-14 | Low/Medium | HTTP | 1xx informational head byte limit resets per response | Fixed (shared 1xx byte budget) |
| F-15 | Low | HTTP | HEAD/204/304 framing headers are not validated for reuse safety | Fixed (bodyless TE/CL validation) |
| F-16 | Low | URL | `Url::join` does not validate query/fragment; invalid parse fragments silently dropped | Fixed (join validation, fragment parse) |
| F-17 | Low | URL | IPv6 literal validation is character-class only | Fixed (`Ipv6Addr` parsing) |
| F-18 | Low | HTTP | Request encoder trusts caller-set Host/CL/TE; non-ASCII header values accepted | Fixed (reject mismatch/hop-by-hop/non-ASCII) |
| F-19 | Low | TLS | One unusable system trust certificate disables the whole system store | Residual hardening (kept fail-closed, documented) |
| F-20 | Info | Browser | No origin-keyed web storage; `localStorage`/`sessionStorage` absent | Fixed for localStorage/sessionStorage (SQLite v2; tests) |
| F-21 | Info | Browser | Title/address display and chrome isolation review | Verified control (unchanged) |
| F-22 | Info | All | No sandbox, site isolation, or process isolation | Explicitly documented gap; not delivered |

### F-01 — JavaScript has no execution budget

- Evidence: `crates/vanta-js/src/eval.rs:364-506` (while/do/for/for-of loops
  call `eval_expr`/`exec_stmt` with no step/time check); `grep` finds no
  `Instant`, deadline, fuel, or step counter in `vanta-js`. The only runtime
  limits are call depth 256, microtask checkpoint 10,000, and timer tasks
  10,000 in `crates/vanta-js/src/runtime.rs:207-210`; `run_event_loop` caps
  tasks, not instructions inside one script/timer callback.
- Attack: any page `<script>while(true){}</script>` (or a loop of DOM writes,
  `console.log` in a loop, etc.) blocks the browser UI thread and the loader
  forever. There is no cancel/stop button in the Phase 8 shell; closing the
  window cannot be processed while the loop runs. Even on the headless tool,
  a real page can hang the process until externally killed.
- Impact: persistent denial of service of the whole browser process; a page
  can also grow `console` entries without bound (`runtime.rs:269-271`) and
  mutate DOM/cache memory until OOM.
- Fix: add a deterministic execution-step budget (and/or wall-clock deadline)
  checked in every loop/statement/expression entry and native loop; return a
  typed `JsError`/`PageError::Script` when exceeded. Add host interrupt/deadline
  hook to `Runtime` and enforce over both page script execution and timer
  callbacks. Cap console entry count/total bytes and record dropped count.
  Regression tests with infinite loops and large loops.

### F-02 — Recursive layout on unbounded DOM depth

- Evidence: HTML permits up to 1,000,000 nodes and has no nesting-depth cap
  (`crates/vanta-html/src/errors.rs:247-248`); layout recurses
  `layout_box_at` (`crates/vanta-layout/src/engine.rs:254`) ->
  `layout_block_contents` (`engine.rs:391-438`) -> `layout_box_at` again.
  Flex layout also recurses (`crates/vanta-layout/src/flex.rs:338,568-581`).
  `grep -RIn "depth" crates/vanta-layout/src` finds only the snapshot printer.
- Attack: HTML with tens of thousands of nested `<div>` elements (well below
  the 8 MiB body and 1M node limits) causes style computation to finish
  (iterative stack in `vanta-style/src/style.rs:328-380`), then layout
  overflows the thread stack and aborts the process (`SIGSEGV`/stack abort).
  CSS selectors also recurse per compound (`vanta-css/src/selectors.rs:878-922`)
  bounded only by selector parse depth 32, and layout/flex recursion is not
  bounded at all.
- Impact: process abort by a remote page; no graceful error. On the UI thread
  this kills the whole browser, including unrelated tabs.
- Fix: enforce an explicit layout recursion depth limit in
  `layout_box_at`/flex/inline recursion and return a typed `LayoutError`
  (`DepthLimitExceeded`) or convert to an iterative work stack; add a parser
  DOM nesting cap or style/layout pass that rejects excess depth with a
  diagnostic. Add a regression test with 10k nested elements that must fail
  cleanly without abort.

### F-03 — Chunk-size addition overflow in HTTP chunked parser

- Evidence: `crates/vanta-network/src/http.rs:646-648` parses up to 16 hex
  digits into `usize`; on 64-bit that accepts up to `usize::MAX`. At line 668:
  `if body.len() + size > limits.max_body_bytes` and line 675:
  `body.resize(start + size, 0)`. Neither uses `checked_add`.
- Attack: server sends a valid first chunk (so `body.len() > 0`), then a chunk
  size line `ffffffffffffffff\r\n` (`usize::MAX`) within the 16-digit cap.
  In debug builds (`cargo test`, dev builds) `body.len() + usize::MAX` panics
  in the network worker thread; in release it wraps to a small value if
  `body.len() > 0` (e.g. 1 + usize::MAX = 0), passes the limit check, then
  `body.resize(usize::MAX, 0)` aborts on capacity overflow/OOM or panics.
  A chunk of `size = usize::MAX - body.len()` can also wrap the limit check.
- Impact: remote crash of the navigation worker (debug panic) or abort/OOM
  (release), violating "untrusted input never panics". With a future isolate
  design this would be a renderer/network worker crash; today it kills the
  worker/process.
- Fix: use `size.checked_add(body.len())` / compare `size >
  limits.max_body_bytes.saturating_sub(body.len())` BEFORE allocation; reject
  sizes exceeding `max_body_bytes` immediately. Add unit tests for
  `ffffffffffffffff` after a non-empty chunk and exact-limit edges.

### F-04 — SameSite is stored but never enforced

- Evidence: `crates/vanta-network/src/cookie.rs:88-105` (`cookies_for_url`)
  filters only by expiry, HttpOnly, Secure, domain, and path; `same_site` is
  never read. `Client::request` at `client.rs:448-452` always sends
  `cookie_header(&url, true)` with no initiator site or top-level-navigation
  context. Redirects (`client.rs:459-520`) recompute cookies per URL, also
  with no site context.
- Attack: a page on `attacker.example` loads/requests a cross-site
  subresource or navigates/fetches a target that has `SameSite=Strict` or
  `Lax` cookies. All matching non-expired cookies are attached, defeating
  SameSite CSRF isolation. When JS fetch/XHR is added, a cross-origin `fetch`
  would send Strict/Lax cookies unless this is fixed first. Redirect chains
  and cross-origin subresources have the same issue.
- Impact: CSRF/tracking protection promised by SameSite is absent; cookies
  leak to cross-site requests (subject to domain matching). Phase 7 explicitly
  deferred this; Phase 9 requires it.
- Fix: introduce a request cookie context (`initiator site`, `top-level
  navigation`, `safe method`). Filter cookies: `SameSite=None` always allowed
  (Secure enforced); `SameSite=Strict` only if same-site (schemeful
  registrable-domain comparison); `SameSite=Lax` same-site or top-level
  safe-method navigation; default unspecified = Lax. Pass the document's
  site into loader subresource fetches and navigation; add local-server tests
  for same-site vs cross-site (`127.0.0.1` vs `localhost` or distinct
  registrable domains via unit-level cookie tests) and top-level Lax.

### F-05 — No public suffix check for cookies

- Evidence: `cookie.rs:182-194`: after `host_matches_domain`, the only
  suffix-like check is `if !candidate.contains('.') && candidate != url.host`.
  A two-label public suffix such as `co.uk`, `com.au`, `github.io` passes.
  `host_matches_domain` (`cookie.rs:355-365`) accepts any parent suffix.
- Attack: `evil.co.uk` sends `Set-Cookie: sid=...; Domain=co.uk`. The cookie
  is stored with domain `co.uk` and sent to `bank.co.uk`, `victim.co.uk`, etc.
  This is classic supercookie/session fixation across unrelated registrable
  sites, restoring a domain-wide cookie scope that public suffix rules forbid.
  It also affects `Domain=localhost`/IP behavior inconsistently (single-label
  equal-to-host accepted; IP addresses should reject Domain attributes).
- Impact: cross-site cookie injection and session fixation across public
  suffixes; privacy leak/tracking across sites.
- Fix: embed a PSL snapshot (or first-party suffix table with wildcard and
  exception rules), compute registrable domain; reject `Domain` equal to a
  public suffix, reject `Domain` for IP literals and for hosts without a
  registrable domain, and accept domain cookies only when candidate is a
  suffix of host and host's registrable domain matches candidate. Add tests
  for `co.uk`, `github.io`, `example.com`, IP, localhost, and wildcard rules.

### F-06 — Cookie prefix rules not enforced

- Evidence: `cookie.rs:144-287` validates name syntax only via
  `is_cookie_name`; no checks for `__Secure-` or `__Host-`.
- Attack: an HTTP response (or a subdomain) can set
  `__Secure-session=...` without `Secure`, or set `__Host-session=...` with a
  `Domain` attribute / non-`/` Path` / without `Secure`. This enables cookie
  tossing/fixation where the application trusts those prefix invariants.
- Impact: security-attributable prefixes are advisory only.
- Fix: implement RFC 6265bis prefix rules: `__Secure-` requires `Secure` + HTTPS
  origin; `__Host-` requires `Secure`, no `Domain` attribute (host-only), and
  `Path=/`. Reject and report failed sets; add tests.

### F-07 — Content-Security-Policy absent

- Evidence: grep across `vanta-loader`, `vanta-browser`, `vanta-network`, and
  `vanta-js` finds no CSP parser/enforcer/header read. The loader at
  `crates/vanta-loader/src/prefetch.rs` and `assemble_page` runs every inline
  and external script and parses every stylesheet unconditionally (subject to
  `execute_scripts`/`load_stylesheets` options only). `docs/specs/10-security.md:124-136`
  lists CSP as planned; no code enforces it.
- Attack: an injected HTML fragment or page markup can run inline scripts and
  load external scripts/styles from any URL regardless of a site's
  `Content-Security-Policy: script-src 'self'` / nonce policy. A site relying
  on CSP for XSS mitigation gets no protection from VANTA.
- Impact: no CSP defense-in-depth; violates Phase 9 requirement "CSP parser
  and enforcement for script-src and the common directives".
- Fix (implementation points): create a first-party CSP module (policy list
  parse; `default-src`/`script-src`/`style-src`/`img-src`/`connect-src`/
  `font-src`/`frame-src`/`object-src`/`base-uri`/`form-action`/
  `upgrade-insecure-requests`/`block-all-mixed-content`; source-list match for
  `'self'`, `'none'`, schemes, hosts/ports/paths, wildcard, nonce; report
  unsupported hash/strict-dynamic constructs honestly). Parse all
  `Content-Security-Policy` response headers (and optionally `<meta>`), pass
  the policy through `FetchedDocument`/`PreparedDocument`, and check every
  inline/external script and stylesheet before fetch/execute. Emit typed
  `PageError::CspViolation` and log a clear violation line to the console
  (add public console-write API in `vanta-js`). Test `script-src 'none'`,
  `'self'` vs cross-origin, nonce match/mismatch, inline blocked/allowed,
  multiple policies, and violation console/typed errors.

### F-08 — No same-origin policy or CORS enforcement

- Evidence: grep finds no `Origin` request header, no
  `Access-Control-Allow-Origin`/preflight handling anywhere in
  `vanta-loader`/`vanta-network`/`vanta-js`. `plan_resources`
  (`crates/vanta-loader/src/prefetch.rs:261-361`) resolves any `href`/`src`
  with `final_url.join` and adds it to `plan.fetches`; `fetch_resources`
  (`vanta-loader/src/lib.rs:298-340`) calls `client.get` with no mode or origin
  header. There is no JS `fetch`/`XMLHttpRequest` API (grep confirms absent), so
  there is no script-facing network surface to bypass yet.
- Attack/impact: classic cross-origin `<script src>` and `<link rel=stylesheet>`
  loading without `crossorigin` is intentionally no-cors on the web, but the
  engine has no concept of `crossorigin`, CORS mode, preflight, or
  `Access-Control-Allow-Origin`; any future JS network call or credential-mode
  subresource would have no central check. Data exfiltration via CSS/script
  error timing or cross-origin reads is unmitigated once fetch/XHR or richer
  resource APIs exist; currently no document DOM from another origin can be
  read because there are no frames/iframes or JS fetch. This must not be
  silently ignored: enforce it where resources are requested.
- Fix: add a first-party security crate/module with origin equality
  (`scheme/host/port`), request modes (`no-cors`, `cors`, `same-origin`), and
  credentials mode. In the loader: same-origin always allowed; no-cors classic
  script/style allowed but never exposed to script beyond execution; resources
  with `crossorigin` attribute use CORS mode, send `Origin`, require matching
  `Access-Control-Allow-Origin` (exact origin or `*` without credentials) and
  `Access-Control-Allow-Credentials` when credentials included. Implement
  preflight (`OPTIONS` + `Access-Control-Request-Method/Headers`) in the
  network layer for non-simple future fetch/XHR; add tests with local servers.
  Document that JS fetch/XHR are not implemented yet and must use this layer
  when added (do not add a bypass).

### F-09 — Mixed content and secure-context rules absent

- Evidence: no scheme check between document and subresource in
  `plan_resources`/`fetch_resources`; no `is_secure_context` or
  `upgrade-insecure-requests` handling; no `IsSecureContext` JS global; no
  HSTS. `Url::join` happily resolves `http://` from an `https://` document.
  Client redirect following (`client.rs:470-520`) allows `https://` ->
  `http://` downgrade.
- Attack: an HTTPS page can include an HTTP script (active mixed content) or
  HTTP stylesheet; a network attacker can inject script on an HTTPS document
  via the blocked-content gap. No secure-context rule prevents future
  powerful APIs from running on insecure origins.
- Impact: mixed-content script injection/downgrade; Phase 9 requirement not
  met.
- Fix: implement `is_potentially_trustworthy`/`is_secure_context` (HTTPS and
  loopback `localhost`/`127.0.0.1`/`[::1]` per documented policy), block
  active mixed content (scripts, styles if treated active, future fetch/XHR,
  frames), optionally block/upgrade passive mixed content, and honor CSP
  `upgrade-insecure-requests` and `block-all-mixed-content`. For HTTPS
  redirects to HTTP, either return a typed policy error or surface an explicit
  insecure-navigation error (never silently downgrade). Use same policy in
  loader resource plan and future JS fetch; tests with local HTTPS+HTTP.

### F-10 — HTTP cache ignores Cookie state and stores Set-Cookie

- Evidence: cache key is URL + `Vary` keys only (`cache.rs:184-192`,
  `231-244`); lookup ignores request `Cookie` unless the server listed it in
  `Vary` (`client.rs:413-428`). `Client::request` stores responses with
  `Set-Cookie` headers intact (`sanitized = wire.headers().clone()`, only
  Content-Encoding/Length adjusted at `client.rs:511-522`) and does not exclude
  requests carrying `Cookie` from caching (`client.rs:507-512` only excludes
  `Authorization`). Cached headers are returned verbatim on a hit
  (`client.rs:415-428`), including `Set-Cookie`.
- Attack: a site returns a personalized page (account data) with
  `Cache-Control: private, max-age=...` and no `Vary: Cookie`, or sets a
  session cookie with `Set-Cookie` in a cacheable response. After logout/login
  or cookie change, the same client serves the previous cached body/headers;
  cached `Set-Cookie` headers are returned to callers as if fresh (not re-stored
  but exposed). A shared-cache assumption (`private` is per-client) is still
  unsafe inside one profile with multiple identities/sessions.
- Impact: cross-account data leakage within a profile; cookie header
  exposure; incorrect cache semantics.
- Fix: never store responses with `Set-Cookie` unless explicitly safe, or
  strip `Set-Cookie` from cached headers and key/vary by Cookie (or bypass
  cache when request carries Cookie unless response has explicit `public` and
  correct `Vary`); invalidate cache entries for URL on unsafe methods and 401/403
  responses. Add tests for cookie-dependent cache isolation and Set-Cookie
  stripping.

### F-11 — Profile permissions are default/umask

- Evidence: `ProfileDb::open` calls `std::fs::create_dir_all(parent)` and
  `Connection::open(path)` (`crates/vanta-storage/src/lib.rs:125-138`) with no
  explicit permission mode. On a typical Unix umask 022 this creates the
  profile directory 0755 and the SQLite file 0644 (plus `-wal`/`-shm` or
  journal files). History URLs/titles and session tabs are stored in plaintext.
  `docs/specs/08-storage.md` relies on OS file permissions.
- Attack: another local user on the same machine can read
  `~/.local/share/vanta/profile.sqlite3`, harvesting browsing history and open
  session URLs. A local attacker with write access (if umask permits) could
  modify the profile; integrity check catches some corruption but not valid
  SQLite changes to history/session rows.
- Impact: privacy breach / local profile tampering on shared systems.
- Fix: on Unix create/open profile directory with 0700 and DB file with 0600
  (using `std::os::unix::fs::DirBuilderExt`/`OpenOptionsExt`, still safe Rust),
  tighten existing files where possible, and document Windows ACL guidance.
  Avoid following unexpected symlinks for profile files if feasible; treat
  profile path as trusted caller input today. Add a permissions test on Unix.

### F-12 — Array method resource exhaustion and quadratic sort

- Evidence: `array_length` (`crates/vanta-js/src/builtins.rs:548-555`) clamps
  to 10,000,000 elements; `map` allocates `Vec::with_capacity(length)`
  (`builtins.rs:882-893`), `sort` does the same and then insertion sort
  (`builtins.rs:1040-1079`), which is O(n²) comparisons and O(n²) moves for
  nearly any input length, with `Vec::insert` shifting each time. `join`/
  `toString`/`shift`/`reverse`/`forEach` loop up to 10M properties.
- Attack: `var a = []; for (var i=0;i<200000;i++) a.push(i); a.sort();` or
  `Array.prototype.sort.call({length: 10000000})` triggers enormous CPU and
  allocations. `new Array(4294967295)` creates a sparse object, and
  `Array.prototype.join.call({length: 10000000})` loops 10M times. Combined
  with F-01's lack of a budget, one small script hangs/OOMs the browser.
- Impact: UI freeze/OOM; easy with a few lines of page JS.
- Fix: much lower documented array/string length caps, reject lengths above a
  safe element/property budget for dense operations, and replace insertion
  sort with an O(n log n) merge/heap sort that is stable and reports callback
  errors (or cap sortable length and fail with `RangeError`). Add operation
  budget from F-01. Regression tests for large sparse arrays/objects.

### F-13 — Chunked trailer limit reset per line

- Evidence: `crates/vanta-network/src/http.rs:649-666`: inside the trailer
  loop, `let mut trailer_total = 0usize;` is re-created for every trailer line
  and passed as the total counter to `read_line_limited`, and `total_lines`
  only counts chunk-size lines (`total_lines += 1` at line 630, not trailers).
  Header count/head-byte limit is therefore per-line (16 KiB), not cumulative.
- Attack: server sends a zero-size chunk followed by an unlimited stream of
  16 KiB trailer lines until the client deadline/timeout. This bypasses the
  documented head/trailer bounds and burns worker CPU/bandwidth for up to the
  30 s overall deadline (per hop; redirects can extend).
- Impact: bandwidth/CPU DoS bounded in time but not by configured byte/count
  limits; protocol limit bypass.
- Fix: track cumulative trailer bytes and trailer line count across the
  whole trailer section (reuse `limits.max_head_bytes` and `max_headers` or
  dedicated trailer limits), reject when exceeded; add unit test.

### F-14 — 1xx head byte limit resets per response

- Evidence: `http.rs:415-417`: `let mut total = 0usize;` is inside the
  informational-response loop; `skipped` caps responses at 4 extra
  (`skipped > 4`, so up to 5 total heads). Each 1xx response can therefore
  consume `max_head_bytes` (64 KiB) and `max_headers` (100) independently.
- Attack: server sends four large 1xx heads plus final response, consuming up
  to ~320 KiB/500 headers instead of the configured 64 KiB/100. Bounded and
  low impact, but violates documented `max_head_bytes` semantics.
- Fix: move the byte/header budget outside the loop (or explicitly document
  a multiplier and cap headers across skipped responses).

### F-15 — HEAD/204/304 body framing not validated

- Evidence: `http.rs:519, 535-539`: `no_body_status` sets `body_bytes =
  Vec::new()` before inspecting `Transfer-Encoding`/`Content-Length`, and
  `keep_alive` remains true for HTTP/1.1 unless `Connection: close`.
- Attack/risk: a malformed/malicious HEAD/204/304 response carrying chunked or
  Content-Length headers and extra body bytes is accepted, with no body read.
  If the extra bytes arrive after the header read (not already in `BufReader`),
  the connection is pooled (`client.rs:673`) and the next response starts by
  reading stale body bytes as an HTTP status line; if already buffered, it is
  not pooled. This is a response-desync/smuggling hazard on a reused connection
  and can poison subsequent requests to the same authority. HEAD body bytes
  are less severe because HEAD responses normally have CL describing the GET
  body, but TE on HEAD/204 and conflicting framing should be rejected and the
  connection not reused when framing is suspicious. 304 CL can be legitimate
  (would-be 200 length), so do not reject all CL on 304; but ensure no body
  bytes are present and close on malformed TE/CL conflicts.
- Impact: cache/response mixing from a malicious or buggy server; limited to
  connections to that server.
- Fix: validate conflicting TE+CL and TE rules for all statuses; for 204/1xx
  reject TE and non-zero CL; for HEAD accept CL representation length but
  reject TE unless it is a valid description; for 304 validate framing per
  RFC; do not pool connections for no-body responses when a body could have
  been framed (or drain/close test). Add parser tests with buffered/pipelined
  bytes.

### F-16 — URL join query/fragment validation gap; invalid parse fragment dropped

- Evidence: `Url::parse` validates query and tries fragment, but if fragment
  validation fails it silently converts the fragment to `String::new()`
  (`url.rs:139-148`) instead of returning an error on malformed URL.
  `Url::join` (`url.rs:271-294`) sets `out.fragment` and `out.query` directly
  from `reference` without calling `validate_component` for query/fragment;
  only `validate_path` is called. `remove_dot_segments` (`url.rs:434-459`)
  also collapses multiple slashes (`split('/')` drops empty segments), unlike
  WHATWG/HTTP path semantics (`//a` becomes `/a`).
- Attack/impact: `base.join("/x?a=b c")` returns a URL whose serialized form
  contains a space/control character; `encode_request` later rejects spaces
  (`http.rs:288-294`) so request splitting is blocked, but the API invariant
  "path/query contain no spaces/controls" is broken and callers/cache/security
  policy comparisons can disagree with wire behavior. Silently dropping an
  invalid fragment masks malformed input instead of reporting it. Double-slash
  path collapsing can change security/path semantics on servers that treat
  `//` specially.
- Fix: validate query and fragment in `join` exactly like `parse`; return
  typed error instead of silently dropping an invalid fragment; follow path
  segment removal that preserves empty segments per the documented URL subset
  (or document the subset difference explicitly and test it). Add tests for
  spaces/controls in joined query/fragment and double-slash paths.

### F-17 — IPv6 host validation is syntactic only

- Evidence: `url.rs:322-348`: bracket IPv6 host accepts any string containing
  `:` made only of ASCII hex digits, `:`, or `.`; it does not parse/canonicalize
  an IPv6 address. Values such as `[:::]`, `[1:2:3]`, `[1::2::3]`, or
  `[::::1]` are accepted as URL hosts. Port parsing also permits IPv6-looking
  unbracketed text? (authority with multiple `:` gets rejected by
  `port.contains(':')` if no brackets; bracketed path handled).
- Attack/impact: malformed hosts reach `ToSocketAddrs` with inconsistent
  parsing/error classes; downstream code or caches may normalize differently
  than other consumers (URL confusion). No direct memory safety issue; host
  parser must be strict at the boundary for origin comparisons and
  public-suffix/loopback policy.
- Fix: parse bracketed hosts with `std::net::Ipv6Addr::from_str`, store the
  canonical form (http::uri semantics), reject IPvFuture/zone IDs (unless
  explicitly supported), and test invalid literals plus canonical
  `[0:0:0:0:0:0:0:1]` vs `[::1]` equality for same-origin/trustworthy checks.

### F-18 — Request encoder relies on trusted caller headers

- Evidence: `http.rs:281-324`: `encode_request` adds `Content-Length` only
  when caller did not supply it or `Transfer-Encoding`; it does not reject a
  caller-supplied `Content-Length` that disagrees with `body.len()`, does not
  strip/validate caller `Transfer-Encoding` (though `Request` body framing is
  Content-Length only), and permits `Host` header overriding the URL's host
  header (`headers.contains("Host")`). `Headers::append`/`validate_header_value`
  (`http.rs:202-213`) reject control chars but accept non-ASCII UTF-8 bytes
  (e.g. `é`) in values, despite the spec saying obs-text is rejected.
- Attack/impact: no web/JS API can set arbitrary request headers today; this is
  a public Rust API and future fetch/XHR plumbing must not forward
  script-controlled headers into this path without validation. If a caller
  supplies conflicting CL/TE or wrong Host, the request can smuggle/confuse
  origins (Host header mismatch) or be rejected by servers unpredictably.
- Fix: reject caller-supplied `Content-Length` unless it equals body length,
  reject `Transfer-Encoding` on requests (or implement chunked request encoding
  deliberately), require `Host` match or ignore caller Host, reject hop-by-hop
  headers in normal requests, and reject bytes >= 0x80 in header values (or
  restrict to visible ASCII + HTAB). Add tests.

### F-19 — One malformed system certificate disables HTTPS

- Evidence: `tls.rs:102-138`: if `loaded.errors` is non-empty OR `rejected > 0`
  (a single cert rejected by `RootCertStore::add`), `system_trust_store`
  returns a `TrustStore` error. This is fail-closed, not a verification bypass,
  but on systems with one malformed/unrelated CA file, all HTTPS fails until
  the OS store is fixed.
- Impact: availability/robustness issue and easy denial of browsing if a local
  low-privileged process can add a malformed cert to the user store; verify
  whether that is possible per OS.
- Recommendation: keep failing closed on store load errors/empty store, but
  consider skipping individually malformed certs while recording a diagnostic
  (or expose detailed error), with tests proving a valid CA still verifies and
  invalid certs never weaken validation. Do not add any bypass.

### F-20 — Origin-keyed web storage absent

- Evidence: `vanta-storage` has only `history` and `session_tabs`
  (`crates/vanta-storage/src/lib.rs:414-431`); `vanta-js` has no
  `localStorage`/`sessionStorage` (grep finds none); `BrowserSession` has no
  per-origin storage partition. Phase 8 explicitly limited persistence to
  history/session tabs.
- Impact: Phase 9 requirement "origin-keyed storage" is not implemented; pages
  using localStorage/sessionStorage currently get `ReferenceError` (caught as
  script errors), and future storage must be keyed by canonical origin
  (`scheme://host:port`) with per-origin quotas and clearing semantics, not a
  single profile-wide map. Do not store one origin's values under another's key
  or expose HttpOnly cookies to script.
- Fix: add origin-keyed web storage in storage schema/API (scope rows by
  canonical origin; session storage in memory per tab/session), add JS
  `localStorage`/`sessionStorage` bound to the document origin with quota and
  type validation; verify cross-origin isolation and opaque/error cases in
  tests.

### F-21 — Trusted chrome/error UI review (verified control)

- Verified: page commands are emitted inside a `PushClip` of the content
  viewport after all chrome commands (`crates/vanta-browser/src/compose.rs:67-105`,
  `draw_page` translates page coordinates and preserves balanced clips);
  error pages are trusted text/fills (`compose.rs:271-317`) and error messages
  are wrapped/clipped inside the content viewport. Tab titles/address text are
  placed in fixed chrome rectangles with `fit_text`/clipping and drawn as
  text commands; page HTML cannot emit arbitrary `DrawCommand`s outside its
  display list or inject chrome labels.
- Residual risk: page-controlled `document.title` is shown in the tab strip
  and (via app) window title; a malicious page can choose a deceptive title
  (classic tabnabbing/deception), though the address bar remains URL-derived.
  Long titles/URLs are clipped, not overflowing into adjacent controls. No
  HTML/markup rendering of URL/title in chrome. Test evidence exists in
  `tests/browser_phase8.rs`; full visual check was impossible on this
  display-less VM (phase 8 note).

### F-22 — Sandboxing and isolation statement (not defended yet)

Current boundaries:

- **Single OS process** for browser shell, all tabs, DOM, JS, style, layout,
  SQLite profile, and chrome. The only thread boundary is one navigation
  worker (`crates/vanta-browser/src/navigation.rs`) that owns `vanta-network::
  Client` (TLS/TCP, cookie jar, cache) and exchanges only `Send` data
  (`FetchedDocument`, `ResourceOutcome`) with the UI thread via channels. The
  UI thread owns `Document`/`Runtime`/`ProfileDb`/chrome state. There is no
  OS-level sandbox (seccomp, namespaces, AppContainer, Seatbelt), no renderer
  process, no per-site process, and no IPC broker.
- **What a compromised page can reach today:** all memory of the browser
  process (including other tabs' DOM/state, the shared cookie jar/cache in the
  navigation worker client, and profile data via the shared UI process);
  arbitrary network requests only through loader-controlled resource fetches
  (scripts/stylesheets at load; no JS fetch/XHR API yet), and navigations via
  link activation. No direct filesystem, process, clipboard, font/image
  decoder loading (images are not fetched by the shell), or native API is
  exposed to JS. Page JS runs on the UI thread and can hang/kill the process
  via F-01/F-02/F-12.
- **What is not defended:** cross-origin cookies/data, CSP, CORS, mixed
  content, secure context, origin-keyed web storage, site isolation, process
  sandboxing, renderer/GPU separation, memory/CPU quotas per tab/page. Native
  dependencies (`rusqlite`/bundled SQLite C, `ring`/rustls, `wgpu`/`winit`)
  run in the same process; memory-safety bugs in those dependencies would
  bypass VANTA's safe-Rust guarantees. Recommendation: state clearly in docs
  that Phase 9 does not deliver OS sandboxing or site-isolated processes;
  prioritize logical policies (F-04..F-11) and execution limits first, and add
  process isolation only with a separate design/ADR and security review.

## 3. Verified controls (code evidence)

- **Memory safety:** every first-party crate root has `#![forbid(unsafe_code)]`
  (`vanta-core`, `vanta-dom`, `vanta-html`, `vanta-css`, `vanta-style`,
  `vanta-layout`, `vanta-renderer`, `vanta-js`, `vanta-network`,
  `vanta-loader`, `vanta-storage`, `vanta-browser`, `vanta-app`, root
  `src/lib.rs`); grep finds no first-party `unsafe` blocks or `Command::new`.
- **TLS verification:** `tls.rs` builds rustls with roots only, no
  `dangerous()`/custom verifier; `system_trust_store` fails closed on load
  error/empty store; ALPN fixed to `http/1.1`; hostname/IP verification by
  rustls; `tests/tls_phase7.rs` includes a source-scan guard for insecure
  APIs. No CLI/env bypass exists in `vanta-app`.
- **Redirect credential handling:** `client.rs:459-520` strips `Cookie`,
  `Host`, conditionals every hop and strips `Authorization` and
  `Proxy-Authorization` on cross-origin redirects; `Location` scheme restricted
  to http/https via `Url::join`.
- **HTTP request/response bounds:** header name/value CRLF and control
  validation (`http.rs:171-213`); request target control validation
  (`http.rs:288-294`); header line/head/header-count caps; conflicting
  Content-Length rejected (`http.rs:562-577`); TE+CL and stacked TE rejected
  (`http.rs:539-561`); body cap checked before allocation for CL; chunk line
  length and line-count caps; `BufReader`-backed head reading; 1xx count cap
  and 101 rejected; bare LF and invalid UTF-8 rejected by `trim_crlf`.
- **URL subset:** only http/https (`url.rs:78-120`); length cap 16 KiB;
  userinfo/backslash in authority/non-ASCII host rejected; port 1–65535;
  controls/spaces rejected in path/query; default ports; dot-segment removal;
  join rejects unsupported schemes (with F-16/F-17 exceptions).
- **Cookies storage basics:** header size cap/name/value character checks,
  domain/path matching, host-only default, Secure set only over HTTPS,
  SameSite=None requires Secure, Max-Age clamp to 400 days, per-domain/per-jar
  eviction, HttpOnly excluded when callers pass `include_http_only=false`
  (with F-04..F-06 gaps).
- **Storage:** all values bound via `params!`/bound parameters (no SQL string
  interpolation); fixed DDL; `user_version` check rejects newer schema;
  `PRAGMA integrity_check` required before migration/use; migration and
  session replacement are transactional; corrupt profiles are left untouched
  by `BrowserSession` (falls back to in-memory with notice, no silent delete);
  schema/session row validation for duplicate/active/empty URL.
- **PNG/DEFLATE:** PNG signature/length/CRC verified per chunk; IHDR limits
  checked before allocation; palette/IDAT/IEND checks; trailing bytes rejected;
  unfilter row arithmetic bounded by validated size; zlib header/Adler/trailing
  checks; bounded output cap before extend/resize; distance ≤ produced output
  and ≤32 KiB window; Huffman oversubscription rejected; no `unsafe`.
- **HTML/CSS/JS parser limits (where present):** HTML node limit and bounded
  diagnostics with dropped count (`errors.rs:235-248`); iterative HTML
  serializer (`serializer.rs:71-133`); CSS nesting depth and selector visit
  budget (`parser.rs:13-29`, `selectors.rs:843-846`); JS parser depth 64,
  call depth 256, JSON depth 256, timer/microtask caps, string `repeat` cap
  1 MiB, `Function.apply` argument cap 1,000,000 (`builtins.rs:471-485`);
  static CSS/HTML/JS have no network/file/process side effects.
- **Chrome/page separation:** page display list is clipped to content rect
  with balanced clips and translated commands; trusted error pages are drawn
  from typed errors; no HTML rendering in chrome (F-21).

## 4. Residual gaps to track in Phase 9 docs

- SameSite enforcement needs initiator-site context from navigation/subresource
  loader; until wired, cookies remain over-sent (F-04).
- Public suffix list and cookie prefix rules must be implemented and tested
  (F-05/F-06); PSL data needs provenance/licence record.
- CSP/CORS/mixed-content/secure-context/origin-storage are not present yet in
  the reviewed tree (F-07..F-09, F-20); any implementation must hook the
  loader/worker/diagnostic path so violations are typed errors and console
  messages, never silent ignores.
- No sandbox/site isolation; no limits on JS CPU/allocation or layout data
  depth (F-01/F-02/F-12) need resource-budget work and tests.
- No fuzzing/audit result is asserted by this review; sibling Phase 9 work is
  adding fuzz targets and `cargo audit`/`cargo deny` records. Threat model
  should be re-reviewed after those fixes.


## 4. Final resolution status (Phase 9 implementation, 2026-12-16)

This section records what changed after the review above. The review text is
kept as the pre-fix snapshot; statuses in the table were updated.

- **F-01/F-12 (JavaScript availability):** `Runtime` has a deterministic step
  budget enforced in loops/statements/native loops that cannot be swallowed by
  `try/catch`, console entry/byte caps with dropped counter, bounded array
  methods, and a merge sort. Tests: `crates/vanta-js/tests/phase9_js.rs`.
- **F-02 (layout depth):** `vanta-layout` rejects DOM/box nesting deeper than
  256 with typed `LayoutError::DepthLimitExceeded`; test in
  `tests/security_phase9.rs`.
- **F-03/F-13/F-14/F-15 (HTTP framing):** checked chunk addition, shared 1xx
  head budget, bodyless TE/CL validation, and shared trailer byte/line budget
  are implemented in `crates/vanta-network/src/http.rs`.
- **F-04/F-05/F-06 (cookies):** `CookieContext` (schemeful site + top-level safe
  navigation) drives SameSite filtering in `Client::request` and redirects;
  subresources use the document site and page link clicks pass the initiating
  site to the worker. Public Suffix List matching rejects public-suffix/IP
  Domain cookies; `__Secure-`/`__Host-` prefixes are enforced. Tests in
  `tests/security_phase9.rs`.
- **F-07/F-08/F-09 (policy layer):** new first-party `vanta-security` crate
  (CSP subset, CORS engine, mixed content, secure contexts) integrated into
  `vanta-loader` planning/post-fetch checks and `PageView` inline-style CSP;
  tests in `tests/security_phase9.rs`. Residual scope limits: no JS fetch/XHR
  yet, CSP hashes/`strict-dynamic`/report-only/`frame-ancestors` not enforced,
  inline style attributes not checked, no preflight issue from loader (simple
  GET only), and no powerful API is gated by secure context except the
  `isSecureContext` flag/helper.
- **F-10 (cache privacy):** requests with cookies bypass cache lookup/storage;
  responses with `Set-Cookie` are not stored; stored headers are sanitized;
  304 revalidation excludes `Set-Cookie`; anonymous cross-origin CORS requests
  omit cookies and ignore response `Set-Cookie`. Tests in
  `tests/security_phase9.rs` and `tests/network_phase7.rs`.
- **F-11/F-20 (storage):** SQLite schema v2 adds origin-keyed `web_storage`
  with v1→v2 migration, key/value limits, and Unix `0700`/`0600` modes
  (shared parent directories that reject chmod are tolerated while files stay
  `0600`). Browser `SharedWebStorage` installs origin-scoped
  `localStorage`/`sessionStorage`; localStorage persists, sessionStorage is
  in-memory per session, and different origins are isolated. Tests in
  `tests/security_phase9.rs` and `crates/vanta-storage` unit tests. Residual:
  no storage quota/eviction beyond key/value limits, no storage events.
- **F-16/F-17 (URL):** join query/fragment validation and real IPv6 parsing via
  `Ipv6Addr` are implemented in `crates/vanta-network/src/url.rs`.
- **F-18 (request encoder):** caller `Transfer-Encoding`, hop-by-hop headers,
  mismatched `Host`, and mismatched `Content-Length` are rejected; header
  values reject non-ASCII bytes (`>= 0x7f`). Existing network tests pass.
- **F-19 (system trust store):** **fixed in Phase 16.** `system_trust_store`
  now skips individually malformed/unusable platform certificates and partial
  store load errors while usable roots remain; it still fails closed with a
  typed `TrustStore` error when no usable roots remain. No verification bypass
  was added. The unit test
  `vanta-network::tls::tests::should_skip_malformed_certificates_but_keep_valid_roots`
  proves an invalid certificate does not discard a valid root and an all-invalid
  set yields an empty store.
- **F-22 (isolation):** no sandbox/site-isolation was added. The honest
  single-process statement is now in `docs/specs/09-security-and-real-sites.md`,
  `docs/ADR/ADR-0040-fuzzing-audit-and-isolation-statement.md`, `README.md`, and
  `KNOWN_GAPS.md`.
- **Dependency advisory:** RUSTSEC-2026-0459 fixed by upgrading to
  `rusqlite =0.44.0`/`libsqlite3-sys 0.41.0` and MSRV 1.89; `cargo audit` and
  `cargo deny check` final runs exit 0 (see `docs/DEPENDENCY_AUDIT.md`).
