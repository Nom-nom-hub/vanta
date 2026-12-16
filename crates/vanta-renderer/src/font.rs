//! Built-in bitmap glyph rasterizer and text advance matching Phase 4
//! `SimpleFontMetrics`.
//!
//! Only printable ASCII (U+0020..=U+007E) has glyph bitmaps. Other characters
//! are not drawn and are counted as missing glyphs; the renderer never invents
//! fake boxes for them. Bold and italic are not rendered differently from
//! regular yet (documented gap).

use crate::font_data::{ASCII_5X7, GLYPH_COLUMNS, GLYPH_ROWS};

/// Glyph bitmap width in cells.
pub const GLYPH_WIDTH: usize = GLYPH_COLUMNS;
/// Glyph bitmap height in cells.
pub const GLYPH_HEIGHT: usize = GLYPH_ROWS;

/// Built-in deterministic bitmap font.
#[derive(Debug, Clone, Copy, Default)]
pub struct BuiltInFont;

impl BuiltInFont {
    /// Creates the built-in font.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Returns the 7 bitmap rows for a character, or `None` when the
    /// character has no built-in glyph.
    #[must_use]
    pub fn glyph_rows(ch: char) -> Option<[&'static str; GLYPH_HEIGHT]> {
        let code = ch as u32;
        if (0x20..=0x7E).contains(&code) {
            Some(ASCII_5X7[(code - 0x20) as usize])
        } else {
            None
        }
    }

    /// Returns true when the character has a blank glyph (space).
    #[must_use]
    pub fn is_blank(ch: char) -> bool {
        ch == ' '
    }

    /// Advance width in CSS pixels for a single character.
    ///
    /// This follows the documented `SimpleFontMetrics` quarter-em table so
    /// glyph pen positions agree with Phase 4 line-break geometry.
    #[must_use]
    pub fn char_advance(ch: char, font_size: f32) -> f32 {
        quarter_em(ch) * font_size / 4.0
    }

    /// Width of a string in CSS pixels using the quarter-em table.
    #[must_use]
    pub fn text_width(text: &str, font_size: f32) -> f32 {
        text.chars().map(quarter_em).sum::<f32>() * font_size / 4.0
    }

    /// Bitmap scaling for a font size: vertical ink height in pixels and
    /// horizontal ink width for one character's advance.
    fn glyph_extent(advance: f32, font_size: f32) -> (i32, i32) {
        let height = (font_size * 0.75).round().max(1.0) as i32;
        let width = (advance * 0.85).round().max(1.0) as i32;
        (width.min(height * GLYPH_HEIGHT as i32), height)
    }

    /// Rasterizes one glyph into `target` using an alpha mask callback.
    ///
    /// `pen_x` is the left edge of the character cell in device pixels and
    /// `baseline` is the baseline in device pixels. `target` receives
    /// `(x, y)` device pixel coordinates for every inked pixel. Returns the
    /// integer advance or `None` if the character has no glyph.
    pub fn rasterize_glyph(
        ch: char,
        pen_x: i32,
        baseline: i32,
        advance_px: f32,
        font_size_px: f32,
        mut target: impl FnMut(i32, i32),
    ) -> Option<()> {
        let rows = Self::glyph_rows(ch)?;
        if ch == ' ' {
            return Some(());
        }
        let (glyph_w, glyph_h) = Self::glyph_extent(advance_px, font_size_px);
        if glyph_w <= 0 || glyph_h <= 0 {
            return Some(());
        }
        let left = pen_x + ((advance_px.round() as i32 - glyph_w) / 2);
        let top = baseline - glyph_h;
        for dy in 0..glyph_h {
            let src_y = (dy as usize * GLYPH_HEIGHT) / glyph_h as usize;
            let row = rows[src_y];
            let row_bytes = row.as_bytes();
            if row_bytes.len() != GLYPH_WIDTH {
                continue;
            }
            for dx in 0..glyph_w {
                let src_x = (dx as usize * GLYPH_WIDTH) / glyph_w as usize;
                if row_bytes.get(src_x) == Some(&b'#') {
                    target(left + dx, top + dy);
                }
            }
        }
        Some(())
    }
}

fn quarter_em(ch: char) -> f32 {
    if !ch.is_ascii() {
        return 4.0;
    }
    match ch {
        ' ' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | 'i' | 'l' | 'I' => 1.0,
        '0'..='9' => 2.0,
        'a'..='z' => {
            if matches!(ch, 'm' | 'w') {
                3.0
            } else {
                2.0
            }
        }
        'A'..='Z' | '@' => 3.0,
        _ => 2.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_have_seven_by_five_glyph_bitmaps_for_all_printable_ascii() {
        for code in 0x20_u32..=0x7E {
            let ch = char::from_u32(code).unwrap();
            let rows = BuiltInFont::glyph_rows(ch).expect("printable ASCII glyph");
            assert_eq!(rows.len(), GLYPH_HEIGHT, "rows for {ch:?}");
            for row in rows {
                assert_eq!(row.len(), GLYPH_WIDTH, "columns for {ch:?}");
                assert!(
                    row.bytes().all(|byte| byte == b'#' || byte == b'.'),
                    "invalid bitmap cell for {ch:?}: {row:?}"
                );
            }
        }
    }

    #[test]
    fn should_report_no_glyph_for_non_ascii_characters() {
        assert!(BuiltInFont::glyph_rows('é').is_none());
        assert!(BuiltInFont::glyph_rows('\u{4e2d}').is_none());
    }

    #[test]
    fn should_match_simple_font_metrics_quarter_em_advances() {
        // Same table as vanta_layout::SimpleFontMetrics.
        assert!((BuiltInFont::char_advance('a', 16.0) - 8.0).abs() < f32::EPSILON);
        assert!((BuiltInFont::char_advance('i', 16.0) - 4.0).abs() < f32::EPSILON);
        assert!((BuiltInFont::char_advance('W', 16.0) - 12.0).abs() < f32::EPSILON);
        assert!((BuiltInFont::char_advance(' ', 16.0) - 4.0).abs() < f32::EPSILON);
        assert!((BuiltInFont::text_width("ab", 16.0) - 16.0).abs() < f32::EPSILON);
    }
}
