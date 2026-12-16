//! Phase 9 security tests: CSP, CORS/same-origin, mixed content, secure
//! contexts, PSL/SameSite cookies, cache privacy, layout depth, and origin Web
//! Storage. Network tests use local servers only.

mod support;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use support::{TestServer, reply};
use vanta::browser::{BrowserConfig, BrowserSession};
use vanta::dom::Document;
use vanta::html::parse_document;
use vanta::js::{WebStorageHost, WebStorageKind};
use vanta::layout::{LayoutError, SimpleFontMetrics, Size, layout_document};
use vanta::loader::{
    FetchedDocument, PageError, PageLoadOptions, PageLoader, assemble_page, prepare_document,
};
use vanta::network::{CacheStatus, Client, CookieContext, CookieJar, Headers, RequestTiming, Url};
use vanta::security::cors::{
    CorsCredentials, CorsMode, check_cors_preflight, check_cors_response,
    is_cors_safelisted_request,
};
use vanta::security::{
    CspResource, MixedContentKind, check_mixed_content, is_public_suffix, parse_csp_header,
    public_suffix, registrable_domain, require_secure_context, secure_context, site_for_url,
};
use vanta::style::{MatchContext, MediaContext, compute_styles, default_user_agent_stylesheet};

fn fetched(url: &str, headers: &[(&str, &str)], html: &str) -> FetchedDocument {
    let final_url = Url::parse(url).expect("url");
    let mut header_list = Headers::new();
    for (name, value) in headers {
        header_list.append(*name, *value).expect("header");
    }
    FetchedDocument {
        final_url,
        status: 200,
        body_bytes: html.len(),
        timing: RequestTiming::default(),
        html: html.to_string(),
        headers: header_list,
    }
}

fn synthetic_page(url: &str, headers: &[(&str, &str)], html: &str) -> vanta::loader::LoadedPage {
    let prepared = prepare_document(fetched(url, headers, html), &PageLoadOptions::default());
    assemble_page(prepared, Vec::new(), true)
}

fn config_with(
    start_url: Option<String>,
    profile_path: Option<std::path::PathBuf>,
) -> BrowserConfig {
    BrowserConfig {
        width: 800,
        height: 600,
        render_scale: 1.0,
        start_url,
        profile_path,
        restore_session: false,
    }
}

fn temp_profile(name: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!(
            "vanta-phase9-security-{}-{}-{}",
            name,
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ))
        .join("profile.sqlite3")
}

fn open_browser(
    server: &TestServer,
    path: &str,
    profile: Option<std::path::PathBuf>,
) -> BrowserSession {
    let mut session = BrowserSession::new(config_with(Some(server.url(path)), profile));
    assert!(
        session.wait_until_idle(Duration::from_secs(10)),
        "browser did not become idle"
    );
    session
}

fn element_text(document: &Document, id: &str) -> String {
    let root = document.document_element().expect("root");
    let node = document
        .descendants(root)
        .find(|node| {
            document
                .get_attribute(*node, "id")
                .ok()
                .flatten()
                .is_some_and(|value| value == id)
        })
        .expect("element by id");
    document
        .text_content(node)
        .expect("text")
        .unwrap_or_default()
}

// ---- CSP ----

