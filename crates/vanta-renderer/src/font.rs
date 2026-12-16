//! Built-in bitmap glyph rasterizer and text advance matching Phase 4
//! `SimpleFontMetrics`.
//!
//! Only printable ASCII (U+0020..=U+007E) has glyph bitmaps. Other characters
//! are not drawn and are counted as missing glyphs; the renderer never invents
//! fake boxes for them. Bold and italic are not rendered differently from
//! regular yet (documented gap).

use std::sync::Arc;

use vanta_font::{FontError, FontFace, FontLimits};
use vanta_style::{FontFamily, FontStyle};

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

/// Loaded web-font collection used for text measurement and rasterization.
#[derive(Clone, Default)]
pub struct FontStore {
    entries: Vec<FontEntry>,
}

#[derive(Clone)]
struct FontEntry {
    family: String,
    weight: f32,
    italic: bool,
    face: Arc<FontFace>,
}

impl std::fmt::Debug for FontStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontStore")
            .field("len", &self.entries.len())
            .finish()
    }
}

impl FontStore {
    /// Creates an empty font store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses font bytes and registers a face under a CSS family name.
    ///
    /// # Errors
    /// Returns a typed font parsing error; no partial face is stored.
    pub fn insert_bytes(
        &mut self,
        family: &str,
        weight: f32,
        italic: bool,
        bytes: &[u8],
    ) -> Result<(), FontError> {
        let face = FontFace::parse(bytes, &FontLimits::default())?;
        self.entries.push(FontEntry {
            family: family
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_ascii_lowercase(),
            weight: weight.clamp(1.0, 1000.0),
            italic,
            face: Arc::new(face),
        });
        Ok(())
    }

    /// Number of loaded faces.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns true when no web font is loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Selects the closest loaded face for a CSS family list, weight, and style.
    #[must_use]
    pub fn select(
        &self,
        families: &[FontFamily],
        weight: f32,
        italic: bool,
    ) -> Option<Arc<FontFace>> {
        for family in families {
            let FontFamily::Named(name) = family else {
                continue;
            };
            let wanted = name
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_ascii_lowercase();
            let mut best: Option<&FontEntry> = None;
            let mut best_score = f32::INFINITY;
            for entry in &self.entries {
                if entry.family != wanted {
                    continue;
                }
                let style_mismatch = if entry.italic == italic { 0.0 } else { 1000.0 };
                let score = style_mismatch + (entry.weight - weight).abs();
                if score < best_score {
                    best_score = score;
                    best = Some(entry);
                }
            }
            if let Some(entry) = best {
                return Some(Arc::clone(&entry.face));
            }
        }
        None
    }

    /// Selects a face from a style's computed font properties.
    #[must_use]
    pub fn select_style(&self, style: &vanta_style::ComputedStyle) -> Option<Arc<FontFace>> {
        self.select(
            &style.font_family,
            style.font_weight,
            style.font_style != FontStyle::Normal,
        )
    }

    /// Measures text in CSS pixels with a matching loaded face, or `None` when
    /// no loaded face matches (caller falls back to the built-in metrics).
    #[must_use]
    pub fn measure_text(&self, style: &vanta_style::ComputedStyle, text: &str) -> Option<f32> {
        let face = self.select_style(style)?;
        Some(face.text_advance(text, style.font_size))
    }

    /// Line height from the face metrics in CSS pixels, when a face matches.
    #[must_use]
    pub fn face_line_height(&self, style: &vanta_style::ComputedStyle) -> Option<f32> {
        let face = self.select_style(style)?;
        Some(face.line_height() * style.font_size)
    }
}
