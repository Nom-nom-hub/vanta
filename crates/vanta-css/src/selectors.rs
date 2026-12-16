use std::collections::HashSet;
use std::fmt;

use vanta_core::ByteSpan;
use vanta_dom::{Document, ElementData, Namespace, NodeData, NodeId};

use crate::an_plus_b::{AnPlusB, parse_an_plus_b};
use crate::ast::{BlockKind, ComponentValue};
use crate::errors::CssErrorKind;
use crate::parser::parse_component_value_list;
use crate::tokenizer::TokenKind;

/// Maximum selector nesting depth accepted by the parser.
pub const DEFAULT_MAX_SELECTOR_DEPTH: usize = 32;
/// Default maximum compound checks per selector match.
pub const DEFAULT_MAX_MATCH_VISITS: usize = 1_000_000;

/// A parsed selector list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectorList {
    /// Complex selectors in source order.
    pub selectors: Vec<ComplexSelector>,
}

impl SelectorList {
    /// Parses a selector list from selector text. The entire list is rejected
    /// when any selector is invalid (forgiving parsing is only used inside
    /// `:is()` and `:where()`).
    pub fn parse(input: &str) -> Result<Self, SelectorParseError> {
        parse_selector_list(input)
    }

    /// Concatenates all selectors' specializations in list order.
    #[must_use]
    pub fn specificity(&self) -> Vec<Specificity> {
        self.selectors
            .iter()
            .map(ComplexSelector::specificity)
            .collect()
    }
}

/// Parses a strict selector list.
pub fn parse_selector_list(input: &str) -> Result<SelectorList, SelectorParseError> {
    let span = ByteSpan::new(0, input.len());
    let parsed = parse_component_value_list(input);
    if let Some(diagnostic) = parsed.diagnostics.first() {
        return Err(SelectorParseError::new(diagnostic.kind, span));
    }
    parse_selector_list_components(&parsed.values, span, 0, false, DEFAULT_MAX_SELECTOR_DEPTH)
}

/// Parses a strict selector list from already-parsed component values.
pub fn parse_selector_list_from_components(
    values: &[ComponentValue],
    span: ByteSpan,
) -> Result<SelectorList, SelectorParseError> {
    parse_selector_list_components(values, span, 0, false, DEFAULT_MAX_SELECTOR_DEPTH)
}

/// Parses a single complex selector with no top-level comma.
pub fn parse_selector(input: &str) -> Result<ComplexSelector, SelectorParseError> {
    let span = ByteSpan::new(0, input.len());
    let parsed = parse_component_value_list(input);
    if let Some(diagnostic) = parsed.diagnostics.first() {
        return Err(SelectorParseError::new(diagnostic.kind, span));
    }
    if top_level_contains_comma(&parsed.values) {
        return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
    }
    parse_complex_selector(&parsed.values, span, 0, DEFAULT_MAX_SELECTOR_DEPTH)
}

/// A complex selector: compound selectors joined by combinators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComplexSelector {
    /// Compound selectors in source order.
    pub compounds: Vec<CompoundSelector>,
    /// Combinators between adjacent compounds (`len + 1 == compounds.len()`).
    pub combinators: Vec<Combinator>,
}

impl ComplexSelector {
    /// Computes Selectors Level 4 specificity.
    #[must_use]
    pub fn specificity(&self) -> Specificity {
        let mut total = Specificity::default();
        for compound in &self.compounds {
            total.add_assign(compound.specificity());
        }
        total
    }
}

/// Combinator between compound selectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Combinator {
    /// Whitespace (`A B`).
    Descendant,
    /// `>`.
    Child,
    /// `+`.
    NextSibling,
    /// `~`.
    SubsequentSibling,
}

/// A compound selector: one optional type/universal selector plus subclasses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompoundSelector {
    /// Simple selectors in source order.
    pub simple: Vec<SimpleSelector>,
}

impl CompoundSelector {
    /// Computes specificity for this compound.
    #[must_use]
    pub fn specificity(&self) -> Specificity {
        let mut total = Specificity::default();
        for simple in &self.simple {
            simple.add_specificity(&mut total);
        }
        total
    }
}

/// A simple selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimpleSelector {
    /// Element type selector.
    Type(String),
    /// Universal selector `*`.
    Universal,
    /// Class selector `.name`.
    Class(String),
    /// ID selector `#id`.
    Id(String),
    /// Attribute selector `[name op value flag]`.
    Attribute(AttributeSelector),
    /// Pseudo-class.
    PseudoClass(PseudoClass),
}

