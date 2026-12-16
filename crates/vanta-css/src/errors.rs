use std::fmt;

use vanta_core::ByteSpan;

/// CSS syntax and selector error kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CssErrorKind {
    /// A string ended at a newline.
    BadString,
    /// A URL token ended at invalid input and was discarded.
    BadUrl,
    /// A string reached EOF without a closing quote.
    EofInString,
    /// A URL reached EOF without a closing parenthesis.
    EofInUrl,
    /// A backslash escape was invalid or reached EOF.
    InvalidEscape,
    /// A `}`, `]`, or `)` token did not match an open block.
    Unmatched(char),
    /// A nested block or function exceeded the configured depth.
    NestingTooDeep,
    /// A rule, declaration, or selector was invalid and discarded.
    Invalid,
    /// Input ended before a construct could start.
    Empty,
    /// Extra input remained after a complete construct.
    ExtraInput,
    /// Input exceeded a configured structural limit.
    LimitExceeded,
    /// A selector used a feature not supported by this subset.
    UnsupportedSelector,
    /// An at-rule was skipped because it is not implemented.
    UnsupportedAtRule,
    /// A declaration was ignored because its property is not implemented.
    UnsupportedProperty,
    /// A declaration value was invalid for its property.
    InvalidValue,
    /// A media query used unsupported or invalid syntax.
    InvalidMediaQuery,
}

impl CssErrorKind {
    /// Returns the stable short code used in diagnostics and test fixtures.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::BadString => "bad-string",
            Self::BadUrl => "bad-url",
            Self::EofInString => "eof-in-string",
            Self::EofInUrl => "eof-in-url",
            Self::InvalidEscape => "invalid-escape",
            Self::Unmatched('}') => "}",
            Self::Unmatched(']') => "]",
            Self::Unmatched(')') => ")",
            Self::Unmatched(_) => "unmatched",
            Self::NestingTooDeep => "nesting-too-deep",
            Self::Invalid => "invalid",
            Self::Empty => "empty",
            Self::ExtraInput => "extra-input",
            Self::LimitExceeded => "limit-exceeded",
            Self::UnsupportedSelector => "unsupported-selector",
            Self::UnsupportedAtRule => "unsupported-at-rule",
            Self::UnsupportedProperty => "unsupported-property",
            Self::InvalidValue => "invalid-value",
            Self::InvalidMediaQuery => "invalid-media-query",
        }
    }
}

/// A CSS tokenizer, parser, selector, or style diagnostic with a byte span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CssDiagnostic {
    /// Stable error category.
    pub kind: CssErrorKind,
    /// Half-open byte span in normalized CSS input.
    pub span: ByteSpan,
}

impl CssDiagnostic {
    /// Creates a diagnostic.
    #[must_use]
    pub const fn new(kind: CssErrorKind, span: ByteSpan) -> Self {
        Self { kind, span }
    }
}

impl fmt::Display for CssDiagnostic {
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

impl std::error::Error for CssDiagnostic {}
