# ADR-0039: Origin-keyed Web Storage, SQLite schema v2, and rusqlite 0.44 / MSRV 1.89

- Status: Accepted (Phase 9, 2026-12-16)
- Related: ADR-0036 (SQLite profile, amended here), ADR-0030 (JS host bindings)

## Context

Phase 8 profiles had history and session tabs only; `localStorage` and
`sessionStorage` were absent (F-20). Real pages (for example MDN) probe or use
Web Storage. Phase 9 also requires origin-keyed storage. The dependency audit
found RUSTSEC-2026-0459 / CVE-2026-119375 in `libsqlite3-sys 0.37.0` pulled by
`rusqlite =0.39.0`; the fix requires `libsqlite3-sys >= 0.39.0` through newer
`rusqlite`, which declares Rust >= 1.89 while the workspace pinned 1.85.

## Decision

1. Upgrade `vanta-storage` to `rusqlite = "=0.44.0"` with
   `default-features = false, features = ["bundled"]`, resolving
   `libsqlite3-sys 0.41.0` (SQLite 3.54.0+). Raise workspace
   `rust-version` to `1.89` (toolchain 1.100.1). Rerun all tests and both audit
   tools; both now pass. This amends ADR-0036's version pin and MSRV premise;
   bundled SQLite and the safe-wrapper/no-first-party-unsafe rule remain.
2. Schema version 2 adds one table: `web_storage(origin TEXT, key TEXT,
   value TEXT, PRIMARY KEY(origin, key))` (plus metadata/constraints from the
   migration). Profile opening accepts schema 0 (fresh v2), 1 (transactional
   v1→v2 migration), 2; newer versions are rejected. All values are bound
   parameters, key/value byte limits are enforced, and Unix profile
   directories/files are restricted to 0700/0600 (existing shared directories
   that reject chmod are tolerated; files still 0600).
3. `vanta-js` exposes `localStorage`/`sessionStorage` through the
   `WebStorageHost` trait and `Runtime::install_web_storage(origin, host)`;
   the runtime owns JS objects/argument coercion, not persistence. The browser
   owns a shared `SharedWebStorage` backend keyed by canonical origin
   (`scheme://host[:port]`) and kind. `localStorage` loads from/flushes to
   SQLite; `sessionStorage` is in-memory for the browser session. `assemble_page_with_storage`
   installs the host before scripts run; `assemble_page` remains as a
   storage-less wrapper.
4. Access is keyed by final document URL origin; an origin cannot read another
   origin's keys through the trait. Storage quota policy beyond DB key/value
   limits and storage events are not implemented.

## Consequences

- Real pages can use Web Storage; localStorage survives browser restarts per
  origin, sessionStorage resets per session, and origins with different ports/
  schemes do not share data.
- MSRV increases to 1.89; CVE-2026-119375 is remediated. `cargo-deny`/`audit`
  pass on the final lockfile.
- Browser memory for localStorage is loaded per origin on navigation; no
  explicit total-quota eviction yet. See `docs/KNOWN_GAPS.md`.
