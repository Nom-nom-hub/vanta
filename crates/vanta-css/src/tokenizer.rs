use std::borrow::Cow;

use vanta_core::ByteSpan;

use crate::errors::{CssDiagnostic, CssErrorKind};

/// A tokenizer-level parse error emitted while consuming a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenError {
    /// Error category.
    pub kind: CssErrorKind,
    /// Half-open span in normalized input.
    pub span: ByteSpan,
}

/// CSS Syntax Level 3 token kinds.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// Identifier token.
    Ident(String),
    /// Function token, including the opening parenthesis in the source.
    Function(String),
    /// `@` followed by an identifier.
    AtKeyword(String),
    /// `#` followed by a name; `id` is true when it would start an identifier.
    Hash { value: String, id: bool },
    /// Quoted string.
    String(String),
    /// String terminated by a newline.
    BadString,
    /// Unquoted `url(...)`.
    Url(String),
    /// Malformed `url(...)`.
    BadUrl,
    /// Single delimiter character.
    Delim(char),
    /// Numeric token.
    Number {
        /// Raw source representation.
        repr: String,
        /// Numeric value.
        value: f64,
        /// True when the source had no decimal point or exponent.
        integer: bool,
    },
    /// Numeric token followed by `%`.
    Percentage {
        /// Raw source representation of the number.
        repr: String,
        /// Numeric value (without percent scaling).
        value: f64,
        /// True when the number was an integer.
        integer: bool,
    },
    /// Numeric token followed by an identifier unit.
    Dimension {
        /// Raw source representation of the number.
        repr: String,
        /// Numeric value.
        value: f64,
        /// True when the number was an integer.
        integer: bool,
        /// Unit name with escapes decoded.
        unit: String,
    },
    /// Collapsed whitespace run.
    Whitespace,
    /// `<!--`.
    Cdo,
    /// `-->`.
    Cdc,
    /// `:`.
    Colon,
    /// `;`.
    Semicolon,
    /// `,`.
    Comma,
    /// `[`.
    LeftSquareBracket,
    /// `]`.
    RightSquareBracket,
    /// `(`.
    LeftParenthesis,
    /// `)`.
    RightParenthesis,
    /// `{`.
    LeftCurlyBracket,
    /// `}`.
    RightCurlyBracket,
    /// `~=`.
    IncludeMatch,
    /// `|=`.
    DashMatch,
    /// `^=`.
    PrefixMatch,
    /// `$=`.
    SuffixMatch,
    /// `*=`.
    SubstringMatch,
    /// `||`.
    Column,
    /// Unicode range token.
    UnicodeRange {
        /// Inclusive start code point.
        start: u32,
        /// Inclusive end code point.
        end: u32,
    },
    /// End of input.
    Eof,
}

/// A token with its normalized-input span and tokenizer errors.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    /// Token data.
    pub kind: TokenKind,
    /// Half-open byte span in normalized input.
    pub span: ByteSpan,
    /// Errors recorded while consuming this token.
    pub errors: Vec<TokenError>,
}

/// Result of tokenizing a complete input.
#[derive(Debug, Clone, PartialEq)]
pub struct TokenizeResult {
    /// Tokens including the final EOF token.
    pub tokens: Vec<Token>,
    /// Diagnostics from all tokens.
    pub diagnostics: Vec<CssDiagnostic>,
}

/// Tokenizes CSS input into a token list and diagnostics.
#[must_use]
pub fn tokenize(input: &str) -> TokenizeResult {
    Tokenizer::tokenize(input)
}

/// Preprocesses CSS input: CRLF/CR/FF become LF and NUL becomes U+FFFD.
#[must_use]
pub fn preprocess(input: &str) -> Cow<'_, str> {
    if !input
        .chars()
        .any(|ch| matches!(ch, '\r' | '\u{000C}' | '\0'))
    {
        return Cow::Borrowed(input);
    }
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                output.push('\n');
            }
            '\u{000C}' => output.push('\n'),
            '\0' => output.push('\u{FFFD}'),
            _ => output.push(ch),
        }
    }
    Cow::Owned(output)
}

/// Streaming CSS tokenizer.
#[derive(Debug, Clone)]
pub struct Tokenizer<'a> {
    input: Cow<'a, str>,
    pos: usize,
    finished: bool,
}

impl<'a> Tokenizer<'a> {
    /// Creates a tokenizer over preprocessed input.
    #[must_use]
    pub fn new(input: &'a str) -> Self {
        Self {
            input: preprocess(input),
            pos: 0,
            finished: false,
        }
    }

    /// Returns the normalized input text.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Returns the next token with its errors. After EOF, repeated calls return EOF.
    pub fn next_token(&mut self) -> Token {
        let start = self.pos;
        if self.finished {
            return Token {
                kind: TokenKind::Eof,
                span: ByteSpan::empty(self.pos),
                errors: Vec::new(),
            };
        }
        let mut errors = Vec::new();
        let kind = self.consume_token(&mut errors);
        if matches!(kind, TokenKind::Eof) {
            self.finished = true;
        }
        Token {
            kind,
            span: ByteSpan::new(start, self.pos),
            errors,
        }
    }

    /// Tokenizes the complete input, including EOF and diagnostics.
    #[must_use]
    pub fn tokenize(input: &str) -> TokenizeResult {
        let mut tokenizer = Tokenizer::new(input);
        let mut tokens = Vec::new();
        let mut diagnostics = Vec::new();
        loop {
            let token = tokenizer.next_token();
            diagnostics.extend(token.errors.iter().map(|error| CssDiagnostic {
                kind: error.kind,
                span: error.span,
            }));
            let eof = matches!(token.kind, TokenKind::Eof);
            tokens.push(token);
            if eof {
                break;
            }
        }
        TokenizeResult {
            tokens,
            diagnostics,
        }
    }

    fn current(&self) -> Option<char> {
        self.char_at(self.pos)
    }

    fn char_at(&self, offset: usize) -> Option<char> {
        self.input.get(offset..)?.chars().next()
    }

