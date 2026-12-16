use std::env;
use std::io::{self, Read};

use vanta::css::{
    AtRule, BlockEntry, ComponentValue, Declaration, DeclarationEntry, OneComponentValue,
    OneDeclaration, OneRule, QualifiedRule, Rule, RuleListEntry, TokenKind, parse_an_plus_b_str,
    parse_block_contents, parse_component_value_list, parse_declaration_list,
    parse_one_component_value, parse_one_declaration, parse_one_rule, parse_rule_list,
    parse_stylesheet,
};

fn main() {
    let mode = env::args().nth(1).unwrap_or_default();
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).expect("read stdin");
    let output = match mode.as_str() {
        "component-value-list" => {
            let result = parse_component_value_list(&input);
            components_json(&result.values)
        }
        "one-component-value" => match parse_one_component_value(&input) {
            OneComponentValue::Value(value) => component_json(&value),
            OneComponentValue::Error(error) => error_json(error.kind.code()),
        },
        "declaration-list" => {
            let result = parse_declaration_list(&input);
            let items: Vec<String> = result
                .entries
                .iter()
                .map(|entry| match entry {
                    DeclarationEntry::Declaration(declaration) => declaration_json(declaration),
                    DeclarationEntry::AtRule(at_rule) => at_rule_json(at_rule),
                    DeclarationEntry::Invalid(error) => error_json(error.kind.code()),
                })
                .collect();
            format!("[{}]", items.join(", "))
        }
        "blocks-contents" => {
            let result = parse_block_contents(&input);
            let items: Vec<String> = result
                .entries
                .iter()
                .map(|entry| match entry {
                    BlockEntry::Declaration(declaration) => declaration_json(declaration),
                    BlockEntry::AtRule(at_rule) => at_rule_json(at_rule),
                    BlockEntry::QualifiedRule(rule) => qualified_rule_json(rule),
                    BlockEntry::Invalid(error) => error_json(error.kind.code()),
                })
                .collect();
            format!("[{}]", items.join(", "))
        }
        "one-declaration" => match parse_one_declaration(&input) {
            OneDeclaration::Declaration(declaration) => declaration_json(&declaration),
            OneDeclaration::Error(error) => error_json(error.kind.code()),
        },
        "one-rule" => match parse_one_rule(&input) {
            OneRule::Rule(rule) => rule_json(&rule),
            OneRule::Error(error) => error_json(error.kind.code()),
        },
        "rule-list" => rule_list_json(parse_rule_list(&input)),
        "stylesheet" => rule_list_json(parse_stylesheet(&input)),
        "an-plus-b" => match parse_an_plus_b_str(&input) {
            Some(value) => format!("[{}, {}]", value.a, value.b),
            None => "null".to_string(),
        },
        _ => {
            eprintln!(
                "usage: dump_css <component-value-list|one-component-value|declaration-list|blocks-contents|one-declaration|one-rule|rule-list|stylesheet|an-plus-b>"
            );
            std::process::exit(2);
        }
    };
    println!("{output}");
}

fn rule_list_json(result: vanta::css::RuleListResult) -> String {
    let items: Vec<String> = result
        .entries
        .iter()
        .map(|entry| match entry {
            RuleListEntry::Rule(rule) => rule_json(rule),
            RuleListEntry::Invalid(error) => error_json(error.kind.code()),
        })
        .collect();
    format!("[{}]", items.join(", "))
}

fn rule_json(rule: &Rule) -> String {
    match rule {
        Rule::Qualified(rule) => qualified_rule_json(rule),
        Rule::At(at_rule) => at_rule_json(at_rule),
    }
}

fn qualified_rule_json(rule: &QualifiedRule) -> String {
    format!(
        "[\"qualified rule\", {}, {}]",
        components_json(&rule.prelude),
        components_json(&rule.block)
    )
}

fn at_rule_json(at_rule: &AtRule) -> String {
    let block = match &at_rule.block {
        Some(values) => components_json(values),
        None => "null".to_string(),
    };
    format!(
        "[\"at-rule\", {}, {}, {}]",
        json_string(&at_rule.name),
        components_json(&at_rule.prelude),
        block
    )
}

fn declaration_json(declaration: &Declaration) -> String {
    format!(
        "[\"declaration\", {}, {}, {}]",
        json_string(&declaration.name),
        components_json(&declaration.value),
        declaration.important
    )
}

