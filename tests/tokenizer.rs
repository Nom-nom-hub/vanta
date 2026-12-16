use vanta::core::ByteSpan;
use vanta::dom::Attribute;
use vanta::html::{
    DoctypeToken, ParseErrorCode, ProcessingInstructionToken, TagToken, Token, TokenKind,
    Tokenizer, TokenizerMode,
};

fn tokenize_with(
    input: &str,
    mode: TokenizerMode,
    allow_cdata: bool,
) -> (Vec<Token>, Vec<ParseErrorCode>) {
    let mut tokenizer = Tokenizer::new(input);
    tokenizer.set_mode(mode);
    tokenizer.set_allow_cdata(allow_cdata);
    let mut tokens = Vec::new();
    let mut errors = Vec::new();
    loop {
        let token = tokenizer.next_token();
        tokenizer.drain_errors(&mut errors);
        let is_eof = matches!(token.kind, TokenKind::Eof);
        tokens.push(token);
        if is_eof {
            break;
        }
    }
    (tokens, errors.into_iter().map(|error| error.code).collect())
}

fn tokenize(input: &str) -> (Vec<Token>, Vec<ParseErrorCode>) {
    tokenize_with(input, TokenizerMode::Data, false)
}

fn start_tag(name: &str, attributes: Vec<Attribute>, self_closing: bool) -> TokenKind {
    TokenKind::StartTag(TagToken {
        name: name.to_string(),
        attributes,
        self_closing,
    })
}

fn end_tag(name: &str, attributes: Vec<Attribute>, self_closing: bool) -> TokenKind {
    TokenKind::EndTag(TagToken {
        name: name.to_string(),
        attributes,
        self_closing,
    })
}

#[test]
fn should_tokenize_start_tags_attributes_and_spans() {
    let input = "<div id=\"a\" CLASS=x disabled/>";
    let (tokens, errors) = tokenize(input);
    assert_eq!(errors, Vec::new());
    assert_eq!(tokens.len(), 2);
    assert_eq!(
        tokens[0].kind,
        start_tag(
            "div",
            vec![
                Attribute::new("id", "a"),
                Attribute::new("class", "x"),
                Attribute::new("disabled", ""),
            ],
            true,
        )
    );
    assert_eq!(tokens[0].span, ByteSpan::new(0, input.len()));
    assert_eq!(tokens[1].kind, TokenKind::Eof);
    assert_eq!(tokens[1].span, ByteSpan::empty(input.len()));
}

#[test]
fn should_tokenize_end_tags_doctypes_and_comments() {
    let input = "<!DOCTYPE html><!-- x --></p>";
    let (tokens, errors) = tokenize(input);
    assert_eq!(errors, Vec::new());
    assert_eq!(
        tokens[0].kind,
        TokenKind::Doctype(DoctypeToken {
            name: Some("html".to_string()),
            public_id: None,
            system_id: None,
            force_quirks: false,
        })
    );
    assert_eq!(tokens[0].span, ByteSpan::new(0, 15));
    assert_eq!(tokens[1].kind, TokenKind::Comment(" x ".to_string()));
    assert_eq!(tokens[1].span, ByteSpan::new(15, 25));
    assert_eq!(tokens[2].kind, end_tag("p", Vec::new(), false));
    assert_eq!(tokens[2].span, ByteSpan::new(25, 29));
}

#[test]
fn should_decode_named_and_numeric_character_references() {
    let (tokens, errors) = tokenize("a&amp;b&#x41;&#65;&notin;&copy");
    assert_eq!(
        tokens[0].kind,
        TokenKind::Character("a&bAA\u{2209}\u{00A9}".to_string())
    );
    assert!(errors.contains(&ParseErrorCode::MissingSemicolonAfterCharacterReference));
    assert_eq!(errors.len(), 1);

    let (tokens, errors) = tokenize("&unknown;");
    assert_eq!(
        tokens[0].kind,
        TokenKind::Character("&unknown;".to_string())
    );
    assert!(errors.contains(&ParseErrorCode::UnknownNamedCharacterReference));

    let (tokens, errors) = tokenize("&#0;");
    assert_eq!(tokens[0].kind, TokenKind::Character("\u{FFFD}".to_string()));
    assert!(errors.contains(&ParseErrorCode::NullCharacterReference));
}

#[test]
fn should_keep_character_references_literal_in_rawtext_and_decode_in_rcdata() {
    let (rcdata, errors) = tokenize_with("a&amp;b", TokenizerMode::Rcdata, false);
    assert_eq!(rcdata[0].kind, TokenKind::Character("a&b".to_string()));
    assert!(errors.is_empty());

    let (rawtext, errors) = tokenize_with("a&amp;b", TokenizerMode::Rawtext, false);
    assert_eq!(rawtext[0].kind, TokenKind::Character("a&amp;b".to_string()));
    assert!(errors.is_empty());
}

