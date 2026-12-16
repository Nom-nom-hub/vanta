# VANTA Security Threat Model

Status: Phase 0 threat model, updated for the Phase 1–4 HTML, DOM,
CSS/style, and layout subsystems (reviewed 2026-12-16).
Scope: the whole browser architecture, with concrete Phase 1–4 controls. Later
phases add controls as their code lands; this document is updated with every
trust-boundary change.

## 1. Security goals

1. **Memory safety.** No memory corruption from untrusted web content.
2. **Origin isolation.** Content from one origin cannot read or change another
   origin's DOM, JavaScript state, cookies, or storage.
3. **Least privilege.** Renderer and content-processing code get only the
   resources and OS access they need.
4. **Transport integrity.** HTTPS connections verify certificates and hostnames.
   TLS verification is never disabled.
5. **Recoverable parsing.** Malformed input cannot crash the browser, hang it
   without bound, or consume unbounded resources. Errors are recorded, not
   hidden.
6. **Safe output.** Serialized markup follows the HTML specification so that a
   parse/serialize round trip does not turn inert data into executable script.

## 2. Assets

| Asset | Why it matters |
| --- | --- |
| User data and identity | Cookies, sessions, passwords, form data, tokens |
| Browsing history and bookmarks | Private user activity |
| Local files and OS access | Browser compromise can expose or change files |
| Other origins' content | Cross-site data leaks break the web security model |
| Browser integrity | Tabs, UI, settings, updates, extension state |
| System resources | CPU, memory, disk, battery, network bandwidth |
| User trust | A single silent TLS bypass or data leak breaks the product |

## 3. Adversaries

| Adversary | Capability |
| --- | --- |
| Malicious website / web content | Controls HTML bytes, URLs, headers, scripts (from Phase 6), timing; can send malformed or deeply nested input |
| Network attacker | Can observe, block, or modify plaintext traffic; can attempt downgrade or certificate spoofing |
| Malicious local content | Untrusted files opened in the browser, downloaded documents |
| Compromised dependency | A crate in the build or runtime supply chain is malicious or vulnerable |
| Malicious extension (later) | Can request broad privileges; not part of Phase 1 |
| Malicious local user / other process | Access to profile data on a shared machine; out of scope for renderer sandbox until Phase 9, but tracked |
| Buggy first-party code | Memory exhaustion, panics, logic errors, serialization mistakes |

## 4. Trust boundaries

```
Network ──(1)──> vanta-network ──(2)──> vanta-html/tokenizer ──(3)──> tree builder/DOM
                                                                          │
                         ┌────────────────────────────────────────────────┤
                         ▼                         ▼                      ▼
                   vanta-css/style           vanta-layout/renderer   vanta-js (later)
                         │                         │                      │
                         └──────────────(4)────────┴──────────(5)─────────┘
                                                   │
                                   browser UI / address bar / storage ──(6)──> OS
```

| Boundary | Untrusted input | Required control |
| --- | --- | --- |
| (1) Network -> transport | Bytes, TLS certs, HTTP headers | TLS verification, HTTP parsing limits, origin rules |
| (2) Transport/bytes -> HTML parser | Arbitrary bytes and markup | UTF-8 validation/lossy decoding policy, tokenizer bounds, no panics |
| (3) Parser -> DOM | Tag names, attributes, nesting depth | Arena allocation with node cap, typed errors, no recursion on tree depth |
| (4) DOM/markup -> CSS, layout, renderer | Selector strings, values, tree shape | Independent parsers, finite layout bounds, display-list limits |
| (5) DOM/JS -> browser | Script-driven DOM, URLs, messages | Same-origin policy, CSP, binding validation |
| (6) Content -> browser UI/storage/OS | Origin, URLs, downloads, file paths | Origin checks, path containment, SQL parameter binding, sandbox |

## 5. Threat analysis (STRIDE-style)

