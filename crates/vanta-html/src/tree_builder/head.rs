use crate::errors::ParseErrorCode;
use crate::token::{TagToken, Token, TokenKind, TokenizerMode};

use super::{BuildResult, InsertionMode, TreeBuilder};

impl TreeBuilder {
    pub(super) fn mode_initial(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_) => {
                let Some((_, rest)) = self.take_leading_whitespace_rest(token) else {
                    return Ok(None);
                };
                if let Some(rest_token) = rest {
                    self.report_current(ParseErrorCode::MissingDoctype);
                    self.doc.set_quirks_mode(vanta_dom::QuirksMode::Quirks);
                    self.mode = InsertionMode::BeforeHtml;
                    return Ok(Some(rest_token));
                }
                Ok(None)
            }
            TokenKind::Comment(data) => {
                self.insert_comment(data, Some(self.doc.root()))?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                self.insert_processing_instruction(pi.target, pi.data, Some(self.doc.root()))?;
                Ok(None)
            }
            TokenKind::Doctype(doctype) => {
                self.insert_doctype(&doctype)?;
                self.apply_doctype_quirks(&doctype);
                self.mode = InsertionMode::BeforeHtml;
                Ok(None)
            }
            _ => {
                self.report_current(ParseErrorCode::MissingDoctype);
                self.doc.set_quirks_mode(vanta_dom::QuirksMode::Quirks);
                self.mode = InsertionMode::BeforeHtml;
                Ok(Some(token))
            }
        }
    }

    pub(super) fn mode_before_html(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Doctype(_) => {
                self.report_current(ParseErrorCode::UnexpectedDoctype);
                Ok(None)
            }
            TokenKind::Comment(data) => {
                self.insert_comment(data, Some(self.doc.root()))?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                self.insert_processing_instruction(pi.target, pi.data, Some(self.doc.root()))?;
                Ok(None)
            }
            TokenKind::Character(_) => {
                let Some((_, rest)) = self.take_leading_whitespace_rest(token) else {
                    return Ok(None);
                };
                match rest {
                    None => Ok(None),
                    Some(rest_token) => self.before_html_anything_else(rest_token),
                }
            }
            TokenKind::StartTag(tag) if tag.name == "html" => {
                let root = self.doc.root();
                self.insert_html_element_override(&tag, Some(root))?;
                self.mode = InsertionMode::BeforeHead;
                Ok(None)
            }
            TokenKind::EndTag(tag)
                if !matches!(tag.name.as_str(), "head" | "body" | "html" | "br") =>
            {
                self.report_current(ParseErrorCode::UnexpectedEndTagInHead);
                Ok(None)
            }
            _ => self.before_html_anything_else(token),
        }
    }

    fn before_html_anything_else(&mut self, token: Token) -> BuildResult<Option<Token>> {
        let root = self.doc.root();
        self.insert_implied_html_override("html", Some(root))?;
        self.mode = InsertionMode::BeforeHead;
        Ok(Some(token))
    }

    pub(super) fn mode_before_head(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_) => {
                let Some((_, rest)) = self.take_leading_whitespace_rest(token) else {
                    return Ok(None);
                };
                match rest {
                    None => Ok(None),
                    Some(rest_token) => self.before_head_anything_else(rest_token),
                }
            }
            TokenKind::Comment(data) => {
                self.insert_comment(data, None)?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                self.insert_processing_instruction(pi.target, pi.data, None)?;
                Ok(None)
            }
            TokenKind::Doctype(_) => {
                self.report_current(ParseErrorCode::UnexpectedDoctype);
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "html" => self.mode_in_body(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::StartTag(tag) if tag.name == "head" => {
                let head = self.insert_html_element(&tag)?;
                self.head = Some(head);
                self.mode = InsertionMode::InHead;
                Ok(None)
            }
            TokenKind::EndTag(tag)
                if !matches!(tag.name.as_str(), "head" | "body" | "html" | "br") =>
            {
                self.report_current(ParseErrorCode::UnexpectedEndTagInHead);
                Ok(None)
            }
            _ => self.before_head_anything_else(token),
        }
    }

    fn before_head_anything_else(&mut self, token: Token) -> BuildResult<Option<Token>> {
        let head = self.insert_implied_html("head")?;
        self.head = Some(head);
        self.mode = InsertionMode::InHead;
        Ok(Some(token))
    }

    pub(super) fn mode_in_head(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_) => {
                let Some((whitespace, rest)) = self.take_leading_whitespace_rest(token) else {
                    return Ok(None);
                };
                if !whitespace.is_empty() {
                    self.insert_text(&whitespace)?;
                }
                if let Some(rest_token) = rest {
                    if self.current_is("head") {
                        self.open.pop();
                    }
                    self.mode = InsertionMode::AfterHead;
                    return Ok(Some(rest_token));
                }
                Ok(None)
            }
            TokenKind::Comment(data) => {
                self.insert_comment(data, None)?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                self.insert_processing_instruction(pi.target, pi.data, None)?;
                Ok(None)
            }
            TokenKind::Doctype(_) => {
                self.report_current(ParseErrorCode::UnexpectedDoctype);
                Ok(None)
            }
            TokenKind::StartTag(tag) => self.in_head_start_tag(tag),
            TokenKind::EndTag(tag) => self.in_head_end_tag(tag),
            TokenKind::Eof => {
                if self.current_is("head") {
                    self.open.pop();
                }
                self.mode = InsertionMode::AfterHead;
                Ok(Some(token))
            }
        }
    }

    fn in_head_start_tag(&mut self, tag: TagToken) -> BuildResult<Option<Token>> {
        match tag.name.as_str() {
            "html" => self.mode_in_body(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            "base" | "basefont" | "bgsound" | "link" | "meta" => {
                self.insert_html_element(&tag)?;
                self.open.pop();
                Ok(None)
            }
            "title" => {
                self.generic_raw_text(&tag, TokenizerMode::Rcdata)?;
                Ok(None)
            }
            "noscript" => {
                if self.scripting {
                    self.generic_raw_text(&tag, TokenizerMode::Rawtext)?;
                } else {
                    self.insert_html_element(&tag)?;
                    self.mode = InsertionMode::InHeadNoscript;
                }
                Ok(None)
            }
            "noframes" | "style" => {
                self.generic_raw_text(&tag, TokenizerMode::Rawtext)?;
                Ok(None)
            }
            "script" => {
                self.generic_raw_text(&tag, TokenizerMode::ScriptData)?;
                Ok(None)
            }
            "template" => {
                self.insert_template(&tag)?;
                self.insert_marker();
                self.frameset_ok = false;
                self.mode = InsertionMode::InTemplate;
                self.template_modes.push(InsertionMode::InTemplate);
                Ok(None)
            }
            "head" => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInHead);
                Ok(None)
            }
            _ => {
                if self.current_is("head") {
                    self.open.pop();
                }
                self.mode = InsertionMode::AfterHead;
                Ok(Some(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }))
            }
        }
    }

    fn in_head_end_tag(&mut self, tag: TagToken) -> BuildResult<Option<Token>> {
        match tag.name.as_str() {
            "head" => {
                if self.current_is("head") {
                    self.open.pop();
                }
                self.mode = InsertionMode::AfterHead;
                Ok(None)
            }
            "body" | "html" | "br" => {
                if self.current_is("head") {
                    self.open.pop();
                }
                self.mode = InsertionMode::AfterHead;
                Ok(Some(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }))
            }
            "template" => self.end_tag_template(),
            _ => {
                self.report_current(ParseErrorCode::UnexpectedEndTagInHead);
                Ok(None)
            }
        }
    }

    pub(super) fn end_tag_template(&mut self) -> BuildResult<Option<Token>> {
        if !self.has_open_template() {
            self.report_current(ParseErrorCode::UnexpectedEndTagInHead);
            return Ok(None);
        }
        self.generate_implied_end_tags_thoroughly();
        if !self.current_is("template") {
            self.report_current(ParseErrorCode::MisnestedFormatting);
        }
        self.pop_until_html("template");
        self.clear_afe_to_marker();
        self.template_modes.pop();
        self.reset_insertion_mode();
        Ok(None)
    }

    pub(super) fn mode_in_head_noscript(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_) => {
                let Some((whitespace, rest)) = self.take_leading_whitespace_rest(token) else {
                    return Ok(None);
                };
                if !whitespace.is_empty() {
                    self.insert_text(&whitespace)?;
                }
                if let Some(rest_token) = rest {
                    self.report_current(ParseErrorCode::UnexpectedToken);
                    if self.current_is("noscript") {
                        self.open.pop();
                    }
                    self.mode = InsertionMode::InHead;
                    return Ok(Some(rest_token));
                }
                Ok(None)
            }
            TokenKind::Comment(data) => {
                self.insert_comment(data, None)?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                self.insert_processing_instruction(pi.target, pi.data, None)?;
                Ok(None)
            }
            TokenKind::Doctype(_) => {
                self.report_current(ParseErrorCode::UnexpectedDoctype);
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "html" => self.mode_in_body(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::StartTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "basefont" | "bgsound" | "link" | "meta" | "noframes" | "style"
                ) =>
            {
                self.mode_in_head(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                })
            }
            TokenKind::StartTag(tag) if matches!(tag.name.as_str(), "head" | "noscript") => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInHead);
                Ok(None)
            }
            TokenKind::EndTag(tag) if tag.name == "noscript" => {
                if self.current_is("noscript") {
                    self.open.pop();
                }
                self.mode = InsertionMode::InHead;
                Ok(None)
            }
            TokenKind::EndTag(tag) if tag.name == "br" => {
                self.report_current(ParseErrorCode::UnexpectedEndTagInHead);
                if self.current_is("noscript") {
                    self.open.pop();
                }
                self.mode = InsertionMode::InHead;
                Ok(Some(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::EndTag(_) => {
                self.report_current(ParseErrorCode::UnexpectedEndTagInHead);
                Ok(None)
            }
            _ => {
                self.report_current(ParseErrorCode::UnexpectedToken);
                if self.current_is("noscript") {
                    self.open.pop();
                }
                self.mode = InsertionMode::InHead;
                Ok(Some(token))
            }
        }
    }

    pub(super) fn mode_after_head(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_) => {
                let Some((whitespace, rest)) = self.take_leading_whitespace_rest(token) else {
                    return Ok(None);
                };
                if !whitespace.is_empty() {
                    self.insert_text(&whitespace)?;
                }
                if let Some(rest_token) = rest {
                    self.insert_implied_html("body")?;
                    self.frameset_ok = true;
                    self.mode = InsertionMode::InBody;
                    return Ok(Some(rest_token));
                }
                Ok(None)
            }
            TokenKind::Comment(data) => {
                self.insert_comment(data, None)?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                self.insert_processing_instruction(pi.target, pi.data, None)?;
                Ok(None)
            }
            TokenKind::Doctype(_) => {
                self.report_current(ParseErrorCode::UnexpectedDoctype);
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "html" => self.mode_in_body(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::StartTag(tag) if tag.name == "body" => {
                self.insert_html_element(&tag)?;
                self.frameset_ok = false;
                self.mode = InsertionMode::InBody;
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "frameset" => {
                self.insert_html_element(&tag)?;
                self.mode = InsertionMode::InFrameset;
                Ok(None)
            }
            TokenKind::StartTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "base"
                        | "basefont"
                        | "bgsound"
                        | "link"
                        | "meta"
                        | "noframes"
                        | "script"
                        | "style"
                        | "template"
                        | "title"
                ) =>
            {
                self.report_current(ParseErrorCode::UnexpectedStartTagInHead);
                let head = self.head;
                if let Some(head) = head {
                    self.open.push(head);
                }
                let result = self.mode_in_head(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                });
                if let Some(head) = head {
                    self.remove_from_open(head);
                }
                result
            }
            TokenKind::StartTag(tag) if tag.name == "head" => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInHead);
                Ok(None)
            }
            TokenKind::EndTag(tag) if !matches!(tag.name.as_str(), "body" | "html" | "br") => {
                self.report_current(ParseErrorCode::UnexpectedEndTagInHead);
                Ok(None)
            }
            _ => {
                self.insert_implied_html("body")?;
                self.frameset_ok = true;
                self.mode = InsertionMode::InBody;
                Ok(Some(token))
            }
        }
    }

    pub(super) fn mode_text(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(text) => {
                self.insert_text(&text)?;
                Ok(None)
            }
            TokenKind::EndTag(_) => {
                self.open.pop();
                self.mode = self.original_mode;
                self.pending_tokenizer_mode = Some(TokenizerMode::Data);
                Ok(None)
            }
            TokenKind::Eof => {
                self.report_current(ParseErrorCode::UnexpectedToken);
                self.open.pop();
                self.mode = self.original_mode;
                self.pending_tokenizer_mode = Some(TokenizerMode::Data);
                Ok(Some(token))
            }
            _ => {
                self.report_current(ParseErrorCode::UnexpectedToken);
                Ok(None)
            }
        }
    }

    pub(super) fn mode_after_body(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_) => {
                let TokenKind::Character(text) = &token.kind else {
                    return Ok(None);
                };
                if text.chars().all(super::is_html_whitespace) {
                    return self.mode_in_body(token);
                }
                self.report_current(ParseErrorCode::UnexpectedToken);
                self.mode = InsertionMode::InBody;
                Ok(Some(token))
            }
            TokenKind::Comment(data) => {
                let html = self.open.first().copied();
                self.insert_comment(data, html)?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                let html = self.open.first().copied();
                self.insert_processing_instruction(pi.target, pi.data, html)?;
                Ok(None)
            }
            TokenKind::Doctype(_) => {
                self.report_current(ParseErrorCode::UnexpectedDoctype);
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "html" => self.mode_in_body(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::EndTag(tag) if tag.name == "html" => {
                if self.fragment_context.is_some() {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    return Ok(None);
                }
                self.mode = InsertionMode::AfterAfterBody;
                Ok(None)
            }
            TokenKind::Eof => Ok(None),
            _ => {
                self.report_current(ParseErrorCode::UnexpectedToken);
                self.mode = InsertionMode::InBody;
                Ok(Some(token))
            }
        }
    }

    pub(super) fn mode_after_after_body(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Comment(data) => {
                self.insert_comment(data, Some(self.doc.root()))?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                self.insert_processing_instruction(pi.target, pi.data, Some(self.doc.root()))?;
                Ok(None)
            }
            TokenKind::Doctype(_) => self.mode_in_body(token),
            TokenKind::Character(_) => {
                let TokenKind::Character(text) = &token.kind else {
                    return Ok(None);
                };
                if text.chars().all(super::is_html_whitespace) {
                    return self.mode_in_body(token);
                }
                self.report_current(ParseErrorCode::UnexpectedToken);
                self.mode = InsertionMode::InBody;
                Ok(Some(token))
            }
            TokenKind::StartTag(tag) if tag.name == "html" => self.mode_in_body(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::Eof => Ok(None),
            _ => {
                self.report_current(ParseErrorCode::UnexpectedToken);
                self.mode = InsertionMode::InBody;
                Ok(Some(token))
            }
        }
    }

    pub(super) fn mode_in_template(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_)
            | TokenKind::Comment(_)
            | TokenKind::ProcessingInstruction(_)
            | TokenKind::Doctype(_) => self.mode_in_body(token),
            TokenKind::StartTag(tag) => match tag.name.as_str() {
                "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script"
                | "style" | "template" | "title" => self.mode_in_head(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }),
                "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => {
                    self.template_modes.pop();
                    self.template_modes.push(InsertionMode::InTable);
                    self.mode = InsertionMode::InTable;
                    Ok(Some(Token {
                        kind: TokenKind::StartTag(tag),
                        span: self.current_span,
                    }))
                }
                "col" => {
                    self.template_modes.pop();
                    self.template_modes.push(InsertionMode::InColumnGroup);
                    self.mode = InsertionMode::InColumnGroup;
                    Ok(Some(Token {
                        kind: TokenKind::StartTag(tag),
                        span: self.current_span,
                    }))
                }
                "tr" => {
                    self.template_modes.pop();
                    self.template_modes.push(InsertionMode::InTableBody);
                    self.mode = InsertionMode::InTableBody;
                    Ok(Some(Token {
                        kind: TokenKind::StartTag(tag),
                        span: self.current_span,
                    }))
                }
                "td" | "th" => {
                    self.template_modes.pop();
                    self.template_modes.push(InsertionMode::InRow);
                    self.mode = InsertionMode::InRow;
                    Ok(Some(Token {
                        kind: TokenKind::StartTag(tag),
                        span: self.current_span,
                    }))
                }
                _ => {
                    self.template_modes.pop();
                    self.template_modes.push(InsertionMode::InBody);
                    self.mode = InsertionMode::InBody;
                    Ok(Some(Token {
                        kind: TokenKind::StartTag(tag),
                        span: self.current_span,
                    }))
                }
            },
            TokenKind::EndTag(tag) if tag.name == "template" => self.end_tag_template(),
            TokenKind::EndTag(_) => {
                self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                Ok(None)
            }
            TokenKind::Eof => {
                if !self.has_open_template() {
                    return Ok(None);
                }
                self.report_current(ParseErrorCode::ExpectedClosingTagButGotEof);
                self.pop_until_html("template");
                self.clear_afe_to_marker();
                self.template_modes.pop();
                self.reset_insertion_mode();
                Ok(Some(token))
            }
        }
    }
}
