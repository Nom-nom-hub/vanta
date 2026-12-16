# Dependency Evaluation and Policy

Status date: 2026-12-16.

## Current state

Phases 1–4, Phase 6 (`vanta-js`), and `vanta-loader` have **zero external runtime or dev dependencies**. The workspace has **six direct third-party dependencies**, all pinned in `Cargo.lock`: three approved by ADR-0023 in `vanta-renderer` (Phase 16 adds softbuffer for CPU fallback presentation only), two approved by ADR-0031 in `vanta-network`, and one approved by ADR-0036 in `vanta-storage`:

- `wgpu = "=31.0.1"` (`default-features = false`; features `std`, `wgsl`, `vulkan`, `gles`; licence MIT OR Apache-2.0) for GPU drawing: the headless offscreen-texture/readback path and the surface presentation path. Chosen because the brief requires wgpu and re-implementing a WebGPU GPU abstraction is out of scope.
- `winit = "=0.30.13"` (`default-features = false`; features `x11`, `wayland`, `wayland-dlopen`, `rwh_06`; licence Apache-2.0) for window creation, surface creation, and the event loop. Chosen because the brief requires a winit window path; platform window APIs are not re-implemented.
- `softbuffer = "=0.4.8"` (`default-features = false`; features `x11`, `x11-dlopen`, `wayland`, `wayland-dlopen`; licence MIT OR Apache-2.0) added in Phase 16 for **raw framebuffer presentation only** in the CPU fallback window when no wgpu device/surface can be created. It does no rasterization, text, layout, or drawing; VANTA's CPU `Canvas` paints every pixel and softbuffer only hands the finished `0x00RRGGBB` buffer to the OS window. Chosen over unsafe platform blitting code because both VANTA crates forbid `unsafe`; it does not replace wgpu, which remains the primary window path (ADR-0023 Phase 16 amendment).
- `rustls = "=0.23.49"` (`default-features = false`; features `std`, `tls12`, `ring`; licence Apache-2.0 OR ISC OR MIT) for TLS 1.2/1.3 protocol and certificate/hostname verification only. The `ring` crypto provider avoids the heavier `aws-lc-rs` native stack; verification is always enabled and no custom verifier is used. Chosen because TLS protocol/verification must not be re-implemented and must fail closed (ADR-0031).
- `rustls-native-certs = "=0.8.5"` (licence Apache-2.0 OR ISC OR MIT) for loading the operating-system trust store. No `webpki-roots` or platform-verifier crate is included. Missing/empty stores are typed errors, never a verification bypass; Phase 16 skips individual malformed platform certificates while usable roots remain and still fails closed when none are usable (ADR-0031).
- `rusqlite = "=0.44.0"` (`default-features = false`; feature `bundled`; licence MIT) for SQLite profile storage (history and session tabs only) in `vanta-storage`. SQLite is public domain; `libsqlite3-sys 0.41.0` (MIT) compiles the bundled SQLite C amalgamation. Chosen because the brief requires SQLite and the build environment has no system SQLite headers/library; `bundled` gives a pinned, reproducible SQLite version and confines FFI/`unsafe` to the dependency. Bundled vs system packaging and binary-size/build-time impact remain future evaluation (ADR-0036).

`Cargo.lock` has **281 package entries**: 16 VANTA workspace crates (`vanta`, `vanta-core`, `vanta-dom`, `vanta-html`, `vanta-css`, `vanta-style`, `vanta-layout`, `vanta-renderer`, `vanta-font`, `vanta-js`, `vanta-network`, `vanta-security`, `vanta-loader`, `vanta-storage`, `vanta-browser`, `vanta-app`) plus **265 registry crates**. Phase 16 added seven registry entries to the lockfile: `softbuffer 0.4.8`, `tiny-xlib 0.2.5`, `ctor 0.10.1`, `dtor 0.8.1`, `fastrand 2.5.0`, `objc2-core-graphics 0.3.2`, and `objc2-io-surface 0.3.2` (the last two are macOS-target resolution entries; the crate adds no rendering or engine library). Earlier counts: Phase 7 added 15 registry crates; Phase 8/9 added 7 for SQLite (`rusqlite`, `libsqlite3-sys`, `fallible-iterator`, `fallible-streaming-iterator`, `rsqlite-vfs`, `sqlite-wasm-rs`, `vcpkg`, with `rusqlite`/`libsqlite3-sys` upgraded in Phase 9). These dependency versions are exact-pinned in the manifest and lockfile. Phase 16 re-ran `cargo audit` (281 crate dependencies scanned, 0 vulnerabilities) and `cargo deny check` (exit 0: advisories/bans/licenses/sources ok; only existing duplicate-version warnings) — see `docs/DEPENDENCY_AUDIT.md` and `docs/TESTING.md`; softbuffer is MIT OR Apache-2.0 and confined to raw fallback presentation.

