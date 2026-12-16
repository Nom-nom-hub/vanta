//! Phase 17 JavaScript runtime gap tests: WeakMap/WeakSet, Function
//! constructor, Proxy/Reflect basics, typed arrays/ArrayBuffer/DataView, and
//! BigInt basics.

use vanta_dom::Document;
use vanta_js::{Runtime, SourceFile, parse_script};

fn run(script: &str) -> Vec<String> {
    let mut doc = Document::new();
    doc.set_url("https://example.com/article");
    let mut rt = Runtime::new();
    rt.set_step_limit(2_000_000);
    rt.run_script(&mut doc, script, "phase17.js")
        .unwrap_or_else(|error| panic!("script failed: {}", error.stack_string()));
    let _ = rt.run_event_loop(&mut doc);
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_support_weak_map_and_weak_set_semantics() {
    let lines = run(r#"
        const wm = new WeakMap();
        const k1 = {};
        const k2 = function () {};
        wm.set(k1, "one").set(k2, 2);
        console.log(wm.get(k1), wm.get(k2), wm.has(k1), wm.has({}));
        console.log(wm.delete(k1), wm.has(k1), wm.get(k1));
        console.log(wm.entries, wm.keys, wm.size, typeof wm[Symbol.iterator]);
        try { wm.set(1, "bad"); } catch (e) { console.log("wm-primitive", e.name); }
        const ws = new WeakSet([k2]);
        console.log(ws.has(k2), ws.has(k1), ws.add(k1) === ws, ws.delete(k2), ws.has(k2));
        console.log(ws.values, typeof ws[Symbol.iterator]);
        try { ws.add("bad"); } catch (e) { console.log("ws-primitive", e.name); }
    "#);
    assert_eq!(
        lines,
        vec![
            "one 2 true false",
            "true false undefined",
            "undefined undefined undefined undefined",
            "wm-primitive TypeError",
            "true false true true false",
            "undefined undefined",
            "ws-primitive TypeError",
        ]
    );
}

#[test]
fn should_construct_functions_in_global_scope() {
    let lines = run(r#"
        const add = new Function("a", "b", "return a + b;");
        const mul = Function("a, b", "return a * b");
        globalThis.globalValue = 41;
        const readGlobal = new Function("return globalValue + 1;");
        function outer() {
            const local = 99;
            const checkLocal = new Function("return typeof local;");
            return checkLocal();
        }
        console.log(add(2, 3), mul(4, 5), readGlobal(), outer());
        function Point(x, y) { this.x = x; this.y = y; }
        const BoundPoint = Point.bind(null, 7);
        const point = new BoundPoint(8);
        console.log(point.x, point.y, point instanceof Point);
        try {
            new Function("return (");
        } catch (e) {
            console.log("bad-syntax", e.name);
        }
    "#);
    assert_eq!(
        lines,
        vec!["5 20 42 undefined", "7 8 true", "bad-syntax SyntaxError"]
    );
}

#[test]
fn should_support_proxy_and_reflect_basics() {
    let lines = run(r#"
        const target = { x: 1 };
        const log = [];
        const proxy = new Proxy(target, {
            get(t, key, receiver) {
                log.push("get:" + key);
                if (key === "y") return 99;
                return Reflect.get(t, key, receiver);
            },
            set(t, key, value) {
                t[key] = value * 2;
                return true;
            },
            has(t, key) {
                return key === "magic" || key in t;
            },
            deleteProperty(t, key) {
                if (key === "locked") return false;
                delete t[key];
                return true;
            },
            ownKeys(t) {
                return ["x", "z"];
            }
        });
        console.log(proxy.x, proxy.y, proxy.x = 3, target.x);
        console.log("magic" in proxy, "x" in proxy, "nope" in proxy);
        console.log(delete proxy.locked, delete proxy.x, "x" in target);
        console.log(Reflect.ownKeys(proxy).join(","), Object.keys(proxy).join(","));
        console.log(log.join("|"));
        const handler = {
            apply(t, thisArg, args) { return args[0] + args[1] + 1; },
            construct(t, args) { return { sum: args[0] + args[1] }; }
        };
        const fake = new Proxy(function () {}, handler);
        console.log(fake(2, 3), new fake(4, 5).sum);
        console.log(Reflect.apply(function (a, b) { return a * b; }, null, [6, 7]));
        console.log(Reflect.has(target, "z"), Reflect.deleteProperty(target, "z"));
    "#);
    assert_eq!(
        lines,
        vec![
            "1 99 3 6",
            "true true false",
            "false true false",
            "x,z x,z",
            "get:x|get:y",
            "6 9",
            "42",
            "false true",
        ]
    );
}

#[test]
fn should_support_array_buffer_typed_arrays_and_data_view() {
    let lines = run(r#"
        const buffer = new ArrayBuffer(16);
        console.log(buffer.byteLength, ArrayBuffer.isView(buffer), ArrayBuffer.isView(new Uint8Array(buffer)));
        const u = new Uint8Array(buffer, 4, 4);
        u[0] = 257;
        u[1] = -1;
        u[2] = 7;
        u[3] = 9;
        console.log(u.length, u.byteLength, u.byteOffset, u[0], u[1], u[2], u[3], u.buffer === buffer);
        const i = new Int32Array(2);
        i[0] = -5;
        i[1] = 123456;
        console.log(i[0], i[1], i.byteLength, i instanceof Int32Array);
        const f = new Float64Array([1.5, 2.25]);
        f[1] = -3.75;
        console.log(f[0], f[1], f.length);
        const source = new Uint8Array([1, 2, 3, 4]);
        const sub = source.subarray(1, 3);
        sub[0] = 99;
        console.log(sub.length, source[1], source.slice(1)[1]);
        const dst = new Uint8Array(4);
        dst.set([5, 6], 1);
        console.log(dst[0], dst[1], dst[2], dst[3]);
        console.log(Uint8Array.from([7, 8]).length, Uint8Array.of(9, 10)[1]);
        const view = new DataView(new ArrayBuffer(8));
        view.setUint16(0, 0x1234);
        view.setUint16(2, 0x1234, true);
        view.setInt32(4, -2);
        console.log(view.getUint16(0).toString(16), view.getUint16(2, true).toString(16), view.getInt32(4));
        const floats = new DataView(new ArrayBuffer(16));
        floats.setFloat64(0, 1.5);
        floats.setFloat64(8, -2.25, true);
        console.log(floats.getFloat64(0), floats.getFloat64(8, true));
        try { view.getUint32(6); } catch (e) { console.log("bounds", e.name); }
        try { new Uint8Array(buffer, 15, 2); } catch (e) { console.log("view-bounds", e.name); }
    "#);
    assert_eq!(
        lines,
        vec![
            "16 false true",
            "4 4 4 1 255 7 9 true",
            "-5 123456 8 true",
            "1.5 -3.75 2",
            "2 99 3",
            "0 5 6 0",
            "2 10",
            "1234 1234 -2",
            "1.5 -2.25",
            "bounds RangeError",
            "view-bounds RangeError",
        ]
    );
}

#[test]
fn should_support_bigint_basics() {
    let lines = run(r#"
        console.log(123n, typeof 123n, 2n + 3n, 7n / 2n, -7n % 3n, 2n ** 10n);
        console.log(5n & 3n, 5n | 2n, 5n ^ 1n, 1n << 4n, 16n >> 2n, -2n);
        console.log(1n < 2n, 2n > 2.5, 2n == 2, 2n === 2, 2n != 3);
        console.log(10n + "x", String(42n), BigInt("123"), BigInt(7));
        console.log(BigInt.asIntN(8, 255n), BigInt.asUintN(8, -1n), (255n).toString(16));
        let count = 1n;
        let previous = count++;
        console.log(previous, count);
        try { 1n + 1; } catch (e) { console.log("mixed", e.name); }
        try { 1n / 0n; } catch (e) { console.log("divzero", e.name); }
        try { BigInt(1.5); } catch (e) { console.log("fraction", e.name); }
        try { BigInt("not-a-number"); } catch (e) { console.log("parse", e.name); }
    "#);
    assert_eq!(
        lines,
        vec![
            "123n bigint 5n 3n -1n 1024n",
            "1n 7n 4n 16n 4n -2n",
            "true false true false true",
            "10x 42 123n 7n",
            "-1n 255n ff",
            "1n 2n",
            "mixed TypeError",
            "divzero RangeError",
            "fraction RangeError",
            "parse SyntaxError",
        ]
    );
}

#[test]
fn should_support_symbol_define_property_and_browser_globals() {
    let lines = run(r#"
        const fn = function () {};
        Object.defineProperty(fn, "prototype", { writable: false });
        console.log(typeof fn.prototype, Object.getOwnPropertyDescriptor(fn, "prototype").writable);
        console.log(typeof Symbol(), Object(Symbol()) instanceof Symbol, typeof Symbol.iterator);
        console.log(typeof performance.now());
        console.log(document.location.href, document.currentScript);
    "#);
    assert_eq!(
        lines,
        vec![
            "object false",
            "symbol true symbol",
            "number",
            "https://example.com/article null",
        ]
    );
}

#[test]
fn should_parse_bigint_literals_and_reject_bad_ones() {
    let file = SourceFile::new(
        "bigint.js",
        "const a = 0xffn; const b = 0b1010n; const c = 0o10n; const d = 1_000n;",
    );
    parse_script(&file).expect("BigInt literals should parse");
    for bad in [
        "1.5n",
        "1e3n",
        "999999999999999999999999999999999999999999n",
    ] {
        let file = SourceFile::new("bad-bigint.js", bad);
        assert!(parse_script(&file).is_err(), "{bad} should fail to parse");
    }
}
