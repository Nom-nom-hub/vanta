//! CPU reference rasterizer for display lists.
//!
//! Draws solid rectangles, borders, bitmap text runs, decoded images, and
//! image placeholders onto an RGBA8 canvas with axis-aligned clipping and
//! source-over alpha compositing. Full and dirty-region painting share the
//! same command execution path.

use vanta_layout::{Edges, Rect};
use vanta_style::{Color, FontFamily};

use crate::dirty::DirtyRegion;
use crate::display_list::{DisplayList, DrawCommand, GradientKind, ImageId, gradient_color_at};
use crate::font::{BuiltInFont, FontStore};
use crate::image::ImageStore;

/// Canvas allocation or scale error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasError {
    /// Width or height is zero or the pixel buffer would overflow.
    InvalidSize,
    /// Scale must be finite and greater than zero.
    InvalidScale,
}

impl std::fmt::Display for CanvasError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSize => write!(f, "canvas dimensions are zero or too large"),
            Self::InvalidScale => write!(f, "scale must be finite and positive"),
        }
    }
}

impl std::error::Error for CanvasError {}

/// Statistics recorded while painting one or more regions.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaintStats {
    /// Draw commands executed (including clip commands).
    pub commands: usize,
    /// Fill rectangles processed.
    pub fills: usize,
    /// Border commands processed.
    pub borders: usize,
    /// Text runs processed.
    pub text_runs: usize,
    /// Non-space glyphs drawn.
    pub glyphs: u64,
    /// Characters skipped because the built-in font has no glyph.
    pub missing_glyphs: u64,
    /// Up to 16 distinct missing glyph characters for diagnostics.
    pub missing_glyph_sample: Vec<char>,
    /// Decoded images drawn.
    pub images: u64,
    /// Image placeholders drawn because no decoded image was attached.
    pub placeholders: u64,
    /// Pixels modified by fills, borders, glyphs, images, or placeholders.
    pub pixels_written: u64,
    /// Distinct damage rectangles painted.
    pub damage_rects: usize,
    /// `PopClip` commands that had only the base clip left.
    pub clip_underflows: u64,
    /// `PushClip` commands rejected because the clip stack was too deep.
    pub clip_overflows: u64,
}

impl PaintStats {
    fn merge(&mut self, other: PaintStats) {
        self.commands += other.commands;
        self.fills += other.fills;
        self.borders += other.borders;
        self.text_runs += other.text_runs;
        self.glyphs += other.glyphs;
        self.missing_glyphs += other.missing_glyphs;
        for ch in other.missing_glyph_sample {
            if self.missing_glyph_sample.len() < 16 && !self.missing_glyph_sample.contains(&ch) {
                self.missing_glyph_sample.push(ch);
            }
        }
        self.images += other.images;
        self.placeholders += other.placeholders;
        self.pixels_written += other.pixels_written;
        self.damage_rects += other.damage_rects;
        self.clip_underflows += other.clip_underflows;
        self.clip_overflows += other.clip_overflows;
    }
}

