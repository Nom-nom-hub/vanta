# Known Gaps — Phase 17 with Phases 1–16

Status date: 2026-12-16. Phase 17 fixed BBC News's sticky header gap, inline
block splitting, and grid-row sizing (55 `UnsupportedBlockInsideInline` and 4
page errors to 0; 21 images, 55/58 scripts), added grid intrinsic track
keywords/dense packing/sticky clamping, added JS `WeakMap`/`WeakSet`/`Function`/
`Proxy`/`Reflect`/typed arrays/BigInt basics, added live DOM collections,
`DocumentFragment`, `append`/`prepend`/`before`/`after`/`replaceWith`, form
POST/`FormData`, real `scrollIntoView`, and WebP VP8L lossless/compressed alpha.
Real GPU/window execution still needs the owner's Windows run documented in
[WINDOW.md](WINDOW.md). This file lists what the Phase 7–9 networking stack,
loader, security layer, browser shell/storage, Phase 6 JavaScript engine, Phase
5 renderer, Phase 4 layout, and Phase 3 CSS/style do not do, and where Phases
1–2 still have measured failures. Nothing here is claimed as working. Scope
decisions are in ADR-0014 through ADR-0040.

## 1. Missing capabilities

| Area | Gap | Effect |
| --- | --- | --- |
| Script execution and Web IDL | `vanta-js` implements a documented JavaScript subset with hand-written DOM bindings; there is no Web IDL layer. Phase 7 `vanta-loader` fetches and executes inline and external classic `<script>` elements in document order after parsing; HTML tree construction does not execute parser-blocking scripts, and there are no `defer`/`async`/module semantics. Phase 15 adds basic `document.write`/`writeln`, which append parsed content to `body` after parsing rather than inserting at the parser position. DOM interfaces remain Rust views plus `vanta-js` wrappers. Phase 17 adds live JS wrappers for `getElementsByClassName`/`getElementsByTagName`/`children`/`childNodes`, `WeakMap`/`WeakSet`, `Function`, basic `Proxy`/`Reflect`, typed arrays/`ArrayBuffer`/`DataView`, and BigInt basics. | `PageLoader` runs page scripts and returns the mutated document/runtime; the six `scripted_*` WPT tree-construction cases still fail because the parser itself does not execute scripts. `querySelectorAll` still returns an array snapshot; `WeakMap`/`WeakSet` hold strong references because there is no GC; BigInt is limited to signed 128-bit; only `Uint8Array`/`Int32Array`/`Float64Array` are implemented. |
| Live collections | Phase 17 JS `children`, `childNodes`, `getElementsByClassName`, and `getElementsByTagName` return live wrappers that update after mutation. `querySelectorAll` remains a plain snapshot, and Rust-level DOM views remain borrowed iterators. | Most common live collection reads work; snapshot `querySelectorAll` and full `NodeList`/`HTMLCollection` classes are still absent. |
| Advanced DOM APIs | No shadow DOM, custom elements, mutation observers, ranges, or cross-window adoption. `DocumentFragment` creation/insertion and `insertAdjacentHTML` exist; `document.write`/`writeln` only append to `body` after parsing. | Not available; `Document::import_node` and `innerHTML`/`outerHTML` are the available copy/replacement operations. |
| Full event plumbing | Phase 2 Rust events remain a synchronous callback foundation. Phase 6 adds JS listeners, `Event`, capture/target/bubble dispatch, `once`/`passive`, and microtasks/timers inside `vanta-js`, but JS listeners live in `Runtime.listeners` and are separate from the Phase 2 DOM listener map. Phase 15 adds `MouseEvent`/`KeyboardEvent` constructors with button/modifier fields, checkbox/radio default toggling, and form GET navigation; still no browser/render integration loop, `CustomEvent` hierarchy, `DOMContentLoaded`/`load`, `isTrusted`, inline handler attributes beyond Phase 14, window event targets, or shadow-DOM retargeting (`composed` is stored but unused). | Dispatching from Rust with only Phase 2 listeners does not invoke JS listeners, and vice versa; `Runtime::dispatch_event` must be used for JS events. Rendering does not yet drive or observe the JS event loop. |
| `<selectedcontent>` | Experimental select behavior is not implemented; the reviewed live parsing specification snapshot does not describe it. | Four `webkit02.dat` fixture cases (`#44`–`#47`) fail. Revisit when specification and upstream fixtures align. |
| Encoding | HTML and CSS input is UTF-8 `&str`. `vanta-network::Response::text` accepts only UTF-8/us-ascii charset parameters, strips a leading BOM, and rejects other charsets/invalid UTF-8. No WHATWG Encoding sniffing/decoding, BOM byte sniffing for other encodings, meta charset, or legacy encoding conversion. | Non-UTF-8 pages fail with `NetworkError::UnsupportedCharset`/`InvalidText` instead of decoding; CSS stylesheet bytes use the same UTF-8 text check. `stylesheet_bytes.json` is skipped by the CSS probe. |
| Streaming | No incremental/pull HTML or CSS parser tied to network input. | Complete strings must be available; fragment and stylesheet parsing are synchronous. |
| Sanitizer | Serialization, `innerHTML`, and `outerHTML` are not HTML sanitizers and make no safety guarantee for embedding output in HTML. CSS parsing is not a sanitizer either. | Do not treat output as sanitized HTML/CSS. |
| Fuzzing/property tests | No cargo-fuzz targets or property test suite are present. | Panic freedom is covered by hand-written edge cases and external fixture probes, not exhaustive fuzzing. |
| Later subsystems | JavaScript exists for the documented Phase 6–17 subset only (see section 11); renderer adds Phase 10 images/web fonts, Phase 11 default fonts/chrome, Phase 15 lossy WebP, and Phase 17 lossless VP8L/compressed alpha; layout exists for Phase 4 scope plus Phase 15/17 grid, sticky clamping, and inline block splitting; networking and page loading exist for the documented Phase 7 subset plus Phase 9 policy and Phase 10 assets. Phase 8 adds browser shell code (headless session tested; real window/GPU execution still requires Windows hardware) and SQLite history/session persistence; Phase 11 rebuilds chrome/error pages and bundles default fonts; Phase 16 fixes GPU atlas UVs and adds `--gpu-selfcheck` plus CPU window fallback. CSP is a subset, and permissions, sandboxing, and site isolation do not exist. | No full modern-website compatibility claim exists. |

## 2. Phase 5 renderer gaps

