use vanta_core::ByteSpan;

use crate::entities::{ENTITIES, MAX_ENTITY_NAME_LEN};
use crate::errors::{ParseError, ParseErrorCode};

/// Consumes a character reference after the `&` has been consumed.
///
/// `pos` points at the first byte after `&` on entry and is advanced past the
/// consumed reference. Returns the replacement text, or `"&"` when the
/// ampersand is literal. Errors are appended to `errors`.
pub(crate) fn consume_character_reference(
    input: &str,
    pos: &mut usize,
    in_attribute: bool,
    errors: &mut Vec<ParseError>,
) -> String {
    let amp_pos = pos.saturating_sub(1);
    let rest = &input[*pos..];
    let Some(first) = rest.chars().next() else {
        return "&".to_string();
    };

    if first == '#' {
        return consume_numeric_character_reference(input, pos, amp_pos, errors);
    }

    if !first.is_ascii_alphanumeric() {
        if first == ';' {
            errors.push(ParseError::new(
                ParseErrorCode::UnknownNamedCharacterReference,
                ByteSpan::new(amp_pos, *pos + first.len_utf8()),
            ));
        }
        return "&".to_string();
    }

    let bytes = rest.as_bytes();
    let mut candidate_len = 0usize;
    while candidate_len < bytes.len() && candidate_len < MAX_ENTITY_NAME_LEN {
        let byte = bytes[candidate_len];
        if byte.is_ascii_alphanumeric() {
            candidate_len += 1;
        } else {
            if byte == b';' {
                candidate_len += 1;
            }
            break;
        }
    }

    let candidate = &rest[..candidate_len];
    for len in (1..=candidate_len).rev() {
        let prefix = &candidate[..len];
        if let Ok(index) =
            ENTITIES.binary_search_by(|(name, _)| name.as_bytes().cmp(prefix.as_bytes()))
        {
            let (name, value) = ENTITIES[index];
            let has_semicolon = name.ends_with(';');
            if !has_semicolon
                && in_attribute
                && let Some(next) = rest[len..].chars().next()
                && (next == '=' || next.is_ascii_alphanumeric())
            {
                // Historical attribute exception: treat `&` as literal and
                // leave the following characters untouched.
                return "&".to_string();
            }
            *pos += len;
            if !has_semicolon {
                errors.push(ParseError::new(
                    ParseErrorCode::MissingSemicolonAfterCharacterReference,
                    ByteSpan::new(amp_pos, *pos),
                ));
            }
            return value.to_string();
        }
    }

    errors.push(ParseError::new(
        ParseErrorCode::UnknownNamedCharacterReference,
        ByteSpan::new(amp_pos, *pos + first.len_utf8()),
    ));
    "&".to_string()
}

fn consume_numeric_character_reference(
    input: &str,
    pos: &mut usize,
    amp_pos: usize,
    errors: &mut Vec<ParseError>,
) -> String {
    // `rest` starts with '#'. Build the literal fallback prefix as consumed.
    let mut prefix = String::from("&#");
    *pos += 1;

    let mut is_hex = false;
    if let Some(next) = input[*pos..].chars().next()
        && (next == 'x' || next == 'X')
    {
        is_hex = true;
        prefix.push(next);
        *pos += next.len_utf8();
    }

    let base: u32 = if is_hex { 16 } else { 10 };
    let mut value: u32 = 0;
    let mut has_digit = false;
    while let Some(next) = input[*pos..].chars().next() {
        let digit = if is_hex {
            next.to_digit(16)
        } else {
            next.to_digit(10)
        };
        let Some(digit) = digit else {
            break;
        };
        has_digit = true;
        value = value.saturating_mul(base).saturating_add(digit);
        *pos += next.len_utf8();
    }

    if !has_digit {
        errors.push(ParseError::new(
            ParseErrorCode::AbsenceOfDigitsInNumericCharacterReference,
            ByteSpan::new(amp_pos, *pos),
        ));
        return prefix;
    }

    if input[*pos..].starts_with(';') {
        *pos += 1;
    } else {
        errors.push(ParseError::new(
            ParseErrorCode::MissingSemicolonAfterCharacterReference,
            ByteSpan::new(amp_pos, *pos),
        ));
    }

    let span = ByteSpan::new(amp_pos, *pos);
    map_numeric_reference(value, span, errors).to_string()
}

