use vanta_css::{ComponentValue, TokenKind};

/// Initial font size used for root and media-query `em`/`rem` units.
pub const INITIAL_FONT_SIZE: f32 = 16.0;
/// CSS `medium` border width in CSS pixels.
pub const MEDIUM_BORDER_WIDTH: f32 = 3.0;

/// A color with 8-bit channels and normalized alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// Red channel.
    pub red: u8,
    /// Green channel.
    pub green: u8,
    /// Blue channel.
    pub blue: u8,
    /// Alpha in `0.0..=1.0`.
    pub alpha: f32,
}

impl Color {
    /// Creates a color.
    #[must_use]
    pub const fn rgba(red: u8, green: u8, blue: u8, alpha: f32) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }
}

/// A specified color that may still be `currentColor`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedColor {
    /// The element's computed `color` value.
    CurrentColor,
    /// Concrete RGBA color.
    Color(Color),
}

/// CSS-wide keywords supported by this phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CssWideKeyword {
    /// `inherit`.
    Inherit,
    /// `initial`.
    Initial,
    /// `unset`.
    Unset,
}

/// Box sizing model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoxSizing {
    /// Width and height apply to the content box.
    ContentBox,
    /// Width and height include padding and border.
    BorderBox,
}

/// CSS `position` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Position {
    /// Normal flow.
    Static,
    /// Normal flow, then offset visually.
    Relative,
    /// Out of flow, positioned against nearest positioned ancestor or viewport.
    Absolute,
    /// Out of flow, positioned against the viewport.
    Fixed,
    /// Parsed value; layout reports it as unsupported in this phase.
    Sticky,
}

/// Overflow behavior for one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Overflow {
    /// Content is not clipped and may overflow.
    Visible,
    /// Content is clipped to the padding box.
    Hidden,
    /// Content is clipped to the padding box.
    Clip,
    /// Content is clipped and scrollable.
    Scroll,
    /// Content is clipped and scrollable when it overflows.
    Auto,
}

/// CSS `visibility` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Visibility {
    /// Element is painted normally.
    Visible,
    /// Element is invisible but still participates in layout.
    Hidden,
    /// Table rows/columns are invisible and collapse their layout.
    Collapse,
}

/// Flex main axis direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlexDirection {
    /// Left-to-right row.
    Row,
    /// Right-to-left row.
    RowReverse,
    /// Top-to-bottom column.
    Column,
    /// Bottom-to-top column.
    ColumnReverse,
}

/// Flex line wrapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlexWrap {
    /// Single line.
    NoWrap,
    /// Multiple lines in the cross-start to cross-end direction.
    Wrap,
    /// Multiple lines in reverse cross direction.
    WrapReverse,
}

/// Main-axis distribution of flex items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JustifyContent {
    /// Pack at main-start.
    FlexStart,
    /// Pack at main-end.
    FlexEnd,
    /// Pack in the center.
    Center,
    /// Distribute space between items.
    SpaceBetween,
    /// Distribute space around items with half-size ends.
    SpaceAround,
    /// Distribute space evenly including ends.
    SpaceEvenly,
}

/// Cross-axis alignment for flex items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignItems {
    /// Stretch auto cross sizes to the line.
    Stretch,
    /// Align to cross-start.
    FlexStart,
    /// Align to cross-end.
    FlexEnd,
    /// Align to center.
    Center,
}

/// Per-item cross-axis alignment override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignSelf {
    /// Use the container's `align-items`.
    Auto,
    /// Stretch auto cross size.
    Stretch,
    /// Align to cross-start.
    FlexStart,
    /// Align to cross-end.
    FlexEnd,
    /// Align to center.
    Center,
}

/// Multi-line flex cross-axis distribution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignContent {
    /// Stretch lines to fill the cross size.
    Stretch,
    /// Pack at cross-start.
    FlexStart,
    /// Pack at cross-end.
    FlexEnd,
    /// Pack in the center.
    Center,
    /// Distribute space between lines.
    SpaceBetween,
    /// Distribute space around lines.
    SpaceAround,
    /// Distribute space evenly across lines.
    SpaceEvenly,
}

/// Grid auto-placement flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GridAutoFlow {
    /// Fill rows, then add rows.
    Row,
    /// Fill rows with dense packing.
    RowDense,
    /// Fill columns, then add columns.
    Column,
    /// Fill columns with dense packing.
    ColumnDense,
}

/// A grid line placement value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GridLineValue {
    /// `auto` or omitted.
    Auto,
    /// Line number (positive from start, negative from end).
    Line(i32),
    /// Span a number of tracks.
    Span(u32),
}

/// Repeat count for `grid-template-*` `repeat()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RepeatKind {
    /// Fixed positive repetition count.
    Fixed(usize),
    /// Repeat to fill available space.
    AutoFill,
    /// Repeat to fill available space and collapse empty tracks.
    AutoFit,
}

/// Specified grid track breadth.
#[derive(Debug, Clone, PartialEq)]
pub enum SpecifiedGridBreadth {
    /// Length or percentage.
    Length(SpecifiedLengthPercentage),
    /// Fractional unit.
    Fr(f32),
    /// `auto`.
    Auto,
    /// `min-content`.
    MinContent,
    /// `max-content`.
    MaxContent,
    /// `fit-content(<length-percentage>)`.
    FitContent(SpecifiedLengthPercentage),
    /// `minmax(min, max)`.
    MinMax(Box<SpecifiedGridBreadth>, Box<SpecifiedGridBreadth>),
}

/// Specified grid track list component.
#[derive(Debug, Clone, PartialEq)]
pub enum SpecifiedGridTrack {
    /// One track.
    Breadth(SpecifiedGridBreadth),
    /// `repeat(count, tracks)`.
    Repeat {
        /// Repeat kind.
        kind: RepeatKind,
        /// Repeated track breadths.
        tracks: Vec<SpecifiedGridBreadth>,
    },
}

/// Computed grid track breadth.
#[derive(Debug, Clone, PartialEq)]
pub enum GridBreadth {
    /// Computed length or percentage.
    Length(ComputedLengthPercentage),
    /// Fractional unit.
    Fr(f32),
    /// `auto`.
    Auto,
    /// `min-content`.
    MinContent,
    /// `max-content`.
    MaxContent,
    /// `fit-content(<length-percentage>)`.
    FitContent(ComputedLengthPercentage),
    /// `minmax(min, max)`.
    MinMax(Box<GridBreadth>, Box<GridBreadth>),
}

/// Computed grid track list component.
#[derive(Debug, Clone, PartialEq)]
pub enum GridTrack {
    /// One track.
    Breadth(GridBreadth),
    /// Repeated tracks (expanded with the available space during layout).
    Repeat {
        /// Repeat kind.
        kind: RepeatKind,
        /// Repeated track breadths.
        tracks: Vec<GridBreadth>,
    },
}

/// Grid item inline-axis alignment (`justify-items`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JustifyItems {
    /// Stretch auto width items to the cell.
    Stretch,
    /// Align to cell start.
    Start,
    /// Align to cell end.
    End,
    /// Center in the cell.
    Center,
}

/// Whitespace handling mode for inline formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WhiteSpace {
    /// Collapse whitespace and allow wrapping.
    Normal,
    /// Collapse whitespace and do not wrap.
    NoWrap,
    /// Preserve spaces and newlines; do not wrap.
    Pre,
    /// Preserve spaces and newlines; allow wrapping.
    PreWrap,
    /// Collapse spaces, preserve newlines, and allow wrapping.
    PreLine,
}

/// Specified `line-height` value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedLineHeight {
    /// `normal` (font metrics decide line height).
    Normal,
    /// Unitless multiplier of the element's font size.
    Number(f32),
    /// Length.
    Length(Length),
    /// Percentage of the element's font size.
    Percent(f32),
}

/// Computed `line-height` value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineHeight {
    /// `normal` (font metrics decide line height).
    Normal,
    /// Unitless multiplier.
    Number(f32),
    /// Resolved CSS pixels.
    Px(f32),
}

/// Supported length units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LengthUnit {
    /// `px`.
    Px,
    /// `em`.
    Em,
    /// `rem`.
    Rem,
    /// `pt`.
    Pt,
    /// `pc`.
    Pc,
    /// `in`.
    In,
    /// `cm`.
    Cm,
    /// `mm`.
    Mm,
    /// `q`.
    Q,
    /// `vh` (viewport height).
    Vh,
    /// `vw` (viewport width).
    Vw,
}

/// A specified length value before font-relative resolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    /// Numeric value.
    pub value: f32,
    /// Unit.
    pub unit: LengthUnit,
}

impl Length {
    /// Creates a length.
    #[must_use]
    pub const fn new(value: f32, unit: LengthUnit) -> Self {
        Self { value, unit }
    }

    /// Resolves to CSS pixels using the given font sizes.
    ///
    /// Viewport units resolve to zero here; callers that have a viewport
    /// must use [`Self::resolve_px_with_viewport`].
    #[must_use]
    pub fn resolve_px(self, font_size: f32, root_font_size: f32) -> f32 {
        self.resolve_px_with_viewport(font_size, root_font_size, 0.0, 0.0)
    }

    /// Resolves to CSS pixels using font sizes and viewport dimensions.
    #[must_use]
    pub fn resolve_px_with_viewport(
        self,
        font_size: f32,
        root_font_size: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> f32 {
        match self.unit {
            LengthUnit::Px => self.value,
            LengthUnit::Em => self.value * font_size,
            LengthUnit::Rem => self.value * root_font_size,
            LengthUnit::Pt => self.value * 96.0 / 72.0,
            LengthUnit::Pc => self.value * 16.0,
            LengthUnit::In => self.value * 96.0,
            LengthUnit::Cm => self.value * 96.0 / 2.54,
            LengthUnit::Mm => self.value * 96.0 / 25.4,
            LengthUnit::Q => self.value * 96.0 / 101.6,
            LengthUnit::Vh => self.value * viewport_height / 100.0,
            LengthUnit::Vw => self.value * viewport_width / 100.0,
        }
    }
}

/// Specified length-or-percentage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedLengthPercentage {
    /// Absolute or font-relative length.
    Length(Length),
    /// Percentage.
    Percent(f32),
}

/// Specified length, percentage, or `auto`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedLengthPercentageAuto {
    /// `auto`.
    Auto,
    /// Length.
    Length(Length),
    /// Percentage.
    Percent(f32),
}

/// Computed length-or-percentage (percentages stay unresolved for layout).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ComputedLengthPercentage {
    /// CSS pixels.
    Px(f32),
    /// Percentage of the containing block.
    Percent(f32),
}

/// Computed width/height or margin value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ComputedLengthPercentageAuto {
    /// `auto`.
    Auto,
    /// Computed length or percentage.
    Length(ComputedLengthPercentage),
}

impl ComputedLengthPercentageAuto {
    /// The initial value `auto`.
    pub const AUTO: Self = Self::Auto;
}

/// Generic four-side property value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sides<T> {
    /// Top side.
    pub top: T,
    /// Right side.
    pub right: T,
    /// Bottom side.
    pub bottom: T,
    /// Left side.
    pub left: T,
}

impl<T: Copy> Sides<T> {
    /// Creates four sides.
    #[must_use]
    pub const fn new(top: T, right: T, bottom: T, left: T) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// Creates four equal sides.
    #[must_use]
    pub const fn all(value: T) -> Self {
        Self::new(value, value, value, value)
    }

    /// Expands a 1-4 value CSS box shorthand.
    #[must_use]
    pub fn from_shorthand(values: &[T]) -> Option<Self> {
        match values {
            [all] => Some(Self::all(*all)),
            [vertical, horizontal] => {
                Some(Self::new(*vertical, *horizontal, *vertical, *horizontal))
            }
            [top, horizontal, bottom] => Some(Self::new(*top, *horizontal, *bottom, *horizontal)),
            [top, right, bottom, left] => Some(Self::new(*top, *right, *bottom, *left)),
            _ => None,
        }
    }

    /// Maps each side with the same function.
    #[must_use]
    pub fn map<U>(self, mut function: impl FnMut(T) -> U) -> Sides<U> {
        Sides {
            top: function(self.top),
            right: function(self.right),
            bottom: function(self.bottom),
            left: function(self.left),
        }
    }
}

/// Standard CSS generic font families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GenericFamily {
    /// `serif`.
    Serif,
    /// `sans-serif`.
    SansSerif,
    /// `monospace`.
    Monospace,
    /// `cursive`.
    Cursive,
    /// `fantasy`.
    Fantasy,
    /// `system-ui`.
    SystemUi,
    /// `ui-serif`.
    UiSerif,
    /// `ui-sans-serif`.
    UiSansSerif,
    /// `ui-monospace`.
    UiMonospace,
    /// `ui-rounded`.
    UiRounded,
    /// `emoji`.
    Emoji,
    /// `math`.
    Math,
    /// `fangsong`.
    Fangsong,
}

/// One font family entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontFamily {
    /// A concrete family name.
    Named(String),
    /// A generic family keyword.
    Generic(GenericFamily),
}

/// Computed font style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontStyle {
    /// `normal`.
    Normal,
    /// `italic`.
    Italic,
    /// `oblique`.
    Oblique,
}

/// Computed text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    /// `start`.
    Start,
    /// `end`.
    End,
    /// `left`.
    Left,
    /// `right`.
    Right,
    /// `center`.
    Center,
    /// `justify`.
    Justify,
}

/// Computed display type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Display {
    /// `none`.
    None,
    /// `inline`.
    Inline,
    /// `block`.
    Block,
    /// `inline-block`.
    InlineBlock,
    /// `flex`.
    Flex,
    /// `grid`.
    Grid,
    /// `table` (laid out as a block in this engine).
    Table,
    /// `table-cell` (laid out as an atomic inline in this engine).
    TableCell,
}

/// CSS `object-fit` behavior for replaced elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectFit {
    /// Stretch to fill the box.
    Fill,
    /// Fit the whole image inside the box.
    Contain,
    /// Cover the box and crop overflow.
    Cover,
    /// Draw at intrinsic size.
    None,
    /// Like `none`, but shrink when larger than the box.
    ScaleDown,
}

/// CSS `float` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Float {
    /// Not floated.
    None,
    /// Float to the left.
    Left,
    /// Float to the right.
    Right,
}

/// CSS `clear` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Clear {
    /// No clearance.
    None,
    /// Clear left floats.
    Left,
    /// Clear right floats.
    Right,
    /// Clear both sides.
    Both,
}

/// Computed `vertical-align` value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VerticalAlign {
    /// Align the baseline with the parent baseline.
    Baseline,
    /// Align the top with the line box top.
    Top,
    /// Align the middle with the parent baseline plus half x-height.
    Middle,
    /// Align the bottom with the line box bottom.
    Bottom,
    /// Align the top with the parent text top.
    TextTop,
    /// Align the bottom with the parent text bottom.
    TextBottom,
    /// Lower the baseline.
    Sub,
    /// Raise the baseline.
    Super,
    /// Shift by a length or percentage of line-height.
    Length(ComputedLengthPercentage),
}

/// Specified `vertical-align` value before length resolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedVerticalAlign {
    /// Keyword value.
    Keyword(VerticalAlign),
    /// Length or percentage shift.
    Length(SpecifiedLengthPercentage),
}

/// Computed CSS `background-size` value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BackgroundSize {
    /// Draw at the image's intrinsic size.
    Auto,
    /// Scale to cover the background positioning area.
    Cover,
    /// Scale to fit inside the background positioning area.
    Contain,
    /// Explicit width and/or height; `None` means `auto`.
    Explicit {
        /// Width component.
        width: Option<ComputedLengthPercentage>,
        /// Height component.
        height: Option<ComputedLengthPercentage>,
    },
}

/// Specified `background-size` value before length resolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedBackgroundSize {
    /// `auto`.
    Auto,
    /// `cover`.
    Cover,
    /// `contain`.
    Contain,
    /// Explicit width and/or height; `None` means `auto`.
    Explicit {
        /// Width component.
        width: Option<SpecifiedLengthPercentage>,
        /// Height component.
        height: Option<SpecifiedLengthPercentage>,
    },
}

/// One color stop in a specified gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpecifiedGradientStop {
    /// Stop color.
    pub color: SpecifiedColor,
    /// Optional stop position as a percentage in `0..=100`.
    pub position: Option<f32>,
}