| Area | Gap | Effect |
| --- | --- | --- |
| GPU path verification | **Updated by Phase 16:** the atlas packer, 256-byte-padded upload layout, UV math, vertex builder, nearest sampling, clipping, and source-over blend are shared with `software_gpu_render`, which matches the CPU reference with 0 mismatches in `tests/render_phase16.rs`; mutation tests catch wrong pitch, swapped channels, and offset rects. The wgpu headless renderer and winit window path still were not executed on the build VM: no wgpu adapter (`GpuError::NoAdapter`) and no display server exist. `vanta --gpu-selfcheck` prints a clear skip here. | Atlas/UV/text logic is verified in software; real WGSL shader execution, device readback, surface presentation, and `docs/screenshots/window-gpu.png` still require the owner's Windows run (`docs/WINDOW.md`). |
| Text / fonts | **Updated by Phase 10/11:** embedded Space Grotesk (Regular/Medium/Bold) and JetBrains Mono (Regular/Medium) are the default page/UI faces, author TTF/OTF/WOFF web fonts load through `FontStore`, and the 5×7 bitmap font is only a last-resort fallback. Remaining gaps: WOFF2/CFF2, system font discovery, complex shaping (Arabic/Indic/ligatures/bidi), variable fonts, full fallback chains, text-decoration, subpixel positioning. Glyphs outside bundled/web-font coverage fall back to bitmap or `missing_glyphs`. | Latin and chrome text now use real outlined fonts; complex scripts, WOFF2 sites, and non-Latin fallback remain limited. |
| Images | In-house PNG decoder supports only non-interlaced 8-bit grayscale/RGB/gray+alpha/RGBA and indexed 1/2/4/8-bit with `PLTE`/`tRNS`, filters 0–4. Phase 10 adds baseline JPEG, first-frame GIF, SVG-for-`<img>`, and WebP container validation; Phase 15 adds lossy VP8 key-frame decoding (including `VP8X` + uncompressed `ALPH` alpha); Phase 17 adds VP8L lossless (transforms, LZ77, color cache, meta-Huffman groups) and VP8L-compressed `ALPH` method 1. 16-bit PNG, Adam7 interlacing, animated WebP, `ALPH` preprocessing, progressive JPEG, animated GIF, SVG text/CSS/filters, and ICC/color management remain unsupported (`ImageError::Unsupported` where applicable). PNG/inflate/WebP are not fuzzed yet. | Real web images now include PNG/JPEG/GIF/SVG subset, lossy VP8 WebP, lossless VP8L WebP, and compressed alpha; animation and other formats still show placeholders or image errors. |
| Compositing and paint | Paint order is Phase 4's basic stacking order; no full CSS stacking order, `opacity` layers, transforms, blend modes, filters, rounded corners, paths, outlines, box-shadows, visibility/opacity handling, or background images/gradients. Backgrounds are solid fills over the border box with no `background-clip`/`background-origin`; borders are four solid color strips only. There is no CSS background propagation from `body` to the viewport (canvas defaults to opaque white). Inline box backgrounds use the union rectangle of fragments. No antialiasing. | Only simple solid-color pages paint accurately. Layered transparency beyond per-color alpha is not modeled. |
| Clipping | Axis-aligned clip rectangles only, derived from Phase 4 `clip_rect` (padding box) and the viewport. No rounded clips, `clip-path`, border-radius clipping, `overflow: clip` margin nuances, or non-rectangular masks. The clip stack is precomputed cumulatively (effective depth ≤ 1 command frame) with a 256-entry rasterizer safety cap. | Clipping matches Phase 4's rectangular overflow model only. |
| Dirty regions | `DamageTracker`/`DirtyRegion` and `Canvas::paint_dirty` exist and are measured on the CPU path, but layout emits no damage rectangles and the window path redraws the full list on every redraw request. Dirty paint replays the whole command list clipped to the damaged region; there are no retained layers or GPU partial repaint. Merging touching/overlapping rects over-damages; more than 64 rectangles merge into one bounding rectangle. | Only callers that supply their own accurate damage get partial repaint. Window redraws are full-frame. |
| GPU implementation limits | The atlas is 2048×2048 RGBA8 and is rebuilt/uploaded every frame; glyphs or images that do not fit are omitted. **Phase 16:** real-font glyph quads snap pen/baseline positions like the CPU rasterizer and are compared against CPU output through the software shader path; the 5×7 bitmap fallback still uses nearest-sampled atlas cells and is not claimed pixel-identical to CPU bitmap stamps. No device-lost callback handling beyond surface statuses, no validation error scopes, no partial scissor redraw, no surface-format sRGB color conversion (a non-sRGB surface format is preferred; if only sRGB is available colors are written in sRGB-encoded space to an sRGB target), and no GPU memory/startup benchmarks. | Large images or large glyph sets can fail to draw on the GPU path; bitmap fallback may differ; real GPU output still needs hardware verification. |
| Window path | Event-driven redraw only on expose/resize/scale change; no incremental damage, input handling beyond close/resize, scrolling integration, clipboard, or browser chrome. **Phase 16** adds a CPU whole-window fallback (`CpuPresenter`, softbuffer presentation only) when no GPU window device/surface can be created, with a clear console log. Window paths still were not executed on the build VM (no display). | A real window could not be opened or visually inspected in this environment; the CPU fallback presenter also needs a display/hardware run. |
| Verification gaps | **Phase 16** adds software GPU-vs-CPU full-frame comparisons for glyphs/images and the `--gpu-selfcheck` test frame, plus mutation tests for atlas pitch/channel/rect faults. Still absent: real GPU pixel comparison on hardware, visual regression baseline images, idle CPU/wakeup measurement, and a window startup test. | Real GPU/visual correctness is not claimed until the owner runs the Windows self-check; only the software shader model and CPU pixels are asserted here. |
| Robustness and limits | PNG dimensions/pixels/encoded bytes and inflate output are bounded; the atlas is bounds-checked. Display-list command count and canvas dimensions are not capped beyond overflow checks, and renderer traversal of layout input is linear. | Hostile layout trees or huge canvas requests can still consume large memory; limits belong before browser exposure. |

## 3. Phase 4 layout gaps

