# ADR-0013: Event Dispatch Foundation

- **Status:** Accepted (Phase 2)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

Phase 2 needs enough of the DOM event model for later CSS/JavaScript and
browser layers: event objects, listeners, capture and bubble phases, dispatch
order, cancellation, and listener removal. Full browser plumbing (event loop,
predefined UI events, default actions, shadow DOM retargeting, JavaScript
callbacks) is out of scope.

## Decision

- **Types:** `Event` with `event_type`, `bubbles`, `cancelable`, `composed`,
  `target`, `current_target`, `event_phase`, propagation flags, passive flag,
  and default-prevented state. `EventInit` carries the constructor flags;
  `EventPhase` exposes `None`, `Capturing`, `AtTarget`, and `Bubbling` with
  numeric values `0`–`3`.
- **Listeners:** `Document::add_event_listener(target, event_type, options,
  callback)` stores a `Box<dyn FnMut(&mut Event)>` keyed by target node and
  returns an opaque `EventListenerId`. Options are `capture`, `once`, and
  `passive`. Removal checks the target handle and listener id/type; removing an
  absent listener is a no-op. Identical callbacks are not deduplicated (each
  registration is distinct). Listener ids are per-document and monotonic.
- **Dispatch:** `dispatch_event(target, &mut Event) -> Result<bool, DomError>`
  fixes the ancestor path before invoking listeners. Order is:
  1. capture listeners from the root down to the target's parent;
  2. target capture listeners, then target non-capture listeners;
  3. bubble listeners from the target's parent up to the root when
     `bubbles` is true.
  Non-bubbling events still run capture and target listeners. The return value
  is `Ok(true)` when the event is not canceled and `Ok(false)` when
  `prevent_default` canceled a cancelable event.
- **Cancellation and stopping:** `stop_propagation` stops later path nodes but
  allows remaining listeners at the current target; `stop_immediate_propagation`
  also stops remaining listeners at the current target. `prevent_default`
  only affects cancelable events and is ignored while a passive listener runs.
- **Validation and state:** Foreign/unknown targets fail with the corresponding
  `DomError`. Dispatching an event that is already being dispatched returns
  `EventDispatchInProgress`. A completed event can be dispatched again
  sequentially; dispatch resets per-dispatch state and sets the new target.
- **Storage:** Listener entries live in the `Document` (not in arena node
  records) so node layout stays compact. `Document::clone` copies nodes but
  not listeners.

## Consequences

- Tests cover order, phase values, target/current-target, non-bubbling capture,
  `stop_propagation` vs `stop_immediate_propagation`, `once`, removal,
  passive/cancelable cancellation, and foreign-handle rejection.
- Callbacks are Rust closures with `&mut Event`; there is no JavaScript `this`,
  event handler attributes, or event loop integration yet.
- `composed` is stored and exposed but there is no shadow DOM or retargeting.
- Default browser actions and predefined event interfaces are not
  implemented.

## Failure Modes and Mitigations

| Failure | Detection | Handling |
| --- | --- | --- |
| Wrong capture/bubble order | Order tests over a three-level tree | Fixed path list and phase loops |
| Listener runs twice for a `once` listener | Once/removal tests | `once` entries removed after invocation |
| Passive listener cancels event | Cancellation tests | Passive flag suppresses `prevent_default` |
| Foreign target handle | Owner-tag check | `ForeignNode`; no listener entry or dispatch |
| Recursive dispatch of same event | Busy flag | `EventDispatchInProgress` error |
| Missing browser plumbing mistaken for full events | Known gaps and docs | Documented limits in spec and KNOWN_GAPS |

## References

- WHATWG DOM Living Standard: events, EventTarget, dispatch algorithm,
  listener options.
- ADR-0010, ADR-0011.
- `docs/specs/02-dom.md`, `tests/events.rs`.