All other subsystems and harnesses remain first-party with no third-party crate added: URL parsing, HTTP/1.1 framing, redirects, cookies, HTTP cache, gzip/zlib/DEFLATE decompression over HTTP (`vanta-network/src/compress.rs`), HTML tokenizer/character-reference table/DOM/CSS/layout/formatting, in-house PNG decoder and bounded zlib/DEFLATE inflater (`png.rs`, `inflate.rs`), built-in 5×7 ASCII bitmap font (`font.rs`, `font_data.rs`), tests, examples, and benchmark harnesses (`benches/phase1.rs` through `phase8.rs`; `std::time::Instant`/`std::hint::black_box` only, no Criterion). The WPT tree-construction and `css-parsing-tests` probes are development-only scripts using Python's standard library.

### Phase 7 dependency weight and safety record (measured)

- **Resolved network tree:** `cargo tree -p vanta-network -e normal,build` contains 16 registry packages: `rustls`, `rustls-native-certs`, `ring`, `rustls-webpki`, `rustls-pki-types`, `subtle`, `zeroize`, `untrusted`, `once_cell`, `cfg-if`, `getrandom`, `libc`, `cc`, `find-msvc-tools`, `shlex`, and `openssl-probe`. `Cargo.lock` increased from 247 to 264 entries (+2 workspace crates, +15 registry entries).
- **Compile weight:** `cargo bench --bench phase7` built the optimized bench profile for the workspace (including `vanta-network`, `vanta-loader`, and the facade) in **2m04s** on the VM after debug dependencies were cached; this is a whole-workspace number, not an isolated `vanta-network` clean-build measurement. A clean `vanta-network`-only build time, release binary-size delta, startup cost, and per-connection memory were **not measured**. Total `target/` size is removed with `cargo clean` and not committed.
- **Safety:** both new crates keep `#![forbid(unsafe_code)]`. `rustls`, `ring`, `rustls-webpki`, and `cc` contain internal `unsafe` and/or C/assembly build steps (notably `ring` via `cc` and `openssl-probe`). VANTA calls only safe rustls/native-certs APIs inside `vanta-network/src/tls.rs`; the ring provider deprecation warning (no post-quantum key exchange) is locally allowed with a comment and recorded as a gap. No custom `ServerCertVerifier` or verification-disabling path exists. The source guard test `crates/vanta-network/tests/tls_phase7.rs` scans for insecure APIs.
- **Licences (from `cargo metadata` for exact locked versions):** `rustls`, `rustls-native-certs`: Apache-2.0 OR ISC OR MIT; `ring`: Apache-2.0 AND ISC; `rustls-webpki`: ISC; `subtle`: BSD-3-Clause; `untrusted`: ISC; `rustls-pki-types`, `zeroize`, `once_cell`, `cfg-if`, `getrandom`, `libc`, `cc`, `find-msvc-tools`, `shlex`, `openssl-probe`: MIT OR Apache-2.0. All are permissive and compatible with MIT distribution. The full 253-package tree was not individually audited with `cargo-deny`; that remains a CI task.
- **Maintenance/security:** exact versions were pinned at adoption (rustls 0.23.49, rustls-native-certs 0.8.5). RustSec advisory checks (`cargo audit`) and `cargo deny check` could not be run in this environment; no CVE review claim is made. No network-fuzzing corpus exists yet for the first-party HTTP parser or DEFLATE decoder.

### Phase 5 dependency weight and safety record (measured)

- **Resolved tree:** `cargo tree -e normal,build` prints 316 lines / 123 unique package names (deduplicated); `Cargo.lock` contains 246 package entries (238 non-workspace).
- **Scratch probe build:** debug build of a program using wgpu 31.0.1 + winit 0.30.13 with these features took **1m04s real** (1m52s user) on the VM (AMD Ryzen 7 3800X, 2 logical CPUs, rustc 1.100.1) and left a **1,003 MB** `target/` directory; registry download was **~153 MB**.
- **Workspace build:** after adding the renderer and building debug tests plus the optimized bench profile (`cargo test --workspace` + `cargo bench --bench phase5`), the workspace `target/` measured **2.9 GB** on this VM. It is removed with `cargo clean` at the end of the work session and is not committed. `[profile.dev] debug = "line-tables-only"` is set to reduce debug artifact size.
- **Binary size/startup impact:** not measured yet; no release binary or startup benchmark exists for the renderer. GPU runtime memory is not measured (no adapter on the VM).
- **Safety:** `vanta-renderer` keeps `#![forbid(unsafe_code)]`. `wgpu`/`winit` and their transitive platform crates contain internal `unsafe` and native FFI (Vulkan/GLES loading, X11/Wayland, raw window handles, allocator helpers). VANTA calls only their safe public APIs inside `gpu.rs` and `window.rs`; raw handles are passed only through wgpu's safe handle constructors. These dependencies are confined to the renderer crate and do not cross into DOM/CSS/layout APIs.
- **Licences:** the direct dependencies' crates.io metadata lists wgpu 31.0.1 as MIT OR Apache-2.0 and winit 0.30.13 as Apache-2.0, compatible with MIT distribution. The 238 transitive packages were **not** individually licence-audited in this environment; `cargo-deny` is not installed, so a transitive licence/advisory audit (`cargo deny check`, `cargo audit`) is an open task for CI/tooling and must run before claiming full licence compliance.
- **Maintenance/security:** versions were pinned stable releases available on crates.io at adoption; RustSec advisory database checks were not automated in this environment, so that remains manual/CI work.

