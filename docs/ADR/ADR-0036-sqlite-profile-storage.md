# ADR-0036: SQLite profile persistence with bundled rusqlite (history and tabs only)

Status: **Accepted** (Phase 8, 2026-12-16)

## Context

Phase 8 requires SQLite persistence "as already specified": history, tabs or
session, and nothing else. The planned `08-storage.md` listed a much broader
profile (bookmarks, settings, downloads, cookies, cache). The brief for Phase 8
explicitly narrows persistence to history and tabs/session. The build VM has no
system `sqlite3` library, headers, or `pkg-config` for SQLite, and VANTA policy
requires every dependency to be pinned, justified, licensed, and confined to
its owning crate with safe APIs and no `unsafe` in VANTA code.

## Decision

1. Add one third-party crate, `rusqlite = "=0.39.0"` with
   `default-features = false, features = ["bundled"]`, confined to
   `vanta-storage`. `bundled` compiles the SQLite C amalgamation through
   `libsqlite3-sys 0.37.0` with the existing C build tooling (`cc`), avoiding a
   system library/header dependency. `vanta-storage` uses
   `#![forbid(unsafe_code)]`; all FFI `unsafe` lives inside the dependency.
2. Scope the schema to two tables and schema version 1:
   - `history`: id, URL, title, Unix-ms visited timestamp, index for recent
     ordering.
   - `session_tabs`: position primary key, optional URL, title, active flag
     with `CHECK (active IN (0,1))`.
   Session saves delete and re-insert all tabs in one transaction. History is
   appended only on successful document loads.
3. Open/validation policy: busy timeout 2 s; foreign keys enabled; reject
   `user_version` outside `0..=1` (newer schema is an error, not opened
   read-write); run `PRAGMA integrity_check` and require an `ok` row; create v1
   inside a transaction when version is 0. All values use bound parameters;
   table/column identifiers are fixed SQL constants.
4. Error policy: typed `StorageError` (`Io`, `Sqlite`, `UnsupportedSchema`,
   `Corrupt`, `InvalidInput`). The browser treats profile open/session load
   failure as "storage disabled for this session": it keeps an error string,
   shows `Profile storage disabled: ...` in the status strip, leaves the
   database untouched, and browses in memory. Individual write failures are
   reported in the same notice and browsing continues.
5. No bookmarks, settings, downloads, cookies, cache, credentials, or page
   storage APIs are implemented. An in-memory profile (`open_in_memory`) is
   used for tests and when no profile path is configured.

## Alternatives considered

- **System SQLite via `pkg-config`/`libsqlite3`:** smaller binary, but requires
  system development packages not present on the build VM and makes builds
  environment-dependent. Not chosen for Phase 8. An ADR can revisit a system
  dynamic link later if packaging requires it.
- **Newer rusqlite (0.44):** requires Rust 1.89 while the workspace declares
  1.85, and its default features include a different SQLite backend
  (`ffi-sqlite-wasm-rs`). Pinned 0.39.0 with bundled SQLite matches the current
  toolchain/MSRV and avoids that default. Not chosen.
- **Write our own SQLite reader/writer or another embedded store:** writing a
  correct transactional database format is far outside browser-engine scope;
  the brief explicitly names SQLite, and general-purpose SQLite bindings are
  allowed at the persistence edge. Rejected.
- **Full planned storage scope now:** would add untested bookmarks/settings/
  cookies/cache tables beyond the brief. Deferred and documented as gaps.
- **Silent in-memory fallback on corrupt profile:** would hide data loss risk.
  Rejected; the session disables storage with a visible notice and does not
  overwrite the file.

## Dependency record

- Direct crate: `rusqlite 0.39.0` (MIT). `cargo tree -p vanta-storage` has 12
  packages including `vanta-storage`: `rusqlite`, `libsqlite3-sys 0.37.0`
  (MIT), `smallvec 1.16.6`, `fallible-iterator 0.3.0`,
  `fallible-streaming-iterator 0.1.9` (MIT/Apache-2.0), `bitflags 2.13.2`
  (MIT/Apache-2.0), `cc 1.14.0`, `shlex 2.0.1`, `find-msvc-tools 0.1.18`,
  `pkg-config 0.3.34`, `vcpkg 0.2.15`. `pkg-config`/`vcpkg` are present in the
  dependency graph but not used for a system SQLite in bundled mode.
- `Cargo.lock` grows from 264 to 274 package entries: 14 workspace crates
  (previous 11 plus storage, browser, app) and 260 registry entries (+7
  registry entries: `rusqlite`, `libsqlite3-sys`, `fallible-iterator`,
  `fallible-streaming-iterator`, `rsqlite-vfs`, `sqlite-wasm-rs`, `vcpkg`;
  the two wasm-target entries are resolved in the lockfile but not compiled on
  this host).
- Safety/FFI: `libsqlite3-sys` compiles C SQLite and contains FFI/bindgen-style
  definitions; `rusqlite` wraps them safely. VANTA code in `vanta-storage` has
  no `unsafe`, no SQL string concatenation with values, and no raw SQLite
  handle exposure.
- Licence compatibility: all new crates use MIT or MIT/Apache-2.0; compatible
  with MIT distribution. CVE/audit tooling (`cargo audit`, `cargo deny`) is not
  installed in this environment; no audit claim is made.

## Consequences

- Builds do not need system SQLite; the binary embeds SQLite via the
  dependency (binary-size and compile-time impact not separately measured).
- Schema version 1 has only forward creation, no upgrade path yet besides
  rejecting versions outside 0..=1; failed future migrations must follow the
  transactional rule in `08-storage.md`.
- Profile I/O is synchronous on the UI thread during session saves and load
  completion; measured startup includes opening an in-memory profile, while
  real-disk profile latency and large histories were not benchmarked. Moving
  storage to a service thread remains future work.
- Profile database files are unencrypted; protection relies on OS file
  permissions. No secrets (cookies/passwords) are stored because those
  subsystems are not persisted yet.
- Session restore only restores URLs/titles/active tab; per-tab back/forward
  stacks are not persisted.

## Amendment (Phase 9, 2026-12-16)

`rusqlite` was upgraded from `=0.39.0` to `=0.44.0` (bundled
`libsqlite3-sys 0.41.0`) to resolve RUSTSEC-2026-0459 / CVE-2026-119375;
workspace MSRV is now Rust 1.89 (see ADR-0039). Schema version 2 adds the
origin-keyed `web_storage` table and migrates v1 profiles transactionally.
`cargo audit` and `cargo deny check` pass on the resulting lockfile
(`docs/DEPENDENCY_AUDIT.md`). The remainder of this ADR is unchanged.