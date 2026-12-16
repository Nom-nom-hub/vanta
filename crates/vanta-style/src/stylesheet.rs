use vanta_core::ByteSpan;
use vanta_css::{
    BlockKind, ComponentValue, CssDiagnostic, CssErrorKind, DEFAULT_MAX_DIAGNOSTICS, Rule,
    RuleListEntry, TokenKind, parse_component_value_list, parse_selector_list_from_components,
    parse_stylesheet as parse_css,
};

use crate::media::{MediaQueryList, parse_media_query_list};
use crate::values::{
    DeclarationParseError, LonghandProperty, SpecifiedValue, parse_property_value,
};

/// Stylesheet origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    /// User-agent (browser default) styles.
    UserAgent,
    /// User styles.
    User,
    /// Author/document styles, including inline styles.
    Author,
}

impl Origin {
    /// Cascade precedence rank for normal/important declarations.
    ///
    /// Lower is weaker: UA normal < user normal < author normal <
    /// author important < user important < UA important.
    #[must_use]
    pub const fn precedence_rank(self, important: bool) -> u8 {
        match (self, important) {
            (Self::UserAgent, false) => 0,
            (Self::User, false) => 1,
            (Self::Author, false) => 2,
            (Self::Author, true) => 3,
            (Self::User, true) => 4,
            (Self::UserAgent, true) => 5,
        }
    }
}

/// One expanded longhand declaration ready for the cascade.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleDeclaration {
    /// Longhand property.
    pub property: LonghandProperty,
    /// Specified value or CSS-wide keyword.
    pub value: SpecifiedValue,
    /// True when the source declaration ended with `!important`.
    pub important: bool,
}

/// A parsed style rule.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleRule {
    /// Selector list.
    pub selectors: vanta_css::SelectorList,
    /// Expanded longhand declarations in source order.
    pub declarations: Vec<StyleDeclaration>,
    /// Enclosing media query conditions (all must match).
    pub media: Vec<MediaQueryList>,
    /// Source span (top-level rules have exact spans; nested `@media` rules
    /// use the enclosing at-rule span because component values do not retain
    /// per-token spans).
    pub span: ByteSpan,
}

/// One parsed `@import` rule. The style engine does not fetch the URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleImport {
    /// Imported stylesheet URL as written (resolved by the caller).
    pub href: String,
    /// Optional trailing media query text (raw trimmed tokens).
    pub media: Option<String>,
    /// Source span of the at-rule.
    pub span: ByteSpan,
}

/// One `src` entry in an `@font-face` rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontSource {
    /// Font URL as written (resolved and fetched by the caller).
    pub url: String,
    /// Optional `format(...)` hint, lowercased when present.
    pub format: Option<String>,
}

/// One parsed `@font-face` rule. The style engine does not fetch fonts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFaceRule {
    /// Font family name.
    pub family: String,
    /// Font sources in declaration order.
    pub sources: Vec<FontSource>,
    /// Optional `font-weight` descriptor as written.
    pub font_weight: Option<String>,
    /// Optional `font-style` descriptor as written.
    pub font_style: Option<String>,
    /// Source span of the at-rule.
    pub span: ByteSpan,
}

/// A parsed stylesheet with its origin and diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct Stylesheet {
    /// Origin used for cascade ordering.
    pub origin: Origin,
    /// Top-level and flattened nested-rule style rules in source order.
    pub rules: Vec<StyleRule>,
    /// Parsed `@import` rules in source order (not fetched here).
    pub imports: Vec<StyleImport>,
    /// Parsed `@font-face` rules in source order (not fetched here).
    pub font_faces: Vec<FontFaceRule>,
    /// Bounded parse diagnostics (syntax, skipped at-rules, invalid properties/values).
    pub diagnostics: Vec<CssDiagnostic>,
    /// Diagnostics discarded after the cap.
    pub dropped_diagnostics: u64,
}

/// Parsed inline `style` attribute declarations.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineStyle {
    /// Expanded longhand declarations in source order.
    pub declarations: Vec<StyleDeclaration>,
    /// Diagnostics for invalid inline declarations.
    pub diagnostics: Vec<CssDiagnostic>,
    /// Diagnostics discarded after the cap.
    pub dropped_diagnostics: u64,
}