| Area | Gap | Effect |
| --- | --- | --- |
| Grid layout | Phase 15/17 implement common CSS grid: `px`/`%`/`auto`/`fr`, `min-content`/`max-content`/`fit-content()` tracks, `repeat()`/`minmax()`/`auto-fill`/`auto-fit`, explicit/implicit rows and columns, spans, gaps, row/column auto-flow including `dense` packing, `grid-template-areas`, and alignment. Missing: subgrid, some percentage/indefinite-size edge cases, and full CSS Grid conformance. | Common page grids (including BBC's top-story grid) lay out as grids; complex grids remain approximate. |
| Sticky positioning | Phase 17 applies `position: sticky` inset offsets only when crossing the nearest scroll container/viewport and clamps within the containing block. Root-document sticky updates during browser page scrolling still need a hook from `PageView.scroll_y` into layout options (nested scrollers already pass offsets). | Sticky layout is tested and works for layout-level scroll offsets; page-shell root scroll sticky pinning remains incomplete. |
| Flexbox beyond supported properties | Flexbox implements all flex properties in `vanta-style`, but has no min/max sizes, `aspect-ratio`, `flex-basis: content`, percentage gaps, baseline alignment, `safe`/`unsafe` overflow alignment, or column wrapping when container height is auto. Shrink redistribution is an iterative clamp loop capped at 8 passes. | Core flexbox cases are tested; full CSS Flexbox conformance is not claimed. |
| Inline formatting | Phase 17 splits inline boxes around block-level descendants (hoisting blocks into parent block flow) instead of converting them to shrink-to-fit inline-blocks or emitting `UnsupportedBlockInsideInline`. No bidi, shaping, kerning, text-decoration, break-word/hyphenation, or full white-space segment rules. Greedy wrapping breaks only at collapsible spaces; preserved spaces in `pre`/`pre-wrap` are not break opportunities in the same way as browsers. Inline elements contribute horizontal margin/padding/border edges only; vertical inline edges are excluded from line height. `vertical-align` supports baseline/top/middle/bottom/text-top/text-bottom/sub/super and length/percentage shifts with approximate x-height and line-box centring. `text-align: justify` falls back to start with `UnsupportedTextAlignJustify`. | Text geometry approximates simple Latin inline flow; complex scripts and inline vertical boxes are not accurate. Common block-inside-inline markup now lays out without diagnostics. |
| Block formatting | Floats (`left`/`right`) and `clear` (`left`/`right`/`both`) are implemented with simplified placement, per-BFC float tracking, line-box shortening, and float height contribution. No full CSS float avoidance/clearance edge cases, shape-outside, writing modes, or full CSS table layout (column spanning, `cellpadding`/`cellspacing`, complex row/column sizing). Margin collapsing covers sibling, parent/first/last-child, and empty-block collapse-through cases; other CSS margin-collapse exception combinations are not exhaustively implemented. | Normal block pages and common float layouts work; complex float/table interactions remain approximate. |
| Positioning | Absolute/fixed auto margins are treated as zero (not distributed); static position for unusual inline out-of-flow cases is approximate; over-constrained insets use left/top precedence; percentage heights require a definite containing block; no transforms, `inset` logical writing modes, or `z-index` beyond basic stacking contexts. | Basic absolute/fixed/relative cases work; edge-case CSS positioning is approximate. |
| Overflow and scrolling | Scrollable overflow is the union of boxes with fixed subtrees excluded; negative overflow is not scrollable, scrollbars do not consume layout space, `hidden`/`clip` boxes cannot be programmatically scrolled by offsets, and nested clip propagation is simplified. | Simple scroll extents/clipping work; full CSS Overflow is not implemented. |
| Paint order | Basic stacking contexts from root, positioned/flex items with numeric `z-index`; no complete CSS stacking order for all in-flow/inline layers, opacity, transforms, or blend modes. | Only basic z-order tests are supported; Phase 5 must not treat this as full compositing order. |
| Robustness and limits | Box tree traversal/layout is recursive with no explicit depth cap or box-count limit; very deep DOMs can overflow the call stack. Extreme finite CSS lengths can overflow `f32` sums because geometry is not saturation-clamped. No panic/unwind guard exists for layout internals. | Typical documents work; hostile extreme inputs need limits before browser exposure. |
| Relayout | Every `layout_document` call recomputes the whole tree from DOM + styles. No incremental relayout, dirty regions, or layout caching. | Correct for a fixed snapshot; performance work remains future work. |
| Fonts/text | `SimpleFontMetrics` is a deterministic quarter-em table for tests; no font loading, system font matching, shaping, or glyph metrics exist. | Layout text widths are test metrics, not real font measurements. |

## 4. Phase 3 CSS and style gaps

### 4.1 CSS syntax and parser

- **Exact nested spans:** component values do not retain per-token spans.
  Top-level rule/declaration spans are exact, but constructs nested inside
  `@media` or other at-rule blocks report the enclosing at-rule span in
  diagnostics and `StyleRule::span`.
- **Nested style rules inside declaration blocks:** the style stylesheet parser
  handles declarations and skips at-rules inside blocks, but does not implement
  CSS nesting of qualified style rules.
- **Depth and diagnostic caps:** parser defaults are nesting depth 256 and 256
  stored diagnostics; overflow is reported (`NestingTooDeep`/`LimitExceeded`,
  or `dropped_diagnostics`), not silently hidden. Deep valid CSS beyond the
  cap is rejected rather than fully parsed.
- **Byte stylesheets:** `stylesheet_bytes.json` byte-encoding cases are not
  supported; input is UTF-8 `&str`.
- **At-rules parsed vs skipped:** the syntax parser represents all at-rules
  generically; `vanta-style` parses/flattens only `@media`. It skips
  `@charset`, `@import`, `@namespace`, `@supports`, `@font-face`,
  `@keyframes`, `@-webkit-keyframes`, `@layer`, `@container`, `@scope`, and
  unknown at-rules with `UnsupportedAtRule`. None is applied.
- **External fixture scope:** the CSS probe covers 9 core `css-parsing-tests`
  files (277 cases). It skips 14 files with printed reasons: byte-encoding
  stylesheets and CSS Color 3/4/5 fixtures. This is not full WPT CSS or full
  CSS Syntax conformance.

### 4.2 Selectors and matching

- **Unsupported selector features:** namespace prefixes, column combinator
  `||`, pseudo-elements (`::before` etc.), unknown pseudo-classes, and
  `:nth-child(... of ...)` are rejected (`UnsupportedSelector` or `Invalid`),
  so rules using them do not apply.
- **Forgiving lists:** `:is()` and `:where()` skip invalid branches as
  specified, but a resource-limit error (`LimitExceeded`) propagates. Empty
  `:where()` parses with zero branches and never matches.
- **Form pseudo-classes:** `:disabled`/`:enabled` only cover HTML form controls
  (`button`, `input`, `select`, `textarea`, `optgroup`, `option`, `fieldset`)
  with their own `disabled` attribute or a disabled `fieldset` ancestor. The
  fieldset first-legend exception and `optgroup` propagation are missing.
  `:checked` is attribute-based (`input[checked]`, `option[selected]`), not
  live form state.
- **Link pseudo-classes:** `:link`/`:any-link` cover HTML `a`, `area`, and
  `link` elements with `href`; `:visited` matches only caller-supplied
  `MatchContext::visited` state. No history is read or leaked.
- **Dynamic state:** `:hover`, `:focus`, `:active`, `:visited` are never
  inferred by the engine; callers must pass explicit `MatchContext` sets.
- **Selector charsets:** selector matching uses HTML ASCII-case-insensitive
  type/attribute names and ASCII `i` flag; no Unicode case folding is
  implemented.
- **Resource limits:** selector parse depth defaults to 32; match budget
  defaults to 1,000,000 compound checks. Exceeding either returns a typed
  error (`LimitExceeded` or `MatchError::BudgetExceeded`); style computation
  propagates matching errors as `StyleError::Match`.
- **No invalidation cache:** every `compute_styles` call re-matches every rule
  against every connected element and recomputes all styles. DOM mutations are
  reflected on the next call, but there is no incremental invalidation or
  caching.

### 4.3 Cascade, inheritance, and values

- **CSS Color:** only 3/4/6/8-digit hex, comma and modern `rgb()`/`rgba()` and
  `hsl()`/`hsla()`, `transparent`, `currentColor`, and 22 named colors
  (`transparent`, `black`, `silver`, `gray`/`grey`, `white`, `maroon`, `red`,
  `purple`, `fuchsia`/`magenta`, `green`, `lime`, `olive`, `yellow`, `navy`,
  `blue`, `teal`, `aqua`/`cyan`, `orange`, `rebeccapurple`) are implemented.
  The rest of the CSS named-color table and Color 4/5 spaces/functions
  (`lab`, `lch`, `oklab`, `oklch`, `hwb`, `color()`) are not.
- **Fonts:** `font-style` accepts `normal` and `italic` only; `oblique` and
  angles are rejected. Absolute font-size keywords use a fixed 16px-medium
  scale; `smaller`/`larger` use factor 1.2; `bolder`/`lighter` use documented
  thresholds. No system font matching or font loading.
- **CSS-wide keywords:** `inherit`, `initial`, and `unset` are implemented;
  `revert` and `revert-layer` are not and are dropped as `InvalidValue`.
- **Math functions:** no `calc()`, `min()`, `max()`, or `clamp()`.
- **Cascade layers and animations:** no cascade layers, transitions,
  animations, or animation origin. `@layer` is skipped. There is no custom
  property (`--*`) support or `var()`.
- **Unsupported properties:** properties outside the documented 65 longhands
  and listed shorthands produce `UnsupportedProperty` diagnostics and are
  ignored. Phase 3 originally shipped 30 longhands; Phase 4 added layout-needed
  properties (`box-sizing`, `position`, `top`/`right`/`bottom`/`left`,
  `overflow-x`/`overflow-y`, `flex-*`, `justify-content`, `align-*`, `order`,
  `row-gap`/`column-gap`, `z-index`, `white-space`, `line-height`) and
  shorthands `inset`, `overflow`, `flex`, `flex-flow`, `gap`. Phase 13 adds
  `float`, `clear`, `vertical-align`, multi-layer background longhands,
  `linear-gradient()`/`radial-gradient()`, explicit `background-size`
  lengths, and `vh`/`vw` units. `display` computes
  `none`/`inline`/`block`/`inline-block`/`flex`/`grid`; Phase 15 implements
  common grid layout (limits above), and only `display: none` marks
  `layout_excluded`.
- **Background and legacy attributes:** background layers paint last-to-first;
  gradients use CPU per-pixel interpolation (GPU uses an average colour). No
  `background-clip`/`background-origin`/`background-attachment`, repeating
  gradients, gradient colour interpolation spaces, or `vmin`/`vmax`. Legacy
  `bgcolor` is mapped on `body`/`table`/`tr`/`td`/`th` only when CSS does not
  set `background-color`; other legacy presentation attributes are not mapped.
- **Initial values:** width/height are `auto`, margins/paddings are 0, borders
  initial to `medium none currentColor` which computes width 0 and black.
- **Invalid declarations:** dropped with a span-level diagnostic; the rest of
  the block applies. Diagnostics are capped at 256 (shared default) with
  dropped counts reported in `Stylesheet`/`InlineStyle`/style results.

### 4.4 Media queries

- Supported media types: `all`, `screen`, `print`; other identifiers parse as
  `Unknown` and never match. Supported qualifiers: `not`, `only`; supported
  combinators: comma OR lists and `and` between features.
- Supported features: `min-width`, `max-width`, `width`, `min-height`,
  `max-height`, `height` (non-negative lengths; `em`/`rem` resolved at 16px),
  and `orientation` (`portrait` when height >= width, `landscape` otherwise).
- No range syntax (`width >= 600px`), `aspect-ratio`, resolution, hover/
  pointer, prefers-color-scheme, or other features.
- **Conservative skip:** an unsupported or malformed feature/query causes
  `InvalidMediaQuery` and skips the entire `@media` rule instead of evaluating
  individual unknown features as false. This differs from browser behavior
  and is recorded as a gap.

### 4.5 Style computation

- Only elements connected to the document root are styled; detached nodes and
  template contents are skipped. No selector-based `querySelector` API is
  exposed by Phase 3.
- The optional UA stylesheet (`DEFAULT_USER_AGENT_CSS`) is data and is not
  applied automatically. Its rules cover a small set of block elements, hidden
  head-like elements, body margin, headings, and bold/italic elements.
- `:visited` dynamic state may be supplied by callers; security/privacy
  restriction to a browser visited-link model belongs to a later browser/JS
  layer and is not yet enforced beyond explicit context.
- Selector matching has a compound-visit budget but style matching still runs
  a full rule × element scan per call; large sheets/DOMs can be slow and are
  covered by benchmarks rather than an optimized matcher.

## 5. External WPT tree-construction probe (Phase 1–2)

Probe command (development-only, not part of `cargo test`):

```sh
cargo build --example dump_tree
python3 tools/tree_construction_probe.py <fixture-directory>
```

Fixtures are the WPT `html/syntax/parsing/resources/tree-construction` `.dat`
files, supplied externally and not vendored. Last measured run on 2026-12-16
with 62 fixture files:

```text
total=1973 passed=1963 failed=10 skipped_fragment=0
full_document total=1767 passed=1757 failed=10
fragment total=206 passed=206 failed=0
```

The parser example and probe run fragment cases with `VANTA_FRAGMENT_CONTEXT`
and report fragment counts separately. The 10 remaining failures are:

| Fixture cases | Count | Category |
| --- | --- | --- |
| `scripted_adoption01.dat#0`; `scripted_ark.dat#0`; `scripted_foster01.dat#0`, `#1`; `scripted_webkit01.dat#0`, `#1` | 6 | Require JavaScript execution / `document.write` during parsing. Out of Phase 2 scope. |
| `webkit02.dat#44`–`#47` | 4 | Upstream experimental `<selectedcontent>` expectations not present in the reviewed live parsing specification. |

## 6. External CSS parsing probe (Phase 3)

Probe command (development-only, not part of `cargo test`):

```sh
cargo build --example dump_css
python3 tools/css_parsing_probe.py <css-parsing-tests-directory>
```

Fixtures are the external `css-parsing-tests` JSON files at commit
`203ce36bffd617db7f118c551e32794561fb273d` (not vendored). Last measured run
on 2026-12-16:

```text
total=277 passed=277 failed=0
component_value_list.json     50    50      0
one_component_value.json      10    10      0
declaration_list.json         10    10      0
blocks_contents.json          13    13      0
one_declaration.json          21    21      0
one_rule.json                 14    14      0
rule_list.json                15    15      0
stylesheet.json               16    16      0
An+B.json                    128   128      0
```

Skipped files (14, printed with reasons by the probe):
`stylesheet_bytes.json` (byte-encoding stylesheets are outside this phase),
`color_function_4.json`, `color_functions_5.json`, `color_hexadecimal_4.json`,
`color_hsl_4.json`, `color_hwb_4.json`, `color_keywords_4.json`,
`color_lab_4.json`, `color_lch_4.json`, `color_oklab_4.json`,
`color_oklch_4.json` (CSS Color 4/5 not implemented), and
`color_hexadecimal_3.json`, `color_hsl_3.json`, `color_keywords_3.json`
(property color-value fixtures are not part of the syntax fixture scope; VANTA
has its own color tests for the supported subset).

Limits of this evidence:

- It covers the 9 enabled syntax/An+B fixture files only; skipped files are
  not counted as passes.
- It is a development probe against external fixtures, not a WPT CSS test
  suite or a full CSS Syntax conformance run.
- No claim of CSS Color 4/5 or browser-grade CSS compatibility is made.

## 7. Serializer notes

- **Doctype identifiers:** the serializer emits `<!DOCTYPE name>` only. Public
  and system identifiers remain in the DOM but are not emitted, matching the
  HTML fragment serialization algorithm.
- **`noscript` raw text:** text whose parent has local name `noscript` is
  always emitted raw because the serializer has no scripting flag. This
  round-trips a scripting-enabled parse; a scripting-disabled tree with direct
  text in `noscript` may serialize differently from a scripting-flag-aware
  serializer.
- **Raw-text parent rule:** raw-text detection uses the parent's local name
  only, without a namespace check or scripting option.
- **Processing instructions:** parser-created PI data cannot contain `?>`, but a
  programmatically built PI node's target/data is emitted unescaped. The
  serializer is not a sanitizer; callers must not construct hostile markup and
  then treat serialization as sanitization.
- **Unknown or foreign node ID:** legacy `serialize_node` returns an empty
  string for an unknown or `NodeId`. Use `serialize_node_checked` or
  `serialize_children_checked` to get `DomError::UnknownNode` or
  `DomError::ForeignNode`. Phase 2 `innerHTML`/`outerHTML` APIs use the checked
  helpers.
- **Not byte-identical:** normalization (BOM/newline removal, attribute quoting
  and case, implied elements, error recovery, escaping) means parse → serialize
  is canonical output, not a copy of malformed source.

## 8. DOM and parser limits

- `NodeId` is 8 bytes: a 64-bit packed handle with a document owner id in the
  high 32 bits and a one-based arena index in the low 32 bits. `Option<NodeId>`
  is also 8 bytes. Handles from another document are rejected with
  `ForeignNode` or `None`; same-document missing slots return `UnknownNode`.
- Removed nodes stay allocated and IDs are never reused while the document
  lives. There is no generation counter or slot reclamation.
- `set_template_contents` cannot replace existing template contents because
  template creation already installs a detached fragment. `clone_node` copies
  template contents; `innerHTML` on a template replaces its contents through
  the fragment.
- DOM views are read-only borrow-based handles; mutations use `&mut Document`
  methods. There are no Web IDL bindings or live collections. `vanta-js`
  wrappers are separate cached objects (`ObjectKind::Host`) that validate and
  call public `Document` methods; they do not change DOM views.
- The DOM enforces parentage, acyclicity, child-kind, doctype placement,
  document-element uniqueness, and document text constraints, and rejects
  `Document`/`DocumentFragment` insertion as child nodes while expanding
  fragment children. It does not implement every advanced DOM mutation
  algorithm (for example ranges, shadow trees, or adoption across windows).
- Phase 2 DOM events are synchronous and callback-based. Rust listener
  callbacks cannot mutate the same `Document` while dispatch is in progress
  because dispatch holds `&mut Document`; there is no default action,
  retargeting, or predefined event interface hierarchy in the DOM crate.
  `vanta-js` provides JS listeners in `Runtime.listeners`, a deterministic
  microtask/timer loop, and `Event` dispatch with DOM mutation allowed in
  callbacks. Phase 8 adds host-coordinated dispatch for browser input (one traversal invokes both Rust DOM and JS listeners with shared cancellation/propagation), but the listener stores remain separate and JS timer/microtask advancement is not pumped on wall-clock schedules while the browser window is idle.
- A few legacy parse-error variants remain in the public `ParseErrorCode` enum
  for API stability even though the reviewed live specification no longer
  emits those paths (notably `UnexpectedStartTagInSelect`,
  `UnexpectedEndTagInSelect`, and `UnexpectedQuestionMarkInsteadOfTagName`).
- The implementation follows the WHATWG HTML Living Standard snapshot reviewed
  on 2026-12-16 (including processing instructions and folded select parsing).
  Future specification changes require new work and tests.
- The parser has a configurable `max_nodes` cap (default 1,000,000) that stops
  parsing fatally, and a `max_errors` cap (default 256) that counts dropped
  diagnostics. There is no separate maximum input-size or nesting-depth option;
  DOM mutation ancestor checks are linear in ancestor depth, so an extremely
  deep chain can be slow in debug builds.
- Serialization deep-nesting evidence is a 4,000-element integration test; the
  serializer itself uses an explicit work stack.

## 9. Measurement gaps

- `benches/phase1.rs` uses synthetic deterministic pages (33 B, 3,221 B,
  4,359 B malformed, and 275,001 B medium) on one shared cloud VM with two
  logical CPUs. Numbers are a baseline, not a cross-machine guarantee.
- `benches/phase3.rs` uses synthetic deterministic CSS (70 B tiny, 38,051 B
  medium, 6,510 B malformed) and DOM fixtures (19 elements tiny, 387 elements
  medium, inline-only element) on the same shared VM. Measured numbers are in
  `docs/PERFORMANCE.md`; no speedup is claimed and VM noise is significant.
- `benches/phase4.rs` measures layout only on precomputed styles for the same
  Phase 3 fixtures: `layout-tiny` (593 B HTML, 19 elements, 36 boxes;
  median 19,850.2 ns/op, 28.49 MiB/s), `layout-medium` (13,837 B HTML,
  387 elements, 772 boxes; median 406,544.1 ns/op, 32.46 MiB/s), and
  `layout-inline-only` (80 B, 4 elements, 5 boxes; median 2,303.1 ns/op,
  33.13 MiB/s). No layout WPT/reftest corpus or memory counter exists.
- `benches/phase6.rs` measures JS parse throughput (873 B script: median
  53.5 µs/parse, 16.3 MB/s), small-script run cost (median 213.8 µs/execution),
  and event-loop tick cost (1 timer macrotask + 1 promise microtask; script
  setup excluded: median 0.8 µs/tick) on the same 2-CPU VM. There are no
  memory-per-object, GC, startup-time, or DOM-binding benchmark measurements;
  the single-threaded tree-walking interpreter is not compared against other
  engines.
- `benches/phase5.rs` measures display-list build, CPU reference full paint,
  and dirty-only paint on the `1024x768` viewport with the same tiny/medium
  page generators (593 B / 13,837 B HTML). Numbers are in
  `docs/PERFORMANCE.md`; the GPU and window paths have no benchmarks because
  no adapter/display was available on the build VM. The dirty path still
  traverses the whole display list and only culls rasterization.
- There are no memory/allocation-counter, startup-time, or idle-CPU benchmarks.
  Tokenize/parse timings include result allocation and drop; style-medium
  includes full rule matching and style computation for all connected
  elements. Inputs are synthetic and deterministic; real-world corpora are
  later work.
- Dominance/rule-filtering optimizations, caching, and invalidation have no
  benchmark before/after evidence yet and are not implemented.

## 10. Verification not present yet

- No CI configuration is committed yet.
- No fuzzing or property-based tests are active.
- No browser harness, screenshot comparison, or webpage compatibility corpus
  exists yet, and no WPT/reftest layout conformance suite has been run.
- **Updated by Phase 16:** the wgpu headless renderer and winit window path
  still were not executed on the build VM (no GPU adapter, no display server).
  Software GPU-vs-CPU comparison and atlas/UV mutation tests now exist
  (`tests/render_phase16.rs`, `vanta-renderer` unit tests, `vanta --gpu-selfcheck`
  software path); no real GPU readback or window visual check exists yet.


## 11. Phase 6 JavaScript gaps

The exact supported subset is in [specs/06-javascript.md](specs/06-javascript.md).
Summary of what is not implemented or limited:

| Area | Gap | Effect |
| --- | --- | --- |
| Unsupported syntax | Supported by Phase 14–17: spread/rest, destructuring, optional chaining, nullish coalescing, template literals, classes (`extends`/`super`, statics, getters/setters, fields, static blocks), `for...in`, object shorthand/computed/method/getter/setter literals, regex lookahead/backreferences, generators/`yield`/`yield*`, `async`/`await`, async generators/`for await`, `&&=`/`||=`/`??=`, BigInt literals, and `Function(...)`/`new Function(...)` parsed in global scope. Still unsupported: `new.target`, private members, `with`, `import`/`export`, HTML comments, line-continuation escapes, and `eval`. | BBC News now executes 55/58 scripts with 0 page errors; remaining skipped scripts are JSON/module types. |
| Built-ins | Added in Phase 14–17: `Symbol` constructor/prototype, `Object` helpers, `Array`/`String` helpers, regex-aware `replace`/`split`, timers, host web APIs, `Map`/`Set`, `Date`, promises, `WeakMap`/`WeakSet`, `Proxy`/`Reflect`, `ArrayBuffer`/`DataView`/`Uint8Array`/`Int32Array`/`Float64Array`, `BigInt` (signed 128-bit), `performance.now`, and a minimal `document.currentScript`. Still missing: `eval`, `Intl`, `WeakRef`/`FinalizationRegistry`, full Symbol/well-known symbols, `history`, `AbortController`, full TypedArray prototype methods, `Array.fill`/`copyWithin`/iterators, and `String.search`. | BBC News reports 0 page errors; `WeakMap`/`WeakSet` hold strong references because there is no GC; typed arrays and BigInt are subsets. |
| Semantics gaps | Classes/`super`, fields/static blocks, object literals, generators, async functions, promises, basic `Proxy` traps/`Reflect` helpers, BigInt arithmetic/comparison, and typed-array/DataView indexing work. Still missing: full property-descriptor invariants, `Object.seal`, full symbol-key reflection/well-known symbols, Symbol keys in Proxy/Reflect, complete hole handling in all array helpers, and exact `Object.prototype.toString`/`console` formatting. | Some ES edge cases differ from ECMAScript. |
| Strings | UTF-8 scalar-value length/indexing/slicing instead of UTF-16 code units; no surrogate values. | Results differ for astral-plane (non-BMP) characters and UTF-16 code-unit idioms. |
| Memory model | `Rc`/`RefCell` reference counting with no GC; cyclic objects, closures, and prototype references leak until the whole `Runtime` is dropped. No heap quota, object count, or allocation accounting. `arguments`, wrapper caches, and timers can hold references alive. | Long-lived runtimes with cyclic object graphs grow without bound; no measured memory per object. |
| Parser/interpreter limits | Parser nesting cap 128 (lowered from 256 to avoid debug stack overflow on deeply nested bundles), call depth 256, JSON depth 256, prototype guard 10,000, array helper iteration cap 10,000,000, string repeat/pad cap 1,000,000; `run_event_loop` cap 10,000 timer tasks, microtask cap 10,000 per checkpoint. No bytecode/JIT; tree-walking with per-call AST cloning is slow. | Deeply nested legitimate scripts fail early; infinite timers/microtasks end with a recorded `RangeError`; performance is benchmark-baseline only. |
| Promises/event loop | Promise constructor/`then`/`catch`/`finally` with promise adoption, `Promise.all`/`race`/`allSettled`, and `async`/`await`; `setInterval`/`clearInterval` and `setTimeout`/`clearTimeout`; `fetch`/async XHR use the host network hook. Still no `Promise.any`, unhandled-rejection reporting, HTML timer nesting clamp, real wall-clock scheduling while the browser is idle, or worker/stream task sources. | Timers only advance when the host calls `advance_time`/`run_event_loop` or during loader script execution; unhandled rejections are silent. |
| DOM bindings | Added in Phase 14–17: `innerHTML`/`outerHTML`, `insertAdjacentHTML`, siblings, `dataset`, `attributes`, live `value`/`checked`/`selected`, `form`/`elements`, node creation, `DocumentFragment`, `append`/`prepend`/`before`/`after`/`replaceWith`, `insertBefore`/`replaceChild`/`remove`/`cloneNode`, `contains`/`matches`/`closest`, real vertical `scrollIntoView` host scrolling, live `getElementsByClassName`/`getElementsByTagName`/`children`/`childNodes`, `click`/`submit`/`requestSubmit`/`focus`/`blur`, `document.cookie`/`head`/`location`/`currentScript`/`write`/`writeln`, `FormData` basics, and form GET or urlencoded POST navigation. Still missing: `style.cssText`, snapshot `querySelectorAll`, full `NodeList`/`HTMLCollection`/`DOMException` classes, multipart/plain POST, string-only `FormData` values, and `File`/`Blob`. `style` has only 16 camelCase properties. | Broad DOM scripts and common form submissions work; querySelectorAll snapshots and full form encodings remain limited. |
| Events | `addEventListener`/`removeEventListener`, inline `on<type>` handlers, `onclick`, bubbling/capture/once/passive, `preventDefault`, and host click/key/input/submit/focus/blur/wheel dispatch exist; `window` supports listener registration/dispatch in the runtime. Phase 15 adds `MouseEvent`/`KeyboardEvent` constructors with button/modifier fields, checkbox/radio default toggling with `change`, and form GET navigation unless canceled. Still no `CustomEvent` hierarchy, `DOMContentLoaded`/`load`, `isTrusted` distinction, shadow retargeting, and JS listeners remain separate from Phase 2 Rust listeners. | Interactive page scripts can update the DOM and handle clicks/forms; full event classes and default actions remain incomplete. |
| Testing and integration | No test262 harness/score, no fuzzing/property suite, no real-page corpus, no ES modules, no source maps, no Node differential beyond one fixture (used only as test expectation, never a dependency), no browser/render loop integration. Phase 7 `PageLoader` adds page-load classic `<script>` execution after parsing, but not parser-integrated scheduling or module scripts. Phase 17 adds a minimal `document.currentScript` and Node/Element/Document constructor globals. | No ECMAScript conformance percentage or real-website compatibility claim; The Phase 8 shell executes page-load scripts through `PageLoader` only and does not pump JS timers/microtasks on wall-clock schedules while idle; DOM/JS event classes and default actions remain a narrow subset. |


## 12. Phase 7 networking and loader gaps

The documented subset is in [specs/07-networking.md](specs/07-networking.md).
No conformance or modern-site compatibility claim is made.

| Area | Gap | Effect |
| --- | --- | --- |
| HTTP versions | HTTP/1.1 only. No HTTP/2, HTTP/3, ALPN negotiation beyond `http/1.1`, or protocol upgrade. | Servers requiring HTTP/2 fail or fall back; no multiplexing. ALPN selecting anything except `http/1.1` fails closed. |
| Streaming and I/O model | Response bodies are fully buffered up to 8 MiB; no incremental/streaming API, download progress, cancellation, parallel connections per host, or chunked request bodies. Blocking `std::net`; DNS through `ToSocketAddrs` has no timeout or cache. | Large downloads fail at the limit; slow DNS can block; only one in-flight request per synchronous call; loader fetches resources sequentially. |
| HTTP features | No proxy support, HTTP authentication, `Expect: 100-continue`, range requests, `Upgrade`, request trailers, `CONNECT`, or custom TLS client certs. Response trailers are discarded. `Content-Encoding` has no Brotli/Zstandard. | Proxy/auth-protected/Brotli-only responses fail with typed errors. Trailers are not exposed. |
| URL and text decoding | Strict HTTP(S) URL subset only: ASCII hosts (no IDNA/Punycode), no percent-encoding normalization, no credentials, no non-HTTP schemes, no WHATWG edge cases. `Response::text` accepts only UTF-8/us-ascii charset parameters. | Internationalized domains and legacy-encoded pages fail; no WHATWG URL conformance. |
| Cookies | In-memory only, bounded, no persistence. No public suffix list (a single-label Domain is rejected, but multi-label public suffixes like `co.uk` are not checked), no SameSite cross-site request-context enforcement (value is stored only), no `__Host-`/`__Secure-` prefix enforcement, no partitioned cookies (CHIPS). | Cookies can be set across sites by a response and sent on matching requests; there is no browser origin context yet to enforce SameSite. Cookies vanish when the process exits. |
| HTTP cache | In-memory only, GET only, one bounded store. No heuristic freshness, `stale-while-revalidate`/`stale-if-error`, `only-if-cached`, 302/303 caching, disk persistence, cache partitioning by top-level site, or invalidation on unsafe methods (POST/PUT/DELETE do not invalidate matching cached GET entries). `Vary: *` and `Authorization` requests are never stored. | Cached entries are not persistent or site-partitioned; stale-after-POST responses may be served if still fresh; no full RFC 9111 conformance. |
| TLS | rustls 0.23.49 with `ring` (deprecated provider in 0.23.49; no post-quantum key exchange), system/custom roots only. No OCSP/CRL revocation, certificate transparency enforcement, ECH, key pinning, client certificates, TLS session cache tuning, or TLS 1.2 cipher-policy configuration. No automated public-server interop suite. | Revoked certificates may be accepted until expiry unless the OS/rustls rejects by other means; PQ resistance absent; TLS behavior outside local fixtures is unverified in the test suite (one manual `example.com` check only). |
| Loader and script execution | Sequential synchronous fetches; no parallel fetch, priority, prefetch, or cancellation. HTML is fully parsed before any script runs: no parser-blocking scripts, no `defer`/`async`, no module scripts, no `document.write`, no `DOMContentLoaded`/`load` events, no `document.currentScript`, no inline event handlers. Scripts are classic scripts only; non-JS types/module are skipped and recorded. No external stylesheet `media`/`disabled` handling, `@import`, CSS `url()` loading, `<img>`/font/iframe resources, or `style`/`link` mutation re-fetching. `PageLoader` does not render or integrate with the window/event loop. | Scripts that expect parser-time execution order, `document.write`, modules, or load events do not behave like browsers. Images/fonts/iframes are not fetched; pages render only when callers later run style/layout/render themselves. |
| Web security policy | No same-origin policy enforcement, CORS, CSP, mixed-content blocking, HSTS, referrer policy, permissions, sandboxing, or process/site isolation. Cookies/cache are not partitioned. JavaScript has no `fetch`/XHR/WebSocket API. | A page's loader will fetch cross-origin stylesheets/scripts without policy checks; this is a Phase 9 security gap, not a claim of browser security. |
| Limits and robustness | Bounds exist for URL/head/header/line/chunk/body/redirect/cache/cookie/subresource counts and output decoding, but there is no fuzzing/property suite for the HTTP parser, URL parser, cookie parser, or first-party inflater. Chunked body with many small chunks is bounded by a 200,000 chunk-line cap; slowloris is bounded by per-read and overall deadlines but not benchmarked. No per-connection/startup memory or TLS benchmark measurements. | Unknown panics or pathological performance may exist in untested codecs; no memory/startup numbers for Phase 7. |
| Dependency and audit gaps | `rustls`/`ring`/native-certs add 16 packages in the network tree (15 new lock entries); `ring`/`cc` contain native build/C/assembly and internal `unsafe`. `cargo-deny`/`cargo audit` were not available; the 253-package lockfile was not fully licence/advisory audited. No release binary size/startup measurement. | Licence/advisory compliance is manual and incomplete; fuzzing and CI gates remain open. |


## 13. Phase 8 browser shell and storage gaps (verified 2026-12-16)

**Verification boundary:** the build VM has no display server (`DISPLAY`,
`WAYLAND_DISPLAY`, `WAYLAND_SOCKET` unset) and no usable GPU adapter. Running
`vanta` exits with `cannot create window event loop: ... neither WAYLAND_DISPLAY
nor WAYLAND_SOCKET nor DISPLAY is set.` `vanta-app` input mapping, window
creation, GPU surface presentation, and visual layout of a real window were
**not observed**. They compile and pass clippy; all executed Phase 8 tests and
benchmarks use the headless session and CPU rasterizer. No idle-CPU, real
startup, memory-per-tab, or binary-size measurement was taken.

- **Navigation/network:** one sequential blocking fetch worker; no cancel/stop,
  no queued-fetch preemption, no parallel subresource fetch or priority, no
  streaming; a slow in-flight request delays subsequent navigations/back. DNS/
  proxy/auth/HTTP2/HTTP3 and other network gaps remain as in Phase 7.
- **Tabs/session:** one window; no tab reorder/drag, no tab overflow scrolling
  (width clamps), no per-tab back/forward stack persistence, no crash/session
  recovery beyond URL/title/active flag, no duplicate-tab handling, no "reopen
  closed tab", no favicons or loading per-tab spinner (only the active tab's
  toolbar loading bar).