/// RGBA8 software canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    /// Creates a canvas filled with `background`.
    pub fn new(width: u32, height: u32, background: Color) -> Result<Self, CanvasError> {
        if width == 0 || height == 0 {
            return Err(CanvasError::InvalidSize);
        }
        let len = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|count| count.checked_mul(4))
            .and_then(|bytes| usize::try_from(bytes).ok())
            .ok_or(CanvasError::InvalidSize)?;
        let mut pixels = vec![0u8; len];
        let background = color_to_rgba8(background);
        if background[3] == 255 {
            for chunk in pixels.as_chunks_mut::<4>().0 {
                chunk.copy_from_slice(&background);
            }
        } else if background[3] > 0 {
            for chunk in pixels.as_chunks_mut::<4>().0 {
                paint_pixel(chunk, background);
            }
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Canvas width in device pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Canvas height in device pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Raw RGBA8 pixels, row-major top-to-bottom.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Returns one RGBA pixel.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        self.pixels
            .get(index..index + 4)
            .map(|slice| [slice[0], slice[1], slice[2], slice[3]])
    }

    /// Paints the full display list at scale 1.0 (CSS pixel == device pixel).
    pub fn paint(&mut self, list: &DisplayList, images: &ImageStore) -> PaintStats {
        let fonts = FontStore::default();
        self.paint_internal(list, images, &fonts, 1.0, None)
    }

    /// Paints the full display list at scale 1.0 using loaded web fonts.
    pub fn paint_with_fonts(
        &mut self,
        list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
    ) -> PaintStats {
        self.paint_internal(list, images, fonts, 1.0, None)
    }

    /// Paints the full display list at a device-pixel scale.
    pub fn paint_scaled(
        &mut self,
        list: &DisplayList,
        images: &ImageStore,
        scale: f32,
    ) -> Result<PaintStats, CanvasError> {
        let fonts = FontStore::default();
        self.paint_scaled_with_fonts(list, images, &fonts, scale)
    }

    /// Paints the full display list at a device-pixel scale with web fonts.
    pub fn paint_scaled_with_fonts(
        &mut self,
        list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
        scale: f32,
    ) -> Result<PaintStats, CanvasError> {
        validate_scale(scale)?;
        Ok(self.paint_internal(list, images, fonts, scale, None))
    }

    /// Repaints only the given damage rectangles (CSS pixels) at scale 1.0.
    ///
    /// Each damaged region is cleared to the display-list background and the
    /// command list is replayed with the region as the base clip. Pixels
    /// outside the damage stay untouched.
    pub fn paint_dirty(
        &mut self,
        list: &DisplayList,
        images: &ImageStore,
        damage: &[Rect],
    ) -> PaintStats {
        let fonts = FontStore::default();
        self.paint_internal(list, images, &fonts, 1.0, Some(damage))
    }

    /// Repaints damage rectangles at scale 1.0 with loaded web fonts.
    pub fn paint_dirty_with_fonts(
        &mut self,
        list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
        damage: &[Rect],
    ) -> PaintStats {
        self.paint_internal(list, images, fonts, 1.0, Some(damage))
    }

    /// Repaints damage rectangles at a device-pixel scale.
    pub fn paint_dirty_scaled(
        &mut self,
        list: &DisplayList,
        images: &ImageStore,
        damage: &[Rect],
        scale: f32,
    ) -> Result<PaintStats, CanvasError> {
        let fonts = FontStore::default();
        self.paint_dirty_scaled_with_fonts(list, images, &fonts, damage, scale)
    }

    /// Repaints damage rectangles at a device-pixel scale with web fonts.
    pub fn paint_dirty_scaled_with_fonts(
        &mut self,
        list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
        damage: &[Rect],
        scale: f32,
    ) -> Result<PaintStats, CanvasError> {
        validate_scale(scale)?;
        Ok(self.paint_internal(list, images, fonts, scale, Some(damage)))
    }

    fn paint_internal(
        &mut self,
        list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
        scale: f32,
        damage: Option<&[Rect]>,
    ) -> PaintStats {
        let full = PixelRect::new(0, 0, self.width as i32, self.height as i32);
        match damage {
            None => {
                self.clear_rect(full, list.background);
                let mut state = PaintState::new(self, images, fonts, scale, full);
                state.execute(list);
                state.stats.damage_rects = 1;
                state.stats
            }
            Some(rects) => {
                let mut region = DirtyRegion::new();
                for rect in rects {
                    let left = rect.x.max(0.0);
                    let top = rect.y.max(0.0);
                    let right = rect.right().min(list.viewport.width.max(0.0));
                    let bottom = rect.bottom().min(list.viewport.height.max(0.0));
                    region.add(Rect::new(left, top, right - left, bottom - top));
                }
                let mut combined = PaintStats::default();
                for rect in region.rects() {
                    let Some(pixel_rect) = pixel_rect(*rect, scale, full) else {
                        continue;
                    };
                    self.clear_rect(pixel_rect, list.background);
                    let mut state = PaintState::new(self, images, fonts, scale, pixel_rect);
                    state.execute(list);
                    state.stats.damage_rects = 1;
                    combined.merge(state.stats);
                }
                combined
            }
        }
    }

    fn clear_rect(&mut self, rect: PixelRect, color: Color) {
        let rgba = color_to_rgba8(color);
        let full = PixelRect::new(0, 0, self.width as i32, self.height as i32);
        let Some(clipped) = rect.intersect(full) else {
            return;
        };
        for y in clipped.y0..clipped.y1 {
            let row = y as usize * self.width as usize * 4;
            for x in clipped.x0..clipped.x1 {
                let index = row + x as usize * 4;
                if let Some(pixel) = self.pixels.get_mut(index..index + 4) {
                    pixel.copy_from_slice(&rgba);
                }
            }
        }
    }
}

