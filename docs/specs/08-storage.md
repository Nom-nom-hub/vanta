# Subsystem specification: Storage (`vanta-storage`)

Status: **partially implemented in Phase 8** (2026-12-16) for the narrowed
scope: SQLite-backed browsing history and session tabs only, per
[08-browser-shell.md](08-browser-shell.md), [ADR-0036](../ADR/ADR-0036-sqlite-profile-storage.md),
and [ADR-0033](../ADR/ADR-0033-winit-window-shell-and-presenter.md).

> **Implementation note (Phase 8):** `crates/vanta-storage` exists with schema
> version 1 and only `history` and `session_tabs`. It uses bundled
> `rusqlite 0.39.0`, bound parameters, a 2 s busy timeout, `PRAGMA
> integrity_check`, and `PRAGMA user_version`. Opening a corrupt/unsupported
> profile disables storage for that session with a visible status notice
> instead of deleting data. The rest of this specification (bookmarks,
> settings, downloads metadata, persisted cookies/cache, migrations beyond
> version 1, private-profile deletion policy, encoding/key handling, and
> backup tooling) is **not implemented** and remains planned. Schema:
>
> ```sql
> CREATE TABLE history (
>   id INTEGER PRIMARY KEY AUTOINCREMENT,
>   url TEXT NOT NULL,
>   title TEXT NOT NULL,
>   visited_at_ms INTEGER NOT NULL
> );
> CREATE INDEX history_visited_at ON history (visited_at_ms DESC, id DESC);
> CREATE TABLE session_tabs (
>   position INTEGER PRIMARY KEY,
>   url TEXT,
>   title TEXT NOT NULL DEFAULT '',
>   active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1))
> );
> ```
>
> Sections below that describe broader data, migrations, encryption, retention,
> private profiles, or backup are future plans, not Phase 8 behavior.

## 1. Purpose and ownership

`vanta-storage` owns persistent profile data in SQLite: history, bookmarks,
settings, download metadata, persisted cookies supplied by `vanta-network`,
and cache metadata supplied by the network layer. It owns schema definition,
migrations, transactions, integrity checks, and profile database handles.

It does not decide network/cookie policy, render browser UI, or store page
content as a browser cache implementation detail outside the cache contract.
It does not provide web-page script storage APIs in Phase 8 (`localStorage`,
IndexedDB, and similar APIs need separate specifications when scheduled).

## 2. Scope and non-goals

Phase 8 scope:

- One SQLite database per normal profile, opened through a profile service.
- Schema management with explicit versioning and forward-only migrations
  inside transactions, plus backup/recovery behavior on failure.
- Tables for browsing history, bookmarks (with structure), settings
  (key/value typed settings), downloads metadata, and cookie/cache records as
  required by the network/storage contract.
- Queries for history search and visit listing, bookmark tree CRUD, settings
  get/set, cookie lookup/update, and bounded cache metadata access.
- Private profiles: isolated ephemeral storage that is not written to the
  profile database and is destroyed when the session ends.
- Integrity checks on open; corruption errors are reported and never silently
  overwritten with empty data without user-visible diagnostics.
- Optional import/export only if scheduled by the Phase 8 plan; not implied.

Non-goals: password manager, autofill, payment credentials, extension
storage, sync service, web-accessible storage APIs, full-disk encryption, and
SQLCipher-style page encryption unless an encryption ADR explicitly schedules
it.

## 3. Inputs, outputs, and interfaces

Inputs:

- Profile identity/path supplied by `vanta-browser`.
- Typed commands: add/query/delete history entries; create/update/delete
  bookmarks and folders; get/set settings; download records; cookie/cache
  persistence operations.
- For private profiles, an ephemeral profile handle and session lifetime.

Outputs:

- Typed query results and stored IDs/timestamps.
- `StorageError` values for I/O, SQLite, schema/migration, constraint,
  corruption, closed-profile, and unsupported-version conditions.
