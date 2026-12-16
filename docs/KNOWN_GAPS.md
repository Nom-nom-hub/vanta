# Known Gaps — Phase 4

Status date: 2026-12-16. This file lists what Phase 4 layout and Phase 3
CSS/style do not do, and where Phase 1–2 still has measured failures.
Nothing here is claimed as working. Scope decisions are in ADR-0014 through
ADR-0021.

## 1. Missing capabilities

| Area | Gap | Effect |
| --- | --- | --- |
| Script execution and Web IDL | No JavaScript engine or Web IDL bindings. DOM interfaces are Rust views and `Document` methods. | Page scripts cannot run or access nodes yet. Six `scripted_*` WPT fixture cases that need scripts during parsing still fail. No selector script API (`querySelector`/`querySelectorAll`) exists. |
| Live collections | No live `NodeList`/`HTMLCollection`, `getElementById`/`getElementsByTagName`, or caching. | Callers use traversal iterators, element lookups, and Phase 3 selector matching APIs. |
| Advanced DOM APIs | No shadow DOM, custom elements, mutation observers, ranges, `insertAdjacentHTML`, `document.write`, or cross-window adoption. | Not available; `Document::import_node` and `innerHTML`/`outerHTML` are the available copy/replacement operations. |
| Full event plumbing | Event foundation only: no event loop, timers, predefined `MouseEvent`/input event classes, default actions, inline event handler attributes, JavaScript `this`/callback semantics, or shadow-DOM retargeting. `composed` is stored but unused. | Events are dispatched synchronously from Rust callbacks; later browser/JS layers must add plumbing. |
| `<selectedcontent>` | Experimental select behavior is not implemented; the reviewed live parsing specification snapshot does not describe it. | Four `webkit02.dat` fixture cases (`#44`–`#47`) fail. Revisit when specification and upstream fixtures align. |
| Encoding | HTML input is already-decoded UTF-8 `&str`. CSS input is also `&str`; no byte-level stylesheet decoding. No WHATWG Encoding sniffing/decoding, BOM byte detection, meta charset, or legacy encoding conversion. | Callers must decode bytes before parsing. Token/diagnostic spans refer to normalized input. `stylesheet_bytes.json` is skipped by the CSS probe. |
| Streaming | No incremental/pull HTML or CSS parser tied to network input. | Complete strings must be available; fragment and stylesheet parsing are synchronous. |
| Sanitizer | Serialization, `innerHTML`, and `outerHTML` are not HTML sanitizers and make no safety guarantee for embedding output in HTML. CSS parsing is not a sanitizer either. | Do not treat output as sanitized HTML/CSS. |
| Fuzzing/property tests | No cargo-fuzz targets or property test suite are present. | Panic freedom is covered by hand-written edge cases and external fixture probes, not exhaustive fuzzing. |
| Later subsystems | Renderer, JavaScript, networking, storage, browser UI, CSP, permissions, sandboxing, and site isolation do not exist. Layout exists only for the documented Phase 4 scope; grid and sticky are gaps below. | Planned Phases 5–9; no compatibility claim exists. |

## 2. Phase 4 layout gaps

