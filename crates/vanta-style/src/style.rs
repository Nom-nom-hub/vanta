use std::collections::HashMap;
use std::fmt;

use vanta_core::ByteSpan;
use vanta_css::{
    CssErrorKind, DEFAULT_MAX_DIAGNOSTICS, MatchContext, MatchError, Specificity, matches_selector,
};
use vanta_dom::{Document, NodeId};

use crate::media::MediaContext;
use crate::stylesheet::{Origin, StyleDeclaration, Stylesheet, parse_inline_style};
use crate::values::{
    AlignContent, AlignItems, AlignSelf, BackgroundLayer, BackgroundPosition, BackgroundRepeat,
    BackgroundSize, BorderStyle, BoxSizing, Clear, Color, ComputedBackgroundImage,
    ComputedLengthPercentage, ComputedLengthPercentageAuto, CssWideKeyword, Display, FlexDirection,
    FlexWrap, Float, FontFamily, FontStyle, GenericFamily, GradientStop, GridAutoFlow, GridBreadth,
    GridLineValue, GridTrack, INITIAL_FONT_SIZE, JustifyContent, JustifyItems, LineHeight,
    LinearGradient, LonghandProperty, ObjectFit, Overflow, Position, RadialGradient, Sides,
    SpecifiedBackgroundImage, SpecifiedBackgroundSize, SpecifiedBorderWidth, SpecifiedColor,
    SpecifiedFontSize, SpecifiedFontWeight, SpecifiedGridBreadth, SpecifiedGridTrack,
    SpecifiedLengthPercentage, SpecifiedLengthPercentageAuto, SpecifiedValue,
    SpecifiedVerticalAlign, TextAlign, VerticalAlign, Visibility, WhiteSpace, parse_legacy_color,
};

/// Computed border side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComputedBorder {
    /// Computed border width in CSS pixels (`0` when style is none/hidden).
    pub width: f32,
    /// Computed border style.
    pub style: BorderStyle,
    /// Computed border color.
    pub color: Color,
}

/// Complete computed style for one element.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyle {
    /// Computed `color`.
    pub color: Color,
    /// Computed `background-color`.
    pub background_color: Color,
    /// Computed `background-image` URL, or `None` for no image.
    pub background_image: Option<String>,
    /// Computed `background-size`.
    pub background_size: BackgroundSize,
    /// Computed `background-repeat`.
    pub background_repeat: BackgroundRepeat,
    /// Computed `background-position`.
    pub background_position: BackgroundPosition,
    /// All computed background layers in CSS order (first is topmost).
    pub background_layers: Vec<BackgroundLayer>,
    /// Computed `float`.
    pub float: Float,
    /// Computed `clear`.
    pub clear: Clear,
    /// Computed `vertical-align`.
    pub vertical_align: VerticalAlign,
    /// Computed `object-fit` for replaced elements.
    pub object_fit: ObjectFit,
    /// Computed `font-family`.
    pub font_family: Vec<FontFamily>,
    /// Computed `font-size` in CSS pixels.
    pub font_size: f32,
    /// Computed `font-weight` numeric value.
    pub font_weight: f32,
    /// Computed `font-style`.
    pub font_style: FontStyle,
    /// Computed `text-align`.
    pub text_align: TextAlign,
    /// Computed `display`.
    pub display: Display,
    /// Computed `visibility`.
    pub visibility: Visibility,
    /// Computed `width`.
    pub width: ComputedLengthPercentageAuto,
    /// Computed `height`.
    pub height: ComputedLengthPercentageAuto,
    /// Computed `max-width` (`None` means `none`).
    pub max_width: Option<ComputedLengthPercentage>,
    /// Computed `min-width` (`None` means `auto`/zero).
    pub min_width: Option<ComputedLengthPercentage>,
    /// Computed `max-height` (`None` means `none`).
    pub max_height: Option<ComputedLengthPercentage>,
    /// Computed `min-height` (`None` means `auto`/zero).
    pub min_height: Option<ComputedLengthPercentage>,
    /// Computed margin sides.
    pub margin: Sides<ComputedLengthPercentageAuto>,
    /// Computed padding sides.
    pub padding: Sides<ComputedLengthPercentage>,
    /// Computed border sides.
    pub border: Sides<ComputedBorder>,
    /// Computed `box-sizing`.
    pub box_sizing: BoxSizing,
    /// Computed `position`.
    pub position: Position,
    /// Computed `top`/`right`/`bottom`/`left` sides.
    pub inset: Sides<ComputedLengthPercentageAuto>,
    /// Computed `overflow-x`.
    pub overflow_x: Overflow,
    /// Computed `overflow-y`.
    pub overflow_y: Overflow,
    /// Computed `flex-direction`.
    pub flex_direction: FlexDirection,
    /// Computed `flex-wrap`.
    pub flex_wrap: FlexWrap,
    /// Computed `justify-content`.
    pub justify_content: JustifyContent,
    /// Computed `align-items`.
    pub align_items: AlignItems,
    /// Computed `align-self`.
    pub align_self: AlignSelf,
    /// Computed `align-content`.
    pub align_content: AlignContent,
    /// Computed `flex-grow`.
    pub flex_grow: f32,
    /// Computed `flex-shrink`.
    pub flex_shrink: f32,
    /// Computed `flex-basis`.
    pub flex_basis: ComputedLengthPercentageAuto,
    /// Computed `order`.
    pub order: i32,
    /// Computed `row-gap` in CSS pixels.
    pub row_gap: f32,
    /// Computed `column-gap` in CSS pixels.
    pub column_gap: f32,
    /// Computed `z-index` (`None` is `auto`).
    pub z_index: Option<i32>,
    /// Computed `white-space`.
    pub white_space: WhiteSpace,
    /// Computed `line-height`.
    pub line_height: LineHeight,
    /// Computed `grid-template-columns`.
    pub grid_template_columns: Vec<GridTrack>,
    /// Computed `grid-template-rows`.
    pub grid_template_rows: Vec<GridTrack>,
    /// Computed `grid-template-areas` rows of area names.
    pub grid_template_areas: Vec<Vec<Option<String>>>,
    /// Computed `grid-auto-flow`.
    pub grid_auto_flow: GridAutoFlow,
    /// Computed `grid-column-start`.
    pub grid_column_start: GridLineValue,
    /// Computed `grid-column-end`.
    pub grid_column_end: GridLineValue,
    /// Computed `grid-row-start`.
    pub grid_row_start: GridLineValue,
    /// Computed `grid-row-end`.
    pub grid_row_end: GridLineValue,
    /// Named `grid-area`, when a grid-area name was specified.
    pub grid_area_name: Option<String>,
    /// Computed `justify-items`.
    pub justify_items: JustifyItems,
    /// True when this element or an ancestor has `display: none`.
    pub layout_excluded: bool,
}