#[test]
fn should_parse_and_enforce_csp_source_lists_nonces_and_inline_rules() {
    let list = parse_csp_header(
        "default-src 'self'; script-src 'self' 'nonce-abc123' https://cdn.example.com; style-src 'none'; img-src *",
    );
    assert_eq!(list.policies.len(), 1);
    assert!(!list.is_empty());
    let doc = Url::parse("https://site.test/page").expect("doc");
    let same = Url::parse("https://site.test/app.js").expect("same");
    let cdn = Url::parse("https://cdn.example.com/lib.js").expect("cdn");
    let evil = Url::parse("https://evil.test/x.js").expect("evil");
    assert!(
        list.check_url(CspResource::Script, &same, &doc, None)
            .is_ok()
    );
    assert!(
        list.check_url(CspResource::Script, &cdn, &doc, None)
            .is_ok()
    );
    let violation = list
        .check_url(CspResource::Script, &evil, &doc, None)
        .expect_err("evil script blocked");
    assert_eq!(violation.directive, "script-src");
    assert!(!violation.inline);
    assert!(violation.blocked.contains("evil.test"));
    assert!(
        list.check_url(CspResource::Script, &evil, &doc, Some("abc123"))
            .is_ok()
    );
    assert!(
        list.check_inline(CspResource::Script, &doc, Some("abc123"))
            .is_ok()
    );
    assert!(list.check_inline(CspResource::Script, &doc, None).is_err());
    let style = list
        .check_inline(CspResource::Style, &doc, Some("abc123"))
        .expect_err("style-src none blocks inline style even with script nonce");
    assert_eq!(style.directive, "style-src");
    assert!(style.inline);
    // default-src falls back for connect, image allows wildcard.
    let fetch = Url::parse("https://api.other.test/").expect("fetch");
    assert!(
        list.check_url(CspResource::Connect, &fetch, &doc, None)
            .is_err()
    );
    assert!(
        list.check_url(CspResource::Image, &fetch, &doc, None)
            .is_ok()
    );
}

#[test]
fn should_apply_header_and_meta_csp_to_scripts_and_log_typed_violations() {
    let header_page = synthetic_page(
        "https://site.test/",
        &[("Content-Security-Policy", "script-src 'none'")],
        r#"<!doctype html><html><body><script>console.log('ran');</script><script src="/a.js"></script></body></html>"#,
    );
    assert_eq!(header_page.scripts.len(), 2);
    assert!(header_page.scripts.iter().all(|script| !script.executed));
    assert_eq!(
        header_page
            .errors
            .iter()
            .filter(|error| matches!(error, PageError::Csp { .. }))
            .count(),
        2
    );
    assert!(header_page.console_text().contains("CSP violation"));
    assert!(!header_page.console_text().contains("ran"));

    let meta_page = synthetic_page(
        "https://site.test/",
        &[],
        r#"<!doctype html><html><head><meta http-equiv="Content-Security-Policy" content="script-src 'nonce-good'"></head><body>
        <script nonce="good">console.log('nonce-ok');</script>
        <script>console.log('inline-blocked');</script>
        </body></html>"#,
    );
    assert!(meta_page.console_text().contains("nonce-ok"));
    assert!(!meta_page.console_text().contains("inline-blocked"));
    assert_eq!(
        meta_page
            .errors
            .iter()
            .filter(|error| matches!(error, PageError::Csp { .. }))
            .count(),
        1
    );
}

#[test]
fn should_block_mixed_content_upgrade_insecure_requests_and_track_secure_context() {
    let prepared = prepare_document(
        fetched(
            "https://site.test/",
            &[],
            r#"<!doctype html><html><head>
            <link rel="stylesheet" href="http://cdn.test/a.css">
            <script src="http://cdn.test/a.js"></script>
            </head><body></body></html>"#,
        ),
        &PageLoadOptions::default(),
    );
    assert!(prepared.plan.fetches.is_empty());
    assert!(prepared.plan_errors.iter().any(|error| matches!(
        error,
        PageError::MixedContent { violation } if violation.kind == MixedContentKind::Active
    )));
    let blocked = assemble_page(prepared, Vec::new(), true);
    assert!(blocked.console_text().contains("mixed content"));
    assert!(blocked.errors.len() >= 2);

    let upgraded = prepare_document(
        fetched(
            "https://site.test/",
            &[("Content-Security-Policy", "upgrade-insecure-requests")],
            r#"<!doctype html><html><head><script src="http://cdn.test/a.js"></script></head></html>"#,
        ),
        &PageLoadOptions::default(),
    );
    assert_eq!(upgraded.plan.fetches.len(), 1);
    assert_eq!(
        upgraded.plan.fetches[0].url.as_string(),
        "https://cdn.test/a.js"
    );

    // Loopback HTTP is potentially trustworthy and not mixed content.
    let doc = Url::parse("https://site.test/").expect("doc");
    let loopback = Url::parse("http://127.0.0.1:8080/app.js").expect("loopback");
    assert!(check_mixed_content(&doc, &loopback, MixedContentKind::Active).is_ok());
    assert!(secure_context(&loopback));
    assert!(secure_context(
        &Url::parse("https://site.test/").expect("https")
    ));
    assert!(!secure_context(
        &Url::parse("http://site.test/").expect("http")
    ));
    assert!(require_secure_context(&loopback, "clipboard").is_ok());
    assert!(
        require_secure_context(&Url::parse("http://site.test/").expect("http"), "clipboard")
            .is_err()
    );

    let insecure_page = synthetic_page(
        "http://plain.test/",
        &[],
        "<!doctype html><html><body><script>console.log('secure=' + isSecureContext);</script></body></html>",
    );
    assert!(!insecure_page.secure_context);
    assert!(insecure_page.console_text().contains("secure=false"));

    let secure_page = synthetic_page(
        "https://plain.test/",
        &[],
        "<!doctype html><html><body><script>console.log('secure=' + isSecureContext);</script></body></html>",
    );
    assert!(secure_page.secure_context);
    assert!(secure_page.console_text().contains("secure=true"));
}

