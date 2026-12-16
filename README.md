# VANTA

VANTA is an independent, lightweight web browser and rendering engine written
from scratch in Rust. It uses no Chromium, CEF, WebKit, Blink, Gecko, Servo,
Electron, Tauri, or other existing engine. The HTML parser, DOM, CSS, layout,
renderer, and JavaScript runtime are custom subsystems; general-purpose
libraries such as `wgpu`, `winit`, SQLite, and Rust HTTP/TLS crates are allowed
only at the edges in later phases.

**Repository:** <https://github.com/Nom-nom-hub/vanta> · **Licence:** MIT

## Current status (2026-12-16)

- **Phase 0 — architecture and planning:** complete. See [docs/](docs/).
- **Phase 1 — HTML tokenizer, parser, tree construction, error recovery,
  serializer, and minimal arena DOM:** implemented for the documented scope,
  with unit and integration tests, a release benchmark baseline, and honest
  known gaps.
- **Phases 2–9 — DOM interfaces, CSS/style, layout, renderer, JavaScript,
  networking, storage/browser, security/compatibility:** planned and not
  started. No empty placeholder crates exist.

Phase 1 has **zero external runtime or development dependencies**. The
workspace contains only `vanta`, `vanta-core`, `vanta-dom`, and `vanta-html`.

## What works now

- `vanta-core`: compact `ByteSpan` and line/column source locations.
- `vanta-dom`: safe arena `Document` with compact `NonZeroU32` `NodeId`,
  parent/child/sibling links, checked mutations, attributes with optional
  prefix and namespace (XLink/XML/XMLNS), text, comments, doctypes, processing
  instructions, template contents fragments, quirks mode, and iterative
  invariant checking.
- `vanta-html`:
  - input preprocessing (leading BOM removal, CRLF/CR-to-LF normalization);
  - WHATWG-aligned tokenizer (tags, attributes, comments, doctypes, CDATA
    gating, RCDATA, RAWTEXT, script-data escaped/double-escaped states,
    PLAINTEXT, processing instructions);
  - generated 2,231-entry WHATWG named character reference table plus numeric
    reference handling;
  - tree construction for HTML documents including implied
    `html`/`head`/`body`, quirks-mode classification, active formatting
    elements and adoption agency, tables with foster parenting, current
    in-body select rules, template contents, framesets, processing
    instructions, and SVG/MathML foreign content with integration points;
  - typed, bounded parse diagnostics with byte spans and a fatal node cap;
  - iterative HTML serializer with escaping, void elements, qualified
    attributes, raw-text parents, comments, processing instructions, name-only
    doctypes, and template contents.
- `examples/parse_html.rs` and `examples/dump_tree.rs`: stdin/file parser
  diagnostics and html5lib-style tree dump tools.
- `benches/phase1.rs`: standard-library-only benchmark harness.

The parser follows the WHATWG HTML Living Standard as reviewed on 2026-12-16,
including processing-instruction tokens/nodes and the folded select parsing
rules. It accepts already-decoded UTF-8 `&str`; it never executes scripts,
loads URLs, reads files, or expands external entities. This is **not** a
sanitizer.

## Not implemented (see docs/KNOWN_GAPS.md)

- Fragment parsing (`innerHTML`/`outerHTML`, context elements).
- Encoding sniffing/decoding from bytes and streaming parse input.
- Script execution; the scripting flag only selects `<noscript>` parsing
  behavior.
- Upstream experimental `<selectedcontent>` select behavior.
- Full script-facing DOM interfaces, events, CSS/style, layout, rendering,
  JavaScript, networking, storage, browser UI, CSP, sandboxing, and site
  isolation.
- HTML sanitizer, fuzzing harness, and full conformance runners.
- `NodeId` has no owner tag: out-of-range foreign IDs are rejected, but
  in-range IDs from another document are a documented caller-contract
  limitation. Serialization of unknown IDs returns an empty string.

No claim of full html5lib/WPT conformance or modern-website compatibility is
made.

## Quick start

```sh
cargo test --workspace
cargo build --release --workspace
cargo run --example parse_html -- tests/fixtures/simple.html
printf '<p>Hello &amp; <b>world' | cargo run --example parse_html
printf '<p>Hello &amp; <b>world' | cargo run --example dump_tree
cargo bench --bench phase1
```

External WPT tree-construction probe (development-only; fixtures are not
vendored):

```sh
cargo build --example dump_tree
python3 tools/tree_construction_probe.py <path-to-WPT-tree-construction-directory>
```

## Verification snapshot (2026-12-16)

- `cargo test --workspace`: **92 passed, 0 failed**
  - `vanta-core`: 6 unit tests
  - `vanta-dom`: 1 unit test
  - `vanta-html`: 32 unit tests
  - `tests/dom.rs`: 9
  - `tests/error_recovery.rs`: 8
  - `tests/fixtures.rs`: 2
  - `tests/serializer.rs`: 9
  - `tests/tokenizer.rs`: 9
  - `tests/tree_construction.rs`: 16
- `cargo fmt --all -- --check`: pass (rustfmt 1.11.0-stable)
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
  (clippy 0.1.100)
- `cargo build --release --workspace`: pass
- External WPT tree-construction probe: **1973 total, 1757 passed, 10 failed,
  206 skipped fragment tests**. Failures: six `scripted_*` cases need
  JavaScript execution; four `webkit02.dat` cases expect upstream
  `<selectedcontent>` behavior absent from the reviewed live specification.
- Benchmark baseline (AMD Ryzen 7 3800X, 2 logical CPUs, rustc 1.100.1,
  release/bench profile): see [docs/PERFORMANCE.md](docs/PERFORMANCE.md). It
  records full environment, method, and median/mean/min/p95/MiB/s numbers.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Specifications](docs/specs/)
- [Architecture decision records](docs/ADR/)
- [Phase 1 plan](docs/PHASE1_PLAN.md) and [task plan](docs/plans/phase-1.json)
- [Testing strategy and results](docs/TESTING.md)
- [Performance measurement](docs/PERFORMANCE.md)
- [Known gaps](docs/KNOWN_GAPS.md)
- [Standards and conformance map](docs/STANDARDS.md)
- [Security threat model](docs/SECURITY.md)
- [Dependency policy](docs/DEPENDENCIES.md)
- [Roadmap](docs/ROADMAP.md)
- [Agent coordination rules](AGENTS.md)

## Licence

MIT. See [LICENSE](LICENSE).