Nothing else in the candidate tables below has been added to the workspace. Those entries stay evaluation inputs for later phases; exact versions/features/transitive trees must be re-evaluated against the policy at adoption time.


### Phase 8 dependency weight and safety record (measured)

- **Resolved storage tree (Phase 8 snapshot; superseded by the Phase 9 upgrade below):** `cargo tree -p vanta-storage` (host target) had 12 packages including `vanta-storage`: `rusqlite`, `libsqlite3-sys 0.37.0`, `smallvec 1.16.6`, `fallible-iterator 0.3.0`, `fallible-streaming-iterator 0.1.9`, `bitflags 2.13.2`, `cc`, `shlex`, `find-msvc-tools`, `pkg-config`, `vcpkg`. `Cargo.lock` grew from 264 to 274 entries (+3 workspace crates, +7 registry entries: the host tree additions plus wasm-target lock entries `rsqlite-vfs 0.1.1` and `sqlite-wasm-rs 0.5.5`). `vanta-storage` has `#![forbid(unsafe_code)]`; SQLite FFI/`unsafe` is confined to the dependency, and all SQL values are bound parameters.
- **Licences (cargo metadata, exact locked versions):** `rusqlite`, `libsqlite3-sys`, `rsqlite-vfs`, `sqlite-wasm-rs`: MIT; `smallvec`, `bitflags`, `cc`, `shlex`, `find-msvc-tools`, `pkg-config`: MIT OR Apache-2.0; `fallible-iterator`, `fallible-streaming-iterator`, `vcpkg`: MIT/Apache-2.0; SQLite itself is public domain. All are permissive and compatible with MIT distribution. The full 260-entry registry tree was not individually audited with `cargo-deny`/`cargo audit` (tools unavailable here); no CVE claim is made.
- **Compile/runtime weight:** bundled SQLite is compiled from the dependency; clean build duration, binary-size delta, disk profile latency, and memory cost were **not measured**. `cargo bench --bench phase8` rebuild took 2m23s on the VM including the new crates and bench profile, but this is not an isolated storage build measurement.


### Phase 9 dependency and audit results (final, 2026-12-16)

- **Tools run:** `cargo-audit 0.23.0` and `cargo-deny 0.22.3` (config
  [`deny.toml`](../deny.toml)); RustSec database loaded 1,651 advisories. Full
  commands, output and limitations are in [DEPENDENCY_AUDIT.md](DEPENDENCY_AUDIT.md).
- **SQLite upgrade:** the initial Phase 9 audit found
  **RUSTSEC-2026-0459 / CVE-2026-119375** in `libsqlite3-sys 0.37.0` (bundled
  SQLite < 3.54.0). `vanta-storage` now pins `rusqlite = "=0.44.0"`
  (`default-features = false, features = ["bundled"]`), resolving
  `libsqlite3-sys 0.41.0` (bundled SQLite 3.54.0+). This needs Rust >= 1.89, so
  workspace `rust-version` is now `1.89` (toolchain 1.100.1). All storage tests
  (schema v2, v1→v2 migration, permissions, SQL injection, corrupt profiles)
  pass. No new direct crate is used by `vanta-security`, `vanta-loader`, or
  `vanta-browser` beyond workspace crates.
- **Final `cargo audit`:** exit **0**; 273 crate dependencies scanned, 0
  vulnerabilities, 0 warnings.
- **Final `cargo deny check`:** exit **0** — `advisories ok, bans ok, licenses
  ok, sources ok`. Bans still prints warnings only: duplicate-version warnings
  across winit/wgpu/platform transitives, and internal workspace path
  dependencies without a version while not all crates are marked
  `publish = false` (follow-up: mark `publish = false` and move `wildcards` to
  `deny`). The licence allow list covers permissive licences only; the
  `MIT OR Apache-2.0 OR LGPL-2.1-or-later` metadata entry is used under
  MIT/Apache-2.0.
- **Vendored PSL data:** `crates/vanta-network/src/public_suffix_list.dat` is
  the Mozilla Public Suffix List snapshot (352,550 bytes, 10,600 rules),
  licensed **MPL-2.0** as data. It is included at compile time by
  `vanta-network::site`, not a crate in `Cargo.lock`, and its source is
  documented in ADR-0038. The PSL notice is retained here and in the source
  file header; no MPL code is linked into VANTA.
