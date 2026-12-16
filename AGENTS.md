# AGENTS.md — Coordination rules for VANTA

This file is the operating contract for every human or AI agent that works on
VANTA. Read it before changing code, tests, benchmarks, or documentation.

## 1. Mission

VANTA is an independent, lightweight web browser and rendering engine written
in Rust. Its HTML parser, DOM, CSS parser and style engine, layout engine,
rendering pipeline, JavaScript runtime, networking stack, browser APIs, and
storage are built from scratch. Data about speed and memory is measured, never
assumed. Compatibility claims require evidence.

## 2. Non-negotiable rules

These rules come from the owner's brief. A change that breaks one of them must
not merge.

1. **No existing browser engine.** Do not use Chromium, CEF, WebKit, Blink,
   Gecko, Servo, Electron, Tauri, or any other embedded browser runtime or
   rendering engine as a foundation. Do not copy code from those projects.
2. **Build the core subsystems ourselves.** HTML parsing, DOM, CSS parsing and
   style, layout, rendering, JavaScript, networking logic, browser APIs,
   storage, and browser management are first-party code.
3. **Third-party libraries are general-purpose only.** The approved categories
   are `wgpu` for GPU access, `winit` for windows and input, SQLite for
   persistence, Rust HTTP/TLS crates for transport, and small general-purpose
   utilities when justified. A library must not replace a core browser
   subsystem.
4. **No dependency without a record.** Every new crate or version change needs
   an entry in `docs/DEPENDENCIES.md` that states its purpose, alternatives,
   licence, maintenance and security risk. A major dependency choice also needs
   an ADR in `docs/ADR/`.
5. **No `unsafe` Rust without review.** Every first-party crate root must use
   `#![forbid(unsafe_code)]`. If `unsafe` is ever proposed, the change must
   include a documented necessity and safety argument, an ADR, and a security
   review sign-off. `unsafe` must stay in the smallest possible module.
6. **Never disable TLS verification.** Do not add options, flags, test hooks, or
   example code that skip certificate or hostname checks. Tests use local test
   certificates through a proper trust path, or remain offline.
7. **Never hardcode results.** Do not fake compatibility, layout, rendering, or
   benchmark outcomes. No lookup tables that return expected website output.
8. **Never silently swallow errors.** Recoverable parse errors are recorded and
   returned. Fatal limits are reported. I/O and network errors are propagated
   or shown to the caller. In tests, do not weaken assertions to make a failure
   pass.
9. **Never claim partial work is complete.** State what is implemented, what is
   tested, what is measured, and what is missing. "Not yet supported" is an
   acceptable and required status when true.
10. **Measure performance.** Any performance claim needs a reproducible
    benchmark command and recorded numbers. Optimization changes need
    before/after measurements in `docs/PERFORMANCE.md`.
11. **Keep a working build.** The workspace must build and pass its tests at the
    end of each work item. Do not leave broken crates, disabled tests, or
    commented-out assertions on the shared branch.
12. **Respect module boundaries.** A module or crate talks to another only
    through its documented public interface. Do not reach into private fields,
    duplicate another crate's responsibility, or add a back-channel to avoid an
    interface.
13. **Avoid monolithic files.** Split code by responsibility into focused
    modules. A file that is growing into several unrelated jobs must be split
    before it becomes hard to review.
14. **Every subsystem has tests.** New behavior needs tests at the right level.
    Fixing a bug needs a regression test that fails without the fix.

## 3. Workspace map

Active crates (Phases 1–8):