| Category | Threat | Detection / mitigation | Phase |
| --- | --- | --- | --- |
| Spoofing | Fake TLS certificate or wrong hostname | Rust TLS stack verifies chain and hostname; no bypass flag or test hook; local tests use a trusted test CA | 7 |
| Spoofing | Web content imitates browser UI (address bar, dialogs) | Renderer draws only inside content viewport; browser chrome is separate; no fullscreen without permission | 8 |
| Spoofing | Origin confusion via URL parser differences | One shared URL parser (`vanta-network`) used by all origin checks; standards-derived URL tests | 7 |
| Tampering | Network attacker alters HTTP content | HTTPS required for sensitive features; HSTS and secure cookies later; no silent downgrade | 7/9 |
| Tampering | Cross-site script changes another origin's DOM/storage | Same-origin checks at every DOM binding; storage keyed by origin; site isolation | 6/9 |
| Tampering | Malicious input mutates parser state or creates invalid tree | Arena owns all nodes; no raw pointers; invariants checked by DOM API and tests | 1 |
| Repudiation | User cannot tell which site a dialog or download came from | Origin shown in security-sensitive prompts; downloads record source origin | 8 |
| Repudiation | Unlogged parse/security failures hide bugs | Typed parse diagnostics and dropped-error counts; developer diagnostics panel later | 1/8 |
| Information disclosure | Renderer reads files or memory outside its sandbox | Process sandbox and site isolation; no file access from content; bindings expose only allow-listed capabilities | 9 |
| Information disclosure | XSS via wrong serialization escaping | Serializer follows HTML fragment serialization algorithm; mXSS test corpus; no "helpful" escaping shortcuts | 1/9 |
| Information disclosure | Cross-origin timing or error differences leak data | Uniform error behavior for cross-origin reads; COOP/COEP and site isolation later | 9 |
| Denial of service | Deep nesting causes stack overflow | Iterative serializer and tree walks; parser uses heap stacks; depth-sensitive algorithms use explicit work lists | 1 |
| Denial of service | Node explosion / memory exhaustion | Configurable `max_nodes` cap; parse stops with a recorded error; bounded input at network layer | 1/7 |
| Denial of service | Diagnostic flooding | Bounded diagnostic buffer with drop count; no unbounded `String` growth | 1 |
| Denial of service | Infinite loops on malformed tokens or EOF | Every tokenizer state consumes or reaches EOF; EOF emits a final EOF token; tests for every state | 1 |
| Denial of service | Huge entity or numeric reference parsing cost | Named entity lookup is bounded by the longest entity name; numeric accumulator caps and fails to U+FFFD | 1 |
| Denial of service | Pathological CSS nesting, selector matching, or diagnostic floods | CSS parser depth cap (default 256), diagnostic cap (256) with dropped count, selector depth cap (32), match visit budget (1,000,000); typed errors on exhaustion | 3 |
| Information disclosure | Visited-link styling leaks browsing history | `:visited` matches only explicit caller-supplied `MatchContext` state; CSS engine reads no history | 3/9 |
| Elevation of privilege | Memory corruption leads to code execution | `#![forbid(unsafe_code)]`; safe Rust; dependencies reviewed; unsafe only with ADR and review | all |
| Elevation of privilege | Content escapes renderer sandbox | OS sandbox, seccomp-like profile, no direct network from renderer, broker process for files/network | 9 |
| Elevation of privilege | Malicious dependency gains build/runtime access | Zero dependencies in Phase 1; every dependency recorded and reviewed; lockfile pinned; CVE triage | all |

## 6. Phase 1 HTML security model

Phase 1 parses untrusted HTML into a DOM arena and serializes it. It does not
execute scripts, fetch resources, render pixels, or access storage yet. The
attack surface is the parser, tree builder, DOM arena, and serializer.

### 6.1 Input and encoding

- `parse_document` accepts a Rust `&str`, so bytes are already valid UTF-8. The
  network layer (Phase 7) must decode bytes with an explicit, tested policy and
  pass valid UTF-8 to this crate.
- Input preprocessing strips a leading BOM and normalizes CRLF/CR to LF without
  splitting UTF-8 code points. Spans in diagnostics are byte offsets into the
  normalized input and must land on character boundaries.
