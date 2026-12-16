#![forbid(unsafe_code)]
//! VANTA CSS cascade, inheritance, media queries, and computed styles.

pub mod media;
pub mod style;
pub mod stylesheet;
pub mod values;

pub use media::{
    MediaContext, MediaFeature, MediaQuery, MediaQueryList, MediaType, Orientation,
    parse_media_query_list,
};
pub use style::{
    ComputedBorder, ComputedStyle, StyleDiagnostic, StyleError, StyleTree, compute_styles,
};
pub use stylesheet::{
    DEFAULT_USER_AGENT_CSS, FontFaceRule, FontSource, InlineStyle, Origin, StyleDeclaration,
    StyleImport, StyleRule, Stylesheet, default_user_agent_stylesheet, parse_inline_style,
    parse_stylesheet,
};
pub use values::{
    AbsoluteFontSize, AlignContent, AlignItems, AlignSelf, BackgroundLayer, BackgroundPosition,
    BackgroundRepeat, BackgroundSize, BorderStyle, BoxSizing, Clear, Color,
    ComputedBackgroundImage, ComputedLengthPercentage, ComputedLengthPercentageAuto,
    CssWideKeyword, DeclarationParseError, Display, FlexDirection, FlexWrap, Float, FontFamily,
    FontStyle, GenericFamily, GradientStop, GridAutoFlow, GridBreadth, GridLineValue, GridTrack,
    INITIAL_FONT_SIZE, JustifyContent, JustifyItems, Length, LengthUnit, LineHeight,
    LinearGradient, LonghandProperty, MEDIUM_BORDER_WIDTH, ObjectFit, Overflow, Position,
    RadialGradient, RadialShape, RepeatKind, Sides, SpecifiedBackgroundImage,
    SpecifiedBackgroundPosition, SpecifiedBackgroundSize, SpecifiedBorderWidth, SpecifiedColor,
    SpecifiedFontSize, SpecifiedFontWeight, SpecifiedGradientStop, SpecifiedGridBreadth,
    SpecifiedGridTrack, SpecifiedLengthPercentage, SpecifiedLengthPercentageAuto,
    SpecifiedLineHeight, SpecifiedLinearGradient, SpecifiedRadialGradient, SpecifiedValue,
    SpecifiedVerticalAlign, TextAlign, VerticalAlign, Visibility, WhiteSpace, parse_property_value,
};

// Re-export selector matching types needed by callers of the style engine.
pub use vanta_css::{
    MatchContext, MatchError, MatchOptions, SelectorList, Specificity, matches_selector,
    matches_selector_list, parse_selector, parse_selector_list,
};
