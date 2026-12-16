//! Phase 8 browser shell, navigation, event, persistence, and rendering tests.
//! All network traffic goes to local test servers only.

mod support;

use std::cell::RefCell;
use std::io::Write;
use std::net::TcpListener;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use support::{TestServer, reply};
use vanta::browser::{BrowserConfig, BrowserSession, KeyModifiers, TOP_CHROME_HEIGHT};
use vanta::dom::{AddEventListenerOptions, Event, NodeId};
use vanta::html::parse_document;
use vanta::js::{HostEventInit, Runtime};
use vanta::network::ErrorClass;
use vanta::renderer::DrawCommand;

fn config_with(start_url: Option<String>, width: u32, height: u32) -> BrowserConfig {
    BrowserConfig {
        width,
        height,
        render_scale: 1.0,
        start_url,
        profile_path: None,
        restore_session: false,
    }
}

fn open(server: &TestServer, path: &str) -> BrowserSession {
    let mut session = BrowserSession::new(config_with(Some(server.url(path)), 800, 600));
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle"
    );
    session
}

fn element_by_id(document: &vanta::dom::Document, id: &str) -> NodeId {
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

fn box_center(session: &BrowserSession, node: NodeId) -> (f32, f32) {
    let page = session.active_page().expect("page");
    let tree = page.layout.as_ref().expect("layout");
    let layout_box = tree.box_for_node(node).expect("layout box for node");
    let content = session.layout().content;
    (
        content.x + layout_box.border_box.x + layout_box.border_box.width * 0.5,
        content.y + layout_box.border_box.y + layout_box.border_box.height * 0.5,
    )
}

fn frame_texts(session: &mut BrowserSession) -> Vec<String> {
    session
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::TextRun { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn temp_profile(name: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!(
            "vanta-phase8-browser-{}-{}-{}",
            std::process::id(),
            name,
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ))
        .join("profile.sqlite3")
}

const BASIC_STYLE: &str = "html, body { margin: 0; padding: 0; } body { background-color: #ffffff; } #red { height: 40px; background-color: #ff0000; } #tall { height: 2000px; background-color: #0000ff; }";

#[test]
fn headless_navigation_renders_chrome_and_page_pixels() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><title>Smoke Page</title>
            <link rel="stylesheet" href="/style.css"></head>
            <body><div id="red">Hello</div><p id="out">before</p>
            <script>document.getElementById('out').textContent = 'after'; console.log('script-ok');</script>
            </body></html>"#,
        ),
        "/style.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            BASIC_STYLE.as_bytes(),
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut session = open(&server, "/page");
    assert_eq!(
        session.active_tab().url(),
        Some(server.url("/page").as_str())
    );
    assert_eq!(session.active_tab().title(), "Smoke Page");
    assert_eq!(session.tab_count(), 1);
    let page = session.active_page().expect("loaded page");
    assert!(page.loaded.console_text().contains("script-ok"));
    let out = element_by_id(&page.loaded.document, "out");
    assert_eq!(
        page.loaded
            .document
            .text_content(out)
            .expect("text")
            .as_deref(),
        Some("after")
    );
    let tree = page.layout.as_ref().expect("layout tree");
    assert!(tree.box_for_node(out).is_some());
    assert!(page.rebuild_error.is_none(), "{:?}", page.rebuild_error);

    let report = session.render_headless().expect("render");
    assert!(report.painted);
    assert!(report.full);
    assert_eq!(report.width, 800);
    assert_eq!(report.height, 600);
    let canvas = session.canvas().expect("canvas");
    assert_eq!(canvas.pixel(0, 0), Some([28, 31, 36, 255]));
    let content = session.layout().content;
    assert_eq!(
        canvas.pixel((content.x + 20.0) as u32, (content.y + 10.0) as u32),
        Some([255, 0, 0, 255]),
        "page background box should paint red at the top of the page"
    );
    assert_eq!(
        canvas.pixel((content.x + 20.0) as u32, (content.bottom() - 5.0) as u32),
        Some([255, 255, 255, 255])
    );
    let address = session.layout().address;
    assert_eq!(
        canvas.pixel(
            (address.right() - 6.0) as u32,
            (address.y + address.height * 0.5) as u32
        ),
        Some([248, 249, 251, 255])
    );
    let texts = frame_texts(&mut session);
    assert!(texts.iter().any(|text| text == "Smoke Page"));
    assert!(texts.iter().any(|text| text.contains("/page")));
    let second = session.render_headless().expect("second render");
    assert!(!second.painted);
    assert_eq!(second.damage_rects, 0);
}