- Integrity/migration diagnostics suitable for developer diagnostics and
  browser UI (no raw secrets).

Interfaces:

- Storage exposes repository-style methods or a small service API; SQL stays
  inside the crate. Other crates never build SQL strings or access the SQLite
  connection directly.
- All parameters are bound through SQLite parameters. Dynamic SQL identifiers
  come only from fixed internal constants, never from user input.
- Writes that span multiple statements use transactions.
- The browser owns profile lifecycle and tells storage when a private profile
  ends; storage guarantees cleanup of in-memory/ephemeral state.
- SQLite access is serialized behind a connection/worker owned by the storage
  service (or a documented pool policy for read concurrency) so UI threads do
  not perform unbounded blocking disk I/O.

## 4. Invariants

- No SQL is constructed by concatenating untrusted values.
- Foreign keys and uniqueness constraints are enabled and enforced where
  defined by the schema.
- Schema migrations run atomically; a failed migration leaves the database at
  its prior version (rollback) and returns an error.
- A private profile's persistent writes never touch normal profile files and
  are discarded when the private session ends, including temporary SQLite
  files/spill configured to respect that policy.
- A closed profile handle cannot execute operations; operations return an
  explicit error.
- Cookie/cache values are stored and returned without altering their
  semantics; policy remains in `vanta-network`.
- Timestamps are stored in a documented unit (for example UTC milliseconds)
  and converted consistently at the boundary.
- Data read back from SQLite is treated as untrusted input: row counts and
  string sizes are bounded at API boundaries where appropriate, and corrupted
  rows produce errors rather than panics.

## 5. Standards references

- SQLite file format and SQL semantics for the pinned SQLite version.
- Rust SQLite binding documentation for the chosen crate.
- RFC 6265bis cookie data requirements via `vanta-network`.
- RFC 9111 cache metadata requirements via `vanta-network`.
- No web-platform storage standard is claimed in Phase 8; web storage APIs are
  separate future work.

## 6. Error handling

- Every operation returns `Result<_, StorageError>`; callers decide how to
  surface failures. Database open failure does not silently degrade to an
  in-memory store unless the caller explicitly requested a private profile.
- Migration failure rolls back and reports the failing version/cause.
- Corruption detected by integrity checks or SQLite errors is reported; the
  database is not silently deleted or reset.
- Constraint violations (duplicate bookmark, invalid parent, missing row)
  return typed errors.
- Disk-full and permission errors propagate with context; partial transactions
  roll back.
- Retry policy for transient SQLite busy/locked errors is bounded and
  documented; no infinite retry loops.
- Private-profile cleanup failures are reported; session teardown still drops
  in-memory handles.

## 7. Security considerations

- **SQL injection:** all values use bound parameters; dynamically chosen
  identifiers are fixed internal constants. Tests include hostile strings as
  every input.
- **Data at rest:** SQLite files are not encrypted by default. Sensitive data
  protection relies on operating-system file permissions and account security
  unless an encryption design with OS keystore integration is approved by ADR.
  Documentation must not claim encrypted storage that does not exist.
- **Secrets:** cookies and session data are sensitive. Do not log them in
  errors or diagnostics. Do not store passwords/payment data in Phase 8.
- **Private profiles:** no persistence to normal profiles; use in-memory or
  isolated temporary storage, avoid WAL/journal files persisting sensitive
  data, clean up on exit where the OS permits, and document platform caveats.
- **Path handling:** profile database paths come from browser-managed profile
  directories, not page content. Normalize and contain paths before opening or
  creating files; reject traversal components supplied by untrusted callers.
- **Corrupt/malicious database:** treat file contents as untrusted. Validate
  schema version, limit query result sizes, avoid loading whole tables into
  memory without bounds, and never `unwrap` on stored data.
- **Dependencies:** the SQLite binding crate (for example `rusqlite`, evaluated
  in Phase 8) and SQLite itself are supply-chain and CVE surfaces; version
  pinning and review are required.
