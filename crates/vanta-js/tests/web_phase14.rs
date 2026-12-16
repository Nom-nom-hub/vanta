//! Phase 14 script-driven network, URL, location, and timer tests.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_dom::Document;
use vanta_js::{FetchRequest, FetchResponse, NetworkHost, NetworkHostRef, Runtime};

struct MockHost {
    requests: Rc<RefCell<Vec<FetchRequest>>>,
}

impl NetworkHost for MockHost {
    fn fetch(&mut self, request: FetchRequest) -> Result<FetchResponse, String> {
        self.requests.borrow_mut().push(request.clone());
        if request.url.contains("blocked") {
            return Err("blocked by CORS policy".to_string());
        }
        if request.url.contains("/xhr") {
            return Ok(FetchResponse {
                url: request.url.clone(),
                status: 200,
                status_text: "OK".to_string(),
                headers: vec![("Content-Type".to_string(), "text/plain".to_string())],
                body: b"xhr-body".to_vec(),
            });
        }
        Ok(FetchResponse {
            url: request.url.clone(),
            status: 200,
            status_text: "OK".to_string(),
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: br#"{"value":42}"#.to_vec(),
        })
    }
}

fn runtime_with_host() -> (Runtime, Rc<RefCell<Vec<FetchRequest>>>) {
    let mut rt = Runtime::new();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let host: NetworkHostRef = Rc::new(RefCell::new(MockHost {
        requests: requests.clone(),
    }));
    rt.install_network_host(host);
    (rt, requests)
}

fn run(rt: &mut Runtime, doc: &mut Document, script: &str) -> Vec<String> {
    rt.run_script(doc, script, "web.js")
        .unwrap_or_else(|error| panic!("script failed: {}", error.stack_string()));
    rt.run_event_loop(doc)
        .unwrap_or_else(|error| panic!("event loop failed: {}", error.stack_string()));
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_support_url_urlsearchparams_and_uri_encoding() {
    let mut rt = Runtime::new();
    let mut doc = Document::new();
    doc.set_url("https://example.com/base/page?old=1");
    let lines = run(
        &mut rt,
        &mut doc,
        r#"
        var u = new URL('/a/b?x=1&y=2#frag', 'https://example.com/base/');
        console.log(u.href);
        console.log(u.origin, u.protocol, u.hostname, u.pathname, u.search, u.hash);
        u.searchParams.set('x', '9');
        u.searchParams.append('z', 'a b');
        console.log(u.href, u.searchParams.get('x'), u.searchParams.getAll('y').join(','));
        var p = new URLSearchParams('a=1&b=two+words');
        console.log(p.get('a'), p.get('b'), p.has('c'), p.toString());
        p.set('a', '3');
        p.delete('b');
        console.log(p.toString(), p.size);
        console.log(encodeURIComponent('a b&c'), decodeURIComponent('a%20b%26c'));
        console.log(location.pathname, location.search);
        location.hash = '#section';
        console.log(location.href);
        "#,
    );
    assert_eq!(
        lines,
        vec![
            "https://example.com/a/b?x=1&y=2#frag",
            "https://example.com https: example.com /a/b ?x=1&y=2 #frag",
            "https://example.com/a/b?x=9&y=2&z=a+b#frag 9 2",
            "1 two words false a=1&b=two+words",
            "a=3 1",
            "a%20b%26c a b&c",
            "/base/page ?old=1",
            "https://example.com/base/page?old=1#section",
        ]
    );
}

#[test]
fn should_fetch_through_host_and_resolve_promises() {
    let (mut rt, requests) = runtime_with_host();
    let mut doc = Document::new();
    doc.set_url("https://example.com/page");
    let lines = run(
        &mut rt,
        &mut doc,
        r#"
        fetch('/data.json').then(function (response) {
            console.log(response.ok, response.status, response.url);
            return response.json();
        }).then(function (data) {
            console.log('value', data.value);
        });
        "#,
    );
    assert_eq!(
        lines,
        vec!["true 200 https://example.com/data.json", "value 42"]
    );
    let recorded = requests.borrow();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].method, "GET");
    assert_eq!(recorded[0].url, "https://example.com/data.json");
}

#[test]
fn should_reject_fetch_when_host_blocks_request() {
    let (mut rt, _requests) = runtime_with_host();
    let mut doc = Document::new();
    doc.set_url("https://example.com/page");
    let lines = run(
        &mut rt,
        &mut doc,
        r#"
        fetch('/blocked').then(function () {
            console.log('unexpected');
        }, function (error) {
            console.log('rejected', error.name);
        });
        "#,
    );
    assert_eq!(lines, vec!["rejected TypeError"]);
}

#[test]
fn should_support_xmlhttprequest_async_and_sync() {
    let (mut rt, _requests) = runtime_with_host();
    let mut doc = Document::new();
    doc.set_url("https://example.com/page");
    let lines = run(
        &mut rt,
        &mut doc,
        r#"
        var xhr = new XMLHttpRequest();
        xhr.open('GET', '/xhr');
        xhr.onload = function () {
            console.log('async', xhr.status, xhr.responseText);
        };
        xhr.send();
        var sync = new XMLHttpRequest();
        sync.open('GET', '/xhr', false);
        sync.send();
        console.log('sync', sync.status, sync.responseText);
        "#,
    );
    assert_eq!(lines, vec!["sync 200 xhr-body", "async 200 xhr-body"]);
}

#[test]
fn should_run_and_clear_set_interval() {
    let mut rt = Runtime::new();
    let mut doc = Document::new();
    let lines = run(
        &mut rt,
        &mut doc,
        r#"
        var n = 0;
        var id = setInterval(function () {
            n++;
            console.log('tick', n);
            if (n === 3) clearInterval(id);
        }, 10);
        "#,
    );
    assert_eq!(lines, vec!["tick 1", "tick 2", "tick 3"]);
    assert_eq!(rt.pending_timer_count(), 0);
}
