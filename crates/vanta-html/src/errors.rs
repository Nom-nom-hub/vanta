use std::fmt;

use vanta_core::ByteSpan;

/// Stable parser diagnostic codes.
///
/// Codes are the stable part of the diagnostic contract. Human-readable
/// messages may improve without a version bump.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParseErrorCode {
    // Tokenizer errors.
    UnexpectedNullCharacter,
    EofBeforeTagName,
    InvalidFirstCharacterOfTagName,
    MissingEndTagName,
    UnexpectedQuestionMarkInsteadOfTagName,
    EofInTag,
    UnexpectedEqualsSignBeforeAttributeName,
    DuplicateAttribute,
    MissingAttributeValue,
    UnexpectedCharacterInAttributeName,
    UnexpectedCharacterInUnquotedAttributeValue,
    NonVoidHtmlElementStartTagWithTrailingSolidus,
    MissingWhitespaceBetweenAttributes,
    UnexpectedSolidusInTag,
    EndTagWithAttributes,
    EndTagWithTrailingSolidus,
    IncorrectlyOpenedComment,
    CdataInHtmlContent,
    EofInComment,
    AbruptClosingOfEmptyComment,
    NestedComment,
    EofInDoctype,
    MissingWhitespaceBeforeDoctypeName,
    MissingDoctypeName,
    InvalidCharacterSequenceAfterDoctypeName,
    MissingWhitespaceAfterDoctypePublicKeyword,
    MissingDoctypePublicIdentifier,
    MissingWhitespaceBetweenDoctypePublicAndSystemIdentifiers,
    MissingWhitespaceAfterDoctypeSystemKeyword,
    MissingDoctypeSystemIdentifier,
    UnexpectedCharacterAfterDoctypeSystemIdentifier,
    AbruptDoctypePublicIdentifier,
    AbruptDoctypeSystemIdentifier,
    EofInCdata,
    UnknownNamedCharacterReference,
    MissingSemicolonAfterCharacterReference,
    AbsenceOfDigitsInNumericCharacterReference,
    NullCharacterReference,
    CharacterReferenceOutsideUnicodeRange,
    SurrogateCharacterReference,
    NoncharacterCharacterReference,
    ControlCharacterReference,
    EofInScriptHtmlCommentLikeText,
    IncorrectlyClosedComment,
    EofInProcessingInstruction,
    InvalidFirstCharacterOfProcessingInstructionTarget,
    DisallowedProcessingInstructionTarget,
    InvalidProcessingInstructionTarget,

    // Tree construction errors.
    MissingDoctype,
    UnexpectedDoctype,
    UnexpectedStartTagInHead,
    UnexpectedEndTagInHead,
    UnexpectedStartTagInBody,
    UnexpectedEndTagInBody,
    UnexpectedStartTagInTable,
    UnexpectedEndTagInTable,
    UnexpectedStartTagInSelect,
    UnexpectedEndTagInSelect,
    UnexpectedStartTagInFrameset,
    UnexpectedEndTagInFrameset,
    UnexpectedToken,
    ExpectedClosingTagButGotEof,
    MisnestedFormatting,
    FosterParentedContent,
    UnexpectedTokenInForeignContent,

    // Fatal conditions. A parse with a fatal error is incomplete.
    NodeLimitExceeded,
    DomInvariantViolation,
}

