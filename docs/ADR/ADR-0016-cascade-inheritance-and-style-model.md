# ADR-0016: Cascade, Inheritance, and Computed Style Model

- **Status:** Accepted (Phase 3)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

`vanta-style` must turn parsed stylesheets, inline `style` attributes, and the
Phase 2 DOM into complete computed styles for the supported property set,
with deterministic origin/importance/specificity ordering and explicit CSS-wide
keyword handling.

## Decision

- A `Stylesheet` keeps its `Origin` (`UserAgent`, `User`, `Author`), flattened
  style rules (with enclosing media conditions), and bounded diagnostics.
  `parse_inline_style` returns declarations plus diagnostics; inline styles
  are always treated as `Origin::Author` with the inline flag set.
- Cascade precedence is a total order on `(origin rank, inline, specificity,
  source order)`:
  - origin rank, low to high: UA normal 0, user normal 1, author normal 2,
    author important 3, user important 4, UA important 5;
  - inline beats non-inline rules within the same origin/importance rank;
  - specificity compares `(ids, classes, elements)` lexicographically;
  - later source order wins ties.
  Declarations expand shorthands to longhands before the cascade, using the
  same parsed value and `!important` flag.
- Inheritance is computed parent-first over the connected element tree.
  Inherited properties are `color`, `font-family`, `font-size`, `font-weight`,
  `font-style`, and `text-align`; all other supported properties are
  non-inherited. `inherit` takes the parent's computed value, `initial` takes
  the property's initial value, and `unset` behaves as `inherit` for inherited
  properties and `initial` otherwise. `revert` and `revert-layer` are not
  supported and are dropped as `InvalidValue`, not approximated.
- `compute_styles(document, sheets, media, context)` returns a `StyleTree`
  keyed by `NodeId` and a `StyleResult` of style diagnostics plus dropped
  count. Only connected tree elements are styled; detached nodes and template
  contents are not. The traversal is iterative, and recomputation after a DOM
  mutation uses current DOM state (no invalidation cache yet).
- `display: none` marks the element and its descendants with
  `layout_excluded = true` without removing DOM nodes or skipping inherited
  value computation needed by callers.
- Font-size relative units (`em`) resolve against the parent computed font
  size; `rem` resolves against the root element's computed font size (initial
  root size 16px). Absolute lengths use 96 CSS px per inch. Percentages for
  widths, heights, margins, and paddings remain percentages in computed
  values for layout; font-size percentages resolve to px.
- Border width computes to 0 when the corresponding border style is `none` or
  `hidden`, otherwise resolves `thin`/`medium`/`thick` (1/3/5px) or length.
  `currentColor` resolves to the element's computed `color`.
- `default_user_agent_stylesheet()` and `DEFAULT_USER_AGENT_CSS` provide a
  small optional UA sheet as data. It is not applied automatically; callers
  decide whether to include it.
- Matching is called with a default visit budget. `compute_styles` returns a
  `StyleError::Match` when selector matching fails, including budget
  exhaustion.

## Consequences

- Cascade results are deterministic for a fixed DOM, sheets, media context,
  and match context.
- The style tree is a flat map of computed values; layout receives typed
  values, not raw CSS strings. There is no custom-property map, cascade layer
  ordering, animation origin, or invalidation hint yet.
- Full recomputation is intentional for correctness in Phase 3; caching needs
  measurements and invalidation rules before it is added.
- Unsupported properties and invalid values produce diagnostics in the
  `Stylesheet`/`InlineStyle` parse result; declarations are dropped rather
  than becoming defaults silently.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Invalid declaration or selector | Parse diagnostics | Drop only the affected declaration/rule; continue parsing |
| Unknown property or bad value | `UnsupportedProperty`/`InvalidValue` diagnostic | Declaration omitted; no fake fallback value |
| Selector budget exceeded | `MatchError::BudgetExceeded` | Propagated as `StyleError::Match` from style computation |
| Missing/foreign node in match | Typed `MatchError` | Propagated error; no panic or silent mismatch |
| Unsupported media feature | `InvalidMediaQuery` diagnostic | Skip the whole `@media` rule conservatively |
| Pathological selector matching | Visit budget and benchmarks | Bounded failure; no exponential runaway allowed |

## References

- CSS Cascading and Inheritance Level 4/5; CSS Values and Units; CSS Display;
  CSS Box Model; CSS Color.
- `crates/vanta-style/src/{stylesheet,style,values,media}.rs`,
  `docs/specs/03-css-style.md`, `tests/css_style.rs`.
