//! Fuzz Set-Cookie parsing, storage, and matching.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vanta_network::{CookieJar, Url};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(https) = Url::parse("https://example.com/app/page") else {
        return;
    };
    let Ok(http) = Url::parse("http://example.com/app/page") else {
        return;
    };
    let Ok(sub) = Url::parse("https://sub.example.com/app/other") else {
        return;
    };

    let mut jar = CookieJar::new();
    let _ = jar.store_cookie(&https, text);
    let _ = jar.store_cookie(&http, text);
    let _ = jar.store_cookie(&sub, text);
    let _ = jar.cookies_for_url(&https, false);
    let _ = jar.cookie_header(&https, true);
    jar.prune();
});