/// One color stop in a computed gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    /// Stop color.
    pub color: Color,
    /// Optional stop position as a percentage in `0..=100`.
    pub position: Option<f32>,
}

/// Radial gradient shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RadialShape {
    /// Circle.
    Circle,
    /// Ellipse.
    Ellipse,
}

/// Specified linear gradient.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecifiedLinearGradient {
    /// CSS angle in degrees (0 = up, 90 = right, 180 = down).
    pub angle_deg: f32,
    /// Color stops.
    pub stops: Vec<SpecifiedGradientStop>,
}

/// Computed linear gradient.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearGradient {
    /// CSS angle in degrees (0 = up, 90 = right, 180 = down).
    pub angle_deg: f32,
    /// Color stops.
    pub stops: Vec<GradientStop>,
}

/// Specified radial gradient.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecifiedRadialGradient {
    /// Shape.
    pub shape: RadialShape,
    /// Center x percentage.
    pub center_x: f32,
    /// Center y percentage.
    pub center_y: f32,
    /// Color stops.
    pub stops: Vec<SpecifiedGradientStop>,
}

/// Computed radial gradient.
#[derive(Debug, Clone, PartialEq)]
pub struct RadialGradient {
    /// Shape.
    pub shape: RadialShape,
    /// Center x percentage.
    pub center_x: f32,
    /// Center y percentage.
    pub center_y: f32,
    /// Color stops.
    pub stops: Vec<GradientStop>,
}

/// One specified background image layer.
#[derive(Debug, Clone, PartialEq)]
pub enum SpecifiedBackgroundImage {
    /// No image.
    None,
    /// URL image.
    Url(String),
    /// Linear gradient.
    LinearGradient(SpecifiedLinearGradient),
    /// Radial gradient.
    RadialGradient(SpecifiedRadialGradient),
}

/// One computed background image layer.
#[derive(Debug, Clone, PartialEq)]
pub enum ComputedBackgroundImage {
    /// No image.
    None,
    /// URL image.
    Url(String),
    /// Linear gradient.
    LinearGradient(LinearGradient),
    /// Radial gradient.
    RadialGradient(RadialGradient),
}

/// One computed background layer.
#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundLayer {
    /// Image or gradient.
    pub image: ComputedBackgroundImage,
    /// Size.
    pub size: BackgroundSize,
    /// Repeat mode.
    pub repeat: BackgroundRepeat,
    /// Position.
    pub position: BackgroundPosition,
}

/// CSS `background-repeat` subset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackgroundRepeat {
    /// Repeat the image on both axes.
    Repeat,
    /// Repeat the image along the horizontal axis only.
    RepeatX,
    /// Repeat the image along the vertical axis only.
    RepeatY,
    /// Draw the image once.
    NoRepeat,
}

/// Computed CSS `background-position` pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackgroundPosition {
    /// Horizontal component.
    pub x: ComputedLengthPercentage,
    /// Vertical component.
    pub y: ComputedLengthPercentage,
}

impl BackgroundPosition {
    /// Initial value: top-left (`0% 0%`).
    #[must_use]
    pub const fn initial() -> Self {
        Self {
            x: ComputedLengthPercentage::Percent(0.0),
            y: ComputedLengthPercentage::Percent(0.0),
        }
    }
}

/// Specified CSS `background-position` pair before length resolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpecifiedBackgroundPosition {
    /// Horizontal component.
    pub x: SpecifiedLengthPercentage,
    /// Vertical component.
    pub y: SpecifiedLengthPercentage,
}

/// Computed border line style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BorderStyle {
    /// `none`.
    None,
    /// `hidden`.
    Hidden,
    /// `dotted`.
    Dotted,
    /// `dashed`.
    Dashed,
    /// `solid`.
    Solid,
    /// `double`.
    Double,
    /// `groove`.
    Groove,
    /// `ridge`.
    Ridge,
    /// `inset`.
    Inset,
    /// `outset`.
    Outset,
}

impl BorderStyle {
    fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "hidden" => Some(Self::Hidden),
            "dotted" => Some(Self::Dotted),
            "dashed" => Some(Self::Dashed),
            "solid" => Some(Self::Solid),
            "double" => Some(Self::Double),
            "groove" => Some(Self::Groove),
            "ridge" => Some(Self::Ridge),
            "inset" => Some(Self::Inset),
            "outset" => Some(Self::Outset),
            _ => None,
        }
    }
}

/// Absolute font-size keywords with this engine's documented scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AbsoluteFontSize {
    /// `xx-small` (9px).
    XxSmall,
    /// `x-small` (10px).
    XSmall,
    /// `small` (13px).
    Small,
    /// `medium` (16px).
    Medium,
    /// `large` (18px).
    Large,
    /// `x-large` (24px).
    XLarge,
    /// `xx-large` (32px).
    XxLarge,
    /// `xxx-large` (48px).
    XxxLarge,
}

impl AbsoluteFontSize {
    /// Resolves the keyword using this engine's fixed 16px medium scale.
    #[must_use]
    pub const fn px(self) -> f32 {
        match self {
            Self::XxSmall => 9.0,
            Self::XSmall => 10.0,
            Self::Small => 13.0,
            Self::Medium => 16.0,
            Self::Large => 18.0,
            Self::XLarge => 24.0,
            Self::XxLarge => 32.0,
            Self::XxxLarge => 48.0,
        }
    }
}

/// Specified font size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedFontSize {
    /// Length value.
    Length(Length),
    /// Percentage of parent font size.
    Percent(f32),
    /// Absolute keyword.
    Absolute(AbsoluteFontSize),
    /// `smaller` relative keyword.
    Smaller,
    /// `larger` relative keyword.
    Larger,
}

/// Specified font weight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedFontWeight {
    /// Numeric weight in `1..=1000`.
    Number(f32),
    /// Relative bolder.
    Bolder,
    /// Relative lighter.
    Lighter,
}

/// Specified border width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpecifiedBorderWidth {
    /// `thin` (1px).
    Thin,
    /// `medium` (3px).
    Medium,
    /// `thick` (5px).
    Thick,
    /// Non-negative length.
    Length(Length),
}

impl SpecifiedBorderWidth {
    /// Resolves keyword or length to CSS pixels.
    #[must_use]
    pub fn resolve_px(self, font_size: f32, root_font_size: f32) -> f32 {
        self.resolve_px_with_viewport(font_size, root_font_size, 0.0, 0.0)
    }

    /// Resolves keyword or length to CSS pixels with viewport dimensions.
    #[must_use]
    pub fn resolve_px_with_viewport(
        self,
        font_size: f32,
        root_font_size: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> f32 {
        match self {
            Self::Thin => 1.0,
            Self::Medium => MEDIUM_BORDER_WIDTH,
            Self::Thick => 5.0,
            Self::Length(length) => length.resolve_px_with_viewport(
                font_size,
                root_font_size,
                viewport_width,
                viewport_height,
            ),
        }
    }
}

/// All longhand properties supported in Phase 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LonghandProperty {
    /// `color`.
    Color,
    /// `background-color`.
    BackgroundColor,
    /// `background-image`.
    BackgroundImage,
    /// `background-size`.
    BackgroundSize,
    /// `background-repeat`.
    BackgroundRepeat,
    /// `background-position`.
    BackgroundPosition,
    /// `object-fit`.
    ObjectFit,
    /// `font-family`.
    FontFamily,
    /// `font-size`.
    FontSize,
    /// `font-weight`.
    FontWeight,
    /// `font-style`.
    FontStyle,
    /// `text-align`.
    TextAlign,
    /// `display`.
    Display,
    /// `visibility`.
    Visibility,
    /// `width`.
    Width,
    /// `height`.
    Height,
    /// `max-width`.
    MaxWidth,
    /// `min-width`.
    MinWidth,
    /// `max-height`.
    MaxHeight,
    /// `min-height`.
    MinHeight,
    /// `margin-top`.
    MarginTop,
    /// `margin-right`.
    MarginRight,
    /// `margin-bottom`.
    MarginBottom,
    /// `margin-left`.
    MarginLeft,
    /// `padding-top`.
    PaddingTop,
    /// `padding-right`.
    PaddingRight,
    /// `padding-bottom`.
    PaddingBottom,
    /// `padding-left`.
    PaddingLeft,
    /// `border-top-width`.
    BorderTopWidth,
    /// `border-right-width`.
    BorderRightWidth,
    /// `border-bottom-width`.
    BorderBottomWidth,
    /// `border-left-width`.
    BorderLeftWidth,
    /// `border-top-style`.
    BorderTopStyle,
    /// `border-right-style`.
    BorderRightStyle,
    /// `border-bottom-style`.
    BorderBottomStyle,
    /// `border-left-style`.
    BorderLeftStyle,
    /// `border-top-color`.
    BorderTopColor,
    /// `border-right-color`.
    BorderRightColor,
    /// `border-bottom-color`.
    BorderBottomColor,
    /// `border-left-color`.
    BorderLeftColor,
    /// `box-sizing`.
    BoxSizing,
    /// `position`.
    Position,
    /// `top`.
    Top,
    /// `right`.
    Right,
    /// `bottom`.
    Bottom,
    /// `left`.
    Left,
    /// `overflow-x`.
    OverflowX,
    /// `overflow-y`.
    OverflowY,
    /// `flex-direction`.
    FlexDirection,
    /// `flex-wrap`.
    FlexWrap,
    /// `justify-content`.
    JustifyContent,
    /// `align-items`.
    AlignItems,
    /// `align-self`.
    AlignSelf,
    /// `align-content`.
    AlignContent,
    /// `flex-grow`.
    FlexGrow,
    /// `flex-shrink`.
    FlexShrink,
    /// `flex-basis`.
    FlexBasis,
    /// `order`.
    Order,
    /// `row-gap`.
    RowGap,
    /// `column-gap`.
    ColumnGap,
    /// `z-index`.
    ZIndex,
    /// `white-space`.
    WhiteSpace,
    /// `line-height`.
    LineHeight,
    /// `float`.
    Float,
    /// `clear`.
    Clear,
    /// `vertical-align`.
    VerticalAlign,
    /// `grid-template-columns`.
    GridTemplateColumns,
    /// `grid-template-rows`.
    GridTemplateRows,
    /// `grid-template-areas`.
    GridTemplateAreas,
    /// `grid-auto-flow`.
    GridAutoFlow,
    /// `grid-column-start`.
    GridColumnStart,
    /// `grid-column-end`.
    GridColumnEnd,
    /// `grid-row-start`.
    GridRowStart,
    /// `grid-row-end`.
    GridRowEnd,
    /// `grid-area` named area.
    GridAreaName,
    /// `justify-items`.
    JustifyItems,
}

impl LonghandProperty {
    /// All longhands in canonical declaration order.
    pub const ALL: [Self; 76] = [
        Self::Color,
        Self::BackgroundColor,
        Self::BackgroundImage,
        Self::BackgroundSize,
        Self::BackgroundRepeat,
        Self::BackgroundPosition,
        Self::ObjectFit,
        Self::FontFamily,
        Self::FontSize,
        Self::FontWeight,
        Self::FontStyle,
        Self::TextAlign,
        Self::Display,
        Self::Visibility,
        Self::Width,
        Self::Height,
        Self::MaxWidth,
        Self::MinWidth,
        Self::MaxHeight,
        Self::MinHeight,
        Self::MarginTop,
        Self::MarginRight,
        Self::MarginBottom,
        Self::MarginLeft,
        Self::PaddingTop,
        Self::PaddingRight,
        Self::PaddingBottom,
        Self::PaddingLeft,
        Self::BorderTopWidth,
        Self::BorderRightWidth,
        Self::BorderBottomWidth,
        Self::BorderLeftWidth,
        Self::BorderTopStyle,
        Self::BorderRightStyle,
        Self::BorderBottomStyle,
        Self::BorderLeftStyle,
        Self::BorderTopColor,
        Self::BorderRightColor,
        Self::BorderBottomColor,
        Self::BorderLeftColor,
        Self::BoxSizing,
        Self::Position,
        Self::Top,
        Self::Right,
        Self::Bottom,
        Self::Left,
        Self::OverflowX,
        Self::OverflowY,
        Self::FlexDirection,
        Self::FlexWrap,
        Self::JustifyContent,
        Self::AlignItems,
        Self::AlignSelf,
        Self::AlignContent,
        Self::FlexGrow,
        Self::FlexShrink,
        Self::FlexBasis,
        Self::Order,
        Self::RowGap,
        Self::ColumnGap,
        Self::ZIndex,
        Self::WhiteSpace,
        Self::LineHeight,
        Self::Float,
        Self::Clear,
        Self::VerticalAlign,
        Self::GridTemplateColumns,
        Self::GridTemplateRows,
        Self::GridTemplateAreas,
        Self::GridAutoFlow,
        Self::GridColumnStart,
        Self::GridColumnEnd,
        Self::GridRowStart,
        Self::GridRowEnd,
        Self::GridAreaName,
        Self::JustifyItems,
    ];

    /// Returns the CSS property name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::BackgroundColor => "background-color",
            Self::BackgroundImage => "background-image",
            Self::BackgroundSize => "background-size",
            Self::BackgroundRepeat => "background-repeat",
            Self::BackgroundPosition => "background-position",
            Self::ObjectFit => "object-fit",
            Self::FontFamily => "font-family",
            Self::FontSize => "font-size",
            Self::FontWeight => "font-weight",
            Self::FontStyle => "font-style",
            Self::TextAlign => "text-align",
            Self::Display => "display",
            Self::Visibility => "visibility",
            Self::Width => "width",
            Self::Height => "height",
            Self::MaxWidth => "max-width",
            Self::MinWidth => "min-width",
            Self::MaxHeight => "max-height",
            Self::MinHeight => "min-height",
            Self::MarginTop => "margin-top",
            Self::MarginRight => "margin-right",
            Self::MarginBottom => "margin-bottom",
            Self::MarginLeft => "margin-left",
            Self::PaddingTop => "padding-top",
            Self::PaddingRight => "padding-right",
            Self::PaddingBottom => "padding-bottom",
            Self::PaddingLeft => "padding-left",
            Self::BorderTopWidth => "border-top-width",
            Self::BorderRightWidth => "border-right-width",
            Self::BorderBottomWidth => "border-bottom-width",
            Self::BorderLeftWidth => "border-left-width",
            Self::BorderTopStyle => "border-top-style",
            Self::BorderRightStyle => "border-right-style",
            Self::BorderBottomStyle => "border-bottom-style",
            Self::BorderLeftStyle => "border-left-style",
            Self::BorderTopColor => "border-top-color",
            Self::BorderRightColor => "border-right-color",
            Self::BorderBottomColor => "border-bottom-color",
            Self::BorderLeftColor => "border-left-color",
            Self::BoxSizing => "box-sizing",
            Self::Position => "position",
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::OverflowX => "overflow-x",
            Self::OverflowY => "overflow-y",
            Self::FlexDirection => "flex-direction",
            Self::FlexWrap => "flex-wrap",
            Self::JustifyContent => "justify-content",
            Self::AlignItems => "align-items",
            Self::AlignSelf => "align-self",
            Self::AlignContent => "align-content",
            Self::FlexGrow => "flex-grow",
            Self::FlexShrink => "flex-shrink",
            Self::FlexBasis => "flex-basis",
            Self::Order => "order",
            Self::RowGap => "row-gap",
            Self::ColumnGap => "column-gap",
            Self::ZIndex => "z-index",
            Self::WhiteSpace => "white-space",
            Self::LineHeight => "line-height",
            Self::Float => "float",
            Self::Clear => "clear",
            Self::VerticalAlign => "vertical-align",
            Self::GridTemplateColumns => "grid-template-columns",
            Self::GridTemplateRows => "grid-template-rows",
            Self::GridTemplateAreas => "grid-template-areas",
            Self::GridAutoFlow => "grid-auto-flow",
            Self::GridColumnStart => "grid-column-start",
            Self::GridColumnEnd => "grid-column-end",
            Self::GridRowStart => "grid-row-start",
            Self::GridRowEnd => "grid-row-end",
            Self::GridAreaName => "grid-area-name",
            Self::JustifyItems => "justify-items",
        }
    }

    /// Returns true for inherited properties.
    #[must_use]
    pub const fn is_inherited(self) -> bool {
        matches!(
            self,
            Self::Color
                | Self::FontFamily
                | Self::FontSize
                | Self::FontWeight
                | Self::FontStyle
                | Self::TextAlign
                | Self::Visibility
                | Self::WhiteSpace
                | Self::LineHeight
        )
    }

    /// Returns the canonical index in [`Self::ALL`].
    pub(crate) fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|property| *property == self)
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy)]
enum BorderOrBox {
    Margin,
    Padding,
    BorderWidth,
    BorderStyle,
    BorderColor,
}

