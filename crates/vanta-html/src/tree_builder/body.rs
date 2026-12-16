use vanta_dom::{Namespace, NodeId, QuirksMode};

use crate::errors::ParseErrorCode;
use crate::token::{TagToken, Token, TokenKind, TokenizerMode};

use super::{BuildResult, InsertionMode, Scope, TreeBuilder, tag_attribute};

const BLOCK_START_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "center",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "header",
    "hgroup",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "search",
    "section",
    "summary",
    "ul",
];

const BLOCK_END_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "button",
    "center",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "header",
    "hgroup",
    "listing",
    "main",
    "menu",
    "nav",
    "ol",
    "pre",
    "search",
    "section",
    "select",
    "summary",
    "ul",
];

const FORMATTING_END_TAGS: &[&str] = &[
    "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u",
];

const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];

const IMPLIED_END_OK: &[&str] = &[
    "dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc", "tbody", "td", "tfoot",
    "th", "thead", "tr", "body", "html",
];

impl TreeBuilder {
    pub(super) fn mode_in_body(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(text) => {
                self.in_body_characters(&text)?;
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
            TokenKind::StartTag(tag) => {
                let span = self.current_span;
                self.in_body_start_tag(tag, span)
            }
            TokenKind::EndTag(tag) => self.in_body_end_tag(tag),
            TokenKind::Eof => {
                if self.has_open_template() {
                    return self.mode_in_template(token);
                }
                if self.has_template_on_stack() {
                    return Ok(None);
                }
                let unclosed = self.open.iter().any(|id| !self.is_allowed_open_at_eof(*id));
                if unclosed {
                    self.report_current(ParseErrorCode::ExpectedClosingTagButGotEof);
                }
                Ok(None)
            }
        }
    }

    fn is_allowed_open_at_eof(&self, id: NodeId) -> bool {
        let Some(element) = self.doc.element(id) else {
            return true;
        };
        if element.namespace() != Namespace::Html {
            return false;
        }
        IMPLIED_END_OK.contains(&element.local_name())
    }

    fn in_body_characters(&mut self, text: &str) -> BuildResult<()> {
        let filtered: String = text.chars().filter(|ch| *ch != '\0').collect();
        if filtered.is_empty() {
            return Ok(());
        }
        self.reconstruct_active_formatting()?;
        self.insert_text(&filtered)?;
        if filtered.chars().any(|ch| !super::is_html_whitespace(ch)) {
            self.frameset_ok = false;
        }
        Ok(())
    }

