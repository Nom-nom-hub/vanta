#![forbid(unsafe_code)]
//! Shared low-level types for VANTA parsers.
//!
//! This crate has no dependencies and no browser-engine logic. It provides
//! byte spans and a source-location helper used by parser diagnostics.

/// A half-open byte range `[start, end)` in a normalized input string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ByteSpan {
    start: usize,
    end: usize,
}

impl ByteSpan {
    /// Creates a span from a start and end byte offset.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        let end = if end < start { start } else { end };
        Self { start, end }
    }

    /// Creates an empty span at `offset`.
    #[must_use]
    pub const fn empty(offset: usize) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    /// Returns the first byte offset.
    #[must_use]
    pub const fn start(self) -> usize {
        self.start
    }

    /// Returns the end byte offset (exclusive).
    #[must_use]
    pub const fn end(self) -> usize {
        self.end
    }

    /// Returns the span length in bytes.
    #[must_use]
    pub const fn len(self) -> usize {
        self.end - self.start
    }

    /// Returns true when the span covers no bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Returns true when `offset` lies inside or at the end of this span.
    #[must_use]
    pub const fn contains(self, offset: usize) -> bool {
        offset >= self.start && offset <= self.end
    }

    /// Returns the smallest span covering both inputs.
    #[must_use]
    pub const fn cover(self, other: Self) -> Self {
        let start = if self.start < other.start {
            self.start
        } else {
            other.start
        };
        let end = if self.end > other.end {
            self.end
        } else {
            other.end
        };
        Self { start, end }
    }
}

/// A one-based line and column location in a string.
///
/// Columns count Unicode scalar values, not bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceLocation {
    /// One-based line number.
    pub line: usize,
    /// One-based column number, counted in Unicode scalar values.
    pub column: usize,
}

/// Computes the line and column of a byte offset in `input`.
///
/// Offsets past the end of `input` are clamped to the end. An offset in the
/// middle of a UTF-8 code point is treated as the location of that code point.
#[must_use]
pub fn locate(input: &str, byte_offset: usize) -> SourceLocation {
    let mut line = 1;
    let mut column = 1;
    for (index, ch) in input.char_indices() {
        if index >= byte_offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    SourceLocation { line, column }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_clamp_reversed_span_end_when_constructed() {
        let span = ByteSpan::new(9, 3);
        assert_eq!(span, ByteSpan::new(9, 9));
        assert!(span.is_empty());
    }

    #[test]
    fn should_cover_both_spans_when_disjoint() {
        let span = ByteSpan::new(3, 7).cover(ByteSpan::new(10, 12));
        assert_eq!(span, ByteSpan::new(3, 12));
    }

    #[test]
    fn should_report_one_based_location_when_offset_is_zero() {
        assert_eq!(locate("abc", 0), SourceLocation { line: 1, column: 1 });
    }

    #[test]
    fn should_count_unicode_scalars_for_columns_when_text_has_multibyte_chars() {
        // "é" is two bytes; "x" starts at byte 2 and is column 2.
        assert_eq!(locate("éx\nz", 2), SourceLocation { line: 1, column: 2 });
    }

    #[test]
    fn should_advance_line_after_newline_when_locating_later_offset() {
        assert_eq!(locate("ab\ncd", 4), SourceLocation { line: 2, column: 2 });
    }

    #[test]
    fn should_clamp_location_when_offset_is_past_end() {
        assert_eq!(locate("a", 99), SourceLocation { line: 1, column: 2 });
    }
}
