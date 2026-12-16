//! Display list produced from a Phase 4 layout tree.
//!
//! A display list is a flat, ordered list of paint commands in CSS pixels.
//! Boxes are visited in the layout tree's basic `paint_order`. Each box emits
//! its background, border, image placeholder/image, and line-box text runs.
//! Clipping is expressed with an explicit, balanced `PushClip`/`PopClip` stack
//! derived from ancestor `clip_rect` values.

use std::collections::{HashMap, HashSet};

use vanta_dom::NodeId;
use vanta_layout::{BoxId, BoxKind, LayoutBox, LayoutTree, Rect, Size};
use vanta_style::{
    BackgroundLayer, BackgroundPosition, BackgroundRepeat, BackgroundSize, Color,
    ComputedBackgroundImage, ComputedLengthPercentage, FontFamily, GradientStop, ObjectFit,
    RadialShape,
};

/// Index of an image in an [`crate::ImageStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageId(pub usize);

/// Per-side border colors in CSS order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderColors {
    /// Top edge color.
    pub top: Color,
    /// Right edge color.
    pub right: Color,
    /// Bottom edge color.
    pub bottom: Color,
    /// Left edge color.
    pub left: Color,
}

/// One draw command in CSS pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCommand {
    /// Solid axis-aligned rectangle.
    FillRect {
        /// Rectangle in CSS pixels.
        rect: Rect,
        /// Fill color including alpha.
        color: Color,
    },
    /// Four rectangular border strips around `rect`.
    Border {
        /// Outer border-box rectangle in CSS pixels.
        rect: Rect,
        /// Used border widths.
        edges: vanta_layout::Edges,
        /// Colors per side.
        colors: BorderColors,
    },
    /// Text run positioned on a line.
    TextRun {
        /// Fragment rectangle in CSS pixels.
        rect: Rect,
        /// Baseline y coordinate in CSS pixels.
        baseline: f32,
        /// Text content for this fragment.
        text: String,
        /// Font size in CSS pixels.
        font_size: f32,
        /// Text color.
        color: Color,
        /// CSS font-family list for web-font selection.
        font_family: Vec<FontFamily>,
        /// CSS font-weight.
        font_weight: f32,
        /// True when font-style is italic or oblique.
        font_italic: bool,
    },
    /// Image or image placeholder covering `rect`.
    ///
    /// `image` is `None` when no decoded image resource is attached to the
    /// box; renderers draw a visible placeholder and count it instead of
    /// pretending that pixels were decoded.
    Image {
        /// Rectangle in CSS pixels.
        rect: Rect,
        /// Optional decoded image resource.
        image: Option<ImageId>,
    },
    /// A CSS linear or radial gradient filling `rect`.
    Gradient {
        /// Rectangle in CSS pixels.
        rect: Rect,
        /// Gradient geometry.
        kind: GradientKind,
        /// Color stops with positions in percent (`0..=100`).
        stops: Vec<GradientStop>,
    },
    /// Clips subsequent commands to `rect` (intersected with outer clips).
    PushClip {
        /// Clip rectangle in CSS pixels.
        rect: Rect,
    },
    /// Restores the clipping region before the matching `PushClip`.
    PopClip,
}

/// Geometry of a CSS gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GradientKind {
    /// Linear gradient at an angle in degrees (0 = up, 90 = right).
    Linear {
        /// Angle in degrees.
        angle_deg: f32,
    },
    /// Radial gradient centered at percentages of the box.
    Radial {
        /// Circle or ellipse.
        shape: RadialShape,
        /// Center x in percent.
        center_x: f32,
        /// Center y in percent.
        center_y: f32,
    },
}

