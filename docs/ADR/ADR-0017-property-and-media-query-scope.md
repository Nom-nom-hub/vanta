# ADR-0017: Supported Property and Media Query Scope

- **Status:** Accepted (Phase 3); amended in Phase 4 (see Amendment below)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

> **Phase 4 amendment:** The original Phase 3 baseline below covered 30
> longhands. Phase 4 extended the supported set to **53 longhands** by adding
> `box-sizing`, `position`, `top`, `right`, `bottom`, `left`, `overflow-x`,
> `overflow-y`, `flex-direction`, `flex-wrap`, `justify-content`,
> `align-items`, `align-self`, `align-content`, `flex-grow`, `flex-shrink`,
> `flex-basis`, `order`, `row-gap`, `column-gap`, `z-index`, `white-space`,
> and `line-height`, plus shorthands `inset`, `overflow`, `flex`, `flex-flow`,
> and `gap`. Statements below that `position`, `line-height`, or flex
> subproperties are unsupported apply only to the original Phase 3 baseline;
> grid layout and sticky positioning remain Phase 4 known gaps. Layout
> decisions are in ADR-0018 through ADR-0021.

## Context

CSS has a very large property universe. Phase 3 needs a small, real property
set that computes correctly and is sufficient for early Phase 4 layout, with a
honest boundary for everything else. Media queries need enough conditional
support for basic screen/print/viewport rules without pretending to evaluate
unknown features.

## Decision

- Supported longhands in the original Phase 3 baseline (30 total, exposed in
  `LonghandProperty::ALL`, since extended to 53 by the Phase 4 amendment):
  - color/background: `color`, `background-color`;
  - fonts/text: `font-family`, `font-size`, `font-weight`, `font-style`,
    `text-align`;
  - display/box: `display`, `width`, `height`;
  - spacing: `margin-top/right/bottom/left`,
    `padding-top/right/bottom/left`;
  - borders: `border-top/right/bottom/left-width`, `-style`, `-color`.
- Supported shorthands: `margin`, `padding`, `border`,
  `border-width`, `border-style`, `border-color`, and
  `border-top/right/bottom/left`. Shorthands expand to longhands in the
  declaration list; unsupported longhand properties or invalid values yield
  `UnsupportedProperty`/`InvalidValue` diagnostics.
- Values:
  - lengths in `px`, `em`, `rem`, `pt`, `pc`, `in`, `cm`, `mm`, `q`; unitless
    zero accepted; negative widths/heights/paddings/border widths rejected;
    margins accept negative lengths;
  - percentages for width, height, margins, and paddings; `auto` for width,
    height, and margins;
  - colors: 3/4/6/8-digit hex, `rgb()`/`rgba()` comma and space/slash forms,
    `hsl()`/`hsla()` comma and modern forms, `transparent`, `currentColor`,
    and a documented 22-name subset (`transparent`, 16 basic color keywords,
    `orange`, `rebeccapurple`, `grey`, `magenta`, `cyan`). The full CSS Color
    named-color table, Color 4/5 spaces/functions (`lab`, `lch`, `oklab`,
    `oklch`, `hwb`, `color()`), and full modern color grammar are not
    implemented;
  - `font-family` accepts quoted names, identifier sequences, and generic
    families; initial is `serif`;
  - `font-size` accepts lengths, percentages, `smaller`/`larger` (factor 1.2),
    and absolute keywords on a fixed 16px-medium scale:
    `xx-small` 9, `x-small` 10, `small` 13, `medium` 16, `large` 18,
    `x-large` 24, `xx-large` 32, `xxx-large` 48;
  - `font-weight` accepts numeric 1..1000 and `bolder`/`lighter` with
    documented thresholds (`bolder`: <350→400, <550→700, else 900;
    `lighter`: <=500→100, <=700→400, else 700);
  - `font-style` accepts `normal` and `italic`; `oblique` and its angle form
    are not supported;
  - `display` accepts `none`, `inline`, `block`, `inline-block`, `flex`,
    `grid`. These are computed keywords only; no layout is performed yet.
  - `text-align` accepts `start`, `end`, `left`, `right`, `center`, `justify`.
- Initial values include: `color` black, `background-color` transparent,
  `font-family` serif, `font-size` 16px, `font-weight` 400, `font-style`
  normal, `text-align` start, `display` inline, width and height `auto`,
  margins 0, padding 0, borders `medium none currentColor` (computed initial
  border width is 0 because the initial style is `none`, and computed initial
  border color is black after resolving `currentColor`).
- `@media` supports media types `all`, `screen`, `print`, plus syntactically
  valid unknown types that never match; `not` and `only` qualifiers; comma OR
  lists; `and`-combined features `min-width`, `max-width`, `width`,
  `min-height`, `max-height`, `height` (lengths; `em`/`rem` use 16px), and
  `orientation`. Unsupported or malformed media features/queries produce
  `InvalidMediaQuery` and skip the entire `@media` rule conservatively
  (rather than evaluating it false).
- At-rules parsed vs skipped: `@media` is parsed and flattened into style
  rules with media conditions; declarations containing at-rules are skipped
  with `UnsupportedAtRule`. `@charset`, `@import`, `@namespace`, `@supports`,
  `@font-face`, `@keyframes`, `@-webkit-keyframes`, `@layer`, `@container`,
  `@scope`, and unknown at-rules are parsed by the syntax layer and skipped
  with `UnsupportedAtRule` by the style stylesheet parser. None of them is
  applied.

## Consequences

- Every property in the documented list has a typed computed representation;
  there are no stub properties that return a default while claiming support.
- Layout consumes typed values for this baseline; Phase 4 added the layout
  properties listed in the amendment above. Grid layout, sticky positioning,
  animations, transitions, custom properties, and
  `calc()`/`min()`/`max()`/`clamp()` remain later work or known gaps.
- Unsupported media features skip the enclosing rule, which is conservative
  but differs from browsers that evaluate invalid/unknown features as false
  per individual feature; documented in `docs/KNOWN_GAPS.md`.
- Adding properties or media features requires extending the typed value
  enums, parse tests, computed-value tests, and this list together.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Unsupported property | `UnsupportedProperty` diagnostic | Declaration ignored; no default substituted |
| Invalid value / negative length | `InvalidValue` diagnostic | Declaration ignored |
| Unsupported media feature | `InvalidMediaQuery` | Whole `@media` rule skipped; no false-positive application |
| Shorthand with wrong arity/value | Value parser rejection | Whole shorthand declaration ignored |
| Unit/percentage misuse | Typed `SpecifiedValue` parser | Rejected instead of coerced |

## References

- CSS Values and Units, CSS Color, CSS Display, CSS Box Model, CSS Text,
  CSS Fonts, CSS Media Queries.
- `crates/vanta-style/src/values.rs`, `crates/vanta-style/src/media.rs`,
  `crates/vanta-style/src/stylesheet.rs`.
