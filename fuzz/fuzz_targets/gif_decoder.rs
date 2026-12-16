//! Fuzz the GIF87a/89a first-frame decoder with bounded image limits.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vanta_renderer::{ImageLimits, decode_gif};

fuzz_target!(|data: &[u8]| {
    let limits = ImageLimits {
        max_width: 512,
        max_height: 512,
        max_pixels: 262_144,
        max_encoded_bytes: 64 * 1024,
    };
    if let Ok(image) = decode_gif(data, &limits) {
        let _ = image.pixels().len();
    }
});
