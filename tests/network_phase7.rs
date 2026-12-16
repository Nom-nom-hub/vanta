//! Phase 7 networking integration tests using local servers only.

mod support;

use std::time::Duration;

use support::{TestServer, reply};
use vanta::network::{
    CacheStatus, Client, ClientOptions, CookieJar, ErrorClass, HttpLimits, Method, Request, Url,
    crc32, gunzip, inflate_raw, zlib_decompress,
};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/network/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

fn options_with_limits(limits: HttpLimits) -> ClientOptions {
    ClientOptions {
        limits,
        ..ClientOptions::default()
    }
}

#[test]
fn should_parse_and_resolve_urls_with_strict_validation() {
    let url = Url::parse("HTTP://Example.COM:8080/a/b?x=1#frag").expect("parse url");
    assert_eq!(url.scheme.as_str(), "http");
    assert_eq!(url.host, "example.com");
    assert_eq!(url.port, 8080);
    assert_eq!(url.as_string(), "http://example.com:8080/a/b?x=1#frag");
    assert_eq!(url.request_target(), "/a/b?x=1");
    assert_eq!(
        url.without_fragment().as_string(),
        "http://example.com:8080/a/b?x=1"
    );
    assert_eq!(
        Url::parse("https://example.com")
            .expect("default path")
            .as_string(),
        "https://example.com/"
    );
    assert_eq!(
        Url::parse("http://[::1]:9000/x")
            .expect("ipv6")
            .host_header(),
        "[::1]:9000"
    );
    assert_eq!(
        url.join("c/./d?y=2").expect("relative join").as_string(),
        "http://example.com:8080/a/c/d?y=2"
    );
    assert_eq!(
        url.join("../up").expect("parent join").as_string(),
        "http://example.com:8080/up"
    );
    assert_eq!(
        url.join("//other.test/z")
            .expect("scheme relative")
            .as_string(),
        "http://other.test/z"
    );
    assert_eq!(
        url.join("#only").expect("fragment").as_string(),
        "http://example.com:8080/a/b?x=1#only"
    );
    assert_eq!(
        url.join("https://secure.test/p")
            .expect("absolute")
            .as_string(),
        "https://secure.test/p"
    );
    assert_eq!(
        Url::parse("http://user@example.com/").unwrap_err().class(),
        ErrorClass::InvalidUrl
    );
    assert_eq!(
        Url::parse("ftp://example.com/").unwrap_err().class(),
        ErrorClass::UnsupportedScheme
    );
    assert_eq!(
        Url::parse("http://exämple.com/").unwrap_err().class(),
        ErrorClass::InvalidUrl
    );
    assert_eq!(
        Url::parse("http://example.com:99999/").unwrap_err().class(),
        ErrorClass::InvalidUrl
    );
    assert_eq!(
        Url::parse("http:///path").unwrap_err().class(),
        ErrorClass::InvalidUrl
    );
    assert_eq!(
        url.join("data:text/plain,hi").unwrap_err().class(),
        ErrorClass::UnsupportedScheme
    );
}

#[test]
fn should_fetch_basic_http_response_and_reuse_connection() {
    let server = TestServer::http(|_request, _index| {
        reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            b"hello network",
        )
    });
    let mut client = Client::new().expect("client");
    let first = client.get(&server.url("/one")).expect("first get");
    assert_eq!(first.status, 200);
    assert_eq!(first.body, b"hello network");
    assert_eq!(
        first.headers.get("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(first.final_url.as_string(), server.url("/one"));
    assert_eq!(first.cache_status, CacheStatus::Miss);
    assert_eq!(client.idle_connection_count(), 1);
    let second = client.get(&server.url("/two")).expect("second get");
    assert_eq!(second.body, b"hello network");
    assert_eq!(
        server.connections(),
        1,
        "keep-alive should reuse one TCP connection"
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].target, "/one");
    assert_eq!(requests[1].target, "/two");
    assert_eq!(
        requests[0].header("Host"),
        Some(format!("127.0.0.1:{}", server.port()).as_str())
    );
    assert_eq!(requests[0].header("Accept-Encoding"), Some("gzip, deflate"));
    assert!(
        requests[0]
            .header("User-Agent")
            .is_some_and(|value| value.starts_with("VANTA/"))
    );
}