impl ComputedStyle {
    /// Returns the initial computed style values.
    #[must_use]
    pub fn initial() -> Self {
        let zero_margin = ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(0.0));
        Self {
            color: Color::rgba(0, 0, 0, 1.0),
            background_color: Color::rgba(0, 0, 0, 0.0),
            background_image: None,
            background_size: BackgroundSize::Auto,
            background_repeat: BackgroundRepeat::Repeat,
            background_position: BackgroundPosition::initial(),
            background_layers: Vec::new(),
            float: Float::None,
            clear: Clear::None,
            vertical_align: VerticalAlign::Baseline,
            object_fit: ObjectFit::Fill,
            font_family: vec![FontFamily::Generic(GenericFamily::Serif)],
            font_size: INITIAL_FONT_SIZE,
            font_weight: 400.0,
            font_style: FontStyle::Normal,
            text_align: TextAlign::Start,
            display: Display::Inline,
            visibility: Visibility::Visible,
            width: ComputedLengthPercentageAuto::Auto,
            height: ComputedLengthPercentageAuto::Auto,
            max_width: None,
            min_width: None,
            max_height: None,
            min_height: None,
            margin: Sides::all(zero_margin),
            padding: Sides::all(ComputedLengthPercentage::Px(0.0)),
            border: Sides::all(ComputedBorder {
                width: 0.0,
                style: BorderStyle::None,
                color: Color::rgba(0, 0, 0, 1.0),
            }),
            box_sizing: BoxSizing::ContentBox,
            position: Position::Static,
            inset: Sides::all(ComputedLengthPercentageAuto::Auto),
            overflow_x: Overflow::Visible,
            overflow_y: Overflow::Visible,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            justify_content: JustifyContent::FlexStart,
            align_items: AlignItems::Stretch,
            align_self: AlignSelf::Auto,
            align_content: AlignContent::Stretch,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: ComputedLengthPercentageAuto::Auto,
            order: 0,
            row_gap: 0.0,
            column_gap: 0.0,
            z_index: None,
            white_space: WhiteSpace::Normal,
            line_height: LineHeight::Normal,
            grid_template_columns: Vec::new(),
            grid_template_rows: Vec::new(),
            grid_template_areas: Vec::new(),
            grid_auto_flow: GridAutoFlow::Row,
            grid_column_start: GridLineValue::Auto,
            grid_column_end: GridLineValue::Auto,
            grid_row_start: GridLineValue::Auto,
            grid_row_end: GridLineValue::Auto,
            grid_area_name: None,
            justify_items: JustifyItems::Stretch,
            layout_excluded: false,
        }
    }
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self::initial()
    }
}

/// One style-tree diagnostic tied to an element when applicable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyleDiagnostic {
    /// Diagnostic category.
    pub kind: CssErrorKind,
    /// Span in inline style text or stylesheet input.
    pub span: ByteSpan,
    /// Element whose inline style produced the diagnostic, if any.
    pub element: Option<NodeId>,
}

/// Computed styles and inline-style diagnostics for a document tree.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleTree {
    /// Computed style per connected element, keyed by DOM handle.
    pub styles: HashMap<NodeId, ComputedStyle>,
    /// Inline-style diagnostics in tree order.
    pub diagnostics: Vec<StyleDiagnostic>,
    /// Diagnostics discarded after the cap.
    pub dropped_diagnostics: u64,
}

impl StyleTree {
    /// Returns the computed style for an element.
    #[must_use]
    pub fn get(&self, element: NodeId) -> Option<&ComputedStyle> {
        self.styles.get(&element)
    }

    /// Number of styled elements.
    #[must_use]
    pub fn len(&self) -> usize {
        self.styles.len()
    }

    /// True when no elements were styled.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
    }
}

/// Style computation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleError {
    /// Selector matching failed (for example, a visit budget was exceeded).
    Match(MatchError),
}

impl fmt::Display for StyleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Match(error) => write!(f, "selector matching failed: {error}"),
        }
    }
}

impl std::error::Error for StyleError {}

impl From<MatchError> for StyleError {
    fn from(error: MatchError) -> Self {
        Self::Match(error)
    }
}

#[derive(Debug, Clone)]
struct CascadeKey {
    origin_rank: u8,
    inline: bool,
    ids: u32,
    classes: u32,
    elements: u32,
    order: u64,
}

impl CascadeKey {
    fn new(
        origin: Origin,
        important: bool,
        inline: bool,
        specificity: Specificity,
        order: u64,
    ) -> Self {
        Self {
            origin_rank: origin.precedence_rank(important),
            inline,
            ids: specificity.ids,
            classes: specificity.classes,
            elements: specificity.elements,
            order,
        }
    }
}

#[derive(Debug, Clone)]
struct CascadeWinner {
    key: CascadeKey,
    value: SpecifiedValue,
}

impl PartialEq for CascadeKey {
    fn eq(&self, other: &Self) -> bool {
        self.origin_rank == other.origin_rank
            && self.inline == other.inline
            && self.ids == other.ids
            && self.classes == other.classes
            && self.elements == other.elements
            && self.order == other.order
    }
}

impl Eq for CascadeKey {}

impl PartialOrd for CascadeKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CascadeKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.origin_rank
            .cmp(&other.origin_rank)
            .then_with(|| self.inline.cmp(&other.inline))
            .then_with(|| self.ids.cmp(&other.ids))
            .then_with(|| self.classes.cmp(&other.classes))
            .then_with(|| self.elements.cmp(&other.elements))
            .then_with(|| self.order.cmp(&other.order))
    }
}

struct StyleDiagnosticSink {
    diagnostics: Vec<StyleDiagnostic>,
    dropped: u64,
    max: usize,
}

impl StyleDiagnosticSink {
    fn new(max: usize) -> Self {
        Self {
            diagnostics: Vec::new(),
            dropped: 0,
            max,
        }
    }

    fn push(&mut self, diagnostic: StyleDiagnostic) {
        if self.diagnostics.len() < self.max {
            self.diagnostics.push(diagnostic);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }
}

/// Computes styles for all elements connected to `document`'s root.
///
/// Stylesheets are evaluated in the provided slice order; origin and
/// importance ranks decide precedence first. Inline `style` attributes are
/// parsed as author-origin inline declarations. Detached nodes and template
/// contents are not styled.
pub fn compute_styles(
    document: &Document,
    stylesheets: &[Stylesheet],
    media: &MediaContext,
    context: &MatchContext,
) -> Result<StyleTree, StyleError> {
    let mut styles: HashMap<NodeId, ComputedStyle> = HashMap::new();
    let mut sink = StyleDiagnosticSink::new(DEFAULT_MAX_DIAGNOSTICS);
    let mut stack: Vec<(NodeId, f32)> = document
        .element_children(document.root())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|element| (element, INITIAL_FONT_SIZE))
        .collect();

    while let Some((element, root_font_size)) = stack.pop() {
        let inline = document
            .element(element)
            .and_then(|data| data.attribute("style"))
            .map(parse_inline_style);
        if let Some(inline) = &inline {
            for diagnostic in &inline.diagnostics {
                sink.push(StyleDiagnostic {
                    kind: diagnostic.kind,
                    span: diagnostic.span,
                    element: Some(element),
                });
            }
        }
        let inline_declarations = inline
            .as_ref()
            .map_or(&[][..], |parsed| parsed.declarations.as_slice());
        let parent_element = document
            .parent(element)
            .filter(|parent| document.element(*parent).is_some());
        let computed = {
            let parent_style = parent_element.and_then(|parent| styles.get(&parent));
            compute_element_style(
                document,
                element,
                parent_style,
                stylesheets,
                inline_declarations,
                media,
                context,
                root_font_size,
            )?
        };
        let is_root_element = document.parent(element) == Some(document.root());
        let child_root_font_size = if is_root_element {
            computed.font_size
        } else {
            root_font_size
        };
        styles.insert(element, computed);
        let children: Vec<NodeId> = document.element_children(element).collect();
        for child in children.into_iter().rev() {
            stack.push((child, child_root_font_size));
        }
    }

