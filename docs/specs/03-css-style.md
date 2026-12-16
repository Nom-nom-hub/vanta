# Subsystem specification: CSS and style (`vanta-css`, `vanta-style`)

Status: **implemented for the documented Phase 3 scope, extended with the
layout-needed property set in Phase 4** (2026-12-16). Known gaps are in
[../KNOWN_GAPS.md](../KNOWN_GAPS.md). Decisions are recorded in ADR-0014
through ADR-0021 (ADR-0017 carries the Phase 4 amendment).

## 1. Purpose and ownership

- `vanta-css` owns CSS Syntax Level 3 preprocessing, tokenization, component
  values, stylesheet/rule/declaration/at-rule parsing, An+B parsing, selector
  parsing, specificity, and selector matching against the Phase 2 DOM.
- `vanta-style` owns media query parsing/evaluation, stylesheet conversion to
  rules and expanded declarations, inline style parsing, cascade ordering,
  inheritance, CSS-wide keywords, computed values, and the per-element style
  map.

Neither crate fetches stylesheets, decodes bytes, executes scripts, lays out
boxes, or renders. Both crates are `#![forbid(unsafe_code)]` and use only the
Rust standard library plus first-party crates (`vanta-core`, `vanta-dom`).

## 2. Scope and non-goals

Implemented Phase 3 scope:

- CSS Syntax Level 3 tokenizer and parser for component values, rules,
  declarations, block contents, at-rules, and An+B, with error recovery,
  byte-span diagnostics, nesting-depth and diagnostic caps.
- Selector subset documented in ADR-0015: type, universal, class, ID,
  attribute operators and `i`/`s` flags, descendant/child/next-sibling/
  subsequent-sibling combinators, dynamic/structural/logical/form/link
  pseudo-classes, Selectors Level 4 specificity, DOM matching with visit
  budget, and selector nesting-depth cap.
- `@media` subset and `@media` flattening; all other at-rules parsed by the
  syntax layer and skipped by the style parser with `UnsupportedAtRule`.
- Cascade origins/importance, inline styles, specificity, source order,
  `inherit`/`initial`/`unset`, and computed values for 65 longhands and the
  documented shorthands (ADR-0016, ADR-0017 as amended in Phase 4 and
  Phase 13). The original Phase 3 baseline had 30 longhands; Phase 4 added
  layout-needed properties: `box-sizing`, `position`, `top`/`right`/`bottom`/
  `left`, `overflow-x`/`overflow-y`, `flex-direction`, `flex-wrap`,
  `justify-content`, `align-items`, `align-self`, `align-content`,
  `flex-grow`, `flex-shrink`, `flex-basis`, `order`, `row-gap`,
  `column-gap`, `z-index`, `white-space`, `line-height`, plus shorthands
  `inset`, `overflow`, `flex`, `flex-flow`, and `gap`. Phase 13 adds `float`,
  `clear`, `vertical-align`, multi-layer background lists,
  `linear-gradient()`/`radial-gradient()`, explicit `background-size`
  lengths, `vh`/`vw` units, and legacy `bgcolor` mapping on
  `body`/`table`/`tr`/`td`/`th` when CSS does not set `background-color`.
- Optional user-agent stylesheet as data, `display: none` layout-exclusion
  markers, iterative connected-tree style computation, and automatic style
  recomputation after DOM mutation (no invalidation cache).

Non-goals and unsupported features:

- Selector namespaces, column combinator, pseudo-elements, unknown
  pseudo-classes, `:nth-child(... of ...)`, form live state, and fieldset
  legend exceptions.
- CSS cascade layers, animations/transitions, custom properties, `revert`/
  `revert-layer`, `calc()`/`min()`/`max()`/`clamp()`, full CSS Color 4/5
  functions and full named-color table.
- Any script API (`querySelector`), CSS Grid placement/track properties,
  transforms, and layout properties beyond the documented 65-longhand set.