- **Fuzzing-only dependency:** `fuzz/Cargo.toml` (separate workspace outside
  the root lockfile) depends on `libfuzzer-sys 0.4.13` (Apache-2.0 OR MIT) for
  `cargo-fuzz` targets. It is never linked into VANTA binaries or the browser;
  see [FUZZING.md](FUZZING.md). The root audit does not scan `fuzz/Cargo.lock`.
- **Compile/runtime weight after upgrade:** not re-measured as an isolated
  number; clean test build completed with the upgraded SQLite stack. Old
  Phase 5–8 statements that audit tools were unavailable are superseded.

---
## Policy

VANTA allows general-purpose libraries only when they do not replace a core browser-engine subsystem. The custom subsystems owned by VANTA are HTML parsing, DOM, CSS parsing/style, layout, rendering pipeline, JavaScript runtime, networking stack, browser APIs, storage, and browser management.

Before adding any dependency:

1. **Explain the purpose in the manifest/PR/ADR.** State what it does, why VANTA should not write it, which crate uses it, and which features are enabled. Prefer default-features = false and minimal features.
2. **Check the alternative.** Compare against a small in-house implementation and against at least one other library. Record why the chosen option is smaller, safer, or more appropriate. For major choices, write an ADR.
3. **Reject engine and runtime substitutes.** No Chromium/CEF, WebKit, Blink, Gecko, Servo components, Electron, Tauri, HTML/CSS parser crates from browser engines, layout/style crates from browser engines, or existing JavaScript engines (V8, JavaScriptCore, SpiderMonkey, QuickJS, Boa, Deno runtime, etc.) for the custom subsystems.
4. **Check license compatibility.** Allowed: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, and similar permissive licenses. MPL-2.0 or other weak copyleft requires explicit review. GPL, AGPL, LGPL, SSPL, and unlicensed code are rejected. Licenses must be compatible with distributing VANTA under MIT.
5. **Review safety and `unsafe`.** Count and locate `unsafe` blocks/FFI in the dependency and its transitive tree. VANTA itself forbids undocumented `unsafe`; a dependency with necessary `unsafe` (windowing, GPU, SQLite FFI) must be justified, maintained, and used through a narrow safe wrapper. Prefer pure-Rust implementations where they meet the requirements, but do not pretend FFI-free alternatives exist for windowing/GPU/SQLite.
6. **Measure weight.** Record number of transitive crates, compile time, binary-size impact, startup impact, and idle memory where relevant. Avoid mega-crates when a small crate covers the need. A dependency that adds an async runtime or a large framework needs a clear memory/startup justification.
7. **Check maintenance and security history.** Prefer actively maintained crates with clear ownership, security-response process, and recent releases. Check the RustSec advisory database and issue history for the exact version being adopted. Note known CVEs and whether the affected code path is reachable in VANTA.
8. **Pin and lock.** Commit `Cargo.lock`, pin exact versions in the lockfile, and never widen ranges to "latest". Avoid wildcard versions and git dependencies; a git dependency requires a pinned commit and an ADR.
9. **Test the integration.** Run the full test suite after adding or upgrading. For upgrades, read the changelog and migration guide, upgrade one major version at a time, and keep the change isolated.
10. **CI gates (to add when CI exists).** Run `cargo deny check` (licenses, bans, sources, advisories) and `cargo audit` (RustSec) on the lockfile. These tools are not installed or configured in Phase 1; adding them is a Phase 2+ tooling task. Until then, dependency review is manual and recorded in the PR/ADR.
11. **CVE triage by exploitability.** Rank by reachability and impact in VANTA, not just CVSS. A high-score bug in unused code is lower priority than a medium-score bug reachable from untrusted web content. Record the decision, fixed version, and regression test.
12. **TLS verification is non-negotiable.** No dependency or configuration may add an option that disables certificate or hostname verification in production paths. Test-only trust anchors are allowed through explicit test APIs.

## Phase 1–4 evaluation summary

