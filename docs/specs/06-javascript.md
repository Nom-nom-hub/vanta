# Subsystem specification: JavaScript (`vanta-js`)

Status: **implemented for the documented Phase 6 subset** (2026-12-16). This
document states exactly what the engine accepts and does; everything else is a
known gap listed in [KNOWN_GAPS.md](../KNOWN_GAPS.md). There is no claim of
ECMAScript conformance: the engine is a hand-written subset with no test262
run.

## 1. Purpose and ownership

`vanta-js` is VANTA's first-party JavaScript engine: tokenizer, recursive
descent parser with early errors, AST, tree-walking interpreter, values and
objects, built-ins, DOM bindings over the Phase 2 DOM, and a deterministic
host-driven event loop. It uses only the Rust standard library, `vanta-dom`,
and `vanta-css` (selector parsing/matching). It contains no `unsafe` code
(`#![forbid(unsafe_code)]`) and embeds no existing JavaScript engine. Node.js
is used only by one test to compute expected output; it is never a dependency
and the test prints a skip if `node` is absent.

It does not parse HTML/CSS, lay out or render pages, or perform network I/O.
The browser shell is not wired to it in Phase 6; callers invoke
`Runtime::run_script(&mut Document, source, origin)` directly.

## 2. Source layout

| File | Responsibility |
| --- | --- |
| `src/source.rs` | `SourceFile`, byte spans, line/column lookup, `ParseError` (`Syntax` vs `Early`). |
| `src/token.rs` | Hand-written tokenizer, including `/` division vs regex-literal disambiguation. |
| `src/regex.rs` | First-party regex parser and matcher for regex literals and `RegExp`. |
| `src/ast.rs` | AST node and operator definitions with spans. |
| `src/parser.rs` | Recursive-descent parser, ASI, strict directive, early errors, depth limit. |
| `src/value.rs` | `Value`, `Object`, property descriptors, function/promise/host kinds, number formatting. |
| `src/env.rs` | Lexical environment chain and bindings (mutability, TDZ). |
| `src/runtime.rs` | Runtime state, call frames, property access, calls/construct, env lookup, error objects. |
| `src/eval.rs` | Interpreter: statements, expressions, references, conversions, operators. |
| `src/event_loop.rs` | Microtask queue, promise reactions, timers, virtual-clock loop. |
| `src/builtins.rs` | Built-in constructors, prototypes, global functions, console, timers. |
| `src/json.rs` | `JSON.parse` and `JSON.stringify`. |
| `src/dom.rs` | DOM/Event/Style/ClassList wrappers, selector queries, event dispatch. |

Design decisions are recorded in
[ADR-0028](../ADR/ADR-0028-javascript-value-model.md),
[ADR-0029](../ADR/ADR-0029-javascript-interpreter.md), and
[ADR-0030](../ADR/ADR-0030-javascript-dom-bindings-and-event-loop.md).

## 3. Language subset

### 3.1 Lexical grammar

- Whitespace: space, tab, vertical tab, form feed, non-breaking space, BOM,
  Unicode space separators, line terminators CR, LF, CRLF, LS, PS.
- Comments: `//` line and `/* ... */` block (unterminated block comment is a
  syntax error). HTML-style comments are not supported.
- Identifiers: `$`, `_`, Unicode alphabetic start, followed by alphanumeric /
  `_` / `$`. Keywords are the reserved words of the subset plus unsupported
  words (`class`, `extends`, `super`, `import`, `export`, `with`, `yield`,
  `async`, `await`) that produce explicit errors where they are unsupported.
- Numbers: decimal integers and fractions, exponent, `0x`/`0X` hex,
  `0b`/`0B` binary, `0o`/`0O` octal, and numeric separators (`_`) between
  digits. All numbers are IEEE-754 binary64. `BigInt` is not supported.
- Strings: single- and double-quoted, escapes `\b \f \n \r \t \v \0 \\ \' \"`,
  hex `\xHH`, `\uHHHH`, `\u{...}`, surrogate pairs combined into one scalar
  value. Lone surrogates are rejected. Line continuations are not supported.
