//! Phase 15 JavaScript engine tests: async/await, generators, Map/Set,
//! Date, collection/array/string/object helpers, tagged templates, and
//! real-bundle syntax fixes.

use vanta_dom::Document;
use vanta_js::{Runtime, SourceFile, parse_script};

fn run(script: &str) -> Vec<String> {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    rt.set_step_limit(2_000_000);
    rt.run_script(&mut doc, script, "phase15.js")
        .unwrap_or_else(|error| panic!("script failed: {}", error.stack_string()));
    let _ = rt.run_event_loop(&mut doc);
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_parse_modern_bundle_syntax() {
    let source = r#"
        let x = null;
        x ??= 4;
        let a = 0;
        a ||= 7;
        let b = 1;
        b &&= 9;
        const css = (strings, ...values) => strings[0] + values[0];
        const u = { css };
        const d = u.css`min-width: ${"fit-content"};`;
        const flag = true;
        const half = flag ? .8 : 1;
        const arr = [u.css`x${1}`];
    "#;
    let file = SourceFile::new("bundle-syntax.js", source);
    parse_script(&file).expect("modern bundle syntax should parse");

    let lines = run(r#"
        let x = null;
        x ??= 4;
        let a = 0;
        a ||= 7;
        let b = 1;
        b &&= 9;
        function tag(strings, ...values) {
            return strings[0] + "|" + values.join(",") + "|" + strings.raw.join("+");
        }
        console.log(tag`a${1}b${2}c`, x, a, b);
        const flag = true;
        console.log(flag ? .8 : 1);
        console.log("\uD800".length);
    "#);
    assert_eq!(lines, vec!["a|1,2|a+b+c 4 7 9", "0.8", "1"]);
}

#[test]
fn should_support_async_await_with_promises_and_timers() {
    let lines = run(r#"
        async function add(a, b) {
            return a + b;
        }
        async function fetchValue() {
            const x = await Promise.resolve(20);
            const y = await add(10, 12);
            return x + y;
        }
        async function timed() {
            return await new Promise(function (resolve) {
                setTimeout(function () { resolve("done"); }, 5);
            });
        }
        async function failing() {
            try {
                await Promise.reject("bad");
            } catch (e) {
                return "caught:" + e;
            }
        }
        const arrow = async (x) => (await Promise.resolve(x)) * 2;
        add(2, 3).then(v => console.log("add", v));
        fetchValue().then(v => console.log("fetch", v));
        timed().then(v => console.log("timed", v));
        failing().then(v => console.log(v));
        arrow(6).then(v => console.log("arrow", v));
        console.log("sync-tail");
    "#);
    assert_eq!(
        lines,
        vec![
            "add 5",
            "fetch 42",
            "sync-tail",
            "timed done",
            "caught:bad",
            "arrow 12"
        ]
    );
}

#[test]
fn should_support_generators_next_return_throw_and_for_of() {
    let lines = run(r#"
        function* numbers() {
            yield 1;
            yield 2;
            yield 3;
            return "end";
        }
        const it = numbers();
        console.log(it.next().value, it.next().value, it.next().value);
        console.log(JSON.stringify(it.next()));
        const spread = [...numbers()];
        console.log(spread.join(","));
        let sum = 0;
        for (const n of numbers()) sum += n;
        console.log("sum", sum);
        function* inner() { yield 4; yield 5; }
        function* outer() { yield 1; yield* inner(); yield 6; }
        console.log([...outer()].join("-"));
        const stopped = numbers();
        stopped.next();
        console.log(JSON.stringify(stopped.return(99)));
        const throwing = numbers();
        try {
            throwing.throw(new Error("boom"));
        } catch (e) {
            console.log("caught", e.message);
        }
        class Box {
            constructor(items) { this.items = items; }
            *values() { for (const item of this.items) yield item; }
        }
        console.log([...new Box([7, 8]).values()].join("+"));
        console.log(typeof numbers().next);
    "#);
    assert_eq!(
        lines,
        vec![
            "1 2 3",
            "{\"value\":\"end\",\"done\":true}",
            "1,2,3",
            "sum 6",
            "1-4-5-6",
            "{\"value\":99,\"done\":true}",
            "caught boom",
            "7+8",
            "function"
        ]
    );
}

#[test]
fn should_support_map_and_set_iteration() {
    let lines = run(r#"
        const map = new Map([["a", 1], ["b", 2]]);
        map.set("c", 3);
        map.set("a", 10);
        console.log(map.size, map.get("a"), map.get("z"), map.has("b"));
        console.log([...map.keys()].join(","), [...map.values()].join(","));
        console.log([...map.entries()].map(pair => pair[0] + pair[1]).join(","));
        const seen = [];
        map.forEach((value, key) => seen.push(key + "=" + value));
        console.log(seen.join(";"));
        console.log(map.delete("b"), map.delete("zz"), map.size);
        let loop = "";
        for (const [key, value] of map) loop += key + value;
        console.log(loop);
        map.clear();
        console.log(map.size);
        const set = new Set([1, 2, 2, 3]);
        set.add(4);
        set.add(1);
        console.log(set.size, set.has(3), set.has(9));
        console.log([...set].join("-"), [...set.values()].join("-"));
        console.log([...set.entries()].map(pair => pair[0] + ":" + pair[1]).join(","));
        console.log(set.delete(2), set.size);
        set.clear();
        console.log(set.size);
        const fromMap = Array.from(new Map([["x", 1]]));
        console.log(fromMap[0][0], fromMap[0][1]);
    "#);
    assert_eq!(
        lines,
        vec![
            "3 10 undefined true",
            "a,b,c 10,2,3",
            "a10,b2,c3",
            "a=10;b=2;c=3",
            "true false 2",
            "a10c3",
            "0",
            "4 true false",
            "1-2-3-4 1-2-3-4",
            "1:1,2:2,3:3,4:4",
            "true 3",
            "0",
            "x 1"
        ]
    );
}

#[test]
fn should_support_date_basics() {
    let lines = run(r#"
        const d = new Date("2024-02-29T12:34:56.789Z");
        console.log(d.toISOString());
        console.log(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCDay());
        console.log(d.getUTCHours(), d.getUTCMinutes(), d.getUTCSeconds(), d.getUTCMilliseconds());
        console.log(d.getTime(), Date.parse("1970-01-01T00:00:00.000Z"));
        const epoch = new Date(0);
        console.log(epoch.getFullYear(), epoch.getMonth(), epoch.getDate(), epoch.getDay());
        epoch.setUTCFullYear;
        epoch.setFullYear(2000, 0, 2);
        console.log(epoch.toISOString());
        epoch.setHours(3, 4, 5, 6);
        console.log(epoch.getHours(), epoch.getMinutes(), epoch.getSeconds(), epoch.getMilliseconds());
        console.log(Date.UTC(1970, 0, 1), new Date(Date.UTC(2020, 0, 1)).toISOString());
        console.log(Date.now() > 0, new Date(86400000).toJSON());
        console.log(String(new Date(0)).indexOf("1970") >= 0);
    "#);
    assert_eq!(
        lines,
        vec![
            "2024-02-29T12:34:56.789Z",
            "2024 1 29 4",
            "12 34 56 789",
            "1709210096789 0",
            "1970 0 1 4",
            "2000-01-02T00:00:00.000Z",
            "3 4 5 6",
            "0 2020-01-01T00:00:00.000Z",
            "true 1970-01-02T00:00:00.000Z",
            "true"
        ]
    );
}

#[test]
fn should_support_array_object_string_and_symbol_iterator_helpers() {
    let lines = run(r#"
        console.log(Array.from("abc").join(","));
        console.log(Array.from([1, 2, 3], (x, i) => x * 10 + i).join(","));
        console.log(Array.from({ length: 3, 0: "x", 1: "y", 2: "z" }).join(""));
        const nested = [1, [2, [3, [4]]]];
        console.log(nested.flat().join(","), nested.flat(2).join(","), nested.flat(Infinity).join(","));
        console.log([1, 2, 3].flatMap(x => [x, x * 2]).join(","));
        console.log([10, 20, 30].findIndex(x => x > 15), [10, 20, 30].at(-1), [10, 20, 30].at(5));
        const entries = Object.fromEntries([["a", 1], ["b", 2]]);
        console.log(entries.a, entries.b);
        console.log(Object.values({ x: 1, y: 2 }).join(","), Object.entries({ x: 1 })[0].join(":"));
        console.log(Object.assign({ a: 1 }, { b: 2 }).b);
        console.log("5".padStart(3, "0"), "x".padEnd(4, "-"), "hello".includes("ell"));
        console.log("hello".startsWith("he"), "hello".endsWith("lo"), "ab".repeat(3));
        const iterable = {
            [Symbol.iterator]() {
                let i = 0;
                return { next() { i++; return i <= 2 ? { value: i, done: false } : { value: undefined, done: true }; } };
            }
        };
        console.log([...iterable].join(","));
        for (const value of iterable) console.log("iter", value);
        console.log(Array.from(iterable).join("+"));
        console.log(Array.from(new Set([3, 3, 4])).join("-"));
    "#);
    assert_eq!(
        lines,
        vec![
            "a,b,c",
            "10,21,32",
            "xyz",
            "1,2,3,4 1,2,3,4 1,2,3,4",
            "1,2,2,4,3,6",
            "1 30 undefined",
            "1 2",
            "1,2 x:1",
            "2",
            "005 x--- true",
            "true true ababab",
            "1,2",
            "iter 1",
            "iter 2",
            "1+2",
            "3-4"
        ]
    );
}

#[test]
fn should_support_class_fields_static_blocks_and_promise_combinators() {
    let lines = run(r#"
        class Point {
            x = 1;
            y;
            static origin = 0;
            static { this.ready = "yes"; }
            constructor(y) { this.y = y; }
        }
        const p = new Point(5);
        console.log(p.x, p.y, Point.origin, Point.ready);
        class Child extends Point {
            state = { ok: true };
            constructor() { super(7); }
        }
        const c = new Child();
        console.log(c.x, c.y, c.state.ok);
        Promise.all([Promise.resolve(1), 2, Promise.resolve(3)])
            .then(values => console.log("all", values.join(",")));
        Promise.race([Promise.resolve("fast")]).then(v => console.log("race", v));
        Promise.allSettled([Promise.resolve(4), Promise.reject("no")])
            .then(results => console.log("settled", results[0].status, results[0].value, results[1].status, results[1].reason));
    "#);
    assert_eq!(
        lines,
        vec![
            "1 5 0 yes",
            "1 7 true",
            "all 1,2,3",
            "race fast",
            "settled fulfilled 4 rejected no"
        ]
    );
}
