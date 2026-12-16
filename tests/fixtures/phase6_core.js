"use strict";
var checks = 0;
function eq(actual, expected, label) {
  checks += 1;
  if (actual !== expected) {
    throw new Error("FAIL " + label + ": got " + actual + " (" + typeof actual + "), want " + expected);
  }
}

function ok(value, label) {
  eq(Boolean(value), true, label);
}

// Operators and numeric model (IEEE-754 doubles).
eq(1 + 2 * 3, 7, "precedence");
eq(2 ** 10, 1024, "pow");
eq(10 % 3, 1, "rem");
eq(5 & 3, 1, "bitand");
eq(5 | 2, 7, "bitor");
eq(5 ^ 1, 4, "bitxor");
eq(1 << 4, 16, "shl");
eq(-1 >>> 0, 4294967295, "ushr");
eq(0.1 + 0.2 === 0.3, false, "fp-rounding");
eq(1 / 0, Infinity, "inf");
eq(0 / 0 !== 0 / 0, true, "nan");
eq("a" + 1 + 2, "a12", "concat-left");
eq(1 + "2" * 3, 7, "coerce");
eq(null == undefined, true, "loose-null");
eq(null === undefined, false, "strict-null");
eq(NaN === NaN, false, "nan-strict");
eq(0 === -0, true, "zero");
eq(typeof undefined, "undefined", "typeof-undefined");
eq(typeof null, "object", "typeof-null");
eq(typeof 1, "number", "typeof-number");
eq(typeof "x", "string", "typeof-string");
eq(typeof true, "boolean", "typeof-boolean");
eq(typeof function () {}, "function", "typeof-function");
eq(void 0, undefined, "void");
eq((null ?? "fallback"), "fallback", "nullish");
eq((0 || 5), 5, "or");
eq((1 && 2), 2, "and");
eq(true ? "yes" : "no", "yes", "conditional");

// Variables, TDZ, block scope, hoisting.
let outer = 1;
{
  let outer = 2;
  eq(outer, 2, "block-let");
}
eq(outer, 1, "outer-let");
eq(hoisted(), 42, "hoisted-function");
function hoisted() {
  return 42;
}

// Functions, closures, this, prototypes, instanceof.
function makeCounter(start) {
  let count = start;
  return function (step) {
    count += step;
    return count;
  };
}
const counter = makeCounter(10);
eq(counter(1), 11, "closure-1");
eq(counter(4), 15, "closure-2");

const double = (x) => x * 2;
const add = (a, b) => {
  return a + b;
};
eq(double(4), 8, "arrow-expr");
eq(add(2, 3), 5, "arrow-block");

function Point(x, y) {
  this.x = x;
  this.y = y;
}
Point.prototype.sum = function () {
  return this.x + this.y;
};
const point = new Point(2, 3);
eq(point.sum(), 5, "proto-this");
eq(point instanceof Point, true, "instanceof");
eq(point instanceof Object, true, "instanceof-object");
eq(point.hasOwnProperty("x"), true, "has-own");
eq(Object.getPrototypeOf(point) === Point.prototype, true, "get-prototype");
eq(Point.prototype.sum.call({ x: 10, y: 20 }), 30, "call-this");
const boundSum = point.sum.bind({ x: 7, y: 8 });
eq(boundSum(), 15, "bind");

function argumentsSum() {
  let total = 0;
  for (let i = 0; i < arguments.length; i += 1) {
    total += arguments[i];
  }
  return total;
}
eq(argumentsSum(1, 2, 3, 4), 10, "arguments-length");

// Control flow.
let flow = [];
outer: for (let i = 0; i < 3; i += 1) {
  for (let j = 0; j < 3; j += 1) {
    if (j === 1) {
      continue outer;
    }
    flow.push(i + ":" + j);
  }
}
eq(flow.join(","), "0:0,1:0,2:0", "labeled-continue");

let until = 0;
do {
  until += 1;
} while (until < 3);
eq(until, 3, "do-while");

let chars = "";
for (const ch of "abc") {
  chars += ch;
}
eq(chars, "abc", "for-of-string");
let total = 0;
for (const value of [1, 2, 3]) {
  total += value;
}
eq(total, 6, "for-of-array");

let sw = "";
switch (2) {
  case 1:
    sw = "one";
    break;
  case 2:
    sw = "two";
  case 3:
    sw += "-three";
    break;
  default:
    sw = "other";
}
eq(sw, "two-three", "switch-fallthrough");

// try/catch/finally.
let order = [];
try {
  order.push("try");
  throw new Error("boom");
} catch (err) {
  order.push(err.message);
} finally {
  order.push("finally");
}
eq(order.join(","), "try,boom,finally", "try-order");

try {
  null.foo;
  ok(false, "null-access-should-throw");
} catch (err) {
  eq(err instanceof TypeError, true, "typeerror");
  eq(err.name, "TypeError", "typeerror-name");
}
try {
  missingVariableName;
  ok(false, "missing-identifier-should-throw");
} catch (err) {
  eq(err instanceof ReferenceError, true, "referenceerror");
}

