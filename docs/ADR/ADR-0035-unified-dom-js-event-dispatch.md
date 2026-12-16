# ADR-0035: Unified Rust DOM and JavaScript listener dispatch

Status: **Accepted** (Phase 8, 2026-12-16)

## Context

Phase 2 added Rust DOM listeners (`vanta-dom::events`, closures receiving
`&mut Event`). Phase 6 added JavaScript listeners stored in `Runtime::listeners`
with their own event object and dispatch path. Phase 8 requires a click in the
window to reach page scripts and be visible to the DOM, with browser default
actions (link activation, scrolling, focus, text input) honoring
`preventDefault()` and propagation from both listener systems.

## Decision

1. Do not merge the two listener stores. Instead add host-coordinated dispatch
   that traverses the event path once and invokes both stores at each node:
   - `vanta_dom::Event::set_host_dispatch_state(target, current_target, phase)`
     sets shared target/phase/current-target state;
   - `Document::invoke_event_listeners_at(node, event, capture)` invokes the
     Rust listeners at one node without traversing;
   - `Event::mark_canceled()` and `Event::finish_host_dispatch()` let the host
     synchronize state after JS listeners and reset transient state;
   - `vanta_js::HostEventInit` and `Runtime::dispatch_host_event(doc, target,
     init)` create a DOM `Event` plus a JS event object with own properties
     (`clientX`, `clientY`, `deltaY`, `key`, `data`), walk capture → target →
     bubble, and at each node run Rust listeners then JS listeners for the same
     capture flag.
2. Synchronization after each listener group copies cancellation/stop flags
   between the DOM `Event` and JS `EventData`. A Rust `prevent_default()` is
   visible as `defaultPrevented === true` to JS listeners and suppresses
   default actions; JS `preventDefault()`/`stopPropagation()`/
   `stopImmediatePropagation()` are honored by subsequent Rust and JS
   listeners and by the host return value (not canceled) and page default
   actions.
3. `PageView` routes real host input (mouse move/down/up/click, wheel, keydown,
   input, focus/blur) through `dispatch_host_event`. Hit testing uses layout
   paint order in reverse and maps text boxes to the nearest element ancestor.
   After dispatch, page styles/layout/display list are rebuilt.
4. Default actions implemented in the browser shell: link navigation on
   uncanceled click, focus transitions/`:focus`, hover/`:active` state,
   wheel scrolling when not canceled, address-bar editing, and trusted shell
   shortcuts. These are not triggered by page-dispatched synthetic events.
5. Existing `Document::dispatch_event` and `Runtime::dispatch_event` remain for
   their original semantics and tests; only browser host input uses the unified
   path.

## Alternatives considered

- **Store JS callbacks inside `vanta-dom`'s listener map:** would couple the DOM
  crate to the JS value/runtime model or force an abstraction over closures
  that erases event objects; the two crates have different ownership and
  callable value representations. Rejected.
- **Dispatch twice (once per system) and merge results:** would double-traverse
  and cannot faithfully implement `stopPropagation()` ordering at intermediate
  nodes. Rejected.
- **Move all page input handling into `vanta-app`:** would bypass browser
  headless testability and duplicate layout hit testing; input mapping belongs
  to the toolkit-independent session. Rejected.
- **JavaScript-only event path with Rust DOM listeners removed:** would break
  Phase 2 APIs and host-side integrations. Rejected.

## Consequences

- Within one node and capture group, Rust listeners run before JS listeners
  because the stores remain separate; this ordering is documented and tested.
- `Event` carries no host pointer coordinates for Rust listeners (only
  target/phase/cancel flags); JS listeners get `clientX`/`clientY`/`deltaY`/
  `key`/`data` as event properties. Rust host tests needing coordinates use
  the session/window API.
- Event classes are minimal: there are no `MouseEvent`/`KeyboardEvent`
  constructors, `relatedTarget`, `button`, `buttons`, modifier properties,
  `keyCode`, or text-input value mutation. JS scripts get the basic type and
  listed properties.
- Page focus/hover/active uses re-matching with `MatchContext` sets; there is
  no selector invalidation cache, so every event rebuilds style/layout.
- Timers/microtasks run at page assembly, not on wall-clock schedules while the
  window is open; input dispatch does not yet pump timers.
