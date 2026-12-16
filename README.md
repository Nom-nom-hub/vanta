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
- **Phase 1 — HTML tokenizer, parser, tree construction, error recovery, and
  serializer:** implemented for the documented scope, with unit and
  integration tests and honest known gaps.
- **Phase 2 — DOM:** implemented for the documented Rust API scope: DOM
  interfaces, traversal, checked mutations, attributes/class list,
  document-tagged handles that reject foreign documents, HTML fragment
  parsing with `innerHTML`/`outerHTML`, and the event dispatch foundation.
- **Phases 3–9 — CSS/style, layout, renderer, JavaScript, networking,
  storage/browser, security/compatibility:** planned and not started. No empty
  placeholder crates exist.

The workspace has **zero external runtime or development dependencies**. The
workspace contains only `vanta`, `vanta-core`, `vanta-dom`, and `vanta-html`.

## What works now

- `vanta-core`: compact `ByteSpan` and line/column source locations.
- `vanta-dom`: safe arena `Document` with 8-byte document-tagged `NodeId`
  handles (a handle from another document is rejected), parent/child/sibling
  links, read-only `Node`/`Element`/`Text`/`Comment`/`DocumentType`/
  `DocumentFragment`/processing-instruction views, traversal iterators, checked
  mutations (`append`/insert/remove/replace/clone/import and fragment
  insertion), attributes with optional prefix and namespace
  (XLink/XML/XMLNS), `ClassList`, text content, document metadata, template
  contents, quirks mode, DOMException-name mapping, and event listeners with
  capture/target/bubble dispatch, stopping, and cancellation.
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
  - fragment parsing with context element rules (`FragmentContext`), separate
    fragment result documents, and `innerHTML`/`outerHTML` getters/setters
    with atomic DOM updates and diagnostics;
  - typed, bounded parse diagnostics with byte spans and a fatal node cap;
  - iterative HTML serializer with escaping, void elements, qualified
    attributes, raw-text parents, comments, processing instructions, name-only
    doctypes, template contents, and checked handle helpers.
- `examples/parse_html.rs` and `examples/dump_tree.rs`: stdin/file parser
  diagnostics and html5lib-style tree dump tools (including fragment context).
- `benches/phase1.rs`: standard-library-only benchmark harness.

The parser follows the WHATWG HTML Living Standard as reviewed on 2026-12-16,
including processing-instruction tokens/nodes and the folded select parsing
rules. It accepts already-decoded UTF-8 `&str`; it never executes scripts,
loads URLs, reads files, or expands external entities. This is **not** a
sanitizer.

## Not implemented (see docs/KNOWN_GAPS.md)

- JavaScript execution, Web IDL bindings, live collections, selectors,
  shadow DOM, custom elements, mutation observers, ranges, and
  `insertAdjacentHTML`/`document.write`.
- Event loop/timers, predefined UI event classes, default actions, inline
  event handler attributes, and shadow-DOM retargeting; events are a Rust
  foundation only.
- Encoding sniffing/decoding from bytes and streaming parse input.
- Upstream experimental `<selectedcontent>` select behavior.
- CSS/style, layout, rendering, networking, storage, browser UI, CSP,
  sandboxing, and site isolation.
- HTML sanitizer, fuzzing harness, and full conformance runners.
- Legacy `serialize_node` returns an empty string for an unknown handle;
  checked serializers and HTML mutation APIs report typed errors instead.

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

- `cargo test --workspace`: **118 passed, 0 failed**
  - `vanta-core`: 6 unit tests
  - `vanta-dom`: 2 unit tests
  - `vanta-html`: 32 unit tests
  - `tests/dom.rs`: 9
  - `tests/dom_interfaces.rs`: 10
  - `tests/events.rs`: 7
  - `tests/error_recovery.rs`: 8
  - `tests/fixtures.rs`: 2
  - `tests/fragments.rs`: 8
  - `tests/serializer.rs`: 9
  - `tests/tokenizer.rs`: 9
  - `tests/tree_construction.rs`: 16
- `cargo fmt --all -- --check`: pass (rustfmt 1.11.0-stable)
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
  (clippy 0.1.100)
- `cargo build --release --workspace`: pass
- External WPT tree-construction probe: **1973 total, 1963 passed, 10 failed,
  0 skipped fragment tests**. Full-document cases: **1757/1767 passed**.
  Fragment cases: **206/206 passed**. Failures: six `scripted_*` cases need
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
