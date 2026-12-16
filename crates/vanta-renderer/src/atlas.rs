//! Pure glyph/image atlas packing, UV math, and upload row layout shared by the
//! wgpu renderer, the window presenter, and software comparison tests.
//!
//! Nothing here depends on wgpu or a display. The GPU backend only creates a
//! texture and uploads [`AtlasUpload`] with the exact row pitch computed here.

use std::collections::HashMap;
use std::sync::Arc;

use vanta_font::FontFace;

use crate::display_list::{DisplayList, DrawCommand, ImageId};
use crate::font::{BuiltInFont, FontStore};
use crate::image::ImageStore;

/// Side length of the square RGBA8 atlas texture in texels.
pub const ATLAS_SIZE: u32 = 2048;

/// Alignment required for texture/image copy rows by WebGPU.
pub const COPY_BYTES_PER_ROW_ALIGNMENT: u32 = 256;

/// Row pitch in bytes for an RGBA8 atlas of `width` texels, rounded up to the
/// WebGPU copy alignment.
#[must_use]
pub const fn atlas_row_pitch(width: u32) -> u32 {
    let unpadded = width * 4;
    unpadded.div_ceil(COPY_BYTES_PER_ROW_ALIGNMENT) * COPY_BYTES_PER_ROW_ALIGNMENT
}

/// Computes half-texel-inset UV coordinates for a texel rectangle in an atlas.
///
/// The returned order is `[u0, v0, u1, v1]` for the rectangle's top-left and
/// bottom-right corners. Coordinates are normalized by the atlas size once.
#[must_use]
pub fn glyph_uv(x: u32, y: u32, w: u32, h: u32, atlas_size: u32) -> [f32; 4] {
    let size = atlas_size as f32;
    [
        (x as f32 + 0.5) / size,
        (y as f32 + 0.5) / size,
        ((x + w) as f32 - 0.5) / size,
        ((y + h) as f32 - 0.5) / size,
    ]
}

/// Tight RGBA8 atlas pixels plus the lookup tables emitted by the renderer.
pub struct PackedAtlas {
    /// Atlas side length in texels.
    pub size: u32,
    /// Tightly packed RGBA8 rows (`size * size * 4` bytes).
    pub bytes: Vec<u8>,
    /// UVs of the reserved opaque white texel.
    pub white_uv: [f32; 4],
    /// Decoded image UVs keyed by image id.
    pub image_uvs: HashMap<ImageId, [f32; 4]>,
    /// Built-in bitmap glyph UVs keyed by character.
    pub glyph_uvs: HashMap<char, [f32; 4]>,
    /// Real font glyph placements keyed by `(face pointer, glyph id, size key)`.
    pub real_glyphs: HashMap<RealGlyphKey, RealGlyph>,
}

/// Key for one rasterized glyph in the atlas.
pub type RealGlyphKey = (usize, u16, u32);

/// Placement of one rasterized real-font glyph.
#[derive(Clone, Copy, Debug)]
pub struct RealGlyph {
    /// Atlas UV rectangle.
    pub uv: [f32; 4],
    /// Bitmap width in device pixels.
    pub width: u32,
    /// Bitmap height in device pixels.
    pub height: u32,
    /// Horizontal offset from pen to bitmap left.
    pub left: i32,
    /// Vertical distance from baseline up to bitmap top.
    pub top: i32,
    /// Horizontal advance in device pixels.
    pub advance: f32,
}

/// Padded upload buffer and row layout for `queue.write_texture`.
pub struct AtlasUpload {
    /// Atlas width in texels.
    pub width: u32,
    /// Atlas height in texels.
    pub height: u32,
    /// Padded bytes per row (multiple of 256).
    pub bytes_per_row: u32,
    /// Rows per image.
    pub rows_per_image: u32,
    /// Padded RGBA8 bytes.
    pub data: Vec<u8>,
}

