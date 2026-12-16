//! Fuzz the WebP container validator with bounded image limits.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vanta_renderer::{ImageLimits, decode_webp};

fuzz_target!(|data: &[u8]| {
    let limits = ImageLimits {
        max_width: 512,
        max_height: 512,
        max_pixels: 262_144,
        max_encoded_bytes: 64 * 1024,
    };
    let _ = decode_webp(data, &limits);
});
