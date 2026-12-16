//! Fuzz the HTTP/1.x response head and body framing parsers.
#![no_main]

use std::io::{BufReader, Cursor};

use libfuzzer_sys::fuzz_target;
use vanta_network::http::{HttpLimits, Method, read_response_body, read_response_head};

fuzz_target!(|data: &[u8]| {
    // Keep limits small so each fuzz case stays fast and bounded.
    let limits = HttpLimits {
        max_head_bytes: 4096,
        max_headers: 32,
        max_header_line_bytes: 1024,
        max_body_bytes: 8192,
    };
    let mut reader = BufReader::new(Cursor::new(data));
    if let Ok(head) = read_response_head(&mut reader, &limits) {
        // Exercise body framing for GET (not HEAD) on the bytes left after the head.
        if let Ok(response) = read_response_body(&mut reader, &head, Method::Get, &limits) {
            let _ = response.status();
            let _ = response.body.len();
        }
        // Also exercise the HEAD no-body path.
        let mut head_reader = BufReader::new(Cursor::new(data));
        if let Ok(_head) = read_response_head(&mut head_reader, &limits) {
            let mut rest = BufReader::new(Cursor::new(data));
            if let Ok(parsed_head) = read_response_head(&mut rest, &limits) {
                let _ = read_response_body(&mut rest, &parsed_head, Method::Head, &limits);
            }
        }
    }
});
