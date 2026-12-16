//! JavaScript tokenizer for the documented Phase 6 subset.

use crate::source::{ParseError, ParseErrorKind, SourceFile, Span};

/// Reserved words recognised by the tokenizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyword {
    Break,
    Case,
    Catch,
    Class,
    Const,
    Continue,
    Debugger,
    Default,
    Delete,
    Do,
    Else,
    Export,
    Extends,
    Finally,
    For,
    Function,
    If,
    Import,
    In,
    Instanceof,
    Let,
    New,
    Return,
    Super,
    Switch,
    This,
    Throw,
    Try,
    Typeof,
    Var,
    Void,
    While,
    With,
    Yield,
    Async,
    Await,
    True,
    False,
    Null,
}

/// Punctuator tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Punct {
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Dot,
    Ellipsis,
    Semicolon,
    Comma,
    Lt,
    Gt,
    Le,
    Ge,
    EqEq,
    NotEq,
    StrictEq,
    StrictNotEq,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    StarStar,
    PlusPlus,
    MinusMinus,
    Shl,
    Shr,
    UShr,
    Amp,
    Pipe,
    Caret,
    Bang,
    Tilde,
    AmpAmp,
    PipePipe,
    QuestionQuestion,
    Question,
    QuestionDot,
    Colon,
    Assign,
    PlusAssign,
    MinusAssign,
    StarAssign,
    SlashAssign,
    PercentAssign,
    StarStarAssign,
    ShlAssign,
    ShrAssign,
    UShrAssign,
    AmpAssign,
    PipeAssign,
    CaretAssign,
    AmpAmpAssign,
    PipePipeAssign,
    QuestionQuestionAssign,
    Arrow,
}

/// A token kind.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// End of input.
    Eof,
    /// Identifier (including contextual words not in [`Keyword`]).
    Ident(String),
    /// Numeric literal value (IEEE-754 double).
    Number(f64),
    /// BigInt literal value (128-bit signed range limit).
    BigInt(i128),
    /// String literal value.
    String(String),
    /// Regular-expression literal pattern and flags.
    RegExp {
        /// Pattern source between the slashes.
        pattern: String,
        /// Flag letters after the closing slash.
        flags: String,
    },
    /// Template literal without substitutions (`` `text` ``).
    TemplateNoSub(String),
    /// Template literal head ending at `${`.
    TemplateHead(String),
    /// Template literal middle chunk between `}` and `${`.
    TemplateMiddle(String),
    /// Template literal tail chunk between `}` and the closing backtick.
    TemplateTail(String),
    /// Reserved word.
    Keyword(Keyword),
    /// Punctuator.
    Punct(Punct),
}

/// A token with its source span and line-break flag.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    /// Token kind.
    pub kind: TokenKind,
    /// Byte span.
    pub span: Span,
    /// True when at least one line terminator precedes this token.
    pub line_break_before: bool,
}

impl Token {
    /// Returns true when the token is the given keyword.
    #[must_use]
    pub fn is_keyword(&self, keyword: Keyword) -> bool {
        self.kind == TokenKind::Keyword(keyword)
    }

    /// Returns true when the token is the given punctuator.
    #[must_use]
    pub fn is_punct(&self, punct: Punct) -> bool {
        self.kind == TokenKind::Punct(punct)
    }

    /// Returns true when the token is an identifier with the given text.
    #[must_use]
    pub fn is_contextual(&self, word: &str) -> bool {
        matches!(&self.kind, TokenKind::Ident(name) if name == word)
    }
}

/// Tokenizes a script into tokens ending with [`TokenKind::Eof`].
///
/// # Errors
/// Returns a syntax error for invalid characters, malformed literals,
/// unterminated strings/comments, and unsupported syntax features.
pub fn tokenize(source: &SourceFile) -> Result<Vec<Token>, ParseError> {
    Lexer::new(source).run()
}

