//! Phase 15 browser interaction tests: form GET navigation, checkbox/radio
//! defaults, host event fields, and key submit.

mod support;

use std::time::Duration;

use support::{TestServer, reply};
use vanta::browser::{BrowserConfig, BrowserSession, KeyModifiers};
use vanta::dom::{Document, NodeId};

fn config_with(start_url: String) -> BrowserConfig {
    BrowserConfig {
        width: 800,
        height: 600,
        render_scale: 1.0,
        start_url: Some(start_url),
        profile_path: None,
        restore_session: false,
    }
}

fn open(server: &TestServer, path: &str) -> BrowserSession {
    let mut session = BrowserSession::new(config_with(server.url(path)));
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle"
    );
    session
}

fn element_by_id(document: &Document, id: &str) -> NodeId {
    let root = document.document_element().expect("document element");
    document
        .descendants(root)
        .find(|node| {
            document
                .get_attribute(*node, "id")
                .ok()
                .flatten()
                .is_some_and(|value| value == id)
        })
        .expect("element with id")
}

fn click_node(session: &mut BrowserSession, node: NodeId) {
    let (x, y) = {
        let page = session.active_page().expect("page");
        let tree = page.layout.as_ref().expect("layout");
        let layout_box = tree.box_for_node(node).expect("layout box");
        let content = session.layout().content;
        (
            content.x + layout_box.border_box.x + layout_box.border_box.width * 0.5,
            content.y + layout_box.border_box.y + layout_box.border_box.height * 0.5,
        )
    };
    assert!(session.click(x, y), "click should be handled");
}

#[test]
fn should_navigate_to_form_get_action_and_respect_prevent_default() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/form" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Form</title></head><body>
            <form id="f" action="/search" method="get">
              <input id="q" name="q" type="text">
              <input id="flag" name="flag" type="checkbox" value="yes" checked>
              <button id="go" type="submit">Go</button>
            </form>
            <script>
            var f = document.getElementById('f');
            var mode = 'navigate';
            window.allowNavigate = function () { mode = 'navigate'; };
            f.addEventListener('submit', function (event) {
              if (mode === 'cancel') { event.preventDefault(); document.title = 'canceled'; }
            });
            </script></body></html>"#,
        ),
        "/cancel" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Cancelable</title></head><body>
            <form id="f" action="/search" method="get">
              <input id="q" name="q" type="text" value="keep">
              <button id="go" type="submit">Go</button>
            </form>
            <script>
            document.getElementById('f').addEventListener('submit', function (event) {
              event.preventDefault();
              document.getElementById('q').value = 'canceled';
            });
            </script></body></html>"#,
        ),
        target if target.starts_with("/search") => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Search</title></head><body><p id="result">results</p></body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    }
    });

    let mut session = open(&server, "/cancel");
    let input = element_by_id(&session.active_page().expect("page").loaded.document, "q");
    click_node(&mut session, input);
    let go = element_by_id(&session.active_page().expect("page").loaded.document, "go");
    click_node(&mut session, go);
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle"
    );
    assert_eq!(
        session.active_tab().loaded_url(),
        Some(server.url("/cancel").as_str())
    );
    let value = {
        let page = session.active_page_mut().expect("page");
        page.loaded
            .runtime
            .control_value(&page.loaded.document, input)
            .expect("input value")
    };
    assert_eq!(value, "canceled");

    let mut session = open(&server, "/form");
    let q = element_by_id(&session.active_page().expect("page").loaded.document, "q");
    click_node(&mut session, q);
    assert!(session.text_input("rust lang"), "typing should be handled");
    let go = element_by_id(&session.active_page().expect("page").loaded.document, "go");
    click_node(&mut session, go);
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle after navigation"
    );
    assert_eq!(
        session.active_tab().loaded_url(),
        Some(server.url("/search?q=rust+lang&flag=yes").as_str())
    );
    assert!(
        server
            .requests()
            .iter()
            .any(|request| request.target == "/search?q=rust+lang&flag=yes"),
        "form GET request should carry query values"
    );
}

#[test]
fn should_toggle_checkbox_on_click_and_expose_host_event_fields() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/events" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Events</title></head><body>
            <input id="c" type="checkbox">
            <button id="btn" type="button">B</button>
            <script>
            var c = document.getElementById('c');
            c.addEventListener('change', function () {
              console.log('changed:' + c.checked);
            });
            document.getElementById('btn').addEventListener('click', function (event) {
              console.log('click:' + event.type + ':' + event.button + ':' + event.buttons + ':' + (event.clientX >= 0) + ':' + (event.clientY >= 0));
            });
            </script></body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut session = open(&server, "/events");
    let checkbox = element_by_id(&session.active_page().expect("page").loaded.document, "c");
    click_node(&mut session, checkbox);
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle"
    );
    {
        let page = session.active_page_mut().expect("page");
        assert!(
            page.loaded
                .runtime
                .control_checked(&page.loaded.document, checkbox),
            "checkbox should be checked after click"
        );
    }
    let button = element_by_id(&session.active_page().expect("page").loaded.document, "btn");
    click_node(&mut session, button);
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle"
    );
    let console = session.active_page().expect("page").loaded.console_text();
    assert!(console.contains("changed:true"), "console: {console}");
    assert!(
        console.contains("click:click:0:0:true:true"),
        "console: {console}"
    );
}

#[test]
fn should_expose_keyboard_event_fields_and_submit_on_enter() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/keys" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Keys</title></head><body>
            <form action="/result" method="get">
              <input id="q" name="q" type="text">
            </form>
            <script>
            var q = document.getElementById('q');
            q.addEventListener('keydown', function (event) {
              if (event.key !== 'Enter') {
                console.log('key:' + event.key + ':' + event.code + ':' + event.ctrlKey + ':' + event.shiftKey + ':' + event.type);
              }
            });
            </script></body></html>"#,
        ),
        target if target.starts_with("/result") => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Result</title></head><body><p id="result">done</p></body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut session = open(&server, "/keys");
    let q = element_by_id(&session.active_page().expect("page").loaded.document, "q");
    click_node(&mut session, q);
    assert!(session.text_input("abc"));
    assert!(session.key_down(
        "b",
        KeyModifiers {
            control: true,
            shift: true,
            ..KeyModifiers::default()
        }
    ));
    let console = session.active_page().expect("page").loaded.console_text();
    assert!(
        console.contains("key:b:b:true:true:keydown"),
        "console: {console}"
    );
    assert!(session.key_down("Enter", KeyModifiers::default()));
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle after Enter submit"
    );
    assert_eq!(
        session.active_tab().loaded_url(),
        Some(server.url("/result?q=abc").as_str())
    );
}
