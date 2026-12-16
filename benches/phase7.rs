//! Phase 7 networking benchmarks using only std timing and public APIs.

use std::hint::black_box;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use vanta::network::http::{
    HttpLimits, Method, encode_request, read_response_body, read_response_head,
};
use vanta::network::{Client, ClientOptions, Headers, gunzip, zlib_decompress};

const ROUNDS: usize = 9;

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/network/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).expect("read fixture")
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    values[values.len() / 2]
}

fn main() {
    let headers = Headers::new();
    let request_bytes = encode_request(
        Method::Get,
        "/bench/resource?with=query",
        "example.test",
        &headers,
        None,
    )
    .expect("encode request");
    let limits = HttpLimits::default();
    let mut response_cl = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 256\r\nConnection: keep-alive\r\nCache-Control: max-age=60\r\nETag: \"bench\"\r\n\r\n".to_vec();
    response_cl.extend_from_slice(&[b'a'; 256]);
    let mut chunked =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n".to_vec();
    for chunk in [64usize, 64, 64, 64] {
        chunked.extend_from_slice(format!("{chunk:x}\r\n").as_bytes());
        chunked.extend(std::iter::repeat_n(b'b', chunk));
        chunked.extend_from_slice(b"\r\n");
    }
    chunked.extend_from_slice(b"0\r\n\r\n");

    // Request serialization.
    let mut round_means = Vec::new();
    for _ in 0..ROUNDS {
        let started = Instant::now();
        for _ in 0..20_000 {
            let bytes = encode_request(
                Method::Get,
                "/bench/resource?with=query",
                "example.test",
                &headers,
                None,
            )
            .expect("encode request");
            black_box(&bytes);
        }
        let elapsed = started.elapsed().as_secs_f64();
        round_means.push(elapsed * 1e9 / 20_000.0);
    }
    println!(
        "request build: median {:.1} ns/request",
        median(round_means)
    );

    // Response head + Content-Length parse.
    let mut round_means = Vec::new();
    for _ in 0..ROUNDS {
        let started = Instant::now();
        for _ in 0..5_000 {
            let mut reader = BufReader::new(response_cl.as_slice());
            let head = read_response_head(&mut reader, &limits).expect("head");
            let response =
                read_response_body(&mut reader, &head, Method::Get, &limits).expect("body");
            black_box(&response);
        }
        let elapsed = started.elapsed().as_secs_f64();
        round_means.push(elapsed * 1e6 / 5_000.0);
    }
    println!(
        "response parse (content-length): median {:.2} us/response",
        median(round_means)
    );

    // Chunked response parse.
    let mut round_means = Vec::new();
    for _ in 0..ROUNDS {
        let started = Instant::now();
        for _ in 0..5_000 {
            let mut reader = BufReader::new(chunked.as_slice());
            let head = read_response_head(&mut reader, &limits).expect("head");
            let response =
                read_response_body(&mut reader, &head, Method::Get, &limits).expect("body");
            black_box(&response);
        }
        let elapsed = started.elapsed().as_secs_f64();
        round_means.push(elapsed * 1e6 / 5_000.0);
    }
    println!(
        "response parse (chunked): median {:.2} us/response",
        median(round_means)
    );

    let gzip_data = fixture("body.gz");
    let zlib_data = fixture("body.zlib");
    let expected = fixture("expected.txt");
    let gzip_output = gunzip(&gzip_data, 1_000_000).expect("gzip fixture");
    assert_eq!(gzip_output, expected);
    let decoded_len = gzip_output.len() as f64;

    let mut round_means = Vec::new();
    for _ in 0..ROUNDS {
        let started = Instant::now();
        for _ in 0..5_000 {
            let output = gunzip(&gzip_data, 1_000_000).expect("gzip");
            black_box(&output);
        }
        let elapsed = started.elapsed().as_secs_f64();
        round_means.push(elapsed * 1e6 / 5_000.0);
    }
    let gzip_us = median(round_means);
    println!(
        "gzip decode: median {:.2} us/decode ({:.1} MB/s, {} -> {} bytes)",
        gzip_us,
        decoded_len / (gzip_us * 1e-6) / 1e6,
        gzip_data.len(),
        gzip_output.len()
    );

    let zlib_output = zlib_decompress(&zlib_data, 1_000_000).expect("zlib fixture");
    assert_eq!(zlib_output, expected);
    let mut round_means = Vec::new();
    for _ in 0..ROUNDS {
        let started = Instant::now();
        for _ in 0..5_000 {
            let output = zlib_decompress(&zlib_data, 1_000_000).expect("zlib");
            black_box(&output);
        }
        let elapsed = started.elapsed().as_secs_f64();
        round_means.push(elapsed * 1e6 / 5_000.0);
    }
    let zlib_us = median(round_means);
    println!(
        "deflate decode: median {:.2} us/decode ({:.1} MB/s, {} -> {} bytes)",
        zlib_us,
        decoded_len / (zlib_us * 1e-6) / 1e6,
        zlib_data.len(),
        zlib_output.len()
    );

    let _ = black_box(request_bytes);

    // Loopback HTTP GET overhead on one reused keep-alive connection.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind bench server");
    let port = listener.local_addr().expect("address").port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let server = thread::spawn(move || {
        let Ok((stream, _)) = listener.accept() else {
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
        let mut writer = match stream.try_clone() {
            Ok(clone) => clone,
            Err(_) => return,
        };
        let mut reader = BufReader::new(stream);
        while !stop_thread.load(Ordering::SeqCst) {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            loop {
                let mut header = String::new();
                match reader.read_line(&mut header) {
                    Ok(0) | Err(_) => return,
                    Ok(_) if header == "\r\n" => break,
                    Ok(_) => {}
                }
            }
            if writer
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: keep-alive\r\n\r\nok",
                )
                .is_err()
            {
                break;
            }
            let _ = writer.flush();
        }
    });
    let options = ClientOptions {
        ..ClientOptions::default()
    };
    let mut client = Client::with_options(options).expect("bench client");
    client.cache_mut().set_enabled(false);
    let url = format!("http://127.0.0.1:{port}/bench");
    let warmup = client.get(&url).expect("warmup request");
    assert_eq!(warmup.status, 200);
    let mut round_means = Vec::new();
    for _ in 0..ROUNDS {
        let started = Instant::now();
        for _ in 0..100 {
            let response = client.get(&url).expect("bench request");
            black_box(response.status);
        }
        let elapsed = started.elapsed().as_secs_f64();
        round_means.push(elapsed * 1e6 / 100.0);
    }
    println!(
        "loopback HTTP GET (keep-alive): median {:.2} us/request",
        median(round_means)
    );
    drop(client);
    stop.store(true, Ordering::SeqCst);
    let _ = server.join();
}
