# ADR-0029: JavaScript parser and interpreter design

- Status: Accepted (Phase 6)
- Date: 2026-12-16

## Context

The Phase 6 brief requires a first-party engine for a documented ES subset:
tokenizer, parser to an AST, early errors, and an interpreter (AST or
bytecode). The engine must report real stack traces, enforce resource limits,
and remain simple enough to verify while remaining safe Rust with no
dependencies beyond `vanta-dom`/`vanta-css`.

Options considered:
1. Bytecode compiler + stack VM — better long-term performance and easy
   suspension for generators/async, but requires closure upvalue lowering, a
   much larger parser/compiler, and more machinery before the subset is
   correct.
2. Tree-walking interpreter over a spanned AST — direct mapping from grammar
   to behavior, easier early errors and source locations, slower per operation.

## Decision

Use option 2 for Phase 6:

- **Tokenizer** (`token.rs`): hand-written character scanner producing tokens
  with byte spans and `line_break_before` flags for ASI. Unsupported lexical
  forms (templates, regex literals, BigInt, lone surrogates) produce syntax
  errors instead of being tokenized.
- **Parser** (`parser.rs`): recursive-descent parser with precedence-climbing
  binary expressions into a spanned AST. It tracks lexical scopes for early
  errors (duplicate declarations, var/lexical collisions, duplicate
  parameters), loop/switch/function context, and labels. Default parser depth
  cap is 64 (`ParserOptions::max_depth`) to turn pathological nesting into a
  syntax error before native stack exhaustion. ASI is handled by the statement
  terminator rules. Unsupported constructs are rejected explicitly.
- **Environments** (`env.rs`): linked `Env` frames with `HashMap` bindings
  carrying value, mutability, and initialized (TDZ) flags. Function/global
  environments receive `var` and function hoisting; blocks are lexical.
  Closures retain `Rc<RefCell<Env>>`. `let` loop declarations get per-iteration
  environments.
- **Interpreter** (`eval.rs`, `runtime.rs`): evaluates AST nodes directly.
  References distinguish bindings, property references, and unresolved names
  so assignment/update/delete have ECMAScript-style semantics. Functions are
  represented as `ObjectKind::Function` containing cloned body AST, parameter
  list, captured environment, strict flag, source file, and definition span.
  Calls push a `CallFrame` (name, source, current span, `this`, strict), bind
  parameters/defaults, `arguments`, and the function name, then execute
  statements with a `Control` enum (`Normal`, `Return`, `Break`, `Continue`).
  Call depth is capped at 256 with a `RangeError`.
- **Errors** (`error.rs`, `runtime.rs`): `JsError` carries the thrown value,
  summary, and innermost-first `StackFrame`s built from live call frames.
  Error objects expose `name`, `message`, and `stack`. Parse failures become
  `SyntaxError` values; runtime errors are catchable by script. Top-level
  errors are returned to the host; callback errors are recorded in
  `Runtime::uncaught_errors` and never abort the process.
- **Completions** (`event_loop.rs`): promise reactions and `queueMicrotask`
  callbacks go into a FIFO microtask queue; `setTimeout` uses a virtual clock
  and due-time/id ordering. `run_script` drains microtasks; the host drives
  `advance_time` or `run_event_loop`. Starvation caps turn runaway loops into
  recorded `RangeError`s.

## Consequences

- Stack traces have real function names and line/column spans because every
  AST node is spanned and call frames keep the active span.
- Performance is acceptable for small scripts (see PERFORMANCE.md) but this is
  not a competitive JS engine: tree-walking, `RefCell`, string-keyed
  properties, and per-call body cloning are slow. A bytecode VM remains future
  work only if benchmarks justify it.
- Classes, generators, async/await, destructuring, spread, regex/template
  literals, and `for...in` are explicit gaps rather than partial features.
- Native recursion is bounded by the parser depth (64) and call depth (256);
  deep AST structures from external callers are not accepted because parsing
  enforces the depth cap.
- Test coverage is fixture-driven plus a Node differential check for selected
  expressions; no test262 harness or conformance percentage exists.