- Punctuators: arithmetic, assignment (including compound), comparison
  (`== != === !== < <= > >=`), logical (`&& || ??`), bitwise (`& | ^ ~ << >> >>>`),
  unary/postfix `++ --`, `**`, `=>`, `.`, `?.` rejected explicitly, comma,
  `? :`, `() [] {} ;`, `...` rejected explicitly.
- **Regular-expression literals:** `/pattern/flags` is lexed and parsed with
  `/` division disambiguation (including control-condition parentheses).
  Flags `g i m s u y` are supported. Patterns support literals, `.`, anchors
  (`^ $`), `\d \w \s` and negated forms, character classes/ranges, capturing
  and non-capturing groups, alternation, and greedy/lazy quantifiers.
  Lookaround, named groups, backreferences, and invalid ranges are rejected
  with `SyntaxError`.
- **Not lexed / parsed:** template literals, BigInt literals, private names,
  decorators, shebang.

### 3.2 Statements and declarations

Supported: empty statement, expression statement, block, `var`, `let`,
`const`, function declarations (including nested block functions), `if`/`else`,
`while`, `do...while`, `for(init;test;update)`, `for (x of expr)` (arrays and
strings only), `break`/`continue` (unlabeled and labeled), `return`, `throw`,
`try`/`catch`/`finally` (optional catch binding), `switch` (fallthrough,
`default`), labeled statements, `debugger` (no-op), automatic semicolon
insertion at line breaks, before `}`, and at EOF.

`var` and function declarations hoist to the function/global scope. `let` and
`const` are block-scoped with a temporal dead zone (access before
initialization throws `ReferenceError`); `const` requires an initializer and
assignment to it is a runtime `TypeError` (sloppy assignment is ignored,
strict throws). `for (let ...)` creates a fresh per-iteration binding.
Closures capture environments by reference. `arguments` is a real array-like
value (actually an array object) in non-arrow functions.

### 3.3 Expressions and operators

Supported: literals, identifiers, `this`, array literals (with holes), object
literals (identifier/string keys and values; no shorthand, computed keys,
methods, or getters/setters in literals), function expressions, arrow
functions (`x => expr`, `(a, b) => { ... }`; simple identifier parameter lists
only), grouping, member access (dot and bracket), calls, `new`, prefix/postfix
`++ --`, unary `+ - ! ~ typeof void delete`, binary arithmetic and `**`,
comparisons, equality, bitwise/shift, logical `&& || ??` with short-circuit,
conditional `?:`, assignment and compound assignments (`+= -= *= /= %= **=
<<= >>= >>>= &= |= ^=`), comma/sequence, `in`, `instanceof`, `typeof`,
`delete`.

`typeof` on an undeclared identifier yields `"undefined"`. `in` checks the
prototype chain. `instanceof` walks the right-hand function's `.prototype`
chain. `delete` removes configurable own properties; deleting an identifier or
a non-configurable property in strict mode throws `TypeError`.

### 3.4 Functions, `this`, and objects

- Calls: plain function calls, method calls (receiver is `this`), `.call`,
  `.apply`, `.bind` (bound `this` and prefix arguments; bound functions are not
  constructors). `new` is supported for user functions and native
  constructors. User functions receive a `.prototype` object with a
  `constructor` property; arrows have no `.prototype` and capture lexical
  `this`.
- Sloppy-mode `this` is `undefined`/`null` -> global object; strict mode keeps
  the provided value. `arguments` exists for non-arrow functions; arrow
  functions inherit `arguments` from the enclosing function. Default
  parameter values are supported on normal functions (evaluated when the
  argument is `undefined`). Rest parameters, destructuring parameters, spread
  arguments, classes, generators, `async`/`await`, and `super` are not
  supported and produce explicit syntax errors.