| Need | Decision | Reason |
|---|---|---|
| HTML tokenizer/parser | Build in-house (`vanta-html`) | Core engine subsystem; brief requires custom parser. |
| Named character references | Generated static table from WHATWG `entities.json` (`tools/generate_entities.py`) | Standards data, not a runtime crate; keeps zero dependencies. |
| DOM tree | Build in-house (`vanta-dom`) | Core engine subsystem. |
| Benchmark harness | In-house `std::time` harness (`harness = false`, `benches/phase1.rs`) | Avoids benchmark-framework dependency in Phase 1; transparent and reproducible. Baseline results are in `docs/PERFORMANCE.md`. Re-evaluate Criterion in a later phase when statistical tooling is worth its dependency weight. |
| Diagnostics/error crates | None (`std` only) | Typed enums and spans are small; no dependency needed. |
| CSS tokenizer/parser/selectors/style | Build in-house (`vanta-css`, `vanta-style`) | Core engine subsystems; CSS parsers/selector engines from browser projects are explicitly rejected. Zero third-party crates added. |
| CSS parsing conformance probe | External `css-parsing-tests` JSON fixtures via Python standard library (`tools/css_parsing_probe.py`) | Development-only oracle; fixtures are not vendored and no runtime dependency is added. |
| Benchmark harness (Phase 3) | In-house `std::time` harness (`harness = false`, `benches/phase3.rs`) | Same transparent dependency-free approach as Phase 1; no Criterion dependency. |
| Layout | Build in-house (`vanta-layout`) | Core engine subsystem; no existing layout/style engine allowed. Uses only `vanta-dom`, `vanta-style`, and `std`. |
| Text metrics (Phase 4) | In-house `FontMetrics` trait + deterministic `SimpleFontMetrics` | Avoids any font/text dependency in Phase 4 while keeping a pluggable boundary for Phase 5 real font metrics. No new crate added. |
| Benchmark harness (Phase 4) | In-house `std::time` harness (`harness = false`, `benches/phase4.rs`) | Same transparent dependency-free approach; layout benchmarks on Phase 3 fixtures. |

## Candidate evaluation for later phases

The table records candidates and default leanings. No final selection is made before the owning phase and its ADR. Licenses and health must be verified for the exact version at adoption.

### Graphics and windowing

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Weight and safety | Decision |
|---|---|---|---|---|---|
| `wgpu` + matching backend stack (`wgpu-core`, `wgpu-hal`, `naga`, platform crates via dependencies) | Phase 5 GPU rendering for WebGPU-style pipeline, surfaces, buffers, textures, shaders. | Raw Vulkan/Metal/DX12/GL bindings; `softbuffer` for software-only; custom platform layers. | MIT OR Apache-2.0 (wgpu project). Backend crates vary; review transitives. | Large transitive tree and compile time; internal `unsafe` and GPU driver calls behind a safe API. Adds fixed memory overhead. | **Adopted in Phase 5:** `=31.0.1`, features `std, wgsl, vulkan, gles` (no default features; `dx12`/`metal` disabled for now). See ADR-0023. |
| `softbuffer` | Phase 16 CPU fallback window presentation when no wgpu device/surface exists. | Unsafe platform blitting code; leaving the window blank; replacing wgpu (rejected). | MIT OR Apache-2.0 (softbuffer 0.4.8). | Small windowing-edge crate; seven lockfile additions including target-specific crates; contains platform FFI/`unsafe` internally, called through safe API only. | **Adopted in Phase 16 fallback only:** `=0.4.8`, default features off, features `x11, x11-dlopen, wayland, wayland-dlopen`. Presents CPU-painted pixels only; no rasterization or drawing. See ADR-0023 Phase 16 amendment. |
| `winit` | Phase 5 window creation, input events, event loop. | Platform APIs directly (Win32/Cocoa/X11/Wayland); SDL/GLFW. | Apache-2.0 (winit project). | Significant platform code and `unsafe` internally; moderate transitive weight. | **Adopted in Phase 5:** `=0.30.13`, features `x11, wayland, wayland-dlopen, rwh_06`, no default features; wrapped in `vanta-renderer::window` (`run_window`/`WindowConfig`); window types are not exposed to engine crates. See ADR-0023. |

### Persistence

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Weight and safety | Decision |
|---|---|---|---|---|---|
| `rusqlite` (SQLite bindings) | Phase 8 storage: history and session tabs (narrowed scope). | `sqlite` crate; direct FFI to system SQLite; custom file store. | MIT (rusqlite). SQLite itself is public domain. | C FFI compiled or linked; `unsafe` in bindings (`libsqlite3-sys` compiles bundled SQLite C via `cc`). Choice of bundled vs system SQLite affects binary size, build needs, and patch level. | **Adopted in Phase 8:** `=0.39.0`, `default-features = false`, feature `bundled`; parameterized SQL, transactions, busy timeout, `integrity_check`, schema v1; ADR-0036. System SQLite not used. Bookmark/settings/download/cookie/cache persistence deferred. |
| Custom key-value/settings format | Phase 8 small settings only | SQLite for everything; JSON/TOML files. | In-house | Tiny. | **Evaluate in Phase 8** for small configuration if SQLite is overkill for a single settings file; keep user data paths contained and safely written via temp file + rename. |