impl ParseErrorCode {
    /// Returns the stable kebab-case identifier for this code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnexpectedNullCharacter => "unexpected-null-character",
            Self::EofBeforeTagName => "eof-before-tag-name",
            Self::InvalidFirstCharacterOfTagName => "invalid-first-character-of-tag-name",
            Self::MissingEndTagName => "missing-end-tag-name",
            Self::UnexpectedQuestionMarkInsteadOfTagName => {
                "unexpected-question-mark-instead-of-tag-name"
            }
            Self::EofInTag => "eof-in-tag",
            Self::UnexpectedEqualsSignBeforeAttributeName => {
                "unexpected-equals-sign-before-attribute-name"
            }
            Self::DuplicateAttribute => "duplicate-attribute",
            Self::MissingAttributeValue => "missing-attribute-value",
            Self::UnexpectedCharacterInAttributeName => "unexpected-character-in-attribute-name",
            Self::UnexpectedCharacterInUnquotedAttributeValue => {
                "unexpected-character-in-unquoted-attribute-value"
            }
            Self::NonVoidHtmlElementStartTagWithTrailingSolidus => {
                "non-void-html-element-start-tag-with-trailing-solidus"
            }
            Self::MissingWhitespaceBetweenAttributes => "missing-whitespace-between-attributes",
            Self::UnexpectedSolidusInTag => "unexpected-solidus-in-tag",
            Self::EndTagWithAttributes => "end-tag-with-attributes",
            Self::EndTagWithTrailingSolidus => "end-tag-with-trailing-solidus",
            Self::IncorrectlyOpenedComment => "incorrectly-opened-comment",
            Self::CdataInHtmlContent => "cdata-in-html-content",
            Self::EofInComment => "eof-in-comment",
            Self::AbruptClosingOfEmptyComment => "abrupt-closing-of-empty-comment",
            Self::NestedComment => "nested-comment",
            Self::EofInDoctype => "eof-in-doctype",
            Self::MissingWhitespaceBeforeDoctypeName => "missing-whitespace-before-doctype-name",
            Self::MissingDoctypeName => "missing-doctype-name",
            Self::InvalidCharacterSequenceAfterDoctypeName => {
                "invalid-character-sequence-after-doctype-name"
            }
            Self::MissingWhitespaceAfterDoctypePublicKeyword => {
                "missing-whitespace-after-doctype-public-keyword"
            }
            Self::MissingDoctypePublicIdentifier => "missing-doctype-public-identifier",
            Self::MissingWhitespaceBetweenDoctypePublicAndSystemIdentifiers => {
                "missing-whitespace-between-doctype-public-and-system-identifiers"
            }
            Self::MissingWhitespaceAfterDoctypeSystemKeyword => {
                "missing-whitespace-after-doctype-system-keyword"
            }
            Self::MissingDoctypeSystemIdentifier => "missing-doctype-system-identifier",
            Self::UnexpectedCharacterAfterDoctypeSystemIdentifier => {
                "unexpected-character-after-doctype-system-identifier"
            }
            Self::AbruptDoctypePublicIdentifier => "abrupt-doctype-public-identifier",
            Self::AbruptDoctypeSystemIdentifier => "abrupt-doctype-system-identifier",
            Self::EofInCdata => "eof-in-cdata",
            Self::UnknownNamedCharacterReference => "unknown-named-character-reference",
            Self::MissingSemicolonAfterCharacterReference => {
                "missing-semicolon-after-character-reference"
            }
            Self::AbsenceOfDigitsInNumericCharacterReference => {
                "absence-of-digits-in-numeric-character-reference"
            }
            Self::NullCharacterReference => "null-character-reference",
            Self::CharacterReferenceOutsideUnicodeRange => {
                "character-reference-outside-unicode-range"
            }
            Self::SurrogateCharacterReference => "surrogate-character-reference",
            Self::NoncharacterCharacterReference => "noncharacter-character-reference",
            Self::ControlCharacterReference => "control-character-reference",
            Self::EofInScriptHtmlCommentLikeText => "eof-in-script-html-comment-like-text",
            Self::IncorrectlyClosedComment => "incorrectly-closed-comment",
            Self::EofInProcessingInstruction => "eof-in-processing-instruction",
            Self::InvalidFirstCharacterOfProcessingInstructionTarget => {
                "invalid-first-character-of-processing-instruction-target"
            }
            Self::DisallowedProcessingInstructionTarget => {
                "disallowed-processing-instruction-target"
            }
            Self::InvalidProcessingInstructionTarget => "invalid-processing-instruction-target",
            Self::MissingDoctype => "missing-doctype",
            Self::UnexpectedDoctype => "unexpected-doctype",
            Self::UnexpectedStartTagInHead => "unexpected-start-tag-in-head",
            Self::UnexpectedEndTagInHead => "unexpected-end-tag-in-head",
            Self::UnexpectedStartTagInBody => "unexpected-start-tag-in-body",
            Self::UnexpectedEndTagInBody => "unexpected-end-tag-in-body",
            Self::UnexpectedStartTagInTable => "unexpected-start-tag-in-table",
            Self::UnexpectedEndTagInTable => "unexpected-end-tag-in-table",
            Self::UnexpectedStartTagInSelect => "unexpected-start-tag-in-select",
            Self::UnexpectedEndTagInSelect => "unexpected-end-tag-in-select",
            Self::UnexpectedStartTagInFrameset => "unexpected-start-tag-in-frameset",
            Self::UnexpectedEndTagInFrameset => "unexpected-end-tag-in-frameset",
            Self::UnexpectedToken => "unexpected-token",
            Self::ExpectedClosingTagButGotEof => "expected-closing-tag-but-got-eof",
            Self::MisnestedFormatting => "misnested-formatting",
            Self::FosterParentedContent => "foster-parented-content",
            Self::UnexpectedTokenInForeignContent => "unexpected-token-in-foreign-content",
            Self::NodeLimitExceeded => "node-limit-exceeded",
            Self::DomInvariantViolation => "dom-invariant-violation",
        }
    }

    /// Returns true when this code marks an incomplete parse.
    #[must_use]
    pub const fn is_fatal(self) -> bool {
        matches!(self, Self::NodeLimitExceeded | Self::DomInvariantViolation)
    }
}