#[test]
fn host_dispatch_unifies_rust_dom_and_js_listeners() {
    let parsed = parse_document(
        r#"<!doctype html><html><body><div id="parent"><button id="child">Go</button></div></body></html>"#,
    );
    let mut doc = parsed.document;
    let mut rt = Runtime::new();
    rt.run_script(
        &mut doc,
        r#"
        var log = [];
        var child = document.getElementById("child");
        child.addEventListener("click", function (e) {
            console.log("js-target", e.type, e.target.id, e.eventPhase, e.clientX, e.clientY);
        });
        document.getElementById("parent").addEventListener("click", function (e) {
            log.push("js-parent:" + e.defaultPrevented);
            console.log("js-parent", e.defaultPrevented);
        });
        "#,
        "listeners.js",
    )
    .expect("script");
    let child = element_by_id(&doc, "child");
    let parent = element_by_id(&doc, "parent");
    let rust_log = Rc::new(RefCell::new(Vec::<String>::new()));
    let target_log = Rc::clone(&rust_log);
    doc.add_event_listener(
        child,
        "click",
        AddEventListenerOptions::default(),
        move |event: &mut Event| {
            target_log.borrow_mut().push(format!(
                "rust-target:{}:{}:{:?}",
                event.event_type(),
                event.event_phase_value(),
                event.target()
            ));
        },
    )
    .expect("listener");
    let parent_log = Rc::clone(&rust_log);
    doc.add_event_listener(
        parent,
        "click",
        AddEventListenerOptions::default(),
        move |_event: &mut Event| {
            parent_log.borrow_mut().push("rust-parent".to_string());
        },
    )
    .expect("listener");
    let not_canceled = rt
        .dispatch_host_event(
            &mut doc,
            child,
            &HostEventInit::new("click", true, true).with_pointer(12.0, 34.0),
        )
        .expect("dispatch");
    assert!(not_canceled);
    let log = rust_log.borrow().clone();
    assert_eq!(log.len(), 2, "rust listeners: {log:?}");
    assert!(log[0].starts_with("rust-target:click:2:Some("));
    assert_eq!(log[1], "rust-parent");
    let lines: Vec<String> = rt.console_output().lines().map(str::to_string).collect();
    assert_eq!(lines[0], "js-target click child 2 12 34");
    assert_eq!(lines[1], "js-parent false");
    assert_eq!(lines.len(), 2);

    // Cancellation in a Rust listener reaches JavaScript listeners and
    // prevents default in the host return value.
    let cancel_log = Rc::new(RefCell::new(Vec::<String>::new()));
    let cancel_clone = Rc::clone(&cancel_log);
    let cancel_id = doc
        .add_event_listener(
            child,
            "click",
            AddEventListenerOptions::capture(),
            move |event: &mut Event| {
                cancel_clone.borrow_mut().push("cancel".into());
                event.prevent_default();
            },
        )
        .expect("listener");
    let not_canceled = rt
        .dispatch_host_event(
            &mut doc,
            child,
            &HostEventInit::new("click", true, true).with_pointer(1.0, 2.0),
        )
        .expect("dispatch");
    assert!(!not_canceled);
    assert_eq!(cancel_log.borrow().len(), 1);
    let lines: Vec<String> = rt.console_output().lines().map(str::to_string).collect();
    assert!(lines[3] == "js-parent true", "lines: {lines:?}");
    doc.remove_event_listener(child, "click", cancel_id)
        .expect("remove cancel listener");

    // stopPropagation in JavaScript prevents later Rust parent listeners.
    rt.run_script(
        &mut doc,
        r#"document.getElementById("child").addEventListener("click", function (e) { e.stopPropagation(); });"#,
        "stop.js",
    )
    .expect("stop script");
    let before = rust_log.borrow().len();
    let not_canceled = rt
        .dispatch_host_event(&mut doc, child, &HostEventInit::new("click", true, true))
        .expect("dispatch");
    assert!(not_canceled);
    let log = rust_log.borrow().clone();
    assert_eq!(
        log.len(),
        before + 1,
        "parent must not run after JS stop: {log:?}"
    );
}