fn error_json(code: &str) -> String {
    format!("[\"error\", {}]", json_string(code))
}

fn components_json(values: &[ComponentValue]) -> String {
    let items: Vec<String> = values.iter().map(component_json).collect();
    format!("[{}]", items.join(", "))
}

fn component_json(component: &ComponentValue) -> String {
    match component {
        ComponentValue::Token(token) => token_json(token),
        ComponentValue::Block { kind, values } => {
            let label = match kind {
                vanta::css::BlockKind::Curly => "{}",
                vanta::css::BlockKind::Square => "[]",
                vanta::css::BlockKind::Paren => "()",
            };
            let mut items = vec![json_string(label)];
            items.extend(values.iter().map(component_json));
            format!("[{}]", items.join(", "))
        }
        ComponentValue::Function { name, values } => {
            let mut items = vec![json_string("function"), json_string(name)];
            items.extend(values.iter().map(component_json));
            format!("[{}]", items.join(", "))
        }
        ComponentValue::Error(error) => error_json(error.code()),
    }
}

fn number_json(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

fn token_json(token: &TokenKind) -> String {
    match token {
        TokenKind::Ident(value) => format!("[\"ident\", {}]", json_string(value)),
        TokenKind::Function(name) => format!("[\"function\", {}]", json_string(name)),
        TokenKind::AtKeyword(name) => format!("[\"at-keyword\", {}]", json_string(name)),
        TokenKind::Hash { value, id } => format!(
            "[\"hash\", {}, {}]",
            json_string(value),
            json_string(if *id { "id" } else { "unrestricted" })
        ),
        TokenKind::String(value) => format!("[\"string\", {}]", json_string(value)),
        TokenKind::BadString => error_json("bad-string"),
        TokenKind::Url(value) => format!("[\"url\", {}]", json_string(value)),
        TokenKind::BadUrl => error_json("bad-url"),
        TokenKind::Delim(ch) => json_string(&ch.to_string()),
        TokenKind::Number {
            repr,
            value,
            integer,
        } => format!(
            "[\"number\", {}, {}, {}]",
            json_string(repr),
            number_json(*value),
            json_string(if *integer { "integer" } else { "number" })
        ),
        TokenKind::Percentage {
            repr,
            value,
            integer,
        } => format!(
            "[\"percentage\", {}, {}, {}]",
            json_string(repr),
            number_json(*value),
            json_string(if *integer { "integer" } else { "number" })
        ),
        TokenKind::Dimension {
            repr,
            value,
            integer,
            unit,
        } => format!(
            "[\"dimension\", {}, {}, {}, {}]",
            json_string(repr),
            number_json(*value),
            json_string(if *integer { "integer" } else { "number" }),
            json_string(unit)
        ),
        TokenKind::Whitespace => "\" \"".to_string(),
        TokenKind::Cdo => "\"<!--\"".to_string(),
        TokenKind::Cdc => "\"-->\"".to_string(),
        TokenKind::Colon => "\":\"".to_string(),
        TokenKind::Semicolon => "\";\"".to_string(),
        TokenKind::Comma => "\",\"".to_string(),
        TokenKind::LeftSquareBracket => "\"[\"".to_string(),
        TokenKind::RightSquareBracket => "\"]\"".to_string(),
        TokenKind::LeftParenthesis => "\"(\"".to_string(),
        TokenKind::RightParenthesis => "\")\"".to_string(),
        TokenKind::LeftCurlyBracket => "\"{\"".to_string(),
        TokenKind::RightCurlyBracket => "\"}\"".to_string(),
        TokenKind::IncludeMatch => "\"~=\"".to_string(),
        TokenKind::DashMatch => "\"|=\"".to_string(),
        TokenKind::PrefixMatch => "\"^=\"".to_string(),
        TokenKind::SuffixMatch => "\"$=\"".to_string(),
        TokenKind::SubstringMatch => "\"*=\"".to_string(),
        TokenKind::Column => "\"||\"".to_string(),
        TokenKind::UnicodeRange { start, end } => {
            format!("[\"unicode-range\", {start}, {end}]")
        }
        TokenKind::Eof => "\"EOF\"".to_string(),
    }
}

fn json_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for ch in value.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{0008}' => output.push_str("\\b"),
            '\u{000C}' => output.push_str("\\f"),
            ch if (ch as u32) < 0x20 => {
                output.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => output.push(ch),
        }
    }
    output.push('"');
    output
}