impl SimpleSelector {
    fn add_specificity(&self, out: &mut Specificity) {
        match self {
            Self::Type(_) => out.elements = out.elements.saturating_add(1),
            Self::Universal => {}
            Self::Class(_) | Self::Id(_) | Self::Attribute(_) => {
                if matches!(self, Self::Id(_)) {
                    out.ids = out.ids.saturating_add(1);
                } else {
                    out.classes = out.classes.saturating_add(1);
                }
            }
            Self::PseudoClass(pseudo) => match pseudo {
                PseudoClass::Where(_) => {}
                PseudoClass::Is(list) | PseudoClass::Not(list) => {
                    let best = list
                        .selectors
                        .iter()
                        .map(ComplexSelector::specificity)
                        .max()
                        .unwrap_or_default();
                    out.add_assign(best);
                }
                _ => out.classes = out.classes.saturating_add(1),
            },
        }
    }
}

/// Attribute selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeSelector {
    /// Attribute local name.
    pub name: String,
    /// Operator; `None` means attribute presence.
    pub operator: Option<AttributeOperator>,
    /// Expected value (empty for presence).
    pub value: String,
    /// Case-sensitivity flag.
    pub case: AttributeCase,
}

/// Attribute selector operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttributeOperator {
    /// `=`.
    Equals,
    /// `~=`.
    Includes,
    /// `|=`.
    Dash,
    /// `^=`.
    Prefix,
    /// `$=`.
    Suffix,
    /// `*=`.
    Substring,
}

/// Attribute value case sensitivity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttributeCase {
    /// Default: case-sensitive in this engine.
    Default,
    /// Explicit `i` flag.
    AsciiInsensitive,
    /// Explicit `s` flag.
    Sensitive,
}

/// Pseudo-class supported by this engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PseudoClass {
    /// `:hover` (caller-supplied state).
    Hover,
    /// `:focus` (caller-supplied state).
    Focus,
    /// `:active` (caller-supplied state).
    Active,
    /// `:visited` (caller-supplied state).
    Visited,
    /// `:root`.
    Root,
    /// `:empty`.
    Empty,
    /// `:first-child`.
    FirstChild,
    /// `:last-child`.
    LastChild,
    /// `:only-child`.
    OnlyChild,
    /// `:nth-child(An+B)`.
    NthChild(AnPlusB),
    /// `:nth-last-child(An+B)`.
    NthLastChild(AnPlusB),
    /// `:first-of-type`.
    FirstOfType,
    /// `:last-of-type`.
    LastOfType,
    /// `:only-of-type`.
    OnlyOfType,
    /// `:nth-of-type(An+B)`.
    NthOfType(AnPlusB),
    /// `:nth-last-of-type(An+B)`.
    NthLastOfType(AnPlusB),
    /// `:disabled` (HTML form controls with own `disabled` attribute).
    Disabled,
    /// `:enabled` (HTML form controls without own `disabled` attribute).
    Enabled,
    /// `:checked` (HTML input `checked` / option `selected` attribute).
    Checked,
    /// `:link` (unvisited HTML hyperlink with href).
    Link,
    /// `:any-link` (HTML hyperlink with href).
    AnyLink,
    /// `:not(...)`.
    Not(SelectorList),
    /// `:is(...)`.
    Is(SelectorList),
    /// `:where(...)`.
    Where(SelectorList),
}

/// Selector specificity `(id, class, type)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct Specificity {
    /// ID selector count.
    pub ids: u32,
    /// Class, attribute, and pseudo-class count.
    pub classes: u32,
    /// Type and pseudo-element count.
    pub elements: u32,
}

impl Specificity {
    /// Creates a specificity triple.
    #[must_use]
    pub const fn new(ids: u32, classes: u32, elements: u32) -> Self {
        Self {
            ids,
            classes,
            elements,
        }
    }

    fn add_assign(&mut self, other: Self) {
        self.ids = self.ids.saturating_add(other.ids);
        self.classes = self.classes.saturating_add(other.classes);
        self.elements = self.elements.saturating_add(other.elements);
    }
}

impl fmt::Display for Specificity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {}, {})", self.ids, self.classes, self.elements)
    }
}

/// Selector parse failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectorParseError {
    /// Error category.
    pub kind: CssErrorKind,
    /// Input span.
    pub span: ByteSpan,
}

impl SelectorParseError {
    const fn new(kind: CssErrorKind, span: ByteSpan) -> Self {
        Self { kind, span }
    }
}

impl fmt::Display for SelectorParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at bytes {}..{}",
            self.kind.code(),
            self.span.start(),
            self.span.end()
        )
    }
}