- Values: `Undefined`, `Null`, `Bool`, `Number` (binary64), `String`
  (immutable UTF-8), `Object`. `typeof null` is `"object"`; `typeof` of a
  callable is `"function"`; `object_proto` tag via `Object.prototype.toString`.
- Objects: insertion-ordered own properties, prototype chain with cycle guard,
  data and accessor descriptors, writable/enumerable/configurable flags.
  Property read invokes getters with the receiver; assignment invokes setters
  on the receiver or its prototype chain; strict assignment to a read-only
  property or getter-only accessor throws `TypeError`.
- Arrays are objects with a magic `length`: writing an index updates length,
  writing `length` truncates numeric properties (or throws `RangeError` for
  non-uint32 values), indices are canonical uint32 strings. Holes are allowed
  and read as `undefined`.
- **Numeric model:** all numbers are IEEE-754 binary64, including array
  lengths and bitwise results (ToInt32/ToUint32 modulo 2^32). `NaN`, `Infinity`,
  `-0`, and integer precision limits follow IEEE-754; `number_to_string`
  produces ECMAScript-style decimal/exponent forms. No `BigInt`, `Symbol`, or
  typed arrays.
- **Strings:** Rust UTF-8 `Rc<str>`; `.length`, indexing, `charAt`, slicing,
  and searching count Unicode scalar values, **not** UTF-16 code units. Lone
  surrogates cannot exist as values. This differs from ECMAScript for astral
  characters.
- **Primitive wrapper objects:** `new String/Number/Boolean(x)` constructs an
  ordinary object with the corresponding prototype but no internal primitive
  slot; their prototype methods throw `TypeError` on that object. Calling the
  same constructors without `new` returns the primitive.
- Object identity is `Rc` pointer identity. `Object.prototype.toString` uses
  the class label (`Object`, `Array`, `Function`, `Error`, `Document`, host
  wrappers return their class). Object-level operations implemented:
  `keys`, `values`, `entries`, `assign`, `create`, `getPrototypeOf`,
  `setPrototypeOf`, `hasOwn`, `is`, `defineProperty` (data or accessor,
  enumerable/configurable/writable flags; redefinition does not enforce full
  ECMAScript attribute invariants), `toString`, `valueOf`, `hasOwnProperty`.
  No `freeze`/`seal`/`preventExtensions`, proxies, or property enumeration
  ordering beyond insertion order.

### 3.5 Exceptions and stack traces

Thrown values can be any value. `try`/`catch`/`finally` unwinds correctly with
`return`/`break`/`continue` through `finally`. Errors carry `name`, `message`,
and an own `stack` string. `JsError` has the thrown value, a readable
summary, and `frames: Vec<StackFrame>` (function name, source origin, 1-based
line and column), innermost first. Function frames track the current
expression/statement span. Native errors are `Error`, `TypeError`,
`ReferenceError`, `RangeError`, `SyntaxError`, `URIError`, `EvalError`. A
thrown listener/timer/promise reaction is recorded in
`Runtime::uncaught_errors` and does not crash the process; an uncaught top-level
throw is returned from `run_script` as `Err(JsError)`. Unhandled promise
rejections are **not** reported automatically.

### 3.6 Early errors and limits

The parser reports `ParseErrorKind::Syntax` for lexical/grammar errors and
`ParseErrorKind::Early` for static-semantics errors. Implemented early errors:
missing `const` initializer; duplicate lexical declarations in the same scope;
`var`/lexical name collision in the same function scope; duplicate parameter
names in strict mode or with defaults/arrows; `return` outside a function;
`break`/`continue` outside a loop/switch; unknown labels; `continue` to a
non-loop label; invalid assignment/update targets; `delete` of an identifier
in strict mode; duplicate `default` clause in `switch`; assignment/binding to
`eval`/`arguments` where forbidden in strict mode; duplicate labels;
`with`, classes, generators, async/await, destructuring, spread, rest,
optional chaining, `for...in`, template literals and imports/exports
are rejected with explicit messages. Invalid regex patterns and unsupported
regex features are rejected with `SyntaxError`.

