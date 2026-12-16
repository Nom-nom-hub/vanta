use vanta_core::ByteSpan;

use crate::ast::{
    AtRule, BlockContentsResult, BlockEntry, BlockKind, ComponentListResult, ComponentValue,
    Declaration, DeclarationEntry, DeclarationListResult, OneComponentValue, OneDeclaration,
    OneRule, QualifiedRule, Rule, RuleListEntry, RuleListResult,
};
use crate::errors::{CssDiagnostic, CssErrorKind};
use crate::tokenizer::{Token, TokenKind, Tokenizer};

/// Default maximum diagnostic count retained in a parse result.
pub const DEFAULT_MAX_DIAGNOSTICS: usize = 256;
/// Default maximum simple block/function nesting depth.
pub const DEFAULT_MAX_DEPTH: usize = 256;

/// Parser limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseOptions {
    /// Maximum retained diagnostics.
    pub max_diagnostics: usize,
    /// Maximum nested block/function depth.
    pub max_depth: usize,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            max_diagnostics: DEFAULT_MAX_DIAGNOSTICS,
            max_depth: DEFAULT_MAX_DEPTH,
        }
    }
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
    input_len: usize,
    options: ParseOptions,
    diagnostics: Vec<CssDiagnostic>,
    dropped_diagnostics: u64,
}

impl Parser {
    fn new(input: &str, options: ParseOptions) -> Self {
        let tokenized = Tokenizer::tokenize(input);
        let input_len = tokenized
            .tokens
            .last()
            .map_or(input.len(), |token| token.span.end());
        let mut parser = Self {
            tokens: tokenized.tokens,
            index: 0,
            input_len,
            options,
            diagnostics: Vec::new(),
            dropped_diagnostics: 0,
        };
        for diagnostic in tokenized.diagnostics {
            parser.retain_diagnostic(diagnostic);
        }
        parser
    }

    fn retain_diagnostic(&mut self, diagnostic: CssDiagnostic) {
        if self.diagnostics.len() < self.options.max_diagnostics {
            self.diagnostics.push(diagnostic);
        } else {
            self.dropped_diagnostics = self.dropped_diagnostics.saturating_add(1);
        }
    }

    fn diagnostic(&mut self, kind: CssErrorKind, span: ByteSpan) -> CssDiagnostic {
        let diagnostic = CssDiagnostic::new(kind, span);
        self.retain_diagnostic(diagnostic);
        diagnostic
    }

    fn finish_diagnostics(&self) -> (Vec<CssDiagnostic>, u64) {
        (self.diagnostics.clone(), self.dropped_diagnostics)
    }