#[test]
fn window_click_reaches_page_scripts_rust_listeners_and_text_input() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/events" => reply(
            200,
            &[("Content-Type", "text/html")],
            br#"<!doctype html><html><head><title>Events</title><style>
            html, body { margin: 0; padding: 0; }
            #btn { display: block; margin: 0; padding: 0; border: 0; width: 160px; height: 48px; background-color: #00ff00; }
            #field { display: block; margin: 0; padding: 0; border: 0; width: 160px; height: 32px; }
            </style></head><body><button id="btn">Go</button><input id="field">
            <script>
            document.getElementById("btn").addEventListener("click", function (e) {
                console.log("js-click", e.type, e.target.id, e.eventPhase, Math.round(e.clientX), Math.round(e.clientY));
            });
            document.addEventListener("click", function (e) {
                console.log("doc-click", e.target.id);
            });
            document.getElementById("field").addEventListener("input", function (e) {
                console.log("input-event", e.data, e.target.id);
            });
            </script></body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut session = open(&server, "/events");
    let button = element_by_id(&session.active_page().expect("page").loaded.document, "btn");
    let rust_log = Rc::new(RefCell::new(Vec::<String>::new()));
    {
        let page = session.active_page_mut().expect("page mut");
        let log = Rc::clone(&rust_log);
        page.loaded
            .document
            .add_event_listener(
                button,
                "click",
                AddEventListenerOptions::default(),
                move |event| {
                    log.borrow_mut()
                        .push(format!("rust-click:{}", event.event_phase_value()));
                },
            )
            .expect("rust listener");
    }
    let (x, y) = box_center(&session, button);
    assert!(session.click(x, y));
    let log = rust_log.borrow().clone();
    assert_eq!(log, vec!["rust-click:2".to_string()]);
    let console = session.active_page().expect("page").loaded.console_text();
    assert!(
        console.contains("js-click click btn 2"),
        "console: {console}"
    );
    assert!(console.contains("doc-click btn"), "console: {console}");

    let field = element_by_id(
        &session.active_page().expect("page").loaded.document,
        "field",
    );
    let (fx, fy) = box_center(&session, field);
    session.click(fx, fy);
    assert!(
        session.active_page().expect("page").focused.is_some(),
        "clicking the input should focus it"
    );
    assert!(session.text_input("abc"));
    let console = session.active_page().expect("page").loaded.console_text();
    assert!(
        console.contains("input-event abc field"),
        "console: {console}"
    );
}

