# Subsystem specification: CSS and style (`vanta-css`, `vanta-style`)

Status: **planned — Phase 3**. No implementation exists yet.

## 1. Purpose and ownership

- `vanta-css` owns the CSS tokenizer, parser, rule and declaration
  representation, selector parsing, selector matching primitives, and
  specificity calculation.
- `vanta-style` owns cascade and inheritance, computed value calculation, the
  style data attached to DOM elements, and style invalidation hints.

Neither crate fetches stylesheets, executes scripts, lays out boxes, or
renders. The browser/network layer supplies stylesheet text and origins.

## 2. Scope and non-goals

Phase 3 scope:

- CSS Syntax Level 3 tokenization and parsing of style rules, declaration
  lists, comments, strings, escapes, numbers, dimensions, and functions.
- Selector parsing for the documented selector subset (type, universal,
  class, ID, attribute, descendant/child/adjacent/general sibling combinators,
  pseudo-classes listed in the Phase 3 plan). Dynamic pseudo-classes are
  accepted in parsing but matching uses explicit state supplied by the
  caller.
- Specificity and source order.
- At-rules needed for basic conditional styles: `@media` with the supported
  media-feature subset, `@supports` if scheduled, and graceful recovery for
  unknown or unsupported at-rules.
- Cascade origins and importance: user-agent, author, inline style, and
  `!important` ordering. Cascade layers and animations are evaluated for
  inclusion by a Phase 3 ADR; if absent they are recorded as unsupported and
  ignored as specified, never approximated silently.
- Inheritance, explicit `inherit`/`initial`/`unset`, and computed values for
  the initial supported property set.
- A per-element style map keyed by `NodeId`.

Non-goals:

- Selector matching in JavaScript (`querySelector`) as a public browser API
  unless the matching interface is reused later.
- Animations, transitions, custom properties beyond the scheduled subset,
  container queries, nesting beyond the scheduled grammar, and full
  browser-grade property coverage. These require separate scope decisions.
- Fetching `@import` or `url(...)` resources. The loader/browser layer owns
  all I/O.

## 3. Inputs, outputs, and interfaces

Inputs:

- Stylesheet text `&str` plus a stylesheet origin (user-agent, author, user),
  optional base location metadata for diagnostics, and a media context
  (viewport size, media type, feature values).
- A `&Document` with element namespaces, attributes, parent/sibling links,
  and class/ID attributes.
- Inline style text from an element's `style` attribute.
- Optional dynamic state for pseudo-class matching (focus, hover, visited
  marker policy; visited styling must not leak history if exposed).

Outputs:

- `Stylesheet` with parsed rules, selectors, declarations, and parse
  diagnostics.
- `ComputedStyle` per element: complete set of supported properties with
  resolved values and a map/marker for unsupported declarations encountered.
- Style invalidation hints when DOM or stylesheet inputs change (coarse
  invalidation is acceptable initially; optimization needs measurement).

Interface principles:

- CSS parser output is immutable and shareable; style computation reads it
  and never mutates parsed sheets.
- `vanta-style` accesses the DOM only through `vanta-dom` public read APIs.
- Unknown properties and invalid values are parsed/ignored according to CSS
  error recovery and produce diagnostics when useful; they do not crash or
  silently become a different valid property.
- Layout receives computed values through a stable, typed interface, not raw
  CSS strings or the DOM.

## 4. Invariants

- Parsing always terminates and never panics on arbitrary `&str`.
- Specificity is a pure function of the selector; source order breaks ties.
- Cascade order is deterministic for a fixed user-agent sheet, author sheets,
  inline styles, media context, and DOM.
- Every styled element has a `ComputedStyle` containing every supported
  property with a valid value, or the property's initial value when nothing
  applies.
- Inherited properties are computed from the parent's computed value, never
  from an uncomputed specified value.
- Unsupported selectors never match accidentally; an invalid selector list is
  handled as specified by selector-list invalidation rules for the supported
  grammar.
- `display: none` elements and their descendants are marked for layout
  exclusion without losing DOM nodes.
- Diagnostic storage is bounded; overflow is visible to the caller.

## 5. Standards references

- CSS Syntax Module Level 3.
- Selectors Level 4 (supported subset documented in Phase 3).
- CSS Cascading and Inheritance Level 4/5 (level pinned by ADR).
- CSS Values and Units, CSS Color, CSS Media Queries where properties require
  them.
- CSSOM for declaration and rule ordering concepts where relevant.
- Web Platform Tests CSS suites for selected areas, used as evidence only
  when actually run.

## 6. Error handling

- Tokenizer and parser recover at the defined CSS recovery points (bad
  string/url, invalid declaration, invalid rule, unknown at-rule).
- Invalid declarations are dropped with a diagnostic category; the rest of
  the declaration block still applies.
- Invalid selectors follow selector-list rules; the style engine never matches
  a partially parsed selector.
- Missing parent computed style, foreign/removed nodes, or unknown property
  IDs are explicit errors or deterministic fallbacks, not panics.
- Unsupported CSS features are reported in the compatibility/diagnostics
  channel and recorded in compat status. They are not emulated with hardcoded
  results.

## 7. Security considerations

- CSS is untrusted input. Limit nesting, token count, declaration count, and
  selector complexity to prevent CPU and memory denial of service.
- `url()` and `@import` values are data only in these crates; no network or
  file access occurs here.
- Selector matching cost can grow with DOM size; avoid exponential matching
  and add time/node-visit budgets if measurements require them.
- Visited-link styling must not expose history; if `:visited` is supported,
  computed styles must use the browser's restricted visited styling model.
- No `unsafe` without review.

## 8. Dependencies

- `vanta-css`: standard library initially; `vanta-core` for spans if shared.
- `vanta-style`: `vanta-css`, `vanta-dom`, and `vanta-core` as needed.
- No CSS or HTML engine dependency. No CSS parser crate unless an ADR later
  justifies it; the current plan is a custom parser.

## 9. Test strategy

- Unit tests for every tokenizer token class, escapes, comments, malformed
  constructs, selectors, specificity, and declaration recovery.
- Cascade tests covering origin, importance, specificity, source order,
  inline styles, inheritance, `inherit`/`initial`/`unset`, and media queries.
- Integration tests compute styles for DOM fixtures built by `vanta-html`.
- Standards fixtures for supported selectors/properties; Web Platform Tests
  selected subsets once a runner exists, with pass/fail counts recorded.
- Performance benchmarks: tokenizer/parser throughput, selector matching on
  large trees, style computation on representative documents. Optimizations
  require before/after measurements.

## 10. Phase status and failure modes

Phase status: **not started**. Phase 3 begins only after DOM Phase 2 provides
the required stable interfaces and a working layout-consumable style contract
is agreed.

| Failure | Detection | Handling |
| --- | --- | --- |
| Malformed CSS | Parser diagnostics and tests | Drop only the affected construct per CSS recovery |
| Unsupported property/selector | Diagnostic or compat record | Ignore per spec; never approximate silently |
| Runaway selector matching | Benchmarks and visit counters in tests | Simplify matching, add budgets if needed |
| Missing/invalid computed style value | Invariant tests | Apply initial value; log internal defect in debug builds |
| Cycle in style dependency (for example inheritance) | Type design (parent-first computation) | Compute in tree order; reject recursive value forms |
