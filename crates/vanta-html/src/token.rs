use vanta_core::ByteSpan;
use vanta_dom::Attribute;

/// Public tokenizer modes that the tree builder can switch between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenizerMode {
    /// Normal HTML data state.
    Data,
    /// RCDATA state, used for `title` and `textarea`.
    Rcdata,
    /// RAWTEXT state, used for `style`, `xmp`, `iframe`, `noembed`, and
    /// `noframes`, and for scripting-enabled `noscript`.
    Rawtext,
    /// Script data state, including escaped and double-escaped substates.
    ScriptData,
    /// PLAINTEXT state, which has no end tag.
    Plaintext,
}

/// A tokenizer token with a span in the normalized input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// The token payload.
    pub kind: TokenKind,
    /// Byte span in the normalized input.
    pub span: ByteSpan,
}

impl Token {
    pub(crate) const fn new(kind: TokenKind, span: ByteSpan) -> Self {
        Self { kind, span }
    }
}

/// The payload of a tokenizer token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// A DOCTYPE token.
    Doctype(DoctypeToken),
    /// A start tag token.
    StartTag(TagToken),
    /// An end tag token.
    EndTag(TagToken),
    /// A comment token.
    Comment(String),
    /// A processing instruction token.
    ProcessingInstruction(ProcessingInstructionToken),
    /// A run of character tokens. May contain more than one character.
    Character(String),
    /// End of input.
    Eof,
}

/// A DOCTYPE token.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DoctypeToken {
    /// Document type name, if present.
    pub name: Option<String>,
    /// Public identifier, if present.
    pub public_id: Option<String>,
    /// System identifier, if present.
    pub system_id: Option<String>,
    /// True when parse errors require quirks mode.
    pub force_quirks: bool,
}

/// A processing instruction token, as produced by the tokenizer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProcessingInstructionToken {
    /// The processing instruction target.
    pub target: String,
    /// The processing instruction data (empty when absent).
    pub data: String,
}

/// A start or end tag token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagToken {
    /// ASCII-lowercased tag name as tokenized.
    pub name: String,
    /// Attributes in source order with duplicates removed (first wins).
    pub attributes: Vec<Attribute>,
    /// True when the tag ended with `/>`.
    pub self_closing: bool,
}