fn validate_scale(scale: f32) -> Result<(), CanvasError> {
    if scale.is_finite() && scale > 0.0 {
        Ok(())
    } else {
        Err(CanvasError::InvalidScale)
    }
}

/// Half-open integer pixel rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PixelRect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl PixelRect {
    const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x0.max(other.x0);
        let y0 = self.y0.max(other.y0);
        let x1 = self.x1.min(other.x1);
        let y1 = self.y1.min(other.y1);
        if x0 < x1 && y0 < y1 {
            Some(Self::new(x0, y0, x1, y1))
        } else {
            None
        }
    }

    fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
}

fn pixel_rect(rect: Rect, scale: f32, canvas: PixelRect) -> Option<PixelRect> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return None;
    }
    let x0 = (rect.x * scale).floor() as i32;
    let y0 = (rect.y * scale).floor() as i32;
    let x1 = ((rect.x + rect.width) * scale).ceil() as i32;
    let y1 = ((rect.y + rect.height) * scale).ceil() as i32;
    PixelRect::new(x0, y0, x1, y1).intersect(canvas)
}

fn color_to_rgba8(color: Color) -> [u8; 4] {
    let alpha = if color.alpha.is_finite() {
        (color.alpha.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        0
    };
    [color.red, color.green, color.blue, alpha]
}

fn paint_pixel(dst: &mut [u8], src: [u8; 4]) {
    let sa = u32::from(src[3]);
    if sa == 0 {
        return;
    }
    if sa == 255 {
        dst.copy_from_slice(&src);
        return;
    }
    let inv = 255 - sa;
    let da = u32::from(dst[3]);
    let out_a = sa + (da * inv + 127) / 255;
    if out_a == 0 {
        dst.copy_from_slice(&[0, 0, 0, 0]);
        return;
    }
    for channel in 0..3 {
        let numerator =
            u32::from(src[channel]) * sa * 255 + u32::from(dst[channel]) * da * inv + 127 * out_a;
        let value = numerator / (out_a * 255);
        dst[channel] = value.min(255) as u8;
    }
    dst[3] = out_a.min(255) as u8;
}

struct PaintState<'a> {
    canvas: &'a mut Canvas,
    images: &'a ImageStore,
    fonts: &'a FontStore,
    scale: f32,
    base_clip: PixelRect,
    clip_stack: Vec<PixelRect>,
    stats: PaintStats,
}

const MAX_CLIP_DEPTH: usize = 256;

impl<'a> PaintState<'a> {
    fn new(
        canvas: &'a mut Canvas,
        images: &'a ImageStore,
        fonts: &'a FontStore,
        scale: f32,
        base_clip: PixelRect,
    ) -> Self {
        Self {
            canvas,
            images,
            fonts,
            scale,
            base_clip,
            clip_stack: Vec::new(),
            stats: PaintStats::default(),
        }
    }