- U+0000 and other invalid code points are handled per the HTML tokenizer state
  rules (replacement or parse error as specified), not by panicking.

### 6.2 Resource limits

| Limit | Purpose | Behavior when hit |
| --- | --- | --- |
| `max_nodes` | Stop DOM node explosion from hostile markup | Parser stops and reports a fatal parse error; no silent truncation |
| `max_errors` | Bound diagnostic memory and avoids repeated formatting cost | Further errors are counted in `dropped_errors`; parsing continues |
| Bounded named-entity lookup | Avoid scanning unbounded input per `&` | Match length caps at the longest entity name |
| Numeric reference cap | Avoid integer overflow in code-point parsing | Out-of-range values become U+FFFD with an error |
| Iterative serializer | Avoid call-stack overflow on deep trees | Uses an explicit work stack; stack memory grows with depth, not native stack frames |

Limits are configurable through parse options so tests can exercise every
limit at small sizes. The defaults must be safe for untrusted content and are
documented in the HTML specification and README.

### 6.3 Tree construction and error recovery

- The tree builder recovers from malformed markup as the HTML standard
  specifies. Recovery is not error suppression: each parse error has a typed
  code and span, subject only to the diagnostic cap.
- Tree builder stacks (`open_elements`, active formatting elements, template
  insertion modes) are heap `Vec`s with scoped search operations. There is no
  attacker-controlled recursion.
- Insertion and move operations go through DOM methods that reject cycles,
  wrong parents, and invalid node ids. The parser cannot reach private arena
  fields.
- `NodeId` is checked: its document owner id and index are validated before
  arena access. Creation returns a typed error at capacity; no unchecked
  `u32` cast may wrap.

### 6.4 Serialization and XSS / mXSS

Serialization is a security-sensitive operation because browser APIs such as
`innerHTML` and `outerHTML` (Phase 2) return serialized markup that is parsed
again.

- Follow the HTML fragment serialization algorithm: escape `&`, U+00A0, `<`,
  and `>` in normal text nodes; do not escape inside raw-text parents
  (`style`, `script`, `xmp`, `iframe`, `noembed`, `noframes`, `plaintext`, and
  `noscript`; the Phase 1 serializer has no scripting flag and always treats
  `noscript` as raw); escape `&`, U+00A0, and `"` in double-quoted attribute
  values (using qualified names for namespaced foreign attributes); emit void
  elements without end tags; emit comments and processing instructions
  without escaping. Doctypes serialize as name only (`<!DOCTYPE name>`).
- Do not add ad-hoc escaping that changes parse semantics. Extra escaping can
  cause mutation XSS (mXSS) when the output is re-parsed in a different
  context, and missing escaping causes direct XSS.
- A parse -> serialize -> parse cycle must produce a stable tree for supported
  inputs. Tests cover text with `&<>`, attribute values with quotes, raw-text
  elements, comments, doctypes, processing instructions, and known namespace
  edge cases. Parser-created processing-instruction data cannot contain `?>`;
  programmatically built DOM nodes are caller-provided data and are not
  sanitized.
- Serialization does not sanitize. It is an encoder, not a security filter.
  Sanitization APIs, if ever added, must be designed separately and must not be
  confused with serialization.
- `innerHTML`/`outerHTML` setters parse into a temporary document, return
  recoverable diagnostics, reject foreign/unknown handles, and leave the
  target document unchanged on fatal parse or DOM failure. They are not a
  sanitizer and do not execute scripts.

### 6.5 DOM invariants

- The arena owns every node. Parent/child/sibling links are updated only by
  checked `append_child`, `insert_before`, and `remove_child`.
- Moving an existing node detaches it first. Inserting an ancestor into its own
  descendant is rejected.
- `NodeId` packs a document owner id and a one-based arena index (`NonZeroU64`).
  Out-of-range handles and handles from another document are rejected with
  `UnknownNode`/`ForeignNode` or `None` before any arena access (ADR-0010).
