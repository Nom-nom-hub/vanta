//! Phase 7 page loader tests using local HTTP servers only.

mod support;

use support::{TestServer, reply};
use vanta::dom::Document;
use vanta::loader::{PageError, PageLoadOptions, PageLoader};
use vanta::network::{Client, ErrorClass, HttpLimits};
use vanta::style::{Color, MatchContext, MediaContext, compute_styles};

fn element_by_id(document: &Document, id: &str) -> vanta::dom::NodeId {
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

#[test]
fn should_load_stylesheets_and_run_scripts_in_dependency_order() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head>
            <link rel="stylesheet" href="/style.css">
            <script src="/a.js"></script>
            </head><body>
            <p id="out">start</p>
            <script>console.log("inline", document.getElementById("out").textContent); order.push("inline");</script>
            <script src="/b.js"></script>
            <script>console.log("url", document.URL);</script>
            </body></html>"#,
        ),
        "/style.css" => reply(
            200,
            &[("Content-Type", "text/css; charset=utf-8")],
            b"#out { color: rgb(1, 2, 3); width: 120px; }",
        ),
        "/a.js" => reply(
            200,
            &[("Content-Type", "text/javascript")],
            b"var order = []; order.push('a'); console.log('a'); document.getElementById('out').textContent = 'from-a';",
        ),
        "/b.js" => reply(
            200,
            &[("Content-Type", "application/javascript")],
            b"console.log('b', order.join(',')); order.push('b');",
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut loader = PageLoader::new().expect("loader");
    let page = loader.load(&server.url("/page")).expect("page load");
    assert_eq!(page.status, 200);
    assert_eq!(page.final_url.as_string(), server.url("/page"));
    assert_eq!(page.document.url(), server.url("/page"));
    assert_eq!(page.stylesheets.len(), 1);
    assert_eq!(
        page.stylesheets[0].url.as_string(),
        server.url("/style.css")
    );
    assert!(page.stylesheets[0].stylesheet.diagnostics.is_empty());
    assert_eq!(page.scripts.len(), 4);
    assert!(page.scripts.iter().all(|script| script.executed));
    assert!(page.errors.is_empty(), "errors: {:?}", page.errors);
    let console = page.console_text();
    let lines: Vec<&str> = console.lines().collect();
    assert_eq!(&lines[..3], &["a", "inline from-a", "b a,inline"]);
    assert!(lines[3].starts_with("url "));
    assert!(lines[3].ends_with("/page"));
    let request_order: Vec<String> = server
        .requests()
        .into_iter()
        .map(|request| request.target)
        .collect();
    assert_eq!(request_order, vec!["/page", "/style.css", "/a.js", "/b.js"]);

    // Stylesheet bytes were handed to vanta-style and apply to the DOM.
    let out = element_by_id(&page.document, "out");
    assert_eq!(
        page.document.text_content(out).expect("text").as_deref(),
        Some("from-a")
    );
    let tree = compute_styles(
        &page.document,
        &[page.stylesheets[0].stylesheet.clone()],
        &MediaContext::default(),
        &MatchContext::new(),
    )
    .expect("compute styles");
    let style = tree.get(out).expect("style for #out");
    assert_eq!(style.color, Color::rgba(1, 2, 3, 1.0));
}