- **Chrome/UI (Phase 8 note; visual rebuild in Phase 11):** Phase 8 shipped
  flat ASCII bitmap labels/rectangles; Phase 11 replaces those with the
  tokenized theme, real bundled fonts, rounded tabs, icons, connection state,
  focus ring, loading bar, and Retry error pages (see below and
  `docs/CHROME_DESIGN.md`). Still absent: tooltip, context menu, clipboard,
  selection, zoom, find-in-page, history/bookmarks/downloads/settings UI,
  search engine, devtools, animations/tweens, chrome-wide keyboard focus
  traversal, accessible roles/names, touch input, and Windows/macOS window
  backend feature validation (manifest enables X11/Wayland features).
- **Events/input:** IME preedit/composition is not implemented (only plain text
  and committed IME text accepted); no key repeat handling distinctions, no
  modifier properties in JS events, no `MouseEvent`/`KeyboardEvent`
  constructors, no middle/right mouse buttons, no `dblclick`/pointer/touch
  events, no form submission or editable control value/selection support, no
  synthetic bubbling into browser chrome, no timers/wall-clock redraw from page
  JS. Rust listeners run before JS listeners within the same node/capture
  group.
- **Page integration:** inline `<style>` and fetched `<link>` stylesheets are
  applied; `@import`, dynamically inserted stylesheets, shadow DOM, images
  (including `<img>` fetching and intrinsic sizing), fonts, iframes, media,
  favicons, and full event classes are not. Page commands render only the
  printable ASCII font set. CSP/CORS/same-origin/mixed-content/sandbox/site
  isolation remain absent; chrome protection is draw-order/clipping only in a
  single process/address space.