Limits: parser nesting depth defaults to **64** (`ParserOptions::max_depth`;
guards assignment/unary/grouping/statement/function nesting); call depth cap
is **256** (`RangeError: Maximum call stack size exceeded`); JSON parse/stringify
nesting depth cap is **256**; `String.prototype.repeat`/`padStart`/`padEnd`
refuse results over 1,000,000 bytes; array iteration helpers cap at 10,000,000
elements; microtask checkpoint cap is **10,000** jobs; `run_event_loop` cap is
**10,000** timer tasks (returns a `RangeError` and records it); prototype
walk guard is 10,000 links.

## 4. Built-ins (exact list)

- **`Object`**: constructor, prototype (`toString`, `valueOf`,
  `hasOwnProperty`), statics listed in 3.4.
- **`Array`**: constructor (length or elements), `Array.isArray`, prototype:
  `push`, `pop`, `shift`, `indexOf`, `includes`, `join`, `toString`, `slice`,
  `concat`, `reverse`, `forEach`, `map`, `filter`, `reduce`, `some`, `every`,
  `find`, `sort` (stable insertion sort; optional comparator). Not
  implemented: `unshift`, `splice`, `flat`, `flatMap`, `fill`, `copyWithin`,
  `findIndex`, `reduceRight`, `entries`/`keys`/`values` iterators, `at`,
  `every` short-circuit is implemented, `toLocaleString`.
- **`String`** (called with or without `new`): constructor,
  `String.fromCharCode`, `String.fromCodePoint`; prototype: `toString`,
  `valueOf`, `charAt`, `charCodeAt`, `codePointAt`, `at`, `indexOf`,
  `lastIndexOf`, `includes`, `startsWith`, `endsWith`, `slice`, `substring`,
  `toUpperCase`, `toLowerCase`, `trim`, `trimStart`, `trimEnd`, `concat`,
  `repeat`, `split`, `replace`, `replaceAll`, `padStart`, `padEnd`, `match`.
  `match` accepts a regex or string pattern and returns a match array (with
  `index`/`input`) or `null`. `replace`/`replaceAll` accept a string pattern
  (not a regex) and a string or function replacement (`$$`, `$&` supported).
  `split` accepts a string or `undefined` separator. No `search`,
  `localeCompare`, `normalize`, `substr`, or UTF-16 methods; string iterator
  protocol is not implemented.
- **`RegExp`**: constructor (`new RegExp(pattern, flags)`), prototype `test`,
  `exec`, `toString`; regex literals evaluate to `RegExp` values. No
  `lastIndex` mutation semantics, `replace`/`split`/`search` regex-aware
  overloads, or `Symbol.match`/`Symbol.replace`.
- **`Number`**: constructor, constants (`MAX_VALUE`, `MIN_VALUE`, `NaN`,
  `POSITIVE_INFINITY`, `NEGATIVE_INFINITY`, `MAX_SAFE_INTEGER`,
  `MIN_SAFE_INTEGER`, `EPSILON`), statics `isNaN`, `isFinite`, `isInteger`,
  `isSafeInteger`, `parseInt`, `parseFloat`; prototype `toString(radix 2..36)`,
  `toFixed(0..100)`, `valueOf`.
- **`Boolean`**: constructor, prototype `toString`, `valueOf`.
- **`Math`**: constants `E`, `LN2`, `LN10`, `LOG2E`, `LOG10E`, `PI`,
  `SQRT1_2`, `SQRT2`; functions `abs`, `ceil`, `floor`, `round`, `trunc`,
  `sign`, `sqrt`, `cbrt`, `exp`, `log`, `log2`, `log10`, `sin`, `cos`, `tan`,
  `asin`, `acos`, `atan`, `atan2`, `pow`, `max`, `min`, `hypot`, `random`
  (deterministic xorshift seed per runtime). No `clz32`, `imul`, `fround`,
  `expm1`, `log1p`, `sinh`/`cosh`/`tanh`, etc.
