use vanta::css::{CssErrorKind, TokenError, TokenKind, Tokenizer, preprocess, tokenize};

fn kinds(input: &str) -> Vec<TokenKind> {
    tokenize(input)
        .tokens
        .into_iter()
        .filter(|token| !matches!(token.kind, TokenKind::Eof))
        .map(|token| token.kind)
        .collect()
}

fn error_kinds(input: &str) -> Vec<CssErrorKind> {
    tokenize(input)
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.kind)
        .collect()
}

fn number(value: f64, repr: &str, integer: bool) -> TokenKind {
    TokenKind::Number {
        repr: repr.to_string(),
        value,
        integer,
    }
}

fn dimension(value: f64, repr: &str, integer: bool, unit: &str) -> TokenKind {
    TokenKind::Dimension {
        repr: repr.to_string(),
        value,
        integer,
        unit: unit.to_string(),
    }
}

#[test]
fn should_preprocess_newlines_and_nul() {
    assert_eq!(preprocess("a\r\nb\rc\u{000C}d"), "a\nb\nc\nd");
    assert_eq!(preprocess("a\0b"), "a\u{FFFD}b");
    assert_eq!(preprocess("plain"), "plain");
}

#[test]
fn should_tokenize_numbers_percentages_and_dimensions() {
    assert_eq!(
        kinds("0 12 -3 +4.5 .5 1e2 1e-2 10px 2.5em 50%"),
        vec![
            number(0.0, "0", true),
            TokenKind::Whitespace,
            number(12.0, "12", true),
            TokenKind::Whitespace,
            number(-3.0, "-3", true),
            TokenKind::Whitespace,
            number(4.5, "+4.5", false),
            TokenKind::Whitespace,
            number(0.5, ".5", false),
            TokenKind::Whitespace,
            number(100.0, "1e2", false),
            TokenKind::Whitespace,
            number(0.01, "1e-2", false),
            TokenKind::Whitespace,
            dimension(10.0, "10", true, "px"),
            TokenKind::Whitespace,
            dimension(2.5, "2.5", false, "em"),
            TokenKind::Whitespace,
            TokenKind::Percentage {
                repr: "50".to_string(),
                value: 50.0,
                integer: true,
            },
        ]
    );
}

#[test]
fn should_tokenize_identifiers_hashes_at_keywords_and_match_operators() {
    assert_eq!(
        kinds("#abc #123 #--x @media a~=b c|=d e^=f g$=h i*=j k||l"),
        vec![
            TokenKind::Hash {
                value: "abc".to_string(),
                id: true,
            },
            TokenKind::Whitespace,
            TokenKind::Hash {
                value: "123".to_string(),
                id: false,
            },
            TokenKind::Whitespace,
            TokenKind::Hash {
                value: "--x".to_string(),
                id: true,
            },
            TokenKind::Whitespace,
            TokenKind::AtKeyword("media".to_string()),
            TokenKind::Whitespace,
            TokenKind::Ident("a".to_string()),
            TokenKind::IncludeMatch,
            TokenKind::Ident("b".to_string()),
            TokenKind::Whitespace,
            TokenKind::Ident("c".to_string()),
            TokenKind::DashMatch,
            TokenKind::Ident("d".to_string()),
            TokenKind::Whitespace,
            TokenKind::Ident("e".to_string()),
            TokenKind::PrefixMatch,
            TokenKind::Ident("f".to_string()),
            TokenKind::Whitespace,
            TokenKind::Ident("g".to_string()),
            TokenKind::SuffixMatch,
            TokenKind::Ident("h".to_string()),
            TokenKind::Whitespace,
            TokenKind::Ident("i".to_string()),
            TokenKind::SubstringMatch,
            TokenKind::Ident("j".to_string()),
            TokenKind::Whitespace,
            TokenKind::Ident("k".to_string()),
            TokenKind::Column,
            TokenKind::Ident("l".to_string()),
        ]
    );
}

#[test]
fn should_handle_escapes_and_invalid_escapes() {
    assert_eq!(kinds(r"\31 23"), vec![TokenKind::Ident("123".to_string())]);
    assert_eq!(
        kinds(r"\61 \62 c"),
        vec![TokenKind::Ident("abc".to_string())]
    );
    assert_eq!(kinds(r"a\ b"), vec![TokenKind::Ident("a b".to_string())]);
    assert_eq!(
        kinds("\"a\\\nb\""),
        vec![TokenKind::String("ab".to_string())]
    );
    assert_eq!(
        kinds("\\110000"),
        vec![TokenKind::Ident("\u{FFFD}".to_string())]
    );
    assert_eq!(error_kinds("\\110000"), vec![CssErrorKind::InvalidEscape]);
    assert_eq!(
        kinds("foo\\\nbar"),
        vec![
            TokenKind::Ident("foo".to_string()),
            TokenKind::Delim('\\'),
            TokenKind::Whitespace,
            TokenKind::Ident("bar".to_string()),
        ]
    );
    assert_eq!(kinds("\\"), vec![TokenKind::Ident("\u{FFFD}".to_string())]);
    assert_eq!(error_kinds("\\"), vec![CssErrorKind::InvalidEscape]);
}

