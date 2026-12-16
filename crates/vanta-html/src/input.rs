use std::borrow::Cow;

/// Preprocesses HTML input: removes a leading BOM and normalizes CRLF and
/// lone CR to LF. Borrows the input when no allocation is needed.
pub(crate) fn preprocess(input: &str) -> Cow<'_, str> {
    let input = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    if !input.contains('\r') {
        return Cow::Borrowed(input);
    }
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            output.push('\n');
        } else {
            output.push(ch);
        }
    }
    Cow::Owned(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_borrow_when_input_needs_no_normalization() {
        let normalized = preprocess("abc");
        assert!(matches!(normalized, Cow::Borrowed("abc")));
    }

    #[test]
    fn should_strip_leading_bom_when_present() {
        assert_eq!(preprocess("\u{FEFF}abc"), "abc");
    }

    #[test]
    fn should_keep_inner_bom_when_not_at_start() {
        assert_eq!(preprocess("a\u{FEFF}b"), "a\u{FEFF}b");
    }

    #[test]
    fn should_normalize_crlf_and_lone_cr_to_lf() {
        assert_eq!(preprocess("a\r\nb\rc\nd"), "a\nb\nc\nd");
    }

    #[test]
    fn should_normalize_crlf_after_bom() {
        assert_eq!(preprocess("\u{FEFF}\r\nx"), "\nx");
    }
}