fn resolved_gradient_stops(stops: &[GradientStop]) -> Vec<(f32, [f32; 4])> {
    if stops.is_empty() {
        return Vec::new();
    }
    let mut positions: Vec<Option<f32>> = stops
        .iter()
        .map(|stop| {
            stop.position
                .map(|percent| (percent / 100.0).clamp(0.0, 1.0))
        })
        .collect();
    if positions.first().is_some_and(Option::is_none) {
        positions[0] = Some(0.0);
    }
    if positions.last().is_some_and(Option::is_none) {
        let last = positions.len() - 1;
        positions[last] = Some(1.0);
    }
    let mut index = 0;
    while index < positions.len() {
        if positions[index].is_none() {
            let start = index.saturating_sub(1);
            let start_pos = positions[start].unwrap_or(0.0);
            let mut end = index;
            while end < positions.len() && positions[end].is_none() {
                end += 1;
            }
            let end_pos = positions.get(end).and_then(|value| *value).unwrap_or(1.0);
            let count = (end - start) as f32;
            for offset in 1..(end - start) {
                let fraction = offset as f32 / count;
                positions[start + offset] = Some(start_pos + (end_pos - start_pos) * fraction);
            }
            index = end;
        } else {
            index += 1;
        }
    }
    let mut out = Vec::with_capacity(stops.len());
    let mut previous = 0.0f32;
    for (stop, position) in stops.iter().zip(positions) {
        let position = position.unwrap_or(previous).max(previous).clamp(0.0, 1.0);
        previous = position;
        let color = stop.color;
        out.push((
            position,
            [
                f32::from(color.red) / 255.0,
                f32::from(color.green) / 255.0,
                f32::from(color.blue) / 255.0,
                color.alpha.clamp(0.0, 1.0),
            ],
        ));
    }
    out
}

/// Samples a CSS gradient at a CSS-pixel position inside `rect`.
#[must_use]
pub(crate) fn gradient_color_at(
    kind: GradientKind,
    stops: &[GradientStop],
    rect: Rect,
    px: f32,
    py: f32,
) -> Color {
    let resolved = resolved_gradient_stops(stops);
    if resolved.is_empty() {
        return Color::rgba(0, 0, 0, 0.0);
    }
    let width = rect.width.max(1.0);
    let height = rect.height.max(1.0);
    let u = ((px - rect.x) / width).clamp(0.0, 1.0);
    let v = ((py - rect.y) / height).clamp(0.0, 1.0);
    let t = match kind {
        GradientKind::Linear { angle_deg } => {
            let radians = angle_deg.to_radians();
            let sin = radians.sin();
            let cos = radians.cos();
            let length = (width * sin).abs() + (height * cos).abs();
            if length <= f32::EPSILON {
                0.5
            } else {
                let dx = (u - 0.5) * width;
                let dy = (v - 0.5) * height;
                0.5 + (dx * sin - dy * cos) / length
            }
        }
        GradientKind::Radial {
            shape,
            center_x,
            center_y,
        } => {
            let cx = rect.x + width * center_x / 100.0;
            let cy = rect.y + height * center_y / 100.0;
            match shape {
                RadialShape::Circle => {
                    let radius = [
                        (rect.x - cx).hypot(rect.y - cy),
                        (rect.right() - cx).hypot(rect.y - cy),
                        (rect.x - cx).hypot(rect.bottom() - cy),
                        (rect.right() - cx).hypot(rect.bottom() - cy),
                    ]
                    .into_iter()
                    .fold(0.0f32, f32::max)
                    .max(f32::EPSILON);
                    (px - cx).hypot(py - cy) / radius
                }
                RadialShape::Ellipse => {
                    let nx = (px - cx) / (width * 0.5);
                    let ny = (py - cy) / (height * 0.5);
                    (nx * nx + ny * ny).sqrt() / std::f32::consts::SQRT_2
                }
            }
        }
    };
    let t = t.clamp(0.0, 1.0);
    let mut rgba = resolved[0].1;
    if t >= resolved[resolved.len() - 1].0 {
        rgba = resolved[resolved.len() - 1].1;
    } else {
        for pair in resolved.windows(2) {
            let (start_t, start_color) = pair[0];
            let (end_t, end_color) = pair[1];
            if t >= start_t && t <= end_t {
                let range = end_t - start_t;
                let fraction = if range <= f32::EPSILON {
                    0.0
                } else {
                    (t - start_t) / range
                };
                for channel in 0..4 {
                    rgba[channel] = start_color[channel]
                        + (end_color[channel] - start_color[channel]) * fraction;
                }
                break;
            }
        }
    }
    let to_u8 = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgba(to_u8(rgba[0]), to_u8(rgba[1]), to_u8(rgba[2]), rgba[3])
}

