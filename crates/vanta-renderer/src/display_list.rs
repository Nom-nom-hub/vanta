//! Display list produced from a Phase 4 layout tree.
//!
//! A display list is a flat, ordered list of paint commands in CSS pixels.
//! Boxes are visited in the layout tree's basic `paint_order`. Each box emits
//! its background, border, image placeholder/image, and line-box text runs.
//! Clipping is expressed with an explicit, balanced `PushClip`/`PopClip` stack
//! derived from ancestor `clip_rect` values.

use std::collections::HashMap;

use vanta_dom::NodeId;
use vanta_layout::{BoxId, BoxKind, LayoutTree, Rect, Size};
use vanta_style::Color;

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
    /// Clips subsequent commands to `rect` (intersected with outer clips).
    PushClip {
        /// Clip rectangle in CSS pixels.
        rect: Rect,
    },
    /// Restores the clipping region before the matching `PushClip`.
    PopClip,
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

    /// Returns the image associated with a DOM node.
    #[must_use]
    pub fn get(&self, node: NodeId) -> Option<ImageId> {
        self.entries.get(&node).copied()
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

    for box_id in &tree.paint_order {
        let Some(layout_box) = tree.get(*box_id) else {
            continue;
        };
        let ancestor_clip = ancestor_clip_rect(tree, *box_id, viewport);
        set_clip(&mut commands, &mut clip_stack, viewport, ancestor_clip);

        let is_element = layout_box.node.is_some()
            && !matches!(layout_box.kind, BoxKind::Text | BoxKind::AnonymousBlock);

        if is_element && ancestor_clip.width > 0.0 && ancestor_clip.height > 0.0 {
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
            if has_border && layout_box.border_box.width > 0.0 && layout_box.border_box.height > 0.0
            {
                commands.push(DrawCommand::Border {
                    rect: layout_box.border_box,
                    edges: layout_box.border,
                    colors: border_colors,
                });
            }
            if layout_box.tag.as_deref() == Some("img") {
                let rect =
                    if layout_box.content_box.width > 0.0 && layout_box.content_box.height > 0.0 {
                        layout_box.content_box
                    } else {
                        layout_box.border_box
                    };
                if rect.width <= 0.0 || rect.height <= 0.0 {
                    diagnostics.push(DisplayListDiagnostic {
                        kind: DisplayListDiagnosticKind::ZeroSizedImage,
                        box_id: *box_id,
                    });
                } else {
                    let image = layout_box.node.and_then(|node| images.get(node));
                    if image.is_none() {
                        diagnostics.push(DisplayListDiagnostic {
                            kind: DisplayListDiagnosticKind::ImagePlaceholder,
                            box_id: *box_id,
                        });
                    }
                    commands.push(DrawCommand::Image { rect, image });
                }
            }
        }

        if !layout_box.lines.is_empty() {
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
                        let (font_size, color) = match tree.get(fragment.box_id) {
                            Some(owner) => (owner.style.font_size, owner.style.color),
                            None => (16.0, Color::rgba(0, 0, 0, 1.0)),
                        };
                        commands.push(DrawCommand::TextRun {
                            rect: fragment.rect,
                            baseline: fragment.baseline,
                            text: fragment.text.clone(),
                            font_size,
                            color,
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