impl std::error::Error for SelectorParseError {}

fn top_level_contains_comma(values: &[ComponentValue]) -> bool {
    values
        .iter()
        .any(|value| matches!(value, ComponentValue::Token(TokenKind::Comma)))
}

fn parse_selector_list_components(
    values: &[ComponentValue],
    span: ByteSpan,
    depth: usize,
    forgiving: bool,
    max_depth: usize,
) -> Result<SelectorList, SelectorParseError> {
    if depth >= max_depth {
        return Err(SelectorParseError::new(CssErrorKind::LimitExceeded, span));
    }
    let mut selectors = Vec::new();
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
        if trim_whitespace(segment).is_empty() {
            if forgiving {
                continue;
            }
            return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
        }
        match parse_complex_selector(segment, span, depth, max_depth) {
            Ok(selector) => selectors.push(selector),
            Err(error) => {
                if !forgiving || error.kind == CssErrorKind::LimitExceeded {
                    return Err(error);
                }
            }
        }
    }
    Ok(SelectorList { selectors })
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

fn parse_complex_selector(
    input: &[ComponentValue],
    span: ByteSpan,
    depth: usize,
    max_depth: usize,
) -> Result<ComplexSelector, SelectorParseError> {
    let values = trim_whitespace(input);
    if values.is_empty() {
        return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
    }
    let mut compounds = Vec::new();
    let mut combinators = Vec::new();
    let mut pos = 0usize;
    loop {
        let (compound, next) = parse_compound_selector(values, pos, span, depth, max_depth)?;
        compounds.push(compound);
        pos = next;
        let mut saw_whitespace = false;
        while pos < values.len() && values[pos].is_whitespace() {
            saw_whitespace = true;
            pos += 1;
        }
        if pos >= values.len() {
            break;
        }
        let combinator = match &values[pos] {
            ComponentValue::Token(TokenKind::Delim('>')) => {
                pos += 1;
                Combinator::Child
            }
            ComponentValue::Token(TokenKind::Delim('+')) => {
                pos += 1;
                Combinator::NextSibling
            }
            ComponentValue::Token(TokenKind::Delim('~')) => {
                pos += 1;
                Combinator::SubsequentSibling
            }
            ComponentValue::Token(TokenKind::Column) => {
                return Err(SelectorParseError::new(
                    CssErrorKind::UnsupportedSelector,
                    span,
                ));
            }
            _ if saw_whitespace => Combinator::Descendant,
            _ => return Err(SelectorParseError::new(CssErrorKind::Invalid, span)),
        };
        if !matches!(
            values.get(pos),
            Some(value) if value.is_whitespace()
        ) && matches!(
            combinator,
            Combinator::Child | Combinator::NextSibling | Combinator::SubsequentSibling
        ) {
            // No whitespace after explicit combinator is fine.
        }
        while pos < values.len() && values[pos].is_whitespace() {
            pos += 1;
        }
        if pos >= values.len() {
            return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
        }
        combinators.push(combinator);
    }
    Ok(ComplexSelector {
        compounds,
        combinators,
    })
}