    fn nth_char_at(&self, offset: usize, n: usize) -> Option<char> {
        self.input.get(offset..)?.chars().nth(n)
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.current()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn consume_token(&mut self, errors: &mut Vec<TokenError>) -> TokenKind {
        loop {
            if self.starts_with("/*") {
                self.advance();
                self.advance();
                loop {
                    if self.starts_with("*/") {
                        self.advance();
                        self.advance();
                        break;
                    }
                    if self.advance().is_none() {
                        break;
                    }
                }
                continue;
            }
            break;
        }
        let Some(ch) = self.current() else {
            return TokenKind::Eof;
        };
        if is_whitespace(ch) {
            while self.current().is_some_and(is_whitespace) {
                self.advance();
            }
            return TokenKind::Whitespace;
        }
        match ch {
            '"' | '\'' => self.consume_string(ch, errors),
            '#' => self.consume_hash(errors),
            '(' => {
                self.advance();
                TokenKind::LeftParenthesis
            }
            ')' => {
                self.advance();
                TokenKind::RightParenthesis
            }
            '[' => {
                self.advance();
                TokenKind::LeftSquareBracket
            }
            ']' => {
                self.advance();
                TokenKind::RightSquareBracket
            }
            '{' => {
                self.advance();
                TokenKind::LeftCurlyBracket
            }
            '}' => {
                self.advance();
                TokenKind::RightCurlyBracket
            }
            ',' => {
                self.advance();
                TokenKind::Comma
            }
            ':' => {
                self.advance();
                TokenKind::Colon
            }
            ';' => {
                self.advance();
                TokenKind::Semicolon
            }
            '+' => {
                if self.would_start_number(self.pos) {
                    self.consume_numeric_token(errors)
                } else {
                    self.advance();
                    TokenKind::Delim('+')
                }
            }
            '.' => {
                if self.would_start_number(self.pos) {
                    self.consume_numeric_token(errors)
                } else {
                    self.advance();
                    TokenKind::Delim('.')
                }
            }
            '-' => {
                if self.would_start_number(self.pos) {
                    self.consume_numeric_token(errors)
                } else if self.starts_with("-->") {
                    self.advance();
                    self.advance();
                    self.advance();
                    TokenKind::Cdc
                } else if self.would_start_ident(self.pos) {
                    self.consume_ident_like(errors)
                } else {
                    self.advance();
                    TokenKind::Delim('-')
                }
            }
            '<' => {
                if self.starts_with("<!--") {
                    for _ in 0..4 {
                        self.advance();
                    }
                    TokenKind::Cdo
                } else {
                    self.advance();
                    TokenKind::Delim('<')
                }
            }
            '@' => {
                let after_at = self.pos + 1;
                if self.would_start_ident(after_at) {
                    self.advance();
                    let name = self.consume_name(errors);
                    TokenKind::AtKeyword(name)
                } else {
                    self.advance();
                    TokenKind::Delim('@')
                }
            }
            '\\' => {
                if self.valid_escape(self.pos) {
                    self.consume_ident_like(errors)
                } else {
                    self.advance();
                    TokenKind::Delim('\\')
                }
            }
            'u' | 'U' => {
                if self.nth_char_at(self.pos, 1) == Some('+')
                    && self
                        .nth_char_at(self.pos, 2)
                        .is_some_and(|next| next.is_ascii_hexdigit() || next == '?')
                {
                    self.consume_unicode_range()
                } else {
                    self.consume_ident_like(errors)
                }
            }
            '~' | '|' | '^' | '$' | '*' => self.consume_match_or_delim(ch),
            '0'..='9' => self.consume_numeric_token(errors),
            _ if is_ident_start(ch) => self.consume_ident_like(errors),
            _ => {
                self.advance();
                TokenKind::Delim(ch)
            }
        }
    }

    fn consume_match_or_delim(&mut self, ch: char) -> TokenKind {
        let next = self.nth_char_at(self.pos, 1);
        let pair = match (ch, next) {
            ('~', Some('=')) => Some(TokenKind::IncludeMatch),
            ('|', Some('=')) => Some(TokenKind::DashMatch),
            ('|', Some('|')) => Some(TokenKind::Column),
            ('^', Some('=')) => Some(TokenKind::PrefixMatch),
            ('$', Some('=')) => Some(TokenKind::SuffixMatch),
            ('*', Some('=')) => Some(TokenKind::SubstringMatch),
            _ => None,
        };
        if let Some(token) = pair {
            self.advance();
            self.advance();
            token
        } else {
            self.advance();
            TokenKind::Delim(ch)
        }
    }

    fn starts_with(&self, text: &str) -> bool {
        self.input
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(text))
    }

    fn consume_hash(&mut self, errors: &mut Vec<TokenError>) -> TokenKind {
        self.advance();
        let Some(next) = self.current() else {
            return TokenKind::Delim('#');
        };
        if is_name_code_point(next) || self.valid_escape(self.pos) {
            let id = self.would_start_ident(self.pos);
            let value = self.consume_name(errors);
            TokenKind::Hash { value, id }
        } else {
            TokenKind::Delim('#')
        }
    }

    fn consume_ident_like(&mut self, errors: &mut Vec<TokenError>) -> TokenKind {
        let name = self.consume_name(errors);
        if self.current() == Some('(') {
            self.advance();
            if name.eq_ignore_ascii_case("url") {
                let mut lookahead = self.pos;
                while self.char_at(lookahead).is_some_and(is_whitespace) {
                    let ch = self.char_at(lookahead).unwrap_or(' ');
                    lookahead += ch.len_utf8();
                }
                if matches!(self.char_at(lookahead), Some('"') | Some('\'')) {
                    return TokenKind::Function(name);
                }
                return self.consume_url(errors);
            }
            TokenKind::Function(name)
        } else {
            TokenKind::Ident(name)
        }
    }

