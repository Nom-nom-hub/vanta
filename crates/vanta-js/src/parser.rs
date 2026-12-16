//! Recursive-descent parser with early errors for the Phase 6 subset.

use std::collections::HashMap;

use crate::ast::*;
use crate::source::{ParseError, ParseErrorKind, SourceFile, Span};
use crate::token::{Keyword, Punct, Token, TokenKind, tokenize};

/// Parser limits.
#[derive(Debug, Clone, Copy)]
pub struct ParserOptions {
    /// Maximum expression/statement nesting depth.
    pub max_depth: usize,
}

impl Default for ParserOptions {
    fn default() -> Self {
        Self { max_depth: 128 }
    }
}

/// Parses a script into an AST.
///
/// # Errors
/// Returns the first syntax or early error with a source span.
pub fn parse_script(source: &SourceFile) -> Result<Program, ParseError> {
    parse_script_with(source, ParserOptions::default())
}

/// Parses a script with explicit options.
///
/// # Errors
/// Returns the first syntax or early error with a source span.
pub fn parse_script_with(
    source: &SourceFile,
    options: ParserOptions,
) -> Result<Program, ParseError> {
    let tokens = tokenize(source)?;
    let mut parser = Parser {
        source,
        tokens,
        pos: 0,
        depth: 0,
        max_depth: options.max_depth,
        strict: false,
        function_depth: 0,
        loop_depth: 0,
        switch_depth: 0,
        labels: Vec::new(),
        scopes: vec![HashMap::new()],
    };
    let mut body = Vec::new();
    parser.parse_directive_prologue(&mut body)?;
    while !parser.at_eof() {
        body.push(parser.parse_statement()?);
    }
    Ok(Program {
        body,
        strict: parser.strict,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclKind {
    Let,
    Const,
    Function,
    Var,
}

struct Parser<'a> {
    source: &'a SourceFile,
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
    max_depth: usize,
    strict: bool,
    function_depth: usize,
    loop_depth: usize,
    switch_depth: usize,
    labels: Vec<(String, bool)>,
    scopes: Vec<HashMap<String, DeclKind>>,
}

impl<'a> Parser<'a> {
    fn token(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn peek(&self, offset: usize) -> &Token {
        let index = (self.pos + offset).min(self.tokens.len() - 1);
        &self.tokens[index]
    }

    fn at_eof(&self) -> bool {
        matches!(self.token().kind, TokenKind::Eof)
    }

    fn bump(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        token
    }

    fn eat_keyword(&mut self, keyword: Keyword) -> bool {
        if self.token().is_keyword(keyword) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_punct(&mut self, punct: Punct) -> bool {
        if self.token().is_punct(punct) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn is_contextual(&self, word: &str) -> bool {
        matches!(&self.token().kind, TokenKind::Ident(name) if name == word)
    }

    fn error(&self, message: impl Into<String>, span: Span) -> ParseError {
        ParseError::new(ParseErrorKind::Syntax, message, span, self.source)
    }

    fn early(&self, message: impl Into<String>, span: Span) -> ParseError {
        ParseError::new(ParseErrorKind::Early, message, span, self.source)
    }

    fn expect_punct(&mut self, punct: Punct, what: &str) -> Result<Token, ParseError> {
        if self.token().is_punct(punct) {
            Ok(self.bump())
        } else {
            Err(self.error(
                format!("expected {what}, found {}", describe_token(self.token())),
                self.token().span,
            ))
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<(String, Span), ParseError> {
        let token = self.token().clone();
        match token.kind {
            TokenKind::Ident(name) => {
                self.bump();
                Ok((name, token.span))
            }
            _ => Err(self.error(
                format!("expected {what}, found {}", describe_token(&token)),
                token.span,
            )),
        }
    }

    fn enter_depth(&mut self, span: Span) -> Result<(), ParseError> {
        if self.depth >= self.max_depth {
            return Err(self.error(
                format!("maximum parser nesting depth ({}) exceeded", self.max_depth),
                span,
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn unsupported(&self, what: &str) -> ParseError {
        self.error(
            format!("{what} is not supported in the Phase 6 JS subset"),
            self.token().span,
        )
    }

    fn parse_directive_prologue(&mut self, out: &mut Vec<Stmt>) -> Result<(), ParseError> {
        while let TokenKind::String(value) = self.token().kind.clone() {
            let span = self.token().span;
            let next = self.peek(1);
            let ends_statement = next.is_punct(Punct::Semicolon)
                || next.line_break_before
                || next.is_punct(Punct::RBrace)
                || matches!(next.kind, TokenKind::Eof);
            if !ends_statement {
                break;
            }
            self.bump();
            self.eat_punct(Punct::Semicolon);
            if value == "use strict" {
                self.strict = true;
            }
            out.push(Stmt {
                kind: StmtKind::Expr(Expr {
                    kind: ExprKind::String(value),
                    span,
                }),
                span,
            });
        }
        Ok(())
    }

    fn parse_statement(&mut self) -> Result<Stmt, ParseError> {
        let start = self.token().span;
        self.enter_depth(start)?;
        let result = self.parse_statement_inner();
        self.leave_depth();
        result
    }

    fn parse_statement_inner(&mut self) -> Result<Stmt, ParseError> {
        let token = self.token().clone();
        let start = token.span;
        match &token.kind {
            TokenKind::Punct(Punct::Semicolon) => {
                self.bump();
                Ok(Stmt {
                    kind: StmtKind::Empty,
                    span: start,
                })
            }
            TokenKind::Punct(Punct::LBrace) => {
                let stmts = self.parse_block()?;
                Ok(Stmt {
                    kind: StmtKind::Block(stmts),
                    span: start,
                })
            }
            TokenKind::Keyword(Keyword::Var) => self.parse_var_statement(VarKind::Var),
            TokenKind::Keyword(Keyword::Let) => self.parse_var_statement(VarKind::Let),
            TokenKind::Keyword(Keyword::Const) => self.parse_var_statement(VarKind::Const),
            TokenKind::Keyword(Keyword::Function) => self.parse_function_declaration(),
            TokenKind::Keyword(Keyword::If) => self.parse_if(),
            TokenKind::Keyword(Keyword::While) => self.parse_while(),
            TokenKind::Keyword(Keyword::Do) => self.parse_do_while(),
            TokenKind::Keyword(Keyword::For) => self.parse_for(),
            TokenKind::Keyword(Keyword::Return) => self.parse_return(),
            TokenKind::Keyword(Keyword::Break) => self.parse_break_continue(true),
            TokenKind::Keyword(Keyword::Continue) => self.parse_break_continue(false),
            TokenKind::Keyword(Keyword::Throw) => self.parse_throw(),
            TokenKind::Keyword(Keyword::Try) => self.parse_try(),
            TokenKind::Keyword(Keyword::Switch) => self.parse_switch(),
            TokenKind::Keyword(Keyword::Debugger) => {
                self.bump();
                self.consume_semicolon("after debugger")?;
                Ok(Stmt {
                    kind: StmtKind::Debugger,
                    span: start,
                })
            }
            TokenKind::Keyword(Keyword::Class) => self.parse_class_declaration(),
            TokenKind::Keyword(Keyword::Import) => Err(self.unsupported("import declarations")),
            TokenKind::Keyword(Keyword::Export) => Err(self.unsupported("export declarations")),
            TokenKind::Keyword(Keyword::With) => Err(self.unsupported("with statements")),
            TokenKind::Keyword(Keyword::Async) if self.peek(1).is_keyword(Keyword::Function) => {
                let after_async = self.bump().span;
                let mut stmt = self.parse_function_declaration()?;
                if let StmtKind::Function(function) = &mut stmt.kind {
                    function.is_async = true;
                    function.span = after_async.join(function.span);
                }
                stmt.span = after_async.join(stmt.span);
                Ok(stmt)
            }
            TokenKind::Ident(_) if self.peek(1).is_punct(Punct::Colon) => self.parse_labeled(),
            _ => {
                let expr = self.parse_expression()?;
                let end = expr.span;
                self.consume_semicolon("after expression")?;
                Ok(Stmt {
                    kind: StmtKind::Expr(expr),
                    span: start.join(end),
                })
            }
        }
    }

    fn parse_labeled(&mut self) -> Result<Stmt, ParseError> {
        let (label, label_span) = self.expect_ident("label")?;
        self.expect_punct(Punct::Colon, "':'")?;
        if self.labels.iter().any(|(existing, _)| existing == &label) {
            return Err(self.early(format!("duplicate label '{label}'"), label_span));
        }
        let is_loop = self.lookahead_starts_loop();
        self.labels.push((label.clone(), is_loop));
        let body = self.parse_statement()?;
        self.labels.pop();
        let span = label_span.join(body.span);
        Ok(Stmt {
            kind: StmtKind::Labeled {
                label,
                body: Box::new(body),
            },
            span,
        })
    }

    fn lookahead_starts_loop(&self) -> bool {
        let mut index = self.pos;
        loop {
            let Some(token) = self.tokens.get(index) else {
                return false;
            };
            match &token.kind {
                TokenKind::Keyword(Keyword::While)
                | TokenKind::Keyword(Keyword::Do)
                | TokenKind::Keyword(Keyword::For) => return true,
                TokenKind::Ident(_)
                    if self
                        .tokens
                        .get(index + 1)
                        .is_some_and(|next| next.is_punct(Punct::Colon)) =>
                {
                    index += 2;
                }
                _ => return false,
            }
        }
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        self.expect_punct(Punct::LBrace, "'{'")?;
        self.scopes.push(HashMap::new());
        let result = (|| {
            let mut stmts = Vec::new();
            while !self.token().is_punct(Punct::RBrace) {
                if self.at_eof() {
                    return Err(self.error("unterminated block: expected '}'", self.token().span));
                }
                stmts.push(self.parse_statement()?);
            }
            self.expect_punct(Punct::RBrace, "'}'")?;
            Ok(stmts)
        })();
        self.scopes.pop();
        result
    }

    fn declare_lexical(
        &mut self,
        name: &str,
        span: Span,
        kind: DeclKind,
    ) -> Result<(), ParseError> {
        let Some(scope) = self.scopes.last_mut() else {
            return Ok(());
        };
        if let Some(existing) = scope.get(name) {
            let label = match existing {
                DeclKind::Let => "let",
                DeclKind::Const => "const",
                DeclKind::Function => "function",
                DeclKind::Var => "var",
            };
            return Err(self.early(
                format!("identifier '{name}' is already declared in this scope ({label})"),
                span,
            ));
        }
        scope.insert(name.to_string(), kind);
        Ok(())
    }

    fn declare_var(&mut self, name: &str, span: Span) -> Result<(), ParseError> {
        for scope in self.scopes.iter().rev() {
            if let Some(existing) = scope.get(name) {
                match existing {
                    DeclKind::Let | DeclKind::Const => {
                        return Err(self.early(
                            format!("identifier '{name}' is already declared in this scope"),
                            span,
                        ));
                    }
                    DeclKind::Function | DeclKind::Var => {}
                }
            }
        }
        Ok(())
    }

    fn parse_var_statement(&mut self, kind: VarKind) -> Result<Stmt, ParseError> {
        let start = self.token().span;
        self.bump();
        let decls = self.parse_var_declarators(kind, false)?;
        self.consume_semicolon("after variable declaration")?;
        let end = decls.last().map_or(start, |decl| decl.span);
        Ok(Stmt {
            kind: StmtKind::VarDecl { kind, decls },
            span: start.join(end),
        })
    }

    fn parse_var_declarators(
        &mut self,
        kind: VarKind,
        in_for: bool,
    ) -> Result<Vec<VarDeclarator>, ParseError> {
        let mut decls = Vec::new();
        loop {
            let start_span = self.token().span;
            let pattern = self.parse_binding_pattern()?;
            let names = pattern_names(&pattern);
            if self.strict {
                for name in &names {
                    if name == "eval" || name == "arguments" {
                        return Err(self.early(
                            format!("binding '{name}' is not allowed in strict mode"),
                            start_span,
                        ));
                    }
                }
            }
            let init = if self.eat_punct(Punct::Assign) {
                Some(self.parse_assignment()?)
            } else {
                if kind == VarKind::Const && !in_for {
                    let label = names
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "pattern".to_string());
                    return Err(self.early(
                        format!("missing initializer in const declaration '{label}'"),
                        start_span,
                    ));
                }
                None
            };
            self.declare_pattern(&pattern, kind)?;
            decls.push(VarDeclarator {
                pattern,
                init,
                span: start_span.join(self.tokens[self.pos.saturating_sub(1)].span),
            });
            if !self.eat_punct(Punct::Comma) {
                break;
            }
        }
        Ok(decls)
    }

    fn declare_pattern(&mut self, pattern: &Pattern, kind: VarKind) -> Result<(), ParseError> {
        for name in pattern_names(pattern) {
            match kind {
                VarKind::Let => {
                    self.declare_lexical(&name, pattern_span(pattern), DeclKind::Let)?
                }
                VarKind::Const => {
                    self.declare_lexical(&name, pattern_span(pattern), DeclKind::Const)?
                }
                VarKind::Var => self.declare_var(&name, pattern_span(pattern))?,
            }
        }
        Ok(())
    }

    fn parse_binding_pattern(&mut self) -> Result<Pattern, ParseError> {
        let start = self.token().span;
        match self.token().kind.clone() {
            TokenKind::Ident(name) => {
                self.bump();
                Ok(Pattern::Ident { name, span: start })
            }
            TokenKind::Punct(Punct::LBracket) => self.parse_array_pattern(start),
            TokenKind::Punct(Punct::LBrace) => self.parse_object_pattern(start),
            _ => Err(self.error(
                format!(
                    "expected binding pattern, found {}",
                    describe_token(self.token())
                ),
                start,
            )),
        }
    }

    fn parse_array_pattern(&mut self, start: Span) -> Result<Pattern, ParseError> {
        self.expect_punct(Punct::LBracket, "'['")?;
        let mut elements = Vec::new();
        loop {
            if self.token().is_punct(Punct::RBracket) {
                break;
            }
            if self.eat_punct(Punct::Comma) {
                elements.push(None);
                continue;
            }
            let elem_start = self.token().span;
            if self.eat_punct(Punct::Ellipsis) {
                let target = self.parse_binding_pattern()?;
                let span = elem_start.join(pattern_span(&target));
                elements.push(Some(Pattern::Rest {
                    target: Box::new(target),
                    span,
                }));
                if self.eat_punct(Punct::Comma) {
                    continue;
                }
                break;
            }
            let mut pattern = self.parse_binding_pattern()?;
            if self.eat_punct(Punct::Assign) {
                let default = self.parse_assignment()?;
                let span = elem_start.join(default.span);
                pattern = Pattern::Default {
                    target: Box::new(pattern),
                    default: Box::new(default),
                    span,
                };
            }
            elements.push(Some(pattern));
            if self.eat_punct(Punct::Comma) {
                if self.token().is_punct(Punct::RBracket) {
                    break;
                }
                continue;
            }
            break;
        }
        let close = self.expect_punct(Punct::RBracket, "']'")?;
        Ok(Pattern::Array {
            elements,
            span: start.join(close.span),
        })
    }

    fn parse_object_pattern(&mut self, start: Span) -> Result<Pattern, ParseError> {
        self.expect_punct(Punct::LBrace, "'{'")?;
        let mut properties = Vec::new();
        loop {
            if self.token().is_punct(Punct::RBrace) {
                break;
            }
            let prop_start = self.token().span;
            if self.eat_punct(Punct::Ellipsis) {
                let pattern = self.parse_binding_pattern()?;
                let span = prop_start.join(pattern_span(&pattern));
                properties.push(PatternProperty::Rest { pattern, span });
                if self.eat_punct(Punct::Comma) {
                    continue;
                }
                break;
            }
            let (key, computed) = if self.eat_punct(Punct::LBracket) {
                let expr = self.parse_assignment()?;
                self.expect_punct(Punct::RBracket, "']'")?;
                (String::new(), Some(expr))
            } else {
                let token = self.token().clone();
                let key = match token.kind {
                    TokenKind::Ident(name) => {
                        self.bump();
                        name
                    }
                    TokenKind::Keyword(keyword) => {
                        self.bump();
                        keyword_text(keyword).to_string()
                    }
                    TokenKind::String(value) => {
                        self.bump();
                        value
                    }
                    TokenKind::Number(value) => {
                        self.bump();
                        crate::value::number_to_string(value)
                    }
                    _ => {
                        return Err(self.error(
                            format!("invalid destructuring key {}", describe_token(&token)),
                            token.span,
                        ));
                    }
                };
                (key, None)
            };
            let mut pattern = if self.eat_punct(Punct::Colon) {
                self.parse_binding_pattern()?
            } else {
                if computed.is_some() {
                    return Err(self.error(
                        "computed destructuring property requires ':'",
                        self.token().span,
                    ));
                }
                Pattern::Ident {
                    name: key.clone(),
                    span: prop_start,
                }
            };
            if self.eat_punct(Punct::Assign) {
                let default = self.parse_assignment()?;
                let span = prop_start.join(default.span);
                pattern = Pattern::Default {
                    target: Box::new(pattern),
                    default: Box::new(default),
                    span,
                };
            }
            let span = prop_start.join(pattern_span(&pattern));
            properties.push(PatternProperty::Key {
                key,
                computed,
                pattern,
                span,
            });
            if self.eat_punct(Punct::Comma) {
                if self.token().is_punct(Punct::RBrace) {
                    break;
                }
                continue;
            }
            break;
        }
        let close = self.expect_punct(Punct::RBrace, "'}'")?;
        Ok(Pattern::Object {
            properties,
            span: start.join(close.span),
        })
    }

    fn parse_function_declaration(&mut self) -> Result<Stmt, ParseError> {
        let start = self.token().span;
        let function = self.parse_function(true, false)?;
        if let Some(name) = &function.name {
            self.declare_lexical(name, function.span, DeclKind::Function)?;
        }
        let span = start.join(function.span);
        Ok(Stmt {
            kind: StmtKind::Function(function),
            span,
        })
    }

    fn parse_function(
        &mut self,
        is_declaration: bool,
        is_async: bool,
    ) -> Result<FunctionNode, ParseError> {
        let start = self.token().span;
        if !self.eat_keyword(Keyword::Function) {
            return Err(self.error("expected 'function'", start));
        }
        let is_generator = self.eat_punct(Punct::Star);
        let name = if let TokenKind::Ident(name) = self.token().kind.clone() {
            self.bump();
            Some(name)
        } else if is_declaration {
            return Err(self.error("function declaration requires a name", self.token().span));
        } else {
            None
        };
        self.expect_punct(Punct::LParen, "'('")?;
        let params = self.parse_parameters()?;
        self.expect_punct(Punct::RParen, "')'")?;
        self.parse_function_body(name, params, start, is_async, is_generator)
    }

    fn parse_method_function(
        &mut self,
        name: Option<String>,
        start: Span,
        is_async: bool,
        is_generator: bool,
    ) -> Result<FunctionNode, ParseError> {
        self.expect_punct(Punct::LParen, "'('")?;
        let params = self.parse_parameters()?;
        self.expect_punct(Punct::RParen, "')'")?;
        self.parse_function_body(name, params, start, is_async, is_generator)
    }

    fn parse_function_body(
        &mut self,
        name: Option<String>,
        params: Vec<Param>,
        start: Span,
        is_async: bool,
        is_generator: bool,
    ) -> Result<FunctionNode, ParseError> {
        let outer_strict = self.strict;
        let outer_function_depth = self.function_depth;
        let outer_loop = self.loop_depth;
        let outer_switch = self.switch_depth;
        let outer_labels = std::mem::take(&mut self.labels);
        let outer_scopes = std::mem::replace(&mut self.scopes, vec![HashMap::new()]);
        self.function_depth += 1;
        self.loop_depth = 0;
        self.switch_depth = 0;
        self.strict = outer_strict;
        let result = (|| -> Result<(Vec<Stmt>, bool, Span), ParseError> {
            if !self.token().is_punct(Punct::LBrace) {
                return Err(self.error("expected '{' to start function body", self.token().span));
            }
            if let Some(scope) = self.scopes.last_mut() {
                for param in &params {
                    for bound in pattern_names(&param.pattern) {
                        scope.insert(bound, DeclKind::Var);
                    }
                }
            }
            self.expect_punct(Punct::LBrace, "'{'")?;
            let mut body = Vec::new();
            self.parse_directive_prologue(&mut body)?;
            self.check_duplicate_params(&params, start)?;
            while !self.token().is_punct(Punct::RBrace) {
                if self.at_eof() {
                    return Err(self.error(
                        "unterminated function body: expected '}'",
                        self.token().span,
                    ));
                }
                body.push(self.parse_statement()?);
            }
            let close = self.expect_punct(Punct::RBrace, "'}'")?;
            let strict = self.strict;
            Ok((body, strict, start.join(close.span)))
        })();
        self.function_depth = outer_function_depth;
        self.loop_depth = outer_loop;
        self.switch_depth = outer_switch;
        self.labels = outer_labels;
        self.scopes = outer_scopes;
        self.strict = outer_strict;
        let (body, strict, span) = result?;
        Ok(FunctionNode {
            name,
            params,
            body,
            strict,
            is_async,
            is_generator,
            span,
        })
    }

    fn parse_parameters(&mut self) -> Result<Vec<Param>, ParseError> {
        let mut params = Vec::new();
        if self.token().is_punct(Punct::RParen) {
            return Ok(params);
        }
        loop {
            let start = self.token().span;
            if self.eat_punct(Punct::Ellipsis) {
                let target = self.parse_binding_pattern()?;
                let span = start.join(pattern_span(&target));
                params.push(Param {
                    pattern: Pattern::Rest {
                        target: Box::new(target),
                        span,
                    },
                    default: None,
                    span,
                });
                if self.eat_punct(Punct::Comma) {
                    if self.token().is_punct(Punct::RParen) {
                        break;
                    }
                    return Err(self.error("rest parameter must be last", self.token().span));
                }
                break;
            }
            let pattern = self.parse_binding_pattern()?;
            let default = if self.eat_punct(Punct::Assign) {
                Some(self.parse_assignment()?)
            } else {
                None
            };
            let span = start.join(self.tokens[self.pos.saturating_sub(1)].span);
            params.push(Param {
                pattern,
                default,
                span,
            });
            if self.eat_punct(Punct::Comma) {
                if self.token().is_punct(Punct::RParen) {
                    break;
                }
                continue;
            }
            break;
        }
        Ok(params)
    }

    fn parse_class_declaration(&mut self) -> Result<Stmt, ParseError> {
        let start = self.token().span;
        let class = self.parse_class(true)?;
        if let Some(name) = &class.name {
            self.declare_lexical(name, class.span, DeclKind::Let)?;
        }
        let span = start.join(class.span);
        Ok(Stmt {
            kind: StmtKind::Class(class),
            span,
        })
    }

    fn parse_class(&mut self, is_declaration: bool) -> Result<ClassNode, ParseError> {
        let start = self.token().span;
        if !self.eat_keyword(Keyword::Class) {
            return Err(self.error("expected 'class'", start));
        }
        let name = if let TokenKind::Ident(name) = self.token().kind.clone() {
            self.bump();
            Some(name)
        } else if is_declaration {
            return Err(self.error("class declaration requires a name", self.token().span));
        } else {
            None
        };
        let super_class = if self.eat_keyword(Keyword::Extends) {
            Some(Box::new(self.parse_lhs()?))
        } else {
            None
        };
        self.expect_punct(Punct::LBrace, "'{'")?;
        let mut methods = Vec::new();
        let mut fields = Vec::new();
        let mut static_blocks = Vec::new();
        while !self.token().is_punct(Punct::RBrace) {
            if self.at_eof() {
                return Err(self.error("unterminated class body: expected '}'", self.token().span));
            }
            if self.eat_punct(Punct::Semicolon) {
                continue;
            }
            let method_start = self.token().span;
            let mut is_static = false;
            if self.is_contextual("static")
                && !self.peek(1).is_punct(Punct::LParen)
                && !self.peek(1).is_punct(Punct::Assign)
            {
                self.bump();
                is_static = true;
            }
            if is_static && self.token().is_punct(Punct::LBrace) {
                let block = self.parse_block()?;
                static_blocks.push(block);
                continue;
            }
            let mut kind = if is_static {
                MethodKind::StaticMethod
            } else {
                MethodKind::Method
            };
            if (self.is_contextual("get") || self.is_contextual("set"))
                && !self.peek(1).is_punct(Punct::LParen)
                && !self.peek(1).is_punct(Punct::Assign)
            {
                let is_get = self.is_contextual("get");
                self.bump();
                kind = if is_get {
                    MethodKind::Getter
                } else {
                    MethodKind::Setter
                };
            }
            let mut method_async = false;
            let mut method_generator = false;
            if self.token().is_keyword(Keyword::Async)
                && !self.peek(1).is_punct(Punct::LParen)
                && !self.peek(1).is_punct(Punct::Colon)
            {
                self.bump();
                method_async = true;
            }
            if self.eat_punct(Punct::Star) {
                method_generator = true;
            }
            let (key, computed) = self.parse_class_key()?;
            if !self.token().is_punct(Punct::LParen) {
                let value = if self.eat_punct(Punct::Assign) {
                    Some(self.parse_assignment()?)
                } else {
                    None
                };
                self.eat_punct(Punct::Semicolon);
                let end = self.tokens[self.pos.saturating_sub(1)].span;
                fields.push(ClassField {
                    key,
                    computed,
                    value,
                    is_static,
                    span: method_start.join(end),
                });
                continue;
            }
            if !is_static
                && kind == MethodKind::Method
                && key == "constructor"
                && computed.is_none()
            {
                kind = MethodKind::Constructor;
            }
            let mut function = self.parse_method_function(
                Some(key.clone()),
                method_start,
                method_async,
                method_generator,
            )?;
            function.strict = true;
            let span = method_start.join(function.span);
            methods.push(ClassMethod {
                key,
                computed,
                kind,
                function,
                span,
            });
        }
        let close = self.expect_punct(Punct::RBrace, "'}'")?;
        Ok(ClassNode {
            name,
            super_class,
            methods,
            fields,
            static_blocks,
            span: start.join(close.span),
        })
    }

    fn parse_class_key(&mut self) -> Result<(String, Option<Expr>), ParseError> {
        if self.eat_punct(Punct::LBracket) {
            let expr = self.parse_assignment()?;
            self.expect_punct(Punct::RBracket, "']'")?;
            return Ok((String::new(), Some(expr)));
        }
        let token = self.token().clone();
        let key = match token.kind {
            TokenKind::Ident(name) => {
                self.bump();
                name
            }
            TokenKind::Keyword(keyword) => {
                self.bump();
                keyword_text(keyword).to_string()
            }
            TokenKind::String(value) => {
                self.bump();
                value
            }
            TokenKind::Number(value) => {
                self.bump();
                crate::value::number_to_string(value)
            }
            TokenKind::BigInt(value) => {
                self.bump();
                value.to_string()
            }
            _ => {
                return Err(self.error(
                    format!("invalid class member name {}", describe_token(&token)),
                    token.span,
                ));
            }
        };
        Ok((key, None))
    }

    fn parse_if(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        self.expect_punct(Punct::LParen, "'('")?;
        let test = self.parse_expression()?;
        self.expect_punct(Punct::RParen, "')'")?;
        let consequent = self.parse_statement()?;
        let alternate = if self.eat_keyword(Keyword::Else) {
            Some(Box::new(self.parse_statement()?))
        } else {
            None
        };
        let end = alternate.as_ref().map_or(consequent.span, |alt| alt.span);
        Ok(Stmt {
            kind: StmtKind::If {
                test,
                consequent: Box::new(consequent),
                alternate,
            },
            span: start.join(end),
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        self.expect_punct(Punct::LParen, "'('")?;
        let test = self.parse_expression()?;
        self.expect_punct(Punct::RParen, "')'")?;
        self.loop_depth += 1;
        let body = self.parse_statement();
        self.loop_depth -= 1;
        let body = body?;
        let span = start.join(body.span);
        Ok(Stmt {
            kind: StmtKind::While {
                test,
                body: Box::new(body),
            },
            span,
        })
    }

    fn parse_do_while(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        self.loop_depth += 1;
        let body = self.parse_statement();
        self.loop_depth -= 1;
        let body = body?;
        if !self.eat_keyword(Keyword::While) {
            return Err(self.error("expected 'while' after do body", self.token().span));
        }
        self.expect_punct(Punct::LParen, "'('")?;
        let test = self.parse_expression()?;
        let close = self.expect_punct(Punct::RParen, "')'")?;
        self.eat_punct(Punct::Semicolon);
        Ok(Stmt {
            kind: StmtKind::DoWhile {
                body: Box::new(body),
                test,
            },
            span: start.join(close.span),
        })
    }

    fn parse_for(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        if self.eat_keyword(Keyword::Await) {
            // `for await (...)` parses like `for (...)`.
        }
        self.expect_punct(Punct::LParen, "'('")?;
        if self.eat_punct(Punct::Semicolon) {
            let test = if self.token().is_punct(Punct::Semicolon) {
                None
            } else {
                Some(self.parse_expression()?)
            };
            self.expect_punct(Punct::Semicolon, "';'")?;
            let update = if self.token().is_punct(Punct::RParen) {
                None
            } else {
                Some(self.parse_expression()?)
            };
            self.expect_punct(Punct::RParen, "')'")?;
            self.loop_depth += 1;
            let body = self.parse_statement();
            self.loop_depth -= 1;
            let body = body?;
            return Ok(Stmt {
                span: start.join(body.span),
                kind: StmtKind::For {
                    init: None,
                    test,
                    update,
                    body: Box::new(body),
                },
            });
        }
        if matches!(
            self.token().kind,
            TokenKind::Keyword(Keyword::Var | Keyword::Let | Keyword::Const)
        ) {
            let kind = match self.token().kind {
                TokenKind::Keyword(Keyword::Var) => VarKind::Var,
                TokenKind::Keyword(Keyword::Let) => VarKind::Let,
                _ => VarKind::Const,
            };
            self.bump();
            let loop_scope = kind != VarKind::Var;
            if loop_scope {
                self.scopes.push(HashMap::new());
            }
            let pattern = self.parse_binding_pattern()?;
            let pat_span = pattern_span(&pattern);
            if self.is_contextual("of") {
                self.declare_pattern(&pattern, kind)?;
                self.bump();
                let iterable = self.parse_expression()?;
                self.expect_punct(Punct::RParen, "')'")?;
                let target = match &pattern {
                    Pattern::Ident { name, span } => ForOfTarget::Name {
                        name: name.clone(),
                        span: *span,
                    },
                    _ => ForOfTarget::Pattern(pattern),
                };
                let result = self.finish_for_of(start, Some(kind), target, iterable);
                if loop_scope {
                    self.scopes.pop();
                }
                return result;
            }
            if self.token().is_keyword(Keyword::In) {
                self.declare_pattern(&pattern, kind)?;
                self.bump();
                let object = self.parse_expression()?;
                self.expect_punct(Punct::RParen, "')'")?;
                let target = match &pattern {
                    Pattern::Ident { name, span } => ForInTarget::Name {
                        name: name.clone(),
                        span: *span,
                    },
                    _ => ForInTarget::Pattern(pattern),
                };
                let result = self.finish_for_in(start, Some(kind), target, object);
                if loop_scope {
                    self.scopes.pop();
                }
                return result;
            }
            let init = if self.eat_punct(Punct::Assign) {
                Some(self.parse_assignment()?)
            } else {
                if kind == VarKind::Const {
                    return Err(self.early("missing initializer in const declaration", pat_span));
                }
                None
            };
            self.declare_pattern(&pattern, kind)?;
            let mut decls = vec![VarDeclarator {
                pattern,
                init,
                span: pat_span,
            }];
            while self.eat_punct(Punct::Comma) {
                let pattern = self.parse_binding_pattern()?;
                let span = pattern_span(&pattern);
                let init = if self.eat_punct(Punct::Assign) {
                    Some(self.parse_assignment()?)
                } else {
                    if kind == VarKind::Const {
                        return Err(self.early("missing initializer in const declaration", span));
                    }
                    None
                };
                self.declare_pattern(&pattern, kind)?;
                decls.push(VarDeclarator {
                    pattern,
                    init,
                    span,
                });
            }
            self.expect_punct(Punct::Semicolon, "';'")?;
            let test = if self.token().is_punct(Punct::Semicolon) {
                None
            } else {
                Some(self.parse_expression()?)
            };
            self.expect_punct(Punct::Semicolon, "';'")?;
            let update = if self.token().is_punct(Punct::RParen) {
                None
            } else {
                Some(self.parse_expression()?)
            };
            self.expect_punct(Punct::RParen, "')'")?;
            self.loop_depth += 1;
            let body = self.parse_statement();
            self.loop_depth -= 1;
            let body = body?;
            if loop_scope {
                self.scopes.pop();
            }
            return Ok(Stmt {
                span: start.join(body.span),
                kind: StmtKind::For {
                    init: Some(ForInit::Var { kind, decls }),
                    test,
                    update,
                    body: Box::new(body),
                },
            });
        }
        // Non-declaration for-in / for-of targets with a simple identifier.
        if matches!(self.token().kind, TokenKind::Ident(_))
            && (self.peek(1).is_keyword(Keyword::In) || self.peek(1).is_contextual("of"))
        {
            let (name, span) = self.expect_ident("loop target")?;
            let expr = Expr {
                kind: ExprKind::Ident(name),
                span,
            };
            if self.eat_keyword(Keyword::In) {
                let object = self.parse_expression()?;
                self.expect_punct(Punct::RParen, "')'")?;
                return self.finish_for_in(start, None, ForInTarget::Expr(expr), object);
            }
            self.bump(); // of
            let iterable = self.parse_expression()?;
            self.expect_punct(Punct::RParen, "')'")?;
            return self.finish_for_of(start, None, ForOfTarget::Expr(expr), iterable);
        }
        let expr = self.parse_expression()?;
        if self.token().is_keyword(Keyword::In) {
            self.bump();
            let object = self.parse_expression()?;
            self.expect_punct(Punct::RParen, "')'")?;
            return self.finish_for_in(start, None, ForInTarget::Expr(expr), object);
        }
        if self.is_contextual("of") {
            if !is_assign_target(&expr)
                && !matches!(expr.kind, ExprKind::Array(_) | ExprKind::Object(_))
            {
                return Err(self.early("invalid left-hand side in for-of", expr.span));
            }
            self.bump();
            let iterable = self.parse_expression()?;
            self.expect_punct(Punct::RParen, "')'")?;
            let target = if matches!(expr.kind, ExprKind::Array(_) | ExprKind::Object(_)) {
                match expr_to_pattern(&expr) {
                    Some(pattern) => ForOfTarget::Pattern(pattern),
                    None => ForOfTarget::Expr(expr),
                }
            } else {
                ForOfTarget::Expr(expr)
            };
            return self.finish_for_of(start, None, target, iterable);
        }
        self.expect_punct(Punct::Semicolon, "';'")?;
        let test = if self.token().is_punct(Punct::Semicolon) {
            None
        } else {
            Some(self.parse_expression()?)
        };
        self.expect_punct(Punct::Semicolon, "';'")?;
        let update = if self.token().is_punct(Punct::RParen) {
            None
        } else {
            Some(self.parse_expression()?)
        };
        self.expect_punct(Punct::RParen, "')'")?;
        self.loop_depth += 1;
        let body = self.parse_statement();
        self.loop_depth -= 1;
        let body = body?;
        Ok(Stmt {
            span: start.join(body.span),
            kind: StmtKind::For {
                init: Some(ForInit::Expr(expr)),
                test,
                update,
                body: Box::new(body),
            },
        })
    }

    fn finish_for_of(
        &mut self,
        start: Span,
        kind: Option<VarKind>,
        target: ForOfTarget,
        iterable: Expr,
    ) -> Result<Stmt, ParseError> {
        self.loop_depth += 1;
        let body = self.parse_statement();
        self.loop_depth -= 1;
        let body = body?;
        Ok(Stmt {
            span: start.join(body.span),
            kind: StmtKind::ForOf {
                kind,
                target,
                iterable,
                body: Box::new(body),
            },
        })
    }

    fn finish_for_in(
        &mut self,
        start: Span,
        kind: Option<VarKind>,
        target: ForInTarget,
        object: Expr,
    ) -> Result<Stmt, ParseError> {
        self.loop_depth += 1;
        let body = self.parse_statement();
        self.loop_depth -= 1;
        let body = body?;
        Ok(Stmt {
            span: start.join(body.span),
            kind: StmtKind::ForIn {
                kind,
                target,
                object,
                body: Box::new(body),
            },
        })
    }

    fn parse_return(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        if self.function_depth == 0 {
            return Err(self.early("return statement outside of a function", start));
        }
        let argument = if self.token().is_punct(Punct::Semicolon)
            || self.token().is_punct(Punct::RBrace)
            || self.at_eof()
            || self.token().line_break_before
        {
            None
        } else {
            Some(self.parse_expression()?)
        };
        self.consume_semicolon("after return")?;
        let end = argument.as_ref().map_or(start, |expr| expr.span);
        Ok(Stmt {
            kind: StmtKind::Return(argument),
            span: start.join(end),
        })
    }

    fn parse_break_continue(&mut self, is_break: bool) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        let keyword = if is_break { "break" } else { "continue" };
        let label = if !self.token().line_break_before {
            if let TokenKind::Ident(name) = self.token().kind.clone() {
                Some(name)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(name) = &label {
            let Some((_found, is_loop)) = self
                .labels
                .iter()
                .rev()
                .find(|(existing, _)| existing == name)
                .map(|(found, is_loop)| (found.clone(), *is_loop))
            else {
                return Err(self.early(
                    format!("{keyword} label '{name}' does not name an enclosing loop"),
                    start,
                ));
            };
            if !is_break && !is_loop {
                return Err(self.early(
                    format!("continue label '{name}' does not name an enclosing loop"),
                    start,
                ));
            }
            self.bump();
        } else {
            let allowed = if is_break {
                self.loop_depth > 0 || self.switch_depth > 0
            } else {
                self.loop_depth > 0
            };
            if !allowed {
                return Err(self.early(format!("{keyword} statement outside of a loop"), start));
            }
        }
        self.consume_semicolon("after break/continue")?;
        Ok(Stmt {
            kind: if is_break {
                StmtKind::Break(label)
            } else {
                StmtKind::Continue(label)
            },
            span: start,
        })
    }

    fn parse_throw(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        if self.token().line_break_before {
            return Err(self.error("illegal newline after throw", start));
        }
        let argument = self.parse_expression()?;
        let end = argument.span;
        self.consume_semicolon("after throw")?;
        Ok(Stmt {
            kind: StmtKind::Throw(argument),
            span: start.join(end),
        })
    }

    fn parse_try(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        let block = self.parse_block()?;
        let catch = if self.eat_keyword(Keyword::Catch) {
            let param = if self.eat_punct(Punct::LParen) {
                let pattern = self.parse_binding_pattern()?;
                self.expect_punct(Punct::RParen, "')'")?;
                Some(pattern)
            } else {
                None
            };
            let body = self.parse_block()?;
            Some((param, body))
        } else {
            None
        };
        let finally = if self.eat_keyword(Keyword::Finally) {
            Some(self.parse_block()?)
        } else {
            None
        };
        if catch.is_none() && finally.is_none() {
            return Err(self.error(
                "missing catch or finally after try block",
                self.token().span,
            ));
        }
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Stmt {
            kind: StmtKind::Try {
                block,
                catch,
                finally,
            },
            span: start.join(end),
        })
    }

    fn parse_switch(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        self.expect_punct(Punct::LParen, "'('")?;
        let discriminant = self.parse_expression()?;
        self.expect_punct(Punct::RParen, "')'")?;
        self.expect_punct(Punct::LBrace, "'{'")?;
        self.scopes.push(HashMap::new());
        self.switch_depth += 1;
        let result = (|| {
            let mut cases = Vec::new();
            let mut saw_default = false;
            while !self.token().is_punct(Punct::RBrace) {
                if self.at_eof() {
                    return Err(self.error("unterminated switch: expected '}'", self.token().span));
                }
                let test = if self.eat_keyword(Keyword::Case) {
                    let expr = self.parse_expression()?;
                    self.expect_punct(Punct::Colon, "':'")?;
                    Some(expr)
                } else if self.eat_keyword(Keyword::Default) {
                    if saw_default {
                        return Err(
                            self.early("duplicate default clause in switch", self.token().span)
                        );
                    }
                    saw_default = true;
                    self.expect_punct(Punct::Colon, "':'")?;
                    None
                } else {
                    return Err(
                        self.error("expected 'case' or 'default' in switch", self.token().span)
                    );
                };
                let mut body = Vec::new();
                while !self.token().is_punct(Punct::RBrace)
                    && !self.token().is_keyword(Keyword::Case)
                    && !self.token().is_keyword(Keyword::Default)
                {
                    body.push(self.parse_statement()?);
                }
                cases.push(SwitchCase { test, body });
            }
            self.expect_punct(Punct::RBrace, "'}'")?;
            Ok(cases)
        })();
        self.switch_depth -= 1;
        self.scopes.pop();
        let cases = result?;
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Stmt {
            kind: StmtKind::Switch {
                discriminant,
                cases,
            },
            span: start.join(end),
        })
    }

    fn consume_semicolon(&mut self, context: &str) -> Result<(), ParseError> {
        if self.eat_punct(Punct::Semicolon) {
            return Ok(());
        }
        if self.token().is_punct(Punct::RBrace) || self.at_eof() || self.token().line_break_before {
            return Ok(());
        }
        Err(self.error(
            format!(
                "expected ';' {context}, found {}",
                describe_token(self.token())
            ),
            self.token().span,
        ))
    }

    fn parse_expression(&mut self) -> Result<Expr, ParseError> {
        let start = self.token().span;
        let first = self.parse_assignment()?;
        if !self.token().is_punct(Punct::Comma) {
            return Ok(first);
        }
        let mut items = vec![first];
        while self.eat_punct(Punct::Comma) {
            items.push(self.parse_assignment()?);
        }
        let end = items.last().map_or(start, |expr| expr.span);
        Ok(Expr {
            kind: ExprKind::Sequence(items),
            span: start.join(end),
        })
    }

    fn parse_assignment(&mut self) -> Result<Expr, ParseError> {
        let start = self.token().span;
        self.enter_depth(start)?;
        let result = self.parse_assignment_inner();
        self.leave_depth();
        result
    }

    fn parse_assignment_inner(&mut self) -> Result<Expr, ParseError> {
        if let Some(arrow) = self.try_parse_arrow()? {
            return Ok(arrow);
        }
        let left = self.parse_conditional()?;
        if let Some(op) = assignment_op(&self.token().kind) {
            if matches!(left.kind, ExprKind::Array(_) | ExprKind::Object(_)) {
                if op != AssignOp::Assign {
                    return Err(self.early("invalid left-hand side in assignment", left.span));
                }
                let Some(pattern) = expr_to_pattern(&left) else {
                    return Err(self.early("invalid destructuring assignment target", left.span));
                };
                let op_span = self.token().span;
                self.bump();
                let right = self.parse_assignment()?;
                let span = left.span.join(op_span).join(right.span);
                return Ok(Expr {
                    kind: ExprKind::DestructureAssign {
                        pattern,
                        value: Box::new(right),
                    },
                    span,
                });
            }
            if !is_assign_target(&left) {
                return Err(self.early("invalid left-hand side in assignment", left.span));
            }
            if self.strict
                && matches!(&left.kind, ExprKind::Ident(name) if name == "eval" || name == "arguments")
            {
                return Err(self.early(
                    "assignment to eval or arguments is not allowed in strict mode",
                    left.span,
                ));
            }
            let op_span = self.token().span;
            self.bump();
            let right = self.parse_assignment()?;
            let span = left.span.join(op_span).join(right.span);
            return Ok(Expr {
                kind: ExprKind::Assign {
                    op,
                    target: Box::new(left),
                    value: Box::new(right),
                },
                span,
            });
        }
        Ok(left)
    }

    fn try_parse_arrow(&mut self) -> Result<Option<Expr>, ParseError> {
        let save = self.pos;
        let start_span = self.token().span;
        let mut is_async = false;
        if self.token().is_keyword(Keyword::Async)
            && !self.peek(1).line_break_before
            && (matches!(
                self.peek(1).kind,
                TokenKind::Ident(_) | TokenKind::Punct(Punct::LParen)
            ) || self.peek(1).is_punct(Punct::Arrow))
        {
            self.bump();
            is_async = true;
            if self.token().is_punct(Punct::Arrow) {
                self.pos = save;
                return Ok(None);
            }
        }
        let params = if matches!(self.token().kind, TokenKind::Ident(_)) {
            if !self.peek(1).is_punct(Punct::Arrow) || self.peek(1).line_break_before {
                self.pos = save;
                return Ok(None);
            }
            let (name, span) = self.expect_ident("parameter")?;
            vec![Param {
                pattern: Pattern::Ident { name, span },
                default: None,
                span,
            }]
        } else if self.token().is_punct(Punct::LParen) {
            self.bump();
            let params = match self.parse_parameters() {
                Ok(params) => params,
                Err(_) => {
                    self.pos = save;
                    return Ok(None);
                }
            };
            if !self.eat_punct(Punct::RParen) {
                self.pos = save;
                return Ok(None);
            }
            params
        } else {
            self.pos = save;
            return Ok(None);
        };
        if !self.token().is_punct(Punct::Arrow) || self.token().line_break_before {
            self.pos = save;
            return Ok(None);
        }
        let arrow_token = self.bump();
        self.check_duplicate_params(&params, start_span)?;
        let outer_strict = self.strict;
        let outer_function_depth = self.function_depth;
        let outer_loop = self.loop_depth;
        let outer_switch = self.switch_depth;
        let outer_labels = std::mem::take(&mut self.labels);
        let outer_scopes = std::mem::replace(&mut self.scopes, vec![HashMap::new()]);
        self.function_depth += 1;
        self.loop_depth = 0;
        self.switch_depth = 0;
        self.strict = outer_strict;
        if let Some(scope) = self.scopes.last_mut() {
            for param in &params {
                for bound in pattern_names(&param.pattern) {
                    scope.insert(bound, DeclKind::Var);
                }
            }
        }
        let result = (|| -> Result<(ArrowBody, bool, Span), ParseError> {
            if self.token().is_punct(Punct::LBrace) {
                let block_start = self.token().span;
                self.expect_punct(Punct::LBrace, "'{'")?;
                let mut body = Vec::new();
                self.parse_directive_prologue(&mut body)?;
                self.check_duplicate_params(&params, start_span)?;
                while !self.token().is_punct(Punct::RBrace) {
                    if self.at_eof() {
                        return Err(
                            self.error("unterminated arrow function body", self.token().span)
                        );
                    }
                    body.push(self.parse_statement()?);
                }
                let close = self.expect_punct(Punct::RBrace, "'}'")?;
                let strict = self.strict;
                Ok((ArrowBody::Block(body), strict, block_start.join(close.span)))
            } else {
                let expr = self.parse_assignment()?;
                let span = expr.span;
                let strict = self.strict;
                Ok((ArrowBody::Expr(Box::new(expr)), strict, span))
            }
        })();
        self.function_depth = outer_function_depth;
        self.loop_depth = outer_loop;
        self.switch_depth = outer_switch;
        self.labels = outer_labels;
        self.scopes = outer_scopes;
        self.strict = outer_strict;
        let (body, strict, body_span) = result?;
        let span = start_span.join(arrow_token.span).join(body_span);
        Ok(Some(Expr {
            kind: ExprKind::Arrow(ArrowFunction {
                params,
                body,
                strict,
                is_async,
                span,
            }),
            span,
        }))
    }

    fn check_duplicate_params(&self, params: &[Param], span: Span) -> Result<(), ParseError> {
        let has_default = params.iter().any(|param| param.default.is_some());
        if !self.strict && !has_default {
            return Ok(());
        }
        let mut seen = std::collections::HashSet::new();
        for param in params {
            for name in pattern_names(&param.pattern) {
                if !seen.insert(name.clone()) {
                    return Err(self.early(
                        format!("duplicate parameter name '{name}'"),
                        param.span.join(span),
                    ));
                }
            }
        }
        Ok(())
    }

    fn parse_conditional(&mut self) -> Result<Expr, ParseError> {
        let test = self.parse_binary(0)?;
        if !self.eat_punct(Punct::Question) {
            return Ok(test);
        }
        let consequent = self.parse_assignment()?;
        self.expect_punct(Punct::Colon, "':'")?;
        let alternate = self.parse_assignment()?;
        let span = test.span.join(alternate.span);
        Ok(Expr {
            kind: ExprKind::Conditional {
                test: Box::new(test),
                consequent: Box::new(consequent),
                alternate: Box::new(alternate),
            },
            span,
        })
    }

    fn parse_binary(&mut self, min_prec: u8) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary()?;
        while let Some((prec, right_assoc, op)) = binary_op(&self.token().kind) {
            if prec < min_prec {
                break;
            }
            self.bump();
            let next_min = if right_assoc { prec } else { prec + 1 };
            let right = self.parse_binary(next_min)?;
            let span = left.span.join(right.span);
            left = match op {
                BinaryToken::Logical(LogicalOp::And) => Expr {
                    kind: ExprKind::Logical {
                        op: LogicalOp::And,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span,
                },
                BinaryToken::Logical(LogicalOp::Or) => Expr {
                    kind: ExprKind::Logical {
                        op: LogicalOp::Or,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span,
                },
                BinaryToken::Logical(LogicalOp::Nullish) => Expr {
                    kind: ExprKind::Logical {
                        op: LogicalOp::Nullish,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span,
                },
                BinaryToken::Binary(op) => Expr {
                    kind: ExprKind::Binary {
                        op,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span,
                },
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        let start = self.token().span;
        self.enter_depth(start)?;
        let result = self.parse_unary_inner();
        self.leave_depth();
        result
    }

    fn parse_unary_inner(&mut self) -> Result<Expr, ParseError> {
        let token = self.token().clone();
        match &token.kind {
            TokenKind::Punct(Punct::Bang) => self.finish_unary(UnaryOp::Not, start_of(token.span)),
            TokenKind::Punct(Punct::Tilde) => self.finish_unary(UnaryOp::BitNot, token.span),
            TokenKind::Punct(Punct::Plus) => self.finish_unary(UnaryOp::Plus, token.span),
            TokenKind::Punct(Punct::Minus) => self.finish_unary(UnaryOp::Minus, token.span),
            TokenKind::Punct(Punct::PlusPlus) => {
                self.bump();
                let target = self.parse_unary()?;
                if !is_assign_target(&target) {
                    return Err(self.early("invalid target for prefix increment", target.span));
                }
                let span = token.span.join(target.span);
                Ok(Expr {
                    kind: ExprKind::Update {
                        op: UpdateOp::Increment,
                        prefix: true,
                        target: Box::new(target),
                    },
                    span,
                })
            }
            TokenKind::Punct(Punct::MinusMinus) => {
                self.bump();
                let target = self.parse_unary()?;
                if !is_assign_target(&target) {
                    return Err(self.early("invalid target for prefix decrement", target.span));
                }
                let span = token.span.join(target.span);
                Ok(Expr {
                    kind: ExprKind::Update {
                        op: UpdateOp::Decrement,
                        prefix: true,
                        target: Box::new(target),
                    },
                    span,
                })
            }
            TokenKind::Keyword(Keyword::Typeof) => self.finish_unary(UnaryOp::Typeof, token.span),
            TokenKind::Keyword(Keyword::Void) => self.finish_unary(UnaryOp::Void, token.span),
            TokenKind::Keyword(Keyword::Delete) => {
                self.bump();
                let expr = self.parse_unary()?;
                if self.strict && matches!(expr.kind, ExprKind::Ident(_)) {
                    return Err(self.early(
                        "delete of an unqualified identifier in strict mode",
                        token.span,
                    ));
                }
                let span = token.span.join(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Delete,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Keyword(Keyword::Await) => {
                self.bump();
                let expr = self.parse_unary()?;
                let span = token.span.join(expr.span);
                Ok(Expr {
                    kind: ExprKind::Await(Box::new(expr)),
                    span,
                })
            }
            TokenKind::Keyword(Keyword::Yield) => {
                self.bump();
                let delegate = self.eat_punct(Punct::Star);
                let next = self.token().clone();
                let argument = if delegate {
                    Some(Box::new(self.parse_unary()?))
                } else if next.line_break_before
                    || next.is_punct(Punct::Semicolon)
                    || next.is_punct(Punct::RParen)
                    || next.is_punct(Punct::RBracket)
                    || next.is_punct(Punct::RBrace)
                    || next.is_punct(Punct::Comma)
                    || next.is_punct(Punct::Colon)
                    || matches!(next.kind, TokenKind::Eof)
                {
                    None
                } else {
                    Some(Box::new(self.parse_assignment()?))
                };
                let end = argument.as_ref().map_or(token.span, |arg| arg.span);
                let span = token.span.join(end);
                Ok(Expr {
                    kind: ExprKind::Yield { argument, delegate },
                    span,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn finish_unary(&mut self, op: UnaryOp, start: Span) -> Result<Expr, ParseError> {
        self.bump();
        let expr = self.parse_unary()?;
        let span = start.join(expr.span);
        Ok(Expr {
            kind: ExprKind::Unary {
                op,
                expr: Box::new(expr),
            },
            span,
        })
    }

    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let expr = self.parse_lhs()?;
        let token = self.token().clone();
        if !token.line_break_before
            && let TokenKind::Punct(Punct::PlusPlus | Punct::MinusMinus) = token.kind
        {
            if !is_assign_target(&expr) {
                return Err(self.early("invalid target for postfix update", expr.span));
            }
            self.bump();
            let op = if token.is_punct(Punct::PlusPlus) {
                UpdateOp::Increment
            } else {
                UpdateOp::Decrement
            };
            let span = expr.span.join(token.span);
            return Ok(Expr {
                kind: ExprKind::Update {
                    op,
                    prefix: false,
                    target: Box::new(expr),
                },
                span,
            });
        }
        Ok(expr)
    }

    fn parse_lhs(&mut self) -> Result<Expr, ParseError> {
        let start = self.token().span;
        let mut expr = if self.eat_keyword(Keyword::New) {
            let callee = self.parse_member_only()?;
            let args = if self.token().is_punct(Punct::LParen) {
                self.parse_arguments()?
            } else {
                Vec::new()
            };
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            Expr {
                kind: ExprKind::New {
                    callee: Box::new(callee),
                    args,
                },
                span: start.join(end),
            }
        } else {
            self.parse_primary()?
        };
        loop {
            if self.eat_punct(Punct::Dot) {
                let (name, name_span) = self.parse_property_name()?;
                let span = expr.span.join(name_span);
                expr = Expr {
                    kind: ExprKind::Member {
                        object: Box::new(expr),
                        property: MemberProperty::Named(name),
                    },
                    span,
                };
            } else if self.eat_punct(Punct::LBracket) {
                let property = self.parse_expression()?;
                let close = self.expect_punct(Punct::RBracket, "']'")?;
                let span = expr.span.join(close.span);
                expr = Expr {
                    kind: ExprKind::Member {
                        object: Box::new(expr),
                        property: MemberProperty::Computed(Box::new(property)),
                    },
                    span,
                };
            } else if self.token().is_punct(Punct::LParen) {
                let args = self.parse_arguments()?;
                let end = self.tokens[self.pos.saturating_sub(1)].span;
                let span = expr.span.join(end);
                expr = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(expr),
                        args,
                    },
                    span,
                };
            } else if matches!(
                self.token().kind,
                TokenKind::TemplateNoSub(_) | TokenKind::TemplateHead(_)
            ) {
                let (quasis, exprs, end) = self.parse_template_parts()?;
                let span = expr.span.join(end);
                expr = Expr {
                    kind: ExprKind::TaggedTemplate {
                        tag: Box::new(expr),
                        quasis,
                        exprs,
                    },
                    span,
                };
            } else if self.token().is_punct(Punct::QuestionDot) {
                let mut ops = Vec::new();
                self.bump();
                self.parse_chain_op(&mut ops, true)?;
                loop {
                    if self.eat_punct(Punct::Dot) {
                        let (name, name_span) = self.parse_property_name()?;
                        ops.push(ChainOp::Member {
                            property: MemberProperty::Named(name),
                            optional: false,
                            span: name_span,
                        });
                    } else if self.eat_punct(Punct::LBracket) {
                        let property = self.parse_expression()?;
                        let close = self.expect_punct(Punct::RBracket, "']'")?;
                        ops.push(ChainOp::Member {
                            property: MemberProperty::Computed(Box::new(property)),
                            optional: false,
                            span: close.span,
                        });
                    } else if self.token().is_punct(Punct::LParen) {
                        let args = self.parse_arguments()?;
                        let end = self.tokens[self.pos.saturating_sub(1)].span;
                        ops.push(ChainOp::Call {
                            args,
                            optional: false,
                            span: end,
                        });
                    } else if self.token().is_punct(Punct::QuestionDot) {
                        self.bump();
                        self.parse_chain_op(&mut ops, true)?;
                    } else {
                        break;
                    }
                }
                let end = ops.last().map_or(expr.span, |op| match op {
                    ChainOp::Member { span, .. } | ChainOp::Call { span, .. } => *span,
                });
                let span = expr.span.join(end);
                expr = Expr {
                    kind: ExprKind::Chain {
                        base: Box::new(expr),
                        ops,
                    },
                    span,
                };
                break;
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_chain_op(&mut self, ops: &mut Vec<ChainOp>, optional: bool) -> Result<(), ParseError> {
        if self.token().is_punct(Punct::LParen) {
            let args = self.parse_arguments()?;
            let end = self.tokens[self.pos.saturating_sub(1)].span;
            ops.push(ChainOp::Call {
                args,
                optional,
                span: end,
            });
        } else if self.eat_punct(Punct::LBracket) {
            let property = self.parse_expression()?;
            let close = self.expect_punct(Punct::RBracket, "']'")?;
            ops.push(ChainOp::Member {
                property: MemberProperty::Computed(Box::new(property)),
                optional,
                span: close.span,
            });
        } else {
            let (name, name_span) = self.parse_property_name()?;
            ops.push(ChainOp::Member {
                property: MemberProperty::Named(name),
                optional,
                span: name_span,
            });
        }
        Ok(())
    }

    fn parse_member_only(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat_punct(Punct::Dot) {
                let (name, name_span) = self.parse_property_name()?;
                let span = expr.span.join(name_span);
                expr = Expr {
                    kind: ExprKind::Member {
                        object: Box::new(expr),
                        property: MemberProperty::Named(name),
                    },
                    span,
                };
            } else if self.eat_punct(Punct::LBracket) {
                let property = self.parse_expression()?;
                let close = self.expect_punct(Punct::RBracket, "']'")?;
                let span = expr.span.join(close.span);
                expr = Expr {
                    kind: ExprKind::Member {
                        object: Box::new(expr),
                        property: MemberProperty::Computed(Box::new(property)),
                    },
                    span,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_property_name(&mut self) -> Result<(String, Span), ParseError> {
        let token = self.token().clone();
        match token.kind {
            TokenKind::Ident(name) => {
                self.bump();
                Ok((name, token.span))
            }
            TokenKind::Keyword(keyword) => {
                self.bump();
                Ok((keyword_text(keyword).to_string(), token.span))
            }
            _ => Err(self.error(
                format!("expected property name, found {}", describe_token(&token)),
                token.span,
            )),
        }
    }

    fn parse_arguments(&mut self) -> Result<Vec<Expr>, ParseError> {
        self.expect_punct(Punct::LParen, "'('")?;
        let mut args = Vec::new();
        if self.eat_punct(Punct::RParen) {
            return Ok(args);
        }
        loop {
            if self.eat_punct(Punct::Ellipsis) {
                let spread_start = self.tokens[self.pos.saturating_sub(1)].span;
                let expr = self.parse_assignment()?;
                let span = spread_start.join(expr.span);
                args.push(Expr {
                    kind: ExprKind::Spread(Box::new(expr)),
                    span,
                });
            } else {
                args.push(self.parse_assignment()?);
            }
            if self.eat_punct(Punct::Comma) {
                if self.eat_punct(Punct::RParen) {
                    break;
                }
                continue;
            }
            self.expect_punct(Punct::RParen, "')'")?;
            break;
        }
        Ok(args)
    }

    fn parse_template_parts(&mut self) -> Result<(Vec<String>, Vec<Expr>, Span), ParseError> {
        let token = self.token().clone();
        let span = token.span;
        match token.kind {
            TokenKind::TemplateNoSub(text) => {
                self.bump();
                Ok((vec![text], Vec::new(), span))
            }
            TokenKind::TemplateHead(head) => {
                self.bump();
                let mut quasis = vec![head];
                let mut exprs = Vec::new();
                loop {
                    let expr = self.parse_expression()?;
                    exprs.push(expr);
                    let next = self.token().clone();
                    match next.kind {
                        TokenKind::TemplateMiddle(text) => {
                            self.bump();
                            quasis.push(text);
                        }
                        TokenKind::TemplateTail(text) => {
                            self.bump();
                            quasis.push(text);
                            break;
                        }
                        _ => {
                            return Err(
                                self.error("unterminated template literal substitution", next.span)
                            );
                        }
                    }
                }
                let end = self.tokens[self.pos.saturating_sub(1)].span;
                Ok((quasis, exprs, end))
            }
            _ => Err(self.error("expected template literal", span)),
        }
    }

    fn try_parse_wrapped_atom_parens(&mut self) -> Result<Option<Expr>, ParseError> {
        let start = self.pos;
        let mut index = start;
        while self
            .tokens
            .get(index)
            .is_some_and(|token| token.is_punct(Punct::LParen))
        {
            index += 1;
        }
        let opens = index - start;
        if opens < 2 {
            return Ok(None);
        }
        let Some(atom) = self.tokens.get(index) else {
            return Ok(None);
        };
        let atom_kind = match &atom.kind {
            TokenKind::Ident(name) => Some(ExprKind::Ident(name.clone())),
            TokenKind::Number(value) => Some(ExprKind::Number(*value)),
            TokenKind::BigInt(value) => Some(ExprKind::BigInt(*value)),
            TokenKind::String(value) => Some(ExprKind::String(value.clone())),
            TokenKind::Keyword(Keyword::True) => Some(ExprKind::Bool(true)),
            TokenKind::Keyword(Keyword::False) => Some(ExprKind::Bool(false)),
            TokenKind::Keyword(Keyword::Null) => Some(ExprKind::Null),
            TokenKind::Keyword(Keyword::This) => Some(ExprKind::This),
            TokenKind::Keyword(Keyword::Super) => Some(ExprKind::Super),
            _ => None,
        };
        let Some(kind) = atom_kind else {
            return Ok(None);
        };
        let mut closes = 0usize;
        while self
            .tokens
            .get(index + 1 + closes)
            .is_some_and(|token| token.is_punct(Punct::RParen))
        {
            closes += 1;
        }
        if closes < opens {
            return Ok(None);
        }
        if self.depth + opens > self.max_depth {
            return Err(self.error(
                format!("maximum parser nesting depth ({}) exceeded", self.max_depth),
                self.tokens[start].span,
            ));
        }
        let end = self.tokens[index + opens].span;
        self.pos = index + opens + 1;
        Ok(Some(Expr {
            kind,
            span: self.tokens[start].span.join(end),
        }))
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let token = self.token().clone();
        let span = token.span;
        match token.kind {
            TokenKind::Number(value) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Number(value),
                    span,
                })
            }
            TokenKind::BigInt(value) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::BigInt(value),
                    span,
                })
            }
            TokenKind::String(value) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::String(value),
                    span,
                })
            }
            TokenKind::TemplateNoSub(_) | TokenKind::TemplateHead(_) => {
                let (quasis, exprs, end) = self.parse_template_parts()?;
                Ok(Expr {
                    kind: ExprKind::Template { quasis, exprs },
                    span: span.join(end),
                })
            }
            TokenKind::RegExp { pattern, flags } => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::RegExp { pattern, flags },
                    span,
                })
            }
            TokenKind::Keyword(Keyword::True) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Bool(true),
                    span,
                })
            }
            TokenKind::Keyword(Keyword::False) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Bool(false),
                    span,
                })
            }
            TokenKind::Keyword(Keyword::Null) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Null,
                    span,
                })
            }
            TokenKind::Keyword(Keyword::This) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::This,
                    span,
                })
            }
            TokenKind::Keyword(Keyword::Super) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Super,
                    span,
                })
            }
            TokenKind::Ident(name) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Ident(name),
                    span,
                })
            }
            TokenKind::Keyword(Keyword::Function) => {
                let function = self.parse_function(false, false)?;
                let span = function.span;
                Ok(Expr {
                    kind: ExprKind::Function(function),
                    span,
                })
            }
            TokenKind::Keyword(Keyword::Class) => {
                let class = self.parse_class(false)?;
                let span = class.span;
                Ok(Expr {
                    kind: ExprKind::Class(class),
                    span,
                })
            }
            TokenKind::Punct(Punct::LParen) => {
                // Fast path for deeply nested parentheses around a single
                // atom (`(((1)))`). It enforces the same depth limit without
                // recursing once per paren, which keeps debug test stacks safe
                // while retaining the 128-level limit needed by real bundles.
                if let Some(wrapped) = self.try_parse_wrapped_atom_parens()? {
                    return Ok(wrapped);
                }
                self.enter_depth(span)?;
                self.bump();
                if self.token().is_punct(Punct::RParen) {
                    self.leave_depth();
                    return Err(self.error("empty parenthesized expression", self.token().span));
                }
                let result = (|| {
                    let expr = self.parse_expression()?;
                    let close = self.expect_punct(Punct::RParen, "')'")?;
                    Ok(Expr {
                        kind: expr.kind,
                        span: span.join(close.span),
                    })
                })();
                self.leave_depth();
                result
            }
            TokenKind::Punct(Punct::LBracket) => self.parse_array_literal(span),
            TokenKind::Punct(Punct::LBrace) => self.parse_object_literal(span),
            TokenKind::Keyword(Keyword::Import) => Err(self.unsupported("import()")),
            TokenKind::Keyword(Keyword::Async) => {
                if self.peek(1).is_keyword(Keyword::Function) {
                    let async_span = self.bump().span;
                    let mut function = self.parse_function(false, true)?;
                    function.span = async_span.join(function.span);
                    let span = function.span;
                    Ok(Expr {
                        kind: ExprKind::Function(function),
                        span,
                    })
                } else {
                    self.bump();
                    Ok(Expr {
                        kind: ExprKind::Ident("async".to_string()),
                        span,
                    })
                }
            }
            TokenKind::Punct(Punct::Ellipsis) => Err(self.unsupported("spread syntax")),
            other => Err(self.error(format!("unexpected token {}", describe_kind(&other)), span)),
        }
    }

    fn parse_array_literal(&mut self, start: Span) -> Result<Expr, ParseError> {
        self.expect_punct(Punct::LBracket, "'['")?;
        let mut elements = Vec::new();
        loop {
            if self.token().is_punct(Punct::RBracket) {
                break;
            }
            if self.eat_punct(Punct::Comma) {
                elements.push(None);
                continue;
            }
            if self.eat_punct(Punct::Ellipsis) {
                let spread_start = self.tokens[self.pos.saturating_sub(1)].span;
                let expr = self.parse_assignment()?;
                let span = spread_start.join(expr.span);
                elements.push(Some(Expr {
                    kind: ExprKind::Spread(Box::new(expr)),
                    span,
                }));
            } else {
                let expr = self.parse_assignment()?;
                elements.push(Some(expr));
            }
            if self.eat_punct(Punct::Comma) {
                if self.token().is_punct(Punct::RBracket) {
                    break;
                }
                continue;
            }
            break;
        }
        self.expect_punct(Punct::RBracket, "']'")?;
        let end = self.tokens[self.pos.saturating_sub(1)].span;
        Ok(Expr {
            kind: ExprKind::Array(elements),
            span: start.join(end),
        })
    }

    fn parse_object_literal(&mut self, start: Span) -> Result<Expr, ParseError> {
        self.expect_punct(Punct::LBrace, "'{'")?;
        let mut properties = Vec::new();
        loop {
            if self.token().is_punct(Punct::RBrace) {
                break;
            }
            if self.eat_punct(Punct::Ellipsis) {
                let spread_start = self.tokens[self.pos.saturating_sub(1)].span;
                let expr = self.parse_assignment()?;
                let span = spread_start.join(expr.span);
                properties.push(ObjectProperty {
                    key: None,
                    computed: None,
                    value: Expr {
                        kind: ExprKind::Spread(Box::new(expr)),
                        span,
                    },
                    spread: true,
                    getter: false,
                    setter: false,
                });
                if self.eat_punct(Punct::Comma) {
                    if self.token().is_punct(Punct::RBrace) {
                        break;
                    }
                    continue;
                }
                break;
            }
            let prop_start = self.token().span;
            let mut getter = false;
            let mut setter = false;
            if (self.is_contextual("get") || self.is_contextual("set"))
                && !self.peek(1).is_punct(Punct::LParen)
                && !self.peek(1).is_punct(Punct::Colon)
                && !self.peek(1).is_punct(Punct::Comma)
                && !self.peek(1).is_punct(Punct::RBrace)
            {
                getter = self.is_contextual("get");
                setter = !getter;
                self.bump();
            }
            let mut method_async = false;
            let mut method_generator = false;
            if self.token().is_keyword(Keyword::Async)
                && !self.peek(1).is_punct(Punct::LParen)
                && !self.peek(1).is_punct(Punct::Colon)
            {
                self.bump();
                method_async = true;
            }
            if self.eat_punct(Punct::Star) {
                method_generator = true;
            }
            let (key, computed) = self.parse_class_key()?;
            let value = if self.token().is_punct(Punct::LParen) {
                let function = self.parse_method_function(
                    Some(key.clone()),
                    prop_start,
                    method_async,
                    method_generator,
                )?;
                let span = function.span;
                Expr {
                    kind: ExprKind::Function(function),
                    span,
                }
            } else if self.eat_punct(Punct::Colon) {
                self.parse_assignment()?
            } else if computed.is_none()
                && (self.token().is_punct(Punct::Comma) || self.token().is_punct(Punct::RBrace))
            {
                Expr {
                    kind: ExprKind::Ident(key.clone()),
                    span: prop_start,
                }
            } else {
                return Err(self.error(
                    format!("expected ':' after object property '{key}'"),
                    self.token().span,
                ));
            };
            properties.push(ObjectProperty {
                key: Some(key),
                computed,
                value,
                spread: false,
                getter,
                setter,
            });
            if self.eat_punct(Punct::Comma) {
                if self.token().is_punct(Punct::RBrace) {
                    break;
                }
                continue;
            }
            break;
        }
        let close = self.expect_punct(Punct::RBrace, "'}'")?;
        Ok(Expr {
            kind: ExprKind::Object(properties),
            span: start.join(close.span),
        })
    }
}

