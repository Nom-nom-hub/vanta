//! Fuzz the gzip/zlib/raw DEFLATE decoders with a bounded output.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vanta_network::compress::{gunzip, inflate_deflate_body, inflate_raw, zlib_decompress};

const MAX_OUTPUT: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    let _ = inflate_raw(data, MAX_OUTPUT);
    let _ = zlib_decompress(data, MAX_OUTPUT);
    let _ = gunzip(data, MAX_OUTPUT);
    let _ = inflate_deflate_body(data, MAX_OUTPUT);
});
