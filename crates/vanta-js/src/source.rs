//! Source positions and source files.

use std::fmt;
use std::rc::Rc;

/// A byte span in a source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    /// Start byte offset (inclusive).
    pub start: usize,
    /// End byte offset (exclusive).
    pub end: usize,
}

impl Span {
    /// Creates a span.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// Returns the smallest span covering both inputs.
    #[must_use]
    pub fn join(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

/// A named script source text.
#[derive(Debug, Clone)]
pub struct SourceFile {
    name: String,
    text: String,
}

impl SourceFile {
    /// Creates a source file.
    #[must_use]
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
        }
    }

    /// Returns the source name (for example a URL or fixture name).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the source text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the 1-based line and column (in Unicode scalar values) for a
    /// byte offset. Offsets beyond the end clamp to the end.
    #[must_use]
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.text.len());
        let mut line = 1usize;
        let mut column = 1usize;
        for (index, ch) in self.text.char_indices() {
            if index >= offset {
                break;
            }
            if ch == '\n' {
                line += 1;
                column = 1;
            } else if ch == '\r' {
                // CRLF counts as one line break; the LF is handled next.
                if self.text[index + ch.len_utf8()..].starts_with('\n') {
                    // defer to LF
                } else {
                    line += 1;
                    column = 1;
                }
            } else {
                column += 1;
            }
        }
        (line, column)
    }
}

/// A syntax or early error found while lexing or parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Stable classification.
    pub kind: ParseErrorKind,
    /// Human-readable message.
    pub message: String,
    /// Byte span of the offending source.
    pub span: Span,
    /// 1-based line.
    pub line: usize,
    /// 1-based column.
    pub column: usize,
    /// Source name.
    pub source: String,
}

impl ParseError {
    /// Creates an error with a computed line and column.
    #[must_use]
    pub fn new(
        kind: ParseErrorKind,
        message: impl Into<String>,
        span: Span,
        source: &SourceFile,
    ) -> Self {
        let (line, column) = source.line_col(span.start);
        Self {
            kind,
            message: message.into(),
            span,
            line,
            column,
            source: source.name().to_string(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self.kind {
            ParseErrorKind::Syntax => "SyntaxError",
            ParseErrorKind::Early => "EarlyError",
        };
        write!(
            f,
            "{label}: {} ({}:{}:{})",
            self.message, self.source, self.line, self.column
        )
    }
}

impl std::error::Error for ParseError {}

/// Classification of parser errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// Lexical or syntactic error.
    Syntax,
    /// Grammar accepted but rejected by static semantics (early error).
    Early,
}

/// Shared source handle used by AST programs and runtime functions.
pub type SourceRef = Rc<SourceFile>;