fn parse_compound_selector(
    values: &[ComponentValue],
    mut pos: usize,
    span: ByteSpan,
    depth: usize,
    max_depth: usize,
) -> Result<(CompoundSelector, usize), SelectorParseError> {
    let mut simple = Vec::new();
    let mut has_type = false;
    if let Some(value) = values.get(pos) {
        match value {
            ComponentValue::Token(TokenKind::Ident(name)) => {
                simple.push(SimpleSelector::Type(name.clone()));
                has_type = true;
                pos += 1;
            }
            ComponentValue::Token(TokenKind::Delim('*')) => {
                simple.push(SimpleSelector::Universal);
                has_type = true;
                pos += 1;
            }
            _ => {}
        }
    }
    while let Some(value) = values.get(pos) {
        match value {
            ComponentValue::Token(TokenKind::Whitespace)
            | ComponentValue::Token(TokenKind::Delim('>' | '+' | '~'))
            | ComponentValue::Token(TokenKind::Comma) => break,
            ComponentValue::Token(TokenKind::Delim('.')) => {
                let Some(ComponentValue::Token(TokenKind::Ident(name))) = values.get(pos + 1)
                else {
                    return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
                };
                simple.push(SimpleSelector::Class(name.clone()));
                pos += 2;
            }
            ComponentValue::Token(TokenKind::Hash { value, id }) => {
                if !id {
                    return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
                }
                simple.push(SimpleSelector::Id(value.clone()));
                pos += 1;
            }
            ComponentValue::Block {
                kind: BlockKind::Square,
                values: attribute_values,
            } => {
                let attribute = parse_attribute_selector(attribute_values, span)?;
                simple.push(SimpleSelector::Attribute(attribute));
                pos += 1;
            }
            ComponentValue::Token(TokenKind::Colon) => {
                if matches!(
                    values.get(pos + 1),
                    Some(ComponentValue::Token(TokenKind::Colon))
                ) {
                    return Err(SelectorParseError::new(
                        CssErrorKind::UnsupportedSelector,
                        span,
                    ));
                }
                let Some(next) = values.get(pos + 1) else {
                    return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
                };
                match next {
                    ComponentValue::Token(TokenKind::Ident(name)) => {
                        simple.push(SimpleSelector::PseudoClass(parse_simple_pseudo_class(
                            name, span,
                        )?));
                        pos += 2;
                    }
                    ComponentValue::Function {
                        name,
                        values: arguments,
                    } => {
                        simple.push(SimpleSelector::PseudoClass(parse_function_pseudo_class(
                            name, arguments, span, depth, max_depth,
                        )?));
                        pos += 2;
                    }
                    _ => return Err(SelectorParseError::new(CssErrorKind::Invalid, span)),
                }
            }
            ComponentValue::Token(TokenKind::Ident(_))
            | ComponentValue::Token(TokenKind::Delim('*'))
                if !has_type =>
            {
                return Err(SelectorParseError::new(
                    CssErrorKind::UnsupportedSelector,
                    span,
                ));
            }
            _ => break,
        }
    }
    if simple.is_empty() {
        return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
    }
    if let Some(value) = values.get(pos)
        && !matches!(
            value,
            ComponentValue::Token(
                TokenKind::Whitespace | TokenKind::Delim('>' | '+' | '~') | TokenKind::Comma
            )
        )
    {
        return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
    }
    Ok((CompoundSelector { simple }, pos))
}

fn parse_attribute_selector(
    input: &[ComponentValue],
    span: ByteSpan,
) -> Result<AttributeSelector, SelectorParseError> {
    let values = trim_whitespace(input);
    let mut pos = 0usize;
    let name = match values.get(pos) {
        Some(ComponentValue::Token(TokenKind::Ident(name))) => {
            pos += 1;
            name.clone()
        }
        _ => return Err(SelectorParseError::new(CssErrorKind::Invalid, span)),
    };
    skip_whitespace(values, &mut pos);
    if pos >= values.len() {
        return Ok(AttributeSelector {
            name,
            operator: None,
            value: String::new(),
            case: AttributeCase::Default,
        });
    }
    let operator = match values.get(pos) {
        Some(ComponentValue::Token(TokenKind::Delim('='))) => AttributeOperator::Equals,
        Some(ComponentValue::Token(TokenKind::IncludeMatch)) => AttributeOperator::Includes,
        Some(ComponentValue::Token(TokenKind::DashMatch)) => AttributeOperator::Dash,
        Some(ComponentValue::Token(TokenKind::PrefixMatch)) => AttributeOperator::Prefix,
        Some(ComponentValue::Token(TokenKind::SuffixMatch)) => AttributeOperator::Suffix,
        Some(ComponentValue::Token(TokenKind::SubstringMatch)) => AttributeOperator::Substring,
        _ => return Err(SelectorParseError::new(CssErrorKind::Invalid, span)),
    };
    pos += 1;
    skip_whitespace(values, &mut pos);
    let value = match values.get(pos) {
        Some(ComponentValue::Token(TokenKind::Ident(value))) => value.clone(),
        Some(ComponentValue::Token(TokenKind::String(value))) => value.clone(),
        _ => return Err(SelectorParseError::new(CssErrorKind::Invalid, span)),
    };
    pos += 1;
    skip_whitespace(values, &mut pos);
    let mut case = AttributeCase::Default;
    if pos < values.len() {
        let Some(ComponentValue::Token(TokenKind::Ident(flag))) = values.get(pos) else {
            return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
        };
        if flag.eq_ignore_ascii_case("i") {
            case = AttributeCase::AsciiInsensitive;
        } else if flag.eq_ignore_ascii_case("s") {
            case = AttributeCase::Sensitive;
        } else {
            return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
        }
        pos += 1;
        skip_whitespace(values, &mut pos);
    }
    if pos != values.len() {
        return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
    }
    Ok(AttributeSelector {
        name,
        operator: Some(operator),
        value,
        case,
    })
}

