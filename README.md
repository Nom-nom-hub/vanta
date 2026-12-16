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
- **Phase 3 — CSS/style:** implemented for the documented scope: custom CSS
  Syntax 3 tokenizer/parser and An+B, selector subset with Selectors 4
  specificity and Phase 2 DOM matching, `@media` subset, cascade origins/
  importance/inline styles, inheritance, `inherit`/`initial`/`unset`, and
  typed computed values for 30 longhands plus shorthands.
- **Phases 4–9 — layout, renderer, JavaScript, networking, storage/browser,
  security/compatibility:** planned and not started. No empty placeholder
  crates exist.

The workspace has **zero external runtime or development dependencies**. The
workspace contains only `vanta`, `vanta-core`, `vanta-dom`, `vanta-html`,
`vanta-css`, and `vanta-style`.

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
- `vanta-css`: CSS Syntax Level 3 preprocessing/tokenizer, component values,
  stylesheet/rule/declaration/at-rule parsing with recovery, An+B parsing,
  selector parsing and matching against the Phase 2 DOM, Selectors Level 4
  specificity, bounded diagnostics, nesting-depth and match-visit limits.
- `vanta-style`: `@media` subset (type, `not`/`only`, comma OR lists, `and`
  with width/height min/max/equality and orientation); other at-rules skipped
  with `UnsupportedAtRule`; cascade order UA/user/author normal+important with
  inline author styles, specificity, and source order; inheritance and
  CSS-wide keywords; computed values for `color`, `background-color`,
  `font-family`, `font-size`, `font-weight`, `font-style`, `text-align`,
  `display`, `width`, `height`, margins, paddings, and border
  widths/styles/colors on four sides; shorthands `margin`, `padding`,
  `border`, `border-width/style/color`, and per-side border shorthands;
  optional UA stylesheet as data (`DEFAULT_USER_AGENT_CSS`), `display: none`
  layout-exclusion marking, and recomputation after DOM mutations.
- `examples/parse_html.rs`, `examples/dump_tree.rs`, and
  `examples/dump_css.rs`: parser diagnostics, html5lib-style tree dump, and CSS
  parsing probe JSON output tools.
- `benches/phase1.rs` and `benches/phase3.rs`: standard-library-only benchmark
  harnesses for HTML/DOM and CSS/style.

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
- CSS beyond the documented subset: full CSS Color 4/5 spaces/functions and
  the full named-color table, `calc()`/`min()`/`max()`/`clamp()`,
  `revert`/`revert-layer`, `font-style: oblique`, cascade layers, animations/
  transitions, custom properties, selector namespaces/pseudo-elements,
  `:nth-child(... of ...)`, live form state, fieldset legend exception,
  unsupported `@media` feature evaluation (whole rule is skipped), and
  invalidation caching. Exact per-token spans inside nested at-rule blocks are
  not retained.
- Layout, rendering, networking, storage, browser UI, CSP, sandboxing, and
  site isolation.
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
cargo bench --bench phase3
```

External WPT tree-construction probe (development-only; fixtures are not
vendored):

```sh
cargo build --example dump_tree
python3 tools/tree_construction_probe.py <path-to-WPT-tree-construction-directory>

cargo build --example dump_css
python3 tools/css_parsing_probe.py <path-to-css-parsing-tests-directory>
```

## Verification snapshot (2026-12-16)

- `cargo test --workspace`: **152 passed, 0 failed**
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
  - `tests/css_tokenizer.rs`: 8
  - `tests/css_parser.rs`: 6
  - `tests/css_selectors.rs`: 7
  - `tests/css_style.rs`: 13
- `cargo fmt --all -- --check`: pass (rustfmt 1.11.0-stable)
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
  (clippy 0.1.100)
- `cargo build --release --workspace`: pass
- External WPT tree-construction probe: **1973 total, 1963 passed, 10 failed,
  0 skipped fragment tests**. Full-document cases: **1757/1767 passed**.
  Fragment cases: **206/206 passed**. Failures: six `scripted_*` cases need
  JavaScript execution; four `webkit02.dat` cases expect upstream
  `<selectedcontent>` behavior absent from the reviewed live specification.
- External CSS parsing probe (`tools/css_parsing_probe.py`): **277 total,
  277 passed, 0 failed across 9 files**; 14 files skipped with printed reasons
  (byte-encoding stylesheets and CSS Color 3/4/5 fixtures).
- Benchmark baselines for Phase 1–2 HTML/DOM and Phase 3 CSS/style (AMD
  Ryzen 7 3800X, 2 logical CPUs, rustc 1.100.1, release/bench profile): see
  [docs/PERFORMANCE.md](docs/PERFORMANCE.md). It records full environment,
  method, and median/mean/min/p95/MiB/s numbers; no speedup is claimed.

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
