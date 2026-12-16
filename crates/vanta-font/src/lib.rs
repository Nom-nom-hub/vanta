#![forbid(unsafe_code)]
//! VANTA first-party font engine.
//!
//! Parses TTF, OpenType (`OTTO`) and WOFF containers with bounded, checked
//! reads; exposes em-normalized metrics, Unicode `cmap` lookup, horizontal
//! advances, optional `kern` pairs, and rasterizes glyph outlines to 8-bit
//! alpha coverage using a supersampled scanline rasterizer. WOFF2, CFF2,
//! variable fonts, complex shaping (ligatures, bidi, mark positioning) and
//! color/bitmap glyph tables are not implemented.

pub mod bundled;
mod cff;
mod outline;
mod raster;
mod reader;
mod sfnt;
mod tables;

use std::fmt;

pub use bundled::{BUNDLED_FONTS, BundledFace, DEFAULT_MONO_FAMILY, DEFAULT_SANS_FAMILY};
pub use raster::RasterizedGlyph;

use tables::FontTables;

/// Maximum nesting depth for composite glyph components.
pub(crate) const MAX_COMPONENT_DEPTH: usize = 8;
/// Maximum number of components in one composite glyph.
pub(crate) const MAX_COMPONENTS: usize = 64;

/// Resource limits applied to untrusted font bytes and rasterization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontLimits {
    /// Maximum encoded input size in bytes.
    pub max_input_bytes: usize,
    /// Maximum number of SFNT/WOFF tables.
    pub max_tables: usize,
    /// Maximum number of glyphs.
    pub max_glyphs: usize,
    /// Maximum Unicode-to-glyph mappings retained from `cmap`.
    pub max_cmap_entries: usize,
    /// Maximum kerning pairs retained from `kern`.
    pub max_kerning_pairs: usize,
    /// Maximum points in one glyph (including composite components).
    pub max_points_per_glyph: usize,
    /// Maximum rasterized glyph bitmap width or height in pixels.
    pub max_raster_dimension: u32,
}

impl Default for FontLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 16 * 1024 * 1024,
            max_tables: 128,
            max_glyphs: usize::from(u16::MAX),
            max_cmap_entries: 262_144,
            max_kerning_pairs: 65_536,
            max_points_per_glyph: 8192,
            max_raster_dimension: 2048,
        }
    }
}

