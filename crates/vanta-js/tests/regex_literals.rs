//! Phase 13 JavaScript regex literal tests.

use vanta_dom::Document;
use vanta_js::{ParseErrorKind, Runtime, SourceFile, parse_script};

fn run(script: &str) -> Vec<String> {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    rt.set_step_limit(2_000_000);
    rt.run_script(&mut doc, script, "regex.js")
        .unwrap_or_else(|error| panic!("script failed: {}", error.stack_string()));
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_disambiguate_division_and_regex_literals() {
    let lines = run(r#"
        var a = 10 / 2;
        var b = 9 / 3 / 1;
        var r = /[0-9]+/;
        var s = "abc123def456";
        console.log(a, b, r.test(s), s.match(r)[0]);
        console.log("a/b".match(/\//)[0]);
        var middle = /bc/.test("abcd");
        if (middle) /cd/.test("abcd") && console.log("control-regex");
        var x = 8;
        x /= 2;
        console.log(x, (x) / 2);
    "#);
    assert_eq!(lines, vec!["5 3 true 123", "/", "control-regex", "4 2"]);
}

#[test]
fn should_support_regex_flags_classes_groups_and_quantifiers() {
    let lines = run(r#"
        console.log("Abc123 ABC456".match(/[a-z]+/gi).join(","));
        console.log("one two".match(/(\w+)\s+(\w+)/)[1], "one two".match(/(\w+)\s+(\w+)/)[2]);
        console.log("aaab".match(/a{2,3}/)[0], "ab".match(/a?b/)[0]);
        console.log("x1y2".match(/\d/g).join("+"));
        console.log("nope".match(/z+/) === null, "abc".match(/^b/) === null);
        console.log("a\nb".match(/^b/m)[0], /a.c/s.test("a\nc"));
        var re = new RegExp("a+b", "i");
        console.log(re.test("xxAAAb"), "aaa".replace("a", "b"));
        console.log(/(?:foo|bar)+/.test("foobarfoo"));
        var m = "v=42".match(/(\d+)/);
        console.log(m.index, m.input, m[0]);
    "#);
    assert_eq!(
        lines,
        vec![
            "Abc,ABC",
            "one two",
            "aaa ab",
            "1+2",
            "true true",
            "b true",
            "true baa",
            "true",
            "2 v=42 42"
        ]
    );
}

#[test]
fn should_reject_invalid_or_unsupported_regex_literals() {
    for source in [
        "var r = /a/gg;",
        "var r = /(?=a)b/;",
        "var r = /(a)\\1/;",
        "var r = /[z-a]/;",
        "var r = /abc;",
    ] {
        let file = SourceFile::new("bad-regex.js", source);
        let error = parse_script(&file).expect_err("invalid regex must fail to parse");
        assert!(
            matches!(error.kind, ParseErrorKind::Syntax),
            "unexpected error kind for {source}: {:?}",
            error.kind
        );
    }
}

#[test]
fn should_parse_and_run_ranknum_pattern_from_hn_script() {
    let lines = run(r#"
        function html (el) { return el ? el.innerHTML : null; }
        function tonum (x) { var n = parseFloat(x); return isNaN(n) ? null : n; }
        function ranknum (el) {
          var s = html(el) || "";
          var a = s.match(/[0-9]+/);
          if (a) {
            return tonum(a[0]);
          }
        }
        var fake = { innerHTML: "17." };
        console.log(ranknum(fake), ranknum({ innerHTML: "no rank" }));
    "#);
    assert_eq!(lines, vec!["17 undefined"]);
}
