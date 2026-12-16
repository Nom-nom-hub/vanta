//! Shared text, rounded-fill, and measuring primitives for chrome paint.
//!
//! These helpers keep chrome composition on the bundled Space Grotesk and
//! JetBrains Mono faces and on the theme spacing/radius tokens.

use std::sync::OnceLock;

use vanta_layout::Rect;
use vanta_renderer::{DrawCommand, FontStore};
use vanta_style::{Color, FontFamily};

use crate::theme::*;

pub(crate) struct TextStyle {
    pub(crate) family: &'static str,
    pub(crate) size: f32,
    pub(crate) weight: f32,
    pub(crate) color: Color,
}

impl TextStyle {
    pub(crate) const fn sans(size: f32, weight: f32, color: Color) -> Self {
        Self {
            family: FONT_SANS,
            size,
            weight,
            color,
        }
    }

    pub(crate) const fn mono(size: f32, weight: f32, color: Color) -> Self {
        Self {
            family: FONT_MONO,
            size,
            weight,
            color,
        }
    }
}

pub(crate) fn push_line(
    commands: &mut Vec<DrawCommand>,
    x: f32,
    y: f32,
    width: f32,
    line_height: f32,
    text: &str,
    style: TextStyle,
) {
    if width <= 0.0 || text.is_empty() {
        return;
    }
    let fitted = fit_text_styled(text, width, style.size, style.family, style.weight);
    if fitted.is_empty() {
        return;
    }
    let baseline = y + line_height * 0.5 + style.size * 0.34;
    commands.push(DrawCommand::TextRun {
        rect: Rect::new(x, y, width, line_height),
        baseline,
        text: fitted,
        font_size: style.size,
        color: style.color,
        font_family: vec![FontFamily::Named(style.family.to_string())],
        font_weight: style.weight,
        font_italic: false,
    });
}

pub(crate) fn push_text_left(
    commands: &mut Vec<DrawCommand>,
    rect: Rect,
    text: &str,
    style: TextStyle,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 || text.is_empty() {
        return;
    }
    let fitted = fit_text_styled(text, rect.width, style.size, style.family, style.weight);
    if fitted.is_empty() {
        return;
    }
    let baseline = rect.y + rect.height * 0.5 + style.size * 0.34;
    commands.push(DrawCommand::TextRun {
        rect: Rect::new(rect.x, rect.y, rect.width, rect.height),
        baseline,
        text: fitted,
        font_size: style.size,
        color: style.color,
        font_family: vec![FontFamily::Named(style.family.to_string())],
        font_weight: style.weight,
        font_italic: false,
    });
}

pub(crate) fn push_text_center(
    commands: &mut Vec<DrawCommand>,
    rect: Rect,
    text: &str,
    style: TextStyle,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 || text.is_empty() {
        return;
    }
    let fitted = fit_text_styled(text, rect.width, style.size, style.family, style.weight);
    if fitted.is_empty() {
        return;
    }
    let width = measure_text_styled(&fitted, style.size, style.family, style.weight);
    let left = rect.x + ((rect.width - width) * 0.5).max(0.0);
    let baseline = rect.y + rect.height * 0.5 + style.size * 0.34;
    commands.push(DrawCommand::TextRun {
        rect: Rect::new(left, rect.y, width.max(1.0), rect.height),
        baseline,
        text: fitted,
        font_size: style.size,
        color: style.color,
        font_family: vec![FontFamily::Named(style.family.to_string())],
        font_weight: style.weight,
        font_italic: false,
    });
}