### TLS

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Weight and safety | Decision |
|---|---|---|---|---|---|
| `rustls` | Phase 7 TLS 1.2/1.3 client with certificate verification. | `native-tls`/OpenSSL; platform TLS (Schannel, Secure Transport, OpenSSL); custom TLS. | Apache-2.0 OR MIT OR ISC (rustls 0.23.49). | Pure-Rust TLS core with `unsafe` in the `ring` provider/assembly crate; `ring` selected instead of `aws-lc-rs` to avoid the larger native build. | **Adopted in Phase 7:** `=0.23.49`, `default-features = false`, features `std, tls12, ring`; verification always enabled, no custom verifier; ADR-0031. No post-quantum key exchange. |
| `webpki-roots` | Phase 7 bundled Mozilla root program roots for rustls. | `rustls-native-certs` / `rustls-platform-verifier` (OS trust store). | MPL-2.0 (verify at adoption) or ISC/Apache-2.0 depending on version/crate. MPL-2.0 requires license review under policy. | Small static data, no runtime `unsafe`. Native/system verification adds platform dependencies and OS behavior differences. | **Not adopted in Phase 7.** Native roots chosen to honor OS/enterprise trust and avoid bundled root data; ADR-0031. |
| `rustls-platform-verifier` / `rustls-native-certs` | Phase 7 system trust store integration. | `webpki-roots` only. | MIT OR Apache-2.0 (verify). | Uses platform verification APIs; platform-specific `unsafe` inside dependencies. | **Adopted in Phase 7:** `rustls-native-certs = "=0.8.5"` (Apache-2.0 OR ISC OR MIT). Load failures/empty stores become `TrustStore` errors; no insecure fallback; ADR-0031. |
| `native-tls` / OpenSSL bindings | Phase 7 alternative. | rustls. | MIT/Apache-2.0 wrapper; OpenSSL Apache-2.0. | System C library linkage, ABI and CVE cycle, complex build. | **Lean reject** unless a platform requirement forces it; write ADR if reconsidered. |

### HTTP and URL

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Weight and safety | Decision |
|---|---|---|---|---|---|
| `http` (types only) | Phase 7 shared HTTP request/response types. | In-house small types; `hyper` types. | MIT OR Apache-2.0. | Small, mostly types. | **Not adopted in Phase 7.** Small in-house `Method`/`Headers` types avoid a dependency; ADR-0032. |
| `hyper` (+ `hyper-util`, HTTP/1 and HTTP/2 features) | Phase 7 HTTP client protocol implementation. | Custom HTTP/1.1 + `h2` for HTTP/2; `reqwest` (far larger, built on hyper, async TLS stack); `ureq` (blocking client). | MIT. | Async ecosystem pulls `tokio`, `tower`/service layers depending on features; memory/startup cost matters for VANTA's low-memory goal. Well-tested protocol code. | **Not adopted in Phase 7.** First-party blocking HTTP/1.1 chosen for the brief's first-party requirement and low startup/memory; HTTP/2 and async runtime are deferred; ADR-0032. |
| `httparse` | Phase 7 incremental HTTP/1.1 head parser if custom stack. | Hand-written parser; hyper. | MIT OR Apache-2.0. | Small, parser-focused; historically fuzz-tested. | **Not adopted in Phase 7.** First-party parser with explicit limits; fuzzing is an open gap; ADR-0032. |
| `h2` | Phase 7 HTTP/2 framing/state machine if custom client. | hyper HTTP/2 feature; custom HTTP/2 (high risk). | MIT. | Moderate; async I/O integration required. | **Deferred beyond Phase 7.** HTTP/2 is not implemented; a future ADR must choose `h2` or an alternative. |
| `tokio` (or another async runtime) | Phase 7 async I/O if hyper/rustls integration needs it. | Blocking I/O with a bounded thread pool; `smol` family; custom executor. | MIT. | Large dependency graph and per-runtime memory; conflicts with minimal startup/memory goals if not measured. | **Not adopted in Phase 7.** Blocking `std::net` client; no async runtime. |
| `url` | Phase 7 WHATWG URL parsing/serialization. | Custom URL parser in `vanta-network`; `url` with `idna`/`unicode-normalization`. | MIT OR Apache-2.0. | Moderate with IDNA/Unicode transitives; well-tested WHATWG behavior. | **Not adopted in Phase 7.** First-party strict HTTP(S) URL subset fails closed on unsupported input; IDNA/WHATWG conformance is a documented gap; ADR-0032. |
| `flate2` / `miniz_oxide` | Phase 7 gzip/deflate response decoding. | First-party bounded inflater in `vanta-network/src/compress.rs`. | MIT OR Apache-2.0. | Mature codec crates; moderate weight. | **Not adopted in Phase 7.** First-party gzip/zlib/raw DEFLATE decoder with output limits avoids a dependency; fuzzing is an open gap; ADR-0032. |
| `idna`, `unicode-normalization`, `unicode-bidi` | Phase 3/7 Unicode support: IDNA, normalization, bidi. | `icu4x` crates (larger); custom tables (risk). | MIT OR Apache-2.0 (Unicode data under Unicode-3.0). | Data-heavy but mostly safe Rust. | **Defer to the phase that needs them.** Prefer focused crates; `icu4x` only if its size is justified. |