    fn consume_string(&mut self, quote: char, errors: &mut Vec<TokenError>) -> TokenKind {
        self.advance();
        let mut value = String::new();
        loop {
            match self.current() {
                None => {
                    errors.push(TokenError {
                        kind: CssErrorKind::EofInString,
                        span: ByteSpan::empty(self.pos),
                    });
                    return TokenKind::String(value);
                }
                Some('\n') => {
                    errors.push(TokenError {
                        kind: CssErrorKind::BadString,
                        span: ByteSpan::empty(self.pos),
                    });
                    return TokenKind::BadString;
                }
                Some(ch) if ch == quote => {
                    self.advance();
                    return TokenKind::String(value);
                }
                Some('\\') => {
                    self.advance();
                    match self.current() {
                        None => {}
                        Some('\n') => {
                            self.advance();
                        }
                        Some(_) => {
                            let ch = self.consume_escaped_code_point(errors);
                            value.push(ch);
                        }
                    }
                }
                Some(_) => {
                    if let Some(ch) = self.advance() {
                        value.push(ch);
                    }
                }
            }
        }
    }

    fn consume_url(&mut self, errors: &mut Vec<TokenError>) -> TokenKind {
        while self.current().is_some_and(is_whitespace) {
            self.advance();
        }
        let mut value = String::new();
        loop {
            match self.current() {
                None => {
                    errors.push(TokenError {
                        kind: CssErrorKind::EofInUrl,
                        span: ByteSpan::empty(self.pos),
                    });
                    return TokenKind::Url(value);
                }
                Some(')') => {
                    self.advance();
                    return TokenKind::Url(value);
                }
                Some(ch) if is_whitespace(ch) => {
                    while self.current().is_some_and(is_whitespace) {
                        self.advance();
                    }
                    match self.current() {
                        Some(')') => {
                            self.advance();
                            return TokenKind::Url(value);
                        }
                        None => {
                            errors.push(TokenError {
                                kind: CssErrorKind::EofInUrl,
                                span: ByteSpan::empty(self.pos),
                            });
                            return TokenKind::Url(value);
                        }
                        Some(_) => {
                            self.consume_bad_url_remnants();
                            errors.push(TokenError {
                                kind: CssErrorKind::BadUrl,
                                span: ByteSpan::empty(self.pos),
                            });
                            return TokenKind::BadUrl;
                        }
                    }
                }
                Some(ch) if is_non_printable(ch) => {
                    self.consume_bad_url_remnants();
                    errors.push(TokenError {
                        kind: CssErrorKind::BadUrl,
                        span: ByteSpan::empty(self.pos),
                    });
                    return TokenKind::BadUrl;
                }
                Some('"') | Some('\'') | Some('(') => {
                    self.consume_bad_url_remnants();
                    errors.push(TokenError {
                        kind: CssErrorKind::BadUrl,
                        span: ByteSpan::empty(self.pos),
                    });
                    return TokenKind::BadUrl;
                }
                Some('\\') => {
                    if self.valid_escape(self.pos) {
                        self.advance();
                        let ch = self.consume_escaped_code_point(errors);
                        value.push(ch);
                    } else {
                        self.consume_bad_url_remnants();
                        errors.push(TokenError {
                            kind: CssErrorKind::BadUrl,
                            span: ByteSpan::empty(self.pos),
                        });
                        return TokenKind::BadUrl;
                    }
                }
                Some(_) => {
                    if let Some(ch) = self.advance() {
                        value.push(ch);
                    }
                }
            }
        }
    }