#[test]
fn should_decode_chunked_body_with_extensions_and_trailers() {
    let server = TestServer::http(|_request, _index| {
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n5;foo=bar\r\nhello\r\n6\r\n world\r\n0\r\nX-Trailer: yes\r\n\r\n".to_vec()
    });
    let mut client = Client::new().expect("client");
    let response = client
        .get(&server.url("/chunked"))
        .expect("chunked response");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"hello world");
}

#[test]
fn should_handle_head_and_204_responses_without_body() {
    let server = TestServer::http(|request, _index| {
        if request.target == "/head" {
            b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: keep-alive\r\n\r\n".to_vec()
        } else {
            reply(204, &[], b"")
        }
    });
    let mut client = Client::new().expect("client");
    let head = client
        .request(Request::new(Method::Head, &server.url("/head")).expect("head request"))
        .expect("head response");
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());
    let no_content = client.get(&server.url("/empty")).expect("204 response");
    assert_eq!(no_content.status, 204);
    assert!(no_content.body.is_empty());
    let requests = server.requests();
    assert_eq!(requests[0].method, "HEAD");
}

#[test]
fn should_follow_redirects_with_method_and_body_rules() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/start" => reply(303, &[("Location", "/done")], b""),
        "/done" => reply(200, &[], b"redirected"),
        "/preserve" => reply(307, &[("Location", "/submit")], b""),
        "/submit" => reply(200, &[], &request.body),
        "/loop-a" => reply(302, &[("Location", "/loop-b")], b""),
        "/loop-b" => reply(302, &[("Location", "/loop-a")], b""),
        "/hop" => reply(302, &[("Location", "/hop2")], b""),
        "/hop2" => reply(302, &[("Location", "/done")], b""),
        _ => reply(404, &[], b"missing"),
    });
    let mut client = Client::new().expect("client");
    let redirect = client
        .request(
            Request::new(Method::Post, &server.url("/start"))
                .expect("post")
                .body(b"payload".to_vec()),
        )
        .expect("redirect");
    assert_eq!(redirect.status, 200);
    assert_eq!(redirect.body, b"redirected");
    assert_eq!(redirect.redirect_count, 1);
    assert_eq!(redirect.final_url.as_string(), server.url("/done"));
    let requests = server.requests();
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].body, b"payload");
    assert_eq!(requests[1].method, "GET");
    assert!(requests[1].body.is_empty());

    let preserved = client
        .request(
            Request::new(Method::Post, &server.url("/preserve"))
                .expect("post")
                .body(b"keep-me".to_vec()),
        )
        .expect("307 redirect");
    assert_eq!(preserved.body, b"keep-me");
    let requests = server.requests();
    assert_eq!(requests[2].method, "POST");
    assert_eq!(requests[3].method, "POST");
    assert_eq!(requests[3].body, b"keep-me");

    let loop_error = client
        .get(&server.url("/loop-a"))
        .expect_err("loop must fail");
    assert_eq!(loop_error.class(), ErrorClass::RedirectLoop);

    let mut limited = Client::with_options(ClientOptions {
        max_redirects: 1,
        ..ClientOptions::default()
    })
    .expect("limited client");
    let limit_error = limited
        .get(&server.url("/hop"))
        .expect_err("limit must fail");
    assert_eq!(limit_error.class(), ErrorClass::Redirect);
}

#[test]
fn should_strip_authorization_on_cross_origin_redirect() {
    let target = TestServer::http(|_request, _index| reply(200, &[], b"target"));
    let landing = target.url("/landing");
    let source =
        TestServer::http(move |_request, _index| reply(302, &[("Location", &landing)], b""));
    let mut client = Client::new().expect("client");
    let response = client
        .request(
            Request::get(&source.url("/go"))
                .expect("request")
                .header("Authorization", "Bearer secret-token")
                .expect("header"),
        )
        .expect("cross-origin redirect");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"target");
    assert_eq!(
        source.requests()[0].header("Authorization"),
        Some("Bearer secret-token")
    );
    assert_eq!(target.requests()[0].header("Authorization"), None);
}

