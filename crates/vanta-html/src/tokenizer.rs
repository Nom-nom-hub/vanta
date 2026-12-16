use vanta_core::ByteSpan;
use vanta_dom::Attribute;

use crate::char_ref::consume_character_reference;
use crate::errors::{ParseError, ParseErrorCode};
use crate::token::{DoctypeToken, TagToken, Token, TokenKind, TokenizerMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Data,
    Rcdata,
    Rawtext,
    ScriptData,
    Plaintext,
    TagOpen,
    EndTagOpen,
    TagName,
    BeforeAttributeName,
    AttributeName,
    AfterAttributeName,
    BeforeAttributeValue,
    AttributeValueDoubleQuoted,
    AttributeValueSingleQuoted,
    AttributeValueUnquoted,
    AfterAttributeValueQuoted,
    SelfClosingStartTag,
    MarkupDeclarationOpen,
    BogusComment,
    CommentStart,
    CommentStartDash,
    Comment,
    CommentLessThanSign,
    CommentLessThanSignBang,
    CommentLessThanSignBangDash,
    CommentLessThanSignBangDashDash,
    CommentEndDash,
    CommentEnd,
    CommentEndBang,
    Doctype,
    BeforeDoctypeName,
    DoctypeName,
    AfterDoctypeName,
    AfterDoctypePublicKeyword,
    BeforeDoctypePublicIdentifier,
    DoctypePublicIdentifierDoubleQuoted,
    DoctypePublicIdentifierSingleQuoted,
    AfterDoctypePublicIdentifier,
    BetweenDoctypePublicAndSystemIdentifiers,
    AfterDoctypeSystemKeyword,
    BeforeDoctypeSystemIdentifier,
    DoctypeSystemIdentifierDoubleQuoted,
    DoctypeSystemIdentifierSingleQuoted,
    AfterDoctypeSystemIdentifier,
    BogusDoctype,
    CdataSection,
    CdataSectionBracket,
    CdataSectionEnd,
    ProcessingInstructionOpen,
    ProcessingInstructionTarget,
    AfterProcessingInstructionTarget,
    ProcessingInstructionData,
    ProcessingInstructionQuestionable,
    RcdataLessThanSign,
    RcdataEndTagOpen,
    RcdataEndTagName,
    RawtextLessThanSign,
    RawtextEndTagOpen,
    RawtextEndTagName,
    ScriptDataLessThanSign,
    ScriptDataEndTagOpen,
    ScriptDataEndTagName,
    ScriptDataEscapeStart,
    ScriptDataEscapeStartDash,
    ScriptDataEscaped,
    ScriptDataEscapedDash,
    ScriptDataEscapedDashDash,
    ScriptDataEscapedLessThanSign,
    ScriptDataEscapedEndTagOpen,
    ScriptDataEscapedEndTagName,
    ScriptDataDoubleEscapeStart,
    ScriptDataDoubleEscaped,
    ScriptDataDoubleEscapedDash,
    ScriptDataDoubleEscapedDashDash,
    ScriptDataDoubleEscapedLessThanSign,
    ScriptDataDoubleEscapeEnd,
    Eof,
}

#[derive(Debug)]
struct TagBuilder {
    is_end: bool,
    start: usize,
    name: String,
    attributes: Vec<Attribute>,
    self_closing: bool,
    has_attribute: bool,
    attr_start: usize,
    attr_name: String,
    attr_value: String,
}

impl TagBuilder {
    fn new(is_end: bool, start: usize) -> Self {
        Self {
            is_end,
            start,
            name: String::new(),
            attributes: Vec::new(),
            self_closing: false,
            has_attribute: false,
            attr_start: start,
            attr_name: String::new(),
            attr_value: String::new(),
        }
    }

    fn finish_attribute(&mut self, errors: &mut Vec<ParseError>, end: usize) {
        if !self.has_attribute {
            return;
        }
        self.has_attribute = false;
        let name = std::mem::take(&mut self.attr_name);
        let value = std::mem::take(&mut self.attr_value);
        if self
            .attributes
            .iter()
            .any(|existing| existing.name() == name)
        {
            errors.push(ParseError::new(
                ParseErrorCode::DuplicateAttribute,
                ByteSpan::new(self.attr_start, end),
            ));
        } else {
            self.attributes.push(Attribute::new(name, value));
        }
    }

    fn start_attribute(&mut self, errors: &mut Vec<ParseError>, pos: usize) {
        self.finish_attribute(errors, pos);
        self.has_attribute = true;
        self.attr_start = pos;
        self.attr_name.clear();
        self.attr_value.clear();
    }
}

#[derive(Debug)]
struct DoctypeBuilder {
    start: usize,
    name: Option<String>,
    public_id: Option<String>,
    system_id: Option<String>,
    force_quirks: bool,
}

impl DoctypeBuilder {
    fn new(start: usize) -> Self {
        Self {
            start,
            name: None,
            public_id: None,
            system_id: None,
            force_quirks: false,
        }
    }

    fn push_name(&mut self, ch: char) {
        self.name.get_or_insert_with(String::new).push(ch);
    }

    fn push_public(&mut self, ch: char) {
        self.public_id.get_or_insert_with(String::new).push(ch);
    }

    fn push_system(&mut self, ch: char) {
        self.system_id.get_or_insert_with(String::new).push(ch);
    }
}

/// A spec-aligned HTML tokenizer.
///
/// The tokenizer borrows already-preprocessed UTF-8 input and produces a
/// pull-based stream of tokens. It records parse errors internally; call
/// [`Tokenizer::drain_errors`] after tokens to move them to your own
/// collector. `next_token` never panics on arbitrary input.
#[derive(Debug)]
pub struct Tokenizer<'a> {
    input: &'a str,
    pos: usize,
    state: State,
    mode: TokenizerMode,
    allow_cdata: bool,
    text: String,
    text_start: Option<usize>,
    tag_start: usize,
    tag: Option<TagBuilder>,
    comment: String,
    comment_start: usize,
    pi_start: usize,
    pi_target: String,
    pi_data: String,
    doctype: Option<DoctypeBuilder>,
    temp: String,
    last_start_tag: Option<String>,
    eof_emitted: bool,
    errors: Vec<ParseError>,
}

impl<'a> Tokenizer<'a> {
    /// Creates a tokenizer in the data state.
    #[must_use]
    pub fn new(input: &'a str) -> Self {
        Self {
            input,
            pos: 0,
            state: State::Data,
            mode: TokenizerMode::Data,
            allow_cdata: false,
            text: String::new(),
            text_start: None,
            tag_start: 0,
            tag: None,
            comment: String::new(),
            comment_start: 0,
            pi_start: 0,
            pi_target: String::new(),
            pi_data: String::new(),
            doctype: None,
            temp: String::new(),
            last_start_tag: None,
            eof_emitted: false,
            errors: Vec::new(),
        }
    }

    /// Returns the active tokenizer mode.
    #[must_use]
    pub fn mode(&self) -> TokenizerMode {
        self.mode
    }