    fn consume_bad_url_remnants(&mut self) {
        loop {
            match self.current() {
                None => return,
                Some(')') => {
                    self.advance();
                    return;
                }
                Some('\\') if self.valid_escape(self.pos) => {
                    self.advance();
                    let _ = self.consume_escaped_code_point(&mut Vec::new());
                }
                Some(_) => {
                    self.advance();
                }
            }
        }
    }

    fn consume_numeric_token(&mut self, errors: &mut Vec<TokenError>) -> TokenKind {
        let start = self.pos;
        let (value, integer) = self.consume_number();
        let repr = self.input[start..self.pos].to_string();
        match self.current() {
            Some('%') => {
                self.advance();
                TokenKind::Percentage {
                    repr,
                    value: normalize_zero(value),
                    integer,
                }
            }
            Some(_) if self.would_start_ident(self.pos) => {
                let unit = self.consume_name(errors);
                TokenKind::Dimension {
                    repr,
                    value: normalize_zero(value),
                    integer,
                    unit,
                }
            }
            _ => TokenKind::Number {
                repr,
                value: normalize_zero(value),
                integer,
            },
        }
    }

    fn consume_number(&mut self) -> (f64, bool) {
        let start = self.pos;
        if matches!(self.current(), Some('+') | Some('-')) {
            self.advance();
        }
        while self.current().is_some_and(|ch| ch.is_ascii_digit()) {
            self.advance();
        }
        let mut integer = true;
        if self.current() == Some('.')
            && self
                .nth_char_at(self.pos, 1)
                .is_some_and(|ch| ch.is_ascii_digit())
        {
            integer = false;
            self.advance();
            while self.current().is_some_and(|ch| ch.is_ascii_digit()) {
                self.advance();
            }
        }
        if matches!(self.current(), Some('e') | Some('E')) {
            let next = self.nth_char_at(self.pos, 1);
            let digit = if matches!(next, Some('+') | Some('-')) {
                self.nth_char_at(self.pos, 2)
            } else {
                next
            };
            if digit.is_some_and(|ch| ch.is_ascii_digit()) {
                integer = false;
                self.advance();
                if matches!(self.current(), Some('+') | Some('-')) {
                    self.advance();
                }
                while self.current().is_some_and(|ch| ch.is_ascii_digit()) {
                    self.advance();
                }
            }
        }
        let raw = &self.input[start..self.pos];
        let normalized = normalize_number_string(raw);
        let value = normalized.parse::<f64>().unwrap_or(0.0);
        (value, integer)
    }

    fn consume_name(&mut self, errors: &mut Vec<TokenError>) -> String {
        let mut name = String::new();
        loop {
            match self.current() {
                Some(ch) if is_name_code_point(ch) => {
                    self.advance();
                    name.push(ch);
                }
                Some('\\') if self.valid_escape(self.pos) => {
                    self.advance();
                    let ch = self.consume_escaped_code_point(errors);
                    name.push(ch);
                }
                _ => return name,
            }
        }
    }

    fn consume_escaped_code_point(&mut self, errors: &mut Vec<TokenError>) -> char {
        let start = self.pos;
        let Some(ch) = self.current() else {
            errors.push(TokenError {
                kind: CssErrorKind::InvalidEscape,
                span: ByteSpan::empty(self.pos),
            });
            return '\u{FFFD}';
        };
        if ch.is_ascii_hexdigit() {
            let mut value: u32 = 0;
            let mut count = 0;
            while count < 6 {
                let Some(digit) = self.current().and_then(|c| c.to_digit(16)) else {
                    break;
                };
                value = value * 16 + digit;
                self.advance();
                count += 1;
            }
            if self.current().is_some_and(is_whitespace) {
                self.advance();
            }
            if value == 0 || value > 0x10FFFF || (0xD800..=0xDFFF).contains(&value) {
                errors.push(TokenError {
                    kind: CssErrorKind::InvalidEscape,
                    span: ByteSpan::new(start, self.pos),
                });
                '\u{FFFD}'
            } else {
                char::from_u32(value).unwrap_or('\u{FFFD}')
            }
        } else {
            self.advance();
            ch
        }
    }