    fn peek_kind(&self) -> &TokenKind {
        self.tokens
            .get(self.index)
            .map_or(&TokenKind::Eof, |token| &token.kind)
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek_kind(), TokenKind::Eof)
    }

    fn take_raw(&mut self) -> Token {
        if let Some(token) = self.tokens.get(self.index).cloned() {
            if !matches!(token.kind, TokenKind::Eof) {
                self.index += 1;
            }
            token
        } else {
            Token {
                kind: TokenKind::Eof,
                span: ByteSpan::empty(self.input_len),
                errors: Vec::new(),
            }
        }
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Whitespace) {
            self.index += 1;
        }
    }

    fn skip_whitespace_and_semicolons(&mut self) {
        while matches!(
            self.peek_kind(),
            TokenKind::Whitespace | TokenKind::Semicolon
        ) {
            self.index += 1;
        }
    }

    fn skip_nested_block(&mut self) {
        let mut depth = 1usize;
        while depth > 0 && !self.is_eof() {
            let token = self.take_raw();
            match token.kind {
                TokenKind::LeftCurlyBracket
                | TokenKind::LeftSquareBracket
                | TokenKind::LeftParenthesis
                | TokenKind::Function(_) => depth += 1,
                TokenKind::RightCurlyBracket
                | TokenKind::RightSquareBracket
                | TokenKind::RightParenthesis => depth = depth.saturating_sub(1),
                TokenKind::Eof => break,
                _ => {}
            }
        }
    }

    fn consume_into(&mut self, depth: usize, out: &mut Vec<ComponentValue>) {
        let token = self.take_raw();
        match token.kind {
            TokenKind::Eof => {}
            TokenKind::LeftCurlyBracket => {
                if depth >= self.options.max_depth {
                    self.diagnostic(CssErrorKind::NestingTooDeep, token.span);
                    self.skip_nested_block();
                    out.push(ComponentValue::Error(CssErrorKind::NestingTooDeep));
                } else {
                    let values = self.consume_block(BlockKind::Curly, depth + 1);
                    out.push(ComponentValue::Block {
                        kind: BlockKind::Curly,
                        values,
                    });
                }
            }
            TokenKind::LeftSquareBracket => {
                if depth >= self.options.max_depth {
                    self.diagnostic(CssErrorKind::NestingTooDeep, token.span);
                    self.skip_nested_block();
                    out.push(ComponentValue::Error(CssErrorKind::NestingTooDeep));
                } else {
                    let values = self.consume_block(BlockKind::Square, depth + 1);
                    out.push(ComponentValue::Block {
                        kind: BlockKind::Square,
                        values,
                    });
                }
            }
            TokenKind::LeftParenthesis => {
                if depth >= self.options.max_depth {
                    self.diagnostic(CssErrorKind::NestingTooDeep, token.span);
                    self.skip_nested_block();
                    out.push(ComponentValue::Error(CssErrorKind::NestingTooDeep));
                } else {
                    let values = self.consume_block(BlockKind::Paren, depth + 1);
                    out.push(ComponentValue::Block {
                        kind: BlockKind::Paren,
                        values,
                    });
                }
            }
            TokenKind::Function(name) => {
                if depth >= self.options.max_depth {
                    self.diagnostic(CssErrorKind::NestingTooDeep, token.span);
                    self.skip_nested_block();
                    out.push(ComponentValue::Error(CssErrorKind::NestingTooDeep));
                } else {
                    let values = self.consume_function(depth + 1);
                    out.push(ComponentValue::Function { name, values });
                }
            }
            TokenKind::RightCurlyBracket => {
                self.diagnostic(CssErrorKind::Unmatched('}'), token.span);
                out.push(ComponentValue::Error(CssErrorKind::Unmatched('}')));
            }
            TokenKind::RightSquareBracket => {
                self.diagnostic(CssErrorKind::Unmatched(']'), token.span);
                out.push(ComponentValue::Error(CssErrorKind::Unmatched(']')));
            }
            TokenKind::RightParenthesis => {
                self.diagnostic(CssErrorKind::Unmatched(')'), token.span);
                out.push(ComponentValue::Error(CssErrorKind::Unmatched(')')));
            }
            TokenKind::BadString => {
                out.push(ComponentValue::Error(CssErrorKind::BadString));
            }
            TokenKind::BadUrl => {
                out.push(ComponentValue::Error(CssErrorKind::BadUrl));
            }
            kind => {
                let trailing_errors = token.errors;
                out.push(ComponentValue::Token(kind));
                for error in trailing_errors {
                    if matches!(
                        error.kind,
                        CssErrorKind::EofInString | CssErrorKind::EofInUrl
                    ) {
                        out.push(ComponentValue::Error(error.kind));
                    }
                }
            }
        }
    }

    fn consume_block(&mut self, kind: BlockKind, depth: usize) -> Vec<ComponentValue> {
        let closing = match kind {
            BlockKind::Curly => TokenKind::RightCurlyBracket,
            BlockKind::Square => TokenKind::RightSquareBracket,
            BlockKind::Paren => TokenKind::RightParenthesis,
        };
        let mut values = Vec::new();
        loop {
            if self.is_eof() {
                break;
            }
            if *self.peek_kind() == closing {
                self.index += 1;
                break;
            }
            self.consume_into(depth, &mut values);
        }
        values
    }

    fn consume_function(&mut self, depth: usize) -> Vec<ComponentValue> {
        let mut values = Vec::new();
        loop {
            if self.is_eof() {
                break;
            }
            if matches!(self.peek_kind(), TokenKind::RightParenthesis) {
                self.index += 1;
                break;
            }
            self.consume_into(depth, &mut values);
        }
        values
    }

    fn parse_at_rule_from_current(&mut self) -> AtRule {
        let start_token = self.take_raw();
        let (name, start) = match start_token.kind {
            TokenKind::AtKeyword(name) => (name, start_token.span.start()),
            _ => (String::new(), start_token.span.start()),
        };
        let mut prelude = Vec::new();
        let mut block = None;
        let mut end = start_token.span.end();
        loop {
            if self.is_eof() {
                break;
            }
            match self.peek_kind() {
                TokenKind::Semicolon => {
                    let token = self.take_raw();
                    end = token.span.end();
                    break;
                }
                TokenKind::LeftCurlyBracket => {
                    let token = self.take_raw();
                    end = token.span.end();
                    let values = self.consume_block(BlockKind::Curly, 1);
                    end = self.last_end(end);
                    block = Some(values);
                    break;
                }
                _ => {
                    let before = self.index;
                    self.consume_into(0, &mut prelude);
                    if self.index > before {
                        let last = self.tokens.get(self.index - 1);
                        if let Some(token) = last {
                            end = token.span.end();
                        }
                    }
                }
            }
        }
        AtRule {
            name,
            prelude,
            block,
            span: ByteSpan::new(start, end.max(start)),
        }
    }

    fn last_end(&self, fallback: usize) -> usize {
        self.tokens
            .get(self.index.saturating_sub(1))
            .map_or(fallback, |token| token.span.end())
    }

    fn parse_qualified_rule_from_current(&mut self) -> Result<QualifiedRule, CssDiagnostic> {
        let start = self
            .tokens
            .get(self.index)
            .map_or(self.input_len, |token| token.span.start());
        let mut prelude = Vec::new();
        loop {
            if self.is_eof() {
                let diagnostic =
                    self.diagnostic(CssErrorKind::Invalid, ByteSpan::new(start, self.input_len));
                return Err(diagnostic);
            }
            if matches!(self.peek_kind(), TokenKind::LeftCurlyBracket) {
                self.take_raw();
                let block = self.consume_block(BlockKind::Curly, 1);
                let end = self.last_end(self.input_len);
                return Ok(QualifiedRule {
                    prelude,
                    block,
                    span: ByteSpan::new(start, end.max(start)),
                });
            }
            self.consume_into(0, &mut prelude);
        }
    }

    fn parse_rule_list_internal(&mut self, is_stylesheet: bool) -> RuleListResult {
        let mut entries = Vec::new();
        loop {
            loop {
                if matches!(self.peek_kind(), TokenKind::Whitespace) {
                    self.index += 1;
                    continue;
                }
                if is_stylesheet && matches!(self.peek_kind(), TokenKind::Cdo | TokenKind::Cdc) {
                    self.index += 1;
                    continue;
                }
                break;
            }
            if self.is_eof() {
                break;
            }
            if matches!(self.peek_kind(), TokenKind::AtKeyword(_)) {
                let at_rule = self.parse_at_rule_from_current();
                entries.push(RuleListEntry::Rule(Rule::At(at_rule)));
            } else {
                match self.parse_qualified_rule_from_current() {
                    Ok(rule) => entries.push(RuleListEntry::Rule(Rule::Qualified(rule))),
                    Err(diagnostic) => entries.push(RuleListEntry::Invalid(diagnostic)),
                }
            }
        }
        let (diagnostics, dropped_diagnostics) = self.finish_diagnostics();
        RuleListResult {
            entries,
            diagnostics,
            dropped_diagnostics,
        }
    }

    /// Scans from the current token to decide whether a top-level `{` precedes
    /// the next top-level `;` or EOF.
    fn has_top_level_left_curly_before_semicolon(&self) -> bool {
        let mut stack: Vec<TokenKind> = Vec::new();
        let mut index = self.index;
        while let Some(token) = self.tokens.get(index) {
            match &token.kind {
                TokenKind::Eof => return false,
                TokenKind::Semicolon if stack.is_empty() => return false,
                TokenKind::LeftCurlyBracket if stack.is_empty() => return true,
                TokenKind::LeftCurlyBracket => stack.push(TokenKind::RightCurlyBracket),
                TokenKind::LeftSquareBracket => stack.push(TokenKind::RightSquareBracket),
                TokenKind::LeftParenthesis | TokenKind::Function(_) => {
                    stack.push(TokenKind::RightParenthesis);
                }
                TokenKind::RightCurlyBracket
                | TokenKind::RightSquareBracket
                | TokenKind::RightParenthesis
                    if stack.last().is_some_and(|closing| *closing == token.kind) =>
                {
                    stack.pop();
                }
                _ => {}
            }
            index += 1;
        }
        false
    }

    fn consume_declaration_value_until_semicolon(&mut self) -> (Vec<ComponentValue>, bool, usize) {
        let mut value = Vec::new();
        let mut end = self.last_end(self.input_len);
        let mut consumed_semicolon = false;
        loop {
            if self.is_eof() {
                end = self.input_len;
                break;
            }
            if matches!(self.peek_kind(), TokenKind::Semicolon) {
                let token = self.take_raw();
                end = token.span.end();
                consumed_semicolon = true;
                break;
            }
            let before = self.index;
            self.consume_into(0, &mut value);
            if self.index > before {
                end = self.last_end(end);
            }
        }
        (value, consumed_semicolon, end)
    }

    fn process_important(mut value: Vec<ComponentValue>) -> (Vec<ComponentValue>, bool) {
        let non_whitespace: Vec<usize> = value
            .iter()
            .enumerate()
            .filter_map(|(index, component)| (!component.is_whitespace()).then_some(index))
            .collect();
        if non_whitespace.len() < 2 {
            return (value, false);
        }
        let bang_index = non_whitespace[non_whitespace.len() - 2];
        let ident_index = non_whitespace[non_whitespace.len() - 1];
        let is_bang = matches!(
            value[bang_index],
            ComponentValue::Token(TokenKind::Delim('!'))
        );
        let is_important = matches!(
            &value[ident_index],
            ComponentValue::Token(TokenKind::Ident(name)) if name.eq_ignore_ascii_case("important")
        );
        if is_bang && is_important {
            value.truncate(bang_index);
            (value, true)
        } else {
            (value, false)
        }
    }

    fn parse_declaration_here(&mut self) -> Result<Declaration, CssDiagnostic> {
        let start = self
            .tokens
            .get(self.index)
            .map_or(self.input_len, |token| token.span.start());
        let token = self.take_raw();
        let name = match token.kind {
            TokenKind::Ident(name) => name,
            _ => String::new(),
        };
        let mut after_name = self.index;
        while let Some(token) = self.tokens.get(after_name) {
            if matches!(token.kind, TokenKind::Whitespace) {
                after_name += 1;
            } else {
                break;
            }
        }
        if !self
            .tokens
            .get(after_name)
            .is_some_and(|token| matches!(token.kind, TokenKind::Colon))
        {
            self.recover_invalid_declaration_to_semicolon();
            let end = self.last_end(self.input_len);
            return Err(
                self.diagnostic(CssErrorKind::Invalid, ByteSpan::new(start, end.max(start)))
            );
        }
        self.index = after_name + 1;
        let (value, _consumed_semicolon, end) = self.consume_declaration_value_until_semicolon();
        let (value, important) = Self::process_important(value);
        Ok(Declaration {
            name,
            value,
            important,
            span: ByteSpan::new(start, end.max(start)),
        })
    }

    fn recovery_end(&mut self) -> usize {
        self.recover_invalid_declaration_to_semicolon();
        self.last_end(self.input_len)
    }
    fn recover_invalid_declaration_to_semicolon(&mut self) {
        let mut stack: Vec<TokenKind> = Vec::new();
        while !self.is_eof() {
            match self.peek_kind().clone() {
                TokenKind::Semicolon if stack.is_empty() => {
                    self.index += 1;
                    break;
                }
                TokenKind::LeftCurlyBracket => {
                    stack.push(TokenKind::RightCurlyBracket);
                    self.index += 1;
                }
                TokenKind::LeftSquareBracket => {
                    stack.push(TokenKind::RightSquareBracket);
                    self.index += 1;
                }
                TokenKind::LeftParenthesis | TokenKind::Function(_) => {
                    stack.push(TokenKind::RightParenthesis);
                    self.index += 1;
                }
                kind @ (TokenKind::RightCurlyBracket
                | TokenKind::RightSquareBracket
                | TokenKind::RightParenthesis) => {
                    if stack.last().is_some_and(|closing| *closing == kind) {
                        stack.pop();
                    }
                    self.index += 1;
                }
                TokenKind::Eof => break,
                _ => self.index += 1,
            }
        }
    }

    fn parse_block_entry(&mut self, allow_rule: bool) -> BlockEntry {
        if matches!(self.peek_kind(), TokenKind::AtKeyword(_)) {
            return BlockEntry::AtRule(self.parse_at_rule_from_current());
        }
        let start = self
            .tokens
            .get(self.index)
            .map_or(self.input_len, |token| token.span.start());
        let starts_ident = matches!(self.peek_kind(), TokenKind::Ident(_));
        if starts_ident && !self.has_top_level_left_curly_before_semicolon() {
            return match self.parse_declaration_here() {
                Ok(declaration) => BlockEntry::Declaration(declaration),
                Err(diagnostic) => BlockEntry::Invalid(diagnostic),
            };
        }
        if allow_rule {
            return match self.parse_qualified_rule_from_current() {
                Ok(rule) => BlockEntry::QualifiedRule(rule),
                Err(diagnostic) => BlockEntry::Invalid(diagnostic),
            };
        }
        let end = self.recovery_end();
        BlockEntry::Invalid(
            self.diagnostic(CssErrorKind::Invalid, ByteSpan::new(start, end.max(start))),
        )
    }

    fn parse_declaration_list_internal(
        &mut self,
        allow_rule: bool,
    ) -> (Vec<BlockEntry>, Vec<CssDiagnostic>, u64) {
        let mut entries = Vec::new();
        loop {
            self.skip_whitespace_and_semicolons();
            if self.is_eof() {
                break;
            }
            entries.push(self.parse_block_entry(allow_rule));
        }
        let (diagnostics, dropped_diagnostics) = self.finish_diagnostics();
        (entries, diagnostics, dropped_diagnostics)
    }
}