#[test]
fn should_store_and_match_cookies_with_attributes() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/login" => {
            let mut out = b"HTTP/1.1 200 OK\r\n".to_vec();
            out.extend_from_slice(b"Set-Cookie: session=abc; Path=/; HttpOnly\r\n");
            out.extend_from_slice(b"Set-Cookie: pref=dark; Path=/app\r\n");
            out.extend_from_slice(b"Set-Cookie: secureonly=1; Secure\r\n");
            out.extend_from_slice(b"Set-Cookie: bad=1; Domain=example.com\r\n");
            out.extend_from_slice(b"Set-Cookie: badsame=1; SameSite=None\r\n");
            out.extend_from_slice(b"Content-Length: 2\r\n\r\nok");
            out
        }
        "/app/check" => reply(
            200,
            &[],
            request.header("Cookie").unwrap_or("none").as_bytes(),
        ),
        "/app/delete" => reply(
            200,
            &[("Set-Cookie", "pref=; Path=/app; Max-Age=0")],
            b"deleted",
        ),
        _ => reply(
            200,
            &[],
            request.header("Cookie").unwrap_or("none").as_bytes(),
        ),
    });
    let mut client = Client::new().expect("client");
    client.get(&server.url("/login")).expect("login");
    let url = Url::parse(&server.url("/app/check")).expect("url");
    let visible = client.cookies().cookies_for_url(&url, false);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].name, "pref");
    let all = client.cookies().cookies_for_url(&url, true);
    assert_eq!(all.len(), 2);
    assert!(
        all.iter()
            .any(|cookie| cookie.name == "session" && cookie.http_only)
    );
    assert!(!all.iter().any(|cookie| cookie.name == "secureonly"));
    assert!(!all.iter().any(|cookie| cookie.name == "bad"));
    assert!(!all.iter().any(|cookie| cookie.name == "badsame"));
    let response = client.get(&server.url("/app/check")).expect("cookie echo");
    assert_eq!(response.body, b"pref=dark; session=abc");
    client
        .get(&server.url("/app/delete"))
        .expect("delete cookie");
    let after = client.get(&server.url("/app/check")).expect("after delete");
    assert_eq!(after.body, b"session=abc");
    let mut expiry_jar = CookieJar::new();
    assert!(
        expiry_jar
            .store_cookie(&url, "nope=1; Path=/app; Max-Age=0")
            .is_ok()
    );
    assert!(expiry_jar.cookie_header(&url, true).is_none());
}

#[test]
fn should_reject_invalid_cookie_attributes() {
    let url = Url::parse("http://example.com/app/page").expect("url");
    let mut jar = CookieJar::new();
    assert!(jar.store_cookie(&url, "bad=1; Domain=other.com").is_err());
    assert!(jar.store_cookie(&url, "bad=1; Domain=com").is_err());
    assert!(jar.store_cookie(&url, "bad=1; SameSite=None").is_err());
    assert!(jar.store_cookie(&url, "bad name=1").is_err());
    assert!(jar.store_cookie(&url, "bad=1; Secure").is_err());
    assert!(jar.store_cookie(&url, "bad=1; Path=/app; HttpOnly").is_ok());
    assert_eq!(jar.len(), 1);
    let https = Url::parse("https://example.com/app/page").expect("https");
    let exposed = jar.cookie_header(&https, false);
    assert!(exposed.is_none());
    let all = jar.cookie_header(&https, true);
    assert_eq!(all.as_deref(), Some("bad=1"));
    assert!(jar.store_cookie(&url, "=empty").is_err());
}