- **Repaint:** damage-driven CPU repaint exists and is measured; GPU
  presentation repaints the full composed display list on any damage. Dirty
  page-viewport repaint still clips/replays page commands for nearly the whole
  window and is barely cheaper than a full repaint.
- **Storage:** only `history` and `session_tabs` in schema version 1. No
  bookmarks, settings, downloads metadata, persisted cookies/cache, private
  profile cleanup, encryption/key management, retention UI, or history UI; no
  migration from future versions (newer schema rejected); no backup tooling;
  profile writes happen synchronously on the UI thread; corrupt/unsupported
  profiles disable storage for the session with a visible notice and are left
  untouched. Profile open failure is not retried mid-session. No audit with
  `cargo audit`/`cargo deny`; bundled SQLite binary-size/compile-time impact
  was not isolated. `session_tabs` restores URLs/titles/active tab only.
- **Testing:** no GUI/window test run on hardware display, no visual review,
  no GPU hardware screenshot, no accessibility test, no test262/WPT page corpus,
  no multi-window or long-session soak test, no CPU idle power/usage measurement,
  no cross-platform window test, and no real HTTPS page navigation in the
  shell tests (TLS failure paths use a local handshake-failure server; HTTPS
  success is covered only in Phase 7 network/loader tests, not via the window
  session). **Phase 16** adds software atlas/shader comparison and the Windows
  `--gpu-selfcheck` command documented in [WINDOW.md](WINDOW.md); the real
  Windows window/GPU run is still pending.