fn skip_whitespace(values: &[ComponentValue], pos: &mut usize) {
    while values.get(*pos).is_some_and(ComponentValue::is_whitespace) {
        *pos += 1;
    }
}

fn parse_simple_pseudo_class(
    name: &str,
    span: ByteSpan,
) -> Result<PseudoClass, SelectorParseError> {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "hover" => Ok(PseudoClass::Hover),
        "focus" => Ok(PseudoClass::Focus),
        "active" => Ok(PseudoClass::Active),
        "visited" => Ok(PseudoClass::Visited),
        "root" => Ok(PseudoClass::Root),
        "empty" => Ok(PseudoClass::Empty),
        "first-child" => Ok(PseudoClass::FirstChild),
        "last-child" => Ok(PseudoClass::LastChild),
        "only-child" => Ok(PseudoClass::OnlyChild),
        "first-of-type" => Ok(PseudoClass::FirstOfType),
        "last-of-type" => Ok(PseudoClass::LastOfType),
        "only-of-type" => Ok(PseudoClass::OnlyOfType),
        "disabled" => Ok(PseudoClass::Disabled),
        "enabled" => Ok(PseudoClass::Enabled),
        "checked" => Ok(PseudoClass::Checked),
        "link" => Ok(PseudoClass::Link),
        "any-link" => Ok(PseudoClass::AnyLink),
        "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" | "not" | "is"
        | "where" => Err(SelectorParseError::new(CssErrorKind::Invalid, span)),
        _ => Err(SelectorParseError::new(
            CssErrorKind::UnsupportedSelector,
            span,
        )),
    }
}

fn parse_function_pseudo_class(
    name: &str,
    arguments: &[ComponentValue],
    span: ByteSpan,
    depth: usize,
    max_depth: usize,
) -> Result<PseudoClass, SelectorParseError> {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "nth-child" => Ok(PseudoClass::NthChild(parse_nth(arguments, span)?)),
        "nth-last-child" => Ok(PseudoClass::NthLastChild(parse_nth(arguments, span)?)),
        "nth-of-type" => Ok(PseudoClass::NthOfType(parse_nth(arguments, span)?)),
        "nth-last-of-type" => Ok(PseudoClass::NthLastOfType(parse_nth(arguments, span)?)),
        "not" => {
            let list =
                parse_selector_list_components(arguments, span, depth + 1, false, max_depth)?;
            if list.selectors.is_empty() {
                return Err(SelectorParseError::new(CssErrorKind::Invalid, span));
            }
            Ok(PseudoClass::Not(list))
        }
        "is" => Ok(PseudoClass::Is(parse_selector_list_components(
            arguments,
            span,
            depth + 1,
            true,
            max_depth,
        )?)),
        "where" => Ok(PseudoClass::Where(parse_selector_list_components(
            arguments,
            span,
            depth + 1,
            true,
            max_depth,
        )?)),
        _ => Err(SelectorParseError::new(
            CssErrorKind::UnsupportedSelector,
            span,
        )),
    }
}

fn parse_nth(arguments: &[ComponentValue], span: ByteSpan) -> Result<AnPlusB, SelectorParseError> {
    parse_an_plus_b(arguments).ok_or_else(|| SelectorParseError::new(CssErrorKind::Invalid, span))
}

/// Caller-supplied dynamic pseudo-class state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchContext {
    /// `:hover` elements.
    pub hovered: HashSet<NodeId>,
    /// `:focus` elements.
    pub focused: HashSet<NodeId>,
    /// `:active` elements.
    pub active: HashSet<NodeId>,
    /// Explicit `:visited` state supplied by the caller.
    pub visited: HashSet<NodeId>,
}

impl MatchContext {
    /// Creates an empty context (no dynamic pseudo-classes match).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// Matching resource limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchOptions {
    /// Maximum compound checks before returning [`MatchError::BudgetExceeded`].
    pub max_visits: usize,
}

impl Default for MatchOptions {
    fn default() -> Self {
        Self {
            max_visits: DEFAULT_MAX_MATCH_VISITS,
        }
    }
}

/// Selector matching error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchError {
    /// Node handle belongs to another document.
    ForeignNode(NodeId),
    /// Node handle does not exist in the document.
    UnknownNode(NodeId),
    /// Matching target is not an element node.
    NotAnElement(NodeId),
    /// Match visit budget was exceeded.
    BudgetExceeded,
}

impl fmt::Display for MatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ForeignNode(id) => write!(f, "foreign node {id:?}"),
            Self::UnknownNode(id) => write!(f, "unknown node {id:?}"),
            Self::NotAnElement(id) => write!(f, "node {id:?} is not an element"),
            Self::BudgetExceeded => write!(f, "selector match budget exceeded"),
        }
    }
}

