use crate::errors::ParseErrorCode;
use crate::token::{Token, TokenKind};

use super::{BuildResult, InsertionMode, Scope, TreeBuilder, is_html_whitespace, tag_attribute};

const TABLE_STRUCTURE_START: &[&str] = &[
    "caption", "col", "colgroup", "tbody", "td", "tfoot", "th", "thead", "tr",
];

impl TreeBuilder {
    fn foster_in_body(&mut self, token: Token) -> BuildResult<Option<Token>> {
        self.report_current(ParseErrorCode::FosterParentedContent);
        self.foster_parenting = true;
        let result = self.mode_in_body(token);
        self.foster_parenting = false;
        result
    }

    pub(super) fn mode_in_table(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_) => {
                let current = self.current_node();
                let is_table_context = current.is_some_and(|id| {
                    self.is_html(id, "table")
                        || self.is_html(id, "tbody")
                        || self.is_html(id, "tfoot")
                        || self.is_html(id, "thead")
                        || self.is_html(id, "tr")
                        || self.is_html(id, "template")
                });
                if is_table_context {
                    self.pending_table_text.clear();
                    self.pending_table_text_non_space = false;
                    self.original_mode = self.mode;
                    self.mode = InsertionMode::InTableText;
                    return Ok(Some(token));
                }
                self.foster_in_body(token)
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
            TokenKind::StartTag(tag) => match tag.name.as_str() {
                "caption" => {
                    self.clear_stack_back_to_table_context();
                    self.insert_marker();
                    self.insert_html_element(&tag)?;
                    self.mode = InsertionMode::InCaption;
                    Ok(None)
                }
                "colgroup" => {
                    self.clear_stack_back_to_table_context();
                    self.insert_html_element(&tag)?;
                    self.mode = InsertionMode::InColumnGroup;
                    Ok(None)
                }
                "col" => {
                    self.clear_stack_back_to_table_context();
                    self.insert_implied_html("colgroup")?;
                    self.mode = InsertionMode::InColumnGroup;
                    Ok(Some(Token {
                        kind: TokenKind::StartTag(tag),
                        span: self.current_span,
                    }))
                }
                "tbody" | "tfoot" | "thead" => {
                    self.clear_stack_back_to_table_context();
                    self.insert_html_element(&tag)?;
                    self.mode = InsertionMode::InTableBody;
                    Ok(None)
                }
                "td" | "th" | "tr" => {
                    self.clear_stack_back_to_table_context();
                    self.insert_implied_html("tbody")?;
                    self.mode = InsertionMode::InTableBody;
                    Ok(Some(Token {
                        kind: TokenKind::StartTag(tag),
                        span: self.current_span,
                    }))
                }
                "table" => {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInTable);
                    if self.has_in_scope("table", Scope::Table) {
                        self.pop_until_html("table");
                        self.reset_insertion_mode();
                        Ok(Some(Token {
                            kind: TokenKind::StartTag(tag),
                            span: self.current_span,
                        }))
                    } else {
                        Ok(None)
                    }
                }
                "style" | "script" | "template" => self.mode_in_head(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }),
                "input"
                    if tag_attribute(&tag, "type")
                        .is_some_and(|value| value.eq_ignore_ascii_case("hidden")) =>
                {
                    self.insert_html_element(&tag)?;
                    self.open.pop();
                    Ok(None)
                }
                "form" => {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInTable);
                    let in_template = self.has_template_on_stack();
                    if self.has_form_pointer() && !in_template {
                        return Ok(None);
                    }
                    let form = self.insert_html_element(&tag)?;
                    if !in_template {
                        self.form = Some(form);
                    }
                    self.open.pop();
                    Ok(None)
                }
                _ => self.foster_in_body(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }),
            },
            TokenKind::EndTag(tag) => match tag.name.as_str() {
                "table" => {
                    if !self.has_in_scope("table", Scope::Table) {
                        self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                        return Ok(None);
                    }
                    self.pop_until_html("table");
                    self.reset_insertion_mode();
                    Ok(None)
                }
                "body" | "caption" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot"
                | "th" | "thead" | "tr" => {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    Ok(None)
                }
                "template" => self.mode_in_head(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }),
                _ => self.foster_in_body(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }),
            },
            TokenKind::Eof => self.mode_in_body(token),
        }
    }

    pub(super) fn mode_in_table_text(&mut self, token: Token) -> BuildResult<Option<Token>> {
        if let TokenKind::Character(text) = token.kind {
            for ch in text.chars() {
                if ch == '\0' {
                    continue;
                }
                self.pending_table_text.push(ch);
                if !is_html_whitespace(ch) {
                    self.pending_table_text_non_space = true;
                }
            }
            return Ok(None);
        }
        let pending = std::mem::take(&mut self.pending_table_text);
        let non_space = self.pending_table_text_non_space;
        self.pending_table_text_non_space = false;
        self.mode = self.original_mode;
        if !pending.is_empty() {
            if non_space {
                let text_token = Token {
                    kind: TokenKind::Character(pending),
                    span: self.current_span,
                };
                self.foster_in_body(text_token)?;
            } else {
                self.insert_text(&pending)?;
            }
        }
        self.mode = self.original_mode;
        Ok(Some(token))
    }

    fn close_caption(&mut self) {
        self.generate_implied_end_tags(None);
        if !self.current_is("caption") {
            self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
        }
        self.pop_until_html("caption");
        self.clear_afe_to_marker();
        self.mode = InsertionMode::InTable;
    }

    pub(super) fn mode_in_caption(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::EndTag(tag) if tag.name == "caption" => {
                if !self.has_in_scope("caption", Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.close_caption();
                Ok(None)
            }
            TokenKind::StartTag(tag) if TABLE_STRUCTURE_START.contains(&tag.name.as_str()) => {
                if !self.has_in_scope("caption", Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInTable);
                    return Ok(None);
                }
                self.close_caption();
                Ok(Some(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::EndTag(tag) if tag.name == "table" => {
                if !self.has_in_scope("caption", Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.close_caption();
                Ok(Some(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::EndTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "body"
                        | "col"
                        | "colgroup"
                        | "html"
                        | "tbody"
                        | "td"
                        | "tfoot"
                        | "th"
                        | "thead"
                        | "tr"
                ) =>
            {
                self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                Ok(None)
            }
            _ => self.mode_in_body(token),
        }
    }

    pub(super) fn mode_in_column_group(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(_) => {
                let Some((whitespace, rest)) = self.take_leading_whitespace_rest(token) else {
                    return Ok(None);
                };
                if !whitespace.is_empty() {
                    self.insert_text(&whitespace)?;
                }
                let Some(rest_token) = rest else {
                    return Ok(None);
                };
                if !self.current_is("colgroup") {
                    self.report_current(ParseErrorCode::UnexpectedToken);
                    return Ok(None);
                }
                self.open.pop();
                self.mode = InsertionMode::InTable;
                Ok(Some(rest_token))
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
            TokenKind::StartTag(tag) if tag.name == "col" => {
                self.insert_html_element(&tag)?;
                self.open.pop();
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "template" => self.mode_in_head(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::EndTag(tag) if tag.name == "colgroup" => {
                if !self.current_is("colgroup") {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.open.pop();
                self.mode = InsertionMode::InTable;
                Ok(None)
            }
            TokenKind::EndTag(tag) if tag.name == "col" => {
                self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                Ok(None)
            }
            TokenKind::EndTag(tag) if tag.name == "template" => self.mode_in_head(Token {
                kind: TokenKind::EndTag(tag),
                span: self.current_span,
            }),
            TokenKind::Eof => self.mode_in_body(token),
            _ => {
                if !self.current_is("colgroup") {
                    self.report_current(ParseErrorCode::UnexpectedToken);
                    return Ok(None);
                }
                self.open.pop();
                self.mode = InsertionMode::InTable;
                Ok(Some(token))
            }
        }
    }

    pub(super) fn mode_in_table_body(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::StartTag(tag) if tag.name == "tr" => {
                self.clear_stack_back_to_table_body_context();
                self.insert_html_element(&tag)?;
                self.mode = InsertionMode::InRow;
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "th" || tag.name == "td" => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInTable);
                self.clear_stack_back_to_table_body_context();
                self.insert_implied_html("tr")?;
                self.mode = InsertionMode::InRow;
                Ok(Some(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::StartTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead"
                ) =>
            {
                if !self.has_any_in_scope(&["tbody", "thead", "tfoot"], Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInTable);
                    return Ok(None);
                }
                self.clear_stack_back_to_table_body_context();
                self.open.pop();
                self.mode = InsertionMode::InTable;
                Ok(Some(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::EndTag(tag) if tag.name == "table" => {
                if !self.has_any_in_scope(&["tbody", "thead", "tfoot"], Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.clear_stack_back_to_table_body_context();
                self.open.pop();
                self.mode = InsertionMode::InTable;
                Ok(Some(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::EndTag(tag) if matches!(tag.name.as_str(), "tbody" | "tfoot" | "thead") => {
                if !self.has_in_scope(&tag.name, Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.clear_stack_back_to_table_body_context();
                self.open.pop();
                self.mode = InsertionMode::InTable;
                Ok(None)
            }
            TokenKind::EndTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" | "tr"
                ) =>
            {
                self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                Ok(None)
            }
            _ => self.mode_in_table(token),
        }
    }

    pub(super) fn mode_in_row(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::StartTag(tag) if tag.name == "th" || tag.name == "td" => {
                self.clear_stack_back_to_table_row_context();
                self.insert_html_element(&tag)?;
                self.mode = InsertionMode::InCell;
                self.insert_marker();
                Ok(None)
            }
            TokenKind::EndTag(tag) if tag.name == "tr" => {
                if !self.has_in_scope("tr", Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.clear_stack_back_to_table_row_context();
                self.open.pop();
                self.mode = InsertionMode::InTableBody;
                Ok(None)
            }
            TokenKind::StartTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr"
                ) =>
            {
                if !self.has_in_scope("tr", Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInTable);
                    return Ok(None);
                }
                self.clear_stack_back_to_table_row_context();
                self.open.pop();
                self.mode = InsertionMode::InTableBody;
                Ok(Some(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::EndTag(tag) if tag.name == "table" => {
                if !self.has_in_scope("tr", Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.clear_stack_back_to_table_row_context();
                self.open.pop();
                self.mode = InsertionMode::InTableBody;
                Ok(Some(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::EndTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th"
                ) =>
            {
                self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                Ok(None)
            }
            _ => self.mode_in_table(token),
        }
    }

    fn close_cell(&mut self) {
        self.generate_implied_end_tags(None);
        if !(self.current_is("td") || self.current_is("th")) {
            self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
        }
        self.pop_until_one_of(&["td", "th"]);
        self.clear_afe_to_marker();
        self.mode = InsertionMode::InRow;
    }

    pub(super) fn mode_in_cell(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::EndTag(tag) if tag.name == "td" || tag.name == "th" => {
                if !self.has_in_scope(&tag.name, Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.close_cell();
                Ok(None)
            }
            TokenKind::StartTag(tag) if TABLE_STRUCTURE_START.contains(&tag.name.as_str()) => {
                if !self.has_any_in_scope(&["td", "th"], Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInTable);
                    return Ok(None);
                }
                self.close_cell();
                Ok(Some(Token {
                    kind: TokenKind::StartTag(tag),
                    span: self.current_span,
                }))
            }
            TokenKind::EndTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "body" | "caption" | "col" | "colgroup" | "html"
                ) =>
            {
                self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                Ok(None)
            }
            TokenKind::EndTag(tag)
                if matches!(
                    tag.name.as_str(),
                    "table" | "tbody" | "tfoot" | "thead" | "tr"
                ) =>
            {
                if !self.has_in_scope(&tag.name, Scope::Table) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInTable);
                    return Ok(None);
                }
                self.close_cell();
                Ok(Some(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }))
            }
            _ => self.mode_in_body(token),
        }
    }
}