/// Typed font parsing and rasterization error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// Input exceeds `FontLimits::max_input_bytes`.
    InputTooLarge,
    /// Container header or table directory is invalid.
    InvalidContainer(&'static str),
    /// One table is malformed or truncated.
    InvalidTable(&'static str),
    /// A required table is absent.
    MissingTable(&'static str),
    /// Valid but unimplemented format or feature.
    Unsupported(&'static str),
    /// A glyph outline could not be decoded safely.
    GlyphOutline(&'static str),
    /// A configured limit was exceeded.
    LimitExceeded(&'static str),
    /// WOFF compressed table failed to decompress.
    Decompression,
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge => write!(f, "font input exceeds the size limit"),
            Self::InvalidContainer(message) => write!(f, "invalid font container: {message}"),
            Self::InvalidTable(message) => write!(f, "invalid font table: {message}"),
            Self::MissingTable(name) => write!(f, "missing required font table: {name}"),
            Self::Unsupported(message) => write!(f, "unsupported font feature: {message}"),
            Self::GlyphOutline(message) => write!(f, "invalid glyph outline: {message}"),
            Self::LimitExceeded(message) => write!(f, "font limit exceeded: {message}"),
            Self::Decompression => write!(f, "WOFF table decompression failed"),
        }
    }
}

impl std::error::Error for FontError {}

/// A parsed font face ready for metrics queries and glyph rasterization.
///
/// All metrics returned by methods on this type are normalized to the em
/// square (divide font units by `units_per_em`) unless a method says
/// otherwise. Multiply by a pixel font size to obtain CSS/device pixels.
pub struct FontFace {
    tables: FontTables,
    limits: FontLimits,
}

impl fmt::Debug for FontFace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FontFace")
            .field("units_per_em", &self.units_per_em())
            .field("num_glyphs", &self.num_glyphs())
            .finish()
    }
}

impl FontFace {
    /// Parses a TTF, OTF (glyf or CFF outlines), or uncompressed/WOFF container.
    ///
    /// # Errors
    /// Returns a typed `FontError` for malformed, truncated, oversized, or
    /// unsupported font data. No input-dependent panic or allocation occurs
    /// before the corresponding limit check.
    pub fn parse(bytes: &[u8], limits: &FontLimits) -> Result<Self, FontError> {
        let tables = sfnt::parse_tables(bytes, limits)?;
        let parsed = FontTables::parse(&tables, limits)?;
        Ok(Self {
            tables: parsed,
            limits: *limits,
        })
    }

    /// Parses with default limits.
    ///
    /// # Errors
    /// See [`FontFace::parse`].
    pub fn parse_default(bytes: &[u8]) -> Result<Self, FontError> {
        Self::parse(bytes, &FontLimits::default())
    }

    /// Design units per em.
    #[must_use]
    pub fn units_per_em(&self) -> u16 {
        self.tables.units_per_em
    }

    /// Ascender in em units (usually positive).
    #[must_use]
    pub fn ascender(&self) -> f32 {
        self.tables.ascender / f32::from(self.tables.units_per_em)
    }

    /// Descender in em units (usually negative).
    #[must_use]
    pub fn descender(&self) -> f32 {
        self.tables.descender / f32::from(self.tables.units_per_em)
    }

    /// Line gap in em units.
    #[must_use]
    pub fn line_gap(&self) -> f32 {
        self.tables.line_gap / f32::from(self.tables.units_per_em)
    }

    /// Recommended line height in em units: ascender - descender + line gap.
    #[must_use]
    pub fn line_height(&self) -> f32 {
        (self.tables.ascender - self.tables.descender + self.tables.line_gap)
            / f32::from(self.tables.units_per_em)
    }

    /// Number of glyphs in the font.
    #[must_use]
    pub fn num_glyphs(&self) -> u16 {
        self.tables.num_glyphs
    }

    /// Maps a Unicode scalar value to a non-zero glyph index.
    #[must_use]
    pub fn glyph_index(&self, ch: char) -> Option<u16> {
        self.tables
            .cmap
            .glyph(ch)
            .filter(|glyph| *glyph < self.tables.num_glyphs)
    }

    /// Returns true when the font has a glyph for `ch`.
    #[must_use]
    pub fn has_glyph(&self, ch: char) -> bool {
        self.glyph_index(ch).is_some()
    }

    /// Horizontal advance width in em units for a glyph index.
    #[must_use]
    pub fn advance_width(&self, glyph: u16) -> Option<f32> {
        self.tables
            .advance(glyph)
            .map(|units| f32::from(units) / f32::from(self.tables.units_per_em))
    }

    /// Horizontal advance width in font design units for a glyph index.
    #[must_use]
    pub fn advance_units(&self, glyph: u16) -> Option<u16> {
        self.tables.advance(glyph)
    }

    /// Horizontal kerning adjustment in em units (0 when no pair exists).
    #[must_use]
    pub fn kerning(&self, left: u16, right: u16) -> f32 {
        f32::from(self.tables.kern(left, right)) / f32::from(self.tables.units_per_em)
    }

    /// Sum of advances (with `kern` pairs and missing-glyph fallback 0.5em) in
    /// pixels for `text` at `font_size_px`.
    #[must_use]
    pub fn text_advance(&self, text: &str, font_size_px: f32) -> f32 {
        let mut total = 0.0f32;
        let mut previous: Option<u16> = None;
        for ch in text.chars() {
            let glyph = self.glyph_index(ch);
            if let Some(glyph) = glyph {
                let advance = self.advance_width(glyph).unwrap_or(0.5);
                if let Some(left) = previous {
                    total += self.kerning(left, glyph);
                }
                total += advance;
                previous = Some(glyph);
            } else {
                total += 0.5;
                previous = None;
            }
        }
        total * font_size_px
    }

    /// Rasterizes a glyph index at `font_size_px` pixels per em.
    ///
    /// `left` is the horizontal offset from the pen position to the bitmap
    /// left edge in pixels. `top` is the vertical distance from the baseline
    /// up to the bitmap top edge in pixels (y up). `advance` is in pixels.
    /// Returns `None` for an out-of-range glyph, invalid size, malformed
    /// outline, or a bitmap that exceeds `FontLimits::max_raster_dimension`.
    #[must_use]
    pub fn rasterize_glyph(&self, glyph: u16, font_size_px: f32) -> Option<RasterizedGlyph> {
        if glyph >= self.tables.num_glyphs {
            return None;
        }
        let advance_units = f32::from(self.tables.advance(glyph)?);
        let ops = self.tables.outline(glyph, &self.limits).ok()?;
        raster::rasterize(
            &ops,
            f32::from(self.tables.units_per_em),
            font_size_px,
            advance_units,
            self.limits.max_raster_dimension,
        )
    }
}

#[cfg(test)]
mod tests;