/// A specified longhand value after CSS-wide keyword and shorthand handling.
#[derive(Debug, Clone, PartialEq)]
pub enum SpecifiedValue {
    /// CSS-wide keyword applicable to any property.
    Wide(CssWideKeyword),
    /// Color value for `color`, `background-color`, or border colors.
    Color(SpecifiedColor),
    /// `background-image` layers.
    BackgroundImage(Vec<SpecifiedBackgroundImage>),
    /// `background-size` layers.
    BackgroundSize(Vec<SpecifiedBackgroundSize>),
    /// `background-repeat` layers.
    BackgroundRepeat(Vec<BackgroundRepeat>),
    /// `background-position` layers.
    BackgroundPosition(Vec<SpecifiedBackgroundPosition>),
    /// `object-fit`.
    ObjectFit(ObjectFit),
    /// Font family list.
    FontFamily(Vec<FontFamily>),
    /// Font size.
    FontSize(SpecifiedFontSize),
    /// Font weight.
    FontWeight(SpecifiedFontWeight),
    /// Font style.
    FontStyle(FontStyle),
    /// Text alignment.
    TextAlign(TextAlign),
    /// Display type.
    Display(Display),
    /// Visibility.
    Visibility(Visibility),
    /// Width value.
    Width(SpecifiedLengthPercentageAuto),
    /// Height value.
    Height(SpecifiedLengthPercentageAuto),
    /// Min/max constraint (`None` means `none` or `auto`).
    SizeLimit(Option<SpecifiedLengthPercentage>),
    /// Margin side value.
    Margin(SpecifiedLengthPercentageAuto),
    /// Padding side value.
    Padding(SpecifiedLengthPercentage),
    /// Border width.
    BorderWidth(SpecifiedBorderWidth),
    /// Border style.
    BorderStyle(BorderStyle),
    /// `box-sizing`.
    BoxSizing(BoxSizing),
    /// `position`.
    Position(Position),
    /// Inset side (`top`/`right`/`bottom`/`left`).
    Inset(SpecifiedLengthPercentageAuto),
    /// Overflow axis value.
    Overflow(Overflow),
    /// Flex direction.
    FlexDirection(FlexDirection),
    /// Flex wrap.
    FlexWrap(FlexWrap),
    /// Justify content.
    JustifyContent(JustifyContent),
    /// Align items.
    AlignItems(AlignItems),
    /// Align self.
    AlignSelf(AlignSelf),
    /// Align content.
    AlignContent(AlignContent),
    /// Flex grow factor.
    FlexGrow(f32),
    /// Flex shrink factor.
    FlexShrink(f32),
    /// Flex basis.
    FlexBasis(SpecifiedLengthPercentageAuto),
    /// Order.
    Order(i32),
    /// Gap length.
    Gap(SpecifiedLengthPercentage),
    /// Z-index (`None` means `auto`).
    ZIndex(Option<i32>),
    /// White-space mode.
    WhiteSpace(WhiteSpace),
    /// Line height.
    LineHeight(SpecifiedLineHeight),
    /// Float side.
    Float(Float),
    /// Clear side.
    Clear(Clear),
    /// Vertical alignment.
    VerticalAlign(SpecifiedVerticalAlign),
    /// `grid-template-columns`/`grid-template-rows`.
    GridTemplate(Vec<SpecifiedGridTrack>),
    /// `grid-template-areas` rows.
    GridTemplateAreas(Vec<Vec<Option<String>>>),
    /// `grid-auto-flow`.
    GridAutoFlow(GridAutoFlow),
    /// Grid line placement (`grid-column-start`, etc.).
    GridLine(GridLineValue),
    /// Named `grid-area`.
    GridAreaName(Option<String>),
    /// `justify-items`.
    JustifyItems(JustifyItems),
}

/// Property parse failure category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclarationParseError {
    /// Unknown or unimplemented property.
    UnsupportedProperty,
    /// Known property with an invalid or unsupported value.
    InvalidValue,
}

fn trim_whitespace(mut values: &[ComponentValue]) -> &[ComponentValue] {
    while values.first().is_some_and(ComponentValue::is_whitespace) {
        values = &values[1..];
    }
    while values.last().is_some_and(ComponentValue::is_whitespace) {
        values = &values[..values.len() - 1];
    }
    values
}

fn single_ident(values: &[ComponentValue]) -> Option<&str> {
    match trim_whitespace(values) {
        [ComponentValue::Token(TokenKind::Ident(name))] => Some(name),
        _ => None,
    }
}

fn css_wide(values: &[ComponentValue]) -> Option<CssWideKeyword> {
    let name = single_ident(values)?;
    if name.eq_ignore_ascii_case("inherit") {
        Some(CssWideKeyword::Inherit)
    } else if name.eq_ignore_ascii_case("initial") {
        Some(CssWideKeyword::Initial)
    } else if name.eq_ignore_ascii_case("unset") {
        Some(CssWideKeyword::Unset)
    } else {
        None
    }
}

fn single_component(values: &[ComponentValue]) -> Option<&ComponentValue> {
    match trim_whitespace(values) {
        [value] => Some(value),
        _ => None,
    }
}

pub(crate) fn parse_length_component(value: &ComponentValue) -> Option<Length> {
    match value {
        ComponentValue::Token(TokenKind::Number { value, .. }) if *value == 0.0 => {
            Some(Length::new(0.0, LengthUnit::Px))
        }
        ComponentValue::Token(TokenKind::Dimension { value, unit, .. }) if value.is_finite() => {
            let unit = match unit.to_ascii_lowercase().as_str() {
                "px" => LengthUnit::Px,
                "em" => LengthUnit::Em,
                "rem" => LengthUnit::Rem,
                "pt" => LengthUnit::Pt,
                "pc" => LengthUnit::Pc,
                "in" => LengthUnit::In,
                "cm" => LengthUnit::Cm,
                "mm" => LengthUnit::Mm,
                "q" => LengthUnit::Q,
                "vh" => LengthUnit::Vh,
                "vw" => LengthUnit::Vw,
                _ => return None,
            };
            Some(Length::new(*value as f32, unit))
        }
        _ => None,
    }
}

fn parse_length_percentage_component(value: &ComponentValue) -> Option<SpecifiedLengthPercentage> {
    match value {
        ComponentValue::Token(TokenKind::Percentage { value, .. }) if value.is_finite() => {
            Some(SpecifiedLengthPercentage::Percent(*value as f32))
        }
        _ => parse_length_component(value).map(SpecifiedLengthPercentage::Length),
    }
}

pub(crate) fn parse_media_length(value: &ComponentValue) -> Option<f32> {
    let length = parse_length_component(value)?;
    if length.value < 0.0 || matches!(length.unit, LengthUnit::Vh | LengthUnit::Vw) {
        return None;
    }
    Some(length.resolve_px(INITIAL_FONT_SIZE, INITIAL_FONT_SIZE))
}

fn parse_width_height_value(values: &[ComponentValue]) -> Option<SpecifiedLengthPercentageAuto> {
    let value = single_component(values)?;
    if let ComponentValue::Token(TokenKind::Ident(name)) = value {
        if name.eq_ignore_ascii_case("auto") {
            return Some(SpecifiedLengthPercentageAuto::Auto);
        }
        return None;
    }
    match parse_length_percentage_component(value)? {
        SpecifiedLengthPercentage::Length(length) => {
            if length.value < 0.0 {
                None
            } else {
                Some(SpecifiedLengthPercentageAuto::Length(length))
            }
        }
        SpecifiedLengthPercentage::Percent(percent) => {
            if percent < 0.0 {
                None
            } else {
                Some(SpecifiedLengthPercentageAuto::Percent(percent))
            }
        }
    }
}

fn parse_margin_value(values: &[ComponentValue]) -> Option<SpecifiedLengthPercentageAuto> {
    let value = single_component(values)?;
    if let ComponentValue::Token(TokenKind::Ident(name)) = value {
        if name.eq_ignore_ascii_case("auto") {
            return Some(SpecifiedLengthPercentageAuto::Auto);
        }
        return None;
    }
    match parse_length_percentage_component(value)? {
        SpecifiedLengthPercentage::Length(length) => {
            Some(SpecifiedLengthPercentageAuto::Length(length))
        }
        SpecifiedLengthPercentage::Percent(percent) => {
            Some(SpecifiedLengthPercentageAuto::Percent(percent))
        }
    }
}

fn parse_padding_value(values: &[ComponentValue]) -> Option<SpecifiedLengthPercentage> {
    let value = single_component(values)?;
    match parse_length_percentage_component(value)? {
        SpecifiedLengthPercentage::Length(length) if length.value < 0.0 => None,
        SpecifiedLengthPercentage::Percent(percent) if percent < 0.0 => None,
        other => Some(other),
    }
}

fn parse_border_width_value(values: &[ComponentValue]) -> Option<SpecifiedBorderWidth> {
    let value = single_component(values)?;
    if let ComponentValue::Token(TokenKind::Ident(name)) = value {
        return match name.to_ascii_lowercase().as_str() {
            "thin" => Some(SpecifiedBorderWidth::Thin),
            "medium" => Some(SpecifiedBorderWidth::Medium),
            "thick" => Some(SpecifiedBorderWidth::Thick),
            _ => None,
        };
    }
    let length = parse_length_component(value)?;
    if length.value < 0.0 {
        None
    } else {
        Some(SpecifiedBorderWidth::Length(length))
    }
}

fn parse_border_style_value(values: &[ComponentValue]) -> Option<BorderStyle> {
    let name = single_ident(values)?;
    BorderStyle::parse(name)
}

fn parse_color_value(values: &[ComponentValue]) -> Option<SpecifiedColor> {
    let value = single_component(values)?;
    parse_color_component(value)
}

fn parse_color_component(value: &ComponentValue) -> Option<SpecifiedColor> {
    match value {
        ComponentValue::Token(TokenKind::Ident(name)) => {
            let lower = name.to_ascii_lowercase();
            if lower == "currentcolor" {
                return Some(SpecifiedColor::CurrentColor);
            }
            named_color(&lower).map(SpecifiedColor::Color)
        }
        ComponentValue::Token(TokenKind::Hash { value, .. }) => {
            parse_hex_color(value).map(SpecifiedColor::Color)
        }
        ComponentValue::Function { name, values } => {
            let lower = name.to_ascii_lowercase();
            match lower.as_str() {
                "rgb" | "rgba" => parse_rgb_function(values),
                "hsl" | "hsla" => parse_hsl_function(values),
                _ => None,
            }
            .map(SpecifiedColor::Color)
        }
        _ => None,
    }
}

fn named_color(name: &str) -> Option<Color> {
    let (r, g, b, a) = match name {
        "transparent" => (0, 0, 0, 0.0),
        "black" => (0, 0, 0, 1.0),
        "silver" => (192, 192, 192, 1.0),
        "gray" | "grey" => (128, 128, 128, 1.0),
        "white" => (255, 255, 255, 1.0),
        "maroon" => (128, 0, 0, 1.0),
        "red" => (255, 0, 0, 1.0),
        "purple" => (128, 0, 128, 1.0),
        "fuchsia" | "magenta" => (255, 0, 255, 1.0),
        "green" => (0, 128, 0, 1.0),
        "lime" => (0, 255, 0, 1.0),
        "olive" => (128, 128, 0, 1.0),
        "yellow" => (255, 255, 0, 1.0),
        "navy" => (0, 0, 128, 1.0),
        "blue" => (0, 0, 255, 1.0),
        "teal" => (0, 128, 128, 1.0),
        "aqua" | "cyan" => (0, 255, 255, 1.0),
        "orange" => (255, 165, 0, 1.0),
        "rebeccapurple" => (102, 51, 153, 1.0),
        _ => return None,
    };
    Some(Color::rgba(r, g, b, a))
}

pub(crate) fn parse_legacy_color(raw: &str) -> Option<Color> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(hex) = trimmed.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    named_color(&trimmed.to_ascii_lowercase())
}

fn parse_hex_color(raw: &str) -> Option<Color> {
    if !raw.is_ascii() || !raw.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |ch: u8| -> u8 {
        match ch {
            b'0'..=b'9' => ch - b'0',
            b'a'..=b'f' => ch - b'a' + 10,
            b'A'..=b'F' => ch - b'A' + 10,
            _ => 0,
        }
    };
    let bytes = raw.as_bytes();
    let (red, green, blue, alpha) = match bytes.len() {
        3 => (
            digit(bytes[0]) * 17,
            digit(bytes[1]) * 17,
            digit(bytes[2]) * 17,
            1.0,
        ),
        4 => (
            digit(bytes[0]) * 17,
            digit(bytes[1]) * 17,
            digit(bytes[2]) * 17,
            f32::from(digit(bytes[3]) * 17) / 255.0,
        ),
        6 => (
            digit(bytes[0]) * 16 + digit(bytes[1]),
            digit(bytes[2]) * 16 + digit(bytes[3]),
            digit(bytes[4]) * 16 + digit(bytes[5]),
            1.0,
        ),
        8 => (
            digit(bytes[0]) * 16 + digit(bytes[1]),
            digit(bytes[2]) * 16 + digit(bytes[3]),
            digit(bytes[4]) * 16 + digit(bytes[5]),
            f32::from(digit(bytes[6]) * 16 + digit(bytes[7])) / 255.0,
        ),
        _ => return None,
    };
    Some(Color::rgba(red, green, blue, alpha))
}

#[derive(Clone, Copy)]
enum ColorValueToken<'a> {
    Number(f64),
    Percentage(f64),
    Dimension(f64, &'a str),
}

enum ColorItem<'a> {
    Value(ColorValueToken<'a>),
    Comma,
    Slash,
    Whitespace,
}

fn flatten_color_items(values: &[ComponentValue]) -> Option<Vec<ColorItem<'_>>> {
    let mut items = Vec::new();
    for value in values {
        match value {
            ComponentValue::Token(TokenKind::Whitespace) => items.push(ColorItem::Whitespace),
            ComponentValue::Token(TokenKind::Comma) => items.push(ColorItem::Comma),
            ComponentValue::Token(TokenKind::Delim('/')) => items.push(ColorItem::Slash),
            ComponentValue::Token(TokenKind::Number { value, .. }) if value.is_finite() => {
                items.push(ColorItem::Value(ColorValueToken::Number(*value)));
            }
            ComponentValue::Token(TokenKind::Percentage { value, .. }) if value.is_finite() => {
                items.push(ColorItem::Value(ColorValueToken::Percentage(*value)));
            }
            ComponentValue::Token(TokenKind::Dimension { value, unit, .. })
                if value.is_finite() =>
            {
                items.push(ColorItem::Value(ColorValueToken::Dimension(*value, unit)));
            }
            _ => return None,
        }
    }
    Some(items)
}

fn parse_color_arguments<'a>(
    values: &'a [ComponentValue],
) -> Option<(
    Vec<ColorValueToken<'a>>,
    Option<ColorValueToken<'a>>,
    &'static str,
)> {
    let items = flatten_color_items(values)?;
    let has_comma = items.iter().any(|item| matches!(item, ColorItem::Comma));
    if has_comma {
        let mut segments: Vec<Vec<ColorValueToken<'a>>> = vec![Vec::new()];
        for item in items {
            match item {
                ColorItem::Comma => segments.push(Vec::new()),
                ColorItem::Whitespace => {}
                ColorItem::Slash => return None,
                ColorItem::Value(value) => segments.last_mut()?.push(value),
            }
        }
        if segments.len() != 3 && segments.len() != 4 {
            return None;
        }
        let mut values_out = Vec::with_capacity(segments.len());
        for segment in segments {
            if segment.len() != 1 {
                return None;
            }
            values_out.push(segment[0]);
        }
        let alpha = if values_out.len() == 4 {
            Some(values_out.pop()?)
        } else {
            None
        };
        Some((values_out, alpha, "comma"))
    } else {
        let mut channels = Vec::with_capacity(3);
        let mut alpha = None;
        let mut saw_slash = false;
        let mut whitespace = false;
        let mut last_was_value = false;
        for item in items {
            match item {
                ColorItem::Whitespace => {
                    whitespace = true;
                }
                ColorItem::Comma => return None,
                ColorItem::Slash => {
                    if saw_slash || channels.len() != 3 {
                        return None;
                    }
                    saw_slash = true;
                    whitespace = false;
                    last_was_value = false;
                }
                ColorItem::Value(value) => {
                    if saw_slash {
                        if alpha.is_some() || whitespace && last_was_value {
                            return None;
                        }
                        alpha = Some(value);
                    } else {
                        if channels.len() >= 3 {
                            return None;
                        }
                        if last_was_value && !whitespace {
                            return None;
                        }
                        channels.push(value);
                    }
                    whitespace = false;
                    last_was_value = true;
                }
            }
        }
        if saw_slash && alpha.is_none() {
            return None;
        }
        if channels.len() != 3 {
            return None;
        }
        Some((channels, alpha, "modern"))
    }
}