/// Converts tight RGBA8 rows into the padded copy layout used for GPU upload.
#[must_use]
pub fn atlas_upload_layout(packed: &PackedAtlas) -> AtlasUpload {
    let width = packed.size;
    let height = packed.size;
    let bytes_per_row = atlas_row_pitch(width);
    let unpadded = (width * 4) as usize;
    let mut data = vec![0u8; bytes_per_row as usize * height as usize];
    for row in 0..height as usize {
        let src_start = row * unpadded;
        let dst_start = row * bytes_per_row as usize;
        if let Some(src) = packed.bytes.get(src_start..src_start + unpadded)
            && let Some(dst) = data.get_mut(dst_start..dst_start + unpadded)
        {
            dst.copy_from_slice(src);
        }
    }
    AtlasUpload {
        width,
        height,
        bytes_per_row,
        rows_per_image: height,
        data,
    }
}

struct RealGlyphRequest {
    key: RealGlyphKey,
    face: Arc<FontFace>,
    size_px: f32,
}

/// Packs visible glyphs and images from `list`/`images` into an RGBA8 atlas.
#[must_use]
pub fn pack_atlas(
    list: &DisplayList,
    images: &ImageStore,
    fonts: &FontStore,
    scale: f32,
) -> PackedAtlas {
    let atlas_size = ATLAS_SIZE;
    let mut bytes = vec![0u8; (atlas_size * atlas_size * 4) as usize];
    // Reserve texel (0,0) as opaque white for solid-color quads.
    bytes[0..4].copy_from_slice(&[255, 255, 255, 255]);
    let mut cursor_x = 1u32;
    let mut cursor_y = 0u32;
    let mut row_height = 1u32;

    let white_uv = glyph_uv(0, 0, 1, 1, atlas_size);

    let mut glyph_uvs = HashMap::new();
    let mut chars: Vec<char> = Vec::new();
    let mut requests: Vec<RealGlyphRequest> = Vec::new();
    for command in &list.commands {
        if let DrawCommand::TextRun {
            text,
            font_size,
            font_family,
            font_weight,
            font_italic,
            ..
        } = command
        {
            if let Some(face) = fonts.select(font_family, *font_weight, *font_italic) {
                let face_key = Arc::as_ptr(&face) as usize;
                let size_px = *font_size * scale;
                let size_key = (size_px * 100.0).round() as u32;
                for ch in text.chars() {
                    if let Some(glyph) = face.glyph_index(ch) {
                        let key = (face_key, glyph, size_key);
                        if !requests.iter().any(|request| request.key == key) {
                            requests.push(RealGlyphRequest {
                                key,
                                face: Arc::clone(&face),
                                size_px,
                            });
                        }
                    }
                }
            } else {
                for ch in text.chars() {
                    if ch != ' ' && BuiltInFont::glyph_rows(ch).is_some() && !chars.contains(&ch) {
                        chars.push(ch);
                    }
                }
            }
        }
    }
    chars.sort_unstable();
    for ch in chars {
        let Some(rows) = BuiltInFont::glyph_rows(ch) else {
            continue;
        };
        if cursor_x + 5 > atlas_size {
            cursor_x = 0;
            cursor_y += row_height;
            row_height = 0;
        }
        if cursor_y + 7 > atlas_size {
            break;
        }
        let (x, y) = (cursor_x, cursor_y);
        cursor_x += 5;
        row_height = row_height.max(7);
        for (row_index, row) in rows.iter().enumerate() {
            for (col_index, cell) in row.bytes().enumerate() {
                let index =
                    ((y as usize + row_index) * atlas_size as usize + x as usize + col_index) * 4;
                if cell == b'#'
                    && let Some(pixel) = bytes.get_mut(index..index + 4)
                {
                    pixel.copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        glyph_uvs.insert(ch, glyph_uv(x, y, 5, 7, atlas_size));
    }

    let mut real_glyphs = HashMap::new();
    for request in requests {
        let Some(glyph) = request.face.rasterize_glyph(request.key.1, request.size_px) else {
            continue;
        };
        let width = glyph.width;
        let height = glyph.height;
        let uv = if width > 0 && height > 0 {
            if cursor_x + width > atlas_size {
                cursor_x = 0;
                cursor_y += row_height.max(1);
                row_height = 0;
            }
            if cursor_y + height > atlas_size {
                continue;
            }
            let (x, y) = (cursor_x, cursor_y);
            cursor_x += width;
            row_height = row_height.max(height);
            for row in 0..height {
                for col in 0..width {
                    let coverage = glyph
                        .coverage
                        .get((row * width + col) as usize)
                        .copied()
                        .unwrap_or(0);
                    if coverage == 0 {
                        continue;
                    }
                    let index = ((y as usize + row as usize) * atlas_size as usize
                        + x as usize
                        + col as usize)
                        * 4;
                    if let Some(pixel) = bytes.get_mut(index..index + 4) {
                        pixel.copy_from_slice(&[255, 255, 255, coverage]);
                    }
                }
            }
            glyph_uv(x, y, width, height, atlas_size)
        } else {
            [0.0, 0.0, 0.0, 0.0]
        };
        real_glyphs.insert(
            request.key,
            RealGlyph {
                uv,
                width,
                height,
                left: glyph.left,
                top: glyph.top,
                advance: glyph.advance,
            },
        );
    }

    let mut image_uvs = HashMap::new();
    for id in 0..images.len() {
        let image_id = ImageId(id);
        let Some(image) = images.get(image_id) else {
            continue;
        };
        if image.width() > atlas_size || image.height() > atlas_size {
            continue;
        }
        if cursor_x + image.width() > atlas_size {
            cursor_x = 0;
            cursor_y += row_height;
            row_height = 0;
        }
        if cursor_y + image.height() > atlas_size {
            continue;
        }
        let (x, y) = (cursor_x, cursor_y);
        cursor_x += image.width();
        row_height = row_height.max(image.height());
        for iy in 0..image.height() {
            for ix in 0..image.width() {
                if let Some(pixel) = image.pixel(ix, iy) {
                    let index = ((y as usize + iy as usize) * atlas_size as usize
                        + x as usize
                        + ix as usize)
                        * 4;
                    if let Some(dst) = bytes.get_mut(index..index + 4) {
                        dst.copy_from_slice(&pixel);
                    }
                }
            }
        }
        image_uvs.insert(
            image_id,
            glyph_uv(x, y, image.width(), image.height(), atlas_size),
        );
    }

    PackedAtlas {
        size: atlas_size,
        bytes,
        white_uv,
        image_uvs,
        glyph_uvs,
        real_glyphs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_normalize_atlas_uvs_once_with_half_texel_inset() {
        let uv = glyph_uv(10, 20, 4, 6, 2048);
        let close = |actual: f32, expected: f32| {
            assert!(
                (actual - expected).abs() < 1e-7,
                "expected {expected}, got {actual}"
            );
        };
        close(uv[0], 10.5 / 2048.0);
        close(uv[1], 20.5 / 2048.0);
        close(uv[2], 13.5 / 2048.0);
        close(uv[3], 25.5 / 2048.0);
        assert_eq!(glyph_uv(0, 0, 1, 1, 2048), [0.5 / 2048.0; 4]);
    }

    #[test]
    fn should_pad_upload_rows_to_copy_alignment() {
        assert_eq!(
            COPY_BYTES_PER_ROW_ALIGNMENT,
            wgpu::COPY_BYTES_PER_ROW_ALIGNMENT
        );
        assert_eq!(atlas_row_pitch(100), 512);
        assert_eq!(atlas_row_pitch(2048), 8192);
        let size = 100u32;
        let mut bytes = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            let start = (y * size * 4) as usize;
            bytes[start..start + 4].copy_from_slice(&[y as u8, 7, 9, 11]);
        }
        let packed = PackedAtlas {
            size,
            bytes,
            white_uv: glyph_uv(0, 0, 1, 1, size),
            image_uvs: HashMap::new(),
            glyph_uvs: HashMap::new(),
            real_glyphs: HashMap::new(),
        };
        let upload = atlas_upload_layout(&packed);
        assert_eq!(upload.bytes_per_row, 512);
        assert_eq!(upload.data.len(), 512 * size as usize);
        for y in 0..size {
            let offset = y as usize * 512;
            assert_eq!(&upload.data[offset..offset + 4], &[y as u8, 7, 9, 11]);
        }
    }
}
