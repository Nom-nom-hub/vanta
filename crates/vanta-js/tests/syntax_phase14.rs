//! Phase 14 JavaScript syntax tests.

use vanta_dom::Document;
use vanta_js::{Runtime, SourceFile, parse_script};

fn run(script: &str) -> Vec<String> {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    rt.set_step_limit(2_000_000);
    rt.run_script(&mut doc, script, "syntax14.js")
        .unwrap_or_else(|error| panic!("script failed: {}", error.stack_string()));
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_support_spread_and_rest() {
    let lines = run(r#"
        const a = [1, 2];
        const b = [0, ...a, 3];
        function sum(first, ...rest) {
            return first + rest.reduce((x, y) => x + y, 0);
        }
        const obj = { x: 1, y: 2 };
        const copy = { ...obj, z: 3 };
        const merged = { ...copy, y: 20 };
        console.log(b.join(","), sum(10, 1, 2, 3), merged.x, merged.y, merged.z);
        console.log(Math.max(...a), [..."abc"].join("-"));
    "#);
    assert_eq!(lines, vec!["0,1,2,3 16 1 20 3", "2 a-b-c"]);
}

#[test]
fn should_support_destructuring_declarations_params_and_assignments() {
    let lines = run(r#"
        const [a, , b = 9, ...rest] = [1, 2, undefined, 4, 5];
        const { x, y: renamed, z = 7, ...others } = { x: 10, y: 20, w: 30 };
        let p = 0, q = 0;
        [p, q] = [3, 4];
        ({ p, q } = { p: 5, q: 6 });
        function f([first, second], { name = "anon" }, ...more) {
            return first + second + ":" + name + ":" + more.length;
        }
        console.log(a, b, rest.join(","), x, renamed, z, others.w);
        console.log(p, q, f([1, 2], {}, 8, 9));
        for (const [k, v] of [["a", 1], ["b", 2]]) {
            console.log(k, v);
        }
    "#);
    assert_eq!(
        lines,
        vec!["1 9 4,5 10 20 7 30", "5 6 3:anon:2", "a 1", "b 2"]
    );
}

#[test]
fn should_support_optional_chaining_and_nullish_coalescing() {
    let lines = run(r#"
        const obj = { a: { b: 2 }, fn(x) { return x + 1; } };
        const missing = null;
        console.log(obj?.a?.b, missing?.a?.b, missing?.["x"], missing?.fn?.(1));
        console.log(obj.fn?.(4), obj?.fn(5));
        const n = null;
        const u = undefined;
        console.log(n ?? "fallback", u ?? 0, 0 ?? 5, "" ?? "x");
        console.log(obj?.a?.b ?? 99, missing?.a?.b ?? 99);
    "#);
    assert_eq!(
        lines,
        vec![
            "2 undefined undefined undefined",
            "5 6",
            "fallback 0 0 ",
            "2 99"
        ]
    );
}

#[test]
fn should_support_template_literals() {
    let lines = run(r#"
        const name = "world";
        const n = 2;
        console.log(`hello ${name}!`);
        console.log(`sum=${n + 3} nested=${`[${name}]`}`);
        console.log(`line1
line2`);
        console.log(`escaped \`tick\` and \${not}`);
    "#);
    assert_eq!(
        lines,
        vec![
            "hello world!",
            "sum=5 nested=[world]",
            "line1\nline2",
            "escaped `tick` and ${not}"
        ]
    );
}

#[test]
fn should_support_classes_inheritance_getters_and_static_methods() {
    let lines = run(r#"
        class Base {
            constructor(v) { this.v = v; }
            get value() { return this.v; }
            describe() { return "base:" + this.v; }
            static kind() { return "Base"; }
        }
        class Child extends Base {
            constructor(v) { super(v * 2); this.extra = 1; }
            describe() { return super.describe() + "+child"; }
            static kind() { return super.kind() + "/Child"; }
        }
        const c = new Child(3);
        console.log(c.v, c.value, c.describe(), c instanceof Child, c instanceof Base);
        console.log(Child.kind(), Base.kind());
        const Expr = class { constructor() { this.x = 7; } getX() { return this.x; } };
        console.log(new Expr().getX());
    "#);
    assert_eq!(
        lines,
        vec!["6 6 base:6+child true true", "Base/Child Base", "7"]
    );
}

#[test]
fn should_support_for_in_and_object_literal_extensions() {
    let lines = run(r#"
        const key = "dyn";
        const obj = { a: 1, b: 2, [key]: 3, m() { return this.a + this.b; } };
        const keys = [];
        for (const k in obj) keys.push(k);
        console.log(keys.join(","), obj.dyn, obj.m());
        const shorthand = 42;
        console.log({ shorthand }.shorthand);
        const getterObj = { _v: 5, get v() { return this._v; }, set v(x) { this._v = x; } };
        getterObj.v = 8;
        console.log(getterObj.v);
    "#);
    assert_eq!(lines, vec!["a,b,dyn,m 3 3", "42", "8"]);
}

#[test]
fn should_support_arrow_function_parameter_patterns() {
    let lines = run(r#"
        const f = ({ a, b = 2 }, ...rest) => a + b + rest.length;
        const g = ([x, y]) => x * y;
        console.log(f({ a: 1 }, 9, 9), g([3, 4]));
    "#);
    assert_eq!(lines, vec!["5 12"]);
}

#[test]
fn should_support_regex_lookahead_and_backreferences() {
    let lines = run(r#"
        console.log(/(?=a)a/.test("a"), /(?!x)a/.test("a"), /(?=a)b/.test("b"));
        console.log(/(\w+)\s+\1/.test("hi hi"), /(\w+)\s+\1/.test("hi bye"));
    "#);
    assert_eq!(lines, vec!["true true false", "true false"]);
}

#[test]
fn should_allow_for_lexical_binding_to_shadow_parameter() {
    let lines = run(r#"
        function collect(e, ...n) {
            var out = [];
            for (const n in e) out.push(n);
            return out.join(",") + ":" + n.length;
        }
        console.log(collect({ a: 1, b: 2 }, 8, 9));
    "#);
    assert_eq!(lines, vec!["a,b:2"]);
}

#[test]
fn should_parse_representative_real_site_syntax() {
    let source = r#"
        var B = document.body, P, p;
        P = [...B.querySelectorAll("p")];
        P[0].lang = "en";
        navigator.languages.some(l => p = P.find(p => p.lang == l.split("-")[0]));
        p = p || P[0];
        class Node {
            constructor(e) { void 0 === e.data && (e.data = {}); this.data = e.data; }
            ignoreMatch() { this.ignore = true; }
        }
        class Derived extends Node {
            constructor(e) { super(e); this.options = e; }
            get top() { return this.stack[this.stack.length - 1]; }
            static _walk(e, n) { return e.walk(n); }
        }
        const msg = `value=${P.length}`;
        const x = P?.[0]?.lang ?? "none";
        for (const k in { a: 1 }) { console.log(k, msg, x); }
    "#;
    let file = SourceFile::new("real-syntax.js", source);
    parse_script(&file).expect("representative real-site syntax should parse");
}