fn map_numeric_reference(value: u32, span: ByteSpan, errors: &mut Vec<ParseError>) -> char {
    if value == 0 {
        errors.push(ParseError::new(
            ParseErrorCode::NullCharacterReference,
            span,
        ));
        return '\u{FFFD}';
    }
    if value > 0x10_FFFF {
        errors.push(ParseError::new(
            ParseErrorCode::CharacterReferenceOutsideUnicodeRange,
            span,
        ));
        return '\u{FFFD}';
    }
    if (0xD800..=0xDFFF).contains(&value) {
        errors.push(ParseError::new(
            ParseErrorCode::SurrogateCharacterReference,
            span,
        ));
        return '\u{FFFD}';
    }
    if is_noncharacter(value) {
        errors.push(ParseError::new(
            ParseErrorCode::NoncharacterCharacterReference,
            span,
        ));
    }
    if is_control_reference(value) {
        errors.push(ParseError::new(
            ParseErrorCode::ControlCharacterReference,
            span,
        ));
        if let Some(mapped) = windows_1252_mapping(value) {
            return mapped;
        }
    }
    char::from_u32(value).unwrap_or('\u{FFFD}')
}

fn is_noncharacter(value: u32) -> bool {
    (0xFDD0..=0xFDEF).contains(&value) || (value & 0xFFFE) == 0xFFFE
}

fn is_control_reference(value: u32) -> bool {
    value == 0x0D
        || ((0x01..=0x1F).contains(&value) && !matches!(value, 0x09 | 0x0A | 0x0C))
        || (0x7F..=0x9F).contains(&value)
}