- Byte/streaming CSS input, resource fetching, and `@import` resolution.

## 3. Inputs, outputs, and interfaces

Inputs:

- Stylesheet text `&str` with `Origin::{UserAgent, User, Author}`.
- Inline `style` attribute text `&str`.
- A `&Document` from Phase 2 (read through public DOM APIs only).
- `MediaContext` (media type, viewport width/height in CSS pixels; defaults to
  screen 1024×768).
- `MatchContext` (explicit hovered/focused/active/visited `NodeId` sets).
- `ParseOptions` (nesting depth, diagnostics cap) and `MatchOptions` (visit
  budget).

Outputs:

- `vanta_css::TokenizeResult`, token streams, component values, AST types
  (`Rule`, `AtRule`, `QualifiedRule`, `Declaration`, `ComponentValue`), and
  `CssDiagnostic` lists with dropped-error counts where applicable.
- `SelectorList` / `ComplexSelector` / `Specificity`, and `MatchError`.
- `vanta_style::Stylesheet { origin, rules, diagnostics, dropped_diagnostics }`
  and `InlineStyle { declarations, diagnostics, dropped_diagnostics }`.
- `StyleTree` (map from `NodeId` to `ComputedStyle`) plus
  `StyleDiagnostic`/`StyleError` results from `compute_styles`.
- `ComputedStyle` contains every supported longhand (53 properties) with
  typed computed values, including layout-required box/position/overflow/
  flex/alignment/gap/z-index/white-space/line-height fields, and the
  `layout_excluded` flag.

Interface principles:

- Parsed stylesheets are immutable inputs to style computation.
- `vanta-style` accesses the DOM only through public `vanta-dom` APIs.
- Unknown properties, invalid values, unsupported selectors, and skipped
  at-rules produce diagnostics instead of silent substitutes.
- Layout receives typed `ComputedStyle` fields, not raw CSS strings.

## 4. Invariants

- Parsing always terminates and never panics on arbitrary `&str`.
- Tokenizer and parser diagnostics are bounded and dropped counts are
  reported; nested blocks/functions respect the configured depth cap.
- Specificity is a pure function of a parsed selector; source order breaks
  ties; cascade order is deterministic for fixed inputs.
- Every styled connected element has a complete `ComputedStyle` containing
  all `LonghandProperty::ALL` entries.
- Inherited properties compute from the parent's computed value; `em` and
  percentage font sizes resolve against parent computed font size; `rem`
  resolves against the root element's computed font size.
- Unsupported selectors never match accidentally; invalid selector lists are
  rejected according to strict/forgiving rules.
- `display: none` elements and descendants carry `layout_excluded = true`
  without mutating or removing DOM nodes.
- Selector matching cost is bounded by the visit budget and returns
  `MatchError::BudgetExceeded` rather than running unbounded.

## 5. Standards references

- CSS Syntax Module Level 3.
- Selectors Level 4 (subset in ADR-0015).
- CSS Cascading and Inheritance Level 4/5 (chosen order in ADR-0016).
- CSS Values and Units, CSS Color, CSS Media Queries, CSS Display,
  CSS Box Model, CSS Text, CSS Fonts.
- CSSOM ordering concepts for rule/declaration order.
- External `css-parsing-tests` JSON fixtures as a development probe oracle.

## 6. Error handling

- Tokenizer errors: `BadString`, `BadUrl`, `EofInString`, `EofInUrl`,
  `InvalidEscape`, unmatched delimiters, nesting depth, and limit errors.
- Parser recovers per CSS Syntax 3: affected constructs are dropped, remaining
  rules/declarations continue, and `CssDiagnostic`s carry stable codes and
  spans.
- Style declarations report `UnsupportedProperty` or `InvalidValue` and are
  dropped; unknown at-rules report `UnsupportedAtRule`; unsupported/malformed
  media queries report `InvalidMediaQuery` and skip the rule.