    fn active_clip(&self) -> PixelRect {
        self.clip_stack.last().copied().unwrap_or(self.base_clip)
    }

    fn execute(&mut self, list: &DisplayList) {
        let canvas = PixelRect::new(0, 0, self.canvas.width as i32, self.canvas.height as i32);
        for command in &list.commands {
            self.stats.commands += 1;
            match command {
                DrawCommand::FillRect { rect, color } => {
                    self.stats.fills += 1;
                    let Some(pixel) = pixel_rect(*rect, self.scale, canvas) else {
                        continue;
                    };
                    let Some(clipped) = pixel.intersect(self.active_clip()) else {
                        continue;
                    };
                    self.fill_pixel_rect(clipped, color_to_rgba8(*color));
                }
                DrawCommand::Border {
                    rect,
                    edges,
                    colors,
                } => {
                    self.stats.borders += 1;
                    self.draw_border(*rect, *edges, *colors, canvas);
                }
                DrawCommand::TextRun {
                    rect,
                    baseline,
                    text,
                    font_size,
                    color,
                    font_family,
                    font_weight,
                    font_italic,
                } => {
                    self.stats.text_runs += 1;
                    self.draw_text(
                        *rect,
                        *baseline,
                        text,
                        *font_size,
                        *color,
                        font_family,
                        *font_weight,
                        *font_italic,
                    );
                }
                DrawCommand::Gradient { rect, kind, stops } => {
                    self.stats.fills += 1;
                    let Some(pixel) = pixel_rect(*rect, self.scale, canvas) else {
                        continue;
                    };
                    let Some(clipped) = pixel.intersect(self.active_clip()) else {
                        continue;
                    };
                    self.draw_gradient(*rect, *kind, stops, clipped);
                }
                DrawCommand::Image { rect, image } => {
                    self.draw_image(*rect, *image, canvas);
                }
                DrawCommand::PushClip { rect } => {
                    let Some(pixel) = pixel_rect(*rect, self.scale, canvas) else {
                        // Empty or invalid clip: intersect to an empty rect.
                        let empty = PixelRect::new(0, 0, 0, 0);
                        if self.clip_stack.len() >= MAX_CLIP_DEPTH {
                            self.stats.clip_overflows += 1;
                        } else {
                            self.clip_stack.push(empty);
                        }
                        continue;
                    };
                    if self.clip_stack.len() >= MAX_CLIP_DEPTH {
                        self.stats.clip_overflows += 1;
                        continue;
                    }
                    let clipped = pixel
                        .intersect(self.active_clip())
                        .unwrap_or(PixelRect::new(0, 0, 0, 0));
                    self.clip_stack.push(clipped);
                }
                DrawCommand::PopClip => {
                    if self.clip_stack.pop().is_none() {
                        self.stats.clip_underflows += 1;
                    }
                }
            }
        }
    }

    fn draw_gradient(
        &mut self,
        rect: Rect,
        kind: GradientKind,
        stops: &[vanta_style::GradientStop],
        clipped: PixelRect,
    ) {
        let scale = self.scale.max(f32::EPSILON);
        let width = self.canvas.width as usize;
        let pixels = &mut self.canvas.pixels;
        let mut written = 0u64;
        for y in clipped.y0..clipped.y1 {
            let row = y as usize * width * 4;
            let py = (y as f32 + 0.5) / scale;
            for x in clipped.x0..clipped.x1 {
                let index = row + x as usize * 4;
                let px = (x as f32 + 0.5) / scale;
                if let Some(pixel) = pixels.get_mut(index..index + 4) {
                    let color = gradient_color_at(kind, stops, rect, px, py);
                    paint_pixel(pixel, color_to_rgba8(color));
                    written += 1;
                }
            }
        }
        self.stats.pixels_written += written;
    }

