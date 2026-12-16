use vanta_core::ByteSpan;

use crate::errors::{CssDiagnostic, CssErrorKind};
use crate::tokenizer::{TokenKind, TokenizeResult};

/// A CSS component value: a preserved token, simple block, function, or
/// explicit recovery error marker.
#[derive(Debug, Clone, PartialEq)]
pub enum ComponentValue {
    /// A preserved token.
    Token(TokenKind),
    /// A simple block with its contents.
    Block {
        /// Block delimiter kind.
        kind: BlockKind,
        /// Block component values.
        values: Vec<ComponentValue>,
    },
    /// A function token and its argument component values.
    Function {
        /// Function name.
        name: String,
        /// Argument component values.
        values: Vec<ComponentValue>,
    },
    /// A parse error kept in place during component-value recovery.
    Error(CssErrorKind),
}

/// Simple block delimiter kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
    /// `{ ... }`.
    Curly,
    /// `[ ... ]`.
    Square,
    /// `( ... )`.
    Paren,
}

impl ComponentValue {
    /// Returns the token kind when this value is a preserved token.
    #[must_use]
    pub fn as_token(&self) -> Option<&TokenKind> {
        match self {
            Self::Token(token) => Some(token),
            _ => None,
        }
    }

    /// Returns true for a whitespace token.
    #[must_use]
    pub fn is_whitespace(&self) -> bool {
        matches!(self, Self::Token(TokenKind::Whitespace))
    }

    /// Returns the identifier string when this value is an identifier token.
    #[must_use]
    pub fn as_ident(&self) -> Option<&str> {
        match self {
            Self::Token(TokenKind::Ident(value)) => Some(value),
            _ => None,
        }
    }

    /// Returns the delimiter character when this value is a delimiter token.
    #[must_use]
    pub fn as_delim(&self) -> Option<char> {
        match self {
            Self::Token(TokenKind::Delim(value)) => Some(*value),
            _ => None,
        }
    }

    /// Returns the function name and arguments when this value is a function.
    #[must_use]
    pub fn as_function(&self) -> Option<(&str, &[ComponentValue])> {
        match self {
            Self::Function { name, values } => Some((name, values)),
            _ => None,
        }
    }

    /// Returns the block kind and contents when this value is a block.
    #[must_use]
    pub fn as_block(&self) -> Option<(BlockKind, &[ComponentValue])> {
        match self {
            Self::Block { kind, values } => Some((*kind, values)),
            _ => None,
        }
    }
}

/// A qualified (style) rule with raw component values.
#[derive(Debug, Clone, PartialEq)]
pub struct QualifiedRule {
    /// Prelude before `{`.
    pub prelude: Vec<ComponentValue>,
    /// Block contents between `{` and `}` (or EOF).
    pub block: Vec<ComponentValue>,
    /// Span from the first significant token through the closing brace.
    pub span: ByteSpan,
}

/// An at-rule with raw prelude and optional block.
#[derive(Debug, Clone, PartialEq)]
pub struct AtRule {
    /// At-keyword name without `@`.
    pub name: String,
    /// Prelude component values.
    pub prelude: Vec<ComponentValue>,
    /// Optional block contents.
    pub block: Option<Vec<ComponentValue>>,
    /// Source span.
    pub span: ByteSpan,
}

/// A parsed rule.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    /// Qualified style rule.
    Qualified(QualifiedRule),
    /// At-rule.
    At(AtRule),
}

/// An entry in a rule list or stylesheet; invalid constructs remain visible.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleListEntry {
    /// A valid parsed rule.
    Rule(Rule),
    /// A discarded or invalid construct with its diagnostic.
    Invalid(CssDiagnostic),
}

/// Result of parsing a rule list or stylesheet.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleListResult {
    /// Rule entries including explicit invalid markers.
    pub entries: Vec<RuleListEntry>,
    /// Diagnostics in discovery order.
    pub diagnostics: Vec<CssDiagnostic>,
    /// Number of diagnostics discarded after the cap.
    pub dropped_diagnostics: u64,
}

impl RuleListResult {
    /// Returns parsed rules only, dropping invalid markers.
    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.entries.iter().filter_map(|entry| match entry {
            RuleListEntry::Rule(rule) => Some(rule),
            RuleListEntry::Invalid(_) => None,
        })
    }
}

/// A declaration parsed from a declaration list or style block.
#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    /// Property name as written (escapes decoded).
    pub name: String,
    /// Value component values with surrounding whitespace preserved.
    pub value: Vec<ComponentValue>,
    /// True when a trailing `!important` was removed.
    pub important: bool,
    /// Declaration source span.
    pub span: ByteSpan,
}

/// One declaration-list entry.
#[derive(Debug, Clone, PartialEq)]
pub enum DeclarationEntry {
    /// Valid declaration.
    Declaration(Declaration),
    /// At-rule (parsed structurally).
    AtRule(AtRule),
    /// Invalid construct marker.
    Invalid(CssDiagnostic),
}

/// Result of parsing a declaration list.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclarationListResult {
    /// Entries including invalid markers.
    pub entries: Vec<DeclarationEntry>,
    /// Diagnostics in discovery order.
    pub diagnostics: Vec<CssDiagnostic>,
    /// Dropped diagnostics count.
    pub dropped_diagnostics: u64,
}

/// One block-contents entry.
#[derive(Debug, Clone, PartialEq)]
pub enum BlockEntry {
    /// Valid declaration.
    Declaration(Declaration),
    /// At-rule.
    AtRule(AtRule),
    /// Qualified rule allowed inside a style block by block-contents parsing.
    QualifiedRule(QualifiedRule),
    /// Invalid construct marker.
    Invalid(CssDiagnostic),
}

/// Result of parsing block contents.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockContentsResult {
    /// Entries including invalid markers.
    pub entries: Vec<BlockEntry>,
    /// Diagnostics in discovery order.
    pub diagnostics: Vec<CssDiagnostic>,
    /// Dropped diagnostics count.
    pub dropped_diagnostics: u64,
}

/// Result of parsing one component value.
#[derive(Debug, Clone, PartialEq)]
pub enum OneComponentValue {
    /// The single component value.
    Value(ComponentValue),
    /// Empty or extra input error.
    Error(CssDiagnostic),
}

/// Result of parsing a component value list.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentListResult {
    /// Component values including explicit error markers.
    pub values: Vec<ComponentValue>,
    /// Diagnostics in discovery order.
    pub diagnostics: Vec<CssDiagnostic>,
    /// Dropped diagnostics count.
    pub dropped_diagnostics: u64,
}

/// Result of parsing one declaration.
#[derive(Debug, Clone, PartialEq)]
pub enum OneDeclaration {
    /// Parsed declaration.
    Declaration(Declaration),
    /// Empty or invalid error.
    Error(CssDiagnostic),
}

/// Result of parsing one rule.
#[derive(Debug, Clone, PartialEq)]
pub enum OneRule {
    /// Parsed rule.
    Rule(Rule),
    /// Empty, invalid, or extra-input error.
    Error(CssDiagnostic),
}

/// Result of tokenizing and parsing convenience data.
#[derive(Debug, Clone, PartialEq)]
pub struct ParseReport<T> {
    /// Parsed value.
    pub value: T,
    /// Tokenizer and parser diagnostics.
    pub diagnostics: Vec<CssDiagnostic>,
    /// Dropped diagnostics count.
    pub dropped_diagnostics: u64,
    /// Tokenization details when requested by a caller.
    pub tokens: Option<TokenizeResult>,
}
