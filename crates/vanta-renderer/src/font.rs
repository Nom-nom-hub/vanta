//! Built-in bitmap glyph rasterizer and text advance matching Phase 4
//! `SimpleFontMetrics`.
//!
//! Only printable ASCII (U+0020..=U+007E) has glyph bitmaps. Other characters
//! are not drawn and are counted as missing glyphs; the renderer never invents
//! fake boxes for them. Bold and italic are not rendered differently from
//! regular yet (documented gap).

use std::sync::Arc;

use vanta_font::{BUNDLED_FONTS, FontError, FontFace, FontLimits};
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

/// Loaded font collection used for text measurement and rasterization.
///
/// `entries` holds page-loaded web faces. `bundled_sans` and `bundled_mono`
/// hold the embedded OFL defaults added by [`FontStore::with_bundled_defaults`];
/// [`FontStore::len`] counts only loaded web faces so existing asset summaries
/// stay honest. A store without bundled defaults keeps the bitmap fallback.
#[derive(Clone, Default)]
pub struct FontStore {
    entries: Vec<FontEntry>,
    bundled_sans: Vec<FontEntry>,
    bundled_mono: Vec<FontEntry>,
    bundled_error: Option<String>,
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
            .field("bundled_sans", &self.bundled_sans.len())
            .field("bundled_mono", &self.bundled_mono.len())
            .finish()
    }
}

impl FontStore {
    /// Creates an empty font store with no bundled defaults.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a store containing the embedded OFL default sans and mono faces.
    ///
    /// If an embedded face fails to parse, the error is recorded in
    /// [`Self::bundled_error`] and the store keeps only the faces that parsed.
    #[must_use]
    pub fn with_bundled_defaults() -> Self {
        let mut store = Self::new();
        if let Err(error) = store.insert_bundled_defaults() {
            store.bundled_error = Some(error.to_string());
        }
        store
    }

    /// Parses and registers the embedded OFL default faces.
    ///
    /// # Errors
    /// Returns a typed parsing error without replacing existing defaults.
    pub fn insert_bundled_defaults(&mut self) -> Result<(), FontError> {
        let mut sans = Vec::with_capacity(3);
        let mut mono = Vec::with_capacity(2);
        for bundled in BUNDLED_FONTS {
            let face = bundled.load()?;
            let entry = FontEntry {
                family: bundled.family().to_ascii_lowercase(),
                weight: bundled.weight(),
                italic: false,
                face,
            };
            if bundled.is_monospace() {
                mono.push(entry);
            } else {
                sans.push(entry);
            }
        }
        self.bundled_sans = sans;
        self.bundled_mono = mono;
        self.bundled_error = None;
        Ok(())
    }

    /// Error recorded while loading embedded defaults, when any.
    #[must_use]
    pub fn bundled_error(&self) -> Option<&str> {
        self.bundled_error.as_deref()
    }

