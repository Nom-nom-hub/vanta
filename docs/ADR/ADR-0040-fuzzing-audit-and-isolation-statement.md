# ADR-0040: Fuzz targets, dependency audit gates, and the no-sandbox statement

- Status: Accepted (Phase 9, 2026-12-16)
- Related: ADR-0007 (security/isolation roadmap), ADR-0005 (dependency policy)

## Context

Phase 9 requires fuzzing targets with short documented runs, `cargo audit` and
`cargo deny` results, a threat review with real fixes, and an honest statement
about sandboxing/isolation. The build VM has 2 CPUs / ~4 GiB RAM and no display
or GPU. Fuzz tooling needs nightly + libFuzzer; fuzzing dependencies must not
enter runtime binaries. Audit results must not be fabricated and known
vulnerabilities must be fixed or tracked honestly.

## Decision

1. Add the separate `fuzz/` crate (own workspace/lockfile) with five
   `cargo-fuzz` targets over public parser APIs: `http_response`, `url_parser`,
   `cookie_parser`, `deflate`, `png_decoder`, all using small explicit limits.
   `libfuzzer-sys 0.4.13` is fuzz-only and outside the root lockfile. Record
   commands, environment, and short-run counts/coverage in `docs/FUZZING.md`;
   do not claim fuzzing proves parser safety.
2. Add root `deny.toml` and run `cargo audit` and `cargo deny check` on the
   locked workspace. Document initial finding and final clean rerun in
   `docs/DEPENDENCY_AUDIT.md` and `docs/DEPENDENCIES.md`. The PSL data file is
   MPL-2.0 data, not a crate; no copyleft code is linked.
3. Keep `#![forbid(unsafe_code)]` on every first-party crate and the facade
   (verified across the workspace); no interface bypass or fake data; no
   Chromium/CEF/WebEngine/etc. dependencies.
4. Publish an explicit isolation statement in `docs/specs/09-security-and-real-sites.md`,
   `docs/SECURITY_REVIEW_PHASE9.md`, `README.md`, and `KNOWN_GAPS.md`: VANTA is
   one process, one UI/page thread, one network worker with shared cookie
   jar/cache; no sandbox, no site isolation, no permissions, no JS network API.
   Do not describe policy checks as sandboxing.
5. Headless real-URL tool `vanta-headless` records actual loaded/failed pages,
   timings, diagnostics, and PNG outputs in `docs/COMPATIBILITY_PHASE9.md`; it
   uses the real TLS-verifying network stack and must not hardcode results.

## Alternatives considered

- **Ignore the SQLite advisory:** rejected; fixed by the dependency upgrade
  instead (ADR-0039).
- **Add fuzzing/libFuzzer to the root workspace or CI now:** would add
  nightly-only/large fuzz dependencies to normal builds and CI does not exist;
  separate crate + documented manual runs chosen. A scheduled long-run CI job
  remains future work.
- **Claim sandbox isolation:** rejected as false; no sandbox exists.

## Consequences

- Reproducible short-run fuzz evidence and clean audit gates exist; longer fuzz
  campaigns, CI integration, and corpus regression tests are still absent.
- The isolation gap is explicit and must remain visible until a later phase
  implements a real sandbox/site-isolation architecture.