- **`JSON`**: `parse(text)` with strict JSON grammar and escape decoding,
  `stringify(value, replacerIgnored, space)` with cycle and depth errors,
  `toJSON` support, pretty-printing for numeric/string space. Replacer
  functions/arrays are ignored. Non-finite numbers serialize as `null`; object
  functions/undefined are omitted; array functions/undefined become `null`.
- **Error constructors**: `Error`, `TypeError`, `ReferenceError`,
  `RangeError`, `SyntaxError`, `URIError`, `EvalError`, with `.prototype`,
  `.name`, `.message`, `.stack`, and `Error.prototype.toString`.
- **`Promise`**: constructor with executor, `Promise.resolve`,
  `Promise.reject`, prototype `then`, `catch`, `finally`. Reactions always run
  as microtasks; a missing handler forwards the value/rejection; a throwing
  handler rejects the result promise. No thenable adoption (`resolve` stores a
  promise value as-is), no combinators (`all`, `race`, `allSettled`, `any`),
  no async/await, no unhandled-rejection reporting.
- **Global functions/properties:** `parseInt`, `parseFloat`, `isNaN`,
  `isFinite`, `queueMicrotask`, `setTimeout`, `clearTimeout`, `console`
  (`log`, `info`, `warn`, `error`, `debug` capture into `Runtime`), `NaN`,
  `Infinity`, `undefined`, `window`, `self`, `globalThis`, `document`
  (lazy getter for the document passed to the runtime call), `Event`.
- **Omitted built-ins:** `Map`, `Set`, `WeakMap`, `WeakSet`, `Symbol`, `Date`,
  `Function` constructor, `eval`, `Proxy`, `Reflect`, `Intl`,
  `Atomics`, `TypedArray`/`ArrayBuffer`/`DataView`, `BigInt`, `WeakRef`,
  `FinalizationRegistry`, `Iterator` helpers, `encodeURI`/`decodeURI`/
  `encodeURIComponent`/`decodeURIComponent`/`escape`/`unescape`, `setInterval`/
  `setTimeout` string callbacks, `performance`, `location`, `navigator`,
  `history`, `localStorage`. `Object`/`Array`/`Number` completeness is limited
  to the lists above.

## 5. DOM bindings

All DOM writes call public Phase 2 `Document` APIs (`create_element`,
`create_text`, `append_child`, `remove_child`, `set_attribute`,
`remove_attribute`, `set_text_content`, `ClassList`, attribute accessors), so
subsequent `compute_styles` and `layout_document` calls see the mutation.

- **`document` wrapper** (identity cached per document id): `getElementById`,
  `querySelector`, `querySelectorAll`, `createElement` (HTML namespace,
  lowercased tag name), `createTextNode`, `addEventListener`,
  `removeEventListener`, `dispatchEvent`; accessors `documentElement`, `body`,
  `title` (get/set), `URL`. `document.body` finds the first HTML `body`
  descendant of `documentElement`. `querySelectorAll` returns a plain Array
  snapshot, not a live `NodeList`.
- **Node/Element wrappers** (identity cached per `NodeId`): accessors
  `nodeType`, `nodeName`, `tagName`, `textContent` (get/set; Document returns
  null), `id`, `className`, `parentNode`, `parentElement`, `firstChild`,
  `lastChild`, `nextSibling`, `previousSibling`, `children`, `childNodes`,
  `style`, `classList`; methods `getAttribute`, `hasAttribute`,
  `setAttribute`, `removeAttribute`, `appendChild`, `removeChild`, `append`
  (nodes or strings), `getElementsByClassName`, `getElementsByTagName`,
  `querySelector`, `querySelectorAll`, `addEventListener`,
  `removeEventListener`, `dispatchEvent`. `querySelector`/`querySelectorAll`
  search descendants only (not the scope element itself) using the Phase 3
  CSS selector subset via `vanta_css::parse_selector_list` and
  `matches_selector_list`; invalid selectors throw `SyntaxError`.
