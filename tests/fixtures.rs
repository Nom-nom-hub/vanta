use vanta::html::{parse_document, serialize_document};

#[test]
fn should_parse_and_serialize_the_simple_fixture() {
    let input = include_str!("fixtures/simple.html");
    let expected = include_str!("fixtures/simple.expected.html");
    let result = parse_document(input);
    assert!(result.document.check_invariants().is_ok());
    assert!(
        result.errors.is_empty(),
        "unexpected diagnostics: {:?}",
        result.errors
    );
    assert_eq!(serialize_document(&result.document), expected);
}

#[test]
fn should_recover_the_malformed_fixture() {
    let input = include_str!("fixtures/malformed.html");
    let expected = include_str!("fixtures/malformed.expected.html");
    let result = parse_document(input);
    assert!(result.document.check_invariants().is_ok());
    assert!(result.is_complete());
    assert!(!result.errors.is_empty());
    assert_eq!(serialize_document(&result.document), expected);
}