### Image decoding and fonts

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Weight and safety | Decision |
|---|---|---|---|---|---|
| Per-format decoders (`png`, `jpeg-decoder`/`zune-jpeg`, `gif`, `webp` crates) | Phase 5 image decoding. | `image` umbrella crate; system codecs. | MIT OR Apache-2.0 typical; verify each. | Smaller than the umbrella crate if only needed formats are included; decoders handle untrusted input and need fuzzing and limits. | **Not adopted in Phase 5:** first-party PNG decoder + bounded zlib/DEFLATE inflater (`png.rs`, `inflate.rs`), documented in ADR-0025. No `png`/`flate2`/`miniz_oxide` crate added. Fuzzing remains a gap. Re-evaluate a reviewed codec crate when JPEG/WebP support is added. |
| `image` | Phase 5 umbrella option. | Per-format crates. | MIT OR Apache-2.0. | Large feature set and more code than may be needed for early rendering. | **Rejected for Phase 5** (format coverage not needed; in-house PNG chosen, ADR-0025). Reconsider only with a written need. |
| `swash` | Phase 4/5 font parsing, metrics, glyph rasterization/shaping helpers. | `fontdue` + `rustybuzz`; `ab_glyph`; custom TrueType subset (high risk). | MIT OR Apache-2.0 (verify). | Moderate, safe Rust focus; font parsing handles untrusted files and needs limits/fuzzing. | **Deferred beyond Phase 5.** Phase 5 uses a first-party 5×7 ASCII bitmap font matching `SimpleFontMetrics` (ADR-0024). No font crate adopted; real fonts/shaping are a documented gap. |
| `rustybuzz` | Phase 4/5 shaping for complex scripts. | `harfbuzz_rs` (C FFI, unsafe); custom shaping (very large). | MIT (verify). | Pure-Rust port of HarfBuzz; moderate size. | **Deferred beyond Phase 5.** Non-ASCII texts are not drawn and are counted in `missing_glyphs`; complex scripts are not supported (ADR-0024). |
| `fontdue` / `ab_glyph` | Phase 4/5 simple rasterization/metrics alternatives. | `swash`. | MIT OR Apache-2.0 (verify). | Small. | **Deferred beyond Phase 5**; evaluate with `swash`/`rustybuzz` when a real font stack is adopted. |
| `cosmic-text` | Phase 4/5 all-in-one text layout/shaping stack. | `swash` + `rustybuzz` directly. | MIT OR Apache-2.0 (verify). | Larger stack; convenience vs control and memory. | **Lean against** unless direct integration proves too costly; measure before adopting. |
| `harfbuzz_rs` / system HarfBuzz | Phase 4/5 shaping alternative. | `rustybuzz`. | MIT (bindings); HarfBuzz MIT. | C/C++ FFI `unsafe`, build portability, CVE surface. | **Lean reject** unless shaping quality requires it; pure-Rust `rustybuzz` first. |

### Testing and tooling (dev dependencies)

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Decision |
|---|---|---|---|---|
| `criterion` | Statistical benchmarks with regression detection. | In-house harness (current). | MIT OR Apache-2.0. | **Defer.** The Phase 1 harness is dependency-free. Re-evaluate Criterion when benchmark regressions need statistical rigor; it adds dev-only dependencies and build time. |
| `proptest` | Property-based tests for tokenizer/serializer/DOM invariants. | Hand-written case tables; fuzzing. | MIT OR Apache-2.0. | **Defer to Phase 2+.** Useful for round-trip and invariant tests; dev-only so it does not affect runtime memory. |
| `cargo-fuzz` / `libfuzzer-sys` | Fuzzing untrusted-input parsers. | `afl.rs`; hand-written fuzz loops. | MIT OR Apache-2.0 (dev tool). | **Defer to Phase 9** (with early fuzz targets once a parser is stable). Requires nightly/LLVM in CI. |
| `cargo-deny`, `cargo-audit` | License/advisory/source gates in CI. | Manual review; `cargo tree`. | MIT OR Apache-2.0 (dev tool). | **Adopt when CI exists** (Phase 2+ tooling). Not present in Phase 1. |

### Explicitly rejected

| Candidate | Reason |
|---|---|
| Chromium, CEF, WebKit, Blink, Gecko, Servo components (`style`, `layout`, `webrender`, `script`, `html5ever`, `cssparser`, `selectors`, `markup5ever`, etc.) | Forbidden by the project brief; core engine subsystems must be custom. Even small crates from those codebases would replace or anchor core subsystems. |
| Electron, Tauri (`tao`, `wry`, `webkit2gtk` wrappers), any embedded browser runtime | Forbidden; they embed existing engines and violate independence. |
| JavaScript engines (V8, JavaScriptCore, SpiderMonkey, QuickJS bindings, Boa, Deno, Node runtime) | The JavaScript runtime must be custom; existing engines replace a core subsystem. |
| `reqwest` full stack for early phases | Brings an async runtime, TLS, HTTP, and many transitives; too heavy for the low-memory/startup goal when `hyper`/custom or `ureq` may suffice. Re-evaluate only with measurements. |
| `openssl` via `native-tls` as the default TLS | C linkage, ABI/patch burden, and portability problems; rustls is the preferred direction unless a platform requirement forces otherwise. |
| `html5ever`, `kuchiki`, `lol_html`, `scraper` and similar HTML/DOM crates | They implement the core parser/DOM that VANTA is building in-house. |
| GPL/AGPL/LGPL/unlicensed crates | Incompatible with MIT distribution or too risky; weak copyleft (MPL-2.0) needs explicit review. |
| Wildcard/git-branch dependencies | Unreproducible builds; supply-chain risk. Git dependencies require pinned commit plus ADR. |