- Text data belongs to `Text` nodes; attributes belong to element data;
  processing-instruction target/data belong to the PI node. No parser state
  points into input memory after parsing ends.


### 6.6 CSS and style security model (Phase 3)

`vanta-css` and `vanta-style` process untrusted stylesheet text and inline
`style` attributes against the DOM. They do not fetch URLs, decode bytes, run
scripts, or write to the page.

- **Resource limits:** CSS parser nesting depth defaults to 256 and stored
  diagnostics to 256 (dropped diagnostics counted); selector nesting depth
  defaults to 32; selector matching has a default budget of 1,000,000 compound
  checks and returns `MatchError::BudgetExceeded` on exhaustion. All are
  configurable through explicit option types and covered by tests.
- **No panics on input:** tokenizer/parser paths use checked indexing and
  return diagnostics for malformed input; fuzz targets are still future work.
- **No external effects:** `url()` and `@import` are parsed as data only;
  `@import` is skipped with `UnsupportedAtRule`. No file, network, or script
  access occurs in either crate.
- **Style traversal:** connected-tree style computation is iterative (explicit
  stack), not recursive on DOM depth; matching walks ancestors/siblings through
  public DOM APIs with the visit budget.
- **History privacy:** `:visited` is driven only by caller-supplied
  `MatchContext::visited`; the engine does not read or store browsing history.
  Browser/JS layers must restrict visited styling when they expose it.
- **Error visibility:** invalid selectors, values, properties, unsupported
  at-rules, skipped media queries, and dropped diagnostics are reported in
  return values; no silent defaults are substituted for unsupported
  properties.
- **Known limitations:** full selector invalidation caching is absent; full
  rule × element recomputation is a performance (not memory-safety) limitation.
  Unsupported media features skip the whole `@media` rule conservatively.
  Unsupported selectors in a list invalidate the list per strict parsing rules.
  No CSS sanitizer contract exists.

### 6.7 Layout security model (Phase 4)

`vanta-layout` consumes DOM and computed styles and produces geometry. It has
no I/O, no script execution, no font-file parsing, and no `unsafe`
(`#![forbid(unsafe_code)]`).

- **Bounded values:** scroll offsets supplied by callers are clamped to
  `0..=scroll_max`; overflow clipping uses padding boxes; geometry for ordinary
  computed styles stays finite.
- **Honest unsupported modes:** grid (`unsupported-display-grid`), sticky
  (`unsupported-position-sticky`), justify (`unsupported-text-align-justify`),
  and block-inside-inline (`unsupported-block-inside-inline`) emit typed
  diagnostics and documented fallbacks rather than claiming correct layout.
- **No swallowed errors:** missing computed styles return
  `LayoutError::MissingStyle`; no public layout path discards errors.
- **Text metrics:** `SimpleFontMetrics` uses a deterministic in-memory table;
  no system fonts or external files are read. Real shaping/font parsing in
  Phase 5 must treat font bytes and text as untrusted input with its own
  limits.
- **Known limitations:** layout traversal is recursive with no depth cap, so a
  deeply nested DOM can overflow the stack; extreme finite CSS lengths can
  overflow `f32` arithmetic because saturation clamping is not implemented;
  no fuzz targets exist yet. These are recorded in `docs/KNOWN_GAPS.md` and
  must be addressed before hostile web content is exposed in a browser.

## 7. Security requirements and invariants (all phases)

1. **No `unsafe`.** Active crates forbid it at the crate root. Exceptions need an
   ADR, a written safety argument, focused tests, and security review.
2. **TLS verification always on.** No environment variable, CLI flag, or
   configuration option disables certificate or hostname validation. Do not use
   "accept invalid certificates" test helpers in production paths.
3. **Same-origin policy.** DOM and JS bindings enforce origin checks centrally.
   Origin is computed by the single URL/origin module, never by ad-hoc string
   comparison.
4. **CSP.** Enforce Content-Security-Policy for scripts, styles, images, and
   connections once script execution exists. Default to a policy that blocks
   inline script when the header is present; never "report only" by default.