#[test]
fn should_resolve_relative_resources_against_final_redirect_url() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/redirect" => reply(302, &[("Location", "/dir/page.html")], b""),
        "/dir/page.html" => reply(
            200,
            &[("Content-Type", "text/html")],
            br#"<html><head><link rel="stylesheet" href="site.css"><script src="app.js"></script></head><body><div id="x">idle</div></body></html>"#,
        ),
        "/dir/site.css" => reply(200, &[], b"#x { color: red; }"),
        "/dir/app.js" => reply(
            200,
            &[],
            b"document.getElementById('x').textContent = 'ran';",
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut loader = PageLoader::new().expect("loader");
    let page = loader.load(&server.url("/redirect")).expect("page");
    assert_eq!(page.final_url.as_string(), server.url("/dir/page.html"));
    assert_eq!(page.document.url(), server.url("/dir/page.html"));
    assert_eq!(page.stylesheets.len(), 1);
    assert_eq!(
        page.stylesheets[0].url.as_string(),
        server.url("/dir/site.css")
    );
    assert!(page.errors.is_empty(), "{:?}", page.errors);
    let x = element_by_id(&page.document, "x");
    assert_eq!(
        page.document.text_content(x).expect("text").as_deref(),
        Some("ran")
    );
}

#[test]
fn should_run_event_loop_microtasks_then_timers_after_scripts() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/async" => reply(
            200,
            &[],
            br#"<html><body><script>
            console.log('sync');
            Promise.resolve().then(function () { console.log('micro'); });
            setTimeout(function () { console.log('timer'); }, 0);
            queueMicrotask(function () { console.log('queued'); });
            </script></body></html>"#,
        ),
        _ => reply(404, &[], b""),
    });
    let mut loader = PageLoader::new().expect("loader");
    let page = loader.load(&server.url("/async")).expect("page");
    assert_eq!(
        page.console_text().lines().collect::<Vec<_>>(),
        vec!["sync", "micro", "queued", "timer"]
    );
    assert!(page.uncaught_errors().is_empty());
}

#[test]
fn should_record_script_errors_and_continue_with_next_script() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/errors" => reply(
            200,
            &[],
            br#"<html><body><p id="out">start</p>
            <script>function boom() { throw new TypeError('bad things'); } boom();</script>
            <script>console.log('after'); document.getElementById('out').textContent = 'continued';</script>
            <script>syntax error here (</script>
            <script type="module">console.log('module should be skipped');</script>
            <script type="text/plain">console.log('plain should be skipped');</script>
            </body></html>"#,
        ),
        _ => reply(404, &[], b""),
    }
    });
    let mut loader = PageLoader::new().expect("loader");
    let page = loader.load(&server.url("/errors")).expect("page");
    assert_eq!(page.console_text(), "after");
    let x = element_by_id(&page.document, "out");
    assert_eq!(
        page.document.text_content(x).expect("text").as_deref(),
        Some("continued")
    );
    let script_errors: Vec<_> = page
        .errors
        .iter()
        .filter_map(|error| match error {
            PageError::Script { error, inline, .. } => Some((error, *inline)),
            _ => None,
        })
        .collect();
    assert_eq!(script_errors.len(), 2);
    assert!(script_errors[0].0.summary.contains("TypeError"));
    assert!(script_errors[0].0.summary.contains("bad things"));
    assert!(!script_errors[0].0.frames.is_empty());
    assert!(script_errors[1].0.summary.contains("SyntaxError"));
    assert!(script_errors.iter().all(|(_, inline)| *inline));
    let skipped: Vec<_> = page
        .scripts
        .iter()
        .filter(|script| !script.executed)
        .map(|script| script.skip_reason.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(skipped.len(), 4);
    assert!(skipped[1].contains("script threw or failed to parse"));
    assert!(skipped[2].contains("unsupported script type 'module'"));
    assert!(skipped[3].contains("unsupported script type 'text/plain'"));
}

#[test]
fn should_record_missing_subresources_and_continue() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/missing" => reply(
            200,
            &[],
            br#"<html><head>
            <link rel="stylesheet" href="/nope.css">
            <script src="/nope.js"></script>
            <style>#ok { color: green; }</style>
            </head><body><p id="ok">start</p>
            <script>document.getElementById('ok').textContent = 'still-ran';</script>
            </body></html>"#,
        ),
        _ => reply(404, &[], b"not found"),
    });
    let mut loader = PageLoader::new().expect("loader");
    let page = loader.load(&server.url("/missing")).expect("page");
    assert_eq!(page.stylesheets.len(), 0);
    assert_eq!(
        page.errors
            .iter()
            .filter(|error| matches!(error, PageError::HttpStatus { status: 404, .. }))
            .count(),
        2
    );
    let ok = element_by_id(&page.document, "ok");
    assert_eq!(
        page.document.text_content(ok).expect("text").as_deref(),
        Some("still-ran")
    );
}