- Foreign/unknown/non-element nodes and match budget exhaustion are typed
  `MatchError` values propagated through `StyleError::Match`.
- There is no error swallowing: diagnostics are returned in public result
  structures with dropped counts when capped.

## 7. Security considerations

- CSS is untrusted input. Parser nesting depth defaults to 256, diagnostics
  to 256 with drop counting, selector nesting depth to 32, and selector match
  visits to 1,000,000; all are configurable through explicit options.
- Style traversal is iterative over the connected DOM tree; no recursion on
  DOM depth.
- `url()` and `@import` are syntax data only; no network or file access
  occurs in these crates.
- `:visited` uses only caller-supplied explicit state; no history is
  inspected, so styling cannot leak visited history.
- No `unsafe`; no third-party dependencies.

## 8. Dependencies

- `vanta-css`: `vanta-core` (byte spans), `vanta-dom` (DOM read APIs for
  matching), standard library.
- `vanta-style`: `vanta-css`, `vanta-core`, `vanta-dom`, standard library.
- No CSS parser or selector engine dependency exists.

## 9. Test strategy and measured results

- `tests/css_tokenizer.rs` (8 tests): preprocessing; numbers/percentages/
  dimensions; identifiers/hashes/at-keywords/match operators; escapes;
  comments; bad strings and EOF in string/url/every construct state.
- `tests/css_parser.rs` (6 tests): component value lists and blocks; rules,
  declarations, at-rules, recovery; one-* entry points and extra input;
  block contents; An+B; depth and diagnostic caps.
- `tests/css_selectors.rs` (7 tests): specificity per Selectors 4; rejection
  of invalid/unsupported selectors; type/class/ID/attribute matching; all
  combinators; pseudo-classes; forgiving `:is()`/`:where()` vs strict lists;
  limit errors and match budgets/foreign handles.
- `tests/css_style.rs` (13 tests): initial values for all properties; all
  longhands/shorthands; color forms and invalid values; font family/size/
  weight and relative keywords; lengths/percentages/auto/borders; CSS-wide
  keywords and inheritance; origins/importance/specificity/order; inline
  styles; media queries and skipped at-rules; declaration recovery and
  diagnostics; `display: none` exclusion/inline diagnostics; DOM mutation
  recomputation and optional UA sheet; standalone inline parsing and
  diagnostic caps.
- External probe (`tools/css_parsing_probe.py` + `examples/dump_css`):
  9 fixture files, 277 total, 277 passed, 0 failed; 14 files skipped with
  printed reasons (`stylesheet_bytes.json` and CSS Color 3/4/5 files).
- Benchmarks (`cargo bench --bench phase3`) cover tokenizing, CSS syntax
  parsing, style stylesheet parsing, and style computation; measured numbers
  are in [../PERFORMANCE.md](../PERFORMANCE.md).

## 10. Phase status and failure modes

Phase status: **complete for the documented Phase 3 scope**, with the
property set extended in Phase 4; layout itself is specified in
[04-layout.md](04-layout.md). Renderer and later phases remain planned. Full
details of omitted features are in [../KNOWN_GAPS.md](../KNOWN_GAPS.md).

| Failure | Detection | Handling |
| --- | --- | --- |
| Malformed CSS | Parser diagnostics and tests | Drop only affected construct per CSS recovery; record code/span |
| Unsupported property/selector/at-rule | Diagnostic / `UnsupportedSelector` | Ignore rule/declaration; never approximate silently |
| Deep nesting or diagnostic flood | Configurable caps; tests | `LimitExceeded`/nesting diagnostic; bounded list + drop count |
| Runaway selector matching | Visit counter; budget tests | `BudgetExceeded` error; no unbounded work |
| Unsupported media query | `InvalidMediaQuery` | Skip whole enclosing `@media`; conservative, documented |
| Foreign/unknown DOM handle | Handle validation in matching | Typed `MatchError`; no panic |
