# Dependency Evaluation and Policy

Status date: 2026-12-16.

## Current state

Phases 1–4 and Phase 6 (`vanta-js`) are implemented with **zero external runtime or dev dependencies**. `vanta-js` uses only `std`, `vanta-dom`, and `vanta-css`. Phase 5 adds exactly two direct third-party dependencies, both pinned in `Cargo.lock` and approved by ADR-0023:

- `wgpu = "=31.0.1"` (`default-features = false`; features `std`, `wgsl`, `vulkan`, `gles`; licence MIT OR Apache-2.0) for GPU drawing: the headless offscreen-texture/readback path and the surface presentation path. Chosen because the brief requires wgpu and re-implementing a WebGPU GPU abstraction is out of scope.
- `winit = "=0.30.13"` (`default-features = false`; features `x11`, `wayland`, `wayland-dlopen`, `rwh_06`; licence Apache-2.0) for window creation, surface creation, and the event loop. Chosen because the brief requires a winit window path; platform window APIs are not re-implemented.

`Cargo.lock` has **247 package entries**: 9 VANTA workspace crates (`vanta`, `vanta-core`, `vanta-dom`, `vanta-html`, `vanta-css`, `vanta-style`, `vanta-layout`, `vanta-renderer`, `vanta-js`) plus **238 registry crates** pulled by the wgpu/winit feature sets above (including `windows-sys`/`wayland`/`x11` bindings, `naga`, `wgpu-hal`, `wgpu-core`, `rustix`, etc.). These dependency versions are exact-pinned in the manifest and lockfile.

All other subsystems and harnesses remain first-party, no third-party crate added: HTML tokenizer/character-reference table/DOM/CSS/layout/formatting, in-house PNG decoder and bounded zlib/DEFLATE inflater (`png.rs`, `inflate.rs`), built-in 5×7 ASCII bitmap font (`font.rs`, `font_data.rs`), tests, examples, and benchmark harnesses (`benches/phase1.rs`, `phase3.rs`, `phase4.rs`, `phase5.rs`; `std::time::Instant`/`std::hint::black_box` only, no Criterion). The WPT tree-construction and `css-parsing-tests` probes are development-only scripts using Python's standard library.

### Phase 5 dependency weight and safety record (measured)

- **Resolved tree:** `cargo tree -e normal,build` prints 316 lines / 123 unique package names (deduplicated); `Cargo.lock` contains 246 package entries (238 non-workspace).
- **Scratch probe build:** debug build of a program using wgpu 31.0.1 + winit 0.30.13 with these features took **1m04s real** (1m52s user) on the VM (AMD Ryzen 7 3800X, 2 logical CPUs, rustc 1.100.1) and left a **1,003 MB** `target/` directory; registry download was **~153 MB**.
- **Workspace build:** after adding the renderer and building debug tests plus the optimized bench profile (`cargo test --workspace` + `cargo bench --bench phase5`), the workspace `target/` measured **2.9 GB** on this VM. It is removed with `cargo clean` at the end of the work session and is not committed. `[profile.dev] debug = "line-tables-only"` is set to reduce debug artifact size.
- **Binary size/startup impact:** not measured yet; no release binary or startup benchmark exists for the renderer. GPU runtime memory is not measured (no adapter on the VM).
- **Safety:** `vanta-renderer` keeps `#![forbid(unsafe_code)]`. `wgpu`/`winit` and their transitive platform crates contain internal `unsafe` and native FFI (Vulkan/GLES loading, X11/Wayland, raw window handles, allocator helpers). VANTA calls only their safe public APIs inside `gpu.rs` and `window.rs`; raw handles are passed only through wgpu's safe handle constructors. These dependencies are confined to the renderer crate and do not cross into DOM/CSS/layout APIs.
- **Licences:** the direct dependencies' crates.io metadata lists wgpu 31.0.1 as MIT OR Apache-2.0 and winit 0.30.13 as Apache-2.0, compatible with MIT distribution. The 238 transitive packages were **not** individually licence-audited in this environment; `cargo-deny` is not installed, so a transitive licence/advisory audit (`cargo deny check`, `cargo audit`) is an open task for CI/tooling and must run before claiming full licence compliance.
- **Maintenance/security:** versions were pinned stable releases available on crates.io at adoption; RustSec advisory database checks were not automated in this environment, so that remains manual/CI work.

Nothing else in the candidate tables below has been added to the workspace. Those entries stay evaluation inputs for later phases; exact versions/features/transitive trees must be re-evaluated against the policy at adoption time.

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
| `winit` | Phase 5 window creation, input events, event loop. | Platform APIs directly (Win32/Cocoa/X11/Wayland); SDL/GLFW. | Apache-2.0 (winit project). | Significant platform code and `unsafe` internally; moderate transitive weight. | **Adopted in Phase 5:** `=0.30.13`, features `x11, wayland, wayland-dlopen, rwh_06`, no default features; wrapped in `vanta-renderer::window` (`run_window`/`WindowConfig`); window types are not exposed to engine crates. See ADR-0023. |