- **`style`** (`CSSStyleDeclaration` wrapper) exposes 16 camelCase properties
  mapping to inline style declarations: `color`, `backgroundColor`, `width`,
  `height`, `display`, `fontSize`, `fontWeight`, `fontFamily`, `margin`,
  `padding`, `border`, `textAlign`, `position`, `top`, `left`, `opacity`; plus
  `getPropertyValue`, `setProperty`, `removeProperty`. Reads/writes parse and
  rewrite the element's `style` attribute; setting an empty string removes the
  declaration; an empty declaration list removes the attribute. Values are not
  CSS-validated by the binding; the Phase 3 style engine parses them on the
  next `compute_styles`. No `cssText`, units coercion, `!important`, or
  `--custom-property` support.
- **`classList`** (`DOMTokenList` wrapper): methods `add`, `remove`, `toggle`,
  `contains`, `replace`, `item`; accessors `length`, `value` (get/set). Uses
  Phase 2 `Document::class_list` validation rules; invalid tokens throw a
  DOM `TypeError`.
- **Events**: `new Event(type, { bubbles, cancelable })` and host-created
  events; accessors `type`, `bubbles`, `cancelable`, `defaultPrevented`,
  `eventPhase`, `target`, `currentTarget`; methods `preventDefault`,
  `stopPropagation`, `stopImmediatePropagation`, `dispatchEvent`. Dispatch
  runs capture (root to parent), target, and bubble (parent to root) phases;
  listeners honor `capture`, `once`, `passive` (passive listeners cannot cancel),
  duplicate suppression, and removal during dispatch. Listener exceptions are
  reported to `uncaught_errors` and dispatch continues. `event.target` /
  `currentTarget` return cached node wrappers (except document dispatch where
  `currentTarget` is the root node wrapper in listeners). `this` in a listener
  is the node wrapper (or document wrapper for the document root).
- **Listener storage:** JavaScript listeners live in `Runtime.listeners`,
  keyed by `(NodeId, event type)`, not in the Phase 2 DOM's listener map. This
  avoids `Document` borrow conflicts when a callback mutates the DOM. Host
  dispatch enters through `Runtime::dispatch_event(doc, target, type, bubbles,
  cancelable)`. Phase 2 Rust listeners and JS listeners do not see each other's
  dispatch. No event classes beyond `Event` (no `MouseEvent`, `KeyboardEvent`,
  input events), no inline handler attributes, no default actions, no shadow
  DOM retargeting, and `window` is not an event target.
- Wrappers are not exposed as constructors except `Event`; `instanceof` checks
  against `Node`/`Element`/`Document` constructors do not exist. There is no
  `innerHTML`, `outerHTML`, `nextElementSibling`, `insertAdjacentHTML`,
  `style.cssText`, `dataset`, live `children` collection, `closest`, `matches`,
  or `contains`. There is no `fetch`, `XMLHttpRequest`, `URL`,
  `URLSearchParams`, `location`, `encodeURIComponent`, or `scrollIntoView`.
  `hn.js` top-level code runs, but its click handlers that use these APIs do
  not work yet.

## 6. Event loop and scheduling

The loop is deterministic and host-driven with a virtual clock (`now_ms`
starts at 0):

- **Microtasks:** FIFO queue. Promise reactions enqueue one job per attached
  reaction; a settled promise's reaction job runs at the next checkpoint.
  `queueMicrotask(callback)` appends a callback job. Microtasks scheduled while
  draining run in the same checkpoint. The checkpoint stops after 10,000 jobs
  and records a `RangeError`.
- **Timers:** `setTimeout(callback, delay, ...args)` schedules at
  `now_ms + max(0, delay)`; ids increase from 1; timers are ordered by due time
  then id. `clearTimeout(id)` cancels. There is no HTML nesting clamp, no
  setInterval, no string callback, and no Promise/interval job sources beyond
  the above.
- **`run_script`** parses, runs top-level code, then drains microtasks before
  returning. A thrown top-level exception returns `Err(JsError)` (after
  draining).