## Upgrade and CVE process

1. Read the changelog and migration guide for the dependency being upgraded before editing the manifest.
2. Upgrade one major version at a time; never combine several major upgrades in one step.
3. Run the full test suite (and affected benchmarks) after each upgrade. If it fails, fix the cause or roll back; do not skip tests to force an upgrade.
4. Triage advisories by exploitability in VANTA (reachable from untrusted content? network-facing? requires local access?), not by score alone. Record the decision, affected versions, fixed version, and regression test in the PR or `docs/SECURITY.md` notes.
5. Prefer patch/minor upgrades for security fixes. Emergency security upgrades may bypass normal feature work but still require tests.
6. Pin and verify checksums via `Cargo.lock`; do not widen ranges to "latest".
7. Re-check license and transitive weight when an upgrade adds crates or changes licenses. Remove unused features and dependencies promptly.

## Open dependency decisions

The following ADRs are required before the related dependency may land:

- Phase 4 metrics boundary is implemented (`FontMetrics` + `SimpleFontMetrics`, no third-party crate). Phase 5 chose the first-party bitmap font instead of a real font stack (ADR-0024); **open decision for a later phase:** adopting a real font stack (e.g. swash/rustybuzz/fontdue), shaping scope, and plugging real metrics into `FontMetrics` together with the glyph rasterizer.
- Phase 5 GPU/window dependencies are decided and installed (ADR-0023: wgpu 31.0.1, winit 0.30.13; see the weight record above). **Still open:** release binary size, startup time, GPU runtime memory, Windows `dx12`/macOS `metal` backend feature decisions, and sRGB surface handling if a platform offers only sRGB formats.
- Phase 7 is decided and installed (ADR-0031: rustls 0.23.49 with `ring` + `rustls-native-certs 0.8.5`, no insecure path; ADR-0032: first-party URL/HTTP/cookies/cache/compression and separate `vanta-loader`; no HTTP/2/3 or async runtime yet). **Still open:** HTTP/2/3 ADR, IDNA/WHATWG URL conformance, `httparse`/`h2`/`tokio` re-evaluation with measurements, loader parallelism/streaming, and fuzz targets for HTTP/inflate.
- Phase 8: SQLite binding strategy (bundled vs system), storage schema/migration approach, settings storage format — decided in ADR-0036 (amended in Phase 9 for the `rusqlite 0.44.0` security upgrade; schema v2 adds origin Web Storage). Phase 9 decisions are in ADR-0037 through ADR-0040.

Until those ADRs are accepted, none of these crates is an approved dependency.


### Phase 10 dependency record (2026-12-16)

- **No new third-party dependency was added.** `vanta-font` is a new
  first-party workspace crate with zero third-party dependencies; it depends
  on `vanta-network` for `zlib_decompress` (WOFF table decompression).
- `Cargo.lock` has **274 package entries**: 16 workspace crates and 258
  registry crates (unchanged registry count from Phase 9).
- Image decoders (JPEG/GIF/SVG/WebP validation) and the font engine are
  in-house; no image or font crate was adopted. Decisions are recorded in
  ADR-0041 and ADR-0042.
- Fuzzing still uses the separate `fuzz/` crate (`libfuzzer-sys`), not a
  runtime dependency.


## Phase 11 bundled font assets (2026-12-16)

Phase 11 adds **no crate and no registry dependency**; `Cargo.toml` and
`Cargo.lock` are unchanged. It adds two font asset families under `assets/`:

- `assets/fonts/space-grotesk/SpaceGrotesk-{Regular,Medium,Bold}.ttf` and
  `OFL.txt` — Space Grotesk, SIL Open Font License 1.1.
- `assets/fonts/jetbrains-mono/JetBrainsMono-{Regular,Medium}.ttf` and
  `OFL.txt` — JetBrains Mono, SIL Open Font License 1.1.

The TTFs are embedded in the binary with `include_bytes!` in
`crates/vanta-font/src/bundled.rs` (not read from disk at runtime). The OFL
licence files are kept beside the assets and checked by a unit test. Font
files are assets, not crates; they do not replace any first-party subsystem
(the font parser and rasterizer remain first-party `vanta-font` code).
