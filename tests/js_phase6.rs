use std::path::PathBuf;

use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::js::{
    ParseErrorKind, ParserOptions, Runtime, SourceFile, Value, parse_script, parse_script_with,
};
use vanta::layout::{SimpleFontMetrics, Size, layout_document};
use vanta::style::{
    Color, ComputedLengthPercentage, ComputedLengthPercentageAuto, MatchContext, MediaContext,
    Origin, compute_styles, parse_stylesheet,
};

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(fixture_path(name)).expect("fixture file must exist")
}

fn console_lines(rt: &Runtime) -> Vec<String> {
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

fn by_id(doc: &Document, id: &str) -> NodeId {
    doc.descendants(doc.root())
        .find(|node| {
            doc.element(*node)
                .is_some_and(|element| element.attribute("id") == Some(id))
        })
        .unwrap_or_else(|| panic!("missing element #{id}"))
}

#[test]
fn core_language_fixture_runs_and_passes_assertions() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let source = fixture("phase6_core.js");
    let result = rt.run_script(&mut doc, &source, "phase6_core.js");
    assert!(result.is_ok(), "core fixture failed: {:?}", result.err());
    let lines = console_lines(&rt);
    assert_eq!(lines.len(), 1, "expected one console line, got {lines:?}");
    assert!(
        lines[0].starts_with("core-ok "),
        "unexpected console line: {}",
        lines[0]
    );
    let checks: u32 = lines[0]
        .trim_start_matches("core-ok ")
        .parse()
        .expect("check count");
    assert!(checks > 100, "expected over 100 checks, got {checks}");
    assert_eq!(rt.console_entries()[0].level, vanta::js::ConsoleLevel::Log);
    assert!(rt.uncaught_errors().is_empty());
}

#[test]
fn parser_produces_ast_with_spans_and_rejects_unsupported_constructs() {
    let source = SourceFile::new("ast.js", "function add(a, b) { return a + b; }\nadd(1, 2);");
    let program = parse_script(&source).expect("valid script");
    assert_eq!(program.body.len(), 2);
    assert!(!program.strict);

    let deep = format!("var x = {}1{};", "(".repeat(600), ")".repeat(600));
    let source = SourceFile::new("deep.js", deep);
    assert!(
        parse_script(&source).is_err(),
        "depth limit must reject deep nesting"
    );
    let options = ParserOptions { max_depth: 8 };
    let nested = SourceFile::new("nested.js", "!!!!!!!!1");
    let result = parse_script_with(&nested, options);
    assert!(
        result.is_err(),
        "small depth limit must reject nested unary expressions"
    );
}

#[test]
fn syntax_errors_are_negative_tested() {
    let cases: &[(&str, &str)] = &[
        ("var x = ;", "unexpected"),
        ("function (", ""),
        ("`template ${x}`", "template"),
        ("var r = /abc/;", "unexpected token"),
        ("class A {}", "class"),
        ("function* g() { yield 1; }", "generator"),
        ("let [a, b] = values;", "destructuring"),
        ("var o = { ...other };", "spread"),
        ("for (var k in obj) {}", "for-in"),
        ("var s = \"unterminated;", "unterminated"),
        ("/* unterminated comment", "comment"),
        ("var x = 0b102;", ""),
        ("a?.b", "optional chaining"),
        ("x => {", "unterminated"),
    ];
    for (source_text, fragment) in cases {
        let source = SourceFile::new("negative.js", *source_text);
        let error = parse_script(&source)
            .err()
            .unwrap_or_else(|| panic!("expected syntax error for {source_text:?}"));
        assert_eq!(
            error.kind,
            ParseErrorKind::Syntax,
            "wrong kind for {source_text:?}: {error}"
        );
        if !fragment.is_empty() {
            assert!(
                error
                    .message
                    .to_lowercase()
                    .contains(&fragment.to_lowercase()),
                "error for {source_text:?} did not contain {fragment:?}: {}",
                error.message
            );
        }
    }
}