/// Parses a component value list, preserving whitespace and explicit error markers.
#[must_use]
pub fn parse_component_value_list(input: &str) -> ComponentListResult {
    parse_component_value_list_with(input, ParseOptions::default())
}

/// Parses a component value list with explicit limits.
#[must_use]
pub fn parse_component_value_list_with(input: &str, options: ParseOptions) -> ComponentListResult {
    let mut parser = Parser::new(input, options);
    let mut values = Vec::new();
    while !parser.is_eof() {
        parser.consume_into(0, &mut values);
    }
    let (diagnostics, dropped_diagnostics) = parser.finish_diagnostics();
    ComponentListResult {
        values,
        diagnostics,
        dropped_diagnostics,
    }
}

/// Parses exactly one component value, ignoring surrounding whitespace.
#[must_use]
pub fn parse_one_component_value(input: &str) -> OneComponentValue {
    parse_one_component_value_with(input, ParseOptions::default())
}

/// Parses exactly one component value with explicit limits.
#[must_use]
pub fn parse_one_component_value_with(input: &str, options: ParseOptions) -> OneComponentValue {
    let mut parser = Parser::new(input, options);
    parser.skip_whitespace();
    if parser.is_eof() {
        let span = ByteSpan::empty(parser.input_len);
        return OneComponentValue::Error(parser.diagnostic(CssErrorKind::Empty, span));
    }
    let mut values = Vec::new();
    parser.consume_into(0, &mut values);
    while !parser.is_eof() {
        let mut rest = Vec::new();
        parser.consume_into(0, &mut rest);
        // Trailing whitespace is allowed after the component.
        if rest.iter().any(|component| !component.is_whitespace()) {
            let span = ByteSpan::new(0, parser.input_len);
            return OneComponentValue::Error(parser.diagnostic(CssErrorKind::ExtraInput, span));
        }
    }
    if values.len() == 1 {
        OneComponentValue::Value(values.remove(0))
    } else {
        let span = ByteSpan::new(0, parser.input_len);
        OneComponentValue::Error(parser.diagnostic(CssErrorKind::ExtraInput, span))
    }
}