#[test]
fn should_serve_fresh_cache_hits_and_bypass_no_store() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/fresh" => reply(200, &[("Cache-Control", "max-age=3600")], b"fresh body"),
        "/nostore" => reply(200, &[("Cache-Control", "no-store")], b"secret"),
        _ => reply(404, &[], b""),
    });
    let mut client = Client::new().expect("client");
    let first = client.get(&server.url("/fresh")).expect("first");
    assert_eq!(first.cache_status, CacheStatus::Miss);
    let second = client.get(&server.url("/fresh")).expect("second");
    assert_eq!(second.cache_status, CacheStatus::Hit);
    assert_eq!(second.body, b"fresh body");
    assert_eq!(server.requests().len(), 1);
    assert_eq!(client.cache().len(), 1);
    let bypass = client
        .request(
            Request::get(&server.url("/fresh"))
                .expect("request")
                .header("Cache-Control", "no-store")
                .expect("header"),
        )
        .expect("no-store");
    assert_eq!(bypass.cache_status, CacheStatus::Miss);
    assert_eq!(server.requests().len(), 2);
    let no_store_first = client.get(&server.url("/nostore")).expect("nostore first");
    let no_store_second = client.get(&server.url("/nostore")).expect("nostore second");
    assert_eq!(no_store_first.cache_status, CacheStatus::Miss);
    assert_eq!(no_store_second.cache_status, CacheStatus::Miss);
}

#[test]
fn should_revalidate_stale_entry_with_etag_and_304() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/validate" => {
            if request.header("If-None-Match") == Some("\"v1\"") {
                reply(
                    304,
                    &[
                        ("ETag", "\"v1\""),
                        ("Cache-Control", "max-age=60"),
                        ("X-Refreshed", "yes"),
                    ],
                    b"",
                )
            } else {
                reply(
                    200,
                    &[("ETag", "\"v1\""), ("Cache-Control", "max-age=0")],
                    b"validated",
                )
            }
        }
        "/nocache" => {
            if request.header("If-None-Match") == Some("\"n1\"") {
                reply(304, &[("ETag", "\"n1\"")], b"")
            } else {
                reply(
                    200,
                    &[("ETag", "\"n1\""), ("Cache-Control", "no-cache")],
                    b"nocache-body",
                )
            }
        }
        _ => reply(404, &[], b""),
    });
    let mut client = Client::new().expect("client");
    let first = client.get(&server.url("/validate")).expect("first");
    assert_eq!(first.cache_status, CacheStatus::Miss);
    let second = client.get(&server.url("/validate")).expect("revalidated");
    assert_eq!(second.cache_status, CacheStatus::Revalidated);
    assert_eq!(second.status, 200);
    assert_eq!(second.body, b"validated");
    assert_eq!(second.headers.get("X-Refreshed"), Some("yes"));
    let third = client
        .get(&server.url("/validate"))
        .expect("fresh after revalidate");
    assert_eq!(third.cache_status, CacheStatus::Hit);
    assert_eq!(server.requests().len(), 2);
    assert_eq!(server.requests()[1].header("If-None-Match"), Some("\"v1\""));

    let no_cache_first = client.get(&server.url("/nocache")).expect("nocache first");
    assert_eq!(no_cache_first.cache_status, CacheStatus::Miss);
    let no_cache_second = client.get(&server.url("/nocache")).expect("nocache second");
    assert_eq!(no_cache_second.cache_status, CacheStatus::Revalidated);
    assert_eq!(server.requests().len(), 4);
}

#[test]
fn should_separate_cache_variants_with_vary() {
    let server = TestServer::http(|request, _index| {
        let language = request.header("Accept-Language").unwrap_or("none");
        let body = if language == "fr" { "bonjour" } else { "hello" };
        reply(
            200,
            &[
                ("Cache-Control", "max-age=3600"),
                ("Vary", "Accept-Language"),
            ],
            body.as_bytes(),
        )
    });
    let mut client = Client::new().expect("client");
    let en_first = client
        .request(
            Request::get(&server.url("/vary"))
                .expect("request")
                .header("Accept-Language", "en")
                .expect("header"),
        )
        .expect("en first");
    assert_eq!(en_first.cache_status, CacheStatus::Miss);
    assert_eq!(en_first.body, b"hello");
    let fr_first = client
        .request(
            Request::get(&server.url("/vary"))
                .expect("request")
                .header("Accept-Language", "fr")
                .expect("header"),
        )
        .expect("fr first");
    assert_eq!(fr_first.cache_status, CacheStatus::Miss);
    assert_eq!(fr_first.body, b"bonjour");
    let en_second = client
        .request(
            Request::get(&server.url("/vary"))
                .expect("request")
                .header("Accept-Language", "en")
                .expect("header"),
        )
        .expect("en second");
    assert_eq!(en_second.cache_status, CacheStatus::Hit);
    assert_eq!(en_second.body, b"hello");
    assert_eq!(server.requests().len(), 2);
    assert_eq!(en_first.headers.get("Cache-Control"), Some("max-age=3600"));
}