#[test]
fn early_errors_are_negative_tested() {
    let cases: &[(&str, &str)] = &[
        ("const x;", "initializer"),
        ("let a = 1; let a = 2;", "already"),
        ("const a = 1; const a = 2;", "already"),
        ("\"use strict\"; function f(a, a) {}", "parameter"),
        ("return 1;", "return"),
        ("break;", "break"),
        ("continue;", "continue"),
        ("1 = 2;", "left-hand side"),
        ("break missing;", "label"),
        ("label: { continue label; }", "label"),
        ("\"use strict\"; delete x;", "delete"),
        ("switch (x) { default: break; default: break; }", "default"),
        ("let y = 1; var y = 2;", "already"),
    ];
    for (source_text, fragment) in cases {
        let source = SourceFile::new("early.js", *source_text);
        let error = parse_script(&source)
            .err()
            .unwrap_or_else(|| panic!("expected early error for {source_text:?}"));
        assert_eq!(
            error.kind,
            ParseErrorKind::Early,
            "wrong kind for {source_text:?}: {error}"
        );
        if !fragment.is_empty() {
            assert!(
                error
                    .message
                    .to_lowercase()
                    .contains(&fragment.to_lowercase()),
                "error for {source_text:?} did not mention {fragment:?}: {}",
                error.message
            );
        }
    }
}

#[test]
fn runtime_parse_failure_returns_syntax_error_without_crashing() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let error = rt
        .run_script(&mut doc, "var = ;", "bad.js")
        .expect_err("invalid script must fail");
    assert!(
        error.summary.contains("SyntaxError"),
        "summary: {}",
        error.summary
    );
    assert!(error.frames.is_empty());
    assert!(rt.console_entries().is_empty());
}