#[test]
fn link_click_navigates_and_back_forward_reload_work() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/home" => reply(
            200,
            &[("Content-Type", "text/html")],
            br#"<!doctype html><html><head><title>Home</title><style>
            html, body { margin: 0; padding: 0; }
            #link { display: block; width: 180px; height: 40px; background-color: #00aa00; }
            </style></head><body><a id="link" href="/next">Next page</a></body></html>"#,
        ),
        "/next" => reply(
            200,
            &[("Content-Type", "text/html")],
            br#"<!doctype html><html><head><title>Next Page</title><style>html, body { margin: 0; padding: 0; } body { background-color: #ffffff; }</style></head><body><p id="next">Second</p></body></html>"#,
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut session = open(&server, "/home");
    let link = element_by_id(
        &session.active_page().expect("page").loaded.document,
        "link",
    );
    let (x, y) = box_center(&session, link);
    assert!(session.click(x, y));
    assert!(session.is_loading());
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    assert_eq!(
        session.active_tab().url(),
        Some(server.url("/next").as_str())
    );
    assert_eq!(session.active_tab().title(), "Next Page");
    assert_eq!(session.active_tab().history().len(), 2);
    assert_eq!(session.active_tab().history_index(), 1);
    let page = session.active_page().expect("next page");
    let next = element_by_id(&page.loaded.document, "next");
    assert_eq!(
        page.loaded
            .document
            .text_content(next)
            .expect("text")
            .as_deref(),
        Some("Second")
    );

    let layout = session.layout().clone();
    let back_x = layout.back.x + layout.back.width * 0.5;
    let back_y = layout.back.y + layout.back.height * 0.5;
    assert!(session.click(back_x, back_y));
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    assert_eq!(
        session.active_tab().url(),
        Some(server.url("/home").as_str())
    );
    assert_eq!(session.active_tab().title(), "Home");
    assert_eq!(session.active_tab().history_index(), 0);

    let layout = session.layout().clone();
    let forward_x = layout.forward.x + layout.forward.width * 0.5;
    let forward_y = layout.forward.y + layout.forward.height * 0.5;
    assert!(session.click(forward_x, forward_y));
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    assert_eq!(
        session.active_tab().url(),
        Some(server.url("/next").as_str())
    );

    let next_requests_before = server
        .requests()
        .iter()
        .filter(|request| request.target == "/next")
        .count();
    let layout = session.layout().clone();
    let reload_x = layout.reload.x + layout.reload.width * 0.5;
    let reload_y = layout.reload.y + layout.reload.height * 0.5;
    assert!(session.click(reload_x, reload_y));
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    let next_requests_after = server
        .requests()
        .iter()
        .filter(|request| request.target == "/next")
        .count();
    assert_eq!(next_requests_after, next_requests_before + 1);
    assert_eq!(session.active_tab().history().len(), 2);
}

#[test]
fn canceled_link_click_does_not_navigate() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/cancel" => reply(
            200,
            &[("Content-Type", "text/html")],
            br#"<!doctype html><html><head><title>Cancel</title><style>
            html, body { margin: 0; padding: 0; }
            #link { display: block; width: 180px; height: 40px; background-color: #00aa00; }
            </style></head><body><a id="link" href="/blocked">No</a>
            <script>document.getElementById("link").addEventListener("click", function (e) {
                e.preventDefault(); console.log("canceled", e.defaultPrevented);
            });</script></body></html>"#,
        ),
        "/blocked" => reply(
            200,
            &[("Content-Type", "text/html")],
            b"<html><body>blocked</body></html>",
        ),
        _ => reply(404, &[], b"missing"),
    });
    let mut session = open(&server, "/cancel");
    let link = element_by_id(
        &session.active_page().expect("page").loaded.document,
        "link",
    );
    let (x, y) = box_center(&session, link);
    session.click(x, y);
    assert!(!session.is_loading());
    assert!(
        session.wait_until_idle(Duration::from_millis(50)),
        "no request should be pending"
    );
    assert_eq!(
        session.active_tab().url(),
        Some(server.url("/cancel").as_str())
    );
    assert!(
        server
            .requests()
            .iter()
            .all(|request| request.target != "/blocked"),
        "canceled link must not request target"
    );
    let console = session.active_page().expect("page").loaded.console_text();
    assert!(console.contains("canceled true"), "console: {console}");
}