#[test]
fn should_decode_gzip_and_deflate_responses() {
    let expected = fixture("expected.txt");
    let gzip = fixture("body.gz");
    let zlib = fixture("body.zlib");
    let raw = fixture("body.raw");
    let server = TestServer::http(move |request, _index| match request.target.as_str() {
        "/gzip" => reply(200, &[("Content-Encoding", "gzip")], &gzip),
        "/deflate-zlib" => reply(200, &[("Content-Encoding", "deflate")], &zlib),
        "/deflate-raw" => reply(200, &[("Content-Encoding", "deflate")], &raw),
        "/unknown" => reply(200, &[("Content-Encoding", "br")], b"xx"),
        _ => reply(404, &[], b""),
    });
    let mut client = Client::new().expect("client");
    for path in ["/gzip", "/deflate-zlib", "/deflate-raw"] {
        let response = client.get(&server.url(path)).expect("compressed response");
        assert_eq!(response.body, expected, "path {path}");
        assert!(response.headers.get("Content-Encoding").is_some());
    }
    let unsupported = client
        .get(&server.url("/unknown"))
        .expect_err("br unsupported");
    assert_eq!(unsupported.class(), ErrorClass::UnsupportedEncoding);
}

#[test]
fn should_reject_malformed_and_oversized_frames() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/bad-chunk" => b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\nzz\r\nx\r\n".to_vec(),
        "/conflict" => b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\nabc".to_vec(),
        "/bad-length" => b"HTTP/1.1 200 OK\r\nContent-Length: nope\r\nConnection: close\r\n\r\n".to_vec(),
        "/huge-header" => {
            let mut out = b"HTTP/1.1 200 OK\r\nX-Large: ".to_vec();
            out.extend_from_slice(&[b'a'; 100]);
            out.extend_from_slice(b"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            out
        }
        "/many-headers" => b"HTTP/1.1 200 OK\r\nA: 1\r\nB: 2\r\nC: 3\r\nD: 4\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        "/big" => reply(200, &[], &[b'x'; 50]),
        "/bad-gzip" => reply(200, &[("Content-Encoding", "gzip")], &fixture("body.gz")[..10]),
        "/bomb" => reply(200, &[("Content-Encoding", "gzip")], &fixture("zeros.gz")),
        _ => reply(404, &[], b""),
    }
    });
    let mut client = Client::new().expect("client");
    assert_eq!(
        client.get(&server.url("/bad-chunk")).unwrap_err().class(),
        ErrorClass::Protocol
    );
    assert_eq!(
        client.get(&server.url("/conflict")).unwrap_err().class(),
        ErrorClass::Protocol
    );
    assert_eq!(
        client.get(&server.url("/bad-length")).unwrap_err().class(),
        ErrorClass::Protocol
    );
    let header_limits = HttpLimits {
        max_header_line_bytes: 64,
        max_headers: 3,
        max_head_bytes: 256,
        ..HttpLimits::default()
    };
    let mut limited = Client::with_options(options_with_limits(header_limits)).expect("client");
    assert_eq!(
        limited
            .get(&server.url("/huge-header"))
            .unwrap_err()
            .class(),
        ErrorClass::HeaderLimit
    );
    assert_eq!(
        limited
            .get(&server.url("/many-headers"))
            .unwrap_err()
            .class(),
        ErrorClass::HeaderLimit
    );
    let body_limits = options_with_limits(HttpLimits {
        max_body_bytes: 10,
        ..HttpLimits::default()
    });
    let mut tiny = Client::with_options(body_limits).expect("client");
    assert_eq!(
        tiny.get(&server.url("/big")).unwrap_err().class(),
        ErrorClass::BodyLimit
    );
    assert_eq!(
        tiny.get(&server.url("/bomb")).unwrap_err().class(),
        ErrorClass::BodyLimit
    );
    let mut ok = Client::new().expect("client");
    assert_eq!(
        ok.get(&server.url("/bad-gzip")).unwrap_err().class(),
        ErrorClass::Decompression
    );
}