| Area | Gap | Effect |
| --- | --- | --- |
| Grid layout | `display: grid` is parsed/computed and builds a `GridFallback` box, but there are no grid tracks, placement, spanning, gaps, alignment, or track sizing. `UnsupportedDisplayGrid` is reported. | Grid containers are laid out as normal block containers; never claim grid layout. |
| Sticky positioning | `position: sticky` is parsed/computed, but layout leaves the box in normal flow and reports `UnsupportedPositionSticky`. No inset/sticky constraints or scroll-edge behavior. | Sticky elements do not stick. |
| Flexbox beyond supported properties | Flexbox implements all flex properties in `vanta-style`, but has no min/max sizes, `aspect-ratio`, `flex-basis: content`, percentage gaps, baseline alignment, `safe`/`unsafe` overflow alignment, or column wrapping when container height is auto. Shrink redistribution is an iterative clamp loop capped at 8 passes. | Core flexbox cases are tested; full CSS Flexbox conformance is not claimed. |
| Inline formatting | No bidi, shaping, kerning, text-decoration, vertical-align/baseline alignment, break-word/hyphenation, floats, replaced elements/images, or full white-space segment rules. Greedy wrapping breaks only at collapsible spaces; preserved spaces in `pre`/`pre-wrap` are not break opportunities in the same way as browsers. Inline elements contribute horizontal margin/padding/border edges only; vertical inline edges are excluded from line height. `text-align: justify` falls back to start with `UnsupportedTextAlignJustify`. | Text geometry approximates simple Latin inline flow; complex scripts and inline vertical boxes are not accurate. |
| Block formatting | No floats, clearance, `min-*`/`max-*` sizes (not in style set), or writing modes. Margin collapsing covers sibling, parent/first/last-child, and empty-block collapse-through cases; other CSS margin-collapse exception combinations are not exhaustively implemented. | Normal block pages work; floats and advanced sizing are unsupported. |
| Positioning | Absolute/fixed auto margins are treated as zero (not distributed); static position for unusual inline out-of-flow cases is approximate; over-constrained insets use left/top precedence; percentage heights require a definite containing block; no transforms, `inset` logical writing modes, or `z-index` beyond basic stacking contexts. | Basic absolute/fixed/relative cases work; edge-case CSS positioning is approximate. |
| Overflow and scrolling | Scrollable overflow is the union of boxes with fixed subtrees excluded; negative overflow is not scrollable, scrollbars do not consume layout space, `hidden`/`clip` boxes cannot be programmatically scrolled by offsets, and nested clip propagation is simplified. | Simple scroll extents/clipping work; full CSS Overflow is not implemented. |
| Paint order | Basic stacking contexts from root, positioned/flex items with numeric `z-index`; no complete CSS stacking order for all in-flow/inline layers, opacity, transforms, or blend modes. | Only basic z-order tests are supported; Phase 5 must not treat this as full compositing order. |
| Robustness and limits | Box tree traversal/layout is recursive with no explicit depth cap or box-count limit; very deep DOMs can overflow the call stack. Extreme finite CSS lengths can overflow `f32` sums because geometry is not saturation-clamped. No panic/unwind guard exists for layout internals. | Typical documents work; hostile extreme inputs need limits before browser exposure. |
| Relayout | Every `layout_document` call recomputes the whole tree from DOM + styles. No incremental relayout, dirty regions, or layout caching. | Correct for a fixed snapshot; performance work remains future work. |
| Fonts/text | `SimpleFontMetrics` is a deterministic quarter-em table for tests; no font loading, system font matching, shaping, or glyph metrics exist. | Layout text widths are test metrics, not real font measurements. |

## 3. Phase 3 CSS and style gaps

### 3.1 CSS syntax and parser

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

### 3.2 Selectors and matching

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

### 3.3 Cascade, inheritance, and values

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
- **Unsupported properties:** properties outside the documented 53 longhands
  and listed shorthands produce `UnsupportedProperty` diagnostics and are
  ignored. Phase 3 originally shipped 30 longhands; Phase 4 added layout-needed
  properties (`box-sizing`, `position`, `top`/`right`/`bottom`/`left`,
  `overflow-x`/`overflow-y`, `flex-*`, `justify-content`, `align-*`, `order`,
  `row-gap`/`column-gap`, `z-index`, `white-space`, `line-height`) and
  shorthands `inset`, `overflow`, `flex`, `flex-flow`, `gap`. `display`
  computes `none`/`inline`/`block`/`inline-block`/`flex`/`grid`; `grid` layout
  is a known gap above, and only `display: none` marks `layout_excluded`.
- **Initial values:** width/height are `auto`, margins/paddings are 0, borders
  initial to `medium none currentColor` which computes width 0 and black.
- **Invalid declarations:** dropped with a span-level diagnostic; the rest of
  the block applies. Diagnostics are capped at 256 (shared default) with
  dropped counts reported in `Stylesheet`/`InlineStyle`/style results.

### 3.4 Media queries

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

### 3.5 Style computation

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

## 4. External WPT tree-construction probe (Phase 1–2)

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

## 5. External CSS parsing probe (Phase 3)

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

## 6. Serializer notes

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

## 7. DOM and parser limits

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
  methods. There are no Web IDL/JavaScript objects or live collections.
- The DOM enforces parentage, acyclicity, child-kind, doctype placement,
  document-element uniqueness, and document text constraints, and rejects
  `Document`/`DocumentFragment` insertion as child nodes while expanding
  fragment children. It does not implement every advanced DOM mutation
  algorithm (for example ranges, shadow trees, or adoption across windows).
- Events are synchronous and callback-based. Listener callbacks cannot mutate
  the same `Document` while dispatch is in progress because dispatch holds
  `&mut Document`; there is no event loop, default action, retargeting, or
  predefined event interface hierarchy.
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

## 8. Measurement gaps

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
- There are no memory/allocation-counter, startup-time, or idle-CPU benchmarks.
  Tokenize/parse timings include result allocation and drop; style-medium
  includes full rule matching and style computation for all connected
  elements. Inputs are synthetic and deterministic; real-world corpora are
  later work.
- Dominance/rule-filtering optimizations, caching, and invalidation have no
  benchmark before/after evidence yet and are not implemented.

## 9. Verification not present yet

- No CI configuration is committed yet.
- No fuzzing or property-based tests are active.
- No browser harness, screenshot comparison, or webpage compatibility corpus
  exists yet, and no WPT/reftest layout conformance suite has been run.