### Persistence

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Weight and safety | Decision |
|---|---|---|---|---|---|
| `rusqlite` (SQLite bindings) | Phase 8 storage: history, bookmarks, settings, downloads metadata. | `sqlite` crate; direct FFI to system SQLite; custom file store. | MIT (rusqlite). SQLite itself is public domain. | C FFI compiled or linked; `unsafe` in bindings. Choice of bundled vs system SQLite affects binary size, build needs, and patch level. | **Defer to Phase 8** (schema groundwork can precede). Decide bundled vs system via ADR: bundled gives a pinned SQLite version and reproducible builds at the cost of size; system relies on OS updates but risks old versions. Use parameterized statements only, WAL mode/transactions per ADR, and test migrations. |
| Custom key-value/settings format | Phase 8 small settings only | SQLite for everything; JSON/TOML files. | In-house | Tiny. | **Evaluate in Phase 8** for small configuration if SQLite is overkill for a single settings file; keep user data paths contained and safely written via temp file + rename. |

### TLS

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Weight and safety | Decision |
|---|---|---|---|---|---|
| `rustls` | Phase 7 TLS 1.2/1.3 client with certificate verification. | `native-tls`/OpenSSL; platform TLS (Schannel, Secure Transport, OpenSSL); custom TLS. | Apache-2.0 OR MIT OR ISC (rustls; verify exact version). | Pure-Rust TLS core with `unsafe` mainly in crypto provider/assembly crates; ring/aws-lc-rs provider adds C/assembly build complexity. Moderate weight. | **Defer to Phase 7.** Preferred direction: rustls with a conservative protocol/cipher policy and verification always enabled. Write ADR for provider choice and trust store. |
| `webpki-roots` | Phase 7 bundled Mozilla root program roots for rustls. | `rustls-native-certs` / `rustls-platform-verifier` (OS trust store). | MPL-2.0 (webpki-roots; verify at adoption) or ISC/Apache-2.0 depending on version/crate. MPL-2.0 requires license review under policy. | Small static data, no runtime `unsafe`. Native/system verification adds platform dependencies and OS behavior differences. | **Defer to Phase 7.** Compare bundled roots vs platform verifier in a TLS ADR, including MPL/root-store update process. Verification cannot be disabled by configuration. |
| `rustls-platform-verifier` / `rustls-native-certs` | Phase 7 system trust store integration. | `webpki-roots` only. | MIT OR Apache-2.0 (verify). | Uses platform verification APIs; platform-specific `unsafe` inside dependencies. | **Defer to Phase 7.** Candidate if system trust store and enterprise-configured roots are required. Never fall back to accepting invalid certificates. |
| `native-tls` / OpenSSL bindings | Phase 7 alternative. | rustls. | MIT/Apache-2.0 wrapper; OpenSSL Apache-2.0. | System C library linkage, ABI and CVE cycle, complex build. | **Lean reject** unless a platform requirement forces it; write ADR if reconsidered. |

### HTTP and URL

| Candidate | Phase / purpose | Alternatives | License (verify at adoption) | Weight and safety | Decision |
|---|---|---|---|---|---|
| `http` (types only) | Phase 7 shared HTTP request/response types. | In-house small types; `hyper` types. | MIT OR Apache-2.0. | Small, mostly types. | **Defer to Phase 7.** Candidate if it reduces bespoke type bugs; do not pull a runtime. |
| `hyper` (+ `hyper-util`, HTTP/1 and HTTP/2 features) | Phase 7 HTTP client protocol implementation. | Custom HTTP/1.1 + `h2` for HTTP/2; `reqwest` (far larger, built on hyper, async TLS stack); `ureq` (blocking client). | MIT. | Async ecosystem pulls `tokio`, `tower`/service layers depending on features; memory/startup cost matters for VANTA's low-memory goal. Well-tested protocol code. | **Defer to Phase 7, evaluate seriously.** Compare custom HTTP/1.1 + `h2` on a small I/O layer vs hyper with a minimal runtime. Choose with startup/memory measurements and an ADR. If adopted, avoid the full `reqwest` stack. |
| `httparse` | Phase 7 incremental HTTP/1.1 head parser if custom stack. | Hand-written parser; hyper. | MIT OR Apache-2.0. | Small, parser-focused; historically fuzz-tested. | **Defer to Phase 7.** Good candidate for a custom HTTP/1.1 implementation; still enforce body/header size limits around it. |
| `h2` | Phase 7 HTTP/2 framing/state machine if custom client. | hyper HTTP/2 feature; custom HTTP/2 (high risk). | MIT. | Moderate; async I/O integration required. | **Defer to Phase 7.** HTTP/2 is complex enough that a reviewed general-purpose implementation is justified over bespoke framing. |
| `tokio` (or another async runtime) | Phase 7 async I/O if hyper/rustls integration needs it. | Blocking I/O with a bounded thread pool; `smol` family; custom executor. | MIT. | Large dependency graph and per-runtime memory; conflicts with minimal startup/memory goals if not measured. | **Defer to Phase 7.** Prefer no runtime or a minimal I/O layer if measurements allow. Adopting a runtime needs an ADR with memory/startup numbers. |
| `url` | Phase 7 WHATWG URL parsing/serialization. | Custom URL parser in `vanta-network`; `url` with `idna`/`unicode-normalization`. | MIT OR Apache-2.0. | Moderate with IDNA/Unicode transitives; well-tested WHATWG behavior. | **Defer to Phase 7.** Evaluate `url` against custom parser. Security-sensitive parsing favors a reviewed library unless memory/startup or dependency policy argues otherwise; write ADR. |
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
- Phase 7: HTTP stack (custom + httparse/h2 vs hyper), async runtime (if any), URL crate vs custom parser, rustls crypto provider, trust store (webpki-roots vs platform verifier).
- Phase 8: SQLite binding strategy (bundled vs system), storage schema/migration approach, settings storage format.

Until those ADRs are accepted, none of these crates is an approved dependency.