## Phase 9 security and real-site gaps

- **Isolation is not delivered:** the browser is still a single process with one
  UI/page thread, one network worker, no OS sandbox, no site-isolated renderer,
  no permissions UI or permission policy, and no crash recovery. This is
  stated plainly in `docs/specs/09-security-and-real-sites.md` and ADR-0040.
- **CSP subset:** enforced for document scripts/styles and loader resources;
  hashes, `strict-dynamic`, `report-only`, `frame-ancestors`, Trusted Types,
  inline style attributes, `eval`/`new Function` blocking beyond script
  insertion checks, and reporting endpoints are not implemented. Inline
  `<style>` elements are checked (nonce-aware) but `style` attributes are not.
- **CORS/same-origin:** checks apply to loader subresources with `crossorigin`
  metadata. Phase 14 adds script `fetch`/XHR through the loader host, which
  applies cache, CORS, CSP `connect-src`, mixed-content, Origin, and cookie
  rules. Still no preflight issuance (only validation API), no CORS redirect
  method rewrite, no `no-cors` opaque filtering, no streams/SSE/WebSocket,
  and no `AbortController`.
- **Mixed content/secure context:** active mixed content is blocked and
  `upgrade-insecure-requests` is honored; passive mixed content (images/media)
  is not applicable because images/media are not loaded. `navigator`/powerful
  APIs are largely absent, so only `window.isSecureContext`/helpers exist.