/// Average color of a gradient, used by the approximate GPU path.
#[must_use]
pub(crate) fn gradient_average_color(kind: GradientKind, stops: &[GradientStop]) -> Color {
    let resolved = resolved_gradient_stops(stops);
    if resolved.is_empty() {
        return Color::rgba(0, 0, 0, 0.0);
    }
    let mut sum = [0.0f32; 4];
    let samples = 16usize;
    for sample in 0..samples {
        let t = (sample as f32 + 0.5) / samples as f32;
        let mut color = resolved[0].1;
        if t >= resolved[resolved.len() - 1].0 {
            color = resolved[resolved.len() - 1].1;
        } else {
            for pair in resolved.windows(2) {
                let (start_t, start_color) = pair[0];
                let (end_t, end_color) = pair[1];
                if t >= start_t && t <= end_t {
                    let range = end_t - start_t;
                    let fraction = if range <= f32::EPSILON {
                        0.0
                    } else {
                        (t - start_t) / range
                    };
                    for channel in 0..4 {
                        color[channel] = start_color[channel]
                            + (end_color[channel] - start_color[channel]) * fraction;
                    }
                    break;
                }
            }
        }
        for channel in 0..4 {
            sum[channel] += color[channel];
        }
    }
    let _ = kind;
    let average = sum.map(|value| value / samples as f32);
    let to_u8 = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgba(
        to_u8(average[0]),
        to_u8(average[1]),
        to_u8(average[2]),
        average[3],
    )
}

/// Kind of display-list diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisplayListDiagnosticKind {
    /// An image box had zero width or height and could not be drawn.
    ZeroSizedImage,
    /// An image box had no associated decoded image resource.
    ImagePlaceholder,
}

impl DisplayListDiagnosticKind {
    /// Stable diagnostic code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ZeroSizedImage => "zero-sized-image",
            Self::ImagePlaceholder => "image-placeholder",
        }
    }
}

/// A display-list diagnostic tied to a layout box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayListDiagnostic {
    /// Diagnostic category.
    pub kind: DisplayListDiagnosticKind,
    /// Layout box related to the diagnostic.
    pub box_id: BoxId,
}

/// Map from DOM element nodes (image boxes) to decoded image resources.
#[derive(Debug, Clone, Default)]
pub struct ImageTable {
    entries: HashMap<NodeId, ImageId>,
    sizes: HashMap<ImageId, (u32, u32)>,
    backgrounds: HashMap<NodeId, HashMap<usize, (ImageId, u32, u32)>>,
}

impl ImageTable {
    /// Creates an empty image table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Associates a decoded image with a DOM node.
    pub fn insert(&mut self, node: NodeId, image: ImageId) {
        self.entries.insert(node, image);
    }

    /// Associates a decoded image and its intrinsic pixel size with a node.
    pub fn insert_sized(&mut self, node: NodeId, image: ImageId, width: u32, height: u32) {
        self.entries.insert(node, image);
        self.sizes.insert(image, (width, height));
    }

    /// Associates a CSS background image with layer 0 of an element node.
    pub fn insert_background(&mut self, node: NodeId, image: ImageId, width: u32, height: u32) {
        self.insert_background_layer(node, 0, image, width, height);
    }

    /// Associates a CSS background image with one layer of an element node.
    pub fn insert_background_layer(
        &mut self,
        node: NodeId,
        layer: usize,
        image: ImageId,
        width: u32,
        height: u32,
    ) {
        self.backgrounds
            .entry(node)
            .or_default()
            .insert(layer, (image, width, height));
        self.sizes.insert(image, (width, height));
    }

    /// Returns the image associated with a DOM node.
    #[must_use]
    pub fn get(&self, node: NodeId) -> Option<ImageId> {
        self.entries.get(&node).copied()
    }

    /// Returns the intrinsic dimensions recorded for an image id.
    #[must_use]
    pub fn size(&self, image: ImageId) -> Option<(u32, u32)> {
        self.sizes.get(&image).copied()
    }

    /// Returns the layer-0 background image and intrinsic size for an element node.
    #[must_use]
    pub fn background(&self, node: NodeId) -> Option<(ImageId, u32, u32)> {
        self.background_layer(node, 0)
    }

