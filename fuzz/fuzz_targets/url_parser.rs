//! Fuzz the URL parser and relative URL resolver.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vanta_network::Url;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = Url::parse(text);
        if let Ok(base) = Url::parse("https://example.com/a/b?q=1#frag") {
            if let Ok(joined) = base.join(text) {
                let _ = joined.as_string();
                let _ = joined.origin();
                let _ = joined.without_fragment();
            }
        }
        if let Ok(base) = Url::parse("http://127.0.0.1:8080/") {
            let _ = base.join(text);
        }
    }
});
