//! Phase 14 end-to-end tests: script-driven fetch into the DOM, click-driven
//! page updates, and basic form input/submit behavior. All network traffic
//! goes to local test servers only.

mod support;

use std::time::Duration;

use support::{TestServer, reply};
use vanta::browser::{BrowserConfig, BrowserSession};
use vanta::dom::{Document, NodeId};
use vanta::loader::PageLoader;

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
fn page_script_fetches_json_and_inserts_dom_nodes() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Fetch</title></head><body>
            <div id="out">placeholder</div>
            <script>
            fetch('/api/data')
              .then(function (response) { return response.json(); })
              .then(function (data) {
                var out = document.getElementById('out');
                out.innerHTML = '<strong class="loaded">' + data.message + '</strong>' +
                  '<span class="count">items:' + data.items.length + '</span>';
              });
            </script></body></html>"#,
        ),
        "/api/data" => reply(
            200,
            &[("Content-Type", "application/json")],
            br#"{"message":"hello-from-api","items":[1,2,3]}"#,
        ),
        _ => reply(404, &[], b"missing"),
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&server.url("/page")).expect("load");
    assert!(loaded.errors.is_empty(), "errors: {:?}", loaded.errors);
    let document = &loaded.document;
    let out = element_by_id(document, "out");
    assert_eq!(
        document.text_content(out).expect("text"),
        Some("hello-from-apiitems:3".to_string())
    );
    assert_eq!(
        document.get_attribute(out, "id").ok().flatten().as_deref(),
        Some("out")
    );
    let root = document.document_element().expect("root");
    let strong = document
        .descendants(root)
        .find(|node| {
            document
                .get_attribute(*node, "class")
                .ok()
                .flatten()
                .as_deref()
                == Some("loaded")
        })
        .expect("strong.loaded inserted by innerHTML");
    assert_eq!(
        document.text_content(strong).expect("strong text"),
        Some("hello-from-api".to_string())
    );
    assert!(
        server
            .requests()
            .iter()
            .any(|request| request.target == "/api/data"),
        "fetch should hit the local API route"
    );
}

#[test]
fn click_updates_page_text_and_class_list() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Click</title></head><body>
            <button id="btn" type="button">Change</button>
            <p id="out">before</p>
            <script>
            document.getElementById('btn').addEventListener('click', function () {
              var out = document.getElementById('out');
              out.textContent = 'clicked';
              out.classList.add('done');
              out.dataset.state = 'updated';
            });
            </script></body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    });
    let mut session = open(&server, "/page");
    {
        let document = &session.active_page().expect("page").loaded.document;
        let out = element_by_id(document, "out");
        assert_eq!(
            document.text_content(out).expect("text"),
            Some("before".to_string())
        );
    }
    let button = element_by_id(&session.active_page().expect("page").loaded.document, "btn");
    click_node(&mut session, button);
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle"
    );
    let document = &session.active_page().expect("page").loaded.document;
    let out = element_by_id(document, "out");
    assert_eq!(
        document.text_content(out).expect("text"),
        Some("clicked".to_string())
    );
    assert_eq!(
        document
            .get_attribute(out, "class")
            .ok()
            .flatten()
            .as_deref(),
        Some("done")
    );
    assert_eq!(
        document
            .get_attribute(out, "data-state")
            .ok()
            .flatten()
            .as_deref(),
        Some("updated")
    );
}

#[test]
fn typing_and_submitting_a_search_form_updates_the_page() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Search</title></head><body>
            <form id="search" action="/search" method="get">
              <input id="q" name="q" type="text">
              <button id="go" type="submit">Search</button>
            </form>
            <p id="result">idle</p>
            <script>
            document.getElementById('search').addEventListener('submit', function (event) {
              event.preventDefault();
              document.getElementById('result').textContent =
                'query:' + document.getElementById('q').value;
            });
            </script></body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    });
    let mut session = open(&server, "/page");
    let input = element_by_id(&session.active_page().expect("page").loaded.document, "q");
    click_node(&mut session, input);
    assert!(session.text_input("rust"), "typing should be handled");
    {
        let document = &session.active_page().expect("page").loaded.document;
        let input = element_by_id(document, "q");
        assert_eq!(
            document.get_attribute(input, "value").ok().flatten(),
            None,
            "typing should not rewrite the value attribute"
        );
    }
    let button = element_by_id(&session.active_page().expect("page").loaded.document, "go");
    click_node(&mut session, button);
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle"
    );
    let value = {
        let page = session.active_page_mut().expect("page");
        let document = &page.loaded.document;
        let result = element_by_id(document, "result");
        assert_eq!(
            document.text_content(result).expect("result text"),
            Some("query:rust".to_string())
        );
        page.loaded
            .runtime
            .control_value(document, input)
            .expect("input value")
    };
    assert_eq!(value, "rust");
}
