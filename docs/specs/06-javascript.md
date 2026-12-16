# Subsystem specification: JavaScript (`vanta-js`)

Status: **planned — Phase 6**. No implementation exists yet.

## 1. Purpose and ownership

`vanta-js` is VANTA's custom JavaScript implementation: lexer, parser, AST,
runtime values and objects, execution engine, lexical environments, functions
and closures, exceptions, built-in objects scheduled by the phase plan, an
event loop foundation, timers, promises, and a narrow host-binding boundary
to the DOM and browser APIs.

It does not parse HTML/CSS, lay out or render pages, perform network I/O
directly, or embed another JavaScript engine.

## 2. Scope and non-goals

Phase 6 scope (incremental, with explicit feature status):

- Lexer and parser for the scheduled ECMAScript grammar subset, including
  strict mode directives, automatic semicolon insertion rules for the
  supported grammar, Unicode escapes in identifiers/literals, template
  literals, modules or scripts as scheduled.
- AST with spans for diagnostics and future tooling.
- Runtime values: `undefined`, `null`, booleans, numbers (IEEE-754 double),
  strings, symbols if scheduled, objects, functions, and later BigInt if
  scheduled. Exact scheduling of each feature is tracked in the Phase 6 plan.
- Objects with prototypes, property attributes, getters/setters if scheduled,
  arrays, and built-in prototype methods as implemented.
- Lexical environments, scope chains, hoisting for supported declarations,
  closures, `this` binding rules, and function calls.
- Statements and expressions scheduled for Phase 6: variables, control flow,
  functions, objects/arrays, operators, exceptions (`try`/`catch`/`finally`/
  `throw`), classes if scheduled, destructuring if scheduled.
- Exceptions propagate as typed runtime errors catchable by JavaScript;
  uncaught exceptions are reported to the host with location info.
- Event loop foundation: task queue, microtask checkpoint, promise reactions,
  and timer scheduling via a host clock abstraction.
- DOM bindings through a narrow host interface: property get/set, method
  calls, event listener registration and dispatch invocation. Binding
  arguments are validated and converted explicitly.

The initial engine is an interpreter as required by the brief. A bytecode VM,
JIT, or inline caches are future work only if benchmarks justify them.

Non-goals for Phase 6: full ECMAScript conformance, WebAssembly, JIT
compilation, SharedArrayBuffer/threads, Workers, Web APIs beyond the scheduled
bindings, browser extension script APIs, and source maps unless scheduled.

## 3. Inputs, outputs, and interfaces

Inputs:

- Script source text `&str` with a source origin/URL identifier for
  diagnostics and same-origin policy decisions made by the host.
- A host/bindings object implementing documented interfaces for global
  objects, timers, console/diagnostics, and DOM operations.