#[test]
fn address_bar_tabs_loading_indicator_and_invalid_url_error() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/one" => reply(
            200,
            &[("Content-Type", "text/html")],
            br#"<!doctype html><html><head><title>One</title><style>html, body { margin: 0; padding: 0; }</style></head><body><p id="one">First page</p></body></html>"#,
        ),
        "/two" => reply(
            200,
            &[("Content-Type", "text/html")],
            br#"<!doctype html><html><head><title>Two</title><style>html, body { margin: 0; padding: 0; }</style></head><body><p id="two">Second page</p></body></html>"#,
        ),
        "/slow" => {
            std::thread::sleep(Duration::from_millis(150));
            reply(
                200,
                &[("Content-Type", "text/html")],
                br#"<!doctype html><html><head><title>Slow</title></head><body><p>slow</p></body></html>"#,
            )
        }
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut session = open(&server, "/one");
    assert_eq!(session.active_tab().title(), "One");

    // New tab via the tab-strip button.
    let layout = session.layout().clone();
    let new_tab_x = layout.new_tab.x + layout.new_tab.width * 0.5;
    let new_tab_y = layout.new_tab.y + layout.new_tab.height * 0.5;
    session.click(new_tab_x, new_tab_y);
    assert_eq!(session.tab_count(), 2);
    assert_eq!(session.active_tab_index(), 1);
    assert_eq!(session.address_text(), "");

    // Edit address bar via window click + text input + Enter.
    let layout = session.layout().clone();
    let address_x = layout.address.x + layout.address.width * 0.5;
    let address_y = layout.address.y + layout.address.height * 0.5;
    session.click(address_x, address_y);
    assert!(session.address_text().is_empty());
    let two_url = server.url("/two");
    assert!(session.text_input(&two_url));
    assert_eq!(session.address_text(), two_url);
    assert!(session.key_down("Enter", KeyModifiers::default()));
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    assert_eq!(session.active_tab().title(), "Two");
    assert_eq!(session.active_tab().url(), Some(two_url.as_str()));

    // Switch tabs through the tab strip and close the active tab.
    let layout = session.layout().clone();
    let tab0_x = layout.tabs[0].x + layout.tabs[0].width * 0.5;
    let tab_y = layout.tabs[0].y + layout.tabs[0].height * 0.5;
    session.click(tab0_x, tab_y);
    assert_eq!(session.active_tab_index(), 0);
    assert_eq!(session.active_tab().title(), "One");
    let layout = session.layout().clone();
    let tab1_x = layout.tabs[1].x + layout.tabs[1].width * 0.5;
    session.click(tab1_x, tab_y);
    assert_eq!(session.active_tab_index(), 1);
    let layout = session.layout().clone();
    let close = layout.tab_closes[1];
    session.click(close.x + close.width * 0.5, close.y + close.height * 0.5);
    assert_eq!(session.tab_count(), 1);
    assert_eq!(session.active_tab_index(), 0);
    assert_eq!(session.active_tab().title(), "One");

    // Loading indicator is painted while a slow request is pending.
    assert!(session.open_url(&server.url("/slow")));
    assert!(session.is_loading());
    let report = session.render_headless().expect("render loading");
    assert!(report.painted);
    let canvas = session.canvas().expect("canvas");
    let width = session.layout().width as u32;
    assert_eq!(
        canvas.pixel(width / 2, (TOP_CHROME_HEIGHT - 2.0) as u32),
        Some([92, 157, 255, 255]),
        "loading bar should paint at the bottom of the toolbar"
    );
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    assert_eq!(session.active_tab().title(), "Slow");

    // Invalid address shows a typed error page.
    assert!(!session.open_url("not a url"));
    let error = session.active_tab().error().expect("error page");
    assert!(matches!(
        error,
        vanta::browser::LoadError::InvalidUrl { .. }
    ));
    assert_eq!(error.heading(), "This address is not valid");
    let texts = frame_texts(&mut session);
    assert!(texts.iter().any(|text| text == "This address is not valid"));
    let report = session.render_headless().expect("render error page");
    assert!(report.painted);
    let content = session.layout().content;
    let canvas = session.canvas().expect("canvas");
    assert_eq!(
        canvas.pixel(
            (content.right() - 10.0) as u32,
            (content.bottom() - 10.0) as u32
        ),
        Some([255, 255, 255, 255])
    );
}

