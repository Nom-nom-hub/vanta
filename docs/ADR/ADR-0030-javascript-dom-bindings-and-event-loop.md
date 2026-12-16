# ADR-0030: DOM bindings and deterministic event loop

- Status: Accepted (Phase 6)
- Date: 2026-12-16

## Context

Scripts need real DOM access (`document.querySelector`/`getElementById`,
attributes, `textContent`, `style`, `classList`, `createElement`, `appendChild`,
`addEventListener`) whose writes flow through the Phase 2 DOM and become
visible to Phase 3/4 style and layout. The engine also needs promises,
microtasks, timers, and an ordering guarantee that tests can assert without a
wall clock or threads. No network is allowed in Phase 6.

Constraints discovered in the Phase 2 DOM API:
- `Document::add_event_listener` takes a Rust callback that cannot hold `&mut
  Document` while dispatch runs, so a script listener that mutates the DOM
  would conflict with `&mut Document`.
- DOM views are borrow-based; JS wrappers need stable identity and owned
  handles that detect foreign/stale nodes.
- Selector parsing/matching already exists in `vanta-css` and must be reused
  rather than reimplemented.

## Decision

**Host wrappers.** `ObjectKind::Host(HostObject)` carries only validated host
data: `Document { document_id }`, `Node(NodeId)`, `Style(NodeId)`,
`ClassList(NodeId)`, and `Event(Rc<RefCell<EventData>>)`. Wrappers are cached
per runtime (`node_cache`, `style_cache`, `classlist_cache`, `document_cache`)
so repeated property reads return the same object. Every accessor/method
extracts the handle, validates the receiver, converts arguments with
`ToString`/`ToNumber`, and calls public Phase 2 `Document` methods
(`create_element`, `create_text`, `append_child`, `remove_child`,
`set_attribute`, `remove_attribute`, `set_text_content`, `class_list`, …).
DOM errors map to JavaScript `TypeError` (invalid selector maps to
`SyntaxError`). `querySelector`/`querySelectorAll` call
`vanta_css::parse_selector_list` and `matches_selector_list` over descendants
in tree order; results are plain array snapshots.

**`style` and `classList`.** `style` is a wrapper exposing 16 camelCase inline
properties plus `getPropertyValue`/`setProperty`/`removeProperty`; each write
rewrites the element's `style` attribute so the Phase 3 style engine sees it
on the next `compute_styles`. `classList` wraps Phase 2 `ClassList` methods and
exposes `length`/`value`.

**Events.** JavaScript listeners are stored in
`Runtime.listeners: HashMap<(NodeId, String), Vec<ListenerEntry>>` rather than
the Phase 2 document listener map. Listener entries carry id, capture, once,
passive, callback. Dispatch (`Runtime::dispatch_event` or
`node.dispatchEvent`/`document.dispatchEvent`) computes the ancestor path from
the target to the document root, runs capture (root to parent), target
(capture then non-capture), and bubble phases, invokes callbacks with `this`
as the node/document wrapper and the event wrapper as argument, honors
`once`, `passive` (no `preventDefault`), duplicate suppression, and
`stopPropagation`/`stopImmediatePropagation`. Listener exceptions are recorded
in `uncaught_errors` and dispatch continues. Event targets/currentTargets are
reported through cached node wrappers; host code can dispatch synthetic events
with `Runtime::dispatch_event(doc, target, type, bubbles, cancelable)`.
Phase 2 Rust listeners and JS listeners are separate systems and do not
trigger each other. This trade-off is documented as a gap rather than
rewriting the Phase 2 DOM event signature in Phase 6.

**Event loop.** The loop is a host-driven deterministic virtual clock:
- `now_ms` starts at 0. `setTimeout(callback, delay, ...args)` computes
  `due = now_ms + max(0, delay)` and assigns an increasing id; timers are picked
  by due time then id. `clearTimeout(id)` marks/removes them. No HTML nesting
  clamp, intervals, or string callbacks.
- Microtasks are a FIFO `VecDeque<Job>` containing promise reactions and
  `queueMicrotask` callbacks. `run_script` drains the queue after top-level
  execution. Promise `then`/`catch`/`finally` attach reactions and enqueue
  jobs when settled; missing handlers forward; throwing handlers reject the
  result promise. No thenable adoption or unhandled-rejection reporting.
- `advance_time(doc, delta)` drains microtasks, runs timers due by the new
  time (draining microtasks after each timer), then advances `now_ms`.
  `run_event_loop(doc)` drains and runs timers until none remain, advancing to
  each due time. Callback errors are recorded, not propagated. Caps: 10,000
  microtasks per checkpoint, 10,000 timer tasks per `run_event_loop` (returns
  a recorded `RangeError`).
- No threads, wall-clock timers, or network I/O are involved, so ordering is
  reproducible in tests.

## Consequences

- DOM mutations are visible to Phase 3/4 after re-running `compute_styles` and
  `layout_document`; `tests/js_phase6.rs` asserts changed computed style,
  layout box for an appended node, and layout text.
- Script callbacks can freely mutate the DOM while handling events because the
  runtime, not `Document`, owns the listener list.
- JS and Phase 2 Rust event systems are not unified; inline handlers, event
  classes beyond `Event`, default actions, window event listeners, and
  retargeting are absent.
- Virtual time means no real waiting; hosts that later integrate rendering can
  call `advance_time` per frame and `run_event_loop` when idle. A future
  network/browser phase can add task sources without changing the microtask
  contract.
- Wrapper caches are keyed by `NodeId`/document id and are never evicted
  during a runtime's life; combined with non-GC `Rc` cycles this bounds
  long-lived runtime memory (documented in ADR-0028).