#[test]
fn should_report_duplicate_and_malformed_attributes_without_panicking() {
    let (tokens, errors) = tokenize("<p a=1 a=2 b=\"x\"c=d>");
    assert_eq!(
        tokens[0].kind,
        start_tag(
            "p",
            vec![
                Attribute::new("a", "1"),
                Attribute::new("b", "x"),
                Attribute::new("c", "d"),
            ],
            false,
        )
    );
    assert!(errors.contains(&ParseErrorCode::DuplicateAttribute));
    assert!(errors.contains(&ParseErrorCode::MissingWhitespaceBetweenAttributes));

    let (tokens, errors) = tokenize("</div a=\"1\"/>");
    assert_eq!(
        tokens[0].kind,
        end_tag("div", vec![Attribute::new("a", "1")], true)
    );
    assert!(errors.contains(&ParseErrorCode::EndTagWithAttributes));
    assert!(errors.contains(&ParseErrorCode::EndTagWithTrailingSolidus));
}

#[test]
fn should_handle_comment_edge_cases_and_stable_error_codes() {
    let (tokens, errors) = tokenize("<!-- a --!>");
    assert_eq!(tokens[0].kind, TokenKind::Comment(" a ".to_string()));
    assert!(errors.contains(&ParseErrorCode::IncorrectlyClosedComment));
    assert!(!errors.contains(&ParseErrorCode::AbruptClosingOfEmptyComment));

    let (tokens, errors) = tokenize("<!--x");
    assert_eq!(tokens[0].kind, TokenKind::Comment("x".to_string()));
    assert!(errors.contains(&ParseErrorCode::EofInComment));

    let (_, errors) = tokenize("<!--<!--x-->");
    assert!(errors.contains(&ParseErrorCode::NestedComment));

    // A nested opener that is immediately followed by `>` is not an error.
    let (_, errors) = tokenize("<!--a<!-->");
    assert!(!errors.contains(&ParseErrorCode::NestedComment));

    assert_eq!(ParseErrorCode::NestedComment.as_str(), "nested-comment");
    assert_eq!(
        ParseErrorCode::UnexpectedNullCharacter.as_str(),
        "unexpected-null-character"
    );
}

#[test]
fn should_parse_processing_instructions_and_fall_back_to_comments() {
    let (tokens, errors) = tokenize("<body><?pi data?><span>");
    assert!(errors.is_empty());
    assert_eq!(tokens[0].kind, start_tag("body", Vec::new(), false));
    assert_eq!(
        tokens[1].kind,
        TokenKind::ProcessingInstruction(ProcessingInstructionToken {
            target: "pi".to_string(),
            data: "data".to_string(),
        })
    );
    assert_eq!(tokens[1].span, ByteSpan::new(6, 17));
    assert_eq!(tokens[2].kind, start_tag("span", Vec::new(), false));

    let (tokens, errors) = tokenize("<?pi ?>");
    assert!(errors.is_empty());
    assert_eq!(
        tokens[0].kind,
        TokenKind::ProcessingInstruction(ProcessingInstructionToken {
            target: "pi".to_string(),
            data: String::new(),
        })
    );

    let (tokens, errors) = tokenize("<?xml?>");
    assert_eq!(tokens[0].kind, TokenKind::Comment("?xml?".to_string()));
    assert_eq!(
        errors,
        vec![ParseErrorCode::DisallowedProcessingInstructionTarget]
    );

    let (tokens, errors) = tokenize("<?1x>");
    assert_eq!(tokens[0].kind, TokenKind::Comment("?1x".to_string()));
    assert_eq!(
        errors,
        vec![ParseErrorCode::InvalidFirstCharacterOfProcessingInstructionTarget]
    );

    let (tokens, errors) = tokenize("<?a$>");
    assert_eq!(tokens[0].kind, TokenKind::Comment("?a$".to_string()));
    assert_eq!(
        errors,
        vec![ParseErrorCode::InvalidProcessingInstructionTarget]
    );
}

#[test]
fn should_toggle_cdata_sections_with_allow_cdata() {
    let (tokens, errors) = tokenize("<![CDATA[x]]>");
    assert_eq!(tokens[0].kind, TokenKind::Comment("[CDATA[x]]".to_string()));
    assert_eq!(errors, vec![ParseErrorCode::CdataInHtmlContent]);

    let (tokens, errors) = tokenize_with("<![CDATA[x]]>", TokenizerMode::Data, true);
    assert_eq!(tokens[0].kind, TokenKind::Character("x".to_string()));
    assert!(errors.is_empty());
}

#[test]
fn should_report_eof_errors_for_incomplete_constructs() {
    let (tokens, errors) = tokenize("<div");
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].kind, TokenKind::Eof);
    assert!(errors.contains(&ParseErrorCode::EofInTag));

    let (tokens, errors) = tokenize("<!--");
    assert_eq!(tokens[0].kind, TokenKind::Comment(String::new()));
    assert!(errors.contains(&ParseErrorCode::EofInComment));

    let (tokens, errors) = tokenize("<!doctype html");
    assert!(matches!(
        tokens[0].kind,
        TokenKind::Doctype(DoctypeToken {
            force_quirks: true,
            ..
        })
    ));
    assert!(errors.contains(&ParseErrorCode::EofInDoctype));

    let (tokens, errors) = tokenize("<");
    assert_eq!(tokens[0].kind, TokenKind::Character("<".to_string()));
    assert!(errors.contains(&ParseErrorCode::EofBeforeTagName));
}