#[test]
fn failed_network_and_tls_loads_show_plain_error_pages() {
    // Closed port: bind then drop to get a connection-refused address.
    let closed = TcpListener::bind("127.0.0.1:0").expect("bind");
    let closed_addr = closed.local_addr().expect("addr");
    drop(closed);
    let url = format!("http://{closed_addr}/nope");
    let mut session = BrowserSession::new(config_with(Some(url.clone()), 800, 600));
    assert!(session.wait_until_idle(Duration::from_secs(10)));
    let error = session.active_tab().error().expect("network error page");
    assert!(matches!(error, vanta::browser::LoadError::Network { .. }));
    assert_eq!(error.heading(), "This site cannot be reached");
    let detail = error.to_string();
    assert!(detail.contains("connection"), "detail: {detail}");
    let texts = frame_texts(&mut session);
    assert!(
        texts
            .iter()
            .any(|text| text == "This site cannot be reached")
    );
    assert!(
        texts.iter().any(|text| text.contains("connection")),
        "texts: {texts:?}"
    );
    let report = session.render_headless().expect("render network error");
    assert!(report.painted);
    let content = session.layout().content;
    let canvas = session.canvas().expect("canvas");
    assert_eq!(
        canvas.pixel(
            (content.right() - 10.0) as u32,
            (content.bottom() - 10.0) as u32
        ),
        Some([255, 255, 255, 255])
    );

    // TLS failure: plaintext HTTP response on an https URL fails the handshake.
    let tls_listener = TcpListener::bind("127.0.0.1:0").expect("bind tls fake");
    let tls_addr = tls_listener.local_addr().expect("tls addr");
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = tls_listener.accept() {
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi");
            let _ = stream.flush();
        }
    });
    let tls_url = format!("https://{tls_addr}/");
    let mut tls_session = BrowserSession::new(config_with(Some(tls_url), 800, 600));
    assert!(tls_session.wait_until_idle(Duration::from_secs(10)));
    let error = tls_session.active_tab().error().expect("TLS error page");
    match error {
        vanta::browser::LoadError::Network { error, .. } => {
            assert_eq!(
                error.class(),
                ErrorClass::Tls,
                "expected TLS failure class, got {:?}: {error}",
                error.class()
            );
        }
        other => panic!("expected network TLS error, got {other:?}"),
    }
    assert_eq!(error.heading(), "Secure connection failed");
    let detail = error.to_string();
    assert!(detail.contains("TLS"), "detail: {detail}");
    let texts = frame_texts(&mut tls_session);
    assert!(texts.iter().any(|text| text == "Secure connection failed"));
    assert!(texts.iter().any(|text| text.contains("TLS")));
    let report = tls_session.render_headless().expect("render TLS error");
    assert!(report.painted);
}

#[test]
fn session_and_history_persist_and_restored_tabs_load_lazily() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/alpha" => reply(
            200,
            &[("Content-Type", "text/html")],
            b"<!doctype html><html><head><title>Alpha</title></head><body><p>alpha</p></body></html>",
        ),
        "/beta" => reply(
            200,
            &[("Content-Type", "text/html")],
            b"<!doctype html><html><head><title>Beta</title></head><body><p>beta</p></body></html>",
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let profile = temp_profile("restore");
    {
        let mut session = BrowserSession::new(BrowserConfig {
            width: 800,
            height: 600,
            render_scale: 1.0,
            start_url: Some(server.url("/alpha")),
            profile_path: Some(profile.clone()),
            restore_session: false,
        });
        assert!(session.wait_until_idle(Duration::from_secs(5)));
        assert_eq!(session.active_tab().title(), "Alpha");
        session.open_new_tab();
        assert!(session.open_url(&server.url("/beta")));
        assert!(session.wait_until_idle(Duration::from_secs(5)));
        assert_eq!(session.active_tab().title(), "Beta");
        let history = session.stored_history(10).expect("history");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].url, server.url("/beta"));
        assert_eq!(history[0].title, "Beta");
    }
    {
        let mut session = BrowserSession::new(BrowserConfig {
            width: 800,
            height: 600,
            render_scale: 1.0,
            start_url: None,
            profile_path: Some(profile.clone()),
            restore_session: true,
        });
        assert_eq!(session.tab_count(), 2);
        assert_eq!(session.active_tab_index(), 1);
        // Active restored tab starts loading immediately.
        assert!(session.is_loading());
        assert!(session.wait_until_idle(Duration::from_secs(5)));
        assert_eq!(session.active_tab().title(), "Beta");
        assert_eq!(session.tabs()[1].url(), Some(server.url("/beta").as_str()));
        // Inactive restored tab is lazy.
        assert!(session.tabs()[0].page().is_none());
        assert!(!session.tabs()[0].is_loading());
        session.select_tab(0);
        assert!(session.tabs()[0].is_loading());
        assert!(session.wait_until_idle(Duration::from_secs(5)));
        assert_eq!(session.active_tab().title(), "Alpha");
        assert_eq!(
            session.active_tab().url(),
            Some(server.url("/alpha").as_str())
        );
    }
    let _ = std::fs::remove_dir_all(profile.parent().expect("parent"));
}