/// Parses one declaration consuming all remaining tokens, including semicolons.
#[must_use]
pub fn parse_one_declaration(input: &str) -> OneDeclaration {
    parse_one_declaration_with(input, ParseOptions::default())
}

/// Parses one declaration with explicit limits.
#[must_use]
pub fn parse_one_declaration_with(input: &str, options: ParseOptions) -> OneDeclaration {
    let mut parser = Parser::new(input, options);
    parser.skip_whitespace();
    if parser.is_eof() {
        let span = ByteSpan::empty(parser.input_len);
        return OneDeclaration::Error(parser.diagnostic(CssErrorKind::Empty, span));
    }
    let start = parser
        .tokens
        .get(parser.index)
        .map_or(parser.input_len, |token| token.span.start());
    if !matches!(parser.peek_kind(), TokenKind::Ident(_)) {
        let end = parser.input_len;
        return OneDeclaration::Error(
            parser.diagnostic(CssErrorKind::Invalid, ByteSpan::new(start, end)),
        );
    }
    let token = parser.take_raw();
    let name = match token.kind {
        TokenKind::Ident(name) => name,
        _ => String::new(),
    };
    parser.skip_whitespace();
    if !matches!(parser.peek_kind(), TokenKind::Colon) {
        return OneDeclaration::Error(parser.diagnostic(
            CssErrorKind::Invalid,
            ByteSpan::new(start, parser.input_len),
        ));
    }
    parser.index += 1;
    let mut value = Vec::new();
    while !parser.is_eof() {
        parser.consume_into(0, &mut value);
    }
    let (value, important) = Parser::process_important(value);
    let end = parser.input_len;
    OneDeclaration::Declaration(Declaration {
        name,
        value,
        important,
        span: ByteSpan::new(start, end),
    })
}