// ---- CORS / same-origin ----

#[test]
fn should_enforce_cors_allow_origin_credentials_and_preflight_rules() {
    let origin = Url::parse("https://app.test/page").expect("origin");
    let target = Url::parse("https://api.other.test/data").expect("target");
    let origin = origin.origin();

    let mut headers = Headers::new();
    let err = check_cors_response(
        &origin,
        &target,
        CorsMode::Cors,
        CorsCredentials::Omit,
        &headers,
    )
    .expect_err("missing allow-origin");
    assert!(err.to_string().contains("Access-Control-Allow-Origin"));
    let err = check_cors_response(
        &origin,
        &target,
        CorsMode::SameOrigin,
        CorsCredentials::Omit,
        &headers,
    )
    .expect_err("same-origin rejects cross-origin");
    assert!(err.to_string().contains("denied"));
    assert!(
        check_cors_response(
            &origin,
            &target,
            CorsMode::NoCors,
            CorsCredentials::Omit,
            &headers
        )
        .is_ok()
    );

    headers
        .append("Access-Control-Allow-Origin", "*")
        .expect("acao");
    assert!(
        check_cors_response(
            &origin,
            &target,
            CorsMode::Cors,
            CorsCredentials::Omit,
            &headers
        )
        .is_ok()
    );
    let err = check_cors_response(
        &origin,
        &target,
        CorsMode::Cors,
        CorsCredentials::Include,
        &headers,
    )
    .expect_err("wildcard with credentials");
    assert!(err.to_string().contains("wildcard"));

    let mut explicit = Headers::new();
    explicit
        .append("Access-Control-Allow-Origin", "https://app.test")
        .expect("acao");
    assert!(
        check_cors_response(
            &origin,
            &target,
            CorsMode::Cors,
            CorsCredentials::Omit,
            &explicit
        )
        .is_ok()
    );
    let err = check_cors_response(
        &origin,
        &target,
        CorsMode::Cors,
        CorsCredentials::Include,
        &explicit,
    )
    .expect_err("credentials header required");
    assert!(err.to_string().contains("credentials"));
    explicit
        .append("Access-Control-Allow-Credentials", "true")
        .expect("acac");
    assert!(
        check_cors_response(
            &origin,
            &target,
            CorsMode::Cors,
            CorsCredentials::Include,
            &explicit
        )
        .is_ok()
    );

    let mut preflight = explicit.clone();
    preflight
        .append("Access-Control-Allow-Methods", "GET, PUT")
        .expect("acam");
    preflight
        .append("Access-Control-Allow-Headers", "content-type, x-token")
        .expect("acah");
    assert!(
        check_cors_preflight(
            &origin,
            &target,
            "PUT",
            &["X-Token".to_string()],
            CorsCredentials::Include,
            &preflight,
        )
        .is_ok()
    );
    assert!(
        check_cors_preflight(
            &origin,
            &target,
            "DELETE",
            &[],
            CorsCredentials::Include,
            &preflight,
        )
        .is_err()
    );
    assert!(
        check_cors_preflight(
            &origin,
            &target,
            "PUT",
            &["X-Other".to_string()],
            CorsCredentials::Include,
            &preflight,
        )
        .is_err()
    );
    assert!(is_cors_safelisted_request("GET", &["Accept".to_string()]));
    assert!(!is_cors_safelisted_request("PUT", &[]));
    assert!(!is_cors_safelisted_request(
        "GET",
        &["X-Custom".to_string()]
    ));
}

