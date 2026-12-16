//! Pluggable text measurement for inline formatting.

use vanta_style::{ComputedStyle, LineHeight};

/// Text measurement interface used by the layout engine.
///
/// Implementations must be deterministic for a fixed style. Layout never
/// accesses system fonts directly.
pub trait FontMetrics {
    /// Returns the advance width of `text` in CSS pixels.
    fn text_width(&self, text: &str, style: &ComputedStyle) -> f32;
    /// Returns the used line height in CSS pixels.
    fn line_height(&self, style: &ComputedStyle) -> f32;
}

/// Small deterministic built-in metrics table for tests and examples.
///
/// Widths are expressed in quarter-em units before multiplying by the
/// element's computed font size:
/// - space: 1/4 em;
/// - narrow punctuation (`.,:;'!|`): 1/4 em;
/// - digits and most lowercase/other characters: 1/2 em;
/// - uppercase letters: 3/4 em;
/// - wide letters (`m`, `w`, `M`, `W`, `@`): 3/4 em;
/// - non-ASCII characters: 1 em.
///
/// `line-height` follows the library rule: `normal` = 1.2 × font size,
/// numbers multiply font size, pixel values are used directly.
#[derive(Debug, Clone, Copy, Default)]
pub struct SimpleFontMetrics;

impl SimpleFontMetrics {
    /// Creates the built-in metrics provider.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    fn char_quarter_em(ch: char) -> f32 {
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
}

impl FontMetrics for SimpleFontMetrics {
    fn text_width(&self, text: &str, style: &ComputedStyle) -> f32 {
        let quarter_em: f32 = text.chars().map(Self::char_quarter_em).sum();
        quarter_em * style.font_size / 4.0
    }

    fn line_height(&self, style: &ComputedStyle) -> f32 {
        match style.line_height {
            LineHeight::Normal => style.font_size * 1.2,
            LineHeight::Number(number) => style.font_size * number,
            LineHeight::Px(px) => px,
        }
    }
}