/// Parses a rule list (CDO/CDC are ordinary tokens).
#[must_use]
pub fn parse_rule_list(input: &str) -> RuleListResult {
    parse_rule_list_with(input, ParseOptions::default())
}

/// Parses a rule list with explicit limits.
#[must_use]
pub fn parse_rule_list_with(input: &str, options: ParseOptions) -> RuleListResult {
    let mut parser = Parser::new(input, options);
    parser.parse_rule_list_internal(false)
}

/// Parses a stylesheet (top-level CDO/CDC are ignored).
#[must_use]
pub fn parse_stylesheet(input: &str) -> RuleListResult {
    parse_stylesheet_with(input, ParseOptions::default())
}

/// Parses a stylesheet with explicit limits.
#[must_use]
pub fn parse_stylesheet_with(input: &str, options: ParseOptions) -> RuleListResult {
    let mut parser = Parser::new(input, options);
    parser.parse_rule_list_internal(true)
}

/// Parses one rule, rejecting extra input after it.
#[must_use]
pub fn parse_one_rule(input: &str) -> OneRule {
    parse_one_rule_with(input, ParseOptions::default())
}

/// Parses one rule with explicit limits.
#[must_use]
pub fn parse_one_rule_with(input: &str, options: ParseOptions) -> OneRule {
    let mut parser = Parser::new(input, options);
    parser.skip_whitespace();
    if parser.is_eof() {
        let span = ByteSpan::empty(parser.input_len);
        return OneRule::Error(parser.diagnostic(CssErrorKind::Empty, span));
    }
    let rule = if matches!(parser.peek_kind(), TokenKind::AtKeyword(_)) {
        Ok(Rule::At(parser.parse_at_rule_from_current()))
    } else {
        parser
            .parse_qualified_rule_from_current()
            .map(Rule::Qualified)
    };
    let rule = match rule {
        Ok(rule) => rule,
        Err(diagnostic) => return OneRule::Error(diagnostic),
    };
    parser.skip_whitespace();
    if !parser.is_eof() {
        let span = ByteSpan::new(0, parser.input_len);
        return OneRule::Error(parser.diagnostic(CssErrorKind::ExtraInput, span));
    }
    OneRule::Rule(rule)
}