struct Lexer<'a> {
    source: &'a SourceFile,
    text: &'a str,
    pos: usize,
    tokens: Vec<Token>,
    paren_stack: Vec<bool>,
    last_rparen_allows_regex: bool,
    template_stack: Vec<usize>,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a SourceFile) -> Self {
        Self {
            source,
            text: source.text(),
            pos: 0,
            tokens: Vec::new(),
            paren_stack: Vec::new(),
            last_rparen_allows_regex: false,
            template_stack: Vec::new(),
        }
    }

    fn error(&self, message: impl Into<String>, start: usize, end: usize) -> ParseError {
        ParseError::new(
            ParseErrorKind::Syntax,
            message,
            Span::new(start, end.max(start)),
            self.source,
        )
    }

    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek_n(&self, n: usize) -> Option<char> {
        self.rest().chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn run(mut self) -> Result<Vec<Token>, ParseError> {
        loop {
            let line_break_before = self.skip_trivia()?;
            let start = self.pos;
            let Some(ch) = self.peek() else {
                self.tokens.push(Token {
                    kind: TokenKind::Eof,
                    span: Span::new(start, start),
                    line_break_before,
                });
                return Ok(self.tokens);
            };
            let kind = if ch == '}' && self.template_stack.last() == Some(&0) {
                self.lex_template_continuation()?
            } else if ch == '`' {
                self.lex_template_start()?
            } else if is_ident_start(ch) {
                self.lex_ident()
            } else if ch.is_ascii_digit()
                || (ch == '.' && self.peek_n(1).is_some_and(|c| c.is_ascii_digit()))
            {
                self.lex_number()?
            } else if ch == '"' || ch == '\'' {
                self.lex_string(ch)?
            } else if ch == '/' && self.regex_allowed() {
                self.lex_regex()?
            } else {
                if ch == '{' {
                    if let Some(depth) = self.template_stack.last_mut() {
                        *depth += 1;
                    }
                } else if ch == '}'
                    && let Some(depth) = self.template_stack.last_mut()
                {
                    *depth = depth.saturating_sub(1);
                }
                self.lex_punct()?
            };
            self.tokens.push(Token {
                kind,
                span: Span::new(start, self.pos),
                line_break_before,
            });
        }
    }

    fn skip_trivia(&mut self) -> Result<bool, ParseError> {
        let mut saw_line_break = false;
        loop {
            let Some(ch) = self.peek() else {
                return Ok(saw_line_break);
            };
            if matches!(
                ch,
                ' ' | '\t' | '\u{000B}' | '\u{000C}' | '\u{00A0}' | '\u{FEFF}'
            ) {
                self.bump();
                continue;
            }
            if matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                saw_line_break = true;
                self.bump();
                continue;
            }
            if self.rest().starts_with("//") {
                self.pos += 2;
                while let Some(c) = self.peek() {
                    if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                        break;
                    }
                    self.bump();
                }
                continue;
            }
            if self.rest().starts_with("/*") {
                let start = self.pos;
                self.pos += 2;
                let mut closed = false;
                while self.pos < self.text.len() {
                    if self.rest().starts_with("*/") {
                        self.pos += 2;
                        closed = true;
                        break;
                    }
                    if let Some(c) = self.bump()
                        && matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
                    {
                        saw_line_break = true;
                    }
                }
                if !closed {
                    return Err(self.error("unterminated block comment", start, self.text.len()));
                }
                continue;
            }
            return Ok(saw_line_break);
        }
    }

    fn lex_ident(&mut self) -> TokenKind {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if is_ident_continue(c) {
                self.bump();
            } else {
                break;
            }
        }
        let word = &self.text[start..self.pos];
        let keyword = match word {
            "break" => Some(Keyword::Break),
            "case" => Some(Keyword::Case),
            "catch" => Some(Keyword::Catch),
            "class" => Some(Keyword::Class),
            "const" => Some(Keyword::Const),
            "continue" => Some(Keyword::Continue),
            "debugger" => Some(Keyword::Debugger),
            "default" => Some(Keyword::Default),
            "delete" => Some(Keyword::Delete),
            "do" => Some(Keyword::Do),
            "else" => Some(Keyword::Else),
            "export" => Some(Keyword::Export),
            "extends" => Some(Keyword::Extends),
            "finally" => Some(Keyword::Finally),
            "for" => Some(Keyword::For),
            "function" => Some(Keyword::Function),
            "if" => Some(Keyword::If),
            "import" => Some(Keyword::Import),
            "in" => Some(Keyword::In),
            "instanceof" => Some(Keyword::Instanceof),
            "let" => Some(Keyword::Let),
            "new" => Some(Keyword::New),
            "return" => Some(Keyword::Return),
            "super" => Some(Keyword::Super),
            "switch" => Some(Keyword::Switch),
            "this" => Some(Keyword::This),
            "throw" => Some(Keyword::Throw),
            "try" => Some(Keyword::Try),
            "typeof" => Some(Keyword::Typeof),
            "var" => Some(Keyword::Var),
            "void" => Some(Keyword::Void),
            "while" => Some(Keyword::While),
            "with" => Some(Keyword::With),
            "yield" => Some(Keyword::Yield),
            "async" => Some(Keyword::Async),
            "await" => Some(Keyword::Await),
            "true" => Some(Keyword::True),
            "false" => Some(Keyword::False),
            "null" => Some(Keyword::Null),
            _ => None,
        };
        match keyword {
            Some(keyword) => TokenKind::Keyword(keyword),
            None => TokenKind::Ident(word.to_string()),
        }
    }

    fn lex_number(&mut self) -> Result<TokenKind, ParseError> {
        let start = self.pos;
        if self.rest().starts_with("0x") || self.rest().starts_with("0X") {
            self.pos += 2;
            let digits_start = self.pos;
            while self
                .peek()
                .is_some_and(|c| c.is_ascii_hexdigit() || c == '_')
            {
                self.bump();
            }
            let raw: String = self.text[digits_start..self.pos]
                .chars()
                .filter(|c| *c != '_')
                .collect();
            if raw.is_empty() {
                return Err(self.error("invalid hexadecimal number", start, self.pos));
            }
            if self.peek() == Some('n') {
                return self.finish_bigint(start, &raw, 16);
            }
            let value = u128::from_str_radix(&raw, 16)
                .map(|v| v as f64)
                .map_err(|_| self.error("invalid hexadecimal number", start, self.pos))?;
            return self.finish_number(start, value);
        }
        if self.rest().starts_with("0b") || self.rest().starts_with("0B") {
            self.pos += 2;
            let digits_start = self.pos;
            while self
                .peek()
                .is_some_and(|c| c == '0' || c == '1' || c == '_')
            {
                self.bump();
            }
            let raw: String = self.text[digits_start..self.pos]
                .chars()
                .filter(|c| *c != '_')
                .collect();
            if raw.is_empty() {
                return Err(self.error("invalid binary number", start, self.pos));
            }
            if self.peek() == Some('n') {
                return self.finish_bigint(start, &raw, 2);
            }
            let value = u128::from_str_radix(&raw, 2)
                .map(|v| v as f64)
                .map_err(|_| self.error("invalid binary number", start, self.pos))?;
            return self.finish_number(start, value);
        }
        if self.rest().starts_with("0o") || self.rest().starts_with("0O") {
            self.pos += 2;
            let digits_start = self.pos;
            while self
                .peek()
                .is_some_and(|c| ('0'..='7').contains(&c) || c == '_')
            {
                self.bump();
            }
            let raw: String = self.text[digits_start..self.pos]
                .chars()
                .filter(|c| *c != '_')
                .collect();
            if raw.is_empty() {
                return Err(self.error("invalid octal number", start, self.pos));
            }
            if self.peek() == Some('n') {
                return self.finish_bigint(start, &raw, 8);
            }
            let value = u128::from_str_radix(&raw, 8)
                .map(|v| v as f64)
                .map_err(|_| self.error("invalid octal number", start, self.pos))?;
            return self.finish_number(start, value);
        }
        let mut saw_dot = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '_' {
                self.bump();
            } else if c == '.' && !saw_dot {
                saw_dot = true;
                self.bump();
            } else {
                break;
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                self.bump();
            }
            let exp_start = self.pos;
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
                self.bump();
            }
            if self.pos == exp_start {
                return Err(self.error("missing digits in exponent", start, self.pos));
            }
        }
        let raw: String = self.text[start..self.pos]
            .chars()
            .filter(|c| *c != '_')
            .collect();
        if self.peek() == Some('n') {
            if raw.bytes().any(|b| matches!(b, b'.' | b'e' | b'E')) {
                return Err(self.error("invalid BigInt literal", start, self.pos + 1));
            }
            return self.finish_bigint(start, &raw, 10);
        }
        let value: f64 = raw
            .parse()
            .map_err(|_| self.error("invalid numeric literal", start, self.pos))?;
        self.finish_number(start, value)
    }

    fn finish_bigint(
        &mut self,
        start: usize,
        raw: &str,
        radix: u32,
    ) -> Result<TokenKind, ParseError> {
        let end = self.pos + 1;
        self.bump();
        let value = i128::from_str_radix(raw, radix).map_err(|_| {
            self.error(
                "BigInt literal exceeds the supported 128-bit range",
                start,
                end,
            )
        })?;
        if let Some(c) = self.peek()
            && (is_ident_start(c) || c.is_ascii_digit())
        {
            return Err(self.error(
                "identifier starts immediately after numeric literal",
                start,
                self.pos + c.len_utf8(),
            ));
        }
        Ok(TokenKind::BigInt(value))
    }

    fn finish_number(&self, start: usize, value: f64) -> Result<TokenKind, ParseError> {
        match self.peek() {
            Some('n') => Err(self.error("invalid BigInt literal", start, self.pos + 1)),
            Some(c) if is_ident_start(c) => Err(self.error(
                "identifier starts immediately after numeric literal",
                start,
                self.pos + c.len_utf8(),
            )),
            _ => Ok(TokenKind::Number(value)),
        }
    }

    fn lex_string(&mut self, quote: char) -> Result<TokenKind, ParseError> {
        let start = self.pos;
        self.bump();
        let mut out = String::new();
        loop {
            let Some(ch) = self.bump() else {
                return Err(self.error("unterminated string literal", start, self.text.len()));
            };
            if ch == quote {
                return Ok(TokenKind::String(out));
            }
            if matches!(ch, '\n' | '\r') {
                return Err(self.error("unterminated string literal", start, self.pos));
            }
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            let Some(esc) = self.bump() else {
                return Err(self.error("unterminated escape sequence", start, self.text.len()));
            };
            match esc {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000C}'),
                'v' => out.push('\u{000B}'),
                '0' => {
                    if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                        return Err(self.error(
                            "legacy octal escapes are not supported",
                            start,
                            self.pos,
                        ));
                    }
                    out.push('\0');
                }
                'x' => {
                    let value = self.lex_hex_digits(2)?;
                    let chr = char::from_u32(value)
                        .ok_or_else(|| self.error("invalid hex escape", start, self.pos))?;
                    out.push(chr);
                }
                'u' => {
                    let chr = self.lex_unicode_escape(start)?;
                    out.push(chr);
                }
                '\n' => {}
                '\r' => {
                    if self.peek() == Some('\n') {
                        self.bump();
                    }
                }
                '\u{2028}' | '\u{2029}' => {}
                other => out.push(other),
            }
        }
    }

    fn lex_template_start(&mut self) -> Result<TokenKind, ParseError> {
        let start = self.pos;
        self.bump(); // opening backtick
        let (text, ended) = self.lex_template_chunk(start)?;
        if ended {
            Ok(TokenKind::TemplateNoSub(text))
        } else {
            self.template_stack.push(0);
            Ok(TokenKind::TemplateHead(text))
        }
    }

    fn lex_template_continuation(&mut self) -> Result<TokenKind, ParseError> {
        let start = self.pos;
        self.bump(); // closing '}' of substitution
        self.template_stack.pop();
        let (text, ended) = self.lex_template_chunk(start)?;
        if ended {
            Ok(TokenKind::TemplateTail(text))
        } else {
            self.template_stack.push(0);
            Ok(TokenKind::TemplateMiddle(text))
        }
    }

    /// Scans template characters until a closing backtick or `${`.
    /// Returns `(cooked_text, ended_with_backtick)`.
    fn lex_template_chunk(&mut self, start: usize) -> Result<(String, bool), ParseError> {
        let mut out = String::new();
        loop {
            let Some(ch) = self.bump() else {
                return Err(self.error("unterminated template literal", start, self.text.len()));
            };
            if ch == '`' {
                return Ok((out, true));
            }
            if ch == '$' && self.peek() == Some('{') {
                self.bump();
                return Ok((out, false));
            }
            if ch == '\r' {
                if self.peek() == Some('\n') {
                    self.bump();
                }
                out.push('\n');
                continue;
            }
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            let Some(esc) = self.bump() else {
                return Err(self.error("unterminated escape sequence", start, self.text.len()));
            };
            match esc {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000C}'),
                'v' => out.push('\u{000B}'),
                '0' => {
                    if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                        return Err(self.error(
                            "legacy octal escapes are not supported",
                            start,
                            self.pos,
                        ));
                    }
                    out.push('\0');
                }
                'x' => {
                    let value = self.lex_hex_digits(2)?;
                    let chr = char::from_u32(value)
                        .ok_or_else(|| self.error("invalid hex escape", start, self.pos))?;
                    out.push(chr);
                }
                'u' => {
                    let chr = self.lex_unicode_escape(start)?;
                    out.push(chr);
                }
                '\n' => {}
                '\r' => {
                    if self.peek() == Some('\n') {
                        self.bump();
                    }
                }
                '\u{2028}' | '\u{2029}' => {}
                other => out.push(other),
            }
        }
    }

    fn lex_hex_digits(&mut self, count: usize) -> Result<u32, ParseError> {
        let start = self.pos;
        let mut value = 0u32;
        for _ in 0..count {
            let Some(c) = self.peek() else {
                return Err(self.error("incomplete hex escape", start, self.pos));
            };
            let Some(digit) = c.to_digit(16) else {
                return Err(self.error("invalid hex escape", start, self.pos + c.len_utf8()));
            };
            self.bump();
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn lex_unicode_escape(&mut self, string_start: usize) -> Result<char, ParseError> {
        if self.peek() == Some('{') {
            self.bump();
            let mut value = 0u32;
            let mut digits = 0usize;
            while let Some(c) = self.peek() {
                if c == '}' {
                    break;
                }
                let Some(digit) = c.to_digit(16) else {
                    return Err(self.error("invalid unicode escape", self.pos, self.pos + 1));
                };
                self.bump();
                digits += 1;
                if digits > 6 {
                    return Err(self.error("unicode escape is too large", string_start, self.pos));
                }
                value = value * 16 + digit;
            }
            if digits == 0 || self.peek() != Some('}') {
                return Err(self.error("invalid unicode escape", string_start, self.pos));
            }
            self.bump();
            return char::from_u32(value)
                .ok_or_else(|| self.error("invalid unicode code point", string_start, self.pos));
        }
        let first = self.lex_hex_digits(4)?;
        if (0xD800..=0xDBFF).contains(&first) {
            if self.rest().starts_with("\\u") {
                let save = self.pos;
                self.pos += 2;
                let second = self.lex_hex_digits(4)?;
                if (0xDC00..=0xDFFF).contains(&second) {
                    let combined = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                    return char::from_u32(combined)
                        .ok_or_else(|| self.error("invalid unicode pair", string_start, self.pos));
                }
                self.pos = save;
            }
            // A lone surrogate cannot be stored in Rust UTF-8 strings; use
            // U+FFFD as the documented replacement instead of failing the
            // whole script.
            return Ok('\u{FFFD}');
        }
        if (0xDC00..=0xDFFF).contains(&first) {
            return Ok('\u{FFFD}');
        }
        char::from_u32(first)
            .ok_or_else(|| self.error("invalid unicode escape", string_start, self.pos))
    }

    fn regex_allowed(&self) -> bool {
        match self.tokens.last().map(|token| &token.kind) {
            None => true,
            Some(TokenKind::Eof) => false,
            Some(
                TokenKind::Number(_)
                | TokenKind::BigInt(_)
                | TokenKind::String(_)
                | TokenKind::RegExp { .. }
                | TokenKind::TemplateNoSub(_)
                | TokenKind::TemplateTail(_),
            ) => false,
            Some(TokenKind::TemplateHead(_) | TokenKind::TemplateMiddle(_)) => true,
            Some(TokenKind::Ident(_)) => false,
            Some(TokenKind::Keyword(keyword)) => !matches!(
                keyword,
                Keyword::This | Keyword::True | Keyword::False | Keyword::Null
            ),
            Some(TokenKind::Punct(punct)) => match punct {
                Punct::RParen => self.last_rparen_allows_regex,
                Punct::RBracket | Punct::PlusPlus | Punct::MinusMinus => false,
                _ => true,
            },
        }
    }

    fn lex_regex(&mut self) -> Result<TokenKind, ParseError> {
        let start = self.pos;
        self.bump();
        let mut pattern = String::new();
        let mut in_class = false;
        let mut escaped = false;
        loop {
            let Some(ch) = self.bump() else {
                return Err(self.error("unterminated regular expression literal", start, self.pos));
            };
            if matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                return Err(self.error("unterminated regular expression literal", start, self.pos));
            }
            if escaped {
                pattern.push('\\');
                pattern.push(ch);
                escaped = false;
                continue;
            }
            match ch {
                '\\' => escaped = true,
                '[' => {
                    in_class = true;
                    pattern.push(ch);
                }
                ']' => {
                    in_class = false;
                    pattern.push(ch);
                }
                '/' if !in_class => break,
                _ => pattern.push(ch),
            }
        }
        let flags_start = self.pos;
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphabetic() {
                self.bump();
            } else {
                break;
            }
        }
        let flags = &self.text[flags_start..self.pos];
        if let Err(error) = crate::regex::compile(&pattern, flags) {
            return Err(self.error(error.message(), start, self.pos));
        }
        Ok(TokenKind::RegExp {
            pattern,
            flags: flags.to_string(),
        })
    }

    fn lex_punct(&mut self) -> Result<TokenKind, ParseError> {
        let start = self.pos;
        let rest = self.rest();
        let question_dot_number =
            rest.starts_with("?.") && rest.as_bytes().get(2).is_some_and(|b| b.is_ascii_digit());
        let table: &[(&str, Punct)] = &[
            (">>>=", Punct::UShrAssign),
            ("===", Punct::StrictEq),
            ("!==", Punct::StrictNotEq),
            (">>>", Punct::UShr),
            ("...", Punct::Ellipsis),
            ("**=", Punct::StarStarAssign),
            ("<<=", Punct::ShlAssign),
            (">>=", Punct::ShrAssign),
            ("&&=", Punct::AmpAmpAssign),
            ("||=", Punct::PipePipeAssign),
            ("??=", Punct::QuestionQuestionAssign),
            ("=>", Punct::Arrow),
            ("==", Punct::EqEq),
            ("!=", Punct::NotEq),
            ("<=", Punct::Le),
            (">=", Punct::Ge),
            ("++", Punct::PlusPlus),
            ("--", Punct::MinusMinus),
            ("+=", Punct::PlusAssign),
            ("-=", Punct::MinusAssign),
            ("*=", Punct::StarAssign),
            ("/=", Punct::SlashAssign),
            ("%=", Punct::PercentAssign),
            ("&&", Punct::AmpAmp),
            ("||", Punct::PipePipe),
            ("??", Punct::QuestionQuestion),
            ("**", Punct::StarStar),
            ("<<", Punct::Shl),
            (">>", Punct::Shr),
            ("&=", Punct::AmpAssign),
            ("|=", Punct::PipeAssign),
            ("^=", Punct::CaretAssign),
            ("?.", Punct::QuestionDot),
            ("{", Punct::LBrace),
            ("}", Punct::RBrace),
            ("(", Punct::LParen),
            (")", Punct::RParen),
            ("[", Punct::LBracket),
            ("]", Punct::RBracket),
            (".", Punct::Dot),
            (";", Punct::Semicolon),
            (",", Punct::Comma),
            ("<", Punct::Lt),
            (">", Punct::Gt),
            ("+", Punct::Plus),
            ("-", Punct::Minus),
            ("*", Punct::Star),
            ("/", Punct::Slash),
            ("%", Punct::Percent),
            ("&", Punct::Amp),
            ("|", Punct::Pipe),
            ("^", Punct::Caret),
            ("!", Punct::Bang),
            ("~", Punct::Tilde),
            ("?", Punct::Question),
            (":", Punct::Colon),
            ("=", Punct::Assign),
        ];
        for (text, punct) in table {
            if question_dot_number && *text == "?." {
                continue;
            }
            if rest.starts_with(text) {
                if *text == "(" {
                    let control = matches!(
                        self.tokens.last().map(|token| &token.kind),
                        Some(TokenKind::Keyword(
                            Keyword::If
                                | Keyword::While
                                | Keyword::For
                                | Keyword::With
                                | Keyword::Switch
                                | Keyword::Catch
                        ))
                    );
                    self.paren_stack.push(control);
                } else if *text == ")" {
                    self.last_rparen_allows_regex = self.paren_stack.pop().unwrap_or(false);
                }
                self.pos += text.len();
                return Ok(TokenKind::Punct(*punct));
            }
        }
        let ch = self.peek().unwrap_or('\0');
        Err(self.error(
            format!("unexpected character {ch:?}"),
            start,
            start + ch.len_utf8(),
        ))
    }
}

fn is_ident_start(ch: char) -> bool {
    ch == '$' || ch == '_' || ch.is_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    ch == '$' || ch == '_' || ch.is_alphanumeric() || ch == '\u{200C}' || ch == '\u{200D}'
}