impl std::error::Error for MatchError {}

struct MatchState {
    visits: usize,
    max_visits: usize,
}

/// Matches a complex selector against an element in a DOM document.
pub fn matches_selector(
    document: &Document,
    element: NodeId,
    selector: &ComplexSelector,
    context: &MatchContext,
) -> Result<bool, MatchError> {
    matches_selector_with_options(
        document,
        element,
        selector,
        context,
        &MatchOptions::default(),
    )
}

/// Matches a complex selector with explicit resource limits.
pub fn matches_selector_with_options(
    document: &Document,
    element: NodeId,
    selector: &ComplexSelector,
    context: &MatchContext,
    options: &MatchOptions,
) -> Result<bool, MatchError> {
    ensure_element(document, element)?;
    let mut state = MatchState {
        visits: 0,
        max_visits: options.max_visits,
    };
    match_complex(
        document,
        element,
        selector,
        selector.compounds.len().saturating_sub(1),
        context,
        &mut state,
    )
}

/// Matches a selector list: true when any complex selector matches.
pub fn matches_selector_list(
    document: &Document,
    element: NodeId,
    list: &SelectorList,
    context: &MatchContext,
) -> Result<bool, MatchError> {
    matches_selector_list_with_options(document, element, list, context, &MatchOptions::default())
}

