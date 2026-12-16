use vanta_css::{BlockKind, ComponentValue, TokenKind};

use crate::values::parse_media_length;

/// Media type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MediaType {
    /// Matches every media context.
    All,
    /// Screen media.
    Screen,
    /// Print media.
    Print,
    /// Any other media type (valid syntax, never matches this engine).
    Unknown(String),
}

/// Viewport orientation feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Orientation {
    /// Viewport is portrait (`height >= width`).
    Portrait,
    /// Viewport is landscape (`width > height`).
    Landscape,
}

/// Supported media features.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaFeature {
    /// `(min-width: value)`.
    MinWidth(f32),
    /// `(max-width: value)`.
    MaxWidth(f32),
    /// `(width: value)`.
    Width(f32),
    /// `(min-height: value)`.
    MinHeight(f32),
    /// `(max-height: value)`.
    MaxHeight(f32),
    /// `(height: value)`.
    Height(f32),
    /// `(orientation: portrait|landscape)`.
    Orientation(Orientation),
}

/// One media query (an AND sequence, optionally negated).
#[derive(Debug, Clone, PartialEq)]
pub struct MediaQuery {
    /// True when the query starts with `not`.
    pub negated: bool,
    /// Media type constraint; `None` or `All` matches any context type.
    pub media_type: Option<MediaType>,
    /// Features that must all match.
    pub features: Vec<MediaFeature>,
}

/// Comma-separated media query list; any query matching makes the list match.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaQueryList {
    /// Queries in source order.
    pub queries: Vec<MediaQuery>,
}

/// Viewport/media context used to evaluate queries.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaContext {
    /// Current media type.
    pub media_type: MediaType,
    /// Viewport width in CSS pixels.
    pub width: f32,
    /// Viewport height in CSS pixels.
    pub height: f32,
}

impl Default for MediaContext {
    fn default() -> Self {
        Self {
            media_type: MediaType::Screen,
            width: 1024.0,
            height: 768.0,
        }
    }
}

impl MediaQueryList {
    /// Parses a media query list from prelude component values.
    pub fn parse(values: &[ComponentValue]) -> Result<Self, vanta_css::CssErrorKind> {
        parse_media_query_list(values)
    }

    /// Parses a media query list from a raw media attribute string.
    #[must_use]
    pub fn parse_str(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return None;
        }
        let parsed = vanta_css::parse_component_value_list(trimmed);
        if !parsed.diagnostics.is_empty() {
            return None;
        }
        parse_media_query_list(&parsed.values).ok()
    }

    /// Evaluates the list against a media context.
    #[must_use]
    pub fn matches(&self, context: &MediaContext) -> bool {
        self.queries.iter().any(|query| query.matches(context))
    }
}

impl MediaQuery {
    /// Evaluates one query.
    #[must_use]
    pub fn matches(&self, context: &MediaContext) -> bool {
        let type_matches = match &self.media_type {
            None | Some(MediaType::All) => true,
            Some(MediaType::Screen) => context.media_type == MediaType::Screen,
            Some(MediaType::Print) => context.media_type == MediaType::Print,
            Some(MediaType::Unknown(_)) => false,
        };
        let features_match = self
            .features
            .iter()
            .all(|feature| feature_matches(feature, context));
        let base = type_matches && features_match;
        if self.negated { !base } else { base }
    }
}