#[test]
fn should_skip_comments_and_handle_unclosed_comments() {
    assert_eq!(
        kinds("a/*x*/b"),
        vec![
            TokenKind::Ident("a".to_string()),
            TokenKind::Ident("b".to_string()),
        ]
    );
    assert_eq!(
        kinds("a/*x*/ b"),
        vec![
            TokenKind::Ident("a".to_string()),
            TokenKind::Whitespace,
            TokenKind::Ident("b".to_string()),
        ]
    );
    assert_eq!(kinds("/**/"), Vec::<TokenKind>::new());
    assert_eq!(kinds("/* never closed"), Vec::<TokenKind>::new());
    assert_eq!(
        kinds("red-->"),
        vec![TokenKind::Ident("red--".to_string()), TokenKind::Delim('>'),]
    );
    assert_eq!(kinds("-->"), vec![TokenKind::Cdc]);
    assert_eq!(kinds("<!--"), vec![TokenKind::Cdo]);
}

#[test]
fn should_report_bad_strings_and_eof_in_string() {
    let tokenized = tokenize("\"ok\"");
    assert_eq!(kinds("\"ok\""), vec![TokenKind::String("ok".to_string())]);
    assert!(tokenized.diagnostics.is_empty());

    assert_eq!(kinds("\"eof"), vec![TokenKind::String("eof".to_string())]);
    assert_eq!(error_kinds("\"eof"), vec![CssErrorKind::EofInString]);

    assert_eq!(
        kinds("\"bad\nnext"),
        vec![
            TokenKind::BadString,
            TokenKind::Whitespace,
            TokenKind::Ident("next".to_string()),
        ]
    );
    assert_eq!(error_kinds("\"bad\nnext"), vec![CssErrorKind::BadString]);

    assert_eq!(kinds("'a\\'b'"), vec![TokenKind::String("a'b".to_string())]);
    assert_eq!(
        kinds("\"unterminated\\"),
        vec![TokenKind::String("unterminated".to_string())]
    );
    assert_eq!(
        error_kinds("\"unterminated\\"),
        vec![CssErrorKind::EofInString]
    );
}

#[test]
fn should_tokenize_urls_and_report_bad_url_and_eof_in_url() {
    assert_eq!(kinds("url(foo)"), vec![TokenKind::Url("foo".to_string())]);
    assert_eq!(kinds("url( foo )"), vec![TokenKind::Url("foo".to_string())]);
    assert_eq!(kinds("url("), vec![TokenKind::Url(String::new())]);
    assert_eq!(error_kinds("url("), vec![CssErrorKind::EofInUrl]);
    assert_eq!(kinds("url(a b)"), vec![TokenKind::BadUrl]);
    assert_eq!(error_kinds("url(a b)"), vec![CssErrorKind::BadUrl]);
    assert_eq!(
        kinds("url(\"foo\")"),
        vec![
            TokenKind::Function("url".to_string()),
            TokenKind::String("foo".to_string()),
            TokenKind::RightParenthesis,
        ]
    );
    assert_eq!(
        kinds("url( \t'foo')"),
        vec![
            TokenKind::Function("url".to_string()),
            TokenKind::Whitespace,
            TokenKind::String("foo".to_string()),
            TokenKind::RightParenthesis,
        ]
    );
    assert_eq!(kinds("url(a\\)"), vec![TokenKind::Url("a)".to_string())]);
}

#[test]
fn should_reach_eof_cleanly_in_every_construct_state() {
    assert_eq!(kinds(""), Vec::<TokenKind>::new());
    assert_eq!(kinds("foo"), vec![TokenKind::Ident("foo".to_string())]);
    assert_eq!(
        kinds("@media"),
        vec![TokenKind::AtKeyword("media".to_string())]
    );
    assert_eq!(
        kinds("#id"),
        vec![TokenKind::Hash {
            value: "id".to_string(),
            id: true
        }]
    );
    assert_eq!(kinds("fn("), vec![TokenKind::Function("fn".to_string())]);
    assert_eq!(
        kinds("(a"),
        vec![
            TokenKind::LeftParenthesis,
            TokenKind::Ident("a".to_string())
        ]
    );
    assert_eq!(
        kinds("[a"),
        vec![
            TokenKind::LeftSquareBracket,
            TokenKind::Ident("a".to_string())
        ]
    );
    assert_eq!(
        kinds("{a"),
        vec![
            TokenKind::LeftCurlyBracket,
            TokenKind::Ident("a".to_string())
        ]
    );
    assert_eq!(
        kinds("u+1?"),
        vec![TokenKind::UnicodeRange { start: 16, end: 31 }]
    );
    assert_eq!(
        kinds("u+??????"),
        vec![TokenKind::UnicodeRange {
            start: 0,
            end: 16_777_215
        }]
    );
    assert_eq!(kinds("."), vec![TokenKind::Delim('.')]);
    assert_eq!(kinds("+"), vec![TokenKind::Delim('+')]);
    assert_eq!(kinds("-"), vec![TokenKind::Delim('-')]);
    assert_eq!(kinds("~"), vec![TokenKind::Delim('~')]);

    let mut tokenizer = Tokenizer::new("x");
    let first = tokenizer.next_token();
    assert_eq!(first.kind, TokenKind::Ident("x".to_string()));
    let eof = tokenizer.next_token();
    assert_eq!(eof.kind, TokenKind::Eof);
    let again = tokenizer.next_token();
    assert_eq!(again.kind, TokenKind::Eof);

    // Structurally ensure TokenError remains constructible for callers.
    let error = TokenError {
        kind: CssErrorKind::InvalidEscape,
        span: first.span,
    };
    assert_eq!(error.kind, CssErrorKind::InvalidEscape);
}