    fn in_body_start_tag(
        &mut self,
        tag: TagToken,
        span: vanta_core::ByteSpan,
    ) -> BuildResult<Option<Token>> {
        let name = tag.name.clone();
        match name.as_str() {
            "html" => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                if !self.has_template_on_stack() {
                    if let Some(top) = self.open.first().copied() {
                        self.merge_attributes(top, &tag.attributes);
                    }
                }
                Ok(None)
            }
            "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style"
            | "template" | "title" => self.mode_in_head(Token {
                kind: TokenKind::StartTag(tag),
                span,
            }),
            "body" => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                if self.open.len() == 1
                    || !self.is_html(self.open[1], "body")
                    || self.has_template_on_stack()
                {
                    return Ok(None);
                }
                self.frameset_ok = false;
                let body = self.open[1];
                self.merge_attributes(body, &tag.attributes);
                Ok(None)
            }
            "frameset" => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                if self.open.len() == 1 || !self.is_html(self.open[1], "body") || !self.frameset_ok
                {
                    return Ok(None);
                }
                let body = self.open[1];
                if let Some(parent) = self.doc.parent(body) {
                    self.doc.remove_child(parent, body).map_err(Self::map_dom)?;
                }
                while self.open.len() > 1 {
                    self.open.pop();
                }
                self.insert_html_element(&tag)?;
                self.mode = InsertionMode::InFrameset;
                Ok(None)
            }
            _ if BLOCK_START_TAGS.contains(&name.as_str()) => {
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                if tag.self_closing {
                    self.report_current(
                        ParseErrorCode::NonVoidHtmlElementStartTagWithTrailingSolidus,
                    );
                }
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            "pre" | "listing" => {
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                if tag.self_closing {
                    self.report_current(
                        ParseErrorCode::NonVoidHtmlElementStartTagWithTrailingSolidus,
                    );
                }
                self.insert_html_element(&tag)?;
                self.ignore_next_lf = true;
                self.frameset_ok = false;
                Ok(None)
            }
            "form" => {
                let has_template = self.has_template_on_stack();
                if self.has_form_pointer() && !has_template {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    return Ok(None);
                }
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                let form = self.insert_html_element(&tag)?;
                if !has_template {
                    self.form = Some(form);
                }
                Ok(None)
            }
            "li" => {
                self.frameset_ok = false;
                let mut index = self.open.len();
                while index > 0 {
                    index -= 1;
                    let node = self.open[index];
                    if self.is_html(node, "li") {
                        self.generate_implied_end_tags(Some("li"));
                        if !self.current_is("li") {
                            self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                        }
                        self.pop_until_html("li");
                        break;
                    }
                    if self.is_special(node)
                        && !self.is_html(node, "address")
                        && !self.is_html(node, "div")
                        && !self.is_html(node, "p")
                    {
                        break;
                    }
                }
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            "dd" | "dt" => {
                self.frameset_ok = false;
                let mut index = self.open.len();
                while index > 0 {
                    index -= 1;
                    let node = self.open[index];
                    if self.is_html(node, "dd") || self.is_html(node, "dt") {
                        let closing = self
                            .doc
                            .element(node)
                            .map(|element| element.local_name().to_string())
                            .unwrap_or_default();
                        self.generate_implied_end_tags(Some(&closing));
                        if !self.current_is(&closing) {
                            self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                        }
                        self.pop_until_html(&closing);
                        break;
                    }
                    if self.is_special(node)
                        && !self.is_html(node, "address")
                        && !self.is_html(node, "div")
                        && !self.is_html(node, "p")
                    {
                        break;
                    }
                }
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                if self
                    .current_node()
                    .is_some_and(|id| HEADINGS.iter().any(|name| self.is_html(id, name)))
                {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    self.open.pop();
                }
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            "plaintext" => {
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                self.insert_html_element(&tag)?;
                self.pending_tokenizer_mode = Some(TokenizerMode::Plaintext);
                Ok(None)
            }
            "button" => {
                if self.has_in_scope("button", Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    self.generate_implied_end_tags(None);
                    self.pop_until_html("button");
                }
                self.reconstruct_active_formatting()?;
                self.insert_html_element(&tag)?;
                self.frameset_ok = false;
                Ok(None)
            }
            "a" => {
                if self.afe_has_after_marker("a") {
                    self.report_current(ParseErrorCode::MisnestedFormatting);
                    self.adoption_agency("a")?;
                    if let Some(existing) = self.last_afe_html_element("a") {
                        self.remove_afe_element_public(existing);
                        self.remove_from_open(existing);
                    }
                }
                self.reconstruct_active_formatting()?;
                let element = self.insert_html_element(&tag)?;
                self.push_active_formatting(element);
                Ok(None)
            }
            "b" | "big" | "code" | "em" | "font" | "i" | "s" | "small" | "strike" | "strong"
            | "tt" | "u" => {
                self.reconstruct_active_formatting()?;
                let element = self.insert_html_element(&tag)?;
                self.push_active_formatting(element);
                Ok(None)
            }
            "nobr" => {
                self.reconstruct_active_formatting()?;
                if self.has_in_scope("nobr", Scope::Default) {
                    self.report_current(ParseErrorCode::MisnestedFormatting);
                    self.adoption_agency("nobr")?;
                    self.reconstruct_active_formatting()?;
                }
                let element = self.insert_html_element(&tag)?;
                self.push_active_formatting(element);
                Ok(None)
            }
            "applet" | "marquee" | "object" => {
                self.reconstruct_active_formatting()?;
                self.insert_html_element(&tag)?;
                self.insert_marker();
                self.frameset_ok = false;
                Ok(None)
            }
            "table" => {
                if self.doc.quirks_mode() != QuirksMode::Quirks
                    && self.has_in_scope("p", Scope::Button)
                {
                    self.close_p_element();
                }
                self.insert_html_element(&tag)?;
                self.frameset_ok = false;
                self.mode = InsertionMode::InTable;
                Ok(None)
            }
            "area" | "br" | "embed" | "img" | "keygen" | "wbr" => {
                self.reconstruct_active_formatting()?;
                self.insert_html_element(&tag)?;
                self.open.pop();
                self.frameset_ok = false;
                Ok(None)
            }
            "input" => {
                if self
                    .fragment_context
                    .is_some_and(|id| self.doc.is_element_named(id, Namespace::Html, "select"))
                {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    return Ok(None);
                }
                if self.has_in_scope("select", Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    self.pop_until_html("select");
                }
                self.reconstruct_active_formatting()?;
                self.insert_html_element(&tag)?;
                self.open.pop();
                let hidden = tag_attribute(&tag, "type")
                    .is_some_and(|value| value.eq_ignore_ascii_case("hidden"));
                if !hidden {
                    self.frameset_ok = false;
                }
                Ok(None)
            }
            "param" | "source" | "track" => {
                self.insert_html_element(&tag)?;
                self.open.pop();
                Ok(None)
            }
            "hr" => {
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                if self.has_in_scope("select", Scope::Default) {
                    self.generate_implied_end_tags(None);
                    if self.has_in_scope("option", Scope::Default)
                        || self.has_in_scope("optgroup", Scope::Default)
                    {
                        self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    }
                }
                self.insert_html_element(&tag)?;
                self.open.pop();
                self.frameset_ok = false;
                Ok(None)
            }
            "image" => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                self.reconstruct_active_formatting()?;
                let attributes = tag.attributes.clone();
                let node = self.insert_element(Namespace::Html, "img", attributes, None)?;
                self.open.pop();
                self.frameset_ok = false;
                let _ = node;
                Ok(None)
            }
            "textarea" => {
                self.insert_html_element(&tag)?;
                self.ignore_next_lf = true;
                self.frameset_ok = false;
                self.original_mode = self.mode;
                self.mode = InsertionMode::Text;
                self.pending_tokenizer_mode = Some(TokenizerMode::Rcdata);
                Ok(None)
            }
            "xmp" => {
                if self.has_in_scope("p", Scope::Button) {
                    self.close_p_element();
                }
                self.reconstruct_active_formatting()?;
                self.frameset_ok = false;
                self.generic_raw_text(&tag, TokenizerMode::Rawtext)?;
                Ok(None)
            }
            "iframe" => {
                self.frameset_ok = false;
                self.generic_raw_text(&tag, TokenizerMode::Rawtext)?;
                Ok(None)
            }
            "noembed" => {
                self.generic_raw_text(&tag, TokenizerMode::Rawtext)?;
                Ok(None)
            }
            "noscript" if self.scripting => {
                self.generic_raw_text(&tag, TokenizerMode::Rawtext)?;
                Ok(None)
            }
            "select" => {
                if self
                    .fragment_context
                    .is_some_and(|id| self.doc.is_element_named(id, Namespace::Html, "select"))
                {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    return Ok(None);
                }
                if self.has_in_scope("select", Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    self.pop_until_html("select");
                } else {
                    self.reconstruct_active_formatting()?;
                    self.insert_html_element(&tag)?;
                    self.frameset_ok = false;
                }
                Ok(None)
            }
            "option" => {
                if self.has_in_scope("select", Scope::Default) {
                    self.generate_implied_end_tags(Some("optgroup"));
                    if self.has_in_scope("option", Scope::Default) {
                        self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    }
                } else if self.current_is("option") {
                    self.open.pop();
                }
                self.reconstruct_active_formatting()?;
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            "optgroup" => {
                if self.has_in_scope("select", Scope::Default) {
                    self.generate_implied_end_tags(None);
                    if self.has_in_scope("option", Scope::Default)
                        || self.has_in_scope("optgroup", Scope::Default)
                    {
                        self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                    }
                } else if self.current_is("option") {
                    self.open.pop();
                }
                self.reconstruct_active_formatting()?;
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            "rb" | "rtc" => {
                if self.has_in_scope("ruby", Scope::Default) {
                    self.generate_implied_end_tags(None);
                }
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            "rp" | "rt" => {
                if self.has_in_scope("ruby", Scope::Default) {
                    self.generate_implied_end_tags(Some("rtc"));
                }
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            "math" => {
                self.reconstruct_active_formatting()?;
                let attributes =
                    super::foreign::adjust_attributes(&tag.attributes, Namespace::MathMl);
                self.insert_element(Namespace::MathMl, tag.name.clone(), attributes, None)?;
                if tag.self_closing {
                    self.open.pop();
                }
                Ok(None)
            }
            "svg" => {
                self.reconstruct_active_formatting()?;
                let attributes = super::foreign::adjust_attributes(&tag.attributes, Namespace::Svg);
                self.insert_element(Namespace::Svg, "svg", attributes, None)?;
                if tag.self_closing {
                    self.open.pop();
                }
                Ok(None)
            }
            "caption" | "col" | "colgroup" | "frame" | "head" | "tbody" | "td" | "tfoot" | "th"
            | "thead" | "tr" => {
                self.report_current(ParseErrorCode::UnexpectedStartTagInBody);
                Ok(None)
            }
            _ => {
                if tag.self_closing {
                    self.report_current(
                        ParseErrorCode::NonVoidHtmlElementStartTagWithTrailingSolidus,
                    );
                }
                self.reconstruct_active_formatting()?;
                self.insert_html_element(&tag)?;
                Ok(None)
            }
        }
    }

    fn in_body_end_tag(&mut self, tag: TagToken) -> BuildResult<Option<Token>> {
        let name = tag.name.clone();
        match name.as_str() {
            "template" => self.mode_in_head(Token {
                kind: TokenKind::EndTag(tag),
                span: self.current_span,
            }),
            "body" => {
                if !self.has_in_scope("body", Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    return Ok(None);
                }
                if self.has_unclosed_body_element() {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                }
                self.mode = InsertionMode::AfterBody;
                Ok(None)
            }
            "html" => {
                if !self.has_in_scope("body", Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    return Ok(None);
                }
                if self.has_unclosed_body_element() {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                }
                self.mode = InsertionMode::AfterBody;
                Ok(Some(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                }))
            }
            "p" => {
                if !self.has_in_scope("p", Scope::Button) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    self.insert_implied_html("p")?;
                }
                self.close_p_element();
                Ok(None)
            }
            "li" => {
                if !self.has_in_scope("li", Scope::ListItem) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    return Ok(None);
                }
                self.generate_implied_end_tags(Some("li"));
                if !self.current_is("li") {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                }
                self.pop_until_html("li");
                Ok(None)
            }
            "dd" | "dt" => {
                if !self.has_in_scope(&name, Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    return Ok(None);
                }
                self.generate_implied_end_tags(Some(&name));
                if !self.current_is(&name) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                }
                self.pop_until_html(&name);
                Ok(None)
            }
            "form" => {
                if !self.has_template_on_stack() {
                    if self.form.is_none() && self.fragment_form {
                        self.fragment_form = false;
                        self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                        return Ok(None);
                    }
                    let Some(form) = self.form.take() else {
                        self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                        return Ok(None);
                    };
                    if !self.open.contains(&form) || !self.element_in_scope(form) {
                        self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                        return Ok(None);
                    }
                    self.generate_implied_end_tags(None);
                    if self.current_node() != Some(form) {
                        self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    }
                    self.remove_from_open(form);
                } else {
                    if !self.has_in_scope("form", Scope::Default) {
                        self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                        return Ok(None);
                    }
                    self.generate_implied_end_tags(None);
                    if !self.current_is("form") {
                        self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    }
                    self.pop_until_html("form");
                }
                Ok(None)
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if !self.has_any_in_scope(HEADINGS, Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    return Ok(None);
                }
                self.generate_implied_end_tags(None);
                if !self.current_is(&name) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                }
                self.pop_until_one_of(HEADINGS);
                Ok(None)
            }
            "br" => {
                self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                self.reconstruct_active_formatting()?;
                self.insert_implied_html("br")?;
                self.open.pop();
                self.frameset_ok = false;
                Ok(None)
            }
            "applet" | "marquee" | "object" => {
                if !self.has_in_scope(&name, Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    return Ok(None);
                }
                self.generate_implied_end_tags(None);
                if !self.current_is(&name) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                }
                self.pop_until_html(&name);
                self.clear_afe_to_marker();
                Ok(None)
            }
            _ if BLOCK_END_TAGS.contains(&name.as_str()) => {
                if !self.has_in_scope(&name, Scope::Default) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                    return Ok(None);
                }
                self.generate_implied_end_tags(None);
                if !self.current_is(&name) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                }
                self.pop_until_html(&name);
                Ok(None)
            }
            _ if FORMATTING_END_TAGS.contains(&name.as_str()) => {
                self.adoption_agency(&name)?;
                Ok(None)
            }
            _ => {
                self.any_other_end_tag(&name);
                Ok(None)
            }
        }
    }

    fn has_unclosed_body_element(&self) -> bool {
        self.open.iter().any(|id| !self.is_allowed_open_at_eof(*id))
    }

    fn last_afe_html_element(&self, name: &str) -> Option<NodeId> {
        let marker_index = self
            .afe
            .iter()
            .rposition(|entry| *entry == super::FormattingEntry::Marker);
        let start = marker_index.map_or(0, |index| index + 1);
        self.afe[start..]
            .iter()
            .rev()
            .find_map(|entry| match entry {
                super::FormattingEntry::Element(id) if self.is_html(*id, name) => Some(*id),
                _ => None,
            })
    }

    fn remove_afe_element_public(&mut self, element: NodeId) {
        if let Some(position) = self.afe_position(element) {
            self.afe.remove(position);
        }
    }

    fn filtered_whitespace(text: &str) -> String {
        text.chars()
            .filter(|ch| super::is_html_whitespace(*ch))
            .collect()
    }

    pub(super) fn mode_in_frameset(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(text) => {
                let whitespace = Self::filtered_whitespace(&text);
                if whitespace.len() != text.len() {
                    self.report_current(ParseErrorCode::UnexpectedToken);
                }
                if !whitespace.is_empty() {
                    self.insert_text(&whitespace)?;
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
            TokenKind::StartTag(tag) if tag.name == "frameset" => {
                self.insert_html_element(&tag)?;
                Ok(None)
            }
            TokenKind::EndTag(tag) if tag.name == "frameset" => {
                if self.current_is("html") {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInFrameset);
                    return Ok(None);
                }
                self.open.pop();
                if !self.current_is("frameset") {
                    self.mode = InsertionMode::AfterFrameset;
                }
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "frame" => {
                self.insert_html_element(&tag)?;
                self.open.pop();
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "noframes" => self.mode_in_head(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::Eof => {
                if !self.current_is("html") {
                    self.report_current(ParseErrorCode::ExpectedClosingTagButGotEof);
                }
                Ok(None)
            }
            _ => {
                self.report_current(ParseErrorCode::UnexpectedToken);
                Ok(None)
            }
        }
    }

    pub(super) fn mode_after_frameset(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(text) => {
                let whitespace = Self::filtered_whitespace(&text);
                if whitespace.len() != text.len() {
                    self.report_current(ParseErrorCode::UnexpectedToken);
                }
                if !whitespace.is_empty() {
                    self.insert_text(&whitespace)?;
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
            TokenKind::EndTag(tag) if tag.name == "html" => {
                self.mode = InsertionMode::AfterAfterFrameset;
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "noframes" => self.mode_in_head(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::Eof => Ok(None),
            _ => {
                self.report_current(ParseErrorCode::UnexpectedToken);
                Ok(None)
            }
        }
    }

    pub(super) fn mode_after_after_frameset(&mut self, token: Token) -> BuildResult<Option<Token>> {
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
            TokenKind::Character(text) => {
                if text.chars().all(super::is_html_whitespace) {
                    return self.mode_in_body(Token {
                        kind: TokenKind::Character(text),
                        span: self.current_span,
                    });
                }
                self.report_current(ParseErrorCode::UnexpectedToken);
                Ok(None)
            }
            TokenKind::StartTag(tag) if tag.name == "html" => self.mode_in_body(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::StartTag(tag) if tag.name == "noframes" => self.mode_in_head(Token {
                kind: TokenKind::StartTag(tag),
                span: self.current_span,
            }),
            TokenKind::Eof => Ok(None),
            _ => {
                self.report_current(ParseErrorCode::UnexpectedToken);
                Ok(None)
            }
        }
    }
}
