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
    AbsoluteFontSize, AlignContent, AlignItems, AlignSelf, BackgroundPosition, BackgroundRepeat,
    BackgroundSize, BorderStyle, BoxSizing, Color, ComputedLengthPercentage,
    ComputedLengthPercentageAuto, CssWideKeyword, DeclarationParseError, Display, FlexDirection,
    FlexWrap, FontFamily, FontStyle, GenericFamily, INITIAL_FONT_SIZE, JustifyContent, Length,
    LengthUnit, LineHeight, LonghandProperty, MEDIUM_BORDER_WIDTH, ObjectFit, Overflow, Position,
    Sides, SpecifiedBackgroundPosition, SpecifiedBorderWidth, SpecifiedColor, SpecifiedFontSize,
    SpecifiedFontWeight, SpecifiedLengthPercentage, SpecifiedLengthPercentageAuto,
    SpecifiedLineHeight, SpecifiedValue, TextAlign, WhiteSpace, parse_property_value,
};

// Re-export selector matching types needed by callers of the style engine.
pub use vanta_css::{
    MatchContext, MatchError, MatchOptions, SelectorList, Specificity, matches_selector,
    matches_selector_list, parse_selector, parse_selector_list,
};