#[test]
fn dom_fixture_mutates_document_and_events_dispatch() {
    let html = fixture("phase6_dom.html");
    let parsed = parse_document(&html);
    assert!(parsed.errors.is_empty(), "html errors: {:?}", parsed.errors);
    let mut doc = parsed.document;
    let mut rt = Runtime::new();
    let script = fixture("phase6_dom.js");
    rt.run_script(&mut doc, &script, "phase6_dom.js")
        .expect("dom fixture runs");

    let lines = console_lines(&rt);
    assert_eq!(
        lines,
        vec![
            "selector-count 1",
            "selector-first extra",
            "attr 1 true",
            "attr-after null",
            "dom-ready Updated Changed note highlight active true",
            "class-count 3 note",
            "body-ready yes",
            "doc-query 1",
        ]
    );

    // DOM writes go through the Phase 2 document.
    let msg = by_id(&doc, "msg");
    assert_eq!(
        doc.text_content(msg).expect("text content").as_deref(),
        Some("Changed")
    );
    assert_eq!(
        doc.get_attribute(msg, "data-state").unwrap().as_deref(),
        Some("done")
    );
    assert_eq!(
        doc.get_attribute(msg, "class").unwrap().as_deref(),
        Some("note highlight active")
    );
    let app = by_id(&doc, "app");
    assert_eq!(
        doc.get_attribute(app, "style").unwrap().as_deref(),
        Some("color: red; width: 200px; background-color: rgb(1, 2, 3)")
    );
    let extra = by_id(&doc, "extra");
    assert_eq!(doc.parent(extra), Some(app));
    assert_eq!(
        doc.text_content(extra).expect("text content").as_deref(),
        Some("From JS")
    );
    assert_eq!(doc.title(), "Updated");
    let body = doc.document_element().and_then(|html| {
        doc.descendants(html).find(|node| {
            doc.element(*node)
                .is_some_and(|element| element.local_name() == "body")
        })
    });
    let body = body.expect("body");
    assert_eq!(
        doc.get_attribute(body, "data-ready").unwrap().as_deref(),
        Some("yes")
    );

    // Real event dispatch through the host with capture/bubble and preventDefault.
    let go = by_id(&doc, "go");
    rt.clear_console();
    let not_canceled = rt
        .dispatch_event(&mut doc, go, "click", true, true)
        .expect("dispatch works");
    assert!(
        !not_canceled,
        "preventDefault must cancel a cancelable event"
    );
    let lines = console_lines(&rt);
    assert_eq!(lines.len(), 2, "click console lines: {lines:?}");
    assert!(
        lines[0].starts_with("click-handler click go 1 2"),
        "{}",
        lines[0]
    );
    assert_eq!(lines[1], "click-second true");

    rt.clear_console();
    rt.dispatch_event(&mut doc, go, "click", true, true)
        .expect("second dispatch");
    let lines = console_lines(&rt);
    assert!(
        lines[0].starts_with("click-handler click go 2 2"),
        "{}",
        lines[0]
    );

    // Writes show up after re-style and re-layout.
    let css = r#"
        #app { color: green; width: 100px; }
        #msg { color: blue; font-size: 20px; }
        #msg.highlight { color: rgb(255, 0, 0); font-weight: 700; }
        #extra { display: block; }
    "#;
    let sheet = parse_stylesheet(css, Origin::Author);
    let styles = compute_styles(
        &doc,
        &[sheet],
        &MediaContext::default(),
        &MatchContext::new(),
    )
    .expect("styles recompute");
    let msg_style = styles.get(msg).expect("computed style for msg");
    assert_eq!(msg_style.color, Color::rgba(255, 0, 0, 1.0));
    assert_eq!(msg_style.font_weight, 700.0);
    let app_style = styles.get(app).expect("computed style for app");
    assert_eq!(app_style.color, Color::rgba(255, 0, 0, 1.0));
    assert_eq!(
        app_style.width,
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(200.0))
    );
    assert_eq!(app_style.background_color, Color::rgba(1, 2, 3, 1.0));
    let layout = layout_document(
        &doc,
        &styles,
        Size::new(800.0, 600.0),
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    let extra_box = layout
        .box_for_node(extra)
        .expect("newly appended node must have a layout box");
    assert_eq!(extra_box.kind, vanta::layout::BoxKind::Block);
    let text_present = layout
        .boxes
        .iter()
        .any(|b| b.text.as_deref() == Some("From JS"));
    assert!(text_present, "new text must appear in layout");
    assert!(
        layout.box_for_node(app).is_some(),
        "app box must exist after layout"
    );
}

#[test]
fn event_dispatch_phases_removal_and_once() {
    let html = "<!doctype html><html><body><div id=\"parent\"><button id=\"child\">C</button></div></body></html>";
    let mut doc = parse_document(html).document;
    let mut rt = Runtime::new();
    let script = r#"
        var log = [];
        var parent = document.getElementById("parent");
        var child = document.getElementById("child");
        parent.addEventListener("click", function (e) { log.push("parent-bubble:" + e.eventPhase); });
        parent.addEventListener("click", function (e) { log.push("parent-capture:" + e.eventPhase); }, true);
        child.addEventListener("click", function (e) { log.push("child:" + e.eventPhase); });
        var ev = new Event("click", { bubbles: true, cancelable: true });
        var result = child.dispatchEvent(ev);
        console.log(log.join(","), result, ev.target.id, ev.eventPhase);

        var child3 = document.createElement("button");
        document.body.appendChild(child3);
        log = [];
        function removed() { log.push("removed"); }
        child3.addEventListener("click", removed);
        child3.removeEventListener("click", removed);
        child3.addEventListener("click", function () { log.push("once"); }, { once: true });
        child3.dispatchEvent(new Event("click"));
        child3.dispatchEvent(new Event("click"));
        console.log("after-remove", log.join(","));
        child3.addEventListener("click", function (e) { e.preventDefault(); }, { passive: true });
        var passiveEvent = new Event("click", { cancelable: true });
        var passiveResult = child3.dispatchEvent(passiveEvent);
        console.log("passive", passiveResult, passiveEvent.defaultPrevented);

        var parent2 = document.createElement("div");
        var child2 = document.createElement("button");
        parent2.appendChild(child2);
        document.body.appendChild(parent2);
        var stopped = [];
        parent2.addEventListener("click", function (e) { stopped.push("parent"); });
        child2.addEventListener("click", function (e) { stopped.push("child"); e.stopPropagation(); });
        child2.dispatchEvent(new Event("click", { bubbles: true }));
        console.log("stopped", stopped.join(","));

        try {
          document.querySelector("[");
          console.log("bad-selector no-error");
        } catch (err) {
          console.log("bad-selector", err.name);
        }
    "#;
    rt.run_script(&mut doc, script, "events.js")
        .expect("script runs");
    let lines = console_lines(&rt);
    assert_eq!(
        lines[0],
        "parent-capture:1,child:2,parent-bubble:3 true child 0"
    );
    assert_eq!(lines[1], "after-remove once");
    assert_eq!(lines[2], "passive true false");
    assert_eq!(lines[3], "stopped child");
    assert_eq!(lines[4], "bad-selector SyntaxError");
}