| Path | Responsibility |
| --- | --- |
| `Cargo.toml` (root) | Workspace definition, the small `vanta` facade crate, and the `vanta` binary (`src/main.rs` -> `vanta_app::run_cli`) |
| `src/` | Facade re-exports for the active crates and the thin `vanta` binary entry point; no engine logic |
| `crates/vanta-core/` | Shared low-level types: byte spans, source locations |
| `crates/vanta-dom/` | Arena-backed document tree, document-tagged `NodeId` handles, DOM interface views, traversal, checked mutations, attributes/class list, events foundation |
| `crates/vanta-html/` | HTML input handling, tokenizer, character references, tree builder, fragment parsing/`innerHTML`/`outerHTML`, serializer, diagnostics |
| `crates/vanta-css/` | CSS Syntax 3 preprocessing/tokenizer/parser, An+B, selectors, specificity, DOM selector matching with limits |
| `crates/vanta-style/` | `@media` subset, stylesheet/inline parsing, cascade, inheritance, CSS-wide keywords, computed values for 53 supported longhands including Phase 4 layout properties |
| `crates/vanta-layout/` | Box tree and box model, block flow/margin collapsing, inline formatting/line breaking/white-space, `FontMetrics`/`SimpleFontMetrics`, relative/absolute/fixed positioning, flexbox, overflow/scroll/clip metrics and offsets, basic paint order, layout diagnostics, snapshot |
| `crates/vanta-js/` | First-party JavaScript subset engine (tokenizer, parser/AST, early errors, tree-walking interpreter, built-ins, Phase 2 DOM bindings, deterministic event loop); no third-party dependencies, `#![forbid(unsafe_code)]`; gaps in `docs/specs/06-javascript.md` and `docs/KNOWN_GAPS.md` |
| `crates/vanta-renderer/` | Display list from layout paint order, CPU reference rasterizer, dirty regions, real-font and built-in 5×7 ASCII bitmap fallback rendering, `FontStore` with embedded defaults, in-house PNG/DEFLATE decoder with limits, wgpu headless + readback renderer, winit window runner, and `SurfacePresenter` (`#![forbid(unsafe_code)]`; `wgpu =31.0.1` and `winit =0.30.13` confined here, while `vanta-app` uses winit's event loop) |
| `crates/vanta-network/` | First-party URL subset, HTTP/1.1 client, keep-alive pool, redirects, in-memory cookies/cache, bounded gzip/zlib/DEFLATE decoder, mandatory rustls TLS verification with OS/explicit trust roots (`#![forbid(unsafe_code)]`; third-party deps `rustls =0.23.49`, `rustls-native-certs =0.8.5` confined here) |
| `crates/vanta-loader/` | Page loader and script execution wiring: document fetch/parse, linked stylesheets, inline/external scripts in document order through `vanta-js::Runtime::run_script`, event loop drain, typed page errors, plus Send two-phase fetch helpers used by the browser worker (`#![forbid(unsafe_code)]`; no third-party deps) |
| `crates/vanta-storage/` | SQLite profile schema v1 (`history` and `session_tabs` only), integrity/version checks, transactional saves, typed `StorageError`; bundled `rusqlite =0.39.0` confined here (`#![forbid(unsafe_code)]`) |
| `crates/vanta-browser/` | Toolkit-independent `BrowserSession`: tabs, navigation/URL history, address-bar editing, first-party chrome model/composition, loading bar, trusted error pages, unified host event dispatch over DOM/JS hooks, damage tracking, SQLite save/restore wiring, headless CPU paint; no `winit`/`wgpu` deps (`#![forbid(unsafe_code)]`) |
| `crates/vanta-app/` | winit 0.30.13 event loop, window lifecycle, resize/input/text/IME-commit mapping, shortcuts, wake-proxy redraw scheduling, `SurfacePresenter` calls, CLI parsing and profile path selection (`#![forbid(unsafe_code)]`) |
| `tests/` | Top-level integration tests and fixtures that use the public facade/APIs (`render_phase5.rs`, PNG fixtures; `network_phase7.rs`/`loader_phase7.rs` with local HTTP server support in `tests/support/mod.rs`; `browser_phase8.rs` headless browser/chrome/events/pages; `storage_phase8.rs` SQLite profile tests; TLS fixtures under `tests/fixtures/tls/`, network fixtures under `tests/fixtures/network/`) |
| `benches/` | Reproducible benchmark harnesses (`phase1`, `phase3`, `phase4`, `phase5`, `phase6`, `phase7`, and `phase8` benchmarks) |
| `examples/` | `parse_html`, `dump_tree`, `dump_css`, `render_window`, `run_js`, and `fetch_url` runnable diagnostics/probe tools |
| `tools/` | Development-only scripts (`generate_entities.py`, external WPT `tree_construction_probe.py`, external `css-parsing-tests` `css_parsing_probe.py`) |
| `docs/` | Architecture, ADRs, subsystem specs, security, testing, performance, roadmap |
| `docs/ADR/` | Architecture decision records |
| `docs/specs/` | Detailed subsystem specifications |

Phase 6 added `crates/vanta-js`; Phase 7 added `crates/vanta-network` and
`crates/vanta-loader`; Phase 8 added `crates/vanta-storage`,
`crates/vanta-browser`, and `crates/vanta-app`, plus the root `vanta` binary.
Phase 9 added `crates/vanta-security`; Phase 10 added `crates/vanta-font`. `vanta-testing` remains planned, as do other long-term crates in
`docs/ARCHITECTURE.md` and `docs/ROADMAP.md`. Do **not** create empty crates or
placeholder modules. Create a crate only when it contains real, tested code
and its interfaces are specified.

Current scope reminder: Phases 1–9 are implemented for their documented
scopes: HTML/DOM/fragments (`vanta-core`, `vanta-dom`, `vanta-html`), CSS/style
(`vanta-css`, `vanta-style`), layout (`vanta-layout`), renderer
(`vanta-renderer`), JavaScript (`vanta-js`), networking/loading
(`vanta-network`: HTTP/1.1 subset, SameSite/PSL cookies, cache privacy;
`vanta-loader`: CSP/CORS/mixed-content checks; `vanta-security`: CSP subset,
CORS/same-origin, mixed content, secure contexts), and browser shell/storage
(`vanta-storage`: SQLite schema v2 history, session tabs, origin web storage;
`vanta-browser`: tabs, navigation, Web Storage, CSP inline style filtering;
`vanta-app` + `vanta` binary: winit event loop/input mapping,
`SurfacePresenter`; `vanta-headless` real-URL tool). Known gaps are in `docs/KNOWN_GAPS.md`. Grid layout and
sticky positioning are explicit known gaps. Phase 11 embeds OFL Space Grotesk
and JetBrains Mono as default page/UI fonts and rebuilds chrome/error pages
from design tokens in `vanta-browser/src/theme.rs`; see
`docs/CHROME_DESIGN.md`. Complex shaping, WOFF2, system fonts, and full CSS
compositing are not present. The wgpu/winit window and GPU presentation paths
were compiled/linted but **not executed** on the GPU-less, display-less build
VM; no window was observed. Browser chrome still has no bookmarks,
downloads, settings/history UI, private profiles, devtools, or in-flight
network cancellation. Persistence is limited to history, session tabs, and origin `localStorage`
(SQLite schema v2). Phase 9 adds `vanta-security`, SameSite/PSL cookies, cache
privacy, JS step budget, layout depth limit, and headless real-page runs.
Permissions prompts, OS sandboxing, and site-isolated processes are **not**
present; the browser remains a single process. See
`docs/specs/09-security-and-real-sites.md` and `docs/SECURITY_REVIEW_PHASE9.md`.
Only `vanta-renderer` (`wgpu`/`winit`), `vanta-network`
(`rustls`/`rustls-native-certs`), and `vanta-storage` (`rusqlite =0.44.0`
bundled SQLite) have third-party dependencies (`Cargo.lock`: 274 entries = 16
workspace + 258 registry). `vanta-security` has zero third-party deps. MSRV is
Rust 1.89.

## 4. Ownership and coordination

Multiple agents may work at the same time. To prevent conflicts:

- **One agent per file.** Do not edit a file another agent owns for the current
  work item. If a change crosses ownership, report it or request the owning
  agent to make it.
- **Announce interface changes.** Before changing a public type, function
  signature, error code, or crate dependency, state the old and new contract in
  the hand-off report. Update the matching spec and ADR first or in the same
  change.
- **Do not revert other agents' work.** If another change breaks your work,
  report the conflict and the failing command instead of deleting their files.
- **Stay in this repository.** Work only in the VANTA workspace. Do not touch
  other repositories or other chats' folders. The only remote repository for
  this project is `Nom-nom-hub/vanta`.
- **Respect layer directions.** Dependency edges follow the architecture:
  `vanta-html -> vanta-dom -> vanta-core`, `vanta-css -> vanta-dom` and
  `vanta-css -> vanta-core`, `vanta-style -> vanta-css`, `vanta-layout ->
  vanta-style, vanta-dom`, `vanta-core`, `vanta-dom`, `vanta-network` ->
  external TLS crates only, `vanta-loader` -> `vanta-network`, `vanta-html`,
  `vanta-dom`, `vanta-style`, `vanta-js`, and facade -> public crates. Never
  add an upward dependency or a cycle. `vanta-network` must not depend on
  HTML/CSS/DOM/JS; only `vanta-loader` composes fetched bytes with engine
  subsystems. TLS verification must stay enabled in every code path, test, and
  example; never add an insecure option.
- **Shared files** (`Cargo.toml`, `Cargo.lock`, this file, ADR indexes) need
  extra care: keep edits small and mention them in the report.
- **Hand-off report.** Every agent reports: files changed, behavior changed,
  commands run and their results, known gaps, and anything the next owner must
  do.

## 5. Required workflow

1. **Read first.** Read the relevant `docs/specs/*.md`, the ADR index in
   `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, and any existing code and tests in
   the area. Do not guess contracts.
2. **Plan the smallest change.** For multi-step work, write the task list with
   acceptance criteria and verification. Keep one work item small enough to
   review.
3. **Use the right skill.** Typical matches: `architect` for boundaries and
   trade-offs, `api-designer` for public contracts, `planner` for task
   breakdowns, `test-writer` for acceptance tests, `implementer` for focused
   changes, `code-reviewer` for diff review, `security-reviewer` for untrusted
   input and trust boundaries, `docs-writer` for docs derived from code, and
   `dependency-manager` for dependency changes.
4. **Test-first for behavior.** Add a failing test that states the expected
   behavior, run it, then implement. For pure documentation changes, reading the
   diff is enough.
5. **Run focused checks while working.** Use the smallest relevant command
   (for example `cargo test -p vanta-html tokenizer`).
6. **Run workspace checks before hand-off** (when the tools are installed):

   ```sh
   cargo build --workspace
   cargo test --workspace
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   ```

   If a tool is not installed, say so in the report. Do not claim a check passed
   when it did not run. The external WPT probe is optional and not part of the
   normal test suite. External WPT tree construction:
   `cargo build --example dump_tree && python3
   tools/tree_construction_probe.py <fixture-dir>`. External CSS parsing:
   `cargo build --example dump_css && python3
   tools/css_parsing_probe.py <fixture-dir>`.
7. **Benchmark performance changes.** Build in release mode and run the
   relevant harness (`cargo bench --bench phase1`, `--bench phase3`, or
   `--bench phase4`). Record command, environment, and numbers in
   `docs/PERFORMANCE.md` if the change claims a speed or memory effect.
8. **Update documentation.** If behavior, a public contract, an error code, a
   limit, or a known gap changes, update the spec, README status, ADR, or
   `docs/KNOWN_GAPS.md` as appropriate.
9. **Keep the tree working.** Never commit code that leaves the workspace
   uncompilable or tests red.

## 6. Code standards

- **Types.** Prefer strong types over booleans and raw integers (`NodeId`,
  `ByteSpan`, enums for parser states and error codes). Make invalid states hard
  to represent.
- **Ownership.** Keep data ownership clear. The DOM is an arena; nodes refer to
  each other by `NodeId`, not by reference cycles or `Rc`. Tokenizer and tree
  builder own their state explicitly.
- **Errors.** Library paths that process untrusted input must not use
  `unwrap()` or `expect()` on fallible operations. Return typed errors or record
  a typed parse diagnostic and recover as far as the contract allows. Panics are
  bugs. A `Result` must not be discarded with `let _ =` unless the spec says
  the error is intentionally irrelevant, and then it needs a comment.
- **No `unsafe`.** `#![forbid(unsafe_code)]` in every crate root. See rule 5
  for the exception process.
- **Resource limits.** All untrusted-input loops need a bound or a clear
  justification for why they terminate. Tokenizer and tree builder must respect
  `max_nodes` and error-recording limits. Recursive walks over untrusted trees
  are forbidden where depth is attacker-controlled; use iterative algorithms.
- **Encoding.** HTML input is UTF-8 at this phase. Preprocessing must follow the
  documented contract (BOM removal, CR/CRLF normalisation). Byte offsets in
  diagnostics must be valid UTF-8 boundaries.
- **Naming.** Follow Rust conventions. Use web-standard names (`local_name`,
  `namespace`, `quirks_mode`, `foster_parenting`, `insertion_mode`) so code maps
  to specs. Error codes use `UpperCamelCase` enum variants and stable
  `snake_case` identifiers for serialisation or tests.
- **File size.** Prefer files under roughly 500 lines when the split follows a
  real responsibility (for example tokenizer states, tree-builder modes,
  serializer). Generated data tables are exempt. Do not split by arbitrary line
  count.
- **Doc comments.** Public items have doc comments that state behavior,
  errors, and limits. Crate roots explain scope and non-goals. Comments explain
  why, not what the next line does.
- **Diagnostics.** Parse errors carry a code and span. When diagnostics overflow
  the configured cap, record the drop count; never hide lost errors.
- **Tests.** Test names describe behavior: `should_..._when_...`. One behavior
  per test. Tests assert public behavior, not private internals. See
  `docs/TESTING.md`.

## 7. Review requirements

Every non-trivial change needs a code review and, when it touches parsing,
serialization, untrusted input, storage, networking, or process boundaries, a
security review. Mechanics come first.

### Code review checklist (use `code-reviewer`)

- [ ] Build, tests, and clippy pass (or missing tools are reported).
- [ ] Every acceptance criterion is implemented and verified.
- [ ] New behavior has tests; bug fixes have regression tests.
- [ ] No unrelated refactors or formatting churn.
- [ ] Boundary conditions, empty input, invalid input, and integer limits are
      handled.
- [ ] Public contracts and docs match the code.
- [ ] No scope creep into later phases.

### Security review checklist (use `security-reviewer`)

- [ ] Untrusted input is treated as untrusted at every trust boundary.
- [ ] No new panics, unchecked indexing, or unbounded allocation reachable from
      input.
- [ ] Duplicate attributes, invalid UTF-8 boundaries, entity edge cases, and
      malformed markup are handled without silent corruption.
- [ ] Serialization escapes text and attributes per spec; no XSS-friendly
      shortcut.
- [ ] No hardcoded secrets or credentials.
- [ ] No path traversal from untrusted names; no injection into SQL, commands,
      or markup construction.
- [ ] TLS verification remains enabled everywhere it appears.
- [ ] No new `unsafe`; if proposed, ADR and review are present.

Minimum sign-off: one code review approval plus one security review approval
when the security checklist applies. The reviewer states `approved` or
`rejected` with concrete corrections; rejected work is not merged.

## 8. Commits, branches, and pull requests

- Remote: `Nom-nom-hub/vanta`. Default branch: `main`.
- Work on a focused branch or the assigned chat branch. Do not push or force-push
  unless the owner asks.
- Keep commits small and single-purpose. Use a short type prefix such as
  `docs:`, `feat:`, `fix:`, `test:`, `perf:`, or `chore:`.
- Do not commit secrets, tokens, private keys, local editor files, or build
  output (`target/`). `Cargo.lock` is committed for reproducible workspace
  builds.
- Commit messages say why the change exists. Do not leave generated files or
  non-source artefacts that are not part of the product.

## 9. Communication and honesty

Reports use short, direct sentences in the user's language. A report states:

1. What changed (files and behavior).
2. What was verified, with exact commands and observed results.
3. What was not verified or not done.
4. Known gaps, follow-ups, and required decisions.

If a test, benchmark, or tool did not run, say so. If a feature is partial, say
which part works and which part does not. Do not use "done", "fixed", or "works"
for behavior that was not observed.


## Phase 10 operating notes

- Image decoders live in `crates/vanta-renderer/src/{png,jpeg,gif,svg,webp}.rs`
  and dispatch through `decode_image`; keep them bounded by `ImageLimits` and
  add fuzz/regression tests for malformed input. WebP pixel decoding is not
  implemented and must stay an honest `Unsupported` error.
- Font parsing/rasterization lives in `crates/vanta-font`; the renderer's
  `FontStore` and browser `PageFontMetrics` bridge it. WOFF2/CFF2 and complex
  shaping are explicit gaps.
- Asset fetches must go through `vanta-loader` planning and the existing
  CSP/CORS/mixed-content checks; do not bypass the loader or add hardcoded
  assets. External stylesheet `@import`/`@font-face`/background expansion is
  in `plan_css_dependencies`; inline `<style>` asset fetching is still a gap.
- Real-site artifacts for Phase 10 are in `docs/compat/phase10/`; keep the
  report honest about what improved and what did not.
