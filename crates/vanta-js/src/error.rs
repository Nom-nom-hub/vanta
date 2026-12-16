//! JavaScript exception values and stack frames.

use std::fmt;

use crate::value::Value;

/// One frame in a JavaScript stack trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackFrame {
    /// Function name (`None` for top-level script code or anonymous functions).
    pub function: Option<String>,
    /// Source name (script origin/fixture name).
    pub source: String,
    /// 1-based line.
    pub line: usize,
    /// 1-based column.
    pub column: usize,
}

impl fmt::Display for StackFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.function {
            Some(name) => write!(
                f,
                "    at {name} ({}:{}:{})",
                self.source, self.line, self.column
            ),
            None => write!(f, "    at {}:{}:{}", self.source, self.line, self.column),
        }
    }
}

/// A thrown JavaScript value with a captured stack trace.
#[derive(Debug, Clone)]
pub struct JsError {
    /// The thrown value as seen by `catch`.
    pub value: Value,
    /// Human-readable summary (`TypeError: message` or formatted primitive).
    pub summary: String,
    /// Stack frames, innermost first.
    pub frames: Vec<StackFrame>,
}

impl JsError {
    /// Creates an error with a summary and frames.
    #[must_use]
    pub fn new(value: Value, summary: impl Into<String>, frames: Vec<StackFrame>) -> Self {
        Self {
            value,
            summary: summary.into(),
            frames,
        }
    }

    /// Returns the frames.
    #[must_use]
    pub fn frames(&self) -> &[StackFrame] {
        &self.frames
    }

    /// Returns the formatted stack string (`summary` plus `at ...` lines).
    #[must_use]
    pub fn stack_string(&self) -> String {
        let mut out = self.summary.clone();
        for frame in &self.frames {
            out.push('\n');
            out.push_str(&frame.to_string());
        }
        out
    }
}

impl fmt::Display for JsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.stack_string())
    }
}

impl std::error::Error for JsError {}