#[test]
fn corrupt_profile_disables_storage_with_visible_notice_but_navigation_works() {
    let server = TestServer::http(|_request, _index| {
        reply(
            200,
            &[("Content-Type", "text/html")],
            b"<!doctype html><html><head><title>Still Browsing</title></head><body><p>ok</p></body></html>",
        )
    });
    let profile = temp_profile("corrupt");
    std::fs::create_dir_all(profile.parent().expect("parent")).expect("mkdir");
    std::fs::write(&profile, b"this is not a sqlite profile").expect("write corrupt");
    let mut session = BrowserSession::new(BrowserConfig {
        width: 800,
        height: 600,
        render_scale: 1.0,
        start_url: Some(server.url("/ok")),
        profile_path: Some(profile.clone()),
        restore_session: true,
    });
    assert!(session.storage_error().is_some());
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    assert_eq!(session.active_tab().title(), "Still Browsing");
    assert!(
        session
            .stored_history(5)
            .expect("no profile history")
            .is_empty()
    );
    let texts = frame_texts(&mut session);
    assert!(
        texts
            .iter()
            .any(|text| text.starts_with("Profile storage disabled:")),
        "status texts: {texts:?}"
    );
    let _ = std::fs::remove_dir_all(profile.parent().expect("parent"));
}

#[test]
fn wheel_scroll_changes_page_and_respects_prevent_default_and_resize() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/tall" => reply(
            200,
            &[("Content-Type", "text/html")],
            b"<!doctype html><html><head><title>Tall</title><style>html, body { margin: 0; padding: 0; } #red { height: 40px; background-color: #ff0000; } #tall { height: 2000px; background-color: #0000ff; }</style></head><body><div id=\"red\"></div><div id=\"tall\"></div></body></html>",
        ),
        "/lock" => reply(
            200,
            &[("Content-Type", "text/html")],
            b"<!doctype html><html><head><title>Lock</title><style>html, body { margin: 0; padding: 0; } #tall { height: 2000px; background-color: #0000ff; }</style></head><body><div id=\"tall\"></div><script>document.addEventListener('wheel', function (e) { e.preventDefault(); console.log('wheel-canceled', e.deltaY); });</script></body></html>",
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut session = open(&server, "/tall");
    let first = session.render_headless().expect("first render");
    assert!(first.full && first.painted);
    let content = session.layout().content;
    let (cx, cy) = (content.x + 40.0, content.y + 20.0);
    assert!(session.wheel(cx, cy, 60.0));
    assert_eq!(
        session.active_page().expect("page").scroll_y,
        60.0,
        "wheel without listener should scroll"
    );
    let dirty = session.render_headless().expect("dirty render");
    assert!(dirty.painted);
    assert!(!dirty.full, "scroll should repaint only the page viewport");
    assert_eq!(dirty.damage_rects, 1);
    let canvas = session.canvas().expect("canvas");
    assert_eq!(
        canvas.pixel((content.x + 20.0) as u32, (content.y + 10.0) as u32),
        Some([0, 0, 255, 255]),
        "scrolling 60px should show the blue section at the top"
    );
    assert!(session.open_url(&server.url("/lock")));
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    assert!(session.click(content.x + 20.0, content.y + 20.0));
    assert!(session.wheel(content.x + 20.0, content.y + 20.0, 60.0));
    assert_eq!(session.active_page().expect("page").scroll_y, 0.0);
    let console = session.active_page().expect("page").loaded.console_text();
    assert!(console.contains("wheel-canceled 60"), "console: {console}");

    // Address editing damages only the address bar.
    let _ = session.render_headless().expect("render after lock");
    session.focus_address();
    let partial = session.render_headless().expect("address dirty render");
    assert!(partial.painted);
    assert!(!partial.full);
    assert_eq!(partial.damage_rects, 1);

    // Resize recomputes layout and repaints the full window.
    session.resize(640, 480);
    assert_eq!(session.layout().width, 640.0);
    let resized = session.render_headless().expect("resize render");
    assert!(resized.painted && resized.full);
    assert_eq!((resized.width, resized.height), (640, 480));
}