- **Cookies/cache:** SameSite uses schemeful site and top-level link/navigation
  contexts; partitioned cookies (CHIPS), persistent cookie/cache storage,
  HSTS, cookie prefixes beyond `__Secure-`/`__Host-`, and cache invalidation
  on unsafe methods remain absent. Cache entries are still in-memory.
- **Request encoder residual (F-18 fixed; F-19 fixed in Phase 16):** caller
  headers are validated (Host/Content-Length/hop-by-hop/non-ASCII). Individual
  malformed/unusable platform certificates or store load errors are now skipped
  while usable roots remain; the store still fails closed with a typed
  `TrustStore` error if no usable roots remain (no verification bypass).
  Regression test: `vanta-network::tls::tests`.
- **Web Storage:** localStorage persists in SQLite schema v2 per origin and
  sessionStorage is in-memory; no quota/eviction beyond key/value limits,
  no storage events, no IndexedDB/Cache Storage, no private-profile cleanup.
- **Availability limits:** JS step budget is deterministic per top-level
  execution, not a wall-clock interrupt; layout depth limit is 256; array and
  console caps bound memory but do not replace a real GC or memory limit.
- **Dependencies/fuzzing:** `cargo audit` and `cargo deny check` pass and five
  fuzz targets ran for 10 seconds each; there is no long-running fuzzing/CI
  corpus, no MSRV CI matrix beyond local Rust 1.89+ build, and no proof of
  absence of bugs.
- **Real pages:** eight site views were rendered headlessly in Phase 15
  (example.com, Hacker News, rust-lang.org, GNU mirror, Wikipedia Web browser,
  BBC News, error page, loading page). example.com/Hacker News/rust-lang.org/
  GNU/Wikipedia report `page_errors: 0`; BBC News reports 4 page errors
  (`Function` once, `WeakMap` three times), 20 loaded images, 51 of 58 scripts
  executed, and 55 `UnsupportedBlockInsideInline` layout diagnostics (see
  `docs/VISUAL_FIDELITY.md`). No interactive browser-window session, GPU path,
  or modern-site compatibility claim was verified.


## Phase 10 image and font gaps

- **Image decoding:** JPEG supports baseline SOF0/SOF1 only (progressive,
  arithmetic, lossless, 12-bit, and non-interleaved multi-scan are rejected);
  GIF decodes the first frame only (animation ignored); Phase 15 WebP decodes
  lossy VP8 key frames (including `VP8X` + uncompressed `ALPH` alpha) but not
  VP8L lossless, VP8L-compressed alpha, or animation; SVG supports a small
  shape/path subset without `<text>`, gradients, CSS, filters, external
  resources, or DTD/entities.
- **Image layout/paint:** `<img>` intrinsic sizing uses decoded pixel
  dimensions; HTML `width`/`height` attributes map to CSS pixels; CSS
  `min/max-width`, `aspect-ratio`, `srcset`/`picture`, lazy loading, and
  image-rendering hints are not implemented. `object-fit` basics and
  background tiling are implemented; `background-position`, gradients, and
  multiple backgrounds are not.
- **Fonts:** TTF/OTF (`glyf` and common CFF Type 2) and WOFF 1.0 are parsed;
  WOFF2 and CFF2 are rejected honestly. There is no complex shaping
  (Arabic/Indic/ligatures/bidi), variable fonts, full font fallback chains
  beyond the embedded Space Grotesk/JetBrains Mono defaults and bitmap
  fallback, or system font discovery. `@font-face` inside
  inline `<style>` is not fetched by the loader; only external stylesheets
  are expanded for `@import`/`@font-face`/background URLs. `local()` sources
  are ignored.
- **Loading/security:** image/font fetches use the existing loader, cache,
  CORS, mixed-content, CSP, and subresource limit checks. `@import` media
  conditions are parsed but not evaluated; imported stylesheet cycles are
  bounded by a visited set/depth limit. Phase 14 adds `data:` URL decoding for
  images; data URL fonts and other schemes remain unsupported.
- **Real-site evidence:** the Phase 10 seven-site run loaded images on six
  sites and web fonts on rust-lang; Phase 15 decodes BBC's lossy WebP images
  (20 loaded on BBC News). MDN/BBC WOFF2 fonts remain fallback. See
  `docs/COMPATIBILITY_PHASE10.md`.


## Phase 11 chrome and default-font gaps (2026-12-16)

- **Window/GPU runtime:** the winit/GPU window path and GPU font atlas compile
  and pass clippy, but were not executed on this display-less, adapter-less VM.
  **Phase 16** fixes the atlas UV double-division/unit mismatch and adds shared
  pure atlas/upload/UV functions, a software GPU-vs-CPU comparison test, the
  `--gpu-selfcheck` command, and a CPU whole-window fallback presenter. Real
  wgpu text/atlas sampling, surface presentation, and the fallback window still
  need a hardware/display run on Windows (`docs/WINDOW.md`).
- **Chrome visual states:** rounded corners are strip-approximated without
  anti-aliasing; motion tokens exist but no tween/animation loop runs; there
  is no chrome-wide keyboard focus traversal (address-bar focus ring and F5
  retry shortcut exist; Retry has hover/pressed but no focus ring), no
  tooltip, and no accessibility tree. Tab widths clamp to 72–200 px and can
  overflow without tab scrolling.
- **Bundled fonts:** embedded faces cover Latin plus the chrome glyph set
  (`← → × + • ! › ‹ – — …` etc. where present); glyphs outside coverage use
  the bitmap fallback or count as missing. Complex shaping, bidi, WOFF2/CFF2
  and system fonts remain unimplemented.
- **Real-site page layout:** the Phase 11 screenshots prove reachability and
  window/chrome rendering, not page fidelity. `webfont-rust-lang.png` loads 45
  web fonts but the page still shows existing layout/image overlap and footer
  wrapping limits; GNU/example/Hacker News pages have no web fonts and render
  with the embedded default. No pixel comparison with another browser exists.
- **PNG size:** `vanta-headless` still writes uncompressed stored-DEFLATE PNGs
  (3,146,804 bytes per 1024×768 frame); no optimization was added in Phase 11.

## Phase 13 visual-fidelity gaps (2026-12-16)

- **Floats and clearing:** basic `float: left|right` and
  `clear: left|right|both` work, including line-box shortening and float
  height contribution. Full CSS float avoidance/clearance edge cases,
  shape-outside, and complex interactions with tables/flex are approximate.
- **Backgrounds and gradients:** multiple layers, linear/radial gradients,
  and explicit `background-size` lengths are implemented. No
  `background-clip`/`background-origin`/`background-attachment`, repeating
  gradients, gradient colour interpolation spaces, or GPU per-pixel
  gradients (the GPU path uses an average colour).
- **Viewport units:** `vh` and `vw` resolve against the media viewport;
  `vmin`/`vmax` and viewport units inside media queries are not supported.
- **Legacy colour attributes:** `bgcolor` is mapped on `body`/`table`/`tr`/
  `td`/`th` only when CSS does not set `background-color`; other legacy
  presentation attributes (`width`, `height`, `align`, `valign`, `cellpadding`,
  `cellspacing`) are not mapped.
- **Table layout:** table-cell width distribution is a lightweight
  approximation (single auto cell fills the row; multiple auto cells share
  leftover width weighted toward the widest natural cell). No full CSS table
  algorithm, column spanning, or `cellpadding`/`cellspacing`.
- **JavaScript on Hacker News (Phase 13 note; Phase 14 update):** `hn.js`
  parses and runs its top-level code with regex literal support. Phase 14
  supplies the DOM/network APIs its click handlers need (`innerHTML`/
  `outerHTML`, `nextElementSibling`, `insertAdjacentHTML`, `fetch`,
  `XMLHttpRequest`, `URL`, `URLSearchParams`, `location`, `encodeURIComponent`,
  regex-aware `replace`/`split`); `scrollIntoView` and `String.search` remain
  missing, and voting/collapsing was not manually clicked through.


