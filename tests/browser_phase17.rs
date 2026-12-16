//! Phase 17 browser tests: form POST submission and real scrollIntoView.

mod support;

use std::time::Duration;

use support::{TestServer, reply};
use vanta::browser::{BrowserConfig, BrowserSession};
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
fn should_submit_form_post_as_urlencoded_body_and_navigate() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/form" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Post Form</title></head><body>
            <form id="f" action="/result" method="post">
              <input id="q" name="q" type="text" value="rust lang">
              <input id="flag" name="flag" type="checkbox" value="yes" checked>
              <button id="go" type="submit">Send</button>
            </form>
            </body></html>"#,
        ),
        "/result" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Posted</title></head><body><p id="done">received</p></body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    }
    });

    let mut session = open(&server, "/form");
    let input = element_by_id(&session.active_page().expect("page").loaded.document, "q");
    click_node(&mut session, input);
    let go = element_by_id(&session.active_page().expect("page").loaded.document, "go");
    click_node(&mut session, go);
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle after POST navigation"
    );
    assert_eq!(
        session.active_tab().loaded_url(),
        Some(server.url("/result").as_str())
    );
    let page = session.active_page().expect("result page");
    assert_eq!(page.loaded.document.title(), "Posted");
    let done = element_by_id(&page.loaded.document, "done");
    assert_eq!(
        page.loaded.document.text_content(done).unwrap().as_deref(),
        Some("received")
    );
    let post = server
        .requests()
        .into_iter()
        .find(|request| request.method == "POST" && request.target == "/result")
        .expect("POST request to /result");
    assert_eq!(
        post.header("Content-Type"),
        Some("application/x-www-form-urlencoded"),
        "POST must use urlencoded content type"
    );
    assert_eq!(
        String::from_utf8(post.body).expect("utf8 body"),
        "q=rust+lang&flag=yes"
    );
}

#[test]
fn should_scroll_document_and_nested_scroll_container_for_scroll_into_view() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/tall" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Tall</title>
            <style>body { margin: 0; } #spacer { height: 1400px; }</style></head>
            <body><div id="spacer"></div><div id="target" style="height: 20px">Target</div>
            <script>document.getElementById('target').scrollIntoView();</script>
            </body></html>"#,
        ),
        "/nested" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Nested</title>
            <style>body { margin: 0; } #scroller { height: 80px; overflow: scroll; }
            #inner { height: 800px; } #target { height: 20px; margin-top: 500px; }</style></head>
            <body><div id="scroller"><div id="inner"></div><div id="target">Target</div></div>
            <script>document.getElementById('target').scrollIntoView();</script>
            </body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    });

    let session = open(&server, "/tall");
    let page = session.active_page().expect("tall page");
    assert!(
        page.scroll_y > 0.0,
        "document scrollIntoView should move the viewport, got {}",
        page.scroll_y
    );

    let session = open(&server, "/nested");
    let page = session.active_page().expect("nested page");
    let tree = page.layout.as_ref().expect("layout tree");
    let scroller = element_by_id(&page.loaded.document, "scroller");
    let scroller_box = tree.box_for_node(scroller).expect("scroller layout box");
    assert!(
        scroller_box.scroll_offset.y > 0.0,
        "scrollIntoView should scroll the nearest scroll container, got {}",
        scroller_box.scroll_offset.y
    );
}
