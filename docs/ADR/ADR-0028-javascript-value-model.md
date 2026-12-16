# ADR-0028: JavaScript value and object model

- Status: Accepted (Phase 6)
- Date: 2026-12-16

## Context

`vanta-js` needs a first-party value representation for the documented ES
subset, with property attributes, prototypes, functions/closures, host DOM
wrappers, promises, and catchable exceptions. The rules forbid embedding an
existing engine and forbid `unsafe` code without review. `vanta-renderer`
already carries the workspace's only third-party dependencies; `vanta-js`
must stay dependency-free apart from `vanta-dom` and `vanta-css`.

Options considered:
1. NaN-boxed 64-bit values with GC — fast but needs `unsafe` or a large
   allocator/GC design before the subset is correct.
2. Arena/handle-based heap with mark-sweep GC — safe and cycle-safe, but a
   large amount of new machinery and rooting rules across the interpreter.
3. Rust enum values plus reference-counted objects (`Rc<RefCell<Object>>`) —
   safe, simple, deterministic destruction for acyclic graphs; cycles leak
   until the runtime is dropped.

## Decision

Use option 3:

- `Value` is a cloneable Rust enum: `Undefined`, `Null`, `Bool(bool)`,
  `Number(f64)`, `String(Rc<str>)`, `Object(ObjRef)` where
  `ObjRef = Rc<RefCell<Object>>`.
- **Numbers** are IEEE-754 binary64 only. Bitwise operations convert with
  ECMAScript `ToInt32`/`ToUint32` modulo 2^32. `number_to_string` formats
  decimal/exponent ranges in ECMAScript style. No BigInt or Symbol.
- **Strings** are immutable UTF-8 `Rc<str>`. String length, indexing, slicing,
  and searching count Unicode scalar values, not UTF-16 code units; lone
  surrogates are rejected by the tokenizer and JSON parser. This is a
  documented conformance gap for astral-plane text.
- **Objects** are `Object { class, prototype: Option<ObjRef>, properties:
  Vec<(String, Property)>, kind: ObjectKind }`. Properties are stored in
  insertion order as data (`value`, `writable`) or accessor (`get`, `set`)
  descriptors plus enumerable/configurable flags. Prototype lookup walks the
  chain with a 10,000-link guard.
- `ObjectKind` distinguishes ordinary objects, arrays (magic `length`),
  native functions, interpreted functions (parameters, body, captured
  environment, strict flag, source/span, lexical `this` for arrows), bound
  functions, promises, and host DOM wrappers. Host wrappers store only
  validated `NodeId`/document id handles or event state; they never expose raw
  DOM references or bypass public Phase 2 APIs.
- Prototypes are shared intrinsic objects cached in `Runtime` (Object,
  Function, Array, String, Number, Boolean, Promise, Error hierarchy, Event,
  Node, Document), created once per runtime.

## Consequences

- No `unsafe` is needed for the value model; `#![forbid(unsafe_code)]` holds.
- Reference cycles (for example a function stored on its own object, closures
  capturing themselves, prototype cycles prevented only for direct
  `setPrototypeOf` self-reference) are not collected while the runtime lives.
  A short script or a runtime dropped at the end of a page lifetime reclaims
  acyclic values immediately; a long-lived runtime with cyclic objects leaks.
  There is no GC or heap quota.
- `RefCell` borrow panics are possible only if internal code holds a borrow
  across a JS call; the implementation copies property/function data before
  invoking callbacks to avoid that. Tests cover callbacks that mutate objects
  and DOM.
- Primitive wrapper objects (`new Number/String/Boolean`) lack an internal
  slot, so their prototype methods reject them; noted in KNOWN_GAPS.
- Host wrapper identity is cached per runtime/document to make
  `document`, node, style, and classList wrappers stable across property reads.
- Adding a GC later can keep the public `Value`/`Object` shape and replace
  allocation with traced handles; ADR-0030 and the limits in the spec bound
  current behavior.
