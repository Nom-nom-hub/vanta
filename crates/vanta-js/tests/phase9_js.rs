//! Phase 9 JavaScript runtime security and Web Storage tests.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use vanta_dom::Document;
use vanta_js::{Runtime, WebStorageHost, WebStorageKind};

#[derive(Default)]
struct MemHost {
    entries: BTreeMap<(String, u8, String), String>,
    fail_key: Option<String>,
}

fn kind_code(kind: WebStorageKind) -> u8 {
    match kind {
        WebStorageKind::Local => 0,
        WebStorageKind::Session => 1,
    }
}

impl MemHost {
    fn fail_on(key: &str) -> Self {
        Self {
            entries: BTreeMap::new(),
            fail_key: Some(key.to_string()),
        }
    }
}

impl WebStorageHost for MemHost {
    fn get(&self, origin: &str, kind: WebStorageKind, key: &str) -> Result<Option<String>, String> {
        Ok(self
            .entries
            .get(&(origin.to_string(), kind_code(kind), key.to_string()))
            .cloned())
    }

    fn set(
        &mut self,
        origin: &str,
        kind: WebStorageKind,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        if self.fail_key.as_deref() == Some(key) {
            return Err("simulated write failure".to_string());
        }
        self.entries.insert(
            (origin.to_string(), kind_code(kind), key.to_string()),
            value.to_string(),
        );
        Ok(())
    }

    fn remove(&mut self, origin: &str, kind: WebStorageKind, key: &str) -> Result<(), String> {
        self.entries
            .remove(&(origin.to_string(), kind_code(kind), key.to_string()));
        Ok(())
    }

    fn clear(&mut self, origin: &str, kind: WebStorageKind) -> Result<(), String> {
        let code = kind_code(kind);
        self.entries.retain(|(entry_origin, entry_kind, _), _| {
            entry_origin != origin || *entry_kind != code
        });
        Ok(())
    }

    fn keys(&self, origin: &str, kind: WebStorageKind) -> Result<Vec<String>, String> {
        let code = kind_code(kind);
        Ok(self
            .entries
            .keys()
            .filter(|(entry_origin, entry_kind, _)| entry_origin == origin && *entry_kind == code)
            .map(|(_, _, key)| key.clone())
            .collect())
    }
}

fn console_lines(rt: &Runtime) -> Vec<String> {
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_stop_infinite_script_at_step_budget_and_remain_usable() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    rt.set_step_limit(5_000);
    let error = rt
        .run_script(&mut doc, "while (true) {}", "infinite.js")
        .expect_err("infinite loop must hit the budget");
    assert!(
        error.summary.contains("RangeError")
            && error.summary.contains("execution step limit exceeded"),
        "summary: {}",
        error.summary
    );
    assert!(rt.budget_exhausted());
    // A new top-level script gets a fresh budget and still runs.
    let value = rt
        .run_script(&mut doc, "1 + 2", "after.js")
        .expect("runtime remains usable after a budget stop");
    assert!(format!("{value:?}").contains('3'));
}

#[test]
fn should_not_allow_try_catch_to_swallow_the_step_budget() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    rt.set_step_limit(2_000);
    let source = "try { while (true) {} } catch (e) { console.log('caught'); }";
    let error = rt
        .run_script(&mut doc, source, "catch.js")
        .expect_err("budget error must escape catch");
    assert!(error.summary.contains("execution step limit exceeded"));
    assert!(
        console_lines(&rt).is_empty(),
        "catch block must not run for a budget error"
    );
}

#[test]
fn should_stop_infinite_timer_callback_at_step_budget() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    rt.set_step_limit(5_000);
    rt.run_script(
        &mut doc,
        "setTimeout(function () { while (true) {} }, 0);",
        "timer.js",
    )
    .expect("scheduling the timer succeeds");
    let error = rt
        .run_event_loop(&mut doc)
        .expect_err("timer loop must stop at its step budget");
    assert!(error.summary.contains("execution step limit exceeded"));
    assert!(
        rt.uncaught_errors()
            .iter()
            .any(|err| err.summary.contains("execution step limit exceeded")),
        "timer error should be recorded"
    );
}