    fn fill_pixel_rect(&mut self, clipped: PixelRect, rgba: [u8; 4]) {
        if rgba[3] == 0 || clipped.is_empty() {
            return;
        }
        let width = self.canvas.width as usize;
        let pixels = &mut self.canvas.pixels;
        let mut written = 0u64;
        for y in clipped.y0..clipped.y1 {
            let row = y as usize * width * 4;
            for x in clipped.x0..clipped.x1 {
                let index = row + x as usize * 4;
                if let Some(pixel) = pixels.get_mut(index..index + 4) {
                    paint_pixel(pixel, rgba);
                    written += 1;
                }
            }
        }
        self.stats.pixels_written += written;
    }

    fn draw_border(
        &mut self,
        rect: Rect,
        edges: Edges,
        colors: crate::display_list::BorderColors,
        canvas: PixelRect,
    ) {
        let width = rect.width.max(0.0);
        let height = rect.height.max(0.0);
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let top = edges.top.max(0.0);
        let right = edges.right.max(0.0);
        let bottom = edges.bottom.max(0.0);
        let left = edges.left.max(0.0);
        // Top and bottom run full width; left and right fill the gap between
        // them so corners are not double-blended when colors have alpha.
        let strips = [
            (
                Rect::new(rect.x, rect.y, width, top.min(height)),
                colors.top,
            ),
            (
                Rect::new(
                    rect.x,
                    rect.bottom() - bottom.min(height),
                    width,
                    bottom.min(height),
                ),
                colors.bottom,
            ),
            (
                Rect::new(
                    rect.x,
                    rect.y + top.min(height),
                    left.min(width),
                    (height - top.min(height) - bottom.min(height)).max(0.0),
                ),
                colors.left,
            ),
            (
                Rect::new(
                    rect.right() - right.min(width),
                    rect.y + top.min(height),
                    right.min(width),
                    (height - top.min(height) - bottom.min(height)).max(0.0),
                ),
                colors.right,
            ),
        ];
        for (strip, color) in strips {
            let Some(pixel) = pixel_rect(strip, self.scale, canvas) else {
                continue;
            };
            let Some(clipped) = pixel.intersect(self.active_clip()) else {
                continue;
            };
            self.fill_pixel_rect(clipped, color_to_rgba8(color));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        rect: Rect,
        baseline: f32,
        text: &str,
        font_size: f32,
        color: Color,
        font_family: &[FontFamily],
        font_weight: f32,
        font_italic: bool,
    ) {
        if !font_size.is_finite()
            || font_size <= 0.0
            || !baseline.is_finite()
            || !rect.x.is_finite()
        {
            return;
        }
        let rgba = color_to_rgba8(color);
        if rgba[3] == 0 {
            return;
        }
        if let Some(face) = self.fonts.select(font_family, font_weight, font_italic) {
            self.draw_web_text(&face, rect, baseline, text, font_size, rgba);
            return;
        }
        let scale = self.scale;
        let font_size_px = font_size * scale;
        let baseline_px = (baseline * scale).round() as i32;
        let mut pen = f64::from(rect.x) * f64::from(scale);
        let clip = self.active_clip();
        for ch in text.chars() {
            let advance_css = BuiltInFont::char_advance(ch, font_size);
            let advance_px = advance_css * scale;
            let pen_x = pen.round() as i32;
            if BuiltInFont::glyph_rows(ch).is_none() {
                self.stats.missing_glyphs += 1;
                if self.stats.missing_glyph_sample.len() < 16
                    && !self.stats.missing_glyph_sample.contains(&ch)
                {
                    self.stats.missing_glyph_sample.push(ch);
                }
            } else if ch != ' ' {
                let canvas_width = self.canvas.width;
                let pixels = &mut self.canvas.pixels;
                let mut inked = 0u64;
                BuiltInFont::rasterize_glyph(
                    ch,
                    pen_x,
                    baseline_px,
                    advance_px,
                    font_size_px,
                    |gx, gy| {
                        if gx < clip.x0 || gx >= clip.x1 || gy < clip.y0 || gy >= clip.y1 {
                            return;
                        }
                        if gx < 0 || gy < 0 || gx >= canvas_width as i32 {
                            return;
                        }
                        let index = (gy as usize * canvas_width as usize + gx as usize) * 4;
                        if let Some(pixel) = pixels.get_mut(index..index + 4) {
                            paint_pixel(pixel, rgba);
                            inked += 1;
                        }
                    },
                );
                if inked > 0 {
                    self.stats.glyphs += 1;
                    self.stats.pixels_written += inked;
                }
            }
            pen += f64::from(advance_px);
        }
    }

    fn draw_web_text(
        &mut self,
        face: &vanta_font::FontFace,
        rect: Rect,
        baseline: f32,
        text: &str,
        font_size: f32,
        rgba: [u8; 4],
    ) {
        let scale = self.scale;
        let font_size_px = font_size * scale;
        let baseline_px = (baseline * scale).round() as i32;
        let mut pen = f64::from(rect.x) * f64::from(scale);
        let clip = self.active_clip();
        let canvas_width = self.canvas.width;
        let mut previous: Option<u16> = None;
        for ch in text.chars() {
            let glyph = face.glyph_index(ch);
            if let Some(glyph) = glyph {
                if let Some(left) = previous {
                    pen += f64::from(face.kerning(left, glyph)) * f64::from(font_size_px);
                }
                let glyph_px = face.rasterize_glyph(glyph, font_size_px);
                if let Some(glyph_px) = glyph_px {
                    if glyph_px.width > 0 && glyph_px.height > 0 {
                        let origin_x = pen.round() as i32 + glyph_px.left;
                        let origin_y = baseline_px - glyph_px.top;
                        let mut inked = 0u64;
                        for row in 0..glyph_px.height {
                            let gy = origin_y + row as i32;
                            if gy < clip.y0 || gy >= clip.y1 || gy < 0 {
                                continue;
                            }
                            for col in 0..glyph_px.width {
                                let gx = origin_x + col as i32;
                                if gx < clip.x0
                                    || gx >= clip.x1
                                    || gx < 0
                                    || gx >= canvas_width as i32
                                {
                                    continue;
                                }
                                let coverage = glyph_px
                                    .coverage
                                    .get((row * glyph_px.width + col) as usize)
                                    .copied()
                                    .unwrap_or(0);
                                if coverage == 0 {
                                    continue;
                                }
                                let alpha = (u32::from(rgba[3]) * u32::from(coverage) + 127) / 255;
                                if alpha == 0 {
                                    continue;
                                }
                                let src = [rgba[0], rgba[1], rgba[2], alpha as u8];
                                let index = (gy as usize * canvas_width as usize + gx as usize) * 4;
                                if let Some(pixel) = self.canvas.pixels.get_mut(index..index + 4) {
                                    paint_pixel(pixel, src);
                                    inked += 1;
                                }
                            }
                        }
                        if inked > 0 {
                            self.stats.glyphs += 1;
                            self.stats.pixels_written += inked;
                        }
                    }
                    pen += f64::from(glyph_px.advance);
                } else {
                    let advance_px = face.advance_width(glyph).unwrap_or(0.5) * font_size_px;
                    pen += f64::from(advance_px);
                    self.stats.missing_glyphs += 1;
                    if self.stats.missing_glyph_sample.len() < 16
                        && !self.stats.missing_glyph_sample.contains(&ch)
                    {
                        self.stats.missing_glyph_sample.push(ch);
                    }
                }
                previous = Some(glyph);
            } else {
                previous = None;
                let advance_px = BuiltInFont::char_advance(ch, font_size) * scale;
                pen += f64::from(advance_px);
            }
        }
    }

    fn draw_image(&mut self, rect: Rect, image: Option<ImageId>, canvas: PixelRect) {
        let Some(target) = pixel_rect(rect, self.scale, canvas) else {
            return;
        };
        let Some(clipped) = target.intersect(self.active_clip()) else {
            return;
        };
        if clipped.is_empty() {
            return;
        }
        if let Some(image) = image.and_then(|id| self.images.get(id)) {
            self.stats.images += 1;
            let img_w = image.width();
            let img_h = image.height();
            let target_w = (target.x1 - target.x0).max(1) as f64;
            let target_h = (target.y1 - target.y0).max(1) as f64;
            let pixels = &mut self.canvas.pixels;
            let canvas_width = self.canvas.width as usize;
            let mut written = 0u64;
            for y in clipped.y0..clipped.y1 {
                let sy = (((y - target.y0) as f64 + 0.5) / target_h * f64::from(img_h)) as u32;
                let sy = sy.min(img_h - 1);
                for x in clipped.x0..clipped.x1 {
                    let sx = (((x - target.x0) as f64 + 0.5) / target_w * f64::from(img_w)) as u32;
                    let sx = sx.min(img_w - 1);
                    if let Some(src) = image.pixel(sx, sy) {
                        let index = (y as usize * canvas_width + x as usize) * 4;
                        if let Some(pixel) = pixels.get_mut(index..index + 4) {
                            paint_pixel(pixel, src);
                            written += 1;
                        }
                    }
                }
            }
            self.stats.pixels_written += written;
        } else {
            self.stats.placeholders += 1;
            self.draw_placeholder(clipped);
        }
    }

    fn draw_placeholder(&mut self, clipped: PixelRect) {
        let fill = [0xE6, 0xE6, 0xE6, 0xFF];
        let border = [0x80, 0x80, 0x80, 0xFF];
        let cross = [0xA8, 0xA8, 0xA8, 0xFF];
        let width = (clipped.x1 - clipped.x0) as u32;
        let height = (clipped.y1 - clipped.y0) as u32;
        let canvas_width = self.canvas.width as usize;
        let pixels = &mut self.canvas.pixels;
        let mut written = 0u64;
        for y in clipped.y0..clipped.y1 {
            let ly = y - clipped.y0;
            for x in clipped.x0..clipped.x1 {
                let lx = x - clipped.x0;
                let is_border =
                    lx == 0 || ly == 0 || lx == width as i32 - 1 || ly == height as i32 - 1;
                let on_x = width > 1
                    && height > 1
                    && (lx * (height as i32 - 1) - ly * (width as i32 - 1)).abs()
                        <= (width as i32).max(height as i32);
                let on_y = width > 1
                    && height > 1
                    && ((lx * (height as i32 - 1) - (height as i32 - 1 - ly) * (width as i32 - 1))
                        .abs())
                        <= (width as i32).max(height as i32);
                let rgba = if is_border {
                    border
                } else if on_x || on_y {
                    cross
                } else {
                    fill
                };
                let index = (y as usize * canvas_width + x as usize) * 4;
                if let Some(pixel) = pixels.get_mut(index..index + 4) {
                    pixel.copy_from_slice(&rgba);
                    written += 1;
                }
            }
        }
        self.stats.pixels_written += written;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_blend_source_over_partial_alpha() {
        let mut dst = [255u8, 255, 255, 255];
        paint_pixel(&mut dst, [0, 0, 0, 128]);
        assert_eq!(dst[3], 255);
        assert!((127..=128).contains(&dst[0]));
    }

    #[test]
    fn should_reject_invalid_scale_and_size() {
        let list = DisplayList {
            viewport: vanta_layout::Size::new(10.0, 10.0),
            background: Color::rgba(255, 255, 255, 1.0),
            commands: Vec::new(),
            diagnostics: Vec::new(),
        };
        let images = ImageStore::new();
        let mut canvas = Canvas::new(10, 10, list.background).unwrap();
        assert_eq!(
            canvas.paint_scaled(&list, &images, 0.0),
            Err(CanvasError::InvalidScale)
        );
        assert_eq!(
            Canvas::new(0, 10, list.background),
            Err(CanvasError::InvalidSize)
        );
    }
}