    /// Returns the background image and intrinsic size for one layer.
    #[must_use]
    pub fn background_layer(&self, node: NodeId, layer: usize) -> Option<(ImageId, u32, u32)> {
        self.backgrounds.get(&node)?.get(&layer).copied()
    }

    /// Returns the number of registered images.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns true when no images are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Ordered draw commands produced from a layout tree.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayList {
    /// Viewport size in CSS pixels.
    pub viewport: Size,
    /// Page background color (opaque white by default).
    pub background: Color,
    /// Draw commands in paint order.
    pub commands: Vec<DrawCommand>,
    /// Diagnostics produced while building the list.
    pub diagnostics: Vec<DisplayListDiagnostic>,
}

impl DisplayList {
    /// Returns true when every `PushClip` has a matching `PopClip` and no
    /// `PopClip` underflows.
    #[must_use]
    pub fn clips_balanced(&self) -> bool {
        let mut depth = 0usize;
        for command in &self.commands {
            match command {
                DrawCommand::PushClip { .. } => depth += 1,
                DrawCommand::PopClip => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        depth == 0
    }

    /// Number of commands in the list.
    #[must_use]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// Returns true when the list has no commands.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

/// Builds a display list from a layout tree and an image resource table.
///
/// The builder needs no DOM access: `<img>` boxes are recognized by their
/// layout `tag`, and image resources are looked up by the box's `NodeId` in
/// `images`.
#[must_use]
pub fn build_display_list(tree: &LayoutTree, images: &ImageTable) -> DisplayList {
    let viewport = Rect::new(
        0.0,
        0.0,
        tree.viewport.width.max(0.0),
        tree.viewport.height.max(0.0),
    );
    let background = Color::rgba(255, 255, 255, 1.0);
    let mut commands = Vec::new();
    let mut diagnostics = Vec::new();
    let mut clip_stack: Vec<Rect> = Vec::new();
    let mut painted_decor: HashSet<BoxId> = HashSet::new();

    for box_id in &tree.paint_order {
        let Some(layout_box) = tree.get(*box_id) else {
            continue;
        };
        if layout_box.style.visibility != vanta_style::Visibility::Visible {
            continue;
        }
        let ancestor_clip = ancestor_clip_rect(tree, *box_id, viewport);
        set_clip(&mut commands, &mut clip_stack, viewport, ancestor_clip);

        let is_element = layout_box.node.is_some()
            && !matches!(layout_box.kind, BoxKind::Text | BoxKind::AnonymousBlock);

        if is_element
            && ancestor_clip.width > 0.0
            && ancestor_clip.height > 0.0
            && !painted_decor.contains(box_id)
        {
            paint_decoration(&mut commands, layout_box, images);
            painted_decor.insert(*box_id);
            if layout_box.tag.as_deref() == Some("img") {
                let rect =
                    if layout_box.content_box.width > 0.0 && layout_box.content_box.height > 0.0 {
                        layout_box.content_box
                    } else {
                        layout_box.border_box
                    };
                if rect.width <= 0.0
                    || rect.height <= 0.0
                    || !rect.width.is_finite()
                    || !rect.height.is_finite()
                {
                    diagnostics.push(DisplayListDiagnostic {
                        kind: DisplayListDiagnosticKind::ZeroSizedImage,
                        box_id: *box_id,
                    });
                } else {
                    let image = layout_box.node.and_then(|node| images.get(node));
                    if let Some(image_id) = image {
                        if let Some((iw, ih)) = images.size(image_id) {
                            let (dest, cover_clip) = fitted_image_rect(
                                rect,
                                iw.max(1) as f32,
                                ih.max(1) as f32,
                                layout_box.style.object_fit,
                            );
                            if let Some(clip_rect) = cover_clip {
                                commands.push(DrawCommand::PushClip { rect: clip_rect });
                                commands.push(DrawCommand::Image {
                                    rect: dest,
                                    image: Some(image_id),
                                });
                                commands.push(DrawCommand::PopClip);
                            } else {
                                commands.push(DrawCommand::Image {
                                    rect: dest,
                                    image: Some(image_id),
                                });
                            }
                        } else {
                            commands.push(DrawCommand::Image {
                                rect,
                                image: Some(image_id),
                            });
                        }
                    } else if let Some(alt) = layout_box
                        .alt
                        .as_deref()
                        .filter(|alt| !alt.trim().is_empty())
                    {
                        let style = &layout_box.style;
                        commands.push(DrawCommand::TextRun {
                            rect: layout_box.content_box,
                            baseline: layout_box.content_box.y + style.font_size.max(12.0),
                            text: alt.trim().to_string(),
                            font_size: style.font_size.max(12.0),
                            color: style.color,
                            font_family: style.font_family.clone(),
                            font_weight: style.font_weight,
                            font_italic: style.font_style != vanta_style::FontStyle::Normal,
                        });
                    } else {
                        diagnostics.push(DisplayListDiagnostic {
                            kind: DisplayListDiagnosticKind::ImagePlaceholder,
                            box_id: *box_id,
                        });
                        commands.push(DrawCommand::Image { rect, image: None });
                    }
                }
            }
        }

        if !layout_box.lines.is_empty() {
            // Inline element backgrounds and borders paint before the text of
            // their fragments, even when the fragments live on an anonymous
            // block that is visited earlier in paint order.
            let mut inline_owners: Vec<BoxId> = Vec::new();
            for line in &layout_box.lines {
                for fragment in &line.fragments {
                    let mut chain = Vec::new();
                    let mut cursor = Some(fragment.box_id);
                    while let Some(id) = cursor {
                        if id == *box_id {
                            break;
                        }
                        let Some(owner) = tree.get(id) else {
                            break;
                        };
                        if owner.kind == BoxKind::Inline
                            && owner.node.is_some()
                            && owner.style.visibility == vanta_style::Visibility::Visible
                            && !painted_decor.contains(&id)
                        {
                            chain.push(id);
                        }
                        cursor = owner.parent;
                    }
                    chain.reverse();
                    for id in chain {
                        if !inline_owners.contains(&id) {
                            inline_owners.push(id);
                        }
                    }
                }
            }
            for id in inline_owners {
                if let Some(owner) = tree.get(id)
                    && ancestor_clip.width > 0.0
                    && ancestor_clip.height > 0.0
                {
                    paint_decoration(&mut commands, owner, images);
                    painted_decor.insert(id);
                }
            }
            let text_clip = match layout_box.clip_rect {
                Some(clip) => intersect_rect(ancestor_clip, clip),
                None => ancestor_clip,
            };
            set_clip(&mut commands, &mut clip_stack, viewport, text_clip);
            if text_clip.width > 0.0 && text_clip.height > 0.0 {
                for line in &layout_box.lines {
                    for fragment in &line.fragments {
                        if fragment.text.is_empty() || fragment.rect.width <= 0.0 {
                            continue;
                        }
                        let (font_size, color, font_family, font_weight, font_italic) = match tree
                            .get(fragment.box_id)
                        {
                            Some(owner)
                                if owner.style.visibility == vanta_style::Visibility::Visible =>
                            {
                                (
                                    owner.style.font_size,
                                    owner.style.color,
                                    owner.style.font_family.clone(),
                                    owner.style.font_weight,
                                    owner.style.font_style != vanta_style::FontStyle::Normal,
                                )
                            }
                            Some(_) => continue,
                            None => (
                                16.0,
                                Color::rgba(0, 0, 0, 1.0),
                                vec![FontFamily::Generic(vanta_style::GenericFamily::Serif)],
                                400.0,
                                false,
                            ),
                        };
                        commands.push(DrawCommand::TextRun {
                            rect: fragment.rect,
                            baseline: fragment.baseline,
                            text: fragment.text.clone(),
                            font_size,
                            color,
                            font_family,
                            font_weight,
                            font_italic,
                        });
                    }
                }
            }
        }
    }

    // Restore the empty clip stack before returning.
    set_clip(&mut commands, &mut clip_stack, viewport, viewport);
    debug_assert!(clip_stack.is_empty());

    DisplayList {
        viewport: tree.viewport,
        background,
        commands,
        diagnostics,
    }
}

fn fitted_image_rect(
    box_rect: Rect,
    intrinsic_w: f32,
    intrinsic_h: f32,
    fit: ObjectFit,
) -> (Rect, Option<Rect>) {
    let scale_fit = (box_rect.width / intrinsic_w)
        .min(box_rect.height / intrinsic_h)
        .max(0.0);
    let scale_cover = (box_rect.width / intrinsic_w)
        .max(box_rect.height / intrinsic_h)
        .max(0.0);
    let (draw_w, draw_h, clip) = match fit {
        ObjectFit::Fill => (box_rect.width, box_rect.height, None),
        ObjectFit::Contain => (
            intrinsic_w * scale_fit,
            intrinsic_h * scale_fit,
            Some(box_rect),
        ),
        ObjectFit::Cover => (
            intrinsic_w * scale_cover,
            intrinsic_h * scale_cover,
            Some(box_rect),
        ),
        ObjectFit::None => (intrinsic_w, intrinsic_h, Some(box_rect)),
        ObjectFit::ScaleDown => {
            let scale = scale_fit.min(1.0);
            (intrinsic_w * scale, intrinsic_h * scale, Some(box_rect))
        }
    };
    let x = box_rect.x + (box_rect.width - draw_w) * 0.5;
    let y = box_rect.y + (box_rect.height - draw_h) * 0.5;
    (Rect::new(x, y, draw_w, draw_h), clip)
}

fn paint_decoration(commands: &mut Vec<DrawCommand>, layout_box: &LayoutBox, images: &ImageTable) {
    let background_color = layout_box.style.background_color;
    if background_color.alpha > 0.0
        && layout_box.border_box.width > 0.0
        && layout_box.border_box.height > 0.0
    {
        commands.push(DrawCommand::FillRect {
            rect: layout_box.border_box,
            color: background_color,
        });
    }
    if let Some(node) = layout_box.node {
        let mut layers = layout_box.style.background_layers.clone();
        if layers.is_empty()
            && let Some(background) = &layout_box.style.background_image
        {
            layers.push(BackgroundLayer {
                image: ComputedBackgroundImage::Url(background.clone()),
                size: layout_box.style.background_size,
                repeat: layout_box.style.background_repeat,
                position: layout_box.style.background_position,
            });
        }
        for (layer_index, layer) in layers.iter().enumerate().rev() {
            match &layer.image {
                ComputedBackgroundImage::Url(_) => {
                    if let Some((image, img_w, img_h)) = images.background_layer(node, layer_index)
                    {
                        push_background_image(
                            commands,
                            layout_box.border_box,
                            image,
                            img_w,
                            img_h,
                            layer.size,
                            layer.repeat,
                            layer.position,
                        );
                    }
                }
                ComputedBackgroundImage::LinearGradient(gradient) => {
                    push_background_gradient(
                        commands,
                        layout_box.border_box,
                        GradientKind::Linear {
                            angle_deg: gradient.angle_deg,
                        },
                        gradient.stops.clone(),
                        layer.size,
                        layer.repeat,
                        layer.position,
                    );
                }
                ComputedBackgroundImage::RadialGradient(gradient) => {
                    push_background_gradient(
                        commands,
                        layout_box.border_box,
                        GradientKind::Radial {
                            shape: gradient.shape,
                            center_x: gradient.center_x,
                            center_y: gradient.center_y,
                        },
                        gradient.stops.clone(),
                        layer.size,
                        layer.repeat,
                        layer.position,
                    );
                }
                ComputedBackgroundImage::None => {}
            }
        }
    }
    let border_colors = BorderColors {
        top: layout_box.style.border.top.color,
        right: layout_box.style.border.right.color,
        bottom: layout_box.style.border.bottom.color,
        left: layout_box.style.border.left.color,
    };
    let has_border = layout_box.border.top > 0.0
        || layout_box.border.right > 0.0
        || layout_box.border.bottom > 0.0
        || layout_box.border.left > 0.0;
    if has_border && layout_box.border_box.width > 0.0 && layout_box.border_box.height > 0.0 {
        commands.push(DrawCommand::Border {
            rect: layout_box.border_box,
            edges: layout_box.border,
            colors: border_colors,
        });
    }
}

fn background_axis_offset(
    component: ComputedLengthPercentage,
    area_size: f32,
    tile_size: f32,
) -> f32 {
    match component {
        ComputedLengthPercentage::Px(px) => px,
        ComputedLengthPercentage::Percent(percent) => (area_size - tile_size) * percent / 100.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_background_image(
    commands: &mut Vec<DrawCommand>,
    box_rect: Rect,
    image: ImageId,
    img_w: u32,
    img_h: u32,
    size: BackgroundSize,
    repeat: BackgroundRepeat,
    position: BackgroundPosition,
) {
    if box_rect.width <= 0.0 || box_rect.height <= 0.0 || img_w == 0 || img_h == 0 {
        return;
    }
    let iw = img_w as f32;
    let ih = img_h as f32;
    let (tile_w, tile_h) = resolve_background_tile(size, box_rect, iw, ih);
    if tile_w <= 0.0 || tile_h <= 0.0 || !tile_w.is_finite() || !tile_h.is_finite() {
        return;
    }
    let offset_x = background_axis_offset(position.x, box_rect.width, tile_w);
    let offset_y = background_axis_offset(position.y, box_rect.height, tile_h);
    let origin_x = box_rect.x + offset_x;
    let origin_y = box_rect.y + offset_y;
    let (repeat_x, repeat_y) = match repeat {
        BackgroundRepeat::Repeat => (true, true),
        BackgroundRepeat::RepeatX => (true, false),
        BackgroundRepeat::RepeatY => (false, true),
        BackgroundRepeat::NoRepeat => (false, false),
    };
    let xs = if repeat_x {
        repeat_tiles_tiled(origin_x, box_rect.x, box_rect.right(), tile_w)
    } else {
        vec![origin_x]
    };
    let ys = if repeat_y {
        repeat_tiles_tiled(origin_y, box_rect.y, box_rect.bottom(), tile_h)
    } else {
        vec![origin_y]
    };
    let max_tiles = 256usize;
    let mut total = 0usize;
    commands.push(DrawCommand::PushClip { rect: box_rect });
    for y in &ys {
        for x in &xs {
            if total >= max_tiles {
                break;
            }
            let dest = Rect::new(*x, *y, tile_w, tile_h);
            if dest.right() <= box_rect.x
                || dest.x >= box_rect.right()
                || dest.bottom() <= box_rect.y
                || dest.y >= box_rect.bottom()
            {
                continue;
            }
            commands.push(DrawCommand::Image {
                rect: dest,
                image: Some(image),
            });
            total += 1;
        }
    }
    commands.push(DrawCommand::PopClip);
}

fn resolve_background_tile(
    size: BackgroundSize,
    box_rect: Rect,
    intrinsic_w: f32,
    intrinsic_h: f32,
) -> (f32, f32) {
    match size {
        BackgroundSize::Auto => (intrinsic_w, intrinsic_h),
        BackgroundSize::Cover => {
            let scale = (box_rect.width / intrinsic_w).max(box_rect.height / intrinsic_h);
            (intrinsic_w * scale, intrinsic_h * scale)
        }
        BackgroundSize::Contain => {
            let scale = (box_rect.width / intrinsic_w).min(box_rect.height / intrinsic_h);
            (intrinsic_w * scale, intrinsic_h * scale)
        }
        BackgroundSize::Explicit { width, height } => {
            let resolve = |value: Option<ComputedLengthPercentage>, area: f32| match value {
                Some(ComputedLengthPercentage::Px(px)) => Some(px),
                Some(ComputedLengthPercentage::Percent(percent)) => Some(area * percent / 100.0),
                None => None,
            };
            let width = resolve(width, box_rect.width);
            let height = resolve(height, box_rect.height);
            match (width, height) {
                (Some(width), Some(height)) => (width, height),
                (Some(width), None) => (width, width * intrinsic_h / intrinsic_w),
                (None, Some(height)) => (height * intrinsic_w / intrinsic_h, height),
                (None, None) => (intrinsic_w, intrinsic_h),
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_background_gradient(
    commands: &mut Vec<DrawCommand>,
    box_rect: Rect,
    kind: GradientKind,
    stops: Vec<GradientStop>,
    size: BackgroundSize,
    repeat: BackgroundRepeat,
    position: BackgroundPosition,
) {
    if box_rect.width <= 0.0 || box_rect.height <= 0.0 || stops.len() < 2 {
        return;
    }
    let (tile_w, tile_h) = resolve_background_tile(size, box_rect, box_rect.width, box_rect.height);
    if tile_w <= 0.0 || tile_h <= 0.0 || !tile_w.is_finite() || !tile_h.is_finite() {
        return;
    }
    let offset_x = background_axis_offset(position.x, box_rect.width, tile_w);
    let offset_y = background_axis_offset(position.y, box_rect.height, tile_h);
    let origin_x = box_rect.x + offset_x;
    let origin_y = box_rect.y + offset_y;
    let (repeat_x, repeat_y) = match repeat {
        BackgroundRepeat::Repeat => (true, true),
        BackgroundRepeat::RepeatX => (true, false),
        BackgroundRepeat::RepeatY => (false, true),
        BackgroundRepeat::NoRepeat => (false, false),
    };
    let xs = if repeat_x {
        repeat_tiles_tiled(origin_x, box_rect.x, box_rect.right(), tile_w)
    } else {
        vec![origin_x]
    };
    let ys = if repeat_y {
        repeat_tiles_tiled(origin_y, box_rect.y, box_rect.bottom(), tile_h)
    } else {
        vec![origin_y]
    };
    let max_tiles = 64usize;
    let mut total = 0usize;
    commands.push(DrawCommand::PushClip { rect: box_rect });
    for y in &ys {
        for x in &xs {
            if total >= max_tiles {
                break;
            }
            let dest = Rect::new(*x, *y, tile_w, tile_h);
            if dest.right() <= box_rect.x
                || dest.x >= box_rect.right()
                || dest.bottom() <= box_rect.y
                || dest.y >= box_rect.bottom()
            {
                continue;
            }
            commands.push(DrawCommand::Gradient {
                rect: dest,
                kind,
                stops: stops.clone(),
            });
            total += 1;
        }
    }
    commands.push(DrawCommand::PopClip);
}

fn repeat_tiles_tiled(origin: f32, area_start: f32, area_end: f32, tile: f32) -> Vec<f32> {
    if tile <= 0.0 || !tile.is_finite() {
        return Vec::new();
    }
    // Anchor the tile grid at the computed background-position origin, and
    // extend it backwards so the whole painting area is covered.
    let mut start = origin + (area_start - origin).rem_euclid(tile);
    if start > area_start {
        start -= tile;
    }
    let mut out = Vec::new();
    let mut x = start;
    while x < area_end {
        out.push(x);
        if out.len() >= 512 {
            break;
        }
        x += tile;
    }
    out
}

/// Clip rectangle for a box: viewport intersected with strict ancestors'
/// `clip_rect` values.
fn ancestor_clip_rect(tree: &LayoutTree, box_id: BoxId, viewport: Rect) -> Rect {
    let mut clip = viewport;
    let mut current = tree.get(box_id).and_then(|layout_box| layout_box.parent);
    while let Some(parent_id) = current {
        let Some(parent) = tree.get(parent_id) else {
            break;
        };
        if let Some(parent_clip) = parent.clip_rect {
            clip = intersect_rect(clip, parent_clip);
        }
        current = parent.parent;
    }
    clip
}

fn intersect_rect(a: Rect, b: Rect) -> Rect {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = a.right().min(b.right());
    let bottom = a.bottom().min(b.bottom());
    Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

/// Sets the effective clip to `target`. Targets are cumulative (viewport
/// intersected with ancestor clips), so the stack never needs more than one
/// nested frame: the viewport is the implicit base clip.
fn set_clip(commands: &mut Vec<DrawCommand>, stack: &mut Vec<Rect>, viewport: Rect, target: Rect) {
    if target == viewport {
        if stack.pop().is_some() {
            commands.push(DrawCommand::PopClip);
        }
        return;
    }
    if stack.last() == Some(&target) {
        return;
    }
    if stack.pop().is_some() {
        commands.push(DrawCommand::PopClip);
    }
    commands.push(DrawCommand::PushClip { rect: target });
    stack.push(target);
}