    /// True when embedded default faces are available.
    #[must_use]
    pub fn has_bundled_defaults(&self) -> bool {
        !self.bundled_sans.is_empty() || !self.bundled_mono.is_empty()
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
    ///
    /// Web-loaded faces win over bundled defaults for the same family name.
    /// Generic families and unmatched named families fall back to the embedded
    /// default sans or mono face; a store without bundled defaults returns
    /// `None` so the caller can use the bitmap fallback.
    #[must_use]
    pub fn select(
        &self,
        families: &[FontFamily],
        weight: f32,
        italic: bool,
    ) -> Option<Arc<FontFace>> {
        for family in families {
            match family {
                FontFamily::Named(name) => {
                    let wanted = normalize_family(name);
                    if let Some(face) = select_named(&self.entries, &wanted, weight, italic) {
                        return Some(face);
                    }
                    if let Some(face) = select_named(&self.bundled_sans, &wanted, weight, italic) {
                        return Some(face);
                    }
                    if let Some(face) = select_named(&self.bundled_mono, &wanted, weight, italic) {
                        return Some(face);
                    }
                }
                FontFamily::Generic(generic) => {
                    let pool = if matches!(
                        generic,
                        vanta_style::GenericFamily::Monospace
                            | vanta_style::GenericFamily::UiMonospace
                    ) {
                        &self.bundled_mono
                    } else {
                        &self.bundled_sans
                    };
                    if let Some(face) = select_best(pool, weight, italic) {
                        return Some(face);
                    }
                }
            }
        }
        select_best(&self.bundled_sans, weight, italic)
            .or_else(|| select_best(&self.bundled_mono, weight, italic))
    }

    /// Measures text with a named CSS family using loaded faces and bundled
    /// defaults, falling back to built-in bitmap advances only when the store
    /// has no faces.
    #[must_use]
    pub fn measure_family(
        &self,
        family: &str,
        weight: f32,
        italic: bool,
        text: &str,
        font_size: f32,
    ) -> f32 {
        let families = [FontFamily::Named(family.to_string())];
        self.select(&families, weight, italic).map_or_else(
            || BuiltInFont::text_width(text, font_size),
            |face| face.text_advance(text, font_size),
        )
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

fn normalize_family(name: &str) -> String {
    name.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_ascii_lowercase()
}

fn select_named(
    entries: &[FontEntry],
    wanted: &str,
    weight: f32,
    italic: bool,
) -> Option<Arc<FontFace>> {
    let mut best: Option<&FontEntry> = None;
    let mut best_score = f32::INFINITY;
    for entry in entries {
        if entry.family != wanted {
            continue;
        }
        let score = face_score(entry, weight, italic);
        if score < best_score {
            best_score = score;
            best = Some(entry);
        }
    }
    best.map(|entry| Arc::clone(&entry.face))
}

fn select_best(entries: &[FontEntry], weight: f32, italic: bool) -> Option<Arc<FontFace>> {
    let mut best: Option<&FontEntry> = None;
    let mut best_score = f32::INFINITY;
    for entry in entries {
        let score = face_score(entry, weight, italic);
        if score < best_score {
            best_score = score;
            best = Some(entry);
        }
    }
    best.map(|entry| Arc::clone(&entry.face))
}

fn face_score(entry: &FontEntry, weight: f32, italic: bool) -> f32 {
    let style_mismatch = if entry.italic == italic { 0.0 } else { 1000.0 };
    style_mismatch + (entry.weight - weight).abs()
}

#[cfg(test)]
mod bundled_store_tests {
    use super::*;

    #[test]
    fn should_use_embedded_faces_only_after_bundled_defaults_are_installed() {
        let empty = FontStore::new();
        assert!(!empty.has_bundled_defaults());
        assert_eq!(empty.len(), 0);
        assert!(
            empty
                .select(
                    &[FontFamily::Named("Space Grotesk".to_string())],
                    400.0,
                    false
                )
                .is_none()
        );

        let store = FontStore::with_bundled_defaults();
        assert!(store.has_bundled_defaults());
        assert_eq!(store.len(), 0, "bundled faces are not web-loaded entries");
        let sans = store
            .select(
                &[FontFamily::Named("Space Grotesk".to_string())],
                400.0,
                false,
            )
            .expect("bundled sans");
        let fallback = store
            .select(
                &[FontFamily::Named("Unmatched Face".to_string())],
                400.0,
                false,
            )
            .expect("unmatched families fall back to bundled sans");
        assert!(Arc::ptr_eq(&sans, &fallback));
        let mono = store
            .select(
                &[FontFamily::Generic(vanta_style::GenericFamily::Monospace)],
                400.0,
                false,
            )
            .expect("bundled mono");
        let mono_named = store
            .select(
                &[FontFamily::Named("JetBrains Mono".to_string())],
                400.0,
                false,
            )
            .expect("named bundled mono");
        assert!(Arc::ptr_eq(&mono, &mono_named));
        assert!(sans.text_advance("VANTA", 16.0) > 0.0);
        assert!(mono.text_advance("VANTA", 16.0) > 0.0);
        assert!(
            store.measure_family("JetBrains Mono", 500.0, false, "https://vanta.test/", 12.0) > 0.0
        );
        assert!(
            store
                .select(
                    &[FontFamily::Named("JetBrains Mono".to_string())],
                    700.0,
                    false
                )
                .is_some(),
            "weight matching clamps to the nearest bundled face"
        );
    }
}