    /// Switches the tokenizer to a public tokenizer mode.
    pub fn set_mode(&mut self, mode: TokenizerMode) {
        self.mode = mode;
        self.state = match mode {
            TokenizerMode::Data => State::Data,
            TokenizerMode::Rcdata => State::Rcdata,
            TokenizerMode::Rawtext => State::Rawtext,
            TokenizerMode::ScriptData => State::ScriptData,
            TokenizerMode::Plaintext => State::Plaintext,
        };
    }

    /// Controls whether `<![CDATA[` is parsed as CDATA (foreign content) or
    /// as a bogus comment with a parse error (HTML content).
    pub fn set_allow_cdata(&mut self, allow: bool) {
        self.allow_cdata = allow;
    }

    /// Moves pending tokenizer diagnostics into `out`.
    pub fn drain_errors(&mut self, out: &mut Vec<ParseError>) {
        out.append(&mut self.errors);
    }

    fn remaining(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn next_char(&mut self) -> Option<(char, usize)> {
        let ch = self.remaining().chars().next()?;
        let start = self.pos;
        self.pos += ch.len_utf8();
        Some((ch, start))
    }

    fn starts_with_ascii_case_insensitive(&self, needle: &str) -> bool {
        self.remaining()
            .as_bytes()
            .get(..needle.len())
            .is_some_and(|bytes| bytes.eq_ignore_ascii_case(needle.as_bytes()))
    }

    fn report(&mut self, code: ParseErrorCode, start: usize, end: usize) {
        self.errors
            .push(ParseError::new(code, ByteSpan::new(start, end)));
    }

    fn push_char(&mut self, ch: char, source_pos: usize) {
        if self.text.is_empty() {
            self.text_start = Some(source_pos);
        }
        self.text.push(ch);
    }

    fn push_str(&mut self, text: &str, source_pos: usize) {
        if text.is_empty() {
            return;
        }
        if self.text.is_empty() {
            self.text_start = Some(source_pos);
        }
        self.text.push_str(text);
    }

    fn take_character_token(&mut self) -> Token {
        let text = std::mem::take(&mut self.text);
        let start = self.text_start.take().unwrap_or(self.pos);
        Token::new(TokenKind::Character(text), ByteSpan::new(start, self.pos))
    }

    fn start_tag(&mut self, is_end: bool) {
        self.tag = Some(TagBuilder::new(is_end, self.tag_start));
    }

    fn emit_tag_token(&mut self, end: usize) -> Token {
        let Some(mut tag) = self.tag.take() else {
            self.state = State::Data;
            self.mode = TokenizerMode::Data;
            return Token::new(TokenKind::Eof, ByteSpan::empty(end));
        };
        tag.finish_attribute(&mut self.errors, end);
        if tag.is_end {
            if !tag.attributes.is_empty() {
                self.errors.push(ParseError::new(
                    ParseErrorCode::EndTagWithAttributes,
                    ByteSpan::new(tag.start, end),
                ));
            }
            if tag.self_closing {
                self.errors.push(ParseError::new(
                    ParseErrorCode::EndTagWithTrailingSolidus,
                    ByteSpan::new(tag.start, end),
                ));
            }
        } else {
            self.last_start_tag = Some(tag.name.clone());
        }
        let kind = if tag.is_end {
            TokenKind::EndTag(TagToken {
                name: tag.name,
                attributes: tag.attributes,
                self_closing: tag.self_closing,
            })
        } else {
            TokenKind::StartTag(TagToken {
                name: tag.name,
                attributes: tag.attributes,
                self_closing: tag.self_closing,
            })
        };
        self.state = State::Data;
        self.mode = TokenizerMode::Data;
        Token::new(kind, ByteSpan::new(tag.start, end))
    }

    fn take_comment_token(&mut self, end: usize) -> Token {
        let data = std::mem::take(&mut self.comment);
        Token::new(
            TokenKind::Comment(data),
            ByteSpan::new(self.comment_start, end),
        )
    }

    fn take_processing_instruction_token(&mut self, end: usize) -> Token {
        let target = self.pi_target.clone();
        let data = self.pi_data.clone();
        Token::new(
            TokenKind::ProcessingInstruction(crate::token::ProcessingInstructionToken {
                target,
                data,
            }),
            ByteSpan::new(self.pi_start, end),
        )
    }

    fn pi_to_bogus_comment(&mut self, pos: usize) {
        self.comment.clear();
        self.comment.push('?');
        self.comment.push_str(&self.temp);
        self.comment_start = self.pi_start;
        self.temp.clear();
        self.pos = pos;
        self.state = State::BogusComment;
    }

    fn take_doctype_token(&mut self, end: usize) -> Token {
        let builder = self
            .doctype
            .take()
            .unwrap_or_else(|| DoctypeBuilder::new(self.tag_start));
        Token::new(
            TokenKind::Doctype(DoctypeToken {
                name: builder.name,
                public_id: builder.public_id,
                system_id: builder.system_id,
                force_quirks: builder.force_quirks,
            }),
            ByteSpan::new(builder.start, end),
        )
    }

    fn eof_in_tag(&mut self) {
        let start = self.tag.as_ref().map_or(self.tag_start, |tag| tag.start);
        let end = self.input.len();
        self.report(ParseErrorCode::EofInTag, start, end);
        self.tag = None;
        self.state = State::Eof;
    }

    fn emit_doctype_and_finish(&mut self, end: usize, eof: bool, force_quirks: bool) -> Token {
        if let Some(builder) = self.doctype.as_mut() {
            builder.force_quirks = builder.force_quirks || force_quirks;
        }
        let token = self.take_doctype_token(end);
        if eof {
            self.state = State::Eof;
        } else {
            self.state = State::Data;
        }
        token
    }

    fn finish_comment_eof(&mut self) -> Token {
        self.report(
            ParseErrorCode::EofInComment,
            self.comment_start,
            self.input.len(),
        );
        let token = self.take_comment_token(self.input.len());
        self.state = State::Eof;
        token
    }

    fn is_appropriate_end_tag(&self) -> bool {
        self.tag.as_ref().is_some_and(|tag| {
            tag.is_end && self.last_start_tag.as_deref() == Some(tag.name.as_str())
        })
    }

    fn fallback_raw_end_tag(&mut self, state: State) {
        let temp = std::mem::take(&mut self.temp);
        let start = self.tag_start;
        self.tag = None;
        self.push_str("<", start);
        self.push_str("/", start + 1);
        self.push_str(&temp, start + 2);
        self.state = state;
    }

    /// Returns the next token. EOF is returned repeatedly after input ends.
    pub fn next_token(&mut self) -> Token {
        loop {
            match self.state {
                State::Data => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '<' => {
                            if !self.text.is_empty() {
                                self.pos = pos;
                                return self.take_character_token();
                            }
                            self.tag_start = pos;
                            self.state = State::TagOpen;
                        }
                        '&' => {
                            let replacement = consume_character_reference(
                                self.input,
                                &mut self.pos,
                                false,
                                &mut self.errors,
                            );
                            self.push_str(&replacement, pos);
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\0', pos);
                        }
                        _ => self.push_char(ch, pos),
                    }
                }
                State::Rcdata => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '<' => {
                            if !self.text.is_empty() {
                                self.pos = pos;
                                return self.take_character_token();
                            }
                            self.tag_start = pos;
                            self.temp.clear();
                            self.state = State::RcdataLessThanSign;
                        }
                        '&' => {
                            let replacement = consume_character_reference(
                                self.input,
                                &mut self.pos,
                                false,
                                &mut self.errors,
                            );
                            self.push_str(&replacement, pos);
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                        }
                        _ => self.push_char(ch, pos),
                    }
                }
                State::Rawtext => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '<' => {
                            if !self.text.is_empty() {
                                self.pos = pos;
                                return self.take_character_token();
                            }
                            self.tag_start = pos;
                            self.temp.clear();
                            self.state = State::RawtextLessThanSign;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                        }
                        _ => self.push_char(ch, pos),
                    }
                }
                State::ScriptData => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '<' => {
                            if !self.text.is_empty() {
                                self.pos = pos;
                                return self.take_character_token();
                            }
                            self.tag_start = pos;
                            self.temp.clear();
                            self.state = State::ScriptDataLessThanSign;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                        }
                        _ => self.push_char(ch, pos),
                    }
                }
                State::Plaintext => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::Eof;
                        continue;
                    };
                    if ch == '\0' {
                        self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                        self.push_char('\u{FFFD}', pos);
                    } else {
                        self.push_char(ch, pos);
                    }
                }
                State::TagOpen => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofBeforeTagName,
                            self.tag_start,
                            self.input.len(),
                        );
                        self.push_char('<', self.tag_start);
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '!' => self.state = State::MarkupDeclarationOpen,
                        '/' => self.state = State::EndTagOpen,
                        '?' => {
                            self.temp.clear();
                            self.pi_start = self.tag_start;
                            self.pi_target.clear();
                            self.pi_data.clear();
                            self.state = State::ProcessingInstructionOpen;
                        }
                        _ if ch.is_ascii_alphabetic() => {
                            self.start_tag(false);
                            self.pos = pos;
                            self.state = State::TagName;
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::InvalidFirstCharacterOfTagName,
                                self.tag_start,
                                pos + ch.len_utf8(),
                            );
                            self.push_char('<', self.tag_start);
                            self.pos = pos;
                            self.state = State::Data;
                        }
                    }
                }
                State::EndTagOpen => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofBeforeTagName,
                            self.tag_start,
                            self.input.len(),
                        );
                        self.push_str("</", self.tag_start);
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '>' => {
                            self.report(ParseErrorCode::MissingEndTagName, self.tag_start, pos + 1);
                            self.state = State::Data;
                        }
                        _ if ch.is_ascii_alphabetic() => {
                            self.start_tag(true);
                            self.pos = pos;
                            self.state = State::TagName;
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::InvalidFirstCharacterOfTagName,
                                self.tag_start,
                                pos + ch.len_utf8(),
                            );
                            self.comment.clear();
                            self.comment_start = self.tag_start;
                            self.pos = pos;
                            self.state = State::BogusComment;
                        }
                    }
                }
                State::TagName => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => self.state = State::BeforeAttributeName,
                        '/' => self.state = State::SelfClosingStartTag,
                        '>' => return self.emit_tag_token(pos + 1),
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            if let Some(tag) = self.tag.as_mut() {
                                tag.name.push('\u{FFFD}');
                            }
                        }
                        _ => {
                            if let Some(tag) = self.tag.as_mut() {
                                if ch.is_ascii_uppercase() {
                                    tag.name.push(ch.to_ascii_lowercase());
                                } else {
                                    tag.name.push(ch);
                                }
                            }
                        }
                    }
                }
                State::BeforeAttributeName => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {}
                        '/' | '>' => {
                            self.pos = pos;
                            self.state = State::AfterAttributeName;
                        }
                        '=' => {
                            self.report(
                                ParseErrorCode::UnexpectedEqualsSignBeforeAttributeName,
                                pos,
                                pos + 1,
                            );
                            if let Some(tag) = self.tag.as_mut() {
                                tag.start_attribute(&mut self.errors, pos);
                                tag.attr_name.push('=');
                            }
                            self.state = State::AttributeName;
                        }
                        _ => {
                            if let Some(tag) = self.tag.as_mut() {
                                tag.start_attribute(&mut self.errors, pos);
                            }
                            self.pos = pos;
                            self.state = State::AttributeName;
                        }
                    }
                }
                State::AttributeName => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::AfterAttributeName;
                        continue;
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' | '/' | '>' => {
                            self.pos = pos;
                            self.state = State::AfterAttributeName;
                        }
                        '=' => self.state = State::BeforeAttributeValue,
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_name.push('\u{FFFD}');
                            }
                        }
                        '"' | '\'' | '<' => {
                            self.report(
                                ParseErrorCode::UnexpectedCharacterInAttributeName,
                                pos,
                                pos + 1,
                            );
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_name.push(ch);
                            }
                        }
                        _ => {
                            if let Some(tag) = self.tag.as_mut() {
                                if ch.is_ascii_uppercase() {
                                    tag.attr_name.push(ch.to_ascii_lowercase());
                                } else {
                                    tag.attr_name.push(ch);
                                }
                            }
                        }
                    }
                }
                State::AfterAttributeName => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {}
                        '/' => self.state = State::SelfClosingStartTag,
                        '=' => self.state = State::BeforeAttributeValue,
                        '>' => return self.emit_tag_token(pos + 1),
                        _ => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceBetweenAttributes,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            if let Some(tag) = self.tag.as_mut() {
                                tag.start_attribute(&mut self.errors, pos);
                            }
                            self.pos = pos;
                            self.state = State::AttributeName;
                        }
                    }
                }
                State::BeforeAttributeValue => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {}
                        '"' => self.state = State::AttributeValueDoubleQuoted,
                        '\'' => self.state = State::AttributeValueSingleQuoted,
                        '>' => {
                            self.report(ParseErrorCode::MissingAttributeValue, pos, pos + 1);
                            return self.emit_tag_token(pos + 1);
                        }
                        _ => {
                            self.pos = pos;
                            self.state = State::AttributeValueUnquoted;
                        }
                    }
                }
                State::AttributeValueDoubleQuoted => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    match ch {
                        '"' => self.state = State::AfterAttributeValueQuoted,
                        '&' => {
                            let replacement = consume_character_reference(
                                self.input,
                                &mut self.pos,
                                true,
                                &mut self.errors,
                            );
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push_str(&replacement);
                            }
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push('\u{FFFD}');
                            }
                        }
                        _ => {
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push(ch);
                            }
                        }
                    }
                }
                State::AttributeValueSingleQuoted => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    match ch {
                        '\'' => self.state = State::AfterAttributeValueQuoted,
                        '&' => {
                            let replacement = consume_character_reference(
                                self.input,
                                &mut self.pos,
                                true,
                                &mut self.errors,
                            );
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push_str(&replacement);
                            }
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push('\u{FFFD}');
                            }
                        }
                        _ => {
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push(ch);
                            }
                        }
                    }
                }
                State::AttributeValueUnquoted => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {
                            self.state = State::BeforeAttributeName;
                        }
                        '&' => {
                            let replacement = consume_character_reference(
                                self.input,
                                &mut self.pos,
                                true,
                                &mut self.errors,
                            );
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push_str(&replacement);
                            }
                        }
                        '>' => return self.emit_tag_token(pos + 1),
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push('\u{FFFD}');
                            }
                        }
                        '"' | '\'' | '<' | '=' | '`' => {
                            self.report(
                                ParseErrorCode::UnexpectedCharacterInUnquotedAttributeValue,
                                pos,
                                pos + 1,
                            );
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push(ch);
                            }
                        }
                        _ => {
                            if let Some(tag) = self.tag.as_mut() {
                                tag.attr_value.push(ch);
                            }
                        }
                    }
                }
                State::AfterAttributeValueQuoted => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => self.state = State::BeforeAttributeName,
                        '/' => self.state = State::SelfClosingStartTag,
                        '>' => return self.emit_tag_token(pos + 1),
                        _ => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceBetweenAttributes,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            self.pos = pos;
                            self.state = State::BeforeAttributeName;
                        }
                    }
                }
                State::SelfClosingStartTag => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.eof_in_tag();
                        continue;
                    };
                    if ch == '>' {
                        if let Some(tag) = self.tag.as_mut() {
                            tag.self_closing = true;
                        }
                        return self.emit_tag_token(pos + 1);
                    }
                    self.report(
                        ParseErrorCode::UnexpectedSolidusInTag,
                        pos,
                        pos + ch.len_utf8(),
                    );
                    self.pos = pos;
                    self.state = State::BeforeAttributeName;
                }
                State::MarkupDeclarationOpen => {
                    if self.remaining().starts_with("--") {
                        self.pos += 2;
                        self.comment.clear();
                        self.comment_start = self.tag_start;
                        self.state = State::CommentStart;
                    } else if self.starts_with_ascii_case_insensitive("DOCTYPE") {
                        self.pos += 7;
                        self.doctype = Some(DoctypeBuilder::new(self.tag_start));
                        self.state = State::Doctype;
                    } else if self.remaining().starts_with("[CDATA[") {
                        self.pos += 7;
                        if self.allow_cdata {
                            self.state = State::CdataSection;
                        } else {
                            self.report(
                                ParseErrorCode::CdataInHtmlContent,
                                self.tag_start,
                                self.pos,
                            );
                            self.comment.clear();
                            self.comment.push_str("[CDATA[");
                            self.comment_start = self.tag_start;
                            self.state = State::BogusComment;
                        }
                    } else {
                        self.report(
                            ParseErrorCode::IncorrectlyOpenedComment,
                            self.tag_start,
                            self.pos,
                        );
                        self.comment.clear();
                        self.comment_start = self.tag_start;
                        self.state = State::BogusComment;
                    }
                }
                State::BogusComment => {
                    let Some((ch, pos)) = self.next_char() else {
                        let token = self.take_comment_token(self.input.len());
                        self.state = State::Eof;
                        return token;
                    };
                    match ch {
                        '>' => {
                            let token = self.take_comment_token(pos + 1);
                            self.state = State::Data;
                            return token;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.comment.push('\u{FFFD}');
                        }
                        _ => self.comment.push(ch),
                    }
                }
                State::CommentStart => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    match ch {
                        '-' => self.state = State::CommentStartDash,
                        '>' => {
                            self.report(
                                ParseErrorCode::AbruptClosingOfEmptyComment,
                                self.comment_start,
                                pos + 1,
                            );
                            let token = self.take_comment_token(pos + 1);
                            self.state = State::Data;
                            return token;
                        }
                        _ => {
                            self.pos = pos;
                            self.state = State::Comment;
                        }
                    }
                }
                State::CommentStartDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    match ch {
                        '-' => self.state = State::CommentEnd,
                        '>' => {
                            self.report(
                                ParseErrorCode::AbruptClosingOfEmptyComment,
                                self.comment_start,
                                pos + 1,
                            );
                            let token = self.take_comment_token(pos + 1);
                            self.state = State::Data;
                            return token;
                        }
                        _ => {
                            self.comment.push('-');
                            self.pos = pos;
                            self.state = State::Comment;
                        }
                    }
                }
                State::Comment => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    match ch {
                        '<' => {
                            self.comment.push('<');
                            self.state = State::CommentLessThanSign;
                        }
                        '-' => self.state = State::CommentEndDash,
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.comment.push('\u{FFFD}');
                        }
                        _ => self.comment.push(ch),
                    }
                }
                State::CommentLessThanSign => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    match ch {
                        '!' => {
                            self.comment.push('!');
                            self.state = State::CommentLessThanSignBang;
                        }
                        '<' => self.comment.push('<'),
                        _ => {
                            self.pos = pos;
                            self.state = State::Comment;
                        }
                    }
                }
                State::CommentLessThanSignBang => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    if ch == '-' {
                        self.state = State::CommentLessThanSignBangDash;
                    } else {
                        self.pos = pos;
                        self.state = State::Comment;
                    }
                }
                State::CommentLessThanSignBangDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    if ch == '-' {
                        self.state = State::CommentLessThanSignBangDashDash;
                    } else {
                        self.pos = pos;
                        self.state = State::CommentEndDash;
                    }
                }
                State::CommentLessThanSignBangDashDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::CommentEnd;
                        continue;
                    };
                    if ch != '>' {
                        self.report(ParseErrorCode::NestedComment, self.comment_start, pos + 1);
                    }
                    self.pos = pos;
                    self.state = State::CommentEnd;
                }
                State::CommentEndDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    if ch == '-' {
                        self.state = State::CommentEnd;
                    } else {
                        self.comment.push('-');
                        self.pos = pos;
                        self.state = State::Comment;
                    }
                }
                State::CommentEnd => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    match ch {
                        '>' => {
                            let token = self.take_comment_token(pos + 1);
                            self.state = State::Data;
                            return token;
                        }
                        '!' => self.state = State::CommentEndBang,
                        '-' => self.comment.push('-'),
                        _ => {
                            self.comment.push_str("--");
                            self.pos = pos;
                            self.state = State::Comment;
                        }
                    }
                }
                State::CommentEndBang => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.finish_comment_eof();
                    };
                    match ch {
                        '-' => {
                            self.comment.push_str("--!");
                            self.state = State::CommentEndDash;
                        }
                        '>' => {
                            self.report(
                                ParseErrorCode::IncorrectlyClosedComment,
                                self.comment_start,
                                pos + 1,
                            );
                            let token = self.take_comment_token(pos + 1);
                            self.state = State::Data;
                            return token;
                        }
                        _ => {
                            self.comment.push_str("--!");
                            self.pos = pos;
                            self.state = State::Comment;
                        }
                    }
                }
                State::Doctype => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => self.state = State::BeforeDoctypeName,
                        '>' => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceBeforeDoctypeName,
                                pos,
                                pos + 1,
                            );
                            self.pos = pos;
                            self.state = State::BeforeDoctypeName;
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceBeforeDoctypeName,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            self.pos = pos;
                            self.state = State::BeforeDoctypeName;
                        }
                    }
                }
                State::BeforeDoctypeName => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {}
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.name = Some(String::from("\u{FFFD}"));
                            }
                            self.state = State::DoctypeName;
                        }
                        '>' => {
                            self.report(
                                ParseErrorCode::MissingDoctypeName,
                                self.tag_start,
                                pos + 1,
                            );
                            self.doctype = Some(DoctypeBuilder::new(self.tag_start));
                            return self.emit_doctype_and_finish(pos + 1, false, true);
                        }
                        _ => {
                            if let Some(doctype) = self.doctype.as_mut() {
                                let lowered = if ch.is_ascii_uppercase() {
                                    ch.to_ascii_lowercase()
                                } else {
                                    ch
                                };
                                doctype.name = Some(String::from(lowered));
                            }
                            self.state = State::DoctypeName;
                        }
                    }
                }
                State::DoctypeName => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => self.state = State::AfterDoctypeName,
                        '>' => return self.emit_doctype_and_finish(pos + 1, false, false),
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.push_name('\u{FFFD}');
                            }
                        }
                        _ => {
                            if let Some(doctype) = self.doctype.as_mut() {
                                if ch.is_ascii_uppercase() {
                                    doctype.push_name(ch.to_ascii_lowercase());
                                } else {
                                    doctype.push_name(ch);
                                }
                            }
                        }
                    }
                }
                State::AfterDoctypeName => {
                    if self.remaining().is_empty() {
                        return self.doctype_eof();
                    }
                    if self
                        .remaining()
                        .chars()
                        .next()
                        .is_some_and(|ch| matches!(ch, '\t' | '\n' | '\u{0C}' | ' '))
                    {
                        let _ = self.next_char();
                        continue;
                    }
                    if self.starts_with_ascii_case_insensitive("PUBLIC") {
                        self.pos += 6;
                        self.state = State::AfterDoctypePublicKeyword;
                        continue;
                    }
                    if self.starts_with_ascii_case_insensitive("SYSTEM") {
                        self.pos += 6;
                        self.state = State::AfterDoctypeSystemKeyword;
                        continue;
                    }
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    if ch == '>' {
                        return self.emit_doctype_and_finish(pos + 1, false, false);
                    }
                    self.report(
                        ParseErrorCode::InvalidCharacterSequenceAfterDoctypeName,
                        pos,
                        pos + ch.len_utf8(),
                    );
                    if let Some(doctype) = self.doctype.as_mut() {
                        doctype.force_quirks = true;
                    }
                    self.pos = pos;
                    self.state = State::BogusDoctype;
                }
                State::AfterDoctypePublicKeyword => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {
                            self.state = State::BeforeDoctypePublicIdentifier;
                        }
                        '"' => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceAfterDoctypePublicKeyword,
                                pos,
                                pos + 1,
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.public_id = Some(String::new());
                            }
                            self.state = State::DoctypePublicIdentifierDoubleQuoted;
                        }
                        '\'' => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceAfterDoctypePublicKeyword,
                                pos,
                                pos + 1,
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.public_id = Some(String::new());
                            }
                            self.state = State::DoctypePublicIdentifierSingleQuoted;
                        }
                        '>' => {
                            self.report(
                                ParseErrorCode::MissingDoctypePublicIdentifier,
                                pos,
                                pos + 1,
                            );
                            return self.emit_doctype_and_finish(pos + 1, false, true);
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::InvalidCharacterSequenceAfterDoctypeName,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.force_quirks = true;
                            }
                            self.pos = pos;
                            self.state = State::BogusDoctype;
                        }
                    }
                }
                State::BeforeDoctypePublicIdentifier => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {}
                        '"' => {
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.public_id = Some(String::new());
                            }
                            self.state = State::DoctypePublicIdentifierDoubleQuoted;
                        }
                        '\'' => {
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.public_id = Some(String::new());
                            }
                            self.state = State::DoctypePublicIdentifierSingleQuoted;
                        }
                        '>' => {
                            self.report(
                                ParseErrorCode::MissingDoctypePublicIdentifier,
                                pos,
                                pos + 1,
                            );
                            return self.emit_doctype_and_finish(pos + 1, false, true);
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::InvalidCharacterSequenceAfterDoctypeName,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.force_quirks = true;
                            }
                            self.pos = pos;
                            self.state = State::BogusDoctype;
                        }
                    }
                }
                State::DoctypePublicIdentifierDoubleQuoted
                | State::DoctypePublicIdentifierSingleQuoted => {
                    let quote = if self.state == State::DoctypePublicIdentifierDoubleQuoted {
                        '"'
                    } else {
                        '\''
                    };
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    if ch == quote {
                        self.state = State::AfterDoctypePublicIdentifier;
                    } else if ch == '\0' {
                        self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                        if let Some(doctype) = self.doctype.as_mut() {
                            doctype.push_public('\u{FFFD}');
                        }
                    } else if ch == '>' {
                        self.report(
                            ParseErrorCode::AbruptDoctypePublicIdentifier,
                            self.tag_start,
                            pos + 1,
                        );
                        return self.emit_doctype_and_finish(pos + 1, false, true);
                    } else if let Some(doctype) = self.doctype.as_mut() {
                        doctype.push_public(ch);
                    }
                }
                State::AfterDoctypePublicIdentifier => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {
                            self.state = State::BetweenDoctypePublicAndSystemIdentifiers;
                        }
                        '>' => return self.emit_doctype_and_finish(pos + 1, false, false),
                        '"' => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceBetweenDoctypePublicAndSystemIdentifiers,
                                pos,
                                pos + 1,
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.system_id = Some(String::new());
                            }
                            self.state = State::DoctypeSystemIdentifierDoubleQuoted;
                        }
                        '\'' => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceBetweenDoctypePublicAndSystemIdentifiers,
                                pos,
                                pos + 1,
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.system_id = Some(String::new());
                            }
                            self.state = State::DoctypeSystemIdentifierSingleQuoted;
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::InvalidCharacterSequenceAfterDoctypeName,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.force_quirks = true;
                            }
                            self.pos = pos;
                            self.state = State::BogusDoctype;
                        }
                    }
                }
                State::BetweenDoctypePublicAndSystemIdentifiers => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {}
                        '>' => return self.emit_doctype_and_finish(pos + 1, false, false),
                        '"' => {
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.system_id = Some(String::new());
                            }
                            self.state = State::DoctypeSystemIdentifierDoubleQuoted;
                        }
                        '\'' => {
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.system_id = Some(String::new());
                            }
                            self.state = State::DoctypeSystemIdentifierSingleQuoted;
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::InvalidCharacterSequenceAfterDoctypeName,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.force_quirks = true;
                            }
                            self.pos = pos;
                            self.state = State::BogusDoctype;
                        }
                    }
                }
                State::AfterDoctypeSystemKeyword => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {
                            self.state = State::BeforeDoctypeSystemIdentifier;
                        }
                        '"' => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceAfterDoctypeSystemKeyword,
                                pos,
                                pos + 1,
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.system_id = Some(String::new());
                            }
                            self.state = State::DoctypeSystemIdentifierDoubleQuoted;
                        }
                        '\'' => {
                            self.report(
                                ParseErrorCode::MissingWhitespaceAfterDoctypeSystemKeyword,
                                pos,
                                pos + 1,
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.system_id = Some(String::new());
                            }
                            self.state = State::DoctypeSystemIdentifierSingleQuoted;
                        }
                        '>' => {
                            self.report(
                                ParseErrorCode::MissingDoctypeSystemIdentifier,
                                pos,
                                pos + 1,
                            );
                            return self.emit_doctype_and_finish(pos + 1, false, true);
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::InvalidCharacterSequenceAfterDoctypeName,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.force_quirks = true;
                            }
                            self.pos = pos;
                            self.state = State::BogusDoctype;
                        }
                    }
                }
                State::BeforeDoctypeSystemIdentifier => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {}
                        '"' => {
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.system_id = Some(String::new());
                            }
                            self.state = State::DoctypeSystemIdentifierDoubleQuoted;
                        }
                        '\'' => {
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.system_id = Some(String::new());
                            }
                            self.state = State::DoctypeSystemIdentifierSingleQuoted;
                        }
                        '>' => {
                            self.report(
                                ParseErrorCode::MissingDoctypeSystemIdentifier,
                                pos,
                                pos + 1,
                            );
                            return self.emit_doctype_and_finish(pos + 1, false, true);
                        }
                        _ => {
                            self.report(
                                ParseErrorCode::InvalidCharacterSequenceAfterDoctypeName,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            if let Some(doctype) = self.doctype.as_mut() {
                                doctype.force_quirks = true;
                            }
                            self.pos = pos;
                            self.state = State::BogusDoctype;
                        }
                    }
                }
                State::DoctypeSystemIdentifierDoubleQuoted
                | State::DoctypeSystemIdentifierSingleQuoted => {
                    let quote = if self.state == State::DoctypeSystemIdentifierDoubleQuoted {
                        '"'
                    } else {
                        '\''
                    };
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    if ch == quote {
                        self.state = State::AfterDoctypeSystemIdentifier;
                    } else if ch == '\0' {
                        self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                        if let Some(doctype) = self.doctype.as_mut() {
                            doctype.push_system('\u{FFFD}');
                        }
                    } else if ch == '>' {
                        self.report(
                            ParseErrorCode::AbruptDoctypeSystemIdentifier,
                            self.tag_start,
                            pos + 1,
                        );
                        return self.emit_doctype_and_finish(pos + 1, false, true);
                    } else if let Some(doctype) = self.doctype.as_mut() {
                        doctype.push_system(ch);
                    }
                }
                State::AfterDoctypeSystemIdentifier => {
                    let Some((ch, pos)) = self.next_char() else {
                        return self.doctype_eof();
                    };
                    match ch {
                        '\t' | '\n' | '\u{0C}' | ' ' => {}
                        '>' => return self.emit_doctype_and_finish(pos + 1, false, false),
                        _ => {
                            self.report(
                                ParseErrorCode::UnexpectedCharacterAfterDoctypeSystemIdentifier,
                                pos,
                                pos + ch.len_utf8(),
                            );
                            self.pos = pos;
                            self.state = State::BogusDoctype;
                        }
                    }
                }
                State::BogusDoctype => {
                    let Some((ch, pos)) = self.next_char() else {
                        let token = self.take_doctype_token(self.input.len());
                        self.state = State::Eof;
                        return token;
                    };
                    if ch == '>' {
                        return self.emit_doctype_and_finish(pos + 1, false, false);
                    }
                    if ch == '\0' {
                        self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                    }
                }
                State::CdataSection => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(ParseErrorCode::EofInCdata, self.tag_start, self.input.len());
                        self.state = State::Eof;
                        continue;
                    };
                    if ch == ']' {
                        self.state = State::CdataSectionBracket;
                    } else {
                        self.push_char(ch, pos);
                    }
                }
                State::CdataSectionBracket => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_char(']', self.pos.saturating_sub(1));
                        self.state = State::CdataSection;
                        continue;
                    };
                    if ch == ']' {
                        self.state = State::CdataSectionEnd;
                    } else {
                        self.push_char(']', pos.saturating_sub(1));
                        self.pos = pos;
                        self.state = State::CdataSection;
                    }
                }
                State::CdataSectionEnd => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_str("]]", self.pos.saturating_sub(2));
                        self.state = State::CdataSection;
                        continue;
                    };
                    match ch {
                        ']' => self.push_char(']', pos),
                        '>' => self.state = State::Data,
                        _ => {
                            self.push_str("]]", pos.saturating_sub(2));
                            self.pos = pos;
                            self.state = State::CdataSection;
                        }
                    }
                }
                State::RcdataLessThanSign => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_char('<', self.tag_start);
                        self.state = State::Eof;
                        continue;
                    };
                    if ch == '/' {
                        self.temp.clear();
                        self.state = State::RcdataEndTagOpen;
                    } else {
                        self.push_char('<', self.tag_start);
                        self.pos = pos;
                        self.state = State::Rcdata;
                    }
                }
                State::RcdataEndTagOpen => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_str("</", self.tag_start);
                        self.state = State::Rcdata;
                        continue;
                    };
                    if ch.is_ascii_alphabetic() {
                        self.start_tag(true);
                        self.temp.clear();
                        self.pos = pos;
                        self.state = State::RcdataEndTagName;
                    } else {
                        self.push_str("</", self.tag_start);
                        self.pos = pos;
                        self.state = State::Rcdata;
                    }
                }
                State::RcdataEndTagName => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.fallback_raw_end_tag(State::Rcdata);
                        continue;
                    };
                    if ch.is_ascii_alphabetic() {
                        if let Some(tag) = self.tag.as_mut() {
                            tag.name.push(ch.to_ascii_lowercase());
                        }
                        self.temp.push(ch);
                    } else if matches!(ch, '\t' | '\n' | '\u{0C}' | ' ' | '/' | '>')
                        && self.is_appropriate_end_tag()
                    {
                        match ch {
                            '\t' | '\n' | '\u{0C}' | ' ' => {
                                self.state = State::BeforeAttributeName;
                            }
                            '/' => self.state = State::SelfClosingStartTag,
                            '>' => return self.emit_tag_token(pos + 1),
                            _ => {}
                        }
                    } else {
                        self.fallback_raw_end_tag(State::Rcdata);
                        self.pos = pos;
                    }
                }
                State::RawtextLessThanSign => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_char('<', self.tag_start);
                        self.state = State::Eof;
                        continue;
                    };
                    if ch == '/' {
                        self.temp.clear();
                        self.state = State::RawtextEndTagOpen;
                    } else {
                        self.push_char('<', self.tag_start);
                        self.pos = pos;
                        self.state = State::Rawtext;
                    }
                }
                State::RawtextEndTagOpen => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_str("</", self.tag_start);
                        self.state = State::Rawtext;
                        continue;
                    };
                    if ch.is_ascii_alphabetic() {
                        self.start_tag(true);
                        self.temp.clear();
                        self.pos = pos;
                        self.state = State::RawtextEndTagName;
                    } else {
                        self.push_str("</", self.tag_start);
                        self.pos = pos;
                        self.state = State::Rawtext;
                    }
                }
                State::RawtextEndTagName => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.fallback_raw_end_tag(State::Rawtext);
                        continue;
                    };
                    if ch.is_ascii_alphabetic() {
                        if let Some(tag) = self.tag.as_mut() {
                            tag.name.push(ch.to_ascii_lowercase());
                        }
                        self.temp.push(ch);
                    } else if matches!(ch, '\t' | '\n' | '\u{0C}' | ' ' | '/' | '>')
                        && self.is_appropriate_end_tag()
                    {
                        match ch {
                            '\t' | '\n' | '\u{0C}' | ' ' => {
                                self.state = State::BeforeAttributeName;
                            }
                            '/' => self.state = State::SelfClosingStartTag,
                            '>' => return self.emit_tag_token(pos + 1),
                            _ => {}
                        }
                    } else {
                        self.fallback_raw_end_tag(State::Rawtext);
                        self.pos = pos;
                    }
                }
                State::ScriptDataLessThanSign => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_char('<', self.tag_start);
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '/' => {
                            self.temp.clear();
                            self.state = State::ScriptDataEndTagOpen;
                        }
                        '!' => {
                            self.push_char('<', self.tag_start);
                            self.push_char('!', pos);
                            self.state = State::ScriptDataEscapeStart;
                        }
                        _ => {
                            self.push_char('<', self.tag_start);
                            self.pos = pos;
                            self.state = State::ScriptData;
                        }
                    }
                }
                State::ScriptDataEndTagOpen => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_str("</", self.tag_start);
                        self.state = State::ScriptData;
                        continue;
                    };
                    if ch.is_ascii_alphabetic() {
                        self.start_tag(true);
                        self.temp.clear();
                        self.pos = pos;
                        self.state = State::ScriptDataEndTagName;
                    } else {
                        self.push_str("</", self.tag_start);
                        self.pos = pos;
                        self.state = State::ScriptData;
                    }
                }
                State::ScriptDataEndTagName => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.fallback_raw_end_tag(State::ScriptData);
                        continue;
                    };
                    if ch.is_ascii_alphabetic() {
                        if let Some(tag) = self.tag.as_mut() {
                            tag.name.push(ch.to_ascii_lowercase());
                        }
                        self.temp.push(ch);
                    } else if matches!(ch, '\t' | '\n' | '\u{0C}' | ' ' | '/' | '>')
                        && self.is_appropriate_end_tag()
                    {
                        match ch {
                            '\t' | '\n' | '\u{0C}' | ' ' => {
                                self.state = State::BeforeAttributeName;
                            }
                            '/' => self.state = State::SelfClosingStartTag,
                            '>' => return self.emit_tag_token(pos + 1),
                            _ => {}
                        }
                    } else {
                        self.fallback_raw_end_tag(State::ScriptData);
                        self.pos = pos;
                    }
                }
                State::ScriptDataEscapeStart => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::Eof;
                        continue;
                    };
                    if ch == '-' {
                        self.push_char('-', pos);
                        self.state = State::ScriptDataEscapeStartDash;
                    } else {
                        self.pos = pos;
                        self.state = State::ScriptData;
                    }
                }
                State::ScriptDataEscapeStartDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::Eof;
                        continue;
                    };
                    if ch == '-' {
                        self.push_char('-', pos);
                        self.state = State::ScriptDataEscapedDashDash;
                    } else {
                        self.pos = pos;
                        self.state = State::ScriptData;
                    }
                }
                State::ScriptDataEscaped => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInScriptHtmlCommentLikeText,
                            self.tag_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '-' => {
                            self.push_char('-', pos);
                            self.state = State::ScriptDataEscapedDash;
                        }
                        '<' => {
                            if !self.text.is_empty() {
                                self.pos = pos;
                                return self.take_character_token();
                            }
                            self.tag_start = pos;
                            self.state = State::ScriptDataEscapedLessThanSign;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                        }
                        _ => self.push_char(ch, pos),
                    }
                }
                State::ScriptDataEscapedDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInScriptHtmlCommentLikeText,
                            self.tag_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '-' => {
                            self.push_char('-', pos);
                            self.state = State::ScriptDataEscapedDashDash;
                        }
                        '<' => {
                            if !self.text.is_empty() {
                                self.pos = pos;
                                return self.take_character_token();
                            }
                            self.tag_start = pos;
                            self.state = State::ScriptDataEscapedLessThanSign;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                            self.state = State::ScriptDataEscaped;
                        }
                        _ => {
                            self.push_char(ch, pos);
                            self.state = State::ScriptDataEscaped;
                        }
                    }
                }
                State::ScriptDataEscapedDashDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInScriptHtmlCommentLikeText,
                            self.tag_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '-' => self.push_char('-', pos),
                        '<' => {
                            if !self.text.is_empty() {
                                self.pos = pos;
                                return self.take_character_token();
                            }
                            self.tag_start = pos;
                            self.state = State::ScriptDataEscapedLessThanSign;
                        }
                        '>' => {
                            self.push_char('>', pos);
                            self.state = State::ScriptData;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                            self.state = State::ScriptDataEscaped;
                        }
                        _ => {
                            self.push_char(ch, pos);
                            self.state = State::ScriptDataEscaped;
                        }
                    }
                }
                State::ScriptDataEscapedLessThanSign => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_char('<', self.tag_start);
                        self.state = State::ScriptDataEscaped;
                        continue;
                    };
                    if ch == '/' {
                        self.temp.clear();
                        self.state = State::ScriptDataEscapedEndTagOpen;
                    } else if ch.is_ascii_alphabetic() {
                        self.temp.clear();
                        self.push_char('<', self.tag_start);
                        self.push_char(ch, pos);
                        self.temp.push(ch.to_ascii_lowercase());
                        self.state = State::ScriptDataDoubleEscapeStart;
                    } else {
                        self.push_char('<', self.tag_start);
                        self.pos = pos;
                        self.state = State::ScriptDataEscaped;
                    }
                }
                State::ScriptDataEscapedEndTagOpen => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.push_str("</", self.tag_start);
                        self.state = State::ScriptDataEscaped;
                        continue;
                    };
                    if ch.is_ascii_alphabetic() {
                        self.start_tag(true);
                        self.temp.clear();
                        self.pos = pos;
                        self.state = State::ScriptDataEscapedEndTagName;
                    } else {
                        self.push_str("</", self.tag_start);
                        self.pos = pos;
                        self.state = State::ScriptDataEscaped;
                    }
                }
                State::ScriptDataEscapedEndTagName => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.fallback_raw_end_tag(State::ScriptDataEscaped);
                        continue;
                    };
                    if ch.is_ascii_alphabetic() {
                        if let Some(tag) = self.tag.as_mut() {
                            tag.name.push(ch.to_ascii_lowercase());
                        }
                        self.temp.push(ch);
                    } else if matches!(ch, '\t' | '\n' | '\u{0C}' | ' ' | '/' | '>')
                        && self.is_appropriate_end_tag()
                    {
                        match ch {
                            '\t' | '\n' | '\u{0C}' | ' ' => {
                                self.state = State::BeforeAttributeName;
                            }
                            '/' => self.state = State::SelfClosingStartTag,
                            '>' => return self.emit_tag_token(pos + 1),
                            _ => {}
                        }
                    } else {
                        self.fallback_raw_end_tag(State::ScriptDataEscaped);
                        self.pos = pos;
                    }
                }
                State::ScriptDataDoubleEscapeStart => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::ScriptDataEscaped;
                        continue;
                    };
                    if matches!(ch, '\t' | '\n' | '\u{0C}' | ' ' | '/' | '>') {
                        self.push_char(ch, pos);
                        self.state = if self.temp == "script" {
                            State::ScriptDataDoubleEscaped
                        } else {
                            State::ScriptDataEscaped
                        };
                    } else if ch.is_ascii_alphabetic() {
                        self.temp.push(ch.to_ascii_lowercase());
                        self.push_char(ch, pos);
                    } else {
                        self.pos = pos;
                        self.state = State::ScriptDataEscaped;
                    }
                }
                State::ScriptDataDoubleEscaped => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInScriptHtmlCommentLikeText,
                            self.tag_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '-' => {
                            self.push_char('-', pos);
                            self.state = State::ScriptDataDoubleEscapedDash;
                        }
                        '<' => {
                            self.push_char('<', pos);
                            self.state = State::ScriptDataDoubleEscapedLessThanSign;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                        }
                        _ => self.push_char(ch, pos),
                    }
                }
                State::ScriptDataDoubleEscapedDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInScriptHtmlCommentLikeText,
                            self.tag_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '-' => {
                            self.push_char('-', pos);
                            self.state = State::ScriptDataDoubleEscapedDashDash;
                        }
                        '<' => {
                            self.push_char('<', pos);
                            self.state = State::ScriptDataDoubleEscapedLessThanSign;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                            self.state = State::ScriptDataDoubleEscaped;
                        }
                        _ => {
                            self.push_char(ch, pos);
                            self.state = State::ScriptDataDoubleEscaped;
                        }
                    }
                }
                State::ScriptDataDoubleEscapedDashDash => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInScriptHtmlCommentLikeText,
                            self.tag_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '-' => self.push_char('-', pos),
                        '<' => {
                            self.push_char('<', pos);
                            self.state = State::ScriptDataDoubleEscapedLessThanSign;
                        }
                        '>' => {
                            self.push_char('>', pos);
                            self.state = State::ScriptData;
                        }
                        '\0' => {
                            self.report(ParseErrorCode::UnexpectedNullCharacter, pos, pos + 1);
                            self.push_char('\u{FFFD}', pos);
                            self.state = State::ScriptDataDoubleEscaped;
                        }
                        _ => {
                            self.push_char(ch, pos);
                            self.state = State::ScriptDataDoubleEscaped;
                        }
                    }
                }
                State::ScriptDataDoubleEscapedLessThanSign => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::ScriptDataDoubleEscaped;
                        continue;
                    };
                    if ch == '/' {
                        self.temp.clear();
                        self.push_char('/', pos);
                        self.state = State::ScriptDataDoubleEscapeEnd;
                    } else {
                        self.pos = pos;
                        self.state = State::ScriptDataDoubleEscaped;
                    }
                }
                State::ScriptDataDoubleEscapeEnd => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.state = State::ScriptDataDoubleEscaped;
                        continue;
                    };
                    if matches!(ch, '\t' | '\n' | '\u{0C}' | ' ' | '/' | '>') {
                        self.push_char(ch, pos);
                        self.state = if self.temp == "script" {
                            State::ScriptDataEscaped
                        } else {
                            State::ScriptDataDoubleEscaped
                        };
                    } else if ch.is_ascii_alphabetic() {
                        self.temp.push(ch.to_ascii_lowercase());
                        self.push_char(ch, pos);
                    } else {
                        self.pos = pos;
                        self.state = State::ScriptDataDoubleEscaped;
                    }
                }
                State::ProcessingInstructionOpen => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInProcessingInstruction,
                            self.pi_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    if ch.is_ascii_alphabetic() || ch == '_' {
                        self.pos = pos;
                        self.temp.clear();
                        self.state = State::ProcessingInstructionTarget;
                    } else {
                        self.report(
                            ParseErrorCode::InvalidFirstCharacterOfProcessingInstructionTarget,
                            self.pi_start,
                            pos + ch.len_utf8(),
                        );
                        self.pi_to_bogus_comment(pos);
                    }
                }
                State::ProcessingInstructionTarget => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInProcessingInstruction,
                            self.pi_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    if matches!(ch, '\t' | '\n' | '\u{0C}' | ' ' | '?' | '>') {
                        let target = std::mem::take(&mut self.temp);
                        if target.eq_ignore_ascii_case("xml")
                            || target.eq_ignore_ascii_case("xml-stylesheet")
                        {
                            self.temp = target;
                            self.report(
                                ParseErrorCode::DisallowedProcessingInstructionTarget,
                                self.pi_start,
                                pos + ch.len_utf8(),
                            );
                            self.pi_to_bogus_comment(pos);
                        } else {
                            self.pi_target = target;
                            self.pi_data.clear();
                            self.pos = pos;
                            self.state = State::AfterProcessingInstructionTarget;
                        }
                    } else if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                        self.temp.push(ch);
                    } else {
                        self.report(
                            ParseErrorCode::InvalidProcessingInstructionTarget,
                            self.pi_start,
                            pos + ch.len_utf8(),
                        );
                        self.pi_to_bogus_comment(pos);
                    }
                }
                State::AfterProcessingInstructionTarget => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInProcessingInstruction,
                            self.pi_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    if matches!(ch, '\t' | '\n' | '\u{0C}' | ' ') {
                        // Whitespace after the target is ignored.
                    } else {
                        self.pos = pos;
                        self.state = State::ProcessingInstructionData;
                    }
                }
                State::ProcessingInstructionData => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInProcessingInstruction,
                            self.pi_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    match ch {
                        '?' => self.state = State::ProcessingInstructionQuestionable,
                        '>' => {
                            let token = self.take_processing_instruction_token(pos + 1);
                            self.state = State::Data;
                            return token;
                        }
                        _ => self.pi_data.push(ch),
                    }
                }
                State::ProcessingInstructionQuestionable => {
                    let Some((ch, pos)) = self.next_char() else {
                        self.report(
                            ParseErrorCode::EofInProcessingInstruction,
                            self.pi_start,
                            self.input.len(),
                        );
                        self.state = State::Eof;
                        continue;
                    };
                    if ch == '>' {
                        let token = self.take_processing_instruction_token(pos + 1);
                        self.state = State::Data;
                        return token;
                    }
                    self.pi_data.push('?');
                    self.pos = pos;
                    self.state = State::ProcessingInstructionData;
                }
                State::Eof => {
                    if !self.text.is_empty() {
                        return self.take_character_token();
                    }
                    self.eof_emitted = true;
                    return Token::new(TokenKind::Eof, ByteSpan::empty(self.input.len()));
                }
            }
        }
    }

    fn doctype_eof(&mut self) -> Token {
        self.report(
            ParseErrorCode::EofInDoctype,
            self.tag_start,
            self.input.len(),
        );
        self.emit_doctype_and_finish(self.input.len(), true, true)
    }
}