/// Fills a rectangle with rounded corners using small horizontal strips so the
/// same commands paint identically on the CPU and GPU paths.
pub(crate) fn fill_rounded(commands: &mut Vec<DrawCommand>, rect: Rect, radius: f32, color: Color) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let radius = radius.max(0.0).min(rect.width * 0.5).min(rect.height * 0.5);
    let steps = radius.round() as i32;
    if steps <= 0 {
        commands.push(DrawCommand::FillRect { rect, color });
        return;
    }
    let r = steps as f32;
    let middle_height = rect.height - r * 2.0;
    if middle_height > 0.0 {
        commands.push(DrawCommand::FillRect {
            rect: Rect::new(rect.x, rect.y + r, rect.width, middle_height),
            color,
        });
    }
    let mut row = 0;
    while row < steps {
        let dy = r - row as f32 - 0.5;
        let half = (r * r - dy * dy).max(0.0).sqrt();
        let inset = (r - half).round().max(0.0);
        let strip_x = rect.x + inset;
        let strip_width = (rect.width - inset * 2.0).max(0.0);
        if strip_width > 0.0 {
            commands.push(DrawCommand::FillRect {
                rect: Rect::new(strip_x, rect.y + row as f32, strip_width, 1.0),
                color,
            });
            commands.push(DrawCommand::FillRect {
                rect: Rect::new(strip_x, rect.bottom() - row as f32 - 1.0, strip_width, 1.0),
                color,
            });
        }
        row += 1;
    }
}

pub(crate) fn chrome_fonts() -> &'static FontStore {
    static FONTS: OnceLock<FontStore> = OnceLock::new();
    FONTS.get_or_init(FontStore::with_bundled_defaults)
}

pub(crate) fn measure_text_styled(text: &str, font_size: f32, family: &str, weight: f32) -> f32 {
    chrome_fonts().measure_family(family, weight, false, text, font_size)
}

pub(crate) fn fit_text_styled(
    text: &str,
    max_width: f32,
    font_size: f32,
    family: &str,
    weight: f32,
) -> String {
    if max_width <= 0.0 || font_size <= 0.0 {
        return String::new();
    }
    let text: String = text
        .chars()
        .filter(|ch| *ch != '\n' && *ch != '\r')
        .collect();
    if measure_text_styled(&text, font_size, family, weight) <= max_width {
        return text;
    }
    let ellipsis = "…";
    let ellipsis_width = measure_text_styled(ellipsis, font_size, family, weight);
    if ellipsis_width > max_width {
        return String::new();
    }
    let budget = max_width - ellipsis_width;
    let mut out = String::new();
    let mut used = 0.0;
    for ch in text.chars() {
        let advance = measure_text_styled(&ch.to_string(), font_size, family, weight);
        if used + advance > budget {
            break;
        }
        out.push(ch);
        used += advance;
    }
    out.push_str(ellipsis);
    out
}

/// Fits text to a width using the bundled Space Grotesk metrics.
#[must_use]
pub fn fit_text(text: &str, max_width: f32, font_size: f32) -> String {
    fit_text_styled(text, max_width, font_size, FONT_SANS, WEIGHT_REGULAR)
}

/// Measures text width in CSS pixels with the bundled Space Grotesk face.
#[must_use]
pub fn measure_text(text: &str, font_size: f32) -> f32 {
    measure_text_styled(text, font_size, FONT_SANS, WEIGHT_REGULAR)
}

pub(crate) fn wrap_text_styled(
    text: &str,
    max_width: f32,
    font_size: f32,
    family: &str,
    weight: f32,
) -> Vec<String> {
    let mut lines = Vec::new();
    if max_width <= 0.0 || font_size <= 0.0 {
        return lines;
    }
    for paragraph in text.lines() {
        let mut current = String::new();
        let mut current_width = 0.0;
        for word in paragraph.split_whitespace() {
            let word_width = measure_text_styled(word, font_size, family, weight);
            let space_width = measure_text_styled(" ", font_size, family, weight);
            if !current.is_empty() && current_width + space_width + word_width > max_width {
                lines.push(std::mem::take(&mut current));
                current_width = 0.0;
            }
            if word_width > max_width {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                let mut chunk = String::new();
                let mut chunk_width = 0.0;
                for ch in word.chars() {
                    let advance = measure_text_styled(&ch.to_string(), font_size, family, weight);
                    if !chunk.is_empty() && chunk_width + advance > max_width {
                        lines.push(std::mem::take(&mut chunk));
                        chunk_width = 0.0;
                    }
                    chunk.push(ch);
                    chunk_width += advance;
                }
                current = chunk;
                current_width = chunk_width;
                continue;
            }
            if !current.is_empty() {
                current.push(' ');
                current_width += space_width;
            }
            current.push_str(word);
            current_width += word_width;
        }
        if !current.is_empty() || paragraph.is_empty() {
            lines.push(current);
        }
    }
    lines
}