fn feature_matches(feature: &MediaFeature, context: &MediaContext) -> bool {
    match *feature {
        MediaFeature::MinWidth(value) => context.width >= value,
        MediaFeature::MaxWidth(value) => context.width <= value,
        MediaFeature::Width(value) => (context.width - value).abs() <= f32::EPSILON,
        MediaFeature::MinHeight(value) => context.height >= value,
        MediaFeature::MaxHeight(value) => context.height <= value,
        MediaFeature::Height(value) => (context.height - value).abs() <= f32::EPSILON,
        MediaFeature::Orientation(Orientation::Portrait) => context.height >= context.width,
        MediaFeature::Orientation(Orientation::Landscape) => context.width > context.height,
    }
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

fn skip_whitespace(values: &[ComponentValue], pos: &mut usize) {
    while values.get(*pos).is_some_and(ComponentValue::is_whitespace) {
        *pos += 1;
    }
}

/// Parses a media query list. Unsupported features and malformed queries
/// return `InvalidMediaQuery`; callers skip the whole `@media` rule.
pub fn parse_media_query_list(
    values: &[ComponentValue],
) -> Result<MediaQueryList, vanta_css::CssErrorKind> {
    let mut queries = Vec::new();
    let mut start = 0usize;
    let mut segments: Vec<&[ComponentValue]> = Vec::new();
    for (index, value) in values.iter().enumerate() {
        if matches!(value, ComponentValue::Token(TokenKind::Comma)) {
            segments.push(&values[start..index]);
            start = index + 1;
        }
    }
    segments.push(&values[start..]);
    for segment in segments {
        let segment = trim_whitespace(segment);
        if segment.is_empty() {
            return Err(vanta_css::CssErrorKind::InvalidMediaQuery);
        }
        queries.push(parse_media_query(segment)?);
    }
    if queries.is_empty() {
        return Err(vanta_css::CssErrorKind::InvalidMediaQuery);
    }
    Ok(MediaQueryList { queries })
}

fn parse_media_query(values: &[ComponentValue]) -> Result<MediaQuery, vanta_css::CssErrorKind> {
    let mut pos = 0usize;
    skip_whitespace(values, &mut pos);
    let mut negated = false;
    let mut saw_qualifier = false;
    if let Some(ComponentValue::Token(TokenKind::Ident(name))) = values.get(pos) {
        let lower = name.to_ascii_lowercase();
        if lower == "not" || lower == "only" {
            negated = lower == "not";
            saw_qualifier = true;
            pos += 1;
            skip_whitespace(values, &mut pos);
        }
    }
    let mut media_type = None;
    if let Some(ComponentValue::Token(TokenKind::Ident(name))) = values.get(pos) {
        let lower = name.to_ascii_lowercase();
        if lower != "and" {
            media_type = Some(match lower.as_str() {
                "all" => MediaType::All,
                "screen" => MediaType::Screen,
                "print" => MediaType::Print,
                _ => MediaType::Unknown(name.clone()),
            });
            pos += 1;
            skip_whitespace(values, &mut pos);
        }
    }
    if media_type.is_none() && saw_qualifier {
        // `not (feature)` and `only (feature)` are not valid media queries.
        return Err(vanta_css::CssErrorKind::InvalidMediaQuery);
    }
    let mut features = Vec::new();
    let mut first = true;
    loop {
        skip_whitespace(values, &mut pos);
        if pos >= values.len() {
            break;
        }
        if !first || media_type.is_some() {
            match values.get(pos) {
                Some(ComponentValue::Token(TokenKind::Ident(name)))
                    if name.eq_ignore_ascii_case("and") =>
                {
                    pos += 1;
                    skip_whitespace(values, &mut pos);
                }
                _ => return Err(vanta_css::CssErrorKind::InvalidMediaQuery),
            }
        }
        first = false;
        match values.get(pos) {
            Some(ComponentValue::Block {
                kind: BlockKind::Paren,
                values: feature_values,
            }) => {
                features.push(parse_media_feature(feature_values)?);
                pos += 1;
            }
            _ => return Err(vanta_css::CssErrorKind::InvalidMediaQuery),
        }
    }
    if media_type.is_none() && features.is_empty() {
        return Err(vanta_css::CssErrorKind::InvalidMediaQuery);
    }
    Ok(MediaQuery {
        negated,
        media_type,
        features,
    })
}

fn parse_media_feature(values: &[ComponentValue]) -> Result<MediaFeature, vanta_css::CssErrorKind> {
    let values = trim_whitespace(values);
    let mut pos = 0usize;
    let name = match values.get(pos) {
        Some(ComponentValue::Token(TokenKind::Ident(name))) => name.to_ascii_lowercase(),
        _ => return Err(vanta_css::CssErrorKind::InvalidMediaQuery),
    };
    pos += 1;
    skip_whitespace(values, &mut pos);
    if !matches!(
        values.get(pos),
        Some(ComponentValue::Token(TokenKind::Colon))
    ) {
        return Err(vanta_css::CssErrorKind::InvalidMediaQuery);
    }
    pos += 1;
    skip_whitespace(values, &mut pos);
    let value = values
        .get(pos)
        .ok_or(vanta_css::CssErrorKind::InvalidMediaQuery)?;
    pos += 1;
    skip_whitespace(values, &mut pos);
    if pos != values.len() {
        return Err(vanta_css::CssErrorKind::InvalidMediaQuery);
    }
    let length_value =
        || parse_media_length(value).ok_or(vanta_css::CssErrorKind::InvalidMediaQuery);
    match name.as_str() {
        "min-width" => Ok(MediaFeature::MinWidth(length_value()?)),
        "max-width" => Ok(MediaFeature::MaxWidth(length_value()?)),
        "width" => Ok(MediaFeature::Width(length_value()?)),
        "min-height" => Ok(MediaFeature::MinHeight(length_value()?)),
        "max-height" => Ok(MediaFeature::MaxHeight(length_value()?)),
        "height" => Ok(MediaFeature::Height(length_value()?)),
        "orientation" => match value {
            ComponentValue::Token(TokenKind::Ident(orientation)) => {
                if orientation.eq_ignore_ascii_case("portrait") {
                    Ok(MediaFeature::Orientation(Orientation::Portrait))
                } else if orientation.eq_ignore_ascii_case("landscape") {
                    Ok(MediaFeature::Orientation(Orientation::Landscape))
                } else {
                    Err(vanta_css::CssErrorKind::InvalidMediaQuery)
                }
            }
            _ => Err(vanta_css::CssErrorKind::InvalidMediaQuery),
        },
        _ => Err(vanta_css::CssErrorKind::InvalidMediaQuery),
    }
}

impl MediaContext {
    /// Creates a screen media context (width x height in CSS pixels).
    #[must_use]
    pub fn screen(width: f32, height: f32) -> Self {
        Self {
            media_type: MediaType::Screen,
            width,
            height,
        }
    }

    /// Creates a print media context.
    #[must_use]
    pub fn print(width: f32, height: f32) -> Self {
        Self {
            media_type: MediaType::Print,
            width,
            height,
        }
    }
}