fn channel_to_u8(value: ColorValueToken<'_>) -> Option<u8> {
    let number = match value {
        ColorValueToken::Number(value) => value.clamp(0.0, 255.0),
        ColorValueToken::Percentage(value) => value.clamp(0.0, 100.0) * 255.0 / 100.0,
        ColorValueToken::Dimension(..) => return None,
    };
    Some(number.round() as u8)
}

fn alpha_to_f32(value: Option<ColorValueToken<'_>>) -> Option<f32> {
    let Some(value) = value else {
        return Some(1.0);
    };
    let alpha = match value {
        ColorValueToken::Number(value) => value.clamp(0.0, 1.0),
        ColorValueToken::Percentage(value) => value.clamp(0.0, 100.0) / 100.0,
        ColorValueToken::Dimension(..) => return None,
    };
    Some(alpha as f32)
}

fn parse_rgb_function(values: &[ComponentValue]) -> Option<Color> {
    let (channels, alpha, _) = parse_color_arguments(values)?;
    let red = channel_to_u8(channels[0])?;
    let green = channel_to_u8(channels[1])?;
    let blue = channel_to_u8(channels[2])?;
    let alpha = alpha_to_f32(alpha)?;
    Some(Color::rgba(red, green, blue, alpha))
}

fn hue_degrees(value: ColorValueToken<'_>) -> Option<f32> {
    let degrees = match value {
        ColorValueToken::Number(value) => value as f32,
        ColorValueToken::Dimension(value, unit) => {
            let factor = match unit.to_ascii_lowercase().as_str() {
                "deg" => 1.0,
                "grad" => 0.9,
                "rad" => 180.0 / std::f32::consts::PI,
                "turn" => 360.0,
                _ => return None,
            };
            value as f32 * factor
        }
        ColorValueToken::Percentage(_) => return None,
    };
    if !degrees.is_finite() {
        return None;
    }
    let normalized = degrees.rem_euclid(360.0);
    Some(normalized)
}

fn percentage_unit(value: ColorValueToken<'_>) -> Option<f32> {
    match value {
        ColorValueToken::Percentage(value) => Some((value as f32).clamp(0.0, 100.0)),
        _ => None,
    }
}

fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> (u8, u8, u8) {
    let s = saturation / 100.0;
    let l = lightness / 100.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h_prime = hue / 60.0;
    let x = c * (1.0 - ((h_prime % 2.0) - 1.0).abs());
    let (r1, g1, b1) = match h_prime {
        h if h < 1.0 => (c, x, 0.0),
        h if h < 2.0 => (x, c, 0.0),
        h if h < 3.0 => (0.0, c, x),
        h if h < 4.0 => (0.0, x, c),
        h if h < 5.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let convert = |value: f32| ((value + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    (convert(r1), convert(g1), convert(b1))
}

fn parse_hsl_function(values: &[ComponentValue]) -> Option<Color> {
    let (channels, alpha, _) = parse_color_arguments(values)?;
    let hue = hue_degrees(channels[0])?;
    let saturation = percentage_unit(channels[1])?;
    let lightness = percentage_unit(channels[2])?;
    let alpha = alpha_to_f32(alpha)?;
    let (red, green, blue) = hsl_to_rgb(hue, saturation, lightness);
    Some(Color::rgba(red, green, blue, alpha))
}

fn parse_font_family(values: &[ComponentValue]) -> Option<Vec<FontFamily>> {
    let values = trim_whitespace(values);
    if values.is_empty() {
        return None;
    }
    let mut segments: Vec<&[ComponentValue]> = Vec::new();
    let mut start = 0usize;
    for (index, value) in values.iter().enumerate() {
        if matches!(value, ComponentValue::Token(TokenKind::Comma)) {
            segments.push(&values[start..index]);
            start = index + 1;
        }
    }
    segments.push(&values[start..]);
    let mut families = Vec::with_capacity(segments.len());
    for segment in segments {
        let segment = trim_whitespace(segment);
        if segment.is_empty() {
            return None;
        }
        if let [ComponentValue::Token(TokenKind::String(name))] = segment {
            families.push(FontFamily::Named(name.clone()));
            continue;
        }
        let mut words = Vec::new();
        let mut expect_word = true;
        for value in segment {
            match value {
                ComponentValue::Token(TokenKind::Whitespace) => {
                    if !expect_word {
                        expect_word = true;
                    }
                }
                ComponentValue::Token(TokenKind::Ident(word)) if expect_word => {
                    words.push(word.clone());
                    expect_word = false;
                }
                _ => return None,
            }
        }
        if words.is_empty() {
            return None;
        }
        if words.len() == 1 {
            let lower = words[0].to_ascii_lowercase();
            if let Some(generic) = generic_family(&lower) {
                families.push(FontFamily::Generic(generic));
                continue;
            }
            if matches!(
                lower.as_str(),
                "inherit" | "initial" | "unset" | "revert" | "revert-layer"
            ) {
                return None;
            }
            families.push(FontFamily::Named(words.remove(0)));
        } else {
            for word in &words {
                let lower = word.to_ascii_lowercase();
                if generic_family(&lower).is_some()
                    || matches!(
                        lower.as_str(),
                        "inherit" | "initial" | "unset" | "revert" | "revert-layer"
                    )
                {
                    return None;
                }
            }
            families.push(FontFamily::Named(words.join(" ")));
        }
    }
    Some(families)
}

fn generic_family(name: &str) -> Option<GenericFamily> {
    Some(match name {
        "serif" => GenericFamily::Serif,
        "sans-serif" => GenericFamily::SansSerif,
        "monospace" => GenericFamily::Monospace,
        "cursive" => GenericFamily::Cursive,
        "fantasy" => GenericFamily::Fantasy,
        "system-ui" => GenericFamily::SystemUi,
        "ui-serif" => GenericFamily::UiSerif,
        "ui-sans-serif" => GenericFamily::UiSansSerif,
        "ui-monospace" => GenericFamily::UiMonospace,
        "ui-rounded" => GenericFamily::UiRounded,
        "emoji" => GenericFamily::Emoji,
        "math" => GenericFamily::Math,
        "fangsong" => GenericFamily::Fangsong,
        _ => return None,
    })
}

fn parse_font_size(values: &[ComponentValue]) -> Option<SpecifiedFontSize> {
    let value = single_component(values)?;
    if let ComponentValue::Token(TokenKind::Ident(name)) = value {
        return match name.to_ascii_lowercase().as_str() {
            "xx-small" => Some(SpecifiedFontSize::Absolute(AbsoluteFontSize::XxSmall)),
            "x-small" => Some(SpecifiedFontSize::Absolute(AbsoluteFontSize::XSmall)),
            "small" => Some(SpecifiedFontSize::Absolute(AbsoluteFontSize::Small)),
            "medium" => Some(SpecifiedFontSize::Absolute(AbsoluteFontSize::Medium)),
            "large" => Some(SpecifiedFontSize::Absolute(AbsoluteFontSize::Large)),
            "x-large" => Some(SpecifiedFontSize::Absolute(AbsoluteFontSize::XLarge)),
            "xx-large" => Some(SpecifiedFontSize::Absolute(AbsoluteFontSize::XxLarge)),
            "xxx-large" => Some(SpecifiedFontSize::Absolute(AbsoluteFontSize::XxxLarge)),
            "smaller" => Some(SpecifiedFontSize::Smaller),
            "larger" => Some(SpecifiedFontSize::Larger),
            _ => None,
        };
    }
    match value {
        ComponentValue::Token(TokenKind::Percentage { value, .. }) if value.is_finite() => {
            if *value < 0.0 {
                None
            } else {
                Some(SpecifiedFontSize::Percent(*value as f32))
            }
        }
        _ => {
            let length = parse_length_component(value)?;
            if length.value < 0.0 {
                None
            } else {
                Some(SpecifiedFontSize::Length(length))
            }
        }
    }
}

fn parse_font_weight(values: &[ComponentValue]) -> Option<SpecifiedFontWeight> {
    let value = single_component(values)?;
    match value {
        ComponentValue::Token(TokenKind::Ident(name)) => match name.to_ascii_lowercase().as_str() {
            "normal" => Some(SpecifiedFontWeight::Number(400.0)),
            "bold" => Some(SpecifiedFontWeight::Number(700.0)),
            "bolder" => Some(SpecifiedFontWeight::Bolder),
            "lighter" => Some(SpecifiedFontWeight::Lighter),
            _ => None,
        },
        ComponentValue::Token(TokenKind::Number { value, .. })
            if value.is_finite() && (1.0..=1000.0).contains(value) =>
        {
            Some(SpecifiedFontWeight::Number(*value as f32))
        }
        _ => None,
    }
}

fn parse_font_style(values: &[ComponentValue]) -> Option<FontStyle> {
    match single_ident(values)?.to_ascii_lowercase().as_str() {
        "normal" => Some(FontStyle::Normal),
        "italic" => Some(FontStyle::Italic),
        "oblique" => Some(FontStyle::Oblique),
        _ => None,
    }
}

fn parse_text_align(values: &[ComponentValue]) -> Option<TextAlign> {
    match single_ident(values)?.to_ascii_lowercase().as_str() {
        "start" => Some(TextAlign::Start),
        "end" => Some(TextAlign::End),
        "left" => Some(TextAlign::Left),
        "right" => Some(TextAlign::Right),
        "center" => Some(TextAlign::Center),
        "justify" => Some(TextAlign::Justify),
        _ => None,
    }
}

fn parse_visibility(values: &[ComponentValue]) -> Option<Visibility> {
    match single_ident(values)?.to_ascii_lowercase().as_str() {
        "visible" => Some(Visibility::Visible),
        "hidden" => Some(Visibility::Hidden),
        "collapse" => Some(Visibility::Collapse),
        _ => None,
    }
}

fn parse_display(values: &[ComponentValue]) -> Option<Display> {
    match single_ident(values)?.to_ascii_lowercase().as_str() {
        "none" => Some(Display::None),
        "inline" => Some(Display::Inline),
        "block" => Some(Display::Block),
        "inline-block" => Some(Display::InlineBlock),
        "flex" => Some(Display::Flex),
        "grid" => Some(Display::Grid),
        "table" => Some(Display::Table),
        "table-cell" => Some(Display::TableCell),
        _ => None,
    }
}

fn non_whitespace(values: &[ComponentValue]) -> Vec<&ComponentValue> {
    values
        .iter()
        .filter(|value| !value.is_whitespace())
        .collect()
}

fn parse_box_shorthand<T: Copy>(
    values: &[ComponentValue],
    parse_one: impl Fn(&[ComponentValue]) -> Option<T>,
) -> Option<[T; 4]> {
    let components = non_whitespace(trim_whitespace(values));
    if components.is_empty() || components.len() > 4 {
        return None;
    }
    let mut parsed = Vec::with_capacity(components.len());
    for component in components {
        parsed.push(parse_one(std::slice::from_ref(component))?);
    }
    let sides = Sides::<T>::from_shorthand(&parsed)?;
    Some([sides.top, sides.right, sides.bottom, sides.left])
}

fn border_shorthand_values(
    values: &[ComponentValue],
) -> Option<(SpecifiedValue, SpecifiedValue, SpecifiedValue)> {
    let components = non_whitespace(trim_whitespace(values));
    if components.is_empty() || components.len() > 3 {
        return None;
    }
    let mut width: Option<SpecifiedValue> = None;
    let mut style: Option<SpecifiedValue> = None;
    let mut color: Option<SpecifiedValue> = None;
    for component in components {
        let one = std::slice::from_ref(component);
        if style.is_none()
            && let Some(parsed) = parse_border_style_value(one)
        {
            style = Some(SpecifiedValue::BorderStyle(parsed));
            continue;
        }
        if width.is_none()
            && let Some(parsed) = parse_border_width_value(one)
        {
            width = Some(SpecifiedValue::BorderWidth(parsed));
            continue;
        }
        if color.is_none()
            && let Some(parsed) = parse_color_value(one)
        {
            color = Some(SpecifiedValue::Color(parsed));
            continue;
        }
        return None;
    }
    Some((
        width.unwrap_or(SpecifiedValue::Wide(CssWideKeyword::Initial)),
        style.unwrap_or(SpecifiedValue::Wide(CssWideKeyword::Initial)),
        color.unwrap_or(SpecifiedValue::Wide(CssWideKeyword::Initial)),
    ))
}

fn side_longhands(
    base: BorderOrBox,
    values: [SpecifiedValue; 4],
) -> Vec<(LonghandProperty, SpecifiedValue)> {
    let [top, right, bottom, left] = values;
    let properties = match base {
        BorderOrBox::Margin => [
            LonghandProperty::MarginTop,
            LonghandProperty::MarginRight,
            LonghandProperty::MarginBottom,
            LonghandProperty::MarginLeft,
        ],
        BorderOrBox::Padding => [
            LonghandProperty::PaddingTop,
            LonghandProperty::PaddingRight,
            LonghandProperty::PaddingBottom,
            LonghandProperty::PaddingLeft,
        ],
        BorderOrBox::BorderWidth => [
            LonghandProperty::BorderTopWidth,
            LonghandProperty::BorderRightWidth,
            LonghandProperty::BorderBottomWidth,
            LonghandProperty::BorderLeftWidth,
        ],
        BorderOrBox::BorderStyle => [
            LonghandProperty::BorderTopStyle,
            LonghandProperty::BorderRightStyle,
            LonghandProperty::BorderBottomStyle,
            LonghandProperty::BorderLeftStyle,
        ],
        BorderOrBox::BorderColor => [
            LonghandProperty::BorderTopColor,
            LonghandProperty::BorderRightColor,
            LonghandProperty::BorderBottomColor,
            LonghandProperty::BorderLeftColor,
        ],
    };
    properties
        .into_iter()
        .zip([top, right, bottom, left])
        .collect()
}

fn parse_ident_enum<T: Copy>(
    values: &[ComponentValue],
    map: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    map(&single_ident(values)?.to_ascii_lowercase())
}

fn parse_inset_value(values: &[ComponentValue]) -> Option<SpecifiedLengthPercentageAuto> {
    let value = single_component(values)?;
    if let ComponentValue::Token(TokenKind::Ident(name)) = value {
        if name.eq_ignore_ascii_case("auto") {
            return Some(SpecifiedLengthPercentageAuto::Auto);
        }
        return None;
    }
    match parse_length_percentage_component(value)? {
        SpecifiedLengthPercentage::Length(length) => {
            Some(SpecifiedLengthPercentageAuto::Length(length))
        }
        SpecifiedLengthPercentage::Percent(percent) => {
            Some(SpecifiedLengthPercentageAuto::Percent(percent))
        }
    }
}

fn parse_flex_basis_value(values: &[ComponentValue]) -> Option<SpecifiedLengthPercentageAuto> {
    let value = single_component(values)?;
    if let ComponentValue::Token(TokenKind::Ident(name)) = value {
        if name.eq_ignore_ascii_case("auto") {
            return Some(SpecifiedLengthPercentageAuto::Auto);
        }
        return None;
    }
    match parse_length_percentage_component(value)? {
        SpecifiedLengthPercentage::Length(length) if length.value >= 0.0 => {
            Some(SpecifiedLengthPercentageAuto::Length(length))
        }
        SpecifiedLengthPercentage::Percent(percent) if percent >= 0.0 => {
            Some(SpecifiedLengthPercentageAuto::Percent(percent))
        }
        _ => None,
    }
}

fn parse_non_negative_gap_length(value: &ComponentValue) -> Option<SpecifiedLengthPercentage> {
    match value {
        ComponentValue::Token(TokenKind::Percentage { .. }) => None,
        _ => {
            let length = parse_length_component(value)?;
            if length.value < 0.0 {
                None
            } else {
                Some(SpecifiedLengthPercentage::Length(length))
            }
        }
    }
}

fn parse_non_negative_number(values: &[ComponentValue]) -> Option<f32> {
    match single_component(values)? {
        ComponentValue::Token(TokenKind::Number { value, .. })
            if value.is_finite() && *value >= 0.0 =>
        {
            Some(*value as f32)
        }
        _ => None,
    }
}

fn parse_integer(values: &[ComponentValue]) -> Option<i32> {
    match single_component(values)? {
        ComponentValue::Token(TokenKind::Number {
            value,
            integer: true,
            ..
        }) if value.is_finite()
            && *value >= f64::from(i32::MIN)
            && *value <= f64::from(i32::MAX) =>
        {
            Some(*value as i32)
        }
        _ => None,
    }
}

fn parse_z_index(values: &[ComponentValue]) -> Option<Option<i32>> {
    if let Some(name) = single_ident(values)
        && name.eq_ignore_ascii_case("auto")
    {
        return Some(None);
    }
    parse_integer(values).map(Some)
}

fn parse_float(values: &[ComponentValue]) -> Option<Float> {
    match single_ident(values)?.to_ascii_lowercase().as_str() {
        "none" => Some(Float::None),
        "left" => Some(Float::Left),
        "right" => Some(Float::Right),
        _ => None,
    }
}

fn parse_clear(values: &[ComponentValue]) -> Option<Clear> {
    match single_ident(values)?.to_ascii_lowercase().as_str() {
        "none" => Some(Clear::None),
        "left" => Some(Clear::Left),
        "right" => Some(Clear::Right),
        "both" => Some(Clear::Both),
        _ => None,
    }
}

fn parse_vertical_align(values: &[ComponentValue]) -> Option<SpecifiedVerticalAlign> {
    let value = single_component(values)?;
    if let ComponentValue::Token(TokenKind::Ident(name)) = value {
        let keyword = match name.to_ascii_lowercase().as_str() {
            "baseline" => VerticalAlign::Baseline,
            "top" => VerticalAlign::Top,
            "middle" => VerticalAlign::Middle,
            "bottom" => VerticalAlign::Bottom,
            "text-top" => VerticalAlign::TextTop,
            "text-bottom" => VerticalAlign::TextBottom,
            "sub" => VerticalAlign::Sub,
            "super" => VerticalAlign::Super,
            _ => return None,
        };
        return Some(SpecifiedVerticalAlign::Keyword(keyword));
    }
    parse_length_percentage_component(value).map(SpecifiedVerticalAlign::Length)
}

fn parse_line_height(values: &[ComponentValue]) -> Option<SpecifiedLineHeight> {
    let value = single_component(values)?;
    match value {
        ComponentValue::Token(TokenKind::Ident(name)) if name.eq_ignore_ascii_case("normal") => {
            Some(SpecifiedLineHeight::Normal)
        }
        ComponentValue::Token(TokenKind::Number { value, .. })
            if value.is_finite() && *value >= 0.0 =>
        {
            Some(SpecifiedLineHeight::Number(*value as f32))
        }
        ComponentValue::Token(TokenKind::Percentage { value, .. })
            if value.is_finite() && *value >= 0.0 =>
        {
            Some(SpecifiedLineHeight::Percent(*value as f32))
        }
        _ => {
            let length = parse_length_component(value)?;
            if length.value < 0.0 {
                None
            } else {
                Some(SpecifiedLineHeight::Length(length))
            }
        }
    }
}

fn parse_enum_box_sizing(name: &str) -> Option<BoxSizing> {
    match name {
        "content-box" => Some(BoxSizing::ContentBox),
        "border-box" => Some(BoxSizing::BorderBox),
        _ => None,
    }
}
fn parse_enum_position(name: &str) -> Option<Position> {
    match name {
        "static" => Some(Position::Static),
        "relative" => Some(Position::Relative),
        "absolute" => Some(Position::Absolute),
        "fixed" => Some(Position::Fixed),
        "sticky" => Some(Position::Sticky),
        _ => None,
    }
}
fn parse_enum_overflow(name: &str) -> Option<Overflow> {
    match name {
        "visible" => Some(Overflow::Visible),
        "hidden" => Some(Overflow::Hidden),
        "clip" => Some(Overflow::Clip),
        "scroll" => Some(Overflow::Scroll),
        "auto" => Some(Overflow::Auto),
        _ => None,
    }
}
fn parse_enum_flex_direction(name: &str) -> Option<FlexDirection> {
    match name {
        "row" => Some(FlexDirection::Row),
        "row-reverse" => Some(FlexDirection::RowReverse),
        "column" => Some(FlexDirection::Column),
        "column-reverse" => Some(FlexDirection::ColumnReverse),
        _ => None,
    }
}
fn parse_enum_flex_wrap(name: &str) -> Option<FlexWrap> {
    match name {
        "nowrap" => Some(FlexWrap::NoWrap),
        "wrap" => Some(FlexWrap::Wrap),
        "wrap-reverse" => Some(FlexWrap::WrapReverse),
        _ => None,
    }
}
fn parse_enum_justify_content(name: &str) -> Option<JustifyContent> {
    match name {
        "flex-start" | "start" => Some(JustifyContent::FlexStart),
        "flex-end" | "end" => Some(JustifyContent::FlexEnd),
        "center" => Some(JustifyContent::Center),
        "space-between" => Some(JustifyContent::SpaceBetween),
        "space-around" => Some(JustifyContent::SpaceAround),
        "space-evenly" => Some(JustifyContent::SpaceEvenly),
        _ => None,
    }
}
fn parse_enum_align_items(name: &str) -> Option<AlignItems> {
    match name {
        "stretch" | "normal" => Some(AlignItems::Stretch),
        "flex-start" | "start" => Some(AlignItems::FlexStart),
        "flex-end" | "end" => Some(AlignItems::FlexEnd),
        "center" => Some(AlignItems::Center),
        _ => None,
    }
}
fn parse_enum_align_self(name: &str) -> Option<AlignSelf> {
    match name {
        "auto" => Some(AlignSelf::Auto),
        "stretch" | "normal" => Some(AlignSelf::Stretch),
        "flex-start" | "start" => Some(AlignSelf::FlexStart),
        "flex-end" | "end" => Some(AlignSelf::FlexEnd),
        "center" => Some(AlignSelf::Center),
        _ => None,
    }
}
fn parse_enum_align_content(name: &str) -> Option<AlignContent> {
    match name {
        "stretch" | "normal" => Some(AlignContent::Stretch),
        "flex-start" | "start" => Some(AlignContent::FlexStart),
        "flex-end" | "end" => Some(AlignContent::FlexEnd),
        "center" => Some(AlignContent::Center),
        "space-between" => Some(AlignContent::SpaceBetween),
        "space-around" => Some(AlignContent::SpaceAround),
        "space-evenly" => Some(AlignContent::SpaceEvenly),
        _ => None,
    }
}
fn parse_enum_white_space(name: &str) -> Option<WhiteSpace> {
    match name {
        "normal" => Some(WhiteSpace::Normal),
        "nowrap" => Some(WhiteSpace::NoWrap),
        "pre" => Some(WhiteSpace::Pre),
        "pre-wrap" => Some(WhiteSpace::PreWrap),
        "pre-line" => Some(WhiteSpace::PreLine),
        _ => None,
    }
}

fn parse_inset_shorthand(values: &[ComponentValue]) -> Option<[SpecifiedValue; 4]> {
    let parsed = parse_box_shorthand(values, parse_inset_value)?;
    Some(parsed.map(SpecifiedValue::Inset))
}

fn parse_flex_shorthand(
    values: &[ComponentValue],
) -> Option<(SpecifiedValue, SpecifiedValue, SpecifiedValue)> {
    let components = non_whitespace(trim_whitespace(values));
    if components.is_empty() || components.len() > 3 {
        return None;
    }
    let ident_is = |component: &ComponentValue, expected: &str| matches!(component, ComponentValue::Token(TokenKind::Ident(name)) if name.eq_ignore_ascii_case(expected));
    if components.len() == 1 && ident_is(components[0], "none") {
        return Some((
            SpecifiedValue::FlexGrow(0.0),
            SpecifiedValue::FlexShrink(0.0),
            SpecifiedValue::FlexBasis(SpecifiedLengthPercentageAuto::Auto),
        ));
    }
    if components.len() == 1 && ident_is(components[0], "auto") {
        return Some((
            SpecifiedValue::FlexGrow(1.0),
            SpecifiedValue::FlexShrink(1.0),
            SpecifiedValue::FlexBasis(SpecifiedLengthPercentageAuto::Auto),
        ));
    }
    let is_number = |component: &ComponentValue| matches!(component, ComponentValue::Token(TokenKind::Number { value, .. }) if value.is_finite() && *value >= 0.0);
    let as_number = |component: &ComponentValue| match component {
        ComponentValue::Token(TokenKind::Number { value, .. })
            if value.is_finite() && *value >= 0.0 =>
        {
            Some(*value as f32)
        }
        _ => None,
    };
    let as_basis =
        |component: &ComponentValue| parse_flex_basis_value(std::slice::from_ref(component));
    let zero_basis = SpecifiedLengthPercentageAuto::Percent(0.0);
    match components.len() {
        1 => {
            if is_number(components[0]) {
                Some((
                    SpecifiedValue::FlexGrow(as_number(components[0])?),
                    SpecifiedValue::FlexShrink(1.0),
                    SpecifiedValue::FlexBasis(zero_basis),
                ))
            } else {
                Some((
                    SpecifiedValue::FlexGrow(1.0),
                    SpecifiedValue::FlexShrink(1.0),
                    SpecifiedValue::FlexBasis(as_basis(components[0])?),
                ))
            }
        }
        2 => {
            if !is_number(components[0]) {
                return None;
            }
            let grow = as_number(components[0])?;
            if is_number(components[1]) {
                Some((
                    SpecifiedValue::FlexGrow(grow),
                    SpecifiedValue::FlexShrink(as_number(components[1])?),
                    SpecifiedValue::FlexBasis(zero_basis),
                ))
            } else {
                Some((
                    SpecifiedValue::FlexGrow(grow),
                    SpecifiedValue::FlexShrink(1.0),
                    SpecifiedValue::FlexBasis(as_basis(components[1])?),
                ))
            }
        }
        3 => Some((
            SpecifiedValue::FlexGrow(as_number(components[0])?),
            SpecifiedValue::FlexShrink(as_number(components[1])?),
            SpecifiedValue::FlexBasis(as_basis(components[2])?),
        )),
        _ => None,
    }
}

fn parse_flex_flow_shorthand(values: &[ComponentValue]) -> Option<(FlexDirection, FlexWrap)> {
    let components = non_whitespace(trim_whitespace(values));
    if components.is_empty() || components.len() > 2 {
        return None;
    }
    let mut direction = None;
    let mut wrap = None;
    for component in components {
        let ComponentValue::Token(TokenKind::Ident(name)) = component else {
            return None;
        };
        let lower = name.to_ascii_lowercase();
        if direction.is_none()
            && let Some(parsed) = parse_enum_flex_direction(&lower)
        {
            direction = Some(parsed);
            continue;
        }
        if wrap.is_none()
            && let Some(parsed) = parse_enum_flex_wrap(&lower)
        {
            wrap = Some(parsed);
            continue;
        }
        return None;
    }
    Some((
        direction.unwrap_or(FlexDirection::Row),
        wrap.unwrap_or(FlexWrap::NoWrap),
    ))
}

fn wide_for_properties(
    properties: &[LonghandProperty],
    keyword: CssWideKeyword,
) -> Vec<(LonghandProperty, SpecifiedValue)> {
    properties
        .iter()
        .map(|property| (*property, SpecifiedValue::Wide(keyword)))
        .collect()
}

fn parse_url_component(component: &ComponentValue) -> Option<String> {
    match component {
        ComponentValue::Token(TokenKind::Url(value)) => {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        ComponentValue::Function { name, values } if name.eq_ignore_ascii_case("url") => {
            let components = non_whitespace(trim_whitespace(values));
            if components.len() != 1 {
                return None;
            }
            match components[0] {
                ComponentValue::Token(TokenKind::String(value)) => {
                    let trimmed = value.trim();
                    (!trimmed.is_empty()).then(|| trimmed.to_string())
                }
                ComponentValue::Token(TokenKind::Url(value)) => {
                    let trimmed = value.trim();
                    (!trimmed.is_empty()).then(|| trimmed.to_string())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn split_top_level_commas(values: &[ComponentValue]) -> Vec<&[ComponentValue]> {
    let mut segments = Vec::new();
    let mut start = 0usize;
    for (index, value) in values.iter().enumerate() {
        if matches!(value, ComponentValue::Token(TokenKind::Comma)) {
            segments.push(&values[start..index]);
            start = index + 1;
        }
    }
    segments.push(&values[start..]);
    segments
}

fn parse_gradient_stop(segment: &[ComponentValue]) -> Option<SpecifiedGradientStop> {
    let components = non_whitespace(trim_whitespace(segment));
    if components.is_empty() || components.len() > 2 {
        return None;
    }
    let mut color = None;
    let mut position = None;
    for component in components {
        if let Some(parsed) = parse_color_component(component) {
            if color.is_some() {
                return None;
            }
            color = Some(parsed);
        } else if let ComponentValue::Token(TokenKind::Percentage { value, .. }) = component {
            if position.is_some() || !value.is_finite() {
                return None;
            }
            position = Some((*value as f32).clamp(0.0, 100.0));
        } else {
            return None;
        }
    }
    Some(SpecifiedGradientStop {
        color: color?,
        position,
    })
}

fn parse_angle_degrees(component: &ComponentValue) -> Option<f32> {
    match component {
        ComponentValue::Token(TokenKind::Dimension { value, unit, .. }) if value.is_finite() => {
            let factor = match unit.to_ascii_lowercase().as_str() {
                "deg" => 1.0,
                "grad" => 0.9,
                "rad" => 180.0 / std::f32::consts::PI,
                "turn" => 360.0,
                _ => return None,
            };
            Some((*value as f32) * factor)
        }
        ComponentValue::Token(TokenKind::Number { value, .. }) if *value == 0.0 => Some(0.0),
        _ => None,
    }
}

fn parse_linear_gradient(values: &[ComponentValue]) -> Option<SpecifiedLinearGradient> {
    let segments = split_top_level_commas(values);
    if segments.len() < 2 {
        return None;
    }
    let mut angle_deg = 180.0_f32;
    let mut start = 0usize;
    let first = non_whitespace(trim_whitespace(segments[0]));
    if first.len() == 1 && let Some(angle) = parse_angle_degrees(first[0]) {
        angle_deg = angle;
        start = 1;
    } else if first.first().is_some_and(|component| {
        matches!(component, ComponentValue::Token(TokenKind::Ident(name)) if name.eq_ignore_ascii_case("to"))
    }) {
        let mut horizontal = None;
        let mut vertical = None;
        for component in first.iter().skip(1) {
            let ComponentValue::Token(TokenKind::Ident(name)) = component else {
                return None;
            };
            match name.to_ascii_lowercase().as_str() {
                "left" if horizontal.is_none() => horizontal = Some(-1.0_f32),
                "right" if horizontal.is_none() => horizontal = Some(1.0_f32),
                "top" if vertical.is_none() => vertical = Some(-1.0_f32),
                "bottom" if vertical.is_none() => vertical = Some(1.0_f32),
                _ => return None,
            }
        }
        angle_deg = match (horizontal, vertical) {
            (Some(1.0), None) => 90.0,
            (Some(-1.0), None) => 270.0,
            (None, Some(-1.0)) => 0.0,
            (None, Some(1.0)) => 180.0,
            (Some(1.0), Some(1.0)) => 135.0,
            (Some(-1.0), Some(1.0)) => 225.0,
            (Some(-1.0), Some(-1.0)) => 315.0,
            (Some(1.0), Some(-1.0)) => 45.0,
            _ => return None,
        };
        start = 1;
    }
    let mut stops = Vec::new();
    for segment in &segments[start..] {
        stops.push(parse_gradient_stop(segment)?);
    }
    if stops.len() < 2 {
        return None;
    }
    Some(SpecifiedLinearGradient { angle_deg, stops })
}

fn parse_radial_gradient(values: &[ComponentValue]) -> Option<SpecifiedRadialGradient> {
    let segments = split_top_level_commas(values);
    if segments.len() < 2 {
        return None;
    }
    let mut shape = RadialShape::Ellipse;
    let mut center_x = 50.0_f32;
    let mut center_y = 50.0_f32;
    let mut start = 0usize;
    let first = non_whitespace(trim_whitespace(segments[0]));
    let has_shape_or_position = first.iter().any(|component| match component {
        ComponentValue::Token(TokenKind::Ident(name)) => matches!(
            name.to_ascii_lowercase().as_str(),
            "circle"
                | "ellipse"
                | "at"
                | "closest-side"
                | "farthest-side"
                | "closest-corner"
                | "farthest-corner"
        ),
        _ => false,
    });
    if has_shape_or_position {
        start = 1;
        let mut at = false;
        let mut position_values: Vec<ComponentValue> = Vec::new();
        for component in &first {
            if let ComponentValue::Token(TokenKind::Ident(name)) = component {
                match name.to_ascii_lowercase().as_str() {
                    "circle" => shape = RadialShape::Circle,
                    "ellipse" => shape = RadialShape::Ellipse,
                    "at" => at = true,
                    "closest-side" | "farthest-side" | "closest-corner" | "farthest-corner" => {}
                    _ if at => position_values.push((*component).clone()),
                    _ => return None,
                }
            } else if at {
                position_values.push((*component).clone());
            } else {
                return None;
            }
        }
        if !position_values.is_empty() {
            let position = parse_background_position_values(&position_values)?;
            center_x = match position.x {
                SpecifiedLengthPercentage::Percent(value) => value,
                SpecifiedLengthPercentage::Length(length) => length.resolve_px(16.0, 16.0),
            };
            center_y = match position.y {
                SpecifiedLengthPercentage::Percent(value) => value,
                SpecifiedLengthPercentage::Length(length) => length.resolve_px(16.0, 16.0),
            };
        }
    }
    let mut stops = Vec::new();
    for segment in &segments[start..] {
        stops.push(parse_gradient_stop(segment)?);
    }
    if stops.len() < 2 {
        return None;
    }
    Some(SpecifiedRadialGradient {
        shape,
        center_x,
        center_y,
        stops,
    })
}

fn parse_background_image_component(
    component: &ComponentValue,
) -> Option<SpecifiedBackgroundImage> {
    if let ComponentValue::Token(TokenKind::Ident(name)) = component
        && name.eq_ignore_ascii_case("none")
    {
        return Some(SpecifiedBackgroundImage::None);
    }
    if let Some(url) = parse_url_component(component) {
        return Some(SpecifiedBackgroundImage::Url(url));
    }
    if let ComponentValue::Function { name, values } = component {
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "linear-gradient" | "-webkit-linear-gradient"
        ) {
            return parse_linear_gradient(values).map(SpecifiedBackgroundImage::LinearGradient);
        }
        if matches!(
            lower.as_str(),
            "radial-gradient" | "-webkit-radial-gradient"
        ) {
            return parse_radial_gradient(values).map(SpecifiedBackgroundImage::RadialGradient);
        }
    }
    None
}

fn parse_background_image(values: &[ComponentValue]) -> Option<Vec<SpecifiedBackgroundImage>> {
    let segments = split_top_level_commas(trim_whitespace(values));
    let mut images = Vec::with_capacity(segments.len());
    for segment in segments {
        let components = non_whitespace(trim_whitespace(segment));
        if components.len() != 1 {
            return None;
        }
        images.push(parse_background_image_component(components[0])?);
    }
    (!images.is_empty()).then_some(images)
}

fn parse_enum_object_fit(name: &str) -> Option<ObjectFit> {
    match name {
        "fill" => Some(ObjectFit::Fill),
        "contain" => Some(ObjectFit::Contain),
        "cover" => Some(ObjectFit::Cover),
        "none" => Some(ObjectFit::None),
        "scale-down" => Some(ObjectFit::ScaleDown),
        _ => None,
    }
}

fn parse_background_size_segment(segment: &[ComponentValue]) -> Option<SpecifiedBackgroundSize> {
    let components = non_whitespace(trim_whitespace(segment));
    if components.is_empty() || components.len() > 2 {
        return None;
    }
    if components.len() == 1 {
        if let ComponentValue::Token(TokenKind::Ident(name)) = components[0] {
            return match name.to_ascii_lowercase().as_str() {
                "auto" => Some(SpecifiedBackgroundSize::Auto),
                "cover" => Some(SpecifiedBackgroundSize::Cover),
                "contain" => Some(SpecifiedBackgroundSize::Contain),
                _ => None,
            };
        }
        let width = parse_length_percentage_component(components[0])?;
        if matches!(width, SpecifiedLengthPercentage::Length(length) if length.value < 0.0)
            || matches!(width, SpecifiedLengthPercentage::Percent(percent) if percent < 0.0)
        {
            return None;
        }
        return Some(SpecifiedBackgroundSize::Explicit {
            width: Some(width),
            height: None,
        });
    }
    let parse_component =
        |component: &ComponentValue| -> Option<Option<SpecifiedLengthPercentage>> {
            if let ComponentValue::Token(TokenKind::Ident(name)) = component
                && name.eq_ignore_ascii_case("auto")
            {
                return Some(None);
            }
            let value = parse_length_percentage_component(component)?;
            if matches!(value, SpecifiedLengthPercentage::Length(length) if length.value < 0.0)
                || matches!(value, SpecifiedLengthPercentage::Percent(percent) if percent < 0.0)
            {
                return None;
            }
            Some(Some(value))
        };
    let width = parse_component(components[0])?;
    let height = parse_component(components[1])?;
    Some(SpecifiedBackgroundSize::Explicit { width, height })
}

fn parse_background_size(values: &[ComponentValue]) -> Option<Vec<SpecifiedBackgroundSize>> {
    let segments = split_top_level_commas(trim_whitespace(values));
    let mut sizes = Vec::with_capacity(segments.len());
    for segment in segments {
        sizes.push(parse_background_size_segment(segment)?);
    }
    (!sizes.is_empty()).then_some(sizes)
}

fn parse_background_repeat_segment(segment: &[ComponentValue]) -> Option<BackgroundRepeat> {
    let components = non_whitespace(trim_whitespace(segment));
    if components.is_empty() || components.len() > 2 {
        return None;
    }
    let mut values = Vec::with_capacity(components.len());
    for component in components {
        let ComponentValue::Token(TokenKind::Ident(name)) = component else {
            return None;
        };
        values.push(name.to_ascii_lowercase());
    }
    if values.len() == 1 {
        return parse_enum_background_repeat(&values[0]);
    }
    let horizontal = values[0].as_str();
    let vertical = values[1].as_str();
    match (horizontal, vertical) {
        ("repeat", "repeat") => Some(BackgroundRepeat::Repeat),
        ("repeat", "no-repeat") => Some(BackgroundRepeat::RepeatX),
        ("no-repeat", "repeat") => Some(BackgroundRepeat::RepeatY),
        ("no-repeat", "no-repeat") => Some(BackgroundRepeat::NoRepeat),
        _ => None,
    }
}

fn parse_background_repeat(values: &[ComponentValue]) -> Option<Vec<BackgroundRepeat>> {
    let segments = split_top_level_commas(trim_whitespace(values));
    let mut repeats = Vec::with_capacity(segments.len());
    for segment in segments {
        repeats.push(parse_background_repeat_segment(segment)?);
    }
    (!repeats.is_empty()).then_some(repeats)
}

fn parse_background_position_list(
    values: &[ComponentValue],
) -> Option<Vec<SpecifiedBackgroundPosition>> {
    let segments = split_top_level_commas(trim_whitespace(values));
    let mut positions = Vec::with_capacity(segments.len());
    for segment in segments {
        positions.push(parse_background_position_values(segment)?);
    }
    (!positions.is_empty()).then_some(positions)
}

fn parse_enum_background_repeat(name: &str) -> Option<BackgroundRepeat> {
    match name {
        "repeat" => Some(BackgroundRepeat::Repeat),
        "repeat-x" => Some(BackgroundRepeat::RepeatX),
        "repeat-y" => Some(BackgroundRepeat::RepeatY),
        "no-repeat" => Some(BackgroundRepeat::NoRepeat),
        _ => None,
    }
}

fn parse_background_position_values(
    values: &[ComponentValue],
) -> Option<SpecifiedBackgroundPosition> {
    let components = non_whitespace(trim_whitespace(values));
    if components.is_empty() || components.len() > 2 {
        return None;
    }
    let center = SpecifiedLengthPercentage::Percent(50.0);
    let mut x: Option<SpecifiedLengthPercentage> = None;
    let mut y: Option<SpecifiedLengthPercentage> = None;
    for component in components {
        let mut handled = false;
        if let ComponentValue::Token(TokenKind::Ident(name)) = component {
            let lower = name.to_ascii_lowercase();
            match lower.as_str() {
                "left" if x.is_none() => {
                    x = Some(SpecifiedLengthPercentage::Percent(0.0));
                    handled = true;
                }
                "right" if x.is_none() => {
                    x = Some(SpecifiedLengthPercentage::Percent(100.0));
                    handled = true;
                }
                "top" if y.is_none() => {
                    y = Some(SpecifiedLengthPercentage::Percent(0.0));
                    handled = true;
                }
                "bottom" if y.is_none() => {
                    y = Some(SpecifiedLengthPercentage::Percent(100.0));
                    handled = true;
                }
                "center" => {
                    if x.is_none() && y.is_some() {
                        x = Some(center);
                        handled = true;
                    } else if y.is_none() && x.is_some() {
                        y = Some(center);
                        handled = true;
                    } else if x.is_none() && y.is_none() {
                        x = Some(center);
                        handled = true;
                    }
                }
                _ => {}
            }
        }
        if !handled {
            let value = parse_length_percentage_component(component)?;
            if x.is_none() {
                x = Some(value);
            } else if y.is_none() {
                y = Some(value);
            } else {
                return None;
            }
        }
    }
    Some(SpecifiedBackgroundPosition {
        x: x.unwrap_or(center),
        y: y.unwrap_or(center),
    })
}

fn parse_size_limit_value(values: &[ComponentValue]) -> Option<Option<SpecifiedLengthPercentage>> {
    let value = single_component(values)?;
    if let ComponentValue::Token(TokenKind::Ident(name)) = value {
        if name.eq_ignore_ascii_case("none") || name.eq_ignore_ascii_case("auto") {
            return Some(None);
        }
        return None;
    }
    match parse_length_percentage_component(value)? {
        SpecifiedLengthPercentage::Length(length) if length.value < 0.0 => None,
        SpecifiedLengthPercentage::Percent(percent) if percent < 0.0 => None,
        other => Some(Some(other)),
    }
}

fn parse_background_shorthand(
    values: &[ComponentValue],
) -> Option<Vec<(LonghandProperty, SpecifiedValue)>> {
    let segments = split_top_level_commas(trim_whitespace(values));
    if segments.is_empty() {
        return None;
    }
    let mut color = None;
    let mut images = Vec::new();
    let mut repeats = Vec::new();
    let mut sizes = Vec::new();
    let mut positions = Vec::new();
    for segment in segments {
        let components = non_whitespace(trim_whitespace(segment));
        if components.is_empty() {
            return None;
        }
        let mut image = None;
        let mut repeat_components: Vec<ComponentValue> = Vec::new();
        let mut size_components: Vec<ComponentValue> = Vec::new();
        let mut position: Vec<ComponentValue> = Vec::new();
        let mut after_slash = false;
        for component in components {
            if matches!(component, ComponentValue::Token(TokenKind::Delim('/'))) {
                if after_slash {
                    return None;
                }
                after_slash = true;
                continue;
            }
            if after_slash {
                size_components.push(component.clone());
                continue;
            }
            if let Some(parsed) = parse_color_component(component) {
                if color.is_some() {
                    return None;
                }
                color = Some(parsed);
                continue;
            }
            if let Some(parsed) = parse_background_image_component(component) {
                if image.is_some() {
                    return None;
                }
                image = Some(parsed);
                continue;
            }
            if let ComponentValue::Token(TokenKind::Ident(name)) = component {
                let lower = name.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "repeat" | "repeat-x" | "repeat-y" | "no-repeat"
                ) {
                    repeat_components.push(component.clone());
                    continue;
                }
            }
            position.push(component.clone());
        }
        let repeat = if repeat_components.is_empty() {
            BackgroundRepeat::Repeat
        } else {
            parse_background_repeat_segment(&repeat_components)?
        };
        let size = if size_components.is_empty() {
            if after_slash {
                return None;
            }
            SpecifiedBackgroundSize::Auto
        } else {
            parse_background_size_segment(&size_components)?
        };
        let position = if position.is_empty() {
            SpecifiedBackgroundPosition {
                x: SpecifiedLengthPercentage::Percent(0.0),
                y: SpecifiedLengthPercentage::Percent(0.0),
            }
        } else {
            parse_background_position_values(&position)?
        };
        images.push(image.unwrap_or(SpecifiedBackgroundImage::None));
        repeats.push(repeat);
        sizes.push(size);
        positions.push(position);
    }
    let mut out = Vec::new();
    if let Some(color) = color {
        out.push((
            LonghandProperty::BackgroundColor,
            SpecifiedValue::Color(color),
        ));
    }
    out.push((
        LonghandProperty::BackgroundImage,
        SpecifiedValue::BackgroundImage(images),
    ));
    out.push((
        LonghandProperty::BackgroundRepeat,
        SpecifiedValue::BackgroundRepeat(repeats),
    ));
    out.push((
        LonghandProperty::BackgroundSize,
        SpecifiedValue::BackgroundSize(sizes),
    ));
    out.push((
        LonghandProperty::BackgroundPosition,
        SpecifiedValue::BackgroundPosition(positions),
    ));
    Some(out)
}

/// Parses one declaration property name and value into one or more longhand
/// values. Shorthands expand here; `!important` is handled by the caller.
fn split_top_level_slashes(values: &[ComponentValue]) -> Vec<&[ComponentValue]> {
    let mut segments = Vec::new();
    let mut start = 0usize;
    for (index, value) in values.iter().enumerate() {
        if matches!(value, ComponentValue::Token(TokenKind::Delim('/'))) {
            segments.push(&values[start..index]);
            start = index + 1;
        }
    }
    segments.push(&values[start..]);
    segments
}

fn parse_non_negative_length_percentage(
    value: SpecifiedLengthPercentage,
) -> Option<SpecifiedLengthPercentage> {
    if matches!(value, SpecifiedLengthPercentage::Length(length) if length.value < 0.0)
        || matches!(value, SpecifiedLengthPercentage::Percent(percent) if percent < 0.0)
    {
        None
    } else {
        Some(value)
    }
}

fn parse_grid_breadth(component: &ComponentValue) -> Option<SpecifiedGridBreadth> {
    match component {
        ComponentValue::Token(TokenKind::Ident(name)) => {
            let lower = name.to_ascii_lowercase();
            match lower.as_str() {
                "auto" => Some(SpecifiedGridBreadth::Auto),
                "min-content" => Some(SpecifiedGridBreadth::MinContent),
                "max-content" => Some(SpecifiedGridBreadth::MaxContent),
                _ => None,
            }
        }
        ComponentValue::Token(TokenKind::Dimension { value, unit, .. })
            if unit.eq_ignore_ascii_case("fr") =>
        {
            (*value).is_finite().then_some(())?;
            let value = *value as f32;
            (value >= 0.0).then_some(SpecifiedGridBreadth::Fr(value))
        }
        ComponentValue::Function { name, values } if name.eq_ignore_ascii_case("fit-content") => {
            let components = non_whitespace(trim_whitespace(values));
            if components.len() != 1 {
                return None;
            }
            let value = parse_length_percentage_component(components[0])?;
            Some(SpecifiedGridBreadth::FitContent(
                parse_non_negative_length_percentage(value)?,
            ))
        }
        ComponentValue::Function { name, values } if name.eq_ignore_ascii_case("minmax") => {
            let segments = split_top_level_commas(trim_whitespace(values));
            if segments.len() != 2 {
                return None;
            }
            let first = single_component(segments[0])?;
            let second = single_component(segments[1])?;
            let min = parse_grid_breadth(first)?;
            let max = parse_grid_breadth(second)?;
            Some(SpecifiedGridBreadth::MinMax(Box::new(min), Box::new(max)))
        }
        other => {
            let value = parse_length_percentage_component(other)?;
            Some(SpecifiedGridBreadth::Length(
                parse_non_negative_length_percentage(value)?,
            ))
        }
    }
}

fn parse_grid_track_list(values: &[ComponentValue]) -> Option<Vec<SpecifiedGridBreadth>> {
    let components = non_whitespace(trim_whitespace(values));
    if components.is_empty() {
        return None;
    }
    let mut tracks = Vec::new();
    for component in components {
        tracks.push(parse_grid_breadth(component)?);
    }
    Some(tracks)
}

fn parse_grid_template(values: &[ComponentValue]) -> Option<Vec<SpecifiedGridTrack>> {
    let components = non_whitespace(trim_whitespace(values));
    if components.len() == 1
        && matches!(components[0], ComponentValue::Token(TokenKind::Ident(name)) if name.eq_ignore_ascii_case("none"))
    {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for component in components {
        if let ComponentValue::Function { name, values } = component
            && name.eq_ignore_ascii_case("repeat")
        {
            let segments = split_top_level_commas(trim_whitespace(values));
            if segments.len() != 2 {
                return None;
            }
            let count_component = single_component(segments[0])?;
            let kind = match count_component {
                ComponentValue::Token(TokenKind::Ident(name)) => {
                    match name.to_ascii_lowercase().as_str() {
                        "auto-fill" => RepeatKind::AutoFill,
                        "auto-fit" => RepeatKind::AutoFit,
                        _ => return None,
                    }
                }
                ComponentValue::Token(TokenKind::Number {
                    value,
                    integer: true,
                    ..
                }) if value.is_finite() && *value >= 1.0 && *value <= 10_000.0 => {
                    RepeatKind::Fixed(*value as usize)
                }
                _ => return None,
            };
            let tracks = parse_grid_track_list(segments[1])?;
            out.push(SpecifiedGridTrack::Repeat { kind, tracks });
        } else {
            out.push(SpecifiedGridTrack::Breadth(parse_grid_breadth(component)?));
        }
    }
    Some(out)
}

fn parse_grid_template_areas(values: &[ComponentValue]) -> Option<Vec<Vec<Option<String>>>> {
    let components = non_whitespace(trim_whitespace(values));
    if components.is_empty() {
        return None;
    }
    if components.len() == 1
        && matches!(components[0], ComponentValue::Token(TokenKind::Ident(name)) if name.eq_ignore_ascii_case("none"))
    {
        return Some(Vec::new());
    }
    let mut rows = Vec::new();
    for component in components {
        let ComponentValue::Token(TokenKind::String(raw)) = component else {
            return None;
        };
        let mut row = Vec::new();
        for token in raw.split_whitespace() {
            if token.chars().all(|ch| ch == '.') {
                row.push(None);
            } else {
                row.push(Some(token.to_string()));
            }
        }
        if row.is_empty() {
            return None;
        }
        rows.push(row);
    }
    Some(rows)
}

fn parse_grid_auto_flow(values: &[ComponentValue]) -> Option<GridAutoFlow> {
    let components = non_whitespace(trim_whitespace(values));
    if components.is_empty() || components.len() > 2 {
        return None;
    }
    let mut column = false;
    let mut dense = false;
    for component in components {
        let ComponentValue::Token(TokenKind::Ident(name)) = component else {
            return None;
        };
        match name.to_ascii_lowercase().as_str() {
            "row" if !column => column = false,
            "column" if !column => column = true,
            "dense" if !dense => dense = true,
            _ => return None,
        }
    }
    Some(match (column, dense) {
        (false, false) => GridAutoFlow::Row,
        (false, true) => GridAutoFlow::RowDense,
        (true, false) => GridAutoFlow::Column,
        (true, true) => GridAutoFlow::ColumnDense,
    })
}

fn parse_grid_line_value(values: &[ComponentValue]) -> Option<GridLineValue> {
    let components = non_whitespace(trim_whitespace(values));
    match components.as_slice() {
        [ComponentValue::Token(TokenKind::Ident(name))] if name.eq_ignore_ascii_case("auto") => {
            Some(GridLineValue::Auto)
        }
        [
            ComponentValue::Token(TokenKind::Number {
                value,
                integer: true,
                ..
            }),
        ] if value.is_finite()
            && *value != 0.0
            && *value >= f64::from(i32::MIN)
            && *value <= f64::from(i32::MAX) =>
        {
            Some(GridLineValue::Line(*value as i32))
        }
        [
            ComponentValue::Token(TokenKind::Ident(name)),
            ComponentValue::Token(TokenKind::Number {
                value,
                integer: true,
                ..
            }),
        ] if name.eq_ignore_ascii_case("span")
            && value.is_finite()
            && *value >= 1.0
            && *value <= 10_000.0 =>
        {
            Some(GridLineValue::Span(*value as u32))
        }
        _ => None,
    }
}

fn parse_grid_line_placement(values: &[ComponentValue]) -> Option<(GridLineValue, GridLineValue)> {
    let segments = split_top_level_slashes(values);
    if segments.is_empty() || segments.len() > 2 {
        return None;
    }
    let start = parse_grid_line_value(trim_whitespace(segments[0]))?;
    let end = if segments.len() == 2 {
        parse_grid_line_value(trim_whitespace(segments[1]))?
    } else {
        GridLineValue::Auto
    };
    Some((start, end))
}

fn parse_enum_justify_items(name: &str) -> Option<JustifyItems> {
    match name {
        "stretch" | "normal" => Some(JustifyItems::Stretch),
        "flex-start" | "start" | "left" => Some(JustifyItems::Start),
        "flex-end" | "end" | "right" => Some(JustifyItems::End),
        "center" => Some(JustifyItems::Center),
        _ => None,
    }
}

pub fn parse_property_value(
    property_name: &str,
    raw_value: &[ComponentValue],
) -> Result<Vec<(LonghandProperty, SpecifiedValue)>, DeclarationParseError> {
    let lower = property_name.to_ascii_lowercase();
    let value = trim_whitespace(raw_value);
    let wide = css_wide(value);
    let single = |property: LonghandProperty,
                  parsed: Option<SpecifiedValue>|
     -> Result<Vec<(LonghandProperty, SpecifiedValue)>, DeclarationParseError> {
        if let Some(keyword) = wide {
            return Ok(vec![(property, SpecifiedValue::Wide(keyword))]);
        }
        parsed
            .map(|parsed| vec![(property, parsed)])
            .ok_or(DeclarationParseError::InvalidValue)
    };
    match lower.as_str() {
        "color" => single(
            LonghandProperty::Color,
            parse_color_value(value).map(SpecifiedValue::Color),
        ),
        "background" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[
                        LonghandProperty::BackgroundColor,
                        LonghandProperty::BackgroundImage,
                        LonghandProperty::BackgroundPosition,
                        LonghandProperty::BackgroundSize,
                        LonghandProperty::BackgroundRepeat,
                    ],
                    keyword,
                ));
            }
            parse_background_shorthand(value).ok_or(DeclarationParseError::InvalidValue)
        }
        "background-color" => single(
            LonghandProperty::BackgroundColor,
            parse_color_value(value).map(SpecifiedValue::Color),
        ),
        "background-image" => single(
            LonghandProperty::BackgroundImage,
            parse_background_image(value).map(SpecifiedValue::BackgroundImage),
        ),
        "background-size" => single(
            LonghandProperty::BackgroundSize,
            parse_background_size(value).map(SpecifiedValue::BackgroundSize),
        ),
        "background-repeat" => single(
            LonghandProperty::BackgroundRepeat,
            parse_background_repeat(value).map(SpecifiedValue::BackgroundRepeat),
        ),
        "background-position" => single(
            LonghandProperty::BackgroundPosition,
            parse_background_position_list(value).map(SpecifiedValue::BackgroundPosition),
        ),
        "object-fit" => single(
            LonghandProperty::ObjectFit,
            parse_ident_enum(value, parse_enum_object_fit).map(SpecifiedValue::ObjectFit),
        ),
        "font-family" => single(
            LonghandProperty::FontFamily,
            parse_font_family(value).map(SpecifiedValue::FontFamily),
        ),
        "font-size" => single(
            LonghandProperty::FontSize,
            parse_font_size(value).map(SpecifiedValue::FontSize),
        ),
        "font-weight" => single(
            LonghandProperty::FontWeight,
            parse_font_weight(value).map(SpecifiedValue::FontWeight),
        ),
        "font-style" => single(
            LonghandProperty::FontStyle,
            parse_font_style(value).map(SpecifiedValue::FontStyle),
        ),
        "text-align" => single(
            LonghandProperty::TextAlign,
            parse_text_align(value).map(SpecifiedValue::TextAlign),
        ),
        "display" => single(
            LonghandProperty::Display,
            parse_display(value).map(SpecifiedValue::Display),
        ),
        "visibility" => single(
            LonghandProperty::Visibility,
            parse_visibility(value).map(SpecifiedValue::Visibility),
        ),
        "width" => single(
            LonghandProperty::Width,
            parse_width_height_value(value).map(SpecifiedValue::Width),
        ),
        "height" => single(
            LonghandProperty::Height,
            parse_width_height_value(value).map(SpecifiedValue::Height),
        ),
        "max-width" => single(
            LonghandProperty::MaxWidth,
            parse_size_limit_value(value).map(SpecifiedValue::SizeLimit),
        ),
        "min-width" => single(
            LonghandProperty::MinWidth,
            parse_size_limit_value(value).map(SpecifiedValue::SizeLimit),
        ),
        "max-height" => single(
            LonghandProperty::MaxHeight,
            parse_size_limit_value(value).map(SpecifiedValue::SizeLimit),
        ),
        "min-height" => single(
            LonghandProperty::MinHeight,
            parse_size_limit_value(value).map(SpecifiedValue::SizeLimit),
        ),
        "margin" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[
                        LonghandProperty::MarginTop,
                        LonghandProperty::MarginRight,
                        LonghandProperty::MarginBottom,
                        LonghandProperty::MarginLeft,
                    ],
                    keyword,
                ));
            }
            let values = parse_box_shorthand(value, parse_margin_value)
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(side_longhands(
                BorderOrBox::Margin,
                values.map(SpecifiedValue::Margin),
            ))
        }
        "margin-top" => single(
            LonghandProperty::MarginTop,
            parse_margin_value(value).map(SpecifiedValue::Margin),
        ),
        "margin-right" => single(
            LonghandProperty::MarginRight,
            parse_margin_value(value).map(SpecifiedValue::Margin),
        ),
        "margin-bottom" => single(
            LonghandProperty::MarginBottom,
            parse_margin_value(value).map(SpecifiedValue::Margin),
        ),
        "margin-left" => single(
            LonghandProperty::MarginLeft,
            parse_margin_value(value).map(SpecifiedValue::Margin),
        ),
        "padding" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[
                        LonghandProperty::PaddingTop,
                        LonghandProperty::PaddingRight,
                        LonghandProperty::PaddingBottom,
                        LonghandProperty::PaddingLeft,
                    ],
                    keyword,
                ));
            }
            let values = parse_box_shorthand(value, parse_padding_value)
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(side_longhands(
                BorderOrBox::Padding,
                values.map(SpecifiedValue::Padding),
            ))
        }
        "padding-top" => single(
            LonghandProperty::PaddingTop,
            parse_padding_value(value).map(SpecifiedValue::Padding),
        ),
        "padding-right" => single(
            LonghandProperty::PaddingRight,
            parse_padding_value(value).map(SpecifiedValue::Padding),
        ),
        "padding-bottom" => single(
            LonghandProperty::PaddingBottom,
            parse_padding_value(value).map(SpecifiedValue::Padding),
        ),
        "padding-left" => single(
            LonghandProperty::PaddingLeft,
            parse_padding_value(value).map(SpecifiedValue::Padding),
        ),
        "border" => {
            if let Some(keyword) = wide {
                let properties = [
                    LonghandProperty::BorderTopWidth,
                    LonghandProperty::BorderRightWidth,
                    LonghandProperty::BorderBottomWidth,
                    LonghandProperty::BorderLeftWidth,
                    LonghandProperty::BorderTopStyle,
                    LonghandProperty::BorderRightStyle,
                    LonghandProperty::BorderBottomStyle,
                    LonghandProperty::BorderLeftStyle,
                    LonghandProperty::BorderTopColor,
                    LonghandProperty::BorderRightColor,
                    LonghandProperty::BorderBottomColor,
                    LonghandProperty::BorderLeftColor,
                ];
                return Ok(wide_for_properties(&properties, keyword));
            }
            let (width, style, color) =
                border_shorthand_values(value).ok_or(DeclarationParseError::InvalidValue)?;
            let mut out = side_longhands(
                BorderOrBox::BorderWidth,
                [width.clone(), width.clone(), width.clone(), width],
            );
            out.extend(side_longhands(
                BorderOrBox::BorderStyle,
                [style.clone(), style.clone(), style.clone(), style],
            ));
            out.extend(side_longhands(
                BorderOrBox::BorderColor,
                [color.clone(), color.clone(), color.clone(), color],
            ));
            Ok(out)
        }
        "border-width" => {
            let properties = [
                LonghandProperty::BorderTopWidth,
                LonghandProperty::BorderRightWidth,
                LonghandProperty::BorderBottomWidth,
                LonghandProperty::BorderLeftWidth,
            ];
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(&properties, keyword));
            }
            let values = parse_box_shorthand(value, parse_border_width_value)
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(side_longhands(
                BorderOrBox::BorderWidth,
                [values[0], values[1], values[2], values[3]].map(SpecifiedValue::BorderWidth),
            ))
        }
        "border-style" => {
            let properties = [
                LonghandProperty::BorderTopStyle,
                LonghandProperty::BorderRightStyle,
                LonghandProperty::BorderBottomStyle,
                LonghandProperty::BorderLeftStyle,
            ];
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(&properties, keyword));
            }
            let values = parse_box_shorthand(value, parse_border_style_value)
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(side_longhands(
                BorderOrBox::BorderStyle,
                values.map(SpecifiedValue::BorderStyle),
            ))
        }
        "border-color" => {
            let properties = [
                LonghandProperty::BorderTopColor,
                LonghandProperty::BorderRightColor,
                LonghandProperty::BorderBottomColor,
                LonghandProperty::BorderLeftColor,
            ];
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(&properties, keyword));
            }
            let values = parse_box_shorthand(value, parse_color_value)
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(side_longhands(
                BorderOrBox::BorderColor,
                values.map(SpecifiedValue::Color),
            ))
        }
        "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let (properties, side) = match lower.as_str() {
                "border-top" => (
                    [
                        LonghandProperty::BorderTopWidth,
                        LonghandProperty::BorderTopStyle,
                        LonghandProperty::BorderTopColor,
                    ],
                    0usize,
                ),
                "border-right" => (
                    [
                        LonghandProperty::BorderRightWidth,
                        LonghandProperty::BorderRightStyle,
                        LonghandProperty::BorderRightColor,
                    ],
                    1,
                ),
                "border-bottom" => (
                    [
                        LonghandProperty::BorderBottomWidth,
                        LonghandProperty::BorderBottomStyle,
                        LonghandProperty::BorderBottomColor,
                    ],
                    2,
                ),
                _ => (
                    [
                        LonghandProperty::BorderLeftWidth,
                        LonghandProperty::BorderLeftStyle,
                        LonghandProperty::BorderLeftColor,
                    ],
                    3,
                ),
            };
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(&properties, keyword));
            }
            let (width, style, color) =
                border_shorthand_values(value).ok_or(DeclarationParseError::InvalidValue)?;
            let _ = side;
            Ok(vec![
                (properties[0], width),
                (properties[1], style),
                (properties[2], color),
            ])
        }
        "border-top-width" => single(
            LonghandProperty::BorderTopWidth,
            parse_border_width_value(value).map(SpecifiedValue::BorderWidth),
        ),
        "border-right-width" => single(
            LonghandProperty::BorderRightWidth,
            parse_border_width_value(value).map(SpecifiedValue::BorderWidth),
        ),
        "border-bottom-width" => single(
            LonghandProperty::BorderBottomWidth,
            parse_border_width_value(value).map(SpecifiedValue::BorderWidth),
        ),
        "border-left-width" => single(
            LonghandProperty::BorderLeftWidth,
            parse_border_width_value(value).map(SpecifiedValue::BorderWidth),
        ),
        "border-top-style" => single(
            LonghandProperty::BorderTopStyle,
            parse_border_style_value(value).map(SpecifiedValue::BorderStyle),
        ),
        "border-right-style" => single(
            LonghandProperty::BorderRightStyle,
            parse_border_style_value(value).map(SpecifiedValue::BorderStyle),
        ),
        "border-bottom-style" => single(
            LonghandProperty::BorderBottomStyle,
            parse_border_style_value(value).map(SpecifiedValue::BorderStyle),
        ),
        "border-left-style" => single(
            LonghandProperty::BorderLeftStyle,
            parse_border_style_value(value).map(SpecifiedValue::BorderStyle),
        ),
        "border-top-color" => single(
            LonghandProperty::BorderTopColor,
            parse_color_value(value).map(SpecifiedValue::Color),
        ),
        "border-right-color" => single(
            LonghandProperty::BorderRightColor,
            parse_color_value(value).map(SpecifiedValue::Color),
        ),
        "border-bottom-color" => single(
            LonghandProperty::BorderBottomColor,
            parse_color_value(value).map(SpecifiedValue::Color),
        ),
        "border-left-color" => single(
            LonghandProperty::BorderLeftColor,
            parse_color_value(value).map(SpecifiedValue::Color),
        ),
        "box-sizing" => single(
            LonghandProperty::BoxSizing,
            parse_ident_enum(value, parse_enum_box_sizing).map(SpecifiedValue::BoxSizing),
        ),
        "position" => single(
            LonghandProperty::Position,
            parse_ident_enum(value, parse_enum_position).map(SpecifiedValue::Position),
        ),
        "top" => single(
            LonghandProperty::Top,
            parse_inset_value(value).map(SpecifiedValue::Inset),
        ),
        "right" => single(
            LonghandProperty::Right,
            parse_inset_value(value).map(SpecifiedValue::Inset),
        ),
        "bottom" => single(
            LonghandProperty::Bottom,
            parse_inset_value(value).map(SpecifiedValue::Inset),
        ),
        "left" => single(
            LonghandProperty::Left,
            parse_inset_value(value).map(SpecifiedValue::Inset),
        ),
        "inset" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[
                        LonghandProperty::Top,
                        LonghandProperty::Right,
                        LonghandProperty::Bottom,
                        LonghandProperty::Left,
                    ],
                    keyword,
                ));
            }
            let sides = parse_inset_shorthand(value).ok_or(DeclarationParseError::InvalidValue)?;
            Ok(vec![
                (LonghandProperty::Top, sides[0].clone()),
                (LonghandProperty::Right, sides[1].clone()),
                (LonghandProperty::Bottom, sides[2].clone()),
                (LonghandProperty::Left, sides[3].clone()),
            ])
        }
        "overflow-x" => single(
            LonghandProperty::OverflowX,
            parse_ident_enum(value, parse_enum_overflow).map(SpecifiedValue::Overflow),
        ),
        "overflow-y" => single(
            LonghandProperty::OverflowY,
            parse_ident_enum(value, parse_enum_overflow).map(SpecifiedValue::Overflow),
        ),
        "overflow" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[LonghandProperty::OverflowX, LonghandProperty::OverflowY],
                    keyword,
                ));
            }
            let components = non_whitespace(value);
            if components.is_empty() || components.len() > 2 {
                return Err(DeclarationParseError::InvalidValue);
            }
            let x = parse_ident_enum(std::slice::from_ref(components[0]), parse_enum_overflow)
                .ok_or(DeclarationParseError::InvalidValue)?;
            let y = if components.len() == 2 {
                parse_ident_enum(std::slice::from_ref(components[1]), parse_enum_overflow)
                    .ok_or(DeclarationParseError::InvalidValue)?
            } else {
                x
            };
            Ok(vec![
                (LonghandProperty::OverflowX, SpecifiedValue::Overflow(x)),
                (LonghandProperty::OverflowY, SpecifiedValue::Overflow(y)),
            ])
        }
        "flex-direction" => single(
            LonghandProperty::FlexDirection,
            parse_ident_enum(value, parse_enum_flex_direction).map(SpecifiedValue::FlexDirection),
        ),
        "flex-wrap" => single(
            LonghandProperty::FlexWrap,
            parse_ident_enum(value, parse_enum_flex_wrap).map(SpecifiedValue::FlexWrap),
        ),
        "justify-content" => single(
            LonghandProperty::JustifyContent,
            parse_ident_enum(value, parse_enum_justify_content).map(SpecifiedValue::JustifyContent),
        ),
        "align-items" => single(
            LonghandProperty::AlignItems,
            parse_ident_enum(value, parse_enum_align_items).map(SpecifiedValue::AlignItems),
        ),
        "align-self" => single(
            LonghandProperty::AlignSelf,
            parse_ident_enum(value, parse_enum_align_self).map(SpecifiedValue::AlignSelf),
        ),
        "align-content" => single(
            LonghandProperty::AlignContent,
            parse_ident_enum(value, parse_enum_align_content).map(SpecifiedValue::AlignContent),
        ),
        "flex-grow" => single(
            LonghandProperty::FlexGrow,
            parse_non_negative_number(value).map(SpecifiedValue::FlexGrow),
        ),
        "flex-shrink" => single(
            LonghandProperty::FlexShrink,
            parse_non_negative_number(value).map(SpecifiedValue::FlexShrink),
        ),
        "flex-basis" => single(
            LonghandProperty::FlexBasis,
            parse_flex_basis_value(value).map(SpecifiedValue::FlexBasis),
        ),
        "flex" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[
                        LonghandProperty::FlexGrow,
                        LonghandProperty::FlexShrink,
                        LonghandProperty::FlexBasis,
                    ],
                    keyword,
                ));
            }
            let (grow, shrink, basis) =
                parse_flex_shorthand(value).ok_or(DeclarationParseError::InvalidValue)?;
            Ok(vec![
                (LonghandProperty::FlexGrow, grow),
                (LonghandProperty::FlexShrink, shrink),
                (LonghandProperty::FlexBasis, basis),
            ])
        }
        "flex-flow" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[LonghandProperty::FlexDirection, LonghandProperty::FlexWrap],
                    keyword,
                ));
            }
            let (direction, wrap) =
                parse_flex_flow_shorthand(value).ok_or(DeclarationParseError::InvalidValue)?;
            Ok(vec![
                (
                    LonghandProperty::FlexDirection,
                    SpecifiedValue::FlexDirection(direction),
                ),
                (LonghandProperty::FlexWrap, SpecifiedValue::FlexWrap(wrap)),
            ])
        }
        "order" => single(
            LonghandProperty::Order,
            parse_integer(value).map(SpecifiedValue::Order),
        ),
        "row-gap" => single(
            LonghandProperty::RowGap,
            single_component(value)
                .and_then(parse_non_negative_gap_length)
                .map(SpecifiedValue::Gap),
        ),
        "column-gap" => single(
            LonghandProperty::ColumnGap,
            single_component(value)
                .and_then(parse_non_negative_gap_length)
                .map(SpecifiedValue::Gap),
        ),
        "gap" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[LonghandProperty::RowGap, LonghandProperty::ColumnGap],
                    keyword,
                ));
            }
            let components = non_whitespace(value);
            if components.is_empty() || components.len() > 2 {
                return Err(DeclarationParseError::InvalidValue);
            }
            let row = parse_non_negative_gap_length(components[0])
                .ok_or(DeclarationParseError::InvalidValue)?;
            let column = if components.len() == 2 {
                parse_non_negative_gap_length(components[1])
                    .ok_or(DeclarationParseError::InvalidValue)?
            } else {
                row
            };
            Ok(vec![
                (LonghandProperty::RowGap, SpecifiedValue::Gap(row)),
                (LonghandProperty::ColumnGap, SpecifiedValue::Gap(column)),
            ])
        }
        "z-index" => single(
            LonghandProperty::ZIndex,
            parse_z_index(value).map(SpecifiedValue::ZIndex),
        ),
        "white-space" => single(
            LonghandProperty::WhiteSpace,
            parse_ident_enum(value, parse_enum_white_space).map(SpecifiedValue::WhiteSpace),
        ),
        "line-height" => single(
            LonghandProperty::LineHeight,
            parse_line_height(value).map(SpecifiedValue::LineHeight),
        ),
        "float" => single(
            LonghandProperty::Float,
            parse_float(value).map(SpecifiedValue::Float),
        ),
        "clear" => single(
            LonghandProperty::Clear,
            parse_clear(value).map(SpecifiedValue::Clear),
        ),
        "vertical-align" => single(
            LonghandProperty::VerticalAlign,
            parse_vertical_align(value).map(SpecifiedValue::VerticalAlign),
        ),
        "grid-template-columns" => single(
            LonghandProperty::GridTemplateColumns,
            parse_grid_template(value).map(SpecifiedValue::GridTemplate),
        ),
        "grid-template-rows" => single(
            LonghandProperty::GridTemplateRows,
            parse_grid_template(value).map(SpecifiedValue::GridTemplate),
        ),
        "grid-template-areas" => single(
            LonghandProperty::GridTemplateAreas,
            parse_grid_template_areas(value).map(SpecifiedValue::GridTemplateAreas),
        ),
        "grid-auto-flow" => single(
            LonghandProperty::GridAutoFlow,
            parse_grid_auto_flow(value).map(SpecifiedValue::GridAutoFlow),
        ),
        "grid-column-start" => single(
            LonghandProperty::GridColumnStart,
            parse_grid_line_value(trim_whitespace(value)).map(SpecifiedValue::GridLine),
        ),
        "grid-column-end" => single(
            LonghandProperty::GridColumnEnd,
            parse_grid_line_value(trim_whitespace(value)).map(SpecifiedValue::GridLine),
        ),
        "grid-row-start" => single(
            LonghandProperty::GridRowStart,
            parse_grid_line_value(trim_whitespace(value)).map(SpecifiedValue::GridLine),
        ),
        "grid-row-end" => single(
            LonghandProperty::GridRowEnd,
            parse_grid_line_value(trim_whitespace(value)).map(SpecifiedValue::GridLine),
        ),
        "grid-column" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[
                        LonghandProperty::GridColumnStart,
                        LonghandProperty::GridColumnEnd,
                    ],
                    keyword,
                ));
            }
            let (start, end) = parse_grid_line_placement(trim_whitespace(value))
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(vec![
                (
                    LonghandProperty::GridColumnStart,
                    SpecifiedValue::GridLine(start),
                ),
                (
                    LonghandProperty::GridColumnEnd,
                    SpecifiedValue::GridLine(end),
                ),
            ])
        }
        "grid-row" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[LonghandProperty::GridRowStart, LonghandProperty::GridRowEnd],
                    keyword,
                ));
            }
            let (start, end) = parse_grid_line_placement(trim_whitespace(value))
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(vec![
                (
                    LonghandProperty::GridRowStart,
                    SpecifiedValue::GridLine(start),
                ),
                (LonghandProperty::GridRowEnd, SpecifiedValue::GridLine(end)),
            ])
        }
        "grid-area" => {
            let components = non_whitespace(trim_whitespace(value));
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[
                        LonghandProperty::GridRowStart,
                        LonghandProperty::GridColumnStart,
                        LonghandProperty::GridRowEnd,
                        LonghandProperty::GridColumnEnd,
                        LonghandProperty::GridAreaName,
                    ],
                    keyword,
                ));
            }
            if let [ComponentValue::Token(TokenKind::Ident(name))] = components.as_slice() {
                if name.eq_ignore_ascii_case("auto") {
                    return Ok(vec![(
                        LonghandProperty::GridAreaName,
                        SpecifiedValue::GridAreaName(None),
                    )]);
                }
                return Ok(vec![(
                    LonghandProperty::GridAreaName,
                    SpecifiedValue::GridAreaName(Some(name.clone())),
                )]);
            }
            let segments = split_top_level_slashes(trim_whitespace(value));
            if segments.is_empty() || segments.len() > 4 {
                return Err(DeclarationParseError::InvalidValue);
            }
            let mut values = [GridLineValue::Auto; 4];
            for (index, segment) in segments.iter().enumerate() {
                values[index] = parse_grid_line_value(trim_whitespace(segment))
                    .ok_or(DeclarationParseError::InvalidValue)?;
            }
            let row_start = values[0];
            let column_start = if values[1] == GridLineValue::Auto && segments.len() < 2 {
                row_start
            } else {
                values[1]
            };
            let row_end = if values[2] == GridLineValue::Auto && segments.len() < 3 {
                row_start
            } else {
                values[2]
            };
            let column_end = if values[3] == GridLineValue::Auto && segments.len() < 4 {
                column_start
            } else {
                values[3]
            };
            Ok(vec![
                (
                    LonghandProperty::GridRowStart,
                    SpecifiedValue::GridLine(row_start),
                ),
                (
                    LonghandProperty::GridColumnStart,
                    SpecifiedValue::GridLine(column_start),
                ),
                (
                    LonghandProperty::GridRowEnd,
                    SpecifiedValue::GridLine(row_end),
                ),
                (
                    LonghandProperty::GridColumnEnd,
                    SpecifiedValue::GridLine(column_end),
                ),
                (
                    LonghandProperty::GridAreaName,
                    SpecifiedValue::GridAreaName(None),
                ),
            ])
        }
        "justify-items" => single(
            LonghandProperty::JustifyItems,
            parse_ident_enum(value, parse_enum_justify_items).map(SpecifiedValue::JustifyItems),
        ),
        "place-items" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[LonghandProperty::AlignItems, LonghandProperty::JustifyItems],
                    keyword,
                ));
            }
            let components = non_whitespace(trim_whitespace(value));
            if components.is_empty() || components.len() > 2 {
                return Err(DeclarationParseError::InvalidValue);
            }
            let first = match &components[0] {
                ComponentValue::Token(TokenKind::Ident(name)) => name.to_ascii_lowercase(),
                _ => return Err(DeclarationParseError::InvalidValue),
            };
            let align =
                parse_enum_align_items(&first).ok_or(DeclarationParseError::InvalidValue)?;
            let justify_name = if components.len() == 2 {
                match &components[1] {
                    ComponentValue::Token(TokenKind::Ident(name)) => name.to_ascii_lowercase(),
                    _ => return Err(DeclarationParseError::InvalidValue),
                }
            } else {
                first
            };
            let justify = parse_enum_justify_items(&justify_name)
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(vec![
                (
                    LonghandProperty::AlignItems,
                    SpecifiedValue::AlignItems(align),
                ),
                (
                    LonghandProperty::JustifyItems,
                    SpecifiedValue::JustifyItems(justify),
                ),
            ])
        }
        "place-content" => {
            if let Some(keyword) = wide {
                return Ok(wide_for_properties(
                    &[
                        LonghandProperty::AlignContent,
                        LonghandProperty::JustifyContent,
                    ],
                    keyword,
                ));
            }
            let components = non_whitespace(trim_whitespace(value));
            if components.is_empty() || components.len() > 2 {
                return Err(DeclarationParseError::InvalidValue);
            }
            let first = match &components[0] {
                ComponentValue::Token(TokenKind::Ident(name)) => name.to_ascii_lowercase(),
                _ => return Err(DeclarationParseError::InvalidValue),
            };
            let align =
                parse_enum_align_content(&first).ok_or(DeclarationParseError::InvalidValue)?;
            let justify_name = if components.len() == 2 {
                match &components[1] {
                    ComponentValue::Token(TokenKind::Ident(name)) => name.to_ascii_lowercase(),
                    _ => return Err(DeclarationParseError::InvalidValue),
                }
            } else {
                first
            };
            let justify = parse_enum_justify_content(&justify_name)
                .ok_or(DeclarationParseError::InvalidValue)?;
            Ok(vec![
                (
                    LonghandProperty::AlignContent,
                    SpecifiedValue::AlignContent(align),
                ),
                (
                    LonghandProperty::JustifyContent,
                    SpecifiedValue::JustifyContent(justify),
                ),
            ])
        }
        _ => Err(DeclarationParseError::UnsupportedProperty),
    }
}