- Event-loop tasks and microtasks submitted by the host or by script.
- Runtime limits/policies supplied by the host (for example recursion depth,
  allocation thresholds for the host's memory accounting).

Outputs:

- Parsed scripts/AST or parse errors with source spans.
- Runtime completion values or thrown JavaScript error values.
- Host-visible effects performed only through the bindings interface (DOM
  mutations, timer registration, event listener changes, diagnostics).
- Pending tasks/microtasks and timer requests for the browser event loop.
- Resource usage counters for diagnostics and scheduling decisions.

Interfaces:

- Scripts never receive raw `NodeId` handles or Rust pointers. DOM bindings
  keep a validated node reference and call public DOM APIs. Every index,
  string, and object crossing the boundary is converted explicitly.
- Network access is never exposed directly to script; future `fetch` calls go
  through host APIs that enforce origins, CSP, and network policy.
- The host owns the event loop scheduling policy (which task runs when,
  rendering opportunities, timer clamping policy). `vanta-js` owns job and
  microtask queue semantics.
- Errors crossing into the host are typed (parse error, thrown value,
  internal error) and include script origin/position where available.

## 4. Invariants

- Evaluation is deterministic for a fixed script, host responses, and task
  ordering.
- The parser never panics on arbitrary `&str`; all syntax errors are returned
  with spans.
- All object property operations respect property descriptors and prototype
  chains as implemented; no accidental direct map mutation.
- Values are never freed while reachable; the garbage-collection or
  reference-management strategy is decided by a Phase 6 ADR. If reference
  counting is considered, cycles must be addressed; no leaks presented as
  acceptable without measurement.
- Exceptions unwind to a defined catch point; host resources held by aborted
  executions are released or bounded.
- Microtasks run to completion at the specified checkpoints; the host event
  loop does not re-enter script in the middle of an inconsistent DOM change.
- Bound DOM methods validate receiver type and argument count/types; they
  return JavaScript errors instead of panicking.
- No `unsafe` without documented review.

## 5. Standards references

- ECMAScript Language Specification (edition pinned by ADR; test262 used as
  conformance evidence only when actually run).
- WHATWG HTML event loop, timers, and scripting concepts.
- WHATWG Web IDL for conversion rules at the binding boundary.
- WHATWG DOM for the DOM APIs exposed through bindings.
- No claim of ECMAScript edition conformance until test results are recorded.

## 6. Error handling

- Syntax errors: typed parse error with span and message; script does not run.
- Runtime errors: JavaScript exceptions using the language's error object
  model, catchable in `try`/`catch`; uncaught errors reach the host with stack
  or location context.
- Host-binding errors (missing node, invalid argument, security denial) become
  JavaScript exceptions and are also diagnosable; they are not swallowed.
- Internal engine limit errors (recursion/call-stack limit, allocation limit)
  become catchable or host-visible errors per documented policy; no process
  crash from ordinary script.
- No silent conversion failures: failed numeric/string/object conversions
  follow ECMAScript rules or return a documented error.
- Host callbacks must not be invoked with invalid state; if the host rejects a
  call, the error propagates.

## 7. Security considerations

- JavaScript is untrusted code. The engine relies on safe Rust for memory
  safety, bounds checks on object/array operations, recursion limits, and
  bounded diagnostic/stack output.
- Bindings enforce origin and capability policy at the host boundary. A
  script cannot obtain raw DOM pointers, filesystem handles, or arbitrary
  network sockets from the engine.
- Prototype pollution and getter side effects inside the engine must not
  corrupt host invariants; hosts must not hold direct references to mutable
  engine objects across re-entrant script calls.
- String/array/object sizes and allocation can be hostile; the host supplies
  memory budgets or the engine exposes accounting for future per-process
  limits.
- No `eval`-from-HTML shortcut before engine support exists. Inline event
  handler attributes are not executed by the HTML parser in Phase 1.
- CSP, cross-origin isolation, and DOM access checks are host/browser
  responsibilities (Phase 9) but the binding boundary is designed to enforce
  them.
- No existing JS engine (V8, SpiderMonkey, JavaScriptCore, QuickJS, Boa,
  etc.) may be embedded. Custom code only per brief.

## 8. Dependencies

- `vanta-dom` only through a documented bindings layer; bindings may live in
  `vanta-js` or a dedicated crate chosen by ADR.
- `vanta-core` for source spans if useful.
- No engine crate and no third-party JS parser/runtime in the planned custom
  implementation.
- The host event loop/timer clock is injected by the browser layer.

## 9. Test strategy

- Lexer/parser unit tests for tokens, escapes, ASI, syntax errors, spans, and
  deep nesting limits.
- Interpreter unit tests for values, operators, coercion, scopes, closures,
  `this`, prototypes, property descriptors, exceptions, and built-ins as they
  are implemented.
- DOM binding tests against real `vanta-dom` documents for argument
  validation, error propagation, and re-entrancy.
- Event loop tests with a deterministic virtual clock: task/microtask ordering,
  promise reactions, timer ordering, uncaught exception reporting.
- Conformance: test262 subset runs once the harness exists; pass/skip/fail
  counts and the pinned edition are recorded. No blanket ES conformance claim.
- Benchmarks: parse time, execution time on representative scripts, memory per
  object/value, GC or allocation behavior, startup time for an empty realm.
- Fuzz parser and runtime inputs for panics and hangs.

## 10. Phase status and failure modes

Phase status: **not started**. Phase 6 begins after DOM Phase 2 and at least
the browser event-loop skeleton exist. The initial interpreter scope is set
by the Phase 6 plan; any unimplemented language feature is reported as a
syntax/runtime error, not approximated incorrectly.

| Failure | Detection | Handling |
| --- | --- | --- |
| Parser panic/hang on hostile source | Fuzz tests and limits | Bounded recursion/tokens; return syntax error |
| Uncaught script exception | Host error report | Report with origin/location; do not crash browser process |
| Runaway recursion | Call-stack counter | Throw RangeError-class error per ECMAScript policy |
| Binding misuse from script | Argument/receiver validation tests | Throw JavaScript TypeError-style error |
| Microtask starvation | Event-loop fairness tests/monitors | Follow HTML event-loop rules; surface long tasks in diagnostics |
| Memory growth from script objects | Accounting and benchmarks | Host budgets/GC strategy per ADR; no hidden growth claims |
| Engine freezes UI | Task scheduling and time measurements | Host schedules rendering and input tasks according to event loop rules |