fn pattern_names(pattern: &Pattern) -> Vec<String> {
    let mut out = Vec::new();
    collect_pattern_names(pattern, &mut out);
    out
}

fn collect_pattern_names(pattern: &Pattern, out: &mut Vec<String>) {
    match pattern {
        Pattern::Ident { name, .. } => out.push(name.clone()),
        Pattern::Array { elements, .. } => {
            for element in elements.iter().flatten() {
                collect_pattern_names(element, out);
            }
        }
        Pattern::Object { properties, .. } => {
            for property in properties {
                match property {
                    PatternProperty::Key { pattern, .. }
                    | PatternProperty::Rest { pattern, .. } => {
                        collect_pattern_names(pattern, out);
                    }
                }
            }
        }
        Pattern::Default { target, .. } | Pattern::Rest { target, .. } => {
            collect_pattern_names(target, out);
        }
    }
}

fn pattern_span(pattern: &Pattern) -> Span {
    match pattern {
        Pattern::Ident { span, .. }
        | Pattern::Array { span, .. }
        | Pattern::Object { span, .. }
        | Pattern::Default { span, .. }
        | Pattern::Rest { span, .. } => *span,
    }
}

fn expr_to_pattern(expr: &Expr) -> Option<Pattern> {
    match &expr.kind {
        ExprKind::Ident(name) => Some(Pattern::Ident {
            name: name.clone(),
            span: expr.span,
        }),
        ExprKind::Array(elements) => {
            let mut out = Vec::new();
            for element in elements {
                match element {
                    None => out.push(None),
                    Some(element) => {
                        if let ExprKind::Spread(inner) = &element.kind {
                            let target = expr_to_pattern(inner)?;
                            out.push(Some(Pattern::Rest {
                                target: Box::new(target),
                                span: element.span,
                            }));
                        } else {
                            out.push(Some(expr_to_pattern(element)?));
                        }
                    }
                }
            }
            Some(Pattern::Array {
                elements: out,
                span: expr.span,
            })
        }
        ExprKind::Object(properties) => {
            let mut out = Vec::new();
            for property in properties {
                if property.spread {
                    let ExprKind::Spread(inner) = &property.value.kind else {
                        return None;
                    };
                    let pattern = expr_to_pattern(inner)?;
                    out.push(PatternProperty::Rest {
                        pattern,
                        span: property.value.span,
                    });
                } else {
                    let key = property.key.clone().unwrap_or_default();
                    let pattern = expr_to_pattern(&property.value)?;
                    out.push(PatternProperty::Key {
                        key,
                        computed: property.computed.clone(),
                        pattern,
                        span: property.value.span,
                    });
                }
            }
            Some(Pattern::Object {
                properties: out,
                span: expr.span,
            })
        }
        ExprKind::Assign {
            op: AssignOp::Assign,
            target,
            value,
        } => {
            let target = expr_to_pattern(target)?;
            Some(Pattern::Default {
                target: Box::new(target),
                default: value.clone(),
                span: expr.span,
            })
        }
        _ => None,
    }
}