- **Concurrency:** one writer at a time; prevent data races through ownership
  and message passing, not shared mutable connections.
- No `unsafe` in VANTA storage code without review; binding crate internals are
  a dependency review item.

## 8. Dependencies

- Planned SQLite binding crate, evaluated and recorded in
  `docs/DEPENDENCIES.md` before Phase 8 implementation (for example
  `rusqlite` with a pinned SQLite strategy; final choice by ADR).
- `vanta-core` for shared error/ID types if needed.
- Consumers: `vanta-browser` (history, bookmarks, settings, downloads),
  `vanta-network` through storage interfaces (cookies, cache).
- No web browser engine or ORM dependency unless separately justified.

## 9. Test strategy

- Unit/integration tests against temporary directories and in-memory SQLite:
  CRUD, constraints, transactions, foreign keys, query ordering, and limits.
- Migration tests: fresh database creation, upgrade from every supported prior
  schema, failed migration rollback, unsupported newer schema refusal.
- Injection tests: hostile strings in history URLs/titles, bookmark titles,
  settings, and cookie values cannot alter SQL structure.
- Private-profile tests: writes are invisible to normal profiles and gone
  after session teardown; check no accidental normal-profile file access.
- Corruption/error tests: read-only files, invalid database bytes, closed
  handles, disk/permission failures (where test environment allows).
- Performance benchmarks: profile open/migration time (startup impact),
  history insert/query, bookmark tree load, settings access, cookie lookup.
- Concurrency tests for the chosen worker/serialization model.

## 10. Phase status and failure modes

Phase status: **implemented for Phase 8–9 scope** (2026-12-16): schema v2
with `history`, `session_tabs`, and origin-keyed `web_storage`; see the Phase 9
update at the end of this file.

| Failure | Detection | Handling |
| --- | --- | --- |
| Corrupt database | SQLite errors/integrity check | Report error; do not silently wipe data |
| Migration interrupted/failed | Transaction rollback and migration tests | Leave prior schema intact; return error |
| SQL injection | Parameterized queries and injection tests | Reject design that concatenates values; fix before merge |
| Private data persisted | Filesystem and profile-isolation tests | Ephemeral store policy, journal/WAL settings, cleanup on end |
| Disk full/permission denied | Storage error propagation | Roll back transaction; surface error to browser UI |
| Startup blocked by storage I/O | Startup benchmarks | Open asynchronously or lazily where safe; measure |
| Sensitive values in logs | Code review and diagnostic tests | Redact cookies/auth fields; never log row secrets |

## 11. Phase 9 implementation update (2026-12-16)

- Schema v2 adds `web_storage(origin, key, value, ...)` keyed per canonical
  origin (`scheme://host[:port]`) with bound parameters and key/value byte
  limits; v1 profiles migrate transactionally to v2. Newer schema versions are
  rejected; corrupt profiles remain fail-closed.
- `ProfileDb::storage_get/set/remove/clear_origin/keys/entries` back browser
  `localStorage`; `sessionStorage` is in-memory per browser session, not
  persisted. Empty/invalid origins are rejected; clearing one origin cannot
  affect another.
- Unix profile directories are restricted to `0700` and DB/(WAL/SHM) files to
  `0600`; an existing shared directory that rejects chmod is tolerated while
  files remain `0600`.
- Upgrade: `rusqlite = "=0.44.0"` (`bundled`), resolving
  `libsqlite3-sys 0.41.0` (SQLite 3.54.0+), fixing RUSTSEC-2026-0459; workspace
  MSRV raised to 1.89. `cargo audit` / `cargo deny check` pass on the final
  lockfile. See ADR-0039 and ADR-0036 amendment.
- Not implemented: storage quota/eviction beyond key/value limits, storage
  events, IndexedDB, persistent sessionStorage, bookmarks/settings/downloads.