#[test]
fn should_time_out_when_server_stalls() {
    let server = TestServer::http(|_request, _index| {
        std::thread::sleep(Duration::from_millis(600));
        reply(200, &[], b"late")
    });
    let mut client = Client::with_options(ClientOptions {
        connect_timeout: Duration::from_millis(100),
        read_timeout: Duration::from_millis(120),
        request_timeout: Duration::from_millis(200),
        ..ClientOptions::default()
    })
    .expect("client");
    let started = std::time::Instant::now();
    let error = client.get(&server.url("/slow")).expect_err("must time out");
    assert_eq!(error.class(), ErrorClass::Timeout);
    assert!(started.elapsed() < Duration::from_millis(550));
}

#[test]
fn should_decode_closed_delimited_and_check_charset() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/close" => b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nclose-body".to_vec(),
        "/latin1" => reply(
            200,
            &[("Content-Type", "text/html; charset=iso-8859-1")],
            b"abc",
        ),
        "/bad-utf8" => reply(200, &[], &[0xff, 0xfe]),
        "/bom" => reply(200, &[], b"\xef\xbb\xbfhello"),
        _ => reply(404, &[], b""),
    });
    let mut client = Client::new().expect("client");
    let closed = client.get(&server.url("/close")).expect("close-delimited");
    assert_eq!(closed.body, b"close-body");
    let latin1 = client.get(&server.url("/latin1")).expect("latin1 body");
    assert_eq!(
        latin1.text().unwrap_err().class(),
        ErrorClass::UnsupportedCharset
    );
    let invalid = client.get(&server.url("/bad-utf8")).expect("bad utf8");
    assert_eq!(invalid.text().unwrap_err().class(), ErrorClass::InvalidText);
    let bom = client.get(&server.url("/bom")).expect("bom");
    assert_eq!(bom.text().expect("utf8"), "hello");
}

#[test]
fn should_reject_header_injection_in_requests() {
    let error = Request::get("http://example.com/")
        .expect("request")
        .header("X-Test", "value\r\nInjected: yes")
        .expect_err("CRLF must be rejected");
    assert_eq!(error.class(), ErrorClass::InvalidHeader);
    let encoding = vanta::network::http::encode_request(
        Method::Get,
        "/path\r\nX: y",
        "example.com",
        &vanta::network::Headers::new(),
        None,
    )
    .expect_err("target injection");
    assert_eq!(encoding.class(), ErrorClass::Protocol);
}

#[test]
fn should_decompress_valid_streams_and_reject_corruption() {
    let expected = fixture("expected.txt");
    assert_eq!(
        gunzip(&fixture("body.gz"), 100_000).expect("gzip"),
        expected
    );
    assert_eq!(
        zlib_decompress(&fixture("body.zlib"), 100_000).expect("zlib"),
        expected
    );
    assert_eq!(
        inflate_raw(&fixture("body.raw"), 100_000).expect("raw"),
        expected
    );
    assert_eq!(
        inflate_raw(&fixture("body_fixed.raw"), 100_000).expect("fixed"),
        expected
    );
    assert_eq!(
        inflate_raw(&fixture("body_stored.raw"), 100_000).expect("stored"),
        expected
    );
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    let mut gzip = fixture("body.gz");
    let last = gzip.len() - 8;
    if let Some(byte) = gzip.get_mut(last) {
        *byte ^= 0xFF;
    }
    assert_eq!(
        gunzip(&gzip, 100_000).unwrap_err().class(),
        ErrorClass::Decompression
    );
    let truncated = &fixture("body.gz")[..fixture("body.gz").len() - 3];
    assert_eq!(
        gunzip(truncated, 100_000).unwrap_err().class(),
        ErrorClass::Decompression
    );
    assert_eq!(
        gunzip(&fixture("zeros.gz"), 1000).unwrap_err().class(),
        ErrorClass::BodyLimit
    );
    let mut zlib = fixture("body.zlib");
    let end = zlib.len() - 1;
    if let Some(byte) = zlib.get_mut(end) {
        *byte ^= 0x01;
    }
    assert_eq!(
        zlib_decompress(&zlib, 100_000).unwrap_err().class(),
        ErrorClass::Decompression
    );
}