#[test]
fn microtask_and_timeout_ordering_is_deterministic() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let source = fixture("phase6_events.js");
    rt.run_script(&mut doc, &source, "phase6_events.js")
        .expect("events fixture runs");
    assert_eq!(
        console_lines(&rt),
        vec![
            "sync-start",
            "sync-end",
            "promise-1",
            "queued-microtask",
            "caught-nope",
            "chain-2",
        ],
        "microtasks must run before timers in FIFO queue order"
    );
    rt.run_event_loop(&mut doc).expect("event loop completes");
    assert_eq!(
        console_lines(&rt),
        vec![
            "sync-start",
            "sync-end",
            "promise-1",
            "queued-microtask",
            "caught-nope",
            "chain-2",
            "timeout-0",
            "timeout-micro",
            "timeout-args-x-2",
        ]
    );
    assert!(rt.uncaught_errors().is_empty());
    assert_eq!(rt.pending_timer_count(), 0);
    assert!(rt.now_ms() >= 10.0);
}

#[test]
fn advance_time_runs_due_timers_and_microtasks() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let script = r#"
        setTimeout(function () { console.log("at10"); }, 10);
        setTimeout(function () { console.log("at5"); }, 5);
        setTimeout(function () { console.log("at1"); }, 1);
        var id = setTimeout(function () { console.log("cancelled"); }, 1);
        clearTimeout(id);
        Promise.resolve().then(function () { console.log("micro"); });
        console.log("sync");
    "#;
    rt.run_script(&mut doc, script, "timers.js")
        .expect("script runs");
    assert_eq!(console_lines(&rt), vec!["sync", "micro"]);
    rt.advance_time(&mut doc, 5.0);
    assert_eq!(console_lines(&rt), vec!["sync", "micro", "at1", "at5"]);
    assert!(rt.now_ms() >= 5.0 && rt.now_ms() < 10.0);
    rt.advance_time(&mut doc, 5.0);
    assert_eq!(
        console_lines(&rt),
        vec!["sync", "micro", "at1", "at5", "at10"]
    );
    assert!(rt.now_ms() >= 10.0);
}

