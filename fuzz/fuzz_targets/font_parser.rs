//! Fuzz the first-party TTF/OTF/WOFF font parser and rasterizer.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vanta_font::{FontFace, FontLimits};

fuzz_target!(|data: &[u8]| {
    let limits = FontLimits {
        max_input_bytes: 64 * 1024,
        max_tables: 64,
        max_glyphs: 1024,
        max_cmap_entries: 4096,
        max_kerning_pairs: 1024,
        max_points_per_glyph: 4096,
        max_raster_dimension: 512,
    };
    if let Ok(face) = FontFace::parse(data, &limits) {
        let _ = face.num_glyphs();
        let _ = face.glyph_index('A');
        let _ = face.rasterize_glyph(1, 32.0);
    }
});
