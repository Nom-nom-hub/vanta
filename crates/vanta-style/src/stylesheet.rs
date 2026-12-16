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

/// A parsed stylesheet with its origin and diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct Stylesheet {
    /// Origin used for cascade ordering.
    pub origin: Origin,
    /// Top-level and flattened nested-rule style rules in source order.
    pub rules: Vec<StyleRule>,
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

fn process_at_rule_parts(
    name: &str,
    prelude: &[ComponentValue],
    block: Option<&[ComponentValue]>,
    span: ByteSpan,
    media_stack: &mut Vec<MediaQueryList>,
    rules: &mut Vec<StyleRule>,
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
                    process_rule_components(block, span, media_stack, rules, sink);
                    media_stack.pop();
                }
                Err(kind) => sink.push_kind(kind, span),
            }
        }
        "charset" | "import" | "namespace" | "supports" | "font-face" | "keyframes"
        | "-webkit-keyframes" | "layer" | "container" | "scope" => {
            sink.push_kind(CssErrorKind::UnsupportedAtRule, span);
        }
        _ => sink.push_kind(CssErrorKind::UnsupportedAtRule, span),
    }
}

fn process_rule_components(
    components: &[ComponentValue],
    base_span: ByteSpan,
    media_stack: &mut Vec<MediaQueryList>,
    rules: &mut Vec<StyleRule>,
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
                    &mut sink,
                );
            }
        }
    }
    Stylesheet {
        origin,
        rules,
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
html, body, div, p, h1, h2, h3, h4, h5, h6, ul, ol, li, section, article, header, footer, main, nav, aside, pre, blockquote, form, fieldset, figure, figcaption { display: block; }
head, style, script, title, meta, link { display: none; }
body { margin: 8px; }
h1 { font-size: 2em; font-weight: bold; }
h2 { font-size: 1.5em; font-weight: bold; }
h3 { font-size: 1.17em; font-weight: bold; }
h4 { font-weight: bold; }
h5 { font-size: 0.83em; font-weight: bold; }
h6 { font-size: 0.67em; font-weight: bold; }
strong, b { font-weight: bold; }
em, i { font-style: italic; }
";

/// Parses the optional default user-agent stylesheet.
#[must_use]
pub fn default_user_agent_stylesheet() -> Stylesheet {
    parse_stylesheet(DEFAULT_USER_AGENT_CSS, Origin::UserAgent)
}