impl fmt::Display for ParseErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A parse diagnostic with a byte span in the normalized input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError {
    /// Stable diagnostic code.
    pub code: ParseErrorCode,
    /// Byte span in the normalized input.
    pub span: ByteSpan,
}

impl ParseError {
    /// Creates a diagnostic.
    #[must_use]
    pub const fn new(code: ParseErrorCode, span: ByteSpan) -> Self {
        Self { code, span }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at bytes {}..{}",
            self.code,
            self.span.start(),
            self.span.end()
        )
    }
}

/// Options that bound parser resource use and control the scripting flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseOptions {
    /// Maximum number of diagnostics kept. Extra diagnostics increase the
    /// dropped count instead of allocating.
    pub max_errors: usize,
    /// Maximum number of DOM nodes the parser may create. When reached, the
    /// parse stops and records a fatal `NodeLimitExceeded` diagnostic.
    pub max_nodes: usize,
    /// Mirror of the HTML parser's scripting flag. When true, `<noscript>` is
    /// parsed as raw text.
    pub scripting_enabled: bool,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            max_errors: 256,
            max_nodes: 1_000_000,
            scripting_enabled: true,
        }
    }
}

/// Result of parsing a document.
#[derive(Debug)]
pub struct ParseResult {
    /// The parsed document tree.
    pub document: vanta_dom::Document,
    /// Retained diagnostics in discovery order.
    pub errors: Vec<ParseError>,
    /// Number of diagnostics discarded after `max_errors` was reached.
    pub dropped_errors: u64,
}

impl ParseResult {
    /// Returns true when the parse finished without a fatal error.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self.errors.iter().any(|error| error.code.is_fatal())
    }

    /// Returns true when a fatal diagnostic was recorded.
    #[must_use]
    pub fn has_fatal_error(&self) -> bool {
        !self.is_complete()
    }
}

/// Bounded diagnostic collector used while parsing.
#[derive(Debug)]
pub(crate) struct DiagnosticSink {
    errors: Vec<ParseError>,
    max: usize,
    dropped: u64,
}

impl DiagnosticSink {
    pub(crate) fn new(max: usize) -> Self {
        Self {
            errors: Vec::with_capacity(max.min(64)),
            max,
            dropped: 0,
        }
    }

    pub(crate) fn push(&mut self, error: ParseError) {
        if self.errors.len() < self.max {
            self.errors.push(error);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    pub(crate) fn extend_from(&mut self, errors: &mut Vec<ParseError>) {
        for error in errors.drain(..) {
            self.push(error);
        }
    }

    pub(crate) fn into_parts(self) -> (Vec<ParseError>, u64) {
        (self.errors, self.dropped)
    }
}