    Ok(StyleTree {
        styles,
        diagnostics: sink.diagnostics,
        dropped_diagnostics: sink.dropped,
    })
}

fn consider(
    winners: &mut [Option<CascadeWinner>; LonghandProperty::ALL.len()],
    property: LonghandProperty,
    value: &SpecifiedValue,
    key: CascadeKey,
) {
    let slot = &mut winners[property.index()];
    if slot.as_ref().is_none_or(|current| key > current.key) {
        *slot = Some(CascadeWinner {
            key,
            value: value.clone(),
        });
    }
}

fn win(
    winners: &[Option<CascadeWinner>; LonghandProperty::ALL.len()],
    property: LonghandProperty,
) -> Option<&SpecifiedValue> {
    winners[property.index()]
        .as_ref()
        .map(|winner| &winner.value)
}

#[allow(clippy::too_many_arguments)]
fn compute_element_style(
    document: &Document,
    element: NodeId,
    parent: Option<&ComputedStyle>,
    stylesheets: &[Stylesheet],
    inline_declarations: &[StyleDeclaration],
    media: &MediaContext,
    context: &MatchContext,
    root_font_size: f32,
) -> Result<ComputedStyle, StyleError> {
    let mut winners: [Option<CascadeWinner>; LonghandProperty::ALL.len()] =
        std::array::from_fn(|_| None);
    let mut order = 0u64;
    for stylesheet in stylesheets {
        for rule in &stylesheet.rules {
            if !rule
                .media
                .iter()
                .all(|conditions| conditions.matches(media))
            {
                continue;
            }
            let mut best_specificity: Option<Specificity> = None;
            for selector in &rule.selectors.selectors {
                if matches_selector(document, element, selector, context)? {
                    let specificity = selector.specificity();
                    best_specificity = Some(match best_specificity {
                        Some(current) if current >= specificity => current,
                        _ => specificity,
                    });
                }
            }
            let Some(specificity) = best_specificity else {
                continue;
            };
            for declaration in &rule.declarations {
                order = order.saturating_add(1);
                consider(
                    &mut winners,
                    declaration.property,
                    &declaration.value,
                    CascadeKey::new(
                        stylesheet.origin,
                        declaration.important,
                        false,
                        specificity,
                        order,
                    ),
                );
            }
        }
    }
    for declaration in inline_declarations {
        order = order.saturating_add(1);
        consider(
            &mut winners,
            declaration.property,
            &declaration.value,
            CascadeKey::new(
                Origin::Author,
                declaration.important,
                true,
                Specificity::default(),
                order,
            ),
        );
    }

    let parent_font_size = parent.map_or(INITIAL_FONT_SIZE, |style| style.font_size);
    let initial_color = Color::rgba(0, 0, 0, 1.0);
    let color_specified = resolve_color(
        LonghandProperty::Color,
        win(&winners, LonghandProperty::Color),
        parent,
        initial_color,
    );
    let current_color = parent.map_or(initial_color, |style| style.color);
    let color = resolve_actual_color(color_specified, current_color);
    let own_font_size = resolve_font_size(
        win(&winners, LonghandProperty::FontSize),
        parent,
        parent_font_size,
        root_font_size,
        media,
    );
    let mut background_color = resolve_actual_color(
        resolve_color(
            LonghandProperty::BackgroundColor,
            win(&winners, LonghandProperty::BackgroundColor),
            parent,
            Color::rgba(0, 0, 0, 0.0),
        ),
        color,
    );
    if win(&winners, LonghandProperty::BackgroundColor).is_none()
        && let Some(element_data) = document.element(element)
        && matches!(
            element_data.local_name().to_ascii_lowercase().as_str(),
            "body" | "table" | "tr" | "td" | "th"
        )
        && let Some(raw) = element_data.attribute("bgcolor")
        && let Some(legacy) = parse_legacy_color(raw)
    {
        background_color = legacy;
    }
    let background_layers = resolve_background_layers(
        &winners,
        parent,
        own_font_size,
        root_font_size,
        media,
        color,
    );
    let first_layer = background_layers.first();
    let background_image = first_layer.and_then(|layer| match &layer.image {
        ComputedBackgroundImage::Url(url) => Some(url.clone()),
        _ => None,
    });
    let background_size = first_layer.map_or(BackgroundSize::Auto, |layer| layer.size);
    let background_repeat = first_layer.map_or(BackgroundRepeat::Repeat, |layer| layer.repeat);
    let background_position =
        first_layer.map_or(BackgroundPosition::initial(), |layer| layer.position);
    let object_fit = resolve_discrete(
        LonghandProperty::ObjectFit,
        win(&winners, LonghandProperty::ObjectFit),
        parent,
        ObjectFit::Fill,
        |style| style.object_fit,
        |value| match value {
            SpecifiedValue::ObjectFit(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let font_family = resolve_font_family(win(&winners, LonghandProperty::FontFamily), parent);
    let font_weight = resolve_font_weight(win(&winners, LonghandProperty::FontWeight), parent);
    let font_style = resolve_font_style(win(&winners, LonghandProperty::FontStyle), parent);
    let text_align = resolve_text_align(win(&winners, LonghandProperty::TextAlign), parent);
    let display = resolve_display(win(&winners, LonghandProperty::Display), parent);
    let width = resolve_width_height(
        LonghandProperty::Width,
        win(&winners, LonghandProperty::Width),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let height = resolve_width_height(
        LonghandProperty::Height,
        win(&winners, LonghandProperty::Height),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let max_width = resolve_size_limit(
        LonghandProperty::MaxWidth,
        win(&winners, LonghandProperty::MaxWidth),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let min_width = resolve_size_limit(
        LonghandProperty::MinWidth,
        win(&winners, LonghandProperty::MinWidth),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let max_height = resolve_size_limit(
        LonghandProperty::MaxHeight,
        win(&winners, LonghandProperty::MaxHeight),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let min_height = resolve_size_limit(
        LonghandProperty::MinHeight,
        win(&winners, LonghandProperty::MinHeight),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let margin_top = resolve_margin_side(
        LonghandProperty::MarginTop,
        win(&winners, LonghandProperty::MarginTop),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let margin_right = resolve_margin_side(
        LonghandProperty::MarginRight,
        win(&winners, LonghandProperty::MarginRight),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let margin_bottom = resolve_margin_side(
        LonghandProperty::MarginBottom,
        win(&winners, LonghandProperty::MarginBottom),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let margin_left = resolve_margin_side(
        LonghandProperty::MarginLeft,
        win(&winners, LonghandProperty::MarginLeft),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let padding_top = resolve_padding_side(
        LonghandProperty::PaddingTop,
        win(&winners, LonghandProperty::PaddingTop),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let padding_right = resolve_padding_side(
        LonghandProperty::PaddingRight,
        win(&winners, LonghandProperty::PaddingRight),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let padding_bottom = resolve_padding_side(
        LonghandProperty::PaddingBottom,
        win(&winners, LonghandProperty::PaddingBottom),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let padding_left = resolve_padding_side(
        LonghandProperty::PaddingLeft,
        win(&winners, LonghandProperty::PaddingLeft),
        parent,
        own_font_size,
        root_font_size,
        media,
    );

    let border_top_style = resolve_border_style(
        LonghandProperty::BorderTopStyle,
        win(&winners, LonghandProperty::BorderTopStyle),
        parent,
    );
    let border_right_style = resolve_border_style(
        LonghandProperty::BorderRightStyle,
        win(&winners, LonghandProperty::BorderRightStyle),
        parent,
    );
    let border_bottom_style = resolve_border_style(
        LonghandProperty::BorderBottomStyle,
        win(&winners, LonghandProperty::BorderBottomStyle),
        parent,
    );
    let border_left_style = resolve_border_style(
        LonghandProperty::BorderLeftStyle,
        win(&winners, LonghandProperty::BorderLeftStyle),
        parent,
    );
    let border_top_color = resolve_border_color(
        LonghandProperty::BorderTopColor,
        win(&winners, LonghandProperty::BorderTopColor),
        parent,
        color,
    );
    let border_right_color = resolve_border_color(
        LonghandProperty::BorderRightColor,
        win(&winners, LonghandProperty::BorderRightColor),
        parent,
        color,
    );
    let border_bottom_color = resolve_border_color(
        LonghandProperty::BorderBottomColor,
        win(&winners, LonghandProperty::BorderBottomColor),
        parent,
        color,
    );
    let border_left_color = resolve_border_color(
        LonghandProperty::BorderLeftColor,
        win(&winners, LonghandProperty::BorderLeftColor),
        parent,
        color,
    );
    let finalize_border = |width: f32, style: BorderStyle, color: Color| ComputedBorder {
        width: if matches!(style, BorderStyle::None | BorderStyle::Hidden) {
            0.0
        } else {
            width
        },
        style,
        color,
    };
    let border_top = finalize_border(
        resolve_border_width(
            LonghandProperty::BorderTopWidth,
            win(&winners, LonghandProperty::BorderTopWidth),
            parent,
            own_font_size,
            root_font_size,
            media,
        ),
        border_top_style,
        border_top_color,
    );
    let border_right = finalize_border(
        resolve_border_width(
            LonghandProperty::BorderRightWidth,
            win(&winners, LonghandProperty::BorderRightWidth),
            parent,
            own_font_size,
            root_font_size,
            media,
        ),
        border_right_style,
        border_right_color,
    );
    let border_bottom = finalize_border(
        resolve_border_width(
            LonghandProperty::BorderBottomWidth,
            win(&winners, LonghandProperty::BorderBottomWidth),
            parent,
            own_font_size,
            root_font_size,
            media,
        ),
        border_bottom_style,
        border_bottom_color,
    );
    let border_left = finalize_border(
        resolve_border_width(
            LonghandProperty::BorderLeftWidth,
            win(&winners, LonghandProperty::BorderLeftWidth),
            parent,
            own_font_size,
            root_font_size,
            media,
        ),
        border_left_style,
        border_left_color,
    );

    let box_sizing = resolve_discrete(
        LonghandProperty::BoxSizing,
        win(&winners, LonghandProperty::BoxSizing),
        parent,
        BoxSizing::ContentBox,
        |style| style.box_sizing,
        |value| match value {
            SpecifiedValue::BoxSizing(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let position = resolve_discrete(
        LonghandProperty::Position,
        win(&winners, LonghandProperty::Position),
        parent,
        Position::Static,
        |style| style.position,
        |value| match value {
            SpecifiedValue::Position(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let top = resolve_inset(
        LonghandProperty::Top,
        win(&winners, LonghandProperty::Top),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let right = resolve_inset(
        LonghandProperty::Right,
        win(&winners, LonghandProperty::Right),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let bottom = resolve_inset(
        LonghandProperty::Bottom,
        win(&winners, LonghandProperty::Bottom),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let left = resolve_inset(
        LonghandProperty::Left,
        win(&winners, LonghandProperty::Left),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let overflow_x = resolve_discrete(
        LonghandProperty::OverflowX,
        win(&winners, LonghandProperty::OverflowX),
        parent,
        Overflow::Visible,
        |style| style.overflow_x,
        |value| match value {
            SpecifiedValue::Overflow(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let overflow_y = resolve_discrete(
        LonghandProperty::OverflowY,
        win(&winners, LonghandProperty::OverflowY),
        parent,
        Overflow::Visible,
        |style| style.overflow_y,
        |value| match value {
            SpecifiedValue::Overflow(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let flex_direction = resolve_discrete(
        LonghandProperty::FlexDirection,
        win(&winners, LonghandProperty::FlexDirection),
        parent,
        FlexDirection::Row,
        |style| style.flex_direction,
        |value| match value {
            SpecifiedValue::FlexDirection(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let flex_wrap = resolve_discrete(
        LonghandProperty::FlexWrap,
        win(&winners, LonghandProperty::FlexWrap),
        parent,
        FlexWrap::NoWrap,
        |style| style.flex_wrap,
        |value| match value {
            SpecifiedValue::FlexWrap(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let justify_content = resolve_discrete(
        LonghandProperty::JustifyContent,
        win(&winners, LonghandProperty::JustifyContent),
        parent,
        JustifyContent::FlexStart,
        |style| style.justify_content,
        |value| match value {
            SpecifiedValue::JustifyContent(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let align_items = resolve_discrete(
        LonghandProperty::AlignItems,
        win(&winners, LonghandProperty::AlignItems),
        parent,
        AlignItems::Stretch,
        |style| style.align_items,
        |value| match value {
            SpecifiedValue::AlignItems(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let align_self = resolve_discrete(
        LonghandProperty::AlignSelf,
        win(&winners, LonghandProperty::AlignSelf),
        parent,
        AlignSelf::Auto,
        |style| style.align_self,
        |value| match value {
            SpecifiedValue::AlignSelf(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let align_content = resolve_discrete(
        LonghandProperty::AlignContent,
        win(&winners, LonghandProperty::AlignContent),
        parent,
        AlignContent::Stretch,
        |style| style.align_content,
        |value| match value {
            SpecifiedValue::AlignContent(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let flex_grow = resolve_discrete(
        LonghandProperty::FlexGrow,
        win(&winners, LonghandProperty::FlexGrow),
        parent,
        0.0,
        |style| style.flex_grow,
        |value| match value {
            SpecifiedValue::FlexGrow(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let flex_shrink = resolve_discrete(
        LonghandProperty::FlexShrink,
        win(&winners, LonghandProperty::FlexShrink),
        parent,
        1.0,
        |style| style.flex_shrink,
        |value| match value {
            SpecifiedValue::FlexShrink(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let flex_basis = resolve_flex_basis(
        win(&winners, LonghandProperty::FlexBasis),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let order = resolve_discrete(
        LonghandProperty::Order,
        win(&winners, LonghandProperty::Order),
        parent,
        0,
        |style| style.order,
        |value| match value {
            SpecifiedValue::Order(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let row_gap = resolve_gap(
        LonghandProperty::RowGap,
        win(&winners, LonghandProperty::RowGap),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let column_gap = resolve_gap(
        LonghandProperty::ColumnGap,
        win(&winners, LonghandProperty::ColumnGap),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let z_index = resolve_discrete(
        LonghandProperty::ZIndex,
        win(&winners, LonghandProperty::ZIndex),
        parent,
        None,
        |style| style.z_index,
        |value| match value {
            SpecifiedValue::ZIndex(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let white_space = resolve_discrete(
        LonghandProperty::WhiteSpace,
        win(&winners, LonghandProperty::WhiteSpace),
        parent,
        WhiteSpace::Normal,
        |style| style.white_space,
        |value| match value {
            SpecifiedValue::WhiteSpace(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let line_height = resolve_line_height(
        win(&winners, LonghandProperty::LineHeight),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let float = resolve_discrete(
        LonghandProperty::Float,
        win(&winners, LonghandProperty::Float),
        parent,
        Float::None,
        |style| style.float,
        |value| match value {
            SpecifiedValue::Float(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let clear = resolve_discrete(
        LonghandProperty::Clear,
        win(&winners, LonghandProperty::Clear),
        parent,
        Clear::None,
        |style| style.clear,
        |value| match value {
            SpecifiedValue::Clear(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let vertical_align = resolve_vertical_align(
        win(&winners, LonghandProperty::VerticalAlign),
        parent,
        own_font_size,
        root_font_size,
        media,
    );

    let visibility = resolve_discrete(
        LonghandProperty::Visibility,
        win(&winners, LonghandProperty::Visibility),
        parent,
        Visibility::Visible,
        |style| style.visibility,
        |value| match value {
            SpecifiedValue::Visibility(parsed) => Some(*parsed),
            _ => None,
        },
    );

    let grid_template_columns = resolve_grid_template(
        LonghandProperty::GridTemplateColumns,
        win(&winners, LonghandProperty::GridTemplateColumns),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let grid_template_rows = resolve_grid_template(
        LonghandProperty::GridTemplateRows,
        win(&winners, LonghandProperty::GridTemplateRows),
        parent,
        own_font_size,
        root_font_size,
        media,
    );
    let grid_template_areas = resolve_grid_template_areas(
        LonghandProperty::GridTemplateAreas,
        win(&winners, LonghandProperty::GridTemplateAreas),
        parent,
    );
    let grid_auto_flow = resolve_discrete(
        LonghandProperty::GridAutoFlow,
        win(&winners, LonghandProperty::GridAutoFlow),
        parent,
        GridAutoFlow::Row,
        |style| style.grid_auto_flow,
        |value| match value {
            SpecifiedValue::GridAutoFlow(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let grid_column_start = resolve_grid_line(
        LonghandProperty::GridColumnStart,
        win(&winners, LonghandProperty::GridColumnStart),
        parent,
    );
    let grid_column_end = resolve_grid_line(
        LonghandProperty::GridColumnEnd,
        win(&winners, LonghandProperty::GridColumnEnd),
        parent,
    );
    let grid_row_start = resolve_grid_line(
        LonghandProperty::GridRowStart,
        win(&winners, LonghandProperty::GridRowStart),
        parent,
    );
    let grid_row_end = resolve_grid_line(
        LonghandProperty::GridRowEnd,
        win(&winners, LonghandProperty::GridRowEnd),
        parent,
    );
    let grid_area_name =
        resolve_grid_area_name(win(&winners, LonghandProperty::GridAreaName), parent);
    let justify_items = resolve_discrete(
        LonghandProperty::JustifyItems,
        win(&winners, LonghandProperty::JustifyItems),
        parent,
        JustifyItems::Stretch,
        |style| style.justify_items,
        |value| match value {
            SpecifiedValue::JustifyItems(parsed) => Some(*parsed),
            _ => None,
        },
    );
    let layout_excluded =
        display == Display::None || parent.is_some_and(|style| style.layout_excluded);

    Ok(ComputedStyle {
        color,
        background_color,
        background_image,
        background_size,
        background_repeat,
        background_position,
        background_layers,
        float,
        clear,
        vertical_align,
        object_fit,
        font_family,
        font_size: own_font_size,
        font_weight,
        font_style,
        text_align,
        display,
        visibility,
        width,
        height,
        max_width,
        min_width,
        max_height,
        min_height,
        margin: Sides::new(margin_top, margin_right, margin_bottom, margin_left),
        padding: Sides::new(padding_top, padding_right, padding_bottom, padding_left),
        border: Sides::new(border_top, border_right, border_bottom, border_left),
        box_sizing,
        position,
        inset: Sides::new(top, right, bottom, left),
        overflow_x,
        overflow_y,
        flex_direction,
        flex_wrap,
        justify_content,
        align_items,
        align_self,
        align_content,
        flex_grow,
        flex_shrink,
        flex_basis,
        order,
        row_gap,
        column_gap,
        z_index,
        white_space,
        line_height,
        grid_template_columns,
        grid_template_rows,
        grid_template_areas,
        grid_auto_flow,
        grid_column_start,
        grid_column_end,
        grid_row_start,
        grid_row_end,
        grid_area_name,
        justify_items,
        layout_excluded,
    })
}

enum KeywordResolution {
    Initial,
    Parent,
}

fn keyword_resolution(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
) -> Option<KeywordResolution> {
    match specified {
        Some(SpecifiedValue::Wide(keyword)) => Some(match keyword {
            CssWideKeyword::Initial => KeywordResolution::Initial,
            CssWideKeyword::Inherit => {
                if parent.is_some() {
                    KeywordResolution::Parent
                } else {
                    KeywordResolution::Initial
                }
            }
            CssWideKeyword::Unset => {
                if property.is_inherited() && parent.is_some() {
                    KeywordResolution::Parent
                } else {
                    KeywordResolution::Initial
                }
            }
        }),
        None => Some(if property.is_inherited() && parent.is_some() {
            KeywordResolution::Parent
        } else {
            KeywordResolution::Initial
        }),
        _ => None,
    }
}

fn resolve_color(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    initial: Color,
) -> SpecifiedColor {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => match property {
                LonghandProperty::Color => {
                    SpecifiedColor::Color(parent.map_or(initial, |style| style.color))
                }
                LonghandProperty::BackgroundColor => {
                    SpecifiedColor::Color(parent.map_or(initial, |style| style.background_color))
                }
                _ => SpecifiedColor::Color(initial),
            },
            KeywordResolution::Initial => match property {
                LonghandProperty::BackgroundColor | LonghandProperty::Color => {
                    SpecifiedColor::Color(initial)
                }
                _ => SpecifiedColor::Color(initial),
            },
        };
    }
    match specified {
        Some(SpecifiedValue::Color(color)) => *color,
        _ => SpecifiedColor::Color(initial),
    }
}

fn resolve_actual_color(specified: SpecifiedColor, current_color: Color) -> Color {
    match specified {
        SpecifiedColor::CurrentColor => current_color,
        SpecifiedColor::Color(color) => color,
    }
}

fn resolve_font_size(
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    parent_font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> f32 {
    if let Some(resolution) = keyword_resolution(LonghandProperty::FontSize, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent_font_size,
            KeywordResolution::Initial => INITIAL_FONT_SIZE,
        };
    }
    match specified {
        Some(SpecifiedValue::FontSize(size)) => match *size {
            SpecifiedFontSize::Length(length) => length.resolve_px_with_viewport(
                parent_font_size,
                root_font_size,
                media.width,
                media.height,
            ),
            SpecifiedFontSize::Percent(percent) => parent_font_size * percent / 100.0,
            SpecifiedFontSize::Absolute(keyword) => keyword.px(),
            SpecifiedFontSize::Smaller => parent_font_size / 1.2,
            SpecifiedFontSize::Larger => parent_font_size * 1.2,
        },
        _ => INITIAL_FONT_SIZE,
    }
}

fn resolve_font_family(
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
) -> Vec<FontFamily> {
    if let Some(resolution) = keyword_resolution(LonghandProperty::FontFamily, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent
                .map(|style| style.font_family.clone())
                .unwrap_or_else(|| vec![FontFamily::Generic(GenericFamily::Serif)]),
            KeywordResolution::Initial => vec![FontFamily::Generic(GenericFamily::Serif)],
        };
    }
    match specified {
        Some(SpecifiedValue::FontFamily(families)) => families.clone(),
        _ => vec![FontFamily::Generic(GenericFamily::Serif)],
    }
}

fn resolve_font_weight(specified: Option<&SpecifiedValue>, parent: Option<&ComputedStyle>) -> f32 {
    if let Some(resolution) = keyword_resolution(LonghandProperty::FontWeight, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(400.0, |style| style.font_weight),
            KeywordResolution::Initial => 400.0,
        };
    }
    let inherited_weight = parent.map_or(400.0, |style| style.font_weight);
    match specified {
        Some(SpecifiedValue::FontWeight(weight)) => match *weight {
            SpecifiedFontWeight::Number(value) => value,
            SpecifiedFontWeight::Bolder => {
                if inherited_weight < 350.0 {
                    400.0
                } else if inherited_weight < 550.0 {
                    700.0
                } else {
                    900.0
                }
            }
            SpecifiedFontWeight::Lighter => {
                if inherited_weight <= 500.0 {
                    100.0
                } else if inherited_weight <= 700.0 {
                    400.0
                } else {
                    700.0
                }
            }
        },
        _ => 400.0,
    }
}

fn resolve_font_style(
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
) -> FontStyle {
    if let Some(resolution) = keyword_resolution(LonghandProperty::FontStyle, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(FontStyle::Normal, |style| style.font_style),
            KeywordResolution::Initial => FontStyle::Normal,
        };
    }
    match specified {
        Some(SpecifiedValue::FontStyle(style)) => *style,
        _ => FontStyle::Normal,
    }
}

fn resolve_text_align(
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
) -> TextAlign {
    if let Some(resolution) = keyword_resolution(LonghandProperty::TextAlign, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(TextAlign::Start, |style| style.text_align),
            KeywordResolution::Initial => TextAlign::Start,
        };
    }
    match specified {
        Some(SpecifiedValue::TextAlign(align)) => *align,
        _ => TextAlign::Start,
    }
}

fn resolve_display(specified: Option<&SpecifiedValue>, parent: Option<&ComputedStyle>) -> Display {
    if let Some(resolution) = keyword_resolution(LonghandProperty::Display, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(Display::Inline, |style| style.display),
            KeywordResolution::Initial => Display::Inline,
        };
    }
    match specified {
        Some(SpecifiedValue::Display(display)) => *display,
        _ => Display::Inline,
    }
}

fn resolve_length_percentage_auto(
    value: SpecifiedLengthPercentageAuto,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> ComputedLengthPercentageAuto {
    match value {
        SpecifiedLengthPercentageAuto::Auto => ComputedLengthPercentageAuto::Auto,
        SpecifiedLengthPercentageAuto::Length(length) => ComputedLengthPercentageAuto::Length(
            ComputedLengthPercentage::Px(length.resolve_px_with_viewport(
                font_size,
                root_font_size,
                media.width,
                media.height,
            )),
        ),
        SpecifiedLengthPercentageAuto::Percent(percent) => {
            ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Percent(percent))
        }
    }
}

fn resolve_length_percentage(
    value: SpecifiedLengthPercentage,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> ComputedLengthPercentage {
    match value {
        SpecifiedLengthPercentage::Length(length) => ComputedLengthPercentage::Px(
            length.resolve_px_with_viewport(font_size, root_font_size, media.width, media.height),
        ),
        SpecifiedLengthPercentage::Percent(percent) => ComputedLengthPercentage::Percent(percent),
    }
}

fn resolve_width_height(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> ComputedLengthPercentageAuto {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => match property {
                LonghandProperty::Width => {
                    parent.map_or(ComputedLengthPercentageAuto::Auto, |s| s.width)
                }
                LonghandProperty::Height => {
                    parent.map_or(ComputedLengthPercentageAuto::Auto, |s| s.height)
                }
                _ => ComputedLengthPercentageAuto::Auto,
            },
            KeywordResolution::Initial => ComputedLengthPercentageAuto::Auto,
        };
    }
    let value = match (property, specified) {
        (LonghandProperty::Width, Some(SpecifiedValue::Width(value))) => *value,
        (LonghandProperty::Height, Some(SpecifiedValue::Height(value))) => *value,
        _ => return ComputedLengthPercentageAuto::Auto,
    };
    resolve_length_percentage_auto(value, font_size, root_font_size, media)
}

fn resolve_size_limit(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> Option<ComputedLengthPercentage> {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.and_then(|style| match property {
                LonghandProperty::MaxWidth => style.max_width,
                LonghandProperty::MinWidth => style.min_width,
                LonghandProperty::MaxHeight => style.max_height,
                LonghandProperty::MinHeight => style.min_height,
                _ => None,
            }),
            KeywordResolution::Initial => None,
        };
    }
    match specified {
        Some(SpecifiedValue::SizeLimit(Some(value))) => Some(resolve_length_percentage(
            *value,
            font_size,
            root_font_size,
            media,
        )),
        _ => None,
    }
}

fn resolve_margin_side(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> ComputedLengthPercentageAuto {
    let initial = ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(0.0));
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(initial, |style| match property {
                LonghandProperty::MarginTop => style.margin.top,
                LonghandProperty::MarginRight => style.margin.right,
                LonghandProperty::MarginBottom => style.margin.bottom,
                LonghandProperty::MarginLeft => style.margin.left,
                _ => initial,
            }),
            KeywordResolution::Initial => initial,
        };
    }
    match specified {
        Some(SpecifiedValue::Margin(value)) => {
            resolve_length_percentage_auto(*value, font_size, root_font_size, media)
        }
        _ => initial,
    }
}

fn resolve_padding_side(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> ComputedLengthPercentage {
    let initial = ComputedLengthPercentage::Px(0.0);
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(initial, |style| match property {
                LonghandProperty::PaddingTop => style.padding.top,
                LonghandProperty::PaddingRight => style.padding.right,
                LonghandProperty::PaddingBottom => style.padding.bottom,
                LonghandProperty::PaddingLeft => style.padding.left,
                _ => initial,
            }),
            KeywordResolution::Initial => initial,
        };
    }
    match specified {
        Some(SpecifiedValue::Padding(value)) => {
            resolve_length_percentage(*value, font_size, root_font_size, media)
        }
        _ => initial,
    }
}

fn resolve_border_style(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
) -> BorderStyle {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(BorderStyle::None, |style| match property {
                LonghandProperty::BorderTopStyle => style.border.top.style,
                LonghandProperty::BorderRightStyle => style.border.right.style,
                LonghandProperty::BorderBottomStyle => style.border.bottom.style,
                LonghandProperty::BorderLeftStyle => style.border.left.style,
                _ => BorderStyle::None,
            }),
            KeywordResolution::Initial => BorderStyle::None,
        };
    }
    match specified {
        Some(SpecifiedValue::BorderStyle(style)) => *style,
        _ => BorderStyle::None,
    }
}

fn resolve_border_color(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    current_color: Color,
) -> Color {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(current_color, |style| match property {
                LonghandProperty::BorderTopColor => style.border.top.color,
                LonghandProperty::BorderRightColor => style.border.right.color,
                LonghandProperty::BorderBottomColor => style.border.bottom.color,
                LonghandProperty::BorderLeftColor => style.border.left.color,
                _ => current_color,
            }),
            KeywordResolution::Initial => current_color,
        };
    }
    match specified {
        Some(SpecifiedValue::Color(color)) => match *color {
            SpecifiedColor::CurrentColor => current_color,
            SpecifiedColor::Color(color) => color,
        },
        _ => current_color,
    }
}

fn resolve_border_width(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> f32 {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(0.0, |style| match property {
                LonghandProperty::BorderTopWidth => style.border.top.width,
                LonghandProperty::BorderRightWidth => style.border.right.width,
                LonghandProperty::BorderBottomWidth => style.border.bottom.width,
                LonghandProperty::BorderLeftWidth => style.border.left.width,
                _ => 0.0,
            }),
            KeywordResolution::Initial => {
                // Initial border width is `medium` (3px); it is zeroed later
                // when the computed border style is none/hidden.
                SpecifiedBorderWidth::Medium.resolve_px_with_viewport(
                    font_size,
                    root_font_size,
                    media.width,
                    media.height,
                )
            }
        };
    }
    match specified {
        Some(SpecifiedValue::BorderWidth(width)) => {
            width.resolve_px_with_viewport(font_size, root_font_size, media.width, media.height)
        }
        _ => 0.0,
    }
}

fn resolve_gradient_stop(
    stop: &crate::values::SpecifiedGradientStop,
    current_color: Color,
) -> GradientStop {
    GradientStop {
        color: resolve_actual_color(stop.color, current_color),
        position: stop.position,
    }
}

fn resolve_background_image_value(
    image: &SpecifiedBackgroundImage,
    current_color: Color,
) -> ComputedBackgroundImage {
    match image {
        SpecifiedBackgroundImage::None => ComputedBackgroundImage::None,
        SpecifiedBackgroundImage::Url(url) => ComputedBackgroundImage::Url(url.clone()),
        SpecifiedBackgroundImage::LinearGradient(gradient) => {
            ComputedBackgroundImage::LinearGradient(LinearGradient {
                angle_deg: gradient.angle_deg,
                stops: gradient
                    .stops
                    .iter()
                    .map(|stop| resolve_gradient_stop(stop, current_color))
                    .collect(),
            })
        }
        SpecifiedBackgroundImage::RadialGradient(gradient) => {
            ComputedBackgroundImage::RadialGradient(RadialGradient {
                shape: gradient.shape,
                center_x: gradient.center_x,
                center_y: gradient.center_y,
                stops: gradient
                    .stops
                    .iter()
                    .map(|stop| resolve_gradient_stop(stop, current_color))
                    .collect(),
            })
        }
    }
}

fn resolve_background_size_value(
    size: SpecifiedBackgroundSize,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> BackgroundSize {
    match size {
        SpecifiedBackgroundSize::Auto => BackgroundSize::Auto,
        SpecifiedBackgroundSize::Cover => BackgroundSize::Cover,
        SpecifiedBackgroundSize::Contain => BackgroundSize::Contain,
        SpecifiedBackgroundSize::Explicit { width, height } => BackgroundSize::Explicit {
            width: width
                .map(|value| resolve_length_percentage(value, font_size, root_font_size, media)),
            height: height
                .map(|value| resolve_length_percentage(value, font_size, root_font_size, media)),
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_background_layers(
    winners: &[Option<CascadeWinner>; LonghandProperty::ALL.len()],
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
    current_color: Color,
) -> Vec<BackgroundLayer> {
    let image_winner = win(winners, LonghandProperty::BackgroundImage);
    let size_winner = win(winners, LonghandProperty::BackgroundSize);
    let repeat_winner = win(winners, LonghandProperty::BackgroundRepeat);
    let position_winner = win(winners, LonghandProperty::BackgroundPosition);
    let is_inherit = |value: Option<&SpecifiedValue>| {
        matches!(value, Some(SpecifiedValue::Wide(CssWideKeyword::Inherit)))
    };
    if is_inherit(image_winner)
        || is_inherit(size_winner)
        || is_inherit(repeat_winner)
        || is_inherit(position_winner)
    {
        return parent.map_or_else(Vec::new, |style| style.background_layers.clone());
    }
    let images: Vec<ComputedBackgroundImage> = match image_winner {
        Some(SpecifiedValue::BackgroundImage(list)) => list
            .iter()
            .map(|image| resolve_background_image_value(image, current_color))
            .collect(),
        _ => Vec::new(),
    };
    let sizes: Vec<BackgroundSize> = match size_winner {
        Some(SpecifiedValue::BackgroundSize(list)) => list
            .iter()
            .map(|size| resolve_background_size_value(*size, font_size, root_font_size, media))
            .collect(),
        _ => Vec::new(),
    };
    let repeats: Vec<BackgroundRepeat> = match repeat_winner {
        Some(SpecifiedValue::BackgroundRepeat(list)) => list.clone(),
        _ => Vec::new(),
    };
    let positions: Vec<BackgroundPosition> = match position_winner {
        Some(SpecifiedValue::BackgroundPosition(list)) => list
            .iter()
            .map(|position| BackgroundPosition {
                x: resolve_length_percentage(position.x, font_size, root_font_size, media),
                y: resolve_length_percentage(position.y, font_size, root_font_size, media),
            })
            .collect(),
        _ => Vec::new(),
    };
    let count = images
        .len()
        .max(sizes.len())
        .max(repeats.len())
        .max(positions.len());
    let mut layers = Vec::with_capacity(count);
    for index in 0..count {
        let image = images
            .get(index)
            .or_else(|| images.first())
            .cloned()
            .unwrap_or(ComputedBackgroundImage::None);
        let size = sizes
            .get(index)
            .or_else(|| sizes.first())
            .copied()
            .unwrap_or(BackgroundSize::Auto);
        let repeat = repeats
            .get(index)
            .or_else(|| repeats.first())
            .copied()
            .unwrap_or(BackgroundRepeat::Repeat);
        let position = positions
            .get(index)
            .or_else(|| positions.first())
            .copied()
            .unwrap_or_else(BackgroundPosition::initial);
        layers.push(BackgroundLayer {
            image,
            size,
            repeat,
            position,
        });
    }
    layers
}

fn resolve_vertical_align(
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> VerticalAlign {
    if let Some(resolution) = keyword_resolution(LonghandProperty::VerticalAlign, specified, parent)
    {
        return match resolution {
            KeywordResolution::Parent => {
                parent.map_or(VerticalAlign::Baseline, |style| style.vertical_align)
            }
            KeywordResolution::Initial => VerticalAlign::Baseline,
        };
    }
    match specified {
        Some(SpecifiedValue::VerticalAlign(SpecifiedVerticalAlign::Keyword(keyword))) => *keyword,
        Some(SpecifiedValue::VerticalAlign(SpecifiedVerticalAlign::Length(value))) => {
            VerticalAlign::Length(resolve_length_percentage(
                *value,
                font_size,
                root_font_size,
                media,
            ))
        }
        _ => VerticalAlign::Baseline,
    }
}

fn resolve_discrete<T: Copy>(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    initial: T,
    parent_value: impl Fn(&ComputedStyle) -> T,
    extract: impl Fn(&SpecifiedValue) -> Option<T>,
) -> T {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(initial, parent_value),
            KeywordResolution::Initial => initial,
        };
    }
    specified.and_then(extract).unwrap_or(initial)
}

fn resolve_inset(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> ComputedLengthPercentageAuto {
    let initial = ComputedLengthPercentageAuto::Auto;
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(initial, |style| match property {
                LonghandProperty::Top => style.inset.top,
                LonghandProperty::Right => style.inset.right,
                LonghandProperty::Bottom => style.inset.bottom,
                LonghandProperty::Left => style.inset.left,
                _ => initial,
            }),
            KeywordResolution::Initial => initial,
        };
    }
    match specified {
        Some(SpecifiedValue::Inset(value)) => {
            resolve_length_percentage_auto(*value, font_size, root_font_size, media)
        }
        _ => initial,
    }
}

fn resolve_flex_basis(
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> ComputedLengthPercentageAuto {
    let initial = ComputedLengthPercentageAuto::Auto;
    if let Some(resolution) = keyword_resolution(LonghandProperty::FlexBasis, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(initial, |style| style.flex_basis),
            KeywordResolution::Initial => initial,
        };
    }
    match specified {
        Some(SpecifiedValue::FlexBasis(value)) => {
            resolve_length_percentage_auto(*value, font_size, root_font_size, media)
        }
        _ => initial,
    }
}

fn resolve_gap(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> f32 {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or(0.0, |style| match property {
                LonghandProperty::RowGap => style.row_gap,
                LonghandProperty::ColumnGap => style.column_gap,
                _ => 0.0,
            }),
            KeywordResolution::Initial => 0.0,
        };
    }
    match specified {
        Some(SpecifiedValue::Gap(SpecifiedLengthPercentage::Length(length))) => {
            length.resolve_px_with_viewport(font_size, root_font_size, media.width, media.height)
        }
        _ => 0.0,
    }
}

fn resolve_grid_breadth(
    breadth: &SpecifiedGridBreadth,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> GridBreadth {
    match breadth {
        SpecifiedGridBreadth::Length(value) => GridBreadth::Length(resolve_length_percentage(
            *value,
            font_size,
            root_font_size,
            media,
        )),
        SpecifiedGridBreadth::Fr(value) => GridBreadth::Fr(*value),
        SpecifiedGridBreadth::Auto => GridBreadth::Auto,
        SpecifiedGridBreadth::MinContent => GridBreadth::MinContent,
        SpecifiedGridBreadth::MaxContent => GridBreadth::MaxContent,
        SpecifiedGridBreadth::FitContent(value) => GridBreadth::FitContent(
            resolve_length_percentage(*value, font_size, root_font_size, media),
        ),
        SpecifiedGridBreadth::MinMax(min, max) => GridBreadth::MinMax(
            Box::new(resolve_grid_breadth(min, font_size, root_font_size, media)),
            Box::new(resolve_grid_breadth(max, font_size, root_font_size, media)),
        ),
    }
}

fn resolve_grid_template(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> Vec<GridTrack> {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent.map_or_else(Vec::new, |style| match property {
                LonghandProperty::GridTemplateColumns => style.grid_template_columns.clone(),
                LonghandProperty::GridTemplateRows => style.grid_template_rows.clone(),
                _ => Vec::new(),
            }),
            KeywordResolution::Initial => Vec::new(),
        };
    }
    match specified {
        Some(SpecifiedValue::GridTemplate(tracks)) => {
            tracks
                .iter()
                .map(|track| match track {
                    SpecifiedGridTrack::Breadth(breadth) => GridTrack::Breadth(
                        resolve_grid_breadth(breadth, font_size, root_font_size, media),
                    ),
                    SpecifiedGridTrack::Repeat { kind, tracks } => GridTrack::Repeat {
                        kind: *kind,
                        tracks: tracks
                            .iter()
                            .map(|breadth| {
                                resolve_grid_breadth(breadth, font_size, root_font_size, media)
                            })
                            .collect(),
                    },
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

fn resolve_grid_template_areas(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
) -> Vec<Vec<Option<String>>> {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => parent
                .map(|style| style.grid_template_areas.clone())
                .unwrap_or_default(),
            KeywordResolution::Initial => Vec::new(),
        };
    }
    match specified {
        Some(SpecifiedValue::GridTemplateAreas(rows)) => rows.clone(),
        _ => Vec::new(),
    }
}

fn resolve_grid_line(
    property: LonghandProperty,
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
) -> GridLineValue {
    if let Some(resolution) = keyword_resolution(property, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => {
                parent.map_or(GridLineValue::Auto, |style| match property {
                    LonghandProperty::GridColumnStart => style.grid_column_start,
                    LonghandProperty::GridColumnEnd => style.grid_column_end,
                    LonghandProperty::GridRowStart => style.grid_row_start,
                    LonghandProperty::GridRowEnd => style.grid_row_end,
                    _ => GridLineValue::Auto,
                })
            }
            KeywordResolution::Initial => GridLineValue::Auto,
        };
    }
    match specified {
        Some(SpecifiedValue::GridLine(value)) => *value,
        _ => GridLineValue::Auto,
    }
}

fn resolve_grid_area_name(
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
) -> Option<String> {
    if let Some(resolution) = keyword_resolution(LonghandProperty::GridAreaName, specified, parent)
    {
        return match resolution {
            KeywordResolution::Parent => parent.and_then(|style| style.grid_area_name.clone()),
            KeywordResolution::Initial => None,
        };
    }
    match specified {
        Some(SpecifiedValue::GridAreaName(name)) => name.clone(),
        _ => None,
    }
}

fn resolve_line_height(
    specified: Option<&SpecifiedValue>,
    parent: Option<&ComputedStyle>,
    font_size: f32,
    root_font_size: f32,
    media: &MediaContext,
) -> LineHeight {
    if let Some(resolution) = keyword_resolution(LonghandProperty::LineHeight, specified, parent) {
        return match resolution {
            KeywordResolution::Parent => {
                parent.map_or(LineHeight::Normal, |style| style.line_height)
            }
            KeywordResolution::Initial => LineHeight::Normal,
        };
    }
    match specified {
        Some(SpecifiedValue::LineHeight(value)) => match *value {
            crate::values::SpecifiedLineHeight::Normal => LineHeight::Normal,
            crate::values::SpecifiedLineHeight::Number(number) => LineHeight::Number(number),
            crate::values::SpecifiedLineHeight::Length(length) => {
                LineHeight::Px(length.resolve_px_with_viewport(
                    font_size,
                    root_font_size,
                    media.width,
                    media.height,
                ))
            }
            crate::values::SpecifiedLineHeight::Percent(percent) => {
                LineHeight::Px(font_size * percent / 100.0)
            }
        },
        _ => LineHeight::Normal,
    }
}