fn start_of(span: Span) -> Span {
    Span::new(span.start, span.start)
}

fn keyword_text(keyword: Keyword) -> &'static str {
    match keyword {
        Keyword::Break => "break",
        Keyword::Case => "case",
        Keyword::Catch => "catch",
        Keyword::Class => "class",
        Keyword::Const => "const",
        Keyword::Continue => "continue",
        Keyword::Debugger => "debugger",
        Keyword::Default => "default",
        Keyword::Delete => "delete",
        Keyword::Do => "do",
        Keyword::Else => "else",
        Keyword::Export => "export",
        Keyword::Extends => "extends",
        Keyword::Finally => "finally",
        Keyword::For => "for",
        Keyword::Function => "function",
        Keyword::If => "if",
        Keyword::Import => "import",
        Keyword::In => "in",
        Keyword::Instanceof => "instanceof",
        Keyword::Let => "let",
        Keyword::New => "new",
        Keyword::Return => "return",
        Keyword::Super => "super",
        Keyword::Switch => "switch",
        Keyword::This => "this",
        Keyword::Throw => "throw",
        Keyword::Try => "try",
        Keyword::Typeof => "typeof",
        Keyword::Var => "var",
        Keyword::Void => "void",
        Keyword::While => "while",
        Keyword::With => "with",
        Keyword::Yield => "yield",
        Keyword::Async => "async",
        Keyword::Await => "await",
        Keyword::True => "true",
        Keyword::False => "false",
        Keyword::Null => "null",
    }
}