/// Matches a selector list with explicit resource limits.
pub fn matches_selector_list_with_options(
    document: &Document,
    element: NodeId,
    list: &SelectorList,
    context: &MatchContext,
    options: &MatchOptions,
) -> Result<bool, MatchError> {
    ensure_element(document, element)?;
    let mut state = MatchState {
        visits: 0,
        max_visits: options.max_visits,
    };
    for selector in &list.selectors {
        if selector.compounds.is_empty() {
            continue;
        }
        if match_complex(
            document,
            element,
            selector,
            selector.compounds.len() - 1,
            context,
            &mut state,
        )? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn ensure_element(document: &Document, element: NodeId) -> Result<(), MatchError> {
    if element.document_id() != document.document_id() {
        return Err(MatchError::ForeignNode(element));
    }
    if document.node(element).is_none() {
        return Err(MatchError::UnknownNode(element));
    }
    if document.element(element).is_none() {
        return Err(MatchError::NotAnElement(element));
    }
    Ok(())
}

fn match_complex(
    document: &Document,
    element: NodeId,
    selector: &ComplexSelector,
    index: usize,
    context: &MatchContext,
    state: &mut MatchState,
) -> Result<bool, MatchError> {
    if index >= selector.compounds.len() {
        return Ok(true);
    }
    if !match_compound(
        document,
        element,
        &selector.compounds[index],
        context,
        state,
    )? {
        return Ok(false);
    }
    if index == 0 {
        return Ok(true);
    }
    match selector.combinators[index - 1] {
        Combinator::Child => {
            let Some(parent) = document.parent(element) else {
                return Ok(false);
            };
            if document.element(parent).is_some() {
                match_complex(document, parent, selector, index - 1, context, state)
            } else {
                Ok(false)
            }
        }
        Combinator::Descendant => {
            for ancestor in document.ancestors(element) {
                if document.element(ancestor).is_none() {
                    continue;
                }
                if match_complex(document, ancestor, selector, index - 1, context, state)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Combinator::NextSibling => {
            let Some(sibling) = previous_element_sibling(document, element) else {
                return Ok(false);
            };
            match_complex(document, sibling, selector, index - 1, context, state)
        }
        Combinator::SubsequentSibling => {
            for sibling in document.preceding_siblings(element) {
                if document.element(sibling).is_none() {
                    continue;
                }
                if match_complex(document, sibling, selector, index - 1, context, state)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

fn previous_element_sibling(document: &Document, element: NodeId) -> Option<NodeId> {
    let mut current = document.previous_sibling(element);
    while let Some(node) = current {
        if document.element(node).is_some() {
            return Some(node);
        }
        current = document.previous_sibling(node);
    }
    None
}

fn match_compound(
    document: &Document,
    element: NodeId,
    compound: &CompoundSelector,
    context: &MatchContext,
    state: &mut MatchState,
) -> Result<bool, MatchError> {
    state.visits = state.visits.saturating_add(1);
    if state.visits > state.max_visits {
        return Err(MatchError::BudgetExceeded);
    }
    let Some(data) = document.element(element) else {
        return Ok(false);
    };
    for simple in &compound.simple {
        if !match_simple(document, element, data, simple, context, state)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn match_simple(
    document: &Document,
    element: NodeId,
    data: &ElementData,
    simple: &SimpleSelector,
    context: &MatchContext,
    state: &mut MatchState,
) -> Result<bool, MatchError> {
    match simple {
        SimpleSelector::Universal => Ok(true),
        SimpleSelector::Type(name) => Ok(match data.namespace() {
            Namespace::Html => data.local_name().eq_ignore_ascii_case(name),
            _ => data.local_name() == name,
        }),
        SimpleSelector::Class(name) => Ok(data
            .attribute("class")
            .is_some_and(|value| value.split_ascii_whitespace().any(|class| class == name))),
        SimpleSelector::Id(name) => Ok(data.attribute("id").is_some_and(|value| value == name)),
        SimpleSelector::Attribute(attribute) => Ok(match_attribute(data, attribute)),
        SimpleSelector::PseudoClass(pseudo) => {
            match_pseudo(document, element, data, pseudo, context, state)
        }
    }
}

fn match_attribute(data: &ElementData, selector: &AttributeSelector) -> bool {
    let attr_name = selector.name.to_ascii_lowercase();
    let value = if data.namespace() == Namespace::Html {
        data.attributes()
            .iter()
            .find(|attribute| {
                attribute.prefix().is_none()
                    && attribute.namespace().is_none()
                    && attribute.name().eq_ignore_ascii_case(&attr_name)
            })
            .map(|attribute| attribute.value())
    } else {
        data.attributes()
            .iter()
            .find(|attribute| {
                attribute.prefix().is_none()
                    && attribute.namespace().is_none()
                    && attribute.name() == selector.name
            })
            .map(|attribute| attribute.value())
    };
    let Some(value) = value else {
        return false;
    };
    let Some(operator) = selector.operator else {
        return true;
    };
    let ignore_case = matches!(selector.case, AttributeCase::AsciiInsensitive);
    let expected = if ignore_case {
        selector.value.to_ascii_lowercase()
    } else {
        selector.value.clone()
    };
    let actual = if ignore_case {
        value.to_ascii_lowercase()
    } else {
        value.to_string()
    };
    match operator {
        AttributeOperator::Equals => actual == expected,
        AttributeOperator::Includes => {
            !expected.is_empty() && actual.split_ascii_whitespace().any(|word| word == expected)
        }
        AttributeOperator::Dash => {
            actual == expected || actual.starts_with(&format!("{expected}-"))
        }
        AttributeOperator::Prefix => !expected.is_empty() && actual.starts_with(&expected),
        AttributeOperator::Suffix => !expected.is_empty() && actual.ends_with(&expected),
        AttributeOperator::Substring => !expected.is_empty() && actual.contains(&expected),
    }
}

fn match_pseudo(
    document: &Document,
    element: NodeId,
    data: &ElementData,
    pseudo: &PseudoClass,
    context: &MatchContext,
    state: &mut MatchState,
) -> Result<bool, MatchError> {
    match pseudo {
        PseudoClass::Hover => Ok(context.hovered.contains(&element)),
        PseudoClass::Focus => Ok(context.focused.contains(&element)),
        PseudoClass::Active => Ok(context.active.contains(&element)),
        PseudoClass::Visited => Ok(context.visited.contains(&element)),
        PseudoClass::Root => Ok(document.parent(element) == Some(document.root())),
        PseudoClass::Empty => Ok(document.children(element).all(|child| {
            match document.node(child).map(|node| node.data()) {
                Some(NodeData::Element(_)) => false,
                Some(NodeData::Text(text)) => text.is_empty(),
                _ => true,
            }
        })),
        PseudoClass::FirstChild => Ok(is_first_element_child(document, element)),
        PseudoClass::LastChild => Ok(is_last_element_child(document, element)),
        PseudoClass::OnlyChild => {
            Ok(is_first_element_child(document, element)
                && is_last_element_child(document, element))
        }
        PseudoClass::NthChild(anb) => {
            Ok(nth_child_index(document, element, false).is_some_and(|index| anb.matches(index)))
        }
        PseudoClass::NthLastChild(anb) => {
            Ok(nth_child_index(document, element, true).is_some_and(|index| anb.matches(index)))
        }
        PseudoClass::FirstOfType => Ok(type_sibling_index(document, element, false) == Some(1)),
        PseudoClass::LastOfType => Ok(type_sibling_index(document, element, false)
            == Some(type_sibling_count(document, element))),
        PseudoClass::OnlyOfType => Ok(type_sibling_count(document, element) == 1
            && type_sibling_index(document, element, false) == Some(1)),
        PseudoClass::NthOfType(anb) => Ok(
            type_sibling_index(document, element, false).is_some_and(|index| anb.matches(index))
        ),
        PseudoClass::NthLastOfType(anb) => {
            Ok(type_sibling_index(document, element, true).is_some_and(|index| anb.matches(index)))
        }
        PseudoClass::Disabled => Ok(is_disabled_control(document, element, data)),
        PseudoClass::Enabled => {
            Ok(is_form_control(data) && !is_disabled_control(document, element, data))
        }
        PseudoClass::Checked => Ok(is_checked_control(data)),
        PseudoClass::Link => Ok(is_hyperlink(data) && !context.visited.contains(&element)),
        PseudoClass::AnyLink => Ok(is_hyperlink(data)),
        PseudoClass::Not(list) => {
            for selector in &list.selectors {
                if match_complex(
                    document,
                    element,
                    selector,
                    selector.compounds.len().saturating_sub(1),
                    context,
                    state,
                )? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        PseudoClass::Is(list) | PseudoClass::Where(list) => {
            for selector in &list.selectors {
                if match_complex(
                    document,
                    element,
                    selector,
                    selector.compounds.len().saturating_sub(1),
                    context,
                    state,
                )? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

fn is_first_element_child(document: &Document, element: NodeId) -> bool {
    let Some(parent) = document.parent(element) else {
        return false;
    };
    document.element_children(parent).next() == Some(element)
}

fn is_last_element_child(document: &Document, element: NodeId) -> bool {
    let Some(parent) = document.parent(element) else {
        return false;
    };
    document.element_children(parent).last() == Some(element)
}

fn nth_child_index(document: &Document, element: NodeId, from_end: bool) -> Option<i64> {
    let parent = document.parent(element)?;
    let siblings: Vec<NodeId> = document.element_children(parent).collect();
    let position = siblings.iter().position(|sibling| *sibling == element)?;
    if from_end {
        Some((siblings.len() - position) as i64)
    } else {
        Some((position + 1) as i64)
    }
}

fn same_type(a: &ElementData, b: &ElementData) -> bool {
    a.namespace() == b.namespace() && a.local_name() == b.local_name()
}

fn type_sibling_count(document: &Document, element: NodeId) -> i64 {
    let Some(parent) = document.parent(element) else {
        return 0;
    };
    let Some(data) = document.element(element) else {
        return 0;
    };
    document
        .element_children(parent)
        .filter(|sibling| {
            document
                .element(*sibling)
                .is_some_and(|other| same_type(data, other))
        })
        .count() as i64
}

fn type_sibling_index(document: &Document, element: NodeId, from_end: bool) -> Option<i64> {
    let parent = document.parent(element)?;
    let data = document.element(element)?;
    let siblings: Vec<NodeId> = document
        .element_children(parent)
        .filter(|sibling| {
            document
                .element(*sibling)
                .is_some_and(|other| same_type(data, other))
        })
        .collect();
    let position = siblings.iter().position(|sibling| *sibling == element)?;
    if from_end {
        Some((siblings.len() - position) as i64)
    } else {
        Some((position + 1) as i64)
    }
}

fn is_form_control(data: &ElementData) -> bool {
    data.namespace() == Namespace::Html
        && matches!(
            data.local_name(),
            "button" | "input" | "select" | "textarea" | "optgroup" | "option" | "fieldset"
        )
}

fn ancestor_fieldset_disabled(document: &Document, element: NodeId) -> bool {
    for ancestor in document.ancestors(element) {
        let Some(data) = document.element(ancestor) else {
            continue;
        };
        if data.namespace() == Namespace::Html
            && data.local_name() == "fieldset"
            && data.has_attribute("disabled")
        {
            return true;
        }
    }
    false
}

fn is_disabled_control(document: &Document, element: NodeId, data: &ElementData) -> bool {
    is_form_control(data)
        && (data.has_attribute("disabled") || ancestor_fieldset_disabled(document, element))
}

fn is_checked_control(data: &ElementData) -> bool {
    if data.namespace() != Namespace::Html {
        return false;
    }
    match data.local_name() {
        "input" => data.has_attribute("checked"),
        "option" => data.has_attribute("selected"),
        _ => false,
    }
}

fn is_hyperlink(data: &ElementData) -> bool {
    data.namespace() == Namespace::Html
        && matches!(data.local_name(), "a" | "area" | "link")
        && data.has_attribute("href")
}