#[test]
fn should_send_origin_and_enforce_cors_on_crossorigin_scripts() {
    let api_url: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let page_origin: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let api_page_origin = Arc::clone(&page_origin);
    let api = TestServer::http(move |request, _index| match request.target.as_str() {
        "/plain.js" => reply(
            200,
            &[("Content-Type", "text/javascript")],
            b"console.log('plain-ran');",
        ),
        "/missing.js" => reply(
            200,
            &[("Content-Type", "text/javascript")],
            b"console.log('missing-ran');",
        ),
        "/star.js" => reply(
            200,
            &[
                ("Content-Type", "text/javascript"),
                ("Access-Control-Allow-Origin", "*"),
            ],
            b"console.log('star-ran');",
        ),
        "/cred-star.js" => reply(
            200,
            &[
                ("Content-Type", "text/javascript"),
                ("Access-Control-Allow-Origin", "*"),
                ("Access-Control-Allow-Credentials", "true"),
            ],
            b"console.log('cred-star-ran');",
        ),
        "/cred-exact.js" => {
            let origin = api_page_origin.lock().expect("origin lock").clone();
            // Include the exact page origin only after the page server exists.
            let body: &[u8] = b"console.log('cred-exact-ran');";
            let mut response = String::from("HTTP/1.1 200 OK\r\n");
            response.push_str("Content-Type: text/javascript\r\n");
            response.push_str("Access-Control-Allow-Credentials: true\r\n");
            if !origin.is_empty() {
                response.push_str(&format!("Access-Control-Allow-Origin: {origin}\r\n"));
            }
            response.push_str(&format!(
                "Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            ));
            let mut bytes = response.into_bytes();
            bytes.extend_from_slice(body);
            bytes
        }
        _ => reply(404, &[], b""),
    });
    *api_url.lock().expect("api lock") = api.url("/");
    let pages = TestServer::http(move |request, _index| {
        let api_base = api_url.lock().expect("api lock").clone();
        let page = match request.target.as_str() {
            "/plain" => format!(r#"<script src="{}plain.js"></script>"#, api_base),
            "/missing" => format!(
                r#"<script src="{}missing.js" crossorigin="anonymous"></script>"#,
                api_base
            ),
            "/star" => format!(
                r#"<script src="{}star.js" crossorigin="anonymous"></script>"#,
                api_base
            ),
            "/cred-star" => format!(
                r#"<script src="{}cred-star.js" crossorigin="use-credentials"></script>"#,
                api_base
            ),
            "/cred-exact" => format!(
                r#"<script src="{}cred-exact.js" crossorigin="use-credentials"></script>"#,
                api_base
            ),
            _ => return reply(404, &[], b""),
        };
        reply(
            200,
            &[("Content-Type", "text/html")],
            format!("<!doctype html><html><head>{page}</head></html>").as_bytes(),
        )
    });
    *page_origin.lock().expect("page lock") = format!("http://127.0.0.1:{}", pages.port());

    let mut loader = PageLoader::new().expect("loader");
    let plain = loader.load(&pages.url("/plain")).expect("plain load");
    assert!(plain.errors.is_empty(), "errors: {:?}", plain.errors);
    assert!(plain.console_text().contains("plain-ran"));

    let missing = loader.load(&pages.url("/missing")).expect("missing load");
    assert!(missing.console_text().contains("CORS"));
    assert!(!missing.console_text().contains("missing-ran"));
    assert!(missing.errors.iter().any(|error| matches!(
        error,
        PageError::Cors { violation } if violation.to_string().contains("Access-Control-Allow-Origin")
    )));
    let origin_header = format!("http://127.0.0.1:{}", pages.port());
    let missing_request = api
        .requests()
        .into_iter()
        .find(|request| request.target == "/missing.js")
        .expect("missing request");
    assert_eq!(
        missing_request.header("Origin"),
        Some(origin_header.as_str())
    );

    let star = loader.load(&pages.url("/star")).expect("star load");
    assert!(star.errors.is_empty(), "errors: {:?}", star.errors);
    assert!(star.console_text().contains("star-ran"));

    let cred_star = loader
        .load(&pages.url("/cred-star"))
        .expect("cred-star load");
    assert!(cred_star.console_text().contains("CORS"));
    assert!(cred_star.errors.iter().any(|error| matches!(
        error,
        PageError::Cors { violation } if violation.to_string().contains("wildcard")
    )));
    assert!(!cred_star.console_text().contains("cred-star-ran"));

    let cred_exact = loader
        .load(&pages.url("/cred-exact"))
        .expect("cred-exact load");
    assert!(
        cred_exact.errors.is_empty(),
        "errors: {:?}",
        cred_exact.errors
    );
    assert!(cred_exact.console_text().contains("cred-exact-ran"));
    let exact_request = api
        .requests()
        .into_iter()
        .find(|request| request.target == "/cred-exact.js")
        .expect("cred-exact request");
    assert_eq!(exact_request.header("Origin"), Some(origin_header.as_str()));
}

// ---- PSL, SameSite, prefixes, cache privacy ----

#[test]
fn should_use_vendored_public_suffix_list_for_sites_and_cookies() {
    assert_eq!(public_suffix("a.b.example.co.uk"), "co.uk");
    assert_eq!(
        registrable_domain("news.bbc.co.uk").as_deref(),
        Some("bbc.co.uk")
    );
    assert!(is_public_suffix("co.uk"));
    assert!(!is_public_suffix("example.com"));
    // Wildcard and exception rules from the PSL: *.ck and !www.ck.
    assert_eq!(public_suffix("a.b.ck"), "b.ck");
    assert_eq!(public_suffix("www.ck"), "ck");
    assert_eq!(registrable_domain("www.ck").as_deref(), Some("www.ck"));
    assert!(is_public_suffix("127.0.0.1"));

    let a = Url::parse("https://app.example.com/").expect("a");
    let b = Url::parse("https://other.example.com/").expect("b");
    let c = Url::parse("https://example.com.evil.test/").expect("c");
    assert_eq!(site_for_url(&a), site_for_url(&b));
    assert_ne!(site_for_url(&a), site_for_url(&c));
    let http = Url::parse("http://app.example.com/").expect("http");
    assert_ne!(site_for_url(&a), site_for_url(&http));

    let mut jar = CookieJar::new();
    let foo = Url::parse("https://foo.co.uk/app/page").expect("foo");
    assert!(jar.store_cookie(&foo, "bad=1; Domain=co.uk").is_err());
    assert!(jar.store_cookie(&foo, "ok=1; Domain=bar.co.uk").is_err());
    let sub = Url::parse("https://a.example.co.uk/app/page").expect("sub");
    assert!(
        jar.store_cookie(&sub, "ok=1; Domain=example.co.uk; Path=/")
            .is_ok()
    );
    let ip = Url::parse("http://127.0.0.1/app").expect("ip");
    assert!(jar.store_cookie(&ip, "bad=1; Domain=127.0.0.1").is_err());

    // Cookie prefixes.
    let https = Url::parse("https://app.example.com/").expect("https");
    assert!(jar.store_cookie(&https, "__Secure-a=1").is_err());
    assert!(jar.store_cookie(&https, "__Secure-a=1; Secure").is_ok());
    assert!(
        jar.store_cookie(&https, "__Host-b=1; Secure; Path=/")
            .is_ok()
    );
    assert!(
        jar.store_cookie(&https, "__Host-c=1; Secure; Path=/app")
            .is_err()
    );
    assert!(
        jar.store_cookie(&https, "__Host-d=1; Secure; Path=/; Domain=example.com")
            .is_err()
    );
    assert!(jar.store_cookie(&https, "__Host-e=1; Path=/").is_err());
    let http = Url::parse("http://app.example.com/").expect("http");
    assert!(jar.store_cookie(&http, "__Secure-f=1; Secure").is_err());
}

#[test]
fn should_apply_samesite_contexts_and_reject_public_suffix_domains() {
    let mut jar = CookieJar::new();
    let target = Url::parse("https://app.example.com/").expect("target");
    jar.store_cookie(&target, "strict=1; SameSite=Strict; Secure")
        .expect("strict");
    jar.store_cookie(&target, "lax=1; SameSite=Lax; Secure")
        .expect("lax");
    jar.store_cookie(&target, "none=1; SameSite=None; Secure")
        .expect("none");

    let cross = Url::parse("https://other.test/page").expect("cross");
    let cross_subresource = CookieContext::subresource(&cross);
    let header = jar
        .cookie_header_with_context(&target, true, &cross_subresource)
        .expect("none cookie");
    assert_eq!(header, "none=1");

    let cross_top_level = CookieContext::top_level_from(&cross, true);
    let header = jar
        .cookie_header_with_context(&target, true, &cross_top_level)
        .expect("lax + none");
    assert!(header.contains("lax=1"));
    assert!(header.contains("none=1"));
    assert!(!header.contains("strict=1"));

    let cross_post = CookieContext::top_level_from(&cross, false);
    let header = jar
        .cookie_header_with_context(&target, true, &cross_post)
        .expect("none only");
    assert_eq!(header, "none=1");

    let same_site = Url::parse("https://www.example.com/page").expect("same-site");
    let same_ctx = CookieContext::subresource(&same_site);
    let header = jar
        .cookie_header_with_context(&target, true, &same_ctx)
        .expect("all");
    assert!(header.contains("strict=1"));
    assert!(header.contains("lax=1"));
    assert!(header.contains("none=1"));

    let scheme_diff = Url::parse("http://app.example.com/page").expect("http");
    let header = jar
        .cookie_header_with_context(&target, true, &CookieContext::subresource(&scheme_diff))
        .expect("schemeful cross-site");
    assert_eq!(header, "none=1");
}

#[test]
fn should_not_cache_or_replay_set_cookie_and_cookie_authenticated_responses() {
    let server = TestServer::http(|request, _index| {
        let has_cookie = request.header("Cookie").is_some();
        match request.target.as_str() {
            "/set" if !has_cookie => reply(
                200,
                &[
                    ("Cache-Control", "max-age=3600"),
                    ("Set-Cookie", "sid=abc; Path=/"),
                ],
                b"first",
            ),
            "/set" => reply(200, &[("Cache-Control", "max-age=3600")], b"second"),
            "/auth" if has_cookie => reply(200, &[("Cache-Control", "max-age=3600")], b"secret"),
            "/auth" => reply(200, &[("Cache-Control", "max-age=3600")], b"public"),
            "/plain" => reply(200, &[("Cache-Control", "max-age=3600")], b"plain"),
            _ => reply(404, &[], b""),
        }
    });

    let mut client = Client::new().expect("client");
    let first = client.get(&server.url("/set")).expect("set first");
    assert_eq!(first.cache_status, CacheStatus::Miss);
    assert_eq!(first.body, b"first");
    assert_eq!(first.headers.get("Set-Cookie"), Some("sid=abc; Path=/"));
    let second = client.get(&server.url("/set")).expect("set second");
    assert_eq!(second.cache_status, CacheStatus::Miss);
    assert_eq!(second.body, b"second");
    assert!(second.headers.get("Set-Cookie").is_none());
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].header("Cookie"), Some("sid=abc"));

    // Cookie-authenticated request bypasses any cache lookup and is not
    // stored, so a later cookie-less request cannot read "secret".
    let auth_first = client.get(&server.url("/auth")).expect("auth first");
    assert_eq!(auth_first.cache_status, CacheStatus::Miss);
    assert_eq!(auth_first.body, b"secret");
    client.cookies_mut().clear();
    let auth_second = client.get(&server.url("/auth")).expect("auth second");
    assert_eq!(auth_second.cache_status, CacheStatus::Miss);
    assert_eq!(auth_second.body, b"public");

    // Unauthenticated fresh responses still use the cache.
    let requests_before = server.requests().len();
    let plain_first = client.get(&server.url("/plain")).expect("plain first");
    assert_eq!(plain_first.cache_status, CacheStatus::Miss);
    assert_eq!(server.requests().len(), requests_before + 1);
    let plain_second = client.get(&server.url("/plain")).expect("plain second");
    assert_eq!(plain_second.cache_status, CacheStatus::Hit);
    assert_eq!(server.requests().len(), requests_before + 1);
}

// ---- Layout depth ----

#[test]
fn should_reject_excessive_layout_nesting_with_typed_error() {
    let depth = 300;
    let html = format!(
        "{}{}{}",
        "<div>".repeat(depth),
        "deep",
        "</div>".repeat(depth)
    );
    let parsed = parse_document(&html);
    let styles = compute_styles(
        &parsed.document,
        &[default_user_agent_stylesheet()],
        &MediaContext::screen(800.0, 600.0),
        &MatchContext::new(),
    )
    .expect("styles");
    let error = layout_document(
        &parsed.document,
        &styles,
        Size::new(800.0, 600.0),
        &SimpleFontMetrics::new(),
    )
    .expect_err("deep nesting must be rejected");
    assert!(
        matches!(error, LayoutError::DepthLimitExceeded { limit: 256 }),
        "{error:?}"
    );
    assert!(error.to_string().contains("nesting depth"));
}

// ---- Origin Web Storage in the browser ----

#[test]
fn should_install_origin_web_storage_in_loader_assembly() {
    type Map = BTreeMap<(String, u8, String), String>;
    struct Handle(Rc<RefCell<Map>>);
    impl WebStorageHost for Handle {
        fn get(
            &self,
            origin: &str,
            kind: WebStorageKind,
            key: &str,
        ) -> Result<Option<String>, String> {
            let code = if kind == WebStorageKind::Local { 0 } else { 1 };
            Ok(self
                .0
                .borrow()
                .get(&(origin.to_string(), code, key.to_string()))
                .cloned())
        }
        fn set(
            &mut self,
            origin: &str,
            kind: WebStorageKind,
            key: &str,
            value: &str,
        ) -> Result<(), String> {
            let code = if kind == WebStorageKind::Local { 0 } else { 1 };
            self.0.borrow_mut().insert(
                (origin.to_string(), code, key.to_string()),
                value.to_string(),
            );
            Ok(())
        }
        fn remove(&mut self, origin: &str, kind: WebStorageKind, key: &str) -> Result<(), String> {
            let code = if kind == WebStorageKind::Local { 0 } else { 1 };
            self.0
                .borrow_mut()
                .remove(&(origin.to_string(), code, key.to_string()));
            Ok(())
        }
        fn clear(&mut self, origin: &str, kind: WebStorageKind) -> Result<(), String> {
            let code = if kind == WebStorageKind::Local { 0 } else { 1 };
            self.0
                .borrow_mut()
                .retain(|(entry_origin, entry_kind, _), _| {
                    entry_origin != origin || *entry_kind != code
                });
            Ok(())
        }
        fn keys(&self, origin: &str, kind: WebStorageKind) -> Result<Vec<String>, String> {
            let code = if kind == WebStorageKind::Local { 0 } else { 1 };
            Ok(self
                .0
                .borrow()
                .keys()
                .filter(|(entry_origin, entry_kind, _)| {
                    entry_origin == origin && *entry_kind == code
                })
                .map(|(_, _, key)| key.clone())
                .collect())
        }
    }
    let map: Rc<RefCell<Map>> = Rc::new(RefCell::new(BTreeMap::new()));
    let prepared = prepare_document(
        fetched(
            "https://site.test/",
            &[],
            "<!doctype html><html><body><script>localStorage.setItem('k','v'); console.log(localStorage.getItem('k'));</script></body></html>",
        ),
        &PageLoadOptions::default(),
    );
    let host: Rc<RefCell<dyn WebStorageHost>> = Rc::new(RefCell::new(Handle(map.clone())));
    let page = vanta::loader::assemble_page_with_storage(
        prepared,
        Vec::new(),
        true,
        Some(vanta::loader::WebStorageSetup {
            origin: "https://site.test".to_string(),
            host,
        }),
    );
    assert!(page.console_text().contains('v'));
    let entries = map.borrow();
    assert_eq!(
        entries
            .get(&("https://site.test".to_string(), 0, "k".to_string()))
            .map(String::as_str),
        Some("v")
    );
    // Loader-internal storage is not shared across origin namespaces.
    assert_eq!(entries.len(), 1);
}

#[test]
fn should_persist_local_storage_per_origin_and_keep_session_storage_isolated() {
    let profile = temp_profile("storage");
    let page_html = r#"<!doctype html><html><body><p id="out">init</p>
    <script>
    var before = localStorage.getItem('theme') || 'none';
    var sessionBefore = sessionStorage.getItem('sess') || 'none';
    sessionStorage.setItem('sess', 'in-memory');
    localStorage.setItem('theme', 'dark');
    document.getElementById('out').textContent = before + '|' + sessionBefore + '|' + isSecureContext;
    console.log('secure=' + isSecureContext);
    </script></body></html>"#;
    let server_a = TestServer::http(move |_request, _index| {
        reply(200, &[("Content-Type", "text/html")], page_html.as_bytes())
    });
    let session_one = open_browser(&server_a, "/", Some(profile.clone()));
    let page = session_one.active_page().expect("page");
    assert_eq!(element_text(&page.loaded.document, "out"), "none|none|true");
    assert!(page.loaded.console_text().contains("secure=true"));
    assert!(
        session_one.storage_error().is_none(),
        "storage error: {:?}",
        session_one.storage_error()
    );
    drop(session_one);

    let session_two = open_browser(&server_a, "/", Some(profile.clone()));
    let page = session_two.active_page().expect("second page");
    // Same origin: localStorage persisted; sessionStorage did not survive.
    assert_eq!(element_text(&page.loaded.document, "out"), "dark|none|true");
    drop(session_two);

    // Different port => different origin: sees no key from server_a.
    let server_b = TestServer::http(|_request, _index| {
        reply(200, &[("Content-Type", "text/html")], page_html.as_bytes())
    });
    let session_three = open_browser(&server_b, "/", Some(profile.clone()));
    let page = session_three.active_page().expect("third page");
    assert_eq!(element_text(&page.loaded.document, "out"), "none|none|true");
    drop(session_three);
    if let Some(parent) = profile.parent() {
        let _ = std::fs::remove_dir_all(parent);
    }
}

#[test]
fn should_block_inline_style_elements_by_csp_in_page_view() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/" => reply(
            200,
            &[
                ("Content-Type", "text/html"),
                ("Content-Security-Policy", "style-src 'none'"),
            ],
            b"<!doctype html><html><head><style>#box { color: rgb(255, 0, 0); }</style></head><body><div id=\"box\">x</div></body></html>",
        ),
        _ => reply(404, &[], b""),
    }
    });
    let session = open_browser(&server, "/", None);
    let page = session.active_page().expect("page");
    // User-agent stylesheet only; inline author style was blocked and logged.
    assert_eq!(page.stylesheets.len(), 1);
    assert!(page.loaded.console_text().contains("CSP violation"));
    assert!(
        page.loaded
            .errors
            .iter()
            .any(|error| matches!(error, PageError::Csp { .. }))
    );
}