fn is_assign_target(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Ident(_) | ExprKind::Member { .. })
}

fn assignment_op(kind: &TokenKind) -> Option<AssignOp> {
    match kind {
        TokenKind::Punct(Punct::Assign) => Some(AssignOp::Assign),
        TokenKind::Punct(Punct::PlusAssign) => Some(AssignOp::Add),
        TokenKind::Punct(Punct::MinusAssign) => Some(AssignOp::Sub),
        TokenKind::Punct(Punct::StarAssign) => Some(AssignOp::Mul),
        TokenKind::Punct(Punct::SlashAssign) => Some(AssignOp::Div),
        TokenKind::Punct(Punct::PercentAssign) => Some(AssignOp::Rem),
        TokenKind::Punct(Punct::StarStarAssign) => Some(AssignOp::Pow),
        TokenKind::Punct(Punct::ShlAssign) => Some(AssignOp::Shl),
        TokenKind::Punct(Punct::ShrAssign) => Some(AssignOp::Shr),
        TokenKind::Punct(Punct::UShrAssign) => Some(AssignOp::UShr),
        TokenKind::Punct(Punct::AmpAssign) => Some(AssignOp::BitAnd),
        TokenKind::Punct(Punct::PipeAssign) => Some(AssignOp::BitOr),
        TokenKind::Punct(Punct::CaretAssign) => Some(AssignOp::BitXor),
        TokenKind::Punct(Punct::AmpAmpAssign) => Some(AssignOp::And),
        TokenKind::Punct(Punct::PipePipeAssign) => Some(AssignOp::Or),
        TokenKind::Punct(Punct::QuestionQuestionAssign) => Some(AssignOp::Nullish),
        _ => None,
    }
}