    fn consume_unicode_range(&mut self) -> TokenKind {
        self.advance();
        self.advance();
        let mut hex_digits = Vec::new();
        while hex_digits.len() < 6 && self.current().is_some_and(|ch| ch.is_ascii_hexdigit()) {
            if let Some(ch) = self.advance() {
                hex_digits.push(ch);
            }
        }
        let mut questions = 0usize;
        while hex_digits.len() + questions < 6 && self.current() == Some('?') {
            self.advance();
            questions += 1;
        }
        let hex_value = |digits: &[char]| -> u32 {
            digits.iter().fold(0_u32, |acc, ch| {
                acc * 16 + ch.to_digit(16).unwrap_or_default()
            })
        };
        if questions > 0 {
            let base = hex_value(&hex_digits);
            let factor = 16_u32.pow(questions as u32);
            let start = base.saturating_mul(factor);
            let end = start.saturating_add(factor.saturating_sub(1));
            TokenKind::UnicodeRange { start, end }
        } else {
            let start = hex_value(&hex_digits);
            let mut end = start;
            if self.current() == Some('-')
                && self
                    .nth_char_at(self.pos, 1)
                    .is_some_and(|ch| ch.is_ascii_hexdigit())
            {
                self.advance();
                let mut end_digits = Vec::new();
                while end_digits.len() < 6
                    && self.current().is_some_and(|ch| ch.is_ascii_hexdigit())
                {
                    if let Some(ch) = self.advance() {
                        end_digits.push(ch);
                    }
                }
                end = hex_value(&end_digits);
            }
            TokenKind::UnicodeRange { start, end }
        }
    }

    fn would_start_ident(&self, offset: usize) -> bool {
        let Some(first) = self.char_at(offset) else {
            return false;
        };
        if is_ident_start(first) {
            return true;
        }
        if first == '-' {
            let next = self.nth_char_at(offset, 1);
            return match next {
                Some(ch) if is_ident_start(ch) || ch == '-' => true,
                Some('\\') => self.valid_escape(offset + 1),
                _ => false,
            };
        }
        first == '\\' && self.valid_escape(offset)
    }

    fn would_start_number(&self, offset: usize) -> bool {
        let first = self.char_at(offset);
        let second = self.nth_char_at(offset, 1);
        let third = self.nth_char_at(offset, 2);
        match first {
            Some('0'..='9') => true,
            Some('.') => second.is_some_and(|ch| ch.is_ascii_digit()),
            Some('+') | Some('-') => {
                second.is_some_and(|ch| ch.is_ascii_digit())
                    || (second == Some('.') && third.is_some_and(|ch| ch.is_ascii_digit()))
            }
            _ => false,
        }
    }

    fn valid_escape(&self, offset: usize) -> bool {
        if self.char_at(offset) != Some('\\') {
            return false;
        }
        !matches!(self.nth_char_at(offset, 1), Some('\n'))
    }
}

fn normalize_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

fn normalize_number_string(raw: &str) -> String {
    let mut text = raw.to_string();
    if let Some(rest) = text.strip_prefix('+') {
        text = rest.to_string();
    }
    if let Some(rest) = text.strip_prefix("-.") {
        text = format!("-0.{rest}");
    } else if let Some(rest) = text.strip_prefix('.') {
        text = format!("0.{rest}");
    }
    text
}

fn is_whitespace(ch: char) -> bool {
    matches!(ch, '\n' | '\t' | ' ')
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_' || !ch.is_ascii()
}

fn is_name_code_point(ch: char) -> bool {
    is_ident_start(ch) || ch.is_ascii_digit() || ch == '-'
}

fn is_non_printable(ch: char) -> bool {
    matches!(ch, '\u{0000}'..='\u{0008}' | '\u{000B}' | '\u{000E}'..='\u{001F}' | '\u{007F}')
}