struct DiagnosticSink {
    diagnostics: Vec<CssDiagnostic>,
    dropped: u64,
    max: usize,
}

impl DiagnosticSink {
    fn new(max: usize) -> Self {
        Self {
            diagnostics: Vec::new(),
            dropped: 0,
            max,
        }
    }

    fn push(&mut self, diagnostic: CssDiagnostic) {
        if self.diagnostics.len() < self.max {
            self.diagnostics.push(diagnostic);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    fn push_kind(&mut self, kind: CssErrorKind, span: ByteSpan) {
        self.push(CssDiagnostic::new(kind, span));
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

fn process_important(mut value: Vec<ComponentValue>) -> (Vec<ComponentValue>, bool) {
    let non_whitespace: Vec<usize> = value
        .iter()
        .enumerate()
        .filter_map(|(index, component)| (!component.is_whitespace()).then_some(index))
        .collect();
    if non_whitespace.len() < 2 {
        return (value, false);
    }
    let bang_index = non_whitespace[non_whitespace.len() - 2];
    let ident_index = non_whitespace[non_whitespace.len() - 1];
    let is_bang = matches!(
        value[bang_index],
        ComponentValue::Token(TokenKind::Delim('!'))
    );
    let is_important = matches!(
        &value[ident_index],
        ComponentValue::Token(TokenKind::Ident(name)) if name.eq_ignore_ascii_case("important")
    );
    if is_bang && is_important {
        value.truncate(bang_index);
        (value, true)
    } else {
        (value, false)
    }
}

fn parse_declaration_slice(
    slice: &[ComponentValue],
    span: ByteSpan,
    sink: &mut DiagnosticSink,
    out: &mut Vec<StyleDeclaration>,
) {
    let trimmed = trim_whitespace(slice);
    if trimmed.is_empty() {
        return;
    }
    let mut index = 0usize;
    let name = match trimmed.get(index) {
        Some(ComponentValue::Token(TokenKind::Ident(name))) => {
            index += 1;
            name.clone()
        }
        _ => {
            sink.push_kind(CssErrorKind::Invalid, span);
            return;
        }
    };
    while trimmed
        .get(index)
        .is_some_and(ComponentValue::is_whitespace)
    {
        index += 1;
    }
    if !matches!(
        trimmed.get(index),
        Some(ComponentValue::Token(TokenKind::Colon))
    ) {
        sink.push_kind(CssErrorKind::Invalid, span);
        return;
    }
    index += 1;
    let raw_value = trimmed[index..].to_vec();
    let (value_components, important) = process_important(raw_value);
    match parse_property_value(&name, &value_components) {
        Ok(expanded) => {
            for (property, value) in expanded {
                out.push(StyleDeclaration {
                    property,
                    value,
                    important,
                });
            }
        }
        Err(DeclarationParseError::UnsupportedProperty) => {
            sink.push_kind(CssErrorKind::UnsupportedProperty, span);
        }
        Err(DeclarationParseError::InvalidValue) => {
            sink.push_kind(CssErrorKind::InvalidValue, span);
        }
    }
}

fn parse_declarations_from_components(
    components: &[ComponentValue],
    base_span: ByteSpan,
    sink: &mut DiagnosticSink,
) -> Vec<StyleDeclaration> {
    let mut declarations = Vec::new();
    let mut index = 0usize;
    while index < components.len() {
        match &components[index] {
            ComponentValue::Token(TokenKind::Whitespace | TokenKind::Semicolon) => {
                index += 1;
            }
            ComponentValue::Token(TokenKind::AtKeyword(_)) => {
                sink.push_kind(CssErrorKind::UnsupportedAtRule, base_span);
                index += 1;
                let mut depth = 0usize;
                while index < components.len() {
                    match &components[index] {
                        ComponentValue::Token(TokenKind::LeftCurlyBracket) => depth += 1,
                        ComponentValue::Token(TokenKind::RightCurlyBracket) => {
                            depth = depth.saturating_sub(1);
                        }
                        ComponentValue::Block {
                            kind: BlockKind::Curly,
                            ..
                        } if depth == 0 => {
                            index += 1;
                            break;
                        }
                        ComponentValue::Token(TokenKind::Semicolon) if depth == 0 => {
                            index += 1;
                            break;
                        }
                        _ => {}
                    }
                    index += 1;
                }
            }
            _ => {
                let start = index;
                while index < components.len()
                    && !matches!(
                        components[index],
                        ComponentValue::Token(TokenKind::Semicolon)
                    )
                {
                    index += 1;
                }
                let slice = &components[start..index];
                parse_declaration_slice(slice, base_span, sink, &mut declarations);
                if index < components.len() {
                    index += 1;
                }
            }
        }
    }
    declarations
}

fn non_whitespace_components(values: &[ComponentValue]) -> Vec<&ComponentValue> {
    values
        .iter()
        .filter(|value| !value.is_whitespace())
        .collect()
}

fn component_url(component: &ComponentValue) -> Option<String> {
    match component {
        ComponentValue::Token(TokenKind::Url(value)) => {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        ComponentValue::Function { name, values } if name.eq_ignore_ascii_case("url") => {
            let items = non_whitespace_components(values);
            if items.len() != 1 {
                return None;
            }
            match items[0] {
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

fn parse_import_prelude(prelude: &[ComponentValue]) -> Option<(String, Option<String>)> {
    let mut index = 0usize;
    while prelude
        .get(index)
        .is_some_and(ComponentValue::is_whitespace)
    {
        index += 1;
    }
    let first = prelude.get(index)?;
    let href = match first {
        ComponentValue::Token(TokenKind::String(value)) => {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())?
        }
        _ => component_url(first)?,
    };
    index += 1;
    let mut media_parts = Vec::new();
    for component in &prelude[index..] {
        match component {
            ComponentValue::Token(TokenKind::Whitespace) => {}
            ComponentValue::Token(TokenKind::Ident(name)) => media_parts.push(name.clone()),
            ComponentValue::Token(TokenKind::Comma) => media_parts.push(",".to_string()),
            ComponentValue::Token(TokenKind::String(value)) => media_parts.push(value.clone()),
            ComponentValue::Token(TokenKind::Number { repr, .. })
            | ComponentValue::Token(TokenKind::Percentage { repr, .. }) => {
                media_parts.push(repr.clone());
            }
            ComponentValue::Token(TokenKind::Dimension { repr, unit, .. }) => {
                media_parts.push(format!("{repr}{unit}"));
            }
            _ => return None,
        }
    }
    let media = if media_parts.is_empty() {
        None
    } else {
        let mut joined = String::new();
        for part in media_parts {
            if part == "," {
                while joined.ends_with(' ') {
                    joined.pop();
                }
                joined.push_str(", ");
            } else {
                if !joined.is_empty() && !joined.ends_with(' ') && !joined.ends_with(", ") {
                    joined.push(' ');
                }
                joined.push_str(&part);
            }
        }
        let trimmed = joined.trim().to_string();
        (!trimmed.is_empty()).then_some(trimmed)
    };
    Some((href, media))
}

fn font_family_from_components(values: &[ComponentValue]) -> Option<String> {
    let items = non_whitespace_components(values);
    if items.is_empty() {
        return None;
    }
    if items.len() == 1
        && let ComponentValue::Token(TokenKind::String(name)) = items[0]
    {
        let trimmed = name.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    let mut words = Vec::new();
    for item in items {
        match item {
            ComponentValue::Token(TokenKind::Ident(word)) => words.push(word.clone()),
            _ => return None,
        }
    }
    (!words.is_empty()).then(|| words.join(" "))
}

fn parse_font_sources(values: &[ComponentValue]) -> Vec<FontSource> {
    let mut sources = Vec::new();
    let mut segment_start = 0usize;
    let trimmed_values = trim_whitespace(values);
    for (index, value) in trimmed_values.iter().enumerate() {
        if matches!(value, ComponentValue::Token(TokenKind::Comma)) {
            sources.extend(parse_font_source_segment(
                &trimmed_values[segment_start..index],
            ));
            segment_start = index + 1;
        }
    }
    sources.extend(parse_font_source_segment(&trimmed_values[segment_start..]));
    sources
}

fn parse_font_source_segment(segment: &[ComponentValue]) -> Vec<FontSource> {
    let items = non_whitespace_components(segment);
    let mut url: Option<String> = None;
    let mut format: Option<String> = None;
    for item in items {
        if let Some(parsed) = component_url(item) {
            url = Some(parsed);
            continue;
        }
        if let ComponentValue::Function { name, values } = item
            && name.eq_ignore_ascii_case("format")
        {
            let format_items = non_whitespace_components(values);
            if let Some(first) = format_items.first() {
                match first {
                    ComponentValue::Token(TokenKind::String(value)) => {
                        format = Some(value.trim().to_ascii_lowercase());
                    }
                    ComponentValue::Token(TokenKind::Ident(value)) => {
                        format = Some(value.trim().to_ascii_lowercase());
                    }
                    _ => {}
                }
            }
        }
        // local() and tech() entries are ignored without failing the rule.
    }
    match url {
        Some(url) => vec![FontSource { url, format }],
        None => Vec::new(),
    }
}

fn parse_font_face_block(
    block: &[ComponentValue],
    span: ByteSpan,
    sink: &mut DiagnosticSink,
) -> Option<FontFaceRule> {
    let mut family: Option<String> = None;
    let mut sources: Vec<FontSource> = Vec::new();
    let mut font_weight: Option<String> = None;
    let mut font_style: Option<String> = None;
    let mut index = 0usize;
    while index < block.len() {
        while block.get(index).is_some_and(|value| {
            value.is_whitespace() || matches!(value, ComponentValue::Token(TokenKind::Semicolon))
        }) {
            index += 1;
        }
        if index >= block.len() {
            break;
        }
        let name = match &block[index] {
            ComponentValue::Token(TokenKind::Ident(name)) => name.clone(),
            _ => {
                sink.push_kind(CssErrorKind::Invalid, span);
                while index < block.len()
                    && !matches!(block[index], ComponentValue::Token(TokenKind::Semicolon))
                {
                    index += 1;
                }
                continue;
            }
        };
        index += 1;
        while block.get(index).is_some_and(ComponentValue::is_whitespace) {
            index += 1;
        }
        if !matches!(
            block.get(index),
            Some(ComponentValue::Token(TokenKind::Colon))
        ) {
            sink.push_kind(CssErrorKind::Invalid, span);
            while index < block.len()
                && !matches!(block[index], ComponentValue::Token(TokenKind::Semicolon))
            {
                index += 1;
            }
            continue;
        }
        index += 1;
        let value_start = index;
        while index < block.len()
            && !matches!(block[index], ComponentValue::Token(TokenKind::Semicolon))
        {
            index += 1;
        }
        let value = trim_whitespace(&block[value_start..index]);
        if index < block.len() {
            index += 1;
        }
        match name.to_ascii_lowercase().as_str() {
            "font-family" => {
                if let Some(parsed) = font_family_from_components(value) {
                    family = Some(parsed);
                } else {
                    sink.push_kind(CssErrorKind::InvalidValue, span);
                }
            }
            "src" => {
                sources.extend(parse_font_sources(value));
            }
            "font-weight" => {
                let text = value
                    .iter()
                    .filter_map(|value| match value {
                        ComponentValue::Token(TokenKind::Ident(word)) => Some(word.clone()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                if !text.is_empty() {
                    font_weight = Some(text.to_ascii_lowercase());
                }
            }
            "font-style" => {
                let text = value
                    .iter()
                    .filter_map(|value| match value {
                        ComponentValue::Token(TokenKind::Ident(word)) => Some(word.clone()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                if !text.is_empty() {
                    font_style = Some(text.to_ascii_lowercase());
                }
            }
            "unicode-range"
            | "font-display"
            | "font-stretch"
            | "font-feature-settings"
            | "font-variation-settings" => {}
            _ => sink.push_kind(CssErrorKind::InvalidValue, span),
        }
    }
    let Some(family) = family else {
        sink.push_kind(CssErrorKind::InvalidValue, span);
        return None;
    };
    if sources.is_empty() {
        sink.push_kind(CssErrorKind::InvalidValue, span);
        return None;
    }
    Some(FontFaceRule {
        family,
        sources,
        font_weight,
        font_style,
        span,
    })
}

#[allow(clippy::too_many_arguments)]
fn process_at_rule_parts(
    name: &str,
    prelude: &[ComponentValue],
    block: Option<&[ComponentValue]>,
    span: ByteSpan,
    media_stack: &mut Vec<MediaQueryList>,
    rules: &mut Vec<StyleRule>,
    imports: &mut Vec<StyleImport>,
    font_faces: &mut Vec<FontFaceRule>,
    sink: &mut DiagnosticSink,
) {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "media" => {
            let Some(block) = block else {
                sink.push_kind(CssErrorKind::InvalidMediaQuery, span);
                return;
            };
            match parse_media_query_list(prelude) {
                Ok(query) => {
                    media_stack.push(query);
                    process_rule_components(
                        block,
                        span,
                        media_stack,
                        rules,
                        imports,
                        font_faces,
                        sink,
                    );
                    media_stack.pop();
                }
                Err(kind) => sink.push_kind(kind, span),
            }
        }
        "import" => {
            if block.is_some() {
                sink.push_kind(CssErrorKind::Invalid, span);
                return;
            }
            match parse_import_prelude(prelude) {
                Some((href, media)) => imports.push(StyleImport { href, media, span }),
                None => sink.push_kind(CssErrorKind::Invalid, span),
            }
        }
        "font-face" => {
            let Some(block) = block else {
                sink.push_kind(CssErrorKind::Invalid, span);
                return;
            };
            if let Some(rule) = parse_font_face_block(block, span, sink) {
                font_faces.push(rule);
            }
        }
        "charset" | "namespace" | "supports" | "keyframes" | "-webkit-keyframes" | "layer"
        | "container" | "scope" => {
            sink.push_kind(CssErrorKind::UnsupportedAtRule, span);
        }
        _ => sink.push_kind(CssErrorKind::UnsupportedAtRule, span),
    }
}

#[allow(clippy::too_many_arguments)]
fn process_rule_components(
    components: &[ComponentValue],
    base_span: ByteSpan,
    media_stack: &mut Vec<MediaQueryList>,
    rules: &mut Vec<StyleRule>,
    imports: &mut Vec<StyleImport>,
    font_faces: &mut Vec<FontFaceRule>,
    sink: &mut DiagnosticSink,
) {
    let mut index = 0usize;
    while index < components.len() {
        match &components[index] {
            ComponentValue::Token(TokenKind::Whitespace | TokenKind::Cdo | TokenKind::Cdc) => {
                index += 1;
            }
            ComponentValue::Token(TokenKind::Semicolon) => {
                sink.push_kind(CssErrorKind::Invalid, base_span);
                index += 1;
            }
            ComponentValue::Token(TokenKind::AtKeyword(name)) => {
                let name = name.clone();
                index += 1;
                let prelude_start = index;
                let mut block: Option<&[ComponentValue]> = None;
                let mut ended_by_semicolon = false;
                while index < components.len() {
                    match &components[index] {
                        ComponentValue::Block {
                            kind: BlockKind::Curly,
                            values,
                        } => {
                            block = Some(values);
                            index += 1;
                            break;
                        }
                        ComponentValue::Token(TokenKind::Semicolon) => {
                            index += 1;
                            ended_by_semicolon = true;
                            break;
                        }
                        _ => index += 1,
                    }
                }
                let prelude_end = if block.is_some() || ended_by_semicolon {
                    index - 1
                } else {
                    index
                };
                process_at_rule_parts(
                    &name,
                    &components[prelude_start..prelude_end],
                    block,
                    base_span,
                    media_stack,
                    rules,
                    imports,
                    font_faces,
                    sink,
                );
            }
            _ => {
                let prelude_start = index;
                let mut block: Option<&[ComponentValue]> = None;
                while index < components.len() {
                    if let ComponentValue::Block {
                        kind: BlockKind::Curly,
                        values,
                    } = &components[index]
                    {
                        block = Some(values);
                        index += 1;
                        break;
                    }
                    index += 1;
                }
                let Some(block) = block else {
                    sink.push_kind(CssErrorKind::Invalid, base_span);
                    break;
                };
                let prelude = &components[prelude_start..index - 1];
                match parse_selector_list_from_components(prelude, base_span) {
                    Ok(selectors) => {
                        let declarations =
                            parse_declarations_from_components(block, base_span, sink);
                        rules.push(StyleRule {
                            selectors,
                            declarations,
                            media: media_stack.clone(),
                            span: base_span,
                        });
                    }
                    Err(error) => {
                        sink.push(CssDiagnostic::new(error.kind, base_span));
                    }
                }
            }
        }
    }
}

/// Parses a stylesheet with the given origin. `@media` rules are flattened
/// into style rules carrying media conditions. Other at-rules are skipped with
/// an `UnsupportedAtRule` diagnostic.
#[must_use]
pub fn parse_stylesheet(input: &str, origin: Origin) -> Stylesheet {
    let syntax = parse_css(input);
    let mut sink = DiagnosticSink::new(DEFAULT_MAX_DIAGNOSTICS);
    for diagnostic in &syntax.diagnostics {
        sink.push(*diagnostic);
    }
    sink.dropped = sink.dropped.saturating_add(syntax.dropped_diagnostics);
    let mut rules = Vec::new();
    let mut imports = Vec::new();
    let mut font_faces = Vec::new();
    let mut media_stack = Vec::new();
    for entry in syntax.entries {
        let RuleListEntry::Rule(rule) = entry else {
            continue;
        };
        match rule {
            Rule::Qualified(rule) => {
                match parse_selector_list_from_components(&rule.prelude, rule.span) {
                    Ok(selectors) => {
                        let declarations =
                            parse_declarations_from_components(&rule.block, rule.span, &mut sink);
                        rules.push(StyleRule {
                            selectors,
                            declarations,
                            media: Vec::new(),
                            span: rule.span,
                        });
                    }
                    Err(error) => {
                        sink.push(CssDiagnostic::new(error.kind, rule.span));
                    }
                }
            }
            Rule::At(at_rule) => {
                process_at_rule_parts(
                    &at_rule.name,
                    &at_rule.prelude,
                    at_rule.block.as_deref(),
                    at_rule.span,
                    &mut media_stack,
                    &mut rules,
                    &mut imports,
                    &mut font_faces,
                    &mut sink,
                );
            }
        }
    }
    Stylesheet {
        origin,
        rules,
        imports,
        font_faces,
        diagnostics: sink.diagnostics,
        dropped_diagnostics: sink.dropped,
    }
}

/// Parses an inline `style` attribute value.
#[must_use]
pub fn parse_inline_style(input: &str) -> InlineStyle {
    let parsed = parse_component_value_list(input);
    let span = ByteSpan::new(0, input.len());
    let mut sink = DiagnosticSink::new(DEFAULT_MAX_DIAGNOSTICS);
    for diagnostic in &parsed.diagnostics {
        sink.push(*diagnostic);
    }
    let declarations = parse_declarations_from_components(&parsed.values, span, &mut sink);
    InlineStyle {
        declarations,
        diagnostics: sink.diagnostics,
        dropped_diagnostics: sink.dropped,
    }
}

/// Minimal documented user-agent stylesheet. It is not applied automatically;
/// callers may include it in the stylesheet slice with `Origin::UserAgent`.
pub const DEFAULT_USER_AGENT_CSS: &str = "\
html, body, div, p, h1, h2, h3, h4, h5, h6, ul, ol, li, section, article, header, footer, main, nav, aside, pre, blockquote, form, fieldset, figure, figcaption, table, tr, tbody, thead, tfoot, center { display: block; }
td, th { display: inline-block; }
table, tr, td, th { text-align: start; }
center { text-align: center; }
head, style, script, title, meta, link, noscript { display: none; }
html { font-family: \"Space Grotesk\", sans-serif; }
body { margin: 8px; }
code, pre, kbd, samp { font-family: \"JetBrains Mono\", monospace; }
h1 { font-size: 2em; font-weight: bold; }
h2 { font-size: 1.5em; font-weight: bold; }
h3 { font-size: 1.17em; font-weight: bold; }
h4 { font-weight: bold; }
h5 { font-size: 0.83em; font-weight: bold; }
h6 { font-size: 0.67em; font-weight: bold; }
strong, b { font-weight: bold; }
em, i { font-style: italic; }
img { max-width: 100%; height: auto; }
";

/// Parses the optional default user-agent stylesheet.
#[must_use]
pub fn default_user_agent_stylesheet() -> Stylesheet {
    parse_stylesheet(DEFAULT_USER_AGENT_CSS, Origin::UserAgent)
}
