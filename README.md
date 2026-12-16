# VANTA

VANTA is an independent, lightweight web browser and rendering engine written
from scratch in Rust. It uses no Chromium, CEF, WebKit, Blink, Gecko, Servo,
Electron, Tauri, or other existing engine. The HTML parser, DOM, CSS, layout,
renderer, and JavaScript runtime are custom subsystems; general-purpose
libraries such as `wgpu`, `winit`, SQLite, and Rust HTTP/TLS crates are allowed
only at the edges; Phase 5 uses `wgpu` and `winit` inside `vanta-renderer`.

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
  typed computed values for 53 longhands plus shorthands (30 core properties
  from Phase 3 plus 23 layout properties added for Phase 4).
- **Phase 4 — layout:** implemented for the documented scope in the new
  `vanta-layout` crate: box model/box tree, block flow with margin collapsing,
  inline formatting/line breaking/white-space with pluggable `FontMetrics`
  (`SimpleFontMetrics` built in), relative/absolute/fixed positioning and
  basic z-order, flexbox for the full supported flex property set, overflow/
  clipping/scroll extents and offsets, typed diagnostics, geometry tests, and
  a golden box-tree snapshot test. **Grid layout and sticky positioning are
  explicit known gaps** (diagnostics plus fallback), listed in
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 5 — renderer:** implemented for the documented scope in the new
  `vanta-renderer` crate: display list from the Phase 4 layout tree and paint
  order (fills, four-side borders, text runs, images/placeholders, balanced
  clips), CPU reference rasterizer with source-over alpha and stats,
  dirty-region repaint, built-in 5×7 ASCII bitmap font matching
  `SimpleFontMetrics` advances (non-ASCII not drawn and counted as missing),
  in-house PNG decoder + bounded DEFLATE inflater with limits, wgpu headless
  offscreen/readback path, and a winit window path. Headless pixel tests pass
  on HTML fixtures. **The wgpu and winit paths compile and pass clippy but were
  not executed on the build VM (no GPU adapter, no display server); real font
  shaping, non-PNG formats, and full CSS compositing are explicit known gaps**
  listed in [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phase 6 — JavaScript:** implemented for the documented subset in the new
  `vanta-js` crate: first-party tokenizer, spanned AST, recursive-descent
  parser with early errors, tree-walking interpreter, objects/prototypes,
  closures, exceptions with stack traces, selected built-ins, DOM bindings
  through the Phase 2 DOM, and a deterministic host-driven event loop with
  promises, microtasks, and timers. Classes, generators, async/await,
  templates, regex literals, destructuring, `for...in`, BigInt, Date/RegExp/
  Map/Set, and many other ECMAScript features are explicit known gaps; there
  is no test262 pass claim and no page-load script wiring yet. See
  [docs/specs/06-javascript.md](docs/specs/06-javascript.md) and
  [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- **Phases 7–9 — networking, storage/browser, security/compatibility:**
  planned and not started. No empty placeholder crates exist.

The workspace has **two direct third-party dependencies**, both confined to
`vanta-renderer`: `wgpu = "=31.0.1"` (features `std`, `wgsl`, `vulkan`, `gles`)
and `winit = "=0.30.13"` (features `x11`, `wayland`, `wayland-dlopen`,
`rwh_06`). `Cargo.lock` contains 238 transitive registry packages from those
feature sets. Phases 1–4 and 6 use zero third-party crates (`vanta-js` uses
only `std`, `vanta-dom`, and `vanta-css`). Workspace crates: `vanta`,
`vanta-core`, `vanta-dom`, `vanta-html`, `vanta-css`, `vanta-style`,
`vanta-layout`, `vanta-renderer`, `vanta-js`.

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
  `display`, `width`, `height`, margins, paddings, border
  widths/styles/colors on four sides, box sizing, position/inset, overflow,
  flex properties, gaps, order, z-index, white-space, and line-height;
  shorthands `margin`, `padding`, `border`, `border-width/style/color`,
  per-side border shorthands, `inset`, `overflow`, `flex`, `flex-flow`, and
  `gap`; optional UA stylesheet as data (`DEFAULT_USER_AGENT_CSS`),
  `display: none` layout-exclusion marking, and recomputation after DOM
  mutations.
- `vanta-layout`: deterministic layout engine consuming DOM + `StyleTree`.
  Builds the box tree with anonymous inline-run wrappers; lays out block flow
  with auto sizes, auto margins, and margin collapsing; inline formatting with
  greedy whitespace line breaking, white-space modes, text alignment, and
  `FontMetrics` measurement (`SimpleFontMetrics` built in); relative,
  absolute, and fixed positioning; flexbox (direction, wrap, justify/align/
  align-content, grow/shrink/basis, order, gaps, auto margins, reversal);
  overflow scroll extents, padding-box clipping, clamped scroll offsets;
  basic stacking contexts/paint order; diagnostics for grid, sticky, justify, 
  and block-inside-inline fallbacks; and `LayoutTree::snapshot()` text dumps.
- `vanta-renderer`: `build_display_list(tree, &ImageTable)` producing
  `FillRect`/`Border`/`TextRun`/`Image`/`PushClip`/`PopClip` commands and
  diagnostics; CPU `Canvas` (`paint`, `paint_scaled`, `paint_dirty`,
  `paint_dirty_scaled`) with `PaintStats`; `DirtyRegion`/`DamageTracker`;
  built-in 5×7 bitmap glyphs for printable ASCII; `png::decode_png` with
  CRC-32/Adler-32 checks and `ImageLimits` (8192×8192, 16M pixels, 64 MiB
  input), `ImageStore`/`ImageId`; `GpuRenderer::new_headless` and
  `render_to_texture` on wgpu 31.0.1; `window::run_window` on winit 0.30.13;
  typed `CanvasError`, `ImageError`, `GpuError`, `WindowError`.
- `examples/parse_html.rs`, `examples/dump_tree.rs`, `examples/dump_css.rs`,
  and `examples/render_window.rs`: parser diagnostics, html5lib-style tree
  dump, CSS parsing probe JSON output, and an HTML-file window viewer.
- `benches/phase1.rs`, `benches/phase3.rs`, `benches/phase4.rs`,
  `benches/phase5.rs`, and `benches/phase6.rs`: standard-library-only
  benchmark harnesses for HTML/DOM, CSS/style, layout, renderer display-list/
  paint/dirty repaint, and JS parse/run/event-loop tick.

The parser follows the WHATWG HTML Living Standard as reviewed on 2026-12-16,
including processing-instruction tokens/nodes and the folded select parsing
rules. It accepts already-decoded UTF-8 `&str`; it never executes scripts,
loads URLs, reads files, or expands external entities. This is **not** a
sanitizer.

## Not implemented (see docs/KNOWN_GAPS.md)

- JavaScript beyond the documented Phase 6 subset (no classes, generators,
  async/await, templates, regex literals, destructuring, spread/rest,
  `for...in`, BigInt, Date/RegExp/Map/Set, `eval`, GC, test262 run, or
  page-load script execution wiring); no Web IDL layer or live collections;
  shadow DOM, custom elements, mutation observers, ranges, and
  `insertAdjacentHTML`/`document.write`.
- Unified event loop with rendering/browser shell, predefined UI event
  classes, default actions, inline event handler attributes, window event
  targets, and shadow-DOM retargeting; Phase 6 JS listeners live in
  `vanta-js` separately from Phase 2 Rust listeners.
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
- Grid layout (`display: grid` uses block fallback with an explicit
  `UnsupportedDisplayGrid` diagnostic) and sticky positioning (`position:
  sticky` stays in normal flow with `UnsupportedPositionSticky`).
- Layout beyond the documented Phase 4 model: no floats, bidi/shaping,
  vertical-align, min/max sizes, incremental relayout, scrollbars, full CSS
  stacking order, iterative deep-tree safeguards, or WPT/reftest layout
  conformance suite. See [docs/KNOWN_GAPS.md](docs/KNOWN_GAPS.md).
- Renderer beyond the documented Phase 5 scope: no real font loading,
  shaping, bold/italic, antialiasing, or non-ASCII glyphs (only printable
  ASCII bitmap glyphs are drawn; the rest are counted as missing); no image
  formats beyond the non-interlaced 8-bit PNG subset (no 16-bit or interlaced
  PNG, JPEG, GIF, WebP, SVG, or image fetching/`<img>` intrinsic sizing); no
  opacity layers, transforms, blend modes, rounded corners/paths, background
  images/gradients, or full CSS stacking; no layout-driven damage tracking or
  GPU partial redraw; and the wgpu/winit runtime paths are unverified on
  hardware without a GPU adapter/display server (see docs/KNOWN_GAPS.md).
- Networking, storage, browser UI, CSP, sandboxing, and site isolation.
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
cargo bench --bench phase4
cargo bench --bench phase5
cargo run --example render_window -- tests/fixtures/simple.html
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

- `cargo test --workspace`: **180 passed, 0 failed, 0 ignored**
  - `vanta-core`: 6 unit tests
  - `vanta-dom`: 2 unit tests
  - `vanta-html`: 32 unit tests
  - `vanta-renderer`: 11 unit tests (font/advance parity, dirty regions,
    inflate stored block/limit/Adler, alpha blend, canvas validation)
  - `tests/render_phase5.rs`: 8 integration tests (pixel checks on
    `simple.html`/`malformed.html` and a layout fixture, clip/alpha/z-order,
    PNG variants and corruption/limits, dirty repaint, decoded image +
    placeholder, headless wgpu smoke test that skips with a message when no
    adapter exists)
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
  - `tests/layout_phase4.rs`: 9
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
- Benchmark baselines for Phase 1–2 HTML/DOM, Phase 3 CSS/style, Phase 4
  layout, and Phase 5 renderer (AMD Ryzen 7 3800X, 2 logical CPUs, rustc
  1.100.1, release/bench profile): see
  [docs/PERFORMANCE.md](docs/PERFORMANCE.md). Phase 5 CPU reference median:
  display list 1,081.0 ns (tiny) / 37,823.2 ns (medium); full paint
  590,039.6 ns / 1,250,238.6 ns; frame-medium 1,647,346.5 ns; dirty-only
  64×32 on a seeded medium canvas 83,698.4 ns (~14.9× lower than full CPU
  paint on the same VM). No GPU/window benchmark exists (no adapter/display).
- Phase 4 layout tests cover box model, margin collapsing, line breaking/
  white-space/alignment, relative/absolute/fixed positioning and z-order,
  flexbox row/column/wrap/grow/shrink/order/gaps/reverse/auto margins,
  overflow/clipping/scroll offsets, grid/sticky diagnostics, and a golden
  box-tree snapshot. Grid and sticky are not implemented.
- Phase 5 renderer tests prove the CPU pipeline end to end (HTML -> DOM ->
  CSS -> layout -> display list -> pixels): fixture background/border/text-band
  pixels, clipping, z-order, alpha blending, dirty repaint, PNG decode
  variants with exact pixels, malformed/limit rejection, and placeholders.
  The headless wgpu test skips with `NoAdapter` on this VM and does not claim
  a rendered frame; the winit window path was not executed (no display).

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