#[test]
fn should_bound_console_capture_on_flood() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    rt.set_step_limit(5_000_000);
    rt.run_script(
        &mut doc,
        "for (var i = 0; i < 12000; i++) { console.log('x'); }",
        "flood.js",
    )
    .expect("flood script runs within budget");
    assert_eq!(rt.console_entries().len(), vanta_js::MAX_CONSOLE_ENTRIES);
    assert!(rt.dropped_console_entries() > 0);
    assert!(rt.console_bytes() <= vanta_js::MAX_CONSOLE_BYTES);
}

#[test]
fn should_sort_with_merge_sort_stably_and_propagate_comparator_errors() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let script = r#"
        var a = [{k: 1, v: 'a'}, {k: 2, v: 'b'}, {k: 1, v: 'c'}, {k: 0, v: 'd'}];
        a.sort(function (x, y) { return x.k - y.k; });
        console.log(a.map(function (o) { return o.v; }).join(''));
        var b = [3, 1, 2];
        b.sort();
        console.log(b.join(','));
        var message = '';
        try { [2, 1].sort(function () { throw new Error('boom'); }); }
        catch (e) { message = e.message; }
        console.log(message);
        var empty = [];
        empty.sort();
        console.log(empty.length);
    "#;
    rt.run_script(&mut doc, script, "sort.js")
        .expect("sort script");
    let lines = console_lines(&rt);
    assert_eq!(lines, vec!["dacb", "1,2,3", "boom", "0"]);
}

#[test]
fn should_reject_huge_array_lengths_without_allocating() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let script = r#"
        var out = [];
        try { new Array(1000001); } catch (e) { out.push(e.name); }
        try { new Array(4294967295); } catch (e) { out.push(e.name); }
        var a = [];
        try { a.length = 1000001; } catch (e) { out.push(e.name); }
        console.log(out.join(','));
    "#;
    rt.run_script(&mut doc, script, "limits.js")
        .expect("limit script");
    assert_eq!(console_lines(&rt), vec!["RangeError,RangeError,RangeError"]);
    assert_eq!(vanta_js::MAX_ARRAY_LENGTH, 1_000_000);
}

#[test]
fn should_bind_origin_scoped_web_storage_to_host() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let host: Rc<RefCell<dyn WebStorageHost>> = Rc::new(RefCell::new(MemHost::default()));
    rt.install_web_storage("https://alpha.example".to_string(), host.clone());
    let script = r#"
        localStorage.setItem('alpha', 1);
        localStorage.setItem('beta', 'two');
        sessionStorage.setItem('alpha', 'session');
        console.log(localStorage.getItem('alpha'));
        console.log(localStorage.getItem('missing') === null);
        console.log(localStorage.length);
        console.log(localStorage.key(0), localStorage.key(1), localStorage.key(2));
        localStorage.removeItem('alpha');
        console.log(localStorage.length);
        localStorage.clear();
        console.log(localStorage.length, localStorage.getItem('alpha') === null);
        console.log(sessionStorage.getItem('alpha'));
    "#;
    rt.run_script(&mut doc, script, "storage.js")
        .expect("storage script");
    let lines = console_lines(&rt);
    assert_eq!(
        lines,
        vec![
            "1",
            "true",
            "2",
            "alpha beta null",
            "1",
            "0 true",
            "session"
        ]
    );

    // A second runtime with a different origin shares the host but is isolated.
    let mut other_rt = Runtime::new();
    other_rt.install_web_storage("https://beta.example".to_string(), host.clone());
    let mut other_doc = Document::new();
    other_rt
        .run_script(
            &mut other_doc,
            "console.log(localStorage.getItem('beta') === null, localStorage.length, sessionStorage.getItem('alpha') === null);",
            "storage-other.js",
        )
        .expect("isolated storage script");
    assert_eq!(console_lines(&other_rt), vec!["true 0 true"]);
}

#[test]
fn should_report_host_storage_errors_to_script() {
    let mut doc = Document::new();
    let mut rt = Runtime::new();
    let host: Rc<RefCell<dyn WebStorageHost>> = Rc::new(RefCell::new(MemHost::fail_on("boom")));
    rt.install_web_storage("https://alpha.example".to_string(), host);
    let script = r#"
        try { localStorage.setItem('boom', 'x'); }
        catch (e) { console.log(e.message); }
        localStorage.setItem('ok', 'y');
        console.log(localStorage.getItem('ok'));
    "#;
    rt.run_script(&mut doc, script, "storage-error.js")
        .expect("storage error script");
    let lines = console_lines(&rt);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("Web Storage error"));
    assert_eq!(lines[1], "y");
}