enum BinaryToken {
    Logical(LogicalOp),
    Binary(BinaryOp),
}

fn binary_op(kind: &TokenKind) -> Option<(u8, bool, BinaryToken)> {
    use BinaryOp::*;
    use BinaryToken::{Binary, Logical};
    let result = match kind {
        TokenKind::Punct(Punct::QuestionQuestion) => (1, false, Logical(LogicalOp::Nullish)),
        TokenKind::Punct(Punct::PipePipe) => (2, false, Logical(LogicalOp::Or)),
        TokenKind::Punct(Punct::AmpAmp) => (3, false, Logical(LogicalOp::And)),
        TokenKind::Punct(Punct::Pipe) => (4, false, Binary(BitOr)),
        TokenKind::Punct(Punct::Caret) => (5, false, Binary(BitXor)),
        TokenKind::Punct(Punct::Amp) => (6, false, Binary(BitAnd)),
        TokenKind::Punct(Punct::EqEq) => (7, false, Binary(Eq)),
        TokenKind::Punct(Punct::NotEq) => (7, false, Binary(NotEq)),
        TokenKind::Punct(Punct::StrictEq) => (7, false, Binary(StrictEq)),
        TokenKind::Punct(Punct::StrictNotEq) => (7, false, Binary(StrictNotEq)),
        TokenKind::Punct(Punct::Lt) => (8, false, Binary(Lt)),
        TokenKind::Punct(Punct::Le) => (8, false, Binary(Le)),
        TokenKind::Punct(Punct::Gt) => (8, false, Binary(Gt)),
        TokenKind::Punct(Punct::Ge) => (8, false, Binary(Ge)),
        TokenKind::Keyword(Keyword::In) => (8, false, Binary(In)),
        TokenKind::Keyword(Keyword::Instanceof) => (8, false, Binary(Instanceof)),
        TokenKind::Punct(Punct::Shl) => (9, false, Binary(Shl)),
        TokenKind::Punct(Punct::Shr) => (9, false, Binary(Shr)),
        TokenKind::Punct(Punct::UShr) => (9, false, Binary(UShr)),
        TokenKind::Punct(Punct::Plus) => (10, false, Binary(Add)),
        TokenKind::Punct(Punct::Minus) => (10, false, Binary(Sub)),
        TokenKind::Punct(Punct::Star) => (11, false, Binary(Mul)),
        TokenKind::Punct(Punct::Slash) => (11, false, Binary(Div)),
        TokenKind::Punct(Punct::Percent) => (11, false, Binary(Rem)),
        TokenKind::Punct(Punct::StarStar) => (12, true, Binary(Pow)),
        _ => return None,
    };
    Some(result)
}