// Arrays.
const arr = [3, 1, 2];
eq(arr.slice().sort().join(","), "1,2,3", "sort");
eq(arr.length, 3, "array-length");
eq(arr.map(function (value) { return value * 2; }).join(","), "6,2,4", "map");
eq(arr.filter(function (value) { return value === 2; }).join(","), "2", "filter");
eq(arr.reduce(function (acc, value) { return acc + value; }, 0), 6, "reduce");
eq(arr.indexOf(1), 1, "indexof");
eq(arr.includes(2), true, "includes");
const mutable = [1];
eq(mutable.push(2, 3), 3, "push");
eq(mutable.pop(), 3, "pop");
eq(mutable.join("-"), "1-2", "join");
eq([1].concat([2, 3], 4).length, 4, "concat");
eq(Array.isArray(arr), true, "isarray");
eq(Array.isArray({}), false, "isarray-false");
eq(new Array(3).length, 3, "array-constructor-length");
eq([4, 5, 6].reverse().join(","), "6,5,4", "reverse");
eq([1, 2, 3, 4].slice(1, -1).join(","), "2,3", "slice-negative");
eq([1, 2, 3].some(function (v) { return v === 2; }), true, "some");
eq([2, 4].every(function (v) { return v % 2 === 0; }), true, "every");

// Strings.
eq("  Hello ".trim().toUpperCase(), "HELLO", "trim-upper");
eq("banana".slice(1, 4), "ana", "slice");
eq("banana".indexOf("na"), 2, "indexof");
eq("banana".lastIndexOf("na"), 4, "lastindexof");
eq("a,b,c".split(",").join("|"), "a|b|c", "split");
eq("hello".replace("l", "L"), "heLlo", "replace");
eq("a-b-a".replaceAll("a", "x"), "x-b-x", "replaceAll");
eq("5".padStart(3, "0"), "005", "padstart");
eq("x".repeat(3), "xxx", "repeat");
eq("abc".charAt(1), "b", "charat");
eq("abc".charCodeAt(1), 98, "charcode");
eq("abc".includes("bc"), true, "includes-string");
eq("Hello".startsWith("He"), true, "startswith");
eq("Hello".endsWith("lo"), true, "endswith");
eq("héllo".length, 5, "string-length-scalars");
eq(String(123), "123", "string-ctor");
eq("42".toString(), "42", "string-proto-tostring");

// Objects and JSON.
const obj = { a: 1, b: 2 };
eq(Object.keys(obj).join(","), "a,b", "object-keys");
eq(Object.values(obj).join(","), "1,2", "object-values");
eq(JSON.stringify(obj), '{"a":1,"b":2}', "json-stringify");
const parsed = JSON.parse('{"x":[1,true,null,"s"]}');
eq(parsed.x.length, 4, "json-parse-length");
eq(parsed.x[3], "s", "json-parse-value");
eq(JSON.stringify(parsed), '{"x":[1,true,null,"s"]}', "json-roundtrip");
const assigned = Object.assign({ a: 1 }, { b: 2 }, { c: 3 });
eq(JSON.stringify(assigned), '{"a":1,"b":2,"c":3}', "object-assign");
const protoObj = Object.create(null);
protoObj.k = 9;
eq(protoObj.k, 9, "object-create-null");
eq(Object.hasOwn(obj, "a"), true, "object-hasown");
eq(Object.is(NaN, NaN), true, "object-is-nan");
eq(Object.is(0, -0), false, "object-is-zero");
const frozen = {};
Object.defineProperty(frozen, "value", { value: 5, enumerable: true });
eq(frozen.value, 5, "define-property");
eq(Object.keys(frozen).join(","), "value", "define-property-enumerable");
eq(obj.toString(), "[object Object]", "object-tostring");
eq([1, 2].toString(), "1,2", "array-tostring");

// Math, Number, parse functions.
eq(Math.abs(-3), 3, "math-abs");
eq(Math.floor(2.9), 2, "math-floor");
eq(Math.ceil(2.1), 3, "math-ceil");
eq(Math.max(1, 5, 3), 5, "math-max");
eq(Math.min(1, 5, 3), 1, "math-min");
eq(Math.round(2.5), 3, "math-round");
eq(Math.pow(2, 8), 256, "math-pow");
eq(Math.sqrt(81), 9, "math-sqrt");
ok(Math.PI > 3.14 && Math.PI < 3.15, "math-pi");
eq(parseInt("0xff", 16), 255, "parseint-hex");
eq(parseInt("  -12px", 10), -12, "parseint-prefix");
eq(parseFloat("3.5x"), 3.5, "parsefloat-prefix");
eq(isNaN("x"), true, "isnan");
eq(isFinite("12"), true, "isfinite");
eq(Number("42"), 42, "number-coerce");
eq(Number.isInteger(3.0), true, "number-isinteger");
eq(Number.isNaN(NaN), true, "number-isnan");
eq((1.234).toFixed(2), "1.23", "tofixed");
eq((255).toString(16), "ff", "tostring-radix");
eq(Boolean(""), false, "boolean-empty");
eq(Boolean("x"), true, "boolean-text");

console.log("core-ok", checks);