#[test]
fn stack_traces_and_uncaught_reports() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let source = fixture("phase6_errors.js");
    rt.run_script(&mut doc, &source, "phase6_errors.js")
        .expect("errors fixture runs");
    let lines = console_lines(&rt);
    assert_eq!(lines[0], "caught TypeError bad value true true");
    assert_eq!(lines[1], "stack-has-levelThree true");
    assert_eq!(lines[2], "stack-has-levelTwo true");
    assert_eq!(lines[3], "after-timer-setup");
    assert!(rt.uncaught_errors().is_empty());
    rt.run_event_loop(&mut doc).expect("event loop completes");
    assert_eq!(rt.uncaught_errors().len(), 1);
    let error = &rt.uncaught_errors()[0];
    assert!(
        error.summary.contains("Error: async failure"),
        "{}",
        error.summary
    );
    assert_eq!(
        error.value.as_object().and_then(|object| {
            let borrow = object.borrow();
            match borrow.own_property("stack").map(|prop| &prop.kind) {
                Some(vanta::js::PropertyKind::Data {
                    value: Value::String(text),
                    ..
                }) => Some(text.to_string()),
                _ => None,
            }
        }),
        Some(error.stack_string())
    );
    assert!(
        error.stack_string().contains("phase6_errors.js"),
        "{}",
        error.stack_string()
    );

    let script = "function inner() {\n  throw new RangeError(\"too big\");\n}\nfunction middle() {\n  inner();\n}\nmiddle();";
    let error = rt
        .run_script(&mut doc, script, "trace.js")
        .expect_err("uncaught throw");
    assert!(
        error.summary.contains("RangeError: too big"),
        "{}",
        error.summary
    );
    let frames = error.frames();
    assert_eq!(frames.len(), 3, "frames: {frames:?}");
    assert_eq!(frames[0].function.as_deref(), Some("inner"));
    assert_eq!(frames[0].source, "trace.js");
    assert_eq!(frames[0].line, 2);
    assert_eq!(frames[1].function.as_deref(), Some("middle"));
    assert_eq!(frames[1].line, 5);
    assert_eq!(frames[2].function, None);
    assert_eq!(frames[2].line, 7);
}

#[test]
fn exceptions_unwind_through_calls_and_finally_and_do_not_crash() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let script = r#"
        function thrower() {
          throw "plain string";
        }
        var log = [];
        try {
          thrower();
        } catch (value) {
          log.push(typeof value, value);
        } finally {
          log.push("finally");
        }
        function returnWithFinally() {
          try {
            return 1;
          } finally {
            log.push("inner-finally");
          }
        }
        log.push(returnWithFinally());
        console.log(log.join(","));
    "#;
    rt.run_script(&mut doc, script, "unwind.js")
        .expect("script runs");
    assert_eq!(
        console_lines(&rt),
        vec!["string,plain string,finally,inner-finally,1"]
    );

    // A throwing listener reports an uncaught error but dispatch continues.
    let html = "<!doctype html><html><body><button id=\"b\">B</button></body></html>";
    let mut doc = parse_document(html).document;
    let bad_script = r#"
        var b = document.getElementById("b");
        b.addEventListener("click", function () { throw new Error("listener boom"); });
        b.addEventListener("click", function () { console.log("second-listener"); });
    "#;
    rt.run_script(&mut doc, bad_script, "listener.js")
        .expect("script runs");
    rt.clear_console();
    let button = by_id(&doc, "b");
    rt.dispatch_event(&mut doc, button, "click", true, false)
        .expect("dispatch");
    assert_eq!(console_lines(&rt), vec!["second-listener"]);
    assert!(
        rt.uncaught_errors()
            .iter()
            .any(|e| e.summary.contains("listener boom"))
    );
}

#[test]
fn browser_secure_timer_order_and_loop_caps() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let script = r#"
        var n = 0;
        function again() {
          n += 1;
          if (n < 5) {
            setTimeout(again, 0);
          }
          console.log("tick", n);
        }
        setTimeout(again, 0);
    "#;
    rt.clear_console();
    rt.run_script(&mut doc, script, "nested-timers.js")
        .expect("script runs");
    rt.run_event_loop(&mut doc).expect("loop completes");
    assert_eq!(
        console_lines(&rt),
        vec!["tick 1", "tick 2", "tick 3", "tick 4", "tick 5"]
    );
    // Starvation guard: an endless timer loop returns a RangeError instead of hanging.
    rt.clear_console();
    rt.clear_uncaught_errors();
    let script = "for (var i = 0; i < 10050; i += 1) { setTimeout(function () {}, 0); }";
    rt.run_script(&mut doc, script, "many-timers.js")
        .expect("script runs");
    let error = rt
        .run_event_loop(&mut doc)
        .expect_err("loop cap must trigger");
    assert!(
        error.summary.contains("event loop task limit"),
        "{}",
        error.summary
    );
}