fn describe_token(token: &Token) -> String {
    describe_kind(&token.kind)
}

fn describe_kind(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Eof => "end of input".to_string(),
        TokenKind::Ident(name) => format!("identifier '{name}'"),
        TokenKind::Number(_) => "number".to_string(),
        TokenKind::BigInt(_) => "bigint".to_string(),
        TokenKind::String(_) => "string".to_string(),
        TokenKind::RegExp { .. } => "regular expression".to_string(),
        TokenKind::TemplateNoSub(_) => "template literal".to_string(),
        TokenKind::TemplateHead(_) => "template literal".to_string(),
        TokenKind::TemplateMiddle(_) => "template literal".to_string(),
        TokenKind::TemplateTail(_) => "template literal".to_string(),
        TokenKind::Keyword(keyword) => format!("keyword '{}'", keyword_text(*keyword)),
        TokenKind::Punct(punct) => format!("'{}'", punct_text(*punct)),
    }
}

fn punct_text(punct: Punct) -> &'static str {
    match punct {
        Punct::LBrace => "{",
        Punct::RBrace => "}",
        Punct::LParen => "(",
        Punct::RParen => ")",
        Punct::LBracket => "[",
        Punct::RBracket => "]",
        Punct::Dot => ".",
        Punct::Ellipsis => "...",
        Punct::Semicolon => ";",
        Punct::Comma => ",",
        Punct::Lt => "<",
        Punct::Gt => ">",
        Punct::Le => "<=",
        Punct::Ge => ">=",
        Punct::EqEq => "==",
        Punct::NotEq => "!=",
        Punct::StrictEq => "===",
        Punct::StrictNotEq => "!==",
        Punct::Plus => "+",
        Punct::Minus => "-",
        Punct::Star => "*",
        Punct::Slash => "/",
        Punct::Percent => "%",
        Punct::StarStar => "**",
        Punct::PlusPlus => "++",
        Punct::MinusMinus => "--",
        Punct::Shl => "<<",
        Punct::Shr => ">>",
        Punct::UShr => ">>>",
        Punct::Amp => "&",
        Punct::Pipe => "|",
        Punct::Caret => "^",
        Punct::Bang => "!",
        Punct::Tilde => "~",
        Punct::AmpAmp => "&&",
        Punct::PipePipe => "||",
        Punct::QuestionQuestion => "??",
        Punct::Question => "?",
        Punct::QuestionDot => "?.",
        Punct::Colon => ":",
        Punct::Assign => "=",
        Punct::PlusAssign => "+=",
        Punct::MinusAssign => "-=",
        Punct::StarAssign => "*=",
        Punct::SlashAssign => "/=",
        Punct::PercentAssign => "%=",
        Punct::StarStarAssign => "**=",
        Punct::ShlAssign => "<<=",
        Punct::ShrAssign => ">>=",
        Punct::UShrAssign => ">>>=",
        Punct::AmpAssign => "&=",
        Punct::PipeAssign => "|=",
        Punct::CaretAssign => "^=",
        Punct::AmpAmpAssign => "&&=",
        Punct::PipePipeAssign => "||=",
        Punct::QuestionQuestionAssign => "??=",
        Punct::Arrow => "=>",
    }
}