5. **Cookies.** Cookies are origin/path/domain scoped, respect Secure,
   HttpOnly, SameSite, expiry, and size limits. Never expose HttpOnly cookies
   to JavaScript.
6. **Permissions.** Camera, microphone, geolocation, notifications, clipboard,
   and fullscreen require user permission tied to an origin. Permission prompts
   show the origin.
7. **Storage isolation.** History, cache, cookies, local storage, and IndexedDB
   are keyed by profile and origin. Private profiles must not share persistent
   storage with normal profiles.
8. **Process isolation and sandboxing (Phase 9).** Renderer content runs in a
   less-privileged process with an OS sandbox, brokered network/file access, and
   site isolation. See ADR-0007. Phase 9 implemented policy/storage hardening
   only; sandbox and site isolation remain undelivered. Do not describe the
   browser as sandboxed.
9. **Resource limits everywhere.** Every queue, parser, cache, and buffer that
   accepts attacker-controlled size has a limit or a justified streaming bound.
10. **No secrets in source.** No credentials, tokens, or private keys in code,
    tests, docs, or commits. Local test certificates must be clearly test-only
    and generated for tests.

## 8. Dependency and supply-chain security

- The workspace uses only the Rust standard library and first-party crates.
  There are no third-party dependencies to audit yet.
- New dependencies are recorded in `docs/DEPENDENCIES.md` with purpose,
  alternatives, licence, maintenance health, `unsafe` usage, and feature flags.
  Prefer minimal-feature builds and disable default features when safe.
- `Cargo.lock` is committed and versions are pinned. Do not widen ranges to
  chase "latest".
- CI (when available) runs `cargo deny` / `cargo audit`-equivalent checks and
  fails on known reachable vulnerabilities. Triage is by exploitability in our
  usage, not by score alone.
- No build scripts or procedural macros from new dependencies without review.
- GitHub repository actions and release credentials are kept out of the
  repository and follow least privilege.

## 9. Security review gate and vulnerability handling

Every change that touches a trust boundary or a security requirement gets the
security review checklist in `AGENTS.md`. A rejected change does not merge.

Vulnerability disclosure: use GitHub private vulnerability reporting/security
advisories for `Nom-nom-hub/vanta` once enabled. Do not open a public issue with
exploit details before a fix is available. A formal disclosure policy and
security contact will be published before the first public alpha; no contact
address is invented here.

## 10. Open risks and gaps (current)

- No network stack, TLS, cookie jar, origin isolation, CSP, sandbox, or process
  isolation exists yet. Those controls are planned and are not claimed.
- HTML parsing handles documents, not yet byte-stream encoding detection or
  character-encoding conversion. The network layer must own that policy.
- Script execution does not exist yet, so mXSS and CSP behavior are designed
  for but not exercised end to end with live scripts. `innerHTML`/`outerHTML`
  and the serializer follow the spec algorithm and are tested on escaping,
  round trips, diagnostics, and failed-set atomicity.
- The node cap prevents memory explosion but has not been calibrated against
  real sites; it must be revisable through options without weakening safety.
- No fuzzing harness or sanitizer run is active yet; target-based fuzzing is
  planned in `docs/TESTING.md`. The external WPT tree-construction probe
  passes 1963 of 1973 cases, including all 206 fragment cases; 10 known
  failures remain (six need script execution; four expect `<selectedcontent>`
  behavior absent from the reviewed live spec). The external CSS parsing probe
  passes 277 of 277 enabled cases across 9 files, with 14 color/byte-encoding
  files skipped. No script execution, network access, or sanitizer exists, so
  end-to-end XSS, CSP, and mXSS behavior is not exercised yet.
- Third-party dependency review is a future gate, not a completed audit.
- OS sandbox design depends on the target platforms selected in a later ADR.

Related records: ADR-0004 (parse diagnostics and recovery), ADR-0005 (dependency
policy), ADR-0007 (security and process isolation roadmap), ADR-0014 through
ADR-0017 (CSS parser, selectors, cascade, and property/media scope), and
`docs/specs/10-security.md`.