- **`Runtime::advance_time(doc, delta_ms)`** drains microtasks, runs every timer
  due at or before the new time in due/id order, draining microtasks after
  each macrotask, then advances the clock. **`Runtime::run_event_loop(doc)`**
  drains microtasks, repeatedly runs the next timer (advancing the clock to its
  due time) and drains microtasks, stopping when no timers remain; more than
  10,000 timer tasks returns a `RangeError` and records it. Thrown callback
  errors are recorded in `uncaught_errors` and do not stop the loop.
- Guaranteed ordering (tested): synchronous script code -> microtasks queued by
  the script in FIFO order (including promise chains and `queueMicrotask`) ->
  zero-delay timers in id order, each followed by its microtasks -> later
  timers. `run_event_loop` is the normal wait-until-idle driver; the host may
  drive ticks with `advance_time` between render opportunities.

**No network exists in Phase 6** (no `fetch`/`XMLHttpRequest`/WebSocket).

## 7. Public API

`vanta::js` (also `vanta_js`) exports `Runtime`, `Value`, `JsError`,
`StackFrame`, `SourceFile`, `Span`, `ParseError`, `ParseErrorKind`,
`ParserOptions`, `parse_script`, `parse_script_with`, `tokenize`, token/AST
types, `ConsoleEntry`, `ConsoleLevel`, `ErrorKind`, `Property`,
`PropertyKind`, `ObjRef`, and the `dom` module's `EventData`.

Key methods: `Runtime::new()`, `Runtime::run_script(&mut Document, &str, origin)
-> Result<Value, JsError>`, `run_microtasks`, `advance_time`, `run_event_loop`,
`dispatch_event`, `console_entries`, `console_output`, `uncaught_errors`,
`clear_console`, `clear_uncaught_errors`, `now_ms`, `pending_timer_count`,
`frames_now`, `object_proto`.

## 8. Errors, limits, and security

- No panics on malformed script input; parse errors return `ParseError` with
  line/column. Runtime errors are catchable `JsError` values with frames.
- All Rust values crossing the DOM boundary are validated wrappers; invalid
  receivers throw `TypeError`; stale/foreign handles are rejected by Phase 2
  DOM errors mapped to `TypeError`.
- Resource limits listed in 3.6 bound parser recursion, call depth, JSON depth,
  microtask/timer loops, string growth, and prototype traversal. No heap-size
  quota exists.
- Known memory trade-off: reference counting (`Rc`) cannot collect cycles
  (object/closure/prototype cycles leak until the `Runtime` is dropped).
  No garbage collector exists; the long-lived browser shell must create/drop
  runtimes deliberately. See ADR-0028.

## 9. Verification and benchmarks

- `tests/js_phase6.rs`: 12 integration tests using fixture scripts
  (`tests/fixtures/phase6_core.js`, `phase6_dom.html`, `phase6_dom.js`,
  `phase6_events.js`, `phase6_errors.js`) covering core semantics, parser AST,
  negative syntax and early errors, parse failure behavior, DOM mutation plus
  re-style/re-layout visibility, event phases/removal/once/passive/bubbling,
  microtask-vs-timeout ordering, `advance_time`, stack traces and uncaught
  errors, exception unwinding, and loop caps.
- `tests/js_node_diff.rs`: runs `tests/fixtures/phase6_differential.js` under
  Node and the engine and compares stdout byte-for-byte; skips with a printed
  message when `node` is absent.
- Benchmarks (`benches/phase6.rs`, medians, AMD Ryzen 7 3800X, 2 logical CPUs,
  release, rustc 1.100.1): parse **53.5 µs/parse (16.3 MB/s, 873 B script)**,
  run small script **213.8 µs**, event-loop tick **0.8 µs** (1 timer macrotask
  + 1 promise microtask; script setup excluded). Full method in
  [PERFORMANCE.md](../PERFORMANCE.md).
- Known omissions and limits are recorded in [KNOWN_GAPS.md](../KNOWN_GAPS.md).
  No test262 or real-web compatibility claim is made.
