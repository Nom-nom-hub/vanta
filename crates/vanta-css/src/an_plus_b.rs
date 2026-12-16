use crate::ast::ComponentValue;
use crate::parser::parse_component_value_list;
use crate::tokenizer::TokenKind;

/// Parsed `An+B` microsyntax value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AnPlusB {
    /// Coefficient of `n`.
    pub a: i32,
    /// Constant offset.
    pub b: i32,
}

impl AnPlusB {
    /// Creates an `An+B` value.
    #[must_use]
    pub const fn new(a: i32, b: i32) -> Self {
        Self { a, b }
    }

    /// Returns true when the 1-based index matches this `An+B`.
    #[must_use]
    pub fn matches(&self, index: i64) -> bool {
        if self.a == 0 {
            return index == i64::from(self.b);
        }
        let delta = index - i64::from(self.b);
        if self.a > 0 {
            delta >= 0 && delta % i64::from(self.a) == 0
        } else {
            delta <= 0 && delta % i64::from(self.a) == 0
        }
    }
}

/// Parses `An+B` from a component value slice. Whitespace is allowed between
/// tokens where the microsyntax allows it. Returns `None` for invalid input.
#[must_use]
pub fn parse_an_plus_b(components: &[ComponentValue]) -> Option<AnPlusB> {
    let mut tokens = Vec::with_capacity(components.len());
    for component in components {
        match component {
            ComponentValue::Token(token) => tokens.push(token.clone()),
            _ => return None,
        }
    }
    let mut start = 0;
    while start < tokens.len() && matches!(tokens[start], TokenKind::Whitespace) {
        start += 1;
    }
    let mut end = tokens.len();
    while end > start && matches!(tokens[end - 1], TokenKind::Whitespace) {
        end -= 1;
    }
    if start == end {
        return None;
    }
    parse_tokens(&tokens[start..end])
}

/// Tokenizes and parses an `An+B` string.
#[must_use]
pub fn parse_an_plus_b_str(input: &str) -> Option<AnPlusB> {
    let parsed = parse_component_value_list(input);
    parse_an_plus_b(&parsed.values)
}

fn parse_tokens(tokens: &[TokenKind]) -> Option<AnPlusB> {
    let mut pos = 0usize;
    let mut leading_plus = false;
    if matches!(tokens.first(), Some(TokenKind::Delim('+'))) {
        if !matches!(tokens.get(1), Some(TokenKind::Ident(_))) {
            return None;
        }
        leading_plus = true;
        pos = 1;
    }

    let (a, embedded_b, force_negative) = match &tokens[pos] {
        TokenKind::Ident(name) => {
            if !leading_plus
                && (name.eq_ignore_ascii_case("odd") || name.eq_ignore_ascii_case("even"))
            {
                if pos + 1 != tokens.len() {
                    return None;
                }
                let b = if name.eq_ignore_ascii_case("odd") {
                    1
                } else {
                    0
                };
                return Some(AnPlusB::new(2, b));
            }
            if !name.is_ascii() {
                return None;
            }
            let lower = name.to_ascii_lowercase();
            match lower.as_str() {
                "n" => (1, None, false),
                "-n" if !leading_plus => (-1, None, false),
                "n-" => (1, None, true),
                "-n-" if !leading_plus => (-1, None, true),
                _ => {
                    let (negative, rest) = if let Some(rest) = lower.strip_prefix("-n-") {
                        (true, rest)
                    } else {
                        let rest = lower.strip_prefix("n-")?;
                        (false, rest)
                    };
                    if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
                        return None;
                    }
                    let digits = parse_digits(rest)?;
                    let a = if negative { -1 } else { 1 };
                    (a, Some(digits.checked_neg()?), false)
                }
            }
        }
        TokenKind::Number { value, integer, .. } if !leading_plus => {
            if pos + 1 != tokens.len() {
                return None;
            }
            let b = number_to_i32(*value, *integer)?;
            return Some(AnPlusB::new(0, b));
        }
        TokenKind::Dimension {
            value,
            integer,
            unit,
            ..
        } if !leading_plus => {
            let a = number_to_i32(*value, *integer)?;
            if !unit.is_ascii() {
                return None;
            }
            let lower = unit.to_ascii_lowercase();
            match lower.as_str() {
                "n" => (a, None, false),
                "n-" => (a, None, true),
                _ => {
                    let rest = lower.strip_prefix("n-")?;
                    if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
                        return None;
                    }
                    let digits = parse_digits(rest)?;
                    (a, Some(digits.checked_neg()?), false)
                }
            }
        }
        _ => return None,
    };
    pos += 1;

    if let Some(b) = embedded_b {
        if pos != tokens.len() {
            return None;
        }
        return Some(AnPlusB::new(a, b));
    }

    while pos < tokens.len() && matches!(tokens[pos], TokenKind::Whitespace) {
        pos += 1;
    }
    if pos >= tokens.len() {
        return if force_negative {
            None
        } else {
            Some(AnPlusB::new(a, 0))
        };
    }

    let b = match &tokens[pos] {
        TokenKind::Number {
            repr,
            value,
            integer,
        } => {
            if pos + 1 != tokens.len() {
                return None;
            }
            let value = number_to_i32(*value, *integer)?;
            if force_negative {
                if repr.starts_with('+') || repr.starts_with('-') {
                    return None;
                }
                value.checked_neg()?
            } else {
                if !(repr.starts_with('+') || repr.starts_with('-')) {
                    return None;
                }
                value
            }
        }
        TokenKind::Delim(sign @ ('+' | '-')) if !force_negative => {
            let sign = *sign;
            pos += 1;
            while pos < tokens.len() && matches!(tokens[pos], TokenKind::Whitespace) {
                pos += 1;
            }
            let Some(TokenKind::Number {
                repr,
                value,
                integer,
            }) = tokens.get(pos)
            else {
                return None;
            };
            if pos + 1 != tokens.len() {
                return None;
            }
            if repr.starts_with('+') || repr.starts_with('-') {
                return None;
            }
            let value = number_to_i32(*value, *integer)?;
            if sign == '-' {
                value.checked_neg()?
            } else {
                value
            }
        }
        _ => return None,
    };

    Some(AnPlusB::new(a, b))
}

fn parse_digits(digits: &str) -> Option<i32> {
    digits.parse::<i32>().ok()
}

fn number_to_i32(value: f64, integer: bool) -> Option<i32> {
    if !integer || !value.is_finite() {
        return None;
    }
    if value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        return None;
    }
    Some(value as i32)
}
