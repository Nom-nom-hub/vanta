use vanta::css::{
    BlockEntry, CssErrorKind, DeclarationEntry, OneComponentValue, OneDeclaration, OneRule,
    ParseOptions, Rule, RuleListEntry, TokenKind, parse_block_contents,
    parse_component_value_list_with, parse_declaration_list, parse_one_component_value,
    parse_one_declaration, parse_one_rule, parse_rule_list, parse_stylesheet,
    parse_stylesheet_with,
};

#[test]
fn should_parse_component_values_with_error_markers() {
    let parsed = vanta::css::parse_component_value_list("url(");
    assert_eq!(parsed.values.len(), 2);
    assert_eq!(
        parsed.values[0],
        vanta::css::ComponentValue::Token(TokenKind::Url(String::new()))
    );
    assert_eq!(
        parsed.values[1],
        vanta::css::ComponentValue::Error(CssErrorKind::EofInUrl)
    );
    assert_eq!(parsed.diagnostics.len(), 1);
    assert_eq!(parsed.diagnostics[0].kind, CssErrorKind::EofInUrl);

    let parsed = vanta::css::parse_component_value_list("\"bad\nnext");
    assert_eq!(
        parsed.values[0],
        vanta::css::ComponentValue::Error(CssErrorKind::BadString)
    );
    assert!(parsed.values.iter().any(|value| matches!(
        value,
        vanta::css::ComponentValue::Token(TokenKind::Whitespace)
    )));
}

#[test]
fn should_parse_one_component_value_errors() {
    assert!(matches!(
        parse_one_component_value("  "),
        OneComponentValue::Error(error) if error.kind == CssErrorKind::Empty
    ));
    assert!(matches!(
        parse_one_component_value(".foo"),
        OneComponentValue::Error(error) if error.kind == CssErrorKind::ExtraInput
    ));
    assert!(matches!(
        parse_one_component_value("4px"),
        OneComponentValue::Value(vanta::css::ComponentValue::Token(
            TokenKind::Dimension { .. }
        ))
    ));
}

#[test]
fn should_parse_one_declaration_with_important_and_semicolons() {
    match parse_one_declaration("foo:;bar:;") {
        OneDeclaration::Declaration(declaration) => {
            assert_eq!(declaration.name, "foo");
            assert_eq!(declaration.value.len(), 4);
            assert!(!declaration.important);
        }
        other => panic!("unexpected {other:?}"),
    }
    match parse_one_declaration("foo: 9000  ! /**/\t IMPORTant /**/\u{000C}") {
        OneDeclaration::Declaration(declaration) => {
            assert_eq!(declaration.name, "foo");
            assert!(declaration.important);
            assert_eq!(declaration.value.len(), 3);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(matches!(
        parse_one_declaration("foo*:"),
        OneDeclaration::Error(error) if error.kind == CssErrorKind::Invalid
    ));
    assert!(matches!(
        parse_one_declaration(" ;"),
        OneDeclaration::Error(error) if error.kind == CssErrorKind::Invalid
    ));
    assert!(matches!(
        parse_one_declaration(""),
        OneDeclaration::Error(error) if error.kind == CssErrorKind::Empty
    ));
}

#[test]
fn should_recover_in_declaration_list_and_block_contents() {
    let list = parse_declaration_list("z;a:b");
    assert_eq!(list.entries.len(), 2);
    assert!(matches!(list.entries[0], DeclarationEntry::Invalid(_)));
    assert!(matches!(list.entries[1], DeclarationEntry::Declaration(_)));

    let list = parse_declaration_list("@ media screen { div{;}} a:b;; @media print{div{");
    assert_eq!(list.entries.len(), 2);
    assert!(matches!(list.entries[0], DeclarationEntry::Invalid(_)));
    assert!(matches!(list.entries[1], DeclarationEntry::AtRule(_)));

    let block = parse_block_contents("z:x;a b{c:d}e:f");
    assert_eq!(block.entries.len(), 3);
    assert!(matches!(block.entries[0], BlockEntry::Declaration(_)));
    assert!(matches!(block.entries[1], BlockEntry::QualifiedRule(_)));
    assert!(matches!(block.entries[2], BlockEntry::Declaration(_)));
}

#[test]
fn should_parse_rules_at_rules_and_stylesheet_cdo_cdc_rules() {
    let list = parse_rule_list("/* CDO/CDC are not special */ <!-- --> {");
    match &list.entries[0] {
        RuleListEntry::Rule(Rule::Qualified(rule)) => {
            assert_eq!(rule.prelude.len(), 4);
            assert!(rule.block.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }
    let sheet = parse_stylesheet("<!-- --> a{color:red} -->");
    assert_eq!(sheet.entries.len(), 1);
    assert!(matches!(
        sheet.entries[0],
        RuleListEntry::Rule(Rule::Qualified(_))
    ));

    let list = parse_rule_list("@foo bar{[(4");
    match &list.entries[0] {
        RuleListEntry::Rule(Rule::At(at_rule)) => {
            assert_eq!(at_rule.name, "foo");
            assert_eq!(at_rule.prelude.len(), 2);
            assert!(at_rule.block.is_some());
        }
        other => panic!("unexpected {other:?}"),
    }
    match parse_one_rule("div { color: #aaa; } p{}") {
        OneRule::Error(error) => assert_eq!(error.kind, CssErrorKind::ExtraInput),
        other => panic!("unexpected {other:?}"),
    }
    assert!(matches!(
        parse_one_rule("foo"),
        OneRule::Error(error) if error.kind == CssErrorKind::Invalid
    ));
    assert!(matches!(
        parse_one_rule(""),
        OneRule::Error(error) if error.kind == CssErrorKind::Empty
    ));
    assert!(matches!(parse_one_rule("@foo"), OneRule::Rule(Rule::At(_))));
}

#[test]
fn should_enforce_nesting_depth_and_diagnostic_caps() {
    let options = ParseOptions {
        max_diagnostics: 2,
        max_depth: 3,
    };
    let deep = "((((1))))";
    let parsed = parse_component_value_list_with(deep, options);
    assert_eq!(parsed.diagnostics.len(), 1);
    assert_eq!(parsed.dropped_diagnostics, 0);
    fn contains_nesting_error(values: &[vanta::css::ComponentValue]) -> bool {
        values.iter().any(|value| match value {
            vanta::css::ComponentValue::Error(CssErrorKind::NestingTooDeep) => true,
            vanta::css::ComponentValue::Block { values, .. }
            | vanta::css::ComponentValue::Function { values, .. } => contains_nesting_error(values),
            _ => false,
        })
    }
    assert!(contains_nesting_error(&parsed.values));

    let caps = parse_stylesheet_with("}}}}", options);
    assert_eq!(caps.diagnostics.len(), 2);
    assert!(caps.dropped_diagnostics >= 2);

    // A limit large enough for the official fixtures still parses normally.
    let normal = parse_stylesheet_with("a { color: red }", ParseOptions::default());
    assert!(normal.diagnostics.is_empty());
    assert_eq!(normal.entries.len(), 1);
}