#[test]
fn should_record_subresource_limit_and_html_diagnostics() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/limit" => reply(
            200,
            &[],
            br#"<html><body><link rel="stylesheet" href="/a.css"><script src="/a.js"></script></body></html>"#,
        ),
        "/a.css" => reply(200, &[], b"p { color: blue; }"),
        "/a.js" => reply(200, &[], b"console.log('ran');"),
        "/malformed" => reply(
            200,
            &[],
            b"<!doctype html><html><body><div a=\"1\" a=\"2\"></div></body></html>",
        ),
        _ => reply(404, &[], b""),
    }
    });
    let mut loader = PageLoader::with_client(
        Client::new().expect("client"),
        PageLoadOptions {
            execute_scripts: true,
            load_stylesheets: true,
            max_subresources: 1,
        },
    );
    let page = loader.load(&server.url("/limit")).expect("limited page");
    // Only one subresource allowed: CSS is fetched, JS is blocked by limit.
    assert_eq!(page.stylesheets.len(), 1);
    assert!(
        page.errors
            .iter()
            .any(|error| matches!(error, PageError::SubresourceLimit { .. }))
    );
    assert_eq!(page.scripts.len(), 1);
    assert!(!page.scripts[0].executed);

    let mut disabled = PageLoader::with_client(
        Client::new().expect("client"),
        PageLoadOptions {
            execute_scripts: false,
            load_stylesheets: true,
            max_subresources: 0,
        },
    );
    let blocked = disabled.load(&server.url("/limit")).expect("disabled page");
    assert_eq!(blocked.stylesheets.len(), 0);
    assert!(
        blocked
            .errors
            .iter()
            .any(|error| matches!(error, PageError::SubresourceLimit { .. }))
    );
    assert!(!blocked.scripts[0].executed);

    // A malformed HTML page retains parser diagnostics.
    let mut normal = PageLoader::new().expect("loader");
    let malformed_page = normal
        .load(&server.url("/malformed"))
        .expect("malformed page");
    assert!(!malformed_page.html_errors.is_empty());
    assert_eq!(malformed_page.dropped_html_errors, 0);
}

#[test]
fn should_reject_undecodable_document_and_bad_url() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/charset" => reply(
            200,
            &[("Content-Type", "text/html; charset=windows-1252")],
            b"<html></html>",
        ),
        "/bad-utf8" => reply(200, &[], &[0xff, 0xfe]),
        _ => reply(404, &[], b""),
    });
    let mut loader = PageLoader::new().expect("loader");
    assert_eq!(
        loader
            .load(&server.url("/charset"))
            .expect_err("charset")
            .class(),
        ErrorClass::UnsupportedCharset
    );
    assert_eq!(
        loader
            .load(&server.url("/bad-utf8"))
            .expect_err("utf8")
            .class(),
        ErrorClass::InvalidText
    );
    assert_eq!(
        loader.load("not a url").expect_err("url").class(),
        ErrorClass::InvalidUrl
    );
    let mut small = PageLoader::with_client(
        Client::with_options(vanta::network::ClientOptions {
            limits: HttpLimits {
                max_body_bytes: 1,
                ..HttpLimits::default()
            },
            ..vanta::network::ClientOptions::default()
        })
        .expect("client"),
        PageLoadOptions::default(),
    );
    assert_eq!(
        small
            .load(&server.url("/bad-utf8"))
            .expect_err("limit")
            .class(),
        ErrorClass::BodyLimit
    );
}