fn windows_1252_mapping(value: u32) -> Option<char> {
    let mapped = match value {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        _ => return None,
    };
    Some(mapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(input: &str, in_attribute: bool) -> (usize, String, Vec<ParseError>) {
        let mut pos = 1; // skip '&'
        let mut errors = Vec::new();
        let value = consume_character_reference(input, &mut pos, in_attribute, &mut errors);
        (pos, value, errors)
    }

    #[test]
    fn should_decode_common_named_reference_when_semicolon_present() {
        let (pos, value, errors) = resolve("&amp;", false);
        assert_eq!(pos, 5);
        assert_eq!(value, "&");
        assert!(errors.is_empty());
    }

    #[test]
    fn should_decode_longest_named_reference_when_names_share_prefix() {
        let (pos, value, errors) = resolve("&notin;", false);
        assert_eq!(pos, 7);
        assert_eq!(value, "∉");
        assert!(errors.is_empty());
    }

    #[test]
    fn should_decode_two_code_point_named_reference_when_semicolon_present() {
        let (pos, value, errors) = resolve("&NotEqualTilde;", false);
        assert_eq!(pos, 15);
        assert_eq!(value, "≂̸");
        assert!(errors.is_empty());
    }

    #[test]
    fn should_accept_legacy_reference_without_semicolon_and_record_error() {
        let (pos, value, errors) = resolve("&amp", false);
        assert_eq!(pos, 4);
        assert_eq!(value, "&");
        assert_eq!(
            errors[0].code,
            ParseErrorCode::MissingSemicolonAfterCharacterReference
        );
    }

    #[test]
    fn should_keep_ampersand_literal_when_attribute_legacy_reference_is_followed_by_equals() {
        let (pos, value, errors) = resolve("&amp=1", true);
        assert_eq!(pos, 1);
        assert_eq!(value, "&");
        assert!(errors.is_empty());
    }

    #[test]
    fn should_keep_ampersand_literal_when_attribute_legacy_reference_is_followed_by_alphanumeric() {
        let (pos, value, errors) = resolve("&ampx", true);
        assert_eq!(pos, 1);
        assert_eq!(value, "&");
        assert!(errors.is_empty());
    }

    #[test]
    fn should_decode_legacy_reference_when_attribute_follows_with_space() {
        let (pos, value, errors) = resolve("&amp x", true);
        assert_eq!(pos, 4);
        assert_eq!(value, "&");
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn should_report_unknown_reference_when_named_match_is_absent() {
        let (pos, value, errors) = resolve("&nosuch;", false);
        assert_eq!(pos, 1);
        assert_eq!(value, "&");
        assert_eq!(
            errors[0].code,
            ParseErrorCode::UnknownNamedCharacterReference
        );
    }

    #[test]
    fn should_keep_literal_ampersand_when_followed_by_space() {
        let (pos, value, errors) = resolve("& x", false);
        assert_eq!(pos, 1);
        assert_eq!(value, "&");
        assert!(errors.is_empty());
    }

    #[test]
    fn should_decode_decimal_reference_when_semicolon_present() {
        let (pos, value, errors) = resolve("&#65;", false);
        assert_eq!(pos, 5);
        assert_eq!(value, "A");
        assert!(errors.is_empty());
    }

    #[test]
    fn should_decode_hex_reference_when_uppercase_prefix_has_no_semicolon() {
        let (pos, value, errors) = resolve("&#X41", false);
        assert_eq!(pos, 5);
        assert_eq!(value, "A");
        assert_eq!(
            errors[0].code,
            ParseErrorCode::MissingSemicolonAfterCharacterReference
        );
    }

    #[test]
    fn should_return_literal_prefix_when_numeric_reference_has_no_digits() {
        let (pos, value, errors) = resolve("&#;", false);
        assert_eq!(pos, 2);
        assert_eq!(value, "&#");
        assert_eq!(
            errors[0].code,
            ParseErrorCode::AbsenceOfDigitsInNumericCharacterReference
        );
    }

    #[test]
    fn should_replace_null_reference_with_replacement_character() {
        let (_, value, errors) = resolve("&#0;", false);
        assert_eq!(value, "\u{FFFD}");
        assert_eq!(errors[0].code, ParseErrorCode::NullCharacterReference);
    }

    #[test]
    fn should_replace_out_of_range_reference_with_replacement_character() {
        let (_, value, errors) = resolve("&#x110000;", false);
        assert_eq!(value, "\u{FFFD}");
        assert_eq!(
            errors[0].code,
            ParseErrorCode::CharacterReferenceOutsideUnicodeRange
        );
    }

    #[test]
    fn should_replace_surrogate_reference_with_replacement_character() {
        let (_, value, errors) = resolve("&#xD800;", false);
        assert_eq!(value, "\u{FFFD}");
        assert_eq!(errors[0].code, ParseErrorCode::SurrogateCharacterReference);
    }

    #[test]
    fn should_keep_noncharacter_and_record_error() {
        let (_, value, errors) = resolve("&#xFDD0;", false);
        assert_eq!(value, "\u{FDD0}");
        assert_eq!(
            errors[0].code,
            ParseErrorCode::NoncharacterCharacterReference
        );
    }

    #[test]
    fn should_map_c1_control_reference_through_windows_1252() {
        let (_, value, errors) = resolve("&#x80;", false);
        assert_eq!(value, "€");
        assert_eq!(errors[0].code, ParseErrorCode::ControlCharacterReference);
    }

    #[test]
    fn should_keep_unmapped_c1_control_and_record_error() {
        let (_, value, errors) = resolve("&#x81;", false);
        assert_eq!(value, "\u{81}");
        assert_eq!(errors[0].code, ParseErrorCode::ControlCharacterReference);
    }

    #[test]
    fn should_replace_overflowing_numeric_reference_with_replacement_character() {
        let (_, value, errors) = resolve("&#99999999999999999999999999;", false);
        assert_eq!(value, "\u{FFFD}");
        assert_eq!(
            errors[0].code,
            ParseErrorCode::CharacterReferenceOutsideUnicodeRange
        );
    }
}
