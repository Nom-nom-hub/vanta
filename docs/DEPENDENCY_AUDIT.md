# Dependency audit results (Phase 9, final)

Run date: 2026-12-16 (UTC), on the final Phase 9 workspace (15 workspace crates
plus vendored PSL data; `Cargo.lock` has 273 package entries).
Toolchain: `rustc 1.100.1` / `cargo 1.100.1`.

Tools installed for this run and their versions:

- `cargo-audit 0.23.0` (`cargo audit --version` prints `cargo-audit-audit 0.23.0`)
- `cargo-deny 0.22.3`
- RustSec advisory database: 1,651 security advisories loaded from
  `https://github.com/RustSec/advisory-db` on 2026-12-16.

## 1. `cargo audit`

Command:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo audit
```

Result on the final tree (after upgrading SQLite bindings as described below):

- Exit status **0**.
- Output scanned **273 crate dependencies**; **0 vulnerabilities**, **0
  warnings**, no yanked notices.

### Resolved finding from the first Phase 9 run

The initial Phase 9 snapshot (commit `d874730`, `rusqlite =0.39.0`) reported:

- **RUSTSEC-2026-0459 / CVE-2026-119375 — `libsqlite3-sys 0.37.0` (medium)**:
  SQLite before 3.54.0 could return uninitialized page-cache memory when
  opening a database with a crafted sibling `-wal` file of a different page
  size. Fixed in `libsqlite3-sys >= 0.39.0` (bundled SQLite 3.54.0+).
- **Resolution applied:** `vanta-storage` now pins
  `rusqlite = "=0.44.0"` with `default-features = false, features =
  ["bundled"]`, which resolves `libsqlite3-sys 0.41.0`. This requires Rust
  >= 1.89, so workspace `rust-version` was raised from `1.85` to `1.89`
  (toolchain is 1.100.1). `cargo test --workspace` and the storage migration /
  permission tests pass with the upgraded stack. `cargo audit` and
  `cargo deny check` were re-run after the upgrade and now pass; the advisory
  is no longer reported. See ADR-0036 Amendment and ADR-0039.

## 2. `cargo deny`

Configuration: [`deny.toml`](../deny.toml) at the workspace root. Final run:

| Command | Exit | Result |
| --- | --- | --- |
| `cargo deny check` | 0 | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo deny check bans` | 0 | Warnings only: duplicate-version warnings across platform/winit/wgpu transitives and workspace internal path-dependency wildcard warnings |
| `cargo deny check licenses` | 0 | All encountered licences accepted by the allow list |
| `cargo deny check sources` | 0 | Only crates.io registry sources; no git dependencies |

### Licences

`cargo deny check licenses` passes with the allow list in `deny.toml`: `MIT`,
`Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-2-Clause`,
`BSD-3-Clause`, `ISC`, `Zlib`, `Unlicense`, `Unicode-3.0`. One crate is offered
under `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; VANTA uses the MIT/Apache-2.0
choice and does not accept LGPL.

New Phase 9 items:

- `vanta-security` (first-party crate) has no third-party dependencies beyond
  workspace crate `vanta-network`; `#![forbid(unsafe_code)]`.
- `crates/vanta-network/src/public_suffix_list.dat` is the vendored Mozilla
  Public Suffix List snapshot (352,550 bytes, 10,600 rules, data file licensed
  MPL-2.0). It is data, not a crate; provenance is recorded in
  `docs/DEPENDENCIES.md` and it does not enter the crate licence allow list.
- `fuzz/` is a separate fuzz-only crate outside the root workspace; its only
  third-party dependency is `libfuzzer-sys 0.4.13` (Apache-2.0 OR MIT). It is
  not linked into VANTA binaries and is outside this root-lockfile audit.

### Duplicate versions and wildcard warnings

`cargo deny check bans` still reports warnings (not failures) for duplicate
versions in platform/winit/wgpu transitive crates and for internal workspace
path dependencies without version requirements while workspace crates are not
all marked `publish = false`. No external registry dependency uses a wildcard
and all third-party versions are locked. Recommended follow-up: add
`publish = false` to every workspace crate and move `wildcards` to `deny`.
No git dependencies or non-crates.io registries are present (`sources ok`).

## 3. Limitations

- RustSec checking proves only that the advisory database snapshot did not
  report a matching entry for the locked versions; it does not prove absence
  of vulnerabilities, reachability of every advisory, or safety of third-party
  `unsafe`/build scripts.
- `cargo audit` and `cargo deny` do not scan vendored data files (the PSL file is
  reviewed manually), the separate `fuzz/` lockfile, or first-party code. See
  `docs/SECURITY_REVIEW_PHASE9.md` for the subsystem threat review and
  `docs/FUZZING.md` for fuzz coverage and its limits.
- Rerun both tools after any later manifest/lockfile change.