/// Parses a declaration list (declarations and at-rules; invalid constructs recover to `;`).
#[must_use]
pub fn parse_declaration_list(input: &str) -> DeclarationListResult {
    parse_declaration_list_with(input, ParseOptions::default())
}

/// Parses a declaration list with explicit limits.
#[must_use]
pub fn parse_declaration_list_with(input: &str, options: ParseOptions) -> DeclarationListResult {
    let mut parser = Parser::new(input, options);
    let (entries, diagnostics, dropped_diagnostics) = parser.parse_declaration_list_internal(false);
    let mapped = entries
        .into_iter()
        .map(|entry| match entry {
            BlockEntry::Declaration(declaration) => DeclarationEntry::Declaration(declaration),
            BlockEntry::AtRule(at_rule) => DeclarationEntry::AtRule(at_rule),
            BlockEntry::QualifiedRule(rule) => {
                DeclarationEntry::Invalid(CssDiagnostic::new(CssErrorKind::Invalid, rule.span))
            }
            BlockEntry::Invalid(diagnostic) => DeclarationEntry::Invalid(diagnostic),
        })
        .collect();
    DeclarationListResult {
        entries: mapped,
        diagnostics,
        dropped_diagnostics,
    }
}

/// Parses block contents (declarations, at-rules, and qualified rules).
#[must_use]
pub fn parse_block_contents(input: &str) -> BlockContentsResult {
    parse_block_contents_with(input, ParseOptions::default())
}

/// Parses block contents with explicit limits.
#[must_use]
pub fn parse_block_contents_with(input: &str, options: ParseOptions) -> BlockContentsResult {
    let mut parser = Parser::new(input, options);
    let (entries, diagnostics, dropped_diagnostics) = parser.parse_declaration_list_internal(true);
    BlockContentsResult {
        entries,
        diagnostics,
        dropped_diagnostics,
    }
}
