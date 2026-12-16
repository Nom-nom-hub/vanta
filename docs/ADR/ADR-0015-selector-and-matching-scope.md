# ADR-0015: Selector Grammar, Specificity, and DOM Matching Scope

- **Status:** Accepted (Phase 3)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 3 selectors must parse a useful Selectors Level 4 subset, compute
specificity correctly, and match against the Phase 2 DOM without adding a
selector engine dependency or permissive silent matches for unsupported
features.

## Decision

- `vanta-css::selectors` parses selector lists strictly: any invalid selector
  in a top-level list rejects the entire list. Within `:is()` and `:where()`,
  forgiving parsing skips invalid branches as Selectors 4 specifies, while a
  resource-limit error is never swallowed.
- Supported simple selectors: type, universal, class, ID; attribute presence
  and `=`, `~=`, `|=`, `^=`, `$=`, `*=` with optional ASCII-case-insensitive
  (`i`) or sensitive (`s`) flags; and the documented pseudo-class set below.
- Supported combinators: descendant, child (`>`), next-sibling (`+`), and
  subsequent-sibling (`~`). The column combinator (`||`) and namespace
  prefixes are rejected as unsupported rather than approximated.
- Supported pseudo-classes: dynamic `:hover`, `:focus`, `:active`, `:visited`
  (explicit caller-supplied `MatchContext` sets only); structural `:root`,
  `:empty`, `:first-child`, `:last-child`, `:only-child`, `:nth-child()`,
  `:nth-last-child()`, `:first-of-type`, `:last-of-type`, `:only-of-type`,
  `:nth-of-type()`, `:nth-last-of-type()`; logical `:not()` (strict list),
  `:is()`, `:where()`; form/link `:disabled`, `:enabled`, `:checked`, `:link`,
  `:any-link`.
- Pseudo-elements (`::before`, etc.), unknown pseudo-classes, namespaces, and
  `:nth-child(... of ...)` are unsupported and return
  `UnsupportedSelector` or `Invalid`.
- Specificity follows Selectors Level 4: IDs, class/attribute/pseudo-class,
  type/pseudo-element triples with saturating arithmetic; `:where()` adds
  zero; `:is()` and `:not()` add the maximum specificity of their list;
  `:nth-child()` and friends add the pseudo-class count (the `An+B` argument
  does not add). `SelectorList::specificity()` returns per-selector triples;
  the cascade compares the winning complex selector's triple.
- Matching uses Phase 2 DOM read APIs only. Dynamic states come from
  `MatchContext`; `:visited` never inspects history. Attribute matching is
  case-insensitive for HTML attribute names; ASCII `i` matches
  case-insensitively; type matching is ASCII-case-insensitive in HTML and
  sensitive in other namespaces.
- Limits: selector nesting depth defaults to 32; a single match has a default
  budget of 1,000,000 compound checks and returns `MatchError::BudgetExceeded`
  rather than running unbounded. Foreign/unknown/non-element handles return
  typed `MatchError` values.

## Consequences

- Unsupported selectors fail visibly and never match accidentally.
- `:disabled`/`:enabled` cover HTML form controls with their own `disabled`
  attribute or a disabled `fieldset` ancestor; the fieldset-first-legend
  exception and `optgroup` propagation are not implemented.
- `:checked` is attribute-based (`input[checked]`, `option[selected]`) and does
  not model live form state. `:link`/`:any-link` cover HTML `a`, `area`, and
  `link` with `href`; `:visited` is only what the caller supplies.
- The engine has no selector invalidation cache yet; style computation matches
  rules against each styled element on every call.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Invalid selector list | Parser error tests | Reject whole selector list; rule skipped with diagnostic |
| Unsupported selector feature | `UnsupportedSelector` error | Rule not applied; never silently treated as matching |
| Exponential/ancestor matching cost | Visit budget tests | `BudgetExceeded` error; default budget 1,000,000 visits |
| Deeply nested `:is()`/`:not()` | Selector depth cap | `LimitExceeded` error, propagated even in forgiving lists |
| Foreign or non-element node | Handle validation | Typed `MatchError`; no arena access outside document |

## References

- Selectors Level 4.
- `crates/vanta-css/src/selectors.rs`, `crates/vanta-css/src/an_plus_b.rs`,
  `tests/css_selectors.rs`.
