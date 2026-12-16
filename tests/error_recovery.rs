use vanta::html::{
    ParseErrorCode, ParseOptions, parse_document, parse_document_with_options, serialize_document,
};

fn codes(result: &vanta::html::ParseResult) -> Vec<ParseErrorCode> {
    result.errors.iter().map(|error| error.code).collect()
}

#[test]
fn should_report_duplicate_attributes_and_keep_the_first_value() {
    let result = parse_document("<!doctype html><p id=a ID=b>x");
    assert_eq!(codes(&result), vec![ParseErrorCode::DuplicateAttribute]);
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head></head><body><p id=\"a\">x</p></body></html>"
    );
    assert_eq!(result.dropped_errors, 0);
    assert!(result.is_complete());
}

#[test]
fn should_report_non_void_self_closing_tags_but_recover() {
    let result = parse_document("<div/><span/>x");
    let errors = codes(&result);
    assert!(errors.contains(&ParseErrorCode::MissingDoctype));
    assert_eq!(
        errors
            .iter()
            .filter(|code| **code == ParseErrorCode::NonVoidHtmlElementStartTagWithTrailingSolidus)
            .count(),
        2
    );
    assert!(errors.contains(&ParseErrorCode::ExpectedClosingTagButGotEof));
    assert_eq!(
        serialize_document(&result.document),
        "<html><head></head><body><div><span>x</span></div></body></html>"
    );
}

#[test]
fn should_report_unexpected_tokens_and_still_finish_the_tree() {
    let result = parse_document("<!doctype html><head></head><body></div><p>x");
    assert!(
        result
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::UnexpectedEndTagInBody)
    );
    assert!(result.is_complete());
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head></head><body><p>x</p></body></html>"
    );

    let result = parse_document("<!doctype html><body><frameset><frame>");
    assert!(
        result
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::UnexpectedStartTagInBody)
    );
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head></head><body></body></html>"
    );
}

#[test]
fn should_bound_diagnostics_and_count_dropped_errors() {
    let options = ParseOptions {
        max_errors: 2,
        ..ParseOptions::default()
    };
    let result = parse_document_with_options("<p a=1 a=2 a=3 a=4 a=5>", options);
    assert_eq!(result.errors.len(), 2);
    assert_eq!(result.dropped_errors, 3);
    assert!(result.is_complete());

    let options = ParseOptions {
        max_errors: 0,
        ..ParseOptions::default()
    };
    let result = parse_document_with_options("hello", options);
    assert!(result.errors.is_empty());
    assert!(result.dropped_errors > 0);
    assert!(result.is_complete());

    // The default cap is large enough for normal malformed documents.
    let result = parse_document("hello");
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.dropped_errors, 0);
}

#[test]
fn should_stop_with_a_fatal_diagnostic_when_the_node_limit_is_reached() {
    let input = "<!doctype html><div><p><span><b>x</b></span></p></div>";
    let options = ParseOptions {
        max_nodes: 3,
        ..ParseOptions::default()
    };
    let result = parse_document_with_options(input, options);
    assert!(result.has_fatal_error());
    assert!(!result.is_complete());
    assert!(
        result
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::NodeLimitExceeded)
    );
    assert!(result.document.len() <= 4);
    assert!(result.document.check_invariants().is_ok());

    let options = ParseOptions {
        max_nodes: 0,
        ..ParseOptions::default()
    };
    let result = parse_document_with_options("", options);
    assert!(result.has_fatal_error());
    assert!(
        result
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::NodeLimitExceeded)
    );
}

#[test]
fn should_report_unclosed_documents_and_script_comment_eof_errors() {
    let result = parse_document("<!doctype html><div><p>x");
    assert!(
        result
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::ExpectedClosingTagButGotEof)
    );
    assert!(result.is_complete());
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head></head><body><div><p>x</p></div></body></html>"
    );

    let result = parse_document("<script><!--");
    let errors = codes(&result);
    assert!(errors.contains(&ParseErrorCode::MissingDoctype));
    assert!(errors.contains(&ParseErrorCode::EofInScriptHtmlCommentLikeText));
    assert!(result.is_complete());
    assert_eq!(
        serialize_document(&result.document),
        "<html><head><script><!--</script></head><body></body></html>"
    );
}

#[test]
fn should_preprocess_bom_and_line_endings_before_tokenizing() {
    let result = parse_document("\u{FEFF}<!DOCTYPE html><p>a\r\nb\rc");
    assert!(result.errors.is_empty());
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head></head><body><p>a\nb\nc</p></body></html>"
    );

    let result = parse_document("\u{FEFF}<p>caf\u{00E9}");
    assert_eq!(codes(&result), vec![ParseErrorCode::MissingDoctype]);
    assert_eq!(
        serialize_document(&result.document),
        "<html><head></head><body><p>caf\u{00E9}</p></body></html>"
    );
}

#[test]
fn should_keep_diagnostic_spans_inside_the_normalized_input() {
    let input = "<p a=1 a=2>text";
    let result = parse_document(input);
    assert!(!result.errors.is_empty());
    for error in &result.errors {
        assert!(
            error.span.start() <= error.span.end(),
            "reversed span for {error:?}"
        );
        assert!(
            error.span.end() <= input.len(),
            "out-of-bounds span for {error:?}"
        );
    }
    let missing = result
        .errors
        .iter()
        .find(|error| error.code == ParseErrorCode::MissingDoctype)
        .unwrap();
    assert_eq!(
        (missing.span.start(), missing.span.end()),
        (0, input.find('>').unwrap() + 1)
    );

    let result = parse_document("<!doctype html><p a=1 a=2>");
    let duplicate = result
        .errors
        .iter()
        .find(|error| error.code == ParseErrorCode::DuplicateAttribute)
        .unwrap();
    assert!(duplicate.span.start() >= "<!doctype html><p a=1 ".len());
    assert!(duplicate.span.end() <= "<!doctype html><p a=1 a=2>".len());
}