## Phase 14 scripting and real-page gaps (2026-12-16; historical — Phase 17 supersedes items noted above)

- **JavaScript subset:** Phase 15 adds generators, `async`/`await`, `Map`/`Set`,
  `Date`, tagged templates, class fields/static blocks, async generators, and
  `Promise.all`/`race`/`allSettled`. Still missing: `WeakMap`/`WeakSet`,
  `Proxy`/`Reflect`, `Intl`, typed arrays, `BigInt`, `Function`/`eval`, full
  `Symbol`/well-known symbols, private members, and ES modules
  (`type="module"` scripts are skipped). BBC News now has 0 syntax errors and
  4 `ReferenceError`s (`Function` once, `WeakMap` three times).
- **DOM/form limits:** `innerHTML`/`outerHTML` parse fragments with `vanta-html`
  but are not sanitizers; `querySelectorAll`, `children`, and `childNodes`
  remain snapshots; Phase 15 adds `insertBefore`/`replaceChild`/`remove`/
  `cloneNode`/`contains`/`matches`/`closest`/`scrollIntoView` (no-op hook),
  checkbox/radio default toggling, and form GET navigation. POST forms and
  `DocumentFragment` are still missing. `dataset` writes are flushed to
  attributes when the DOM is next observed (for example after event dispatch
  or `getAttribute`), because there is no Proxy trap for immediate
  interception.
- **Events/timers:** Phase 15 adds `MouseEvent`/`KeyboardEvent` constructors
  with button/modifier fields; still no `CustomEvent` hierarchy,
  `DOMContentLoaded`/`load` events, `isTrusted`, shadow retargeting, or
  wall-clock timer pumping while the browser sits idle; intervals and timeouts
  run under the deterministic virtual clock.
- **Network:** `fetch`/XHR are sequential and fully buffered through the loader
  host; no streams, SSE, WebSocket, `AbortController`, preflight issuance,
  binary `responseType`, upload progress, or persistent HTTP cache. Script
  requests still honor CSP `connect-src`, CORS, mixed-content, Origin, and
  cookie/credential rules; a runtime with no installed host rejects requests.
- **Layout/CSS for real pages:** Phase 15 adds common CSS grid and sticky
  inset offsets, plus lossy WebP decoding. BBC News now renders its top-story
  grid with real photos (20 images, 51/58 scripts, 4 page errors, 55
  `UnsupportedBlockInsideInline` diagnostics); Wikipedia has 2
  `UnsupportedBlockInsideInline` diagnostics. `visibility: hidden|collapse`
  and UA `noscript { display: none; }` hide content, and `data:` image URLs
  decode, but `data:` fonts/other schemes remain unsupported.
- **Screenshots:** eight PNG + TXT pairs are in `docs/screenshots/`
  (`plain-wikipedia-web-browser` and `plain-bbc-news` added in Phase 14,
  refreshed in Phase 15). BBC News is an improved first paint with real grid
  columns and photos, but still has a large blank header band and clipped
  edges, not full fidelity. GNU still uses the local mirror because
  `www.gnu.org` timed out from the sandbox.

## Phase 15 grid, WebP, JavaScript, and DOM gaps (2026-12-16; historical — Phase 17 supersedes items noted above)

- **Grid:** common tracks/placement/gaps/alignment/areas work, including
  min-content-based auto track sizing with max-content growth limits. Missing:
  subgrid, full dense packing, `min-content`/`max-content`/`fit-content()`
  track keywords, and full CSS Grid conformance.
- **Sticky:** `position: sticky` applies inset offsets in normal flow only; no
  scroll-container clamping or scroll-edge behavior.
- **WebP:** lossy VP8 key frames and `VP8X` + uncompressed `ALPH` decode;
  VP8L lossless, VP8L-compressed alpha, and animation return typed
  `Unsupported` errors. Malformed/truncated containers and streams are tested.
- **JavaScript:** `WeakMap`/`WeakSet`, `Function`, `eval`, `Proxy`/`Reflect`,
  `Intl`, typed arrays, BigInt, private class members, and ES modules remain
  missing. `document.write` appends to `body` after parsing, not at parser
  position. `scrollIntoView` is a safe no-op hook. Form navigation is GET only.
- **BBC residual:** 4 page errors (`Function` once, `WeakMap` three times), 7
  scripts not executed (3 unsupported types, 4 throwing), 55
  `UnsupportedBlockInsideInline` diagnostics, and visual blank header band /
  clipped card edges.

## Phase 16 window, GPU text, and trust-store gaps (2026-12-16)

- **Real hardware pending:** this cloud VM has no display and no wgpu adapter.
  The UV fix, atlas upload layout, shader sampling model, clipping, blending,
  and error page are verified in software; `vanta --gpu-selfcheck` prints
  `SKIPPED` here and writes no `window-gpu.png`. Run the Windows command in
  [WINDOW.md](WINDOW.md) and report its output plus the PNG before claiming a
  real GPU pass.
- **CPU fallback window:** `CpuPresenter` paints the whole frame with the CPU
  rasterizer and presents it through `softbuffer` (presentation only, added as
  a direct windowing-edge dependency; see ADR-0023 Phase 16 amendment). It has
  not been opened on a display and uses the non-sRGB 0x00RRGGBB framebuffer
  format; visual verification is pending.
- **Bitmap fallback:** real-font GPU glyphs are pixel-snapped and matched
  against CPU output by the software shader test. The 5×7 bitmap fallback still
  stretches atlas cells with nearest sampling and may differ slightly from CPU
  bitmap stamps; bundled Space Grotesk/JetBrains Mono are the normal path.
- **Error page detail:** long network reasons wrap to four lines with
  ellipsis truncation at the end; the typed error class and the leading reason
  text remain visible.

## Phase 17 grid, JavaScript, DOM, forms, and WebP gaps (2026-12-16)

- **BBC News visual residual:** the sticky header offset, inline block
  diagnostics, grid row overlap, and horizontal card overflow are fixed
  (`scripts_executed: 55/58`, `page_errors: 0`, `images_loaded: 21`,
  `layout_diagnostics: 0`). A 278px `#f6f6f6` ad-slot container
  (`data-component="ad-slot"`) remains an empty band under the sub-navigation
  because ads/iframes are not loaded; its height is explicit page CSS, not a
  layout collapse. The right-hand card touches the viewport right edge, the
  lead headline continues below the 768px fold, WOFF2 fonts fall back, module
  and JSON script types are still skipped, and BBC is not pixel-faithful to a
  mainstream browser.
- **GNU mirror:** `www.gnu.org` timed out from the sandbox during Phase 17
  (IPv4/HTTPS/curl all timed out). `plain-gnu.png` is the retained Phase 15
  local-mirror capture, not a fresh Phase 17 run.
- **Grid and sticky:** `min-content`/`max-content`/`fit-content()` and dense
  row packing are implemented, and sticky clamps to the nearest scroll
  container/containing block when layout receives scroll offsets. Subgrid,
  some percentage/indefinite track cases, and full CSS Grid conformance remain
  absent. The browser page shell does not yet feed its root `scroll_y` into
  layout, so root-document sticky scrolling is not fully wired in the window.
- **JavaScript runtime:** `WeakMap`/`WeakSet` hold strong references because
  the engine has no GC. BigInt is limited to signed 128-bit. Typed arrays cover
  `Uint8Array`, `Int32Array`, and `Float64Array` basics (no full TypedArray
  prototype methods); `ArrayBuffer`/`DataView` are basic. Proxy/Reflect cover
  basic traps/helpers without Symbol-key reflection. `eval`, `Intl`, private
  members, ES modules, `WeakRef`/`FinalizationRegistry`, and full Symbol
  semantics remain missing. Parser nesting stays at 128 levels; the iterative
  wrapper fast path protects deeply parenthesized atoms in debug builds.
- **DOM/forms:** live wrappers cover `getElementsByClassName`,
  `getElementsByTagName`, `children`, and `childNodes`; `querySelectorAll`
  remains an array snapshot. `FormData` values are strings only (no
  File/Blob), select-multiple entries are not repeated, and form POST only
  supports `application/x-www-form-urlencoded` (other encodings set a page
  event error). `scrollIntoView` scrolls vertically only. `classList.toggle`/
  `replace` work through the existing DOMTokenList implementation.
- **WebP:** VP8L lossless and VP8L-compressed alpha decode with bounds checks;
  animated WebP and `ALPH` preprocessing method 1 remain typed `Unsupported`
  errors.
- **Verification:** `cargo test --workspace` passes 421 tests, 0 failed.
  Real GPU/window execution is still pending on Windows per `docs/WINDOW.md`.
