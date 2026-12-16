#![forbid(unsafe_code)]
//! VANTA CSS Syntax Level 3 tokenizer, parser, selectors, and matching.

pub mod an_plus_b;
pub mod ast;
pub mod errors;
pub mod parser;
pub mod selectors;
pub mod tokenizer;

pub use an_plus_b::{AnPlusB, parse_an_plus_b, parse_an_plus_b_str};
pub use ast::{
    AtRule, BlockContentsResult, BlockEntry, BlockKind, ComponentListResult, ComponentValue,
    Declaration, DeclarationEntry, DeclarationListResult, OneComponentValue, OneDeclaration,
    OneRule, QualifiedRule, Rule, RuleListEntry, RuleListResult,
};
pub use errors::{CssDiagnostic, CssErrorKind};
pub use parser::{
    DEFAULT_MAX_DEPTH, DEFAULT_MAX_DIAGNOSTICS, ParseOptions, parse_block_contents,
    parse_block_contents_with, parse_component_value_list, parse_component_value_list_with,
    parse_declaration_list, parse_declaration_list_with, parse_one_component_value,
    parse_one_component_value_with, parse_one_declaration, parse_one_declaration_with,
    parse_one_rule, parse_one_rule_with, parse_rule_list, parse_rule_list_with, parse_stylesheet,
    parse_stylesheet_with,
};
pub use selectors::{
    AttributeCase, AttributeOperator, AttributeSelector, Combinator, ComplexSelector,
    CompoundSelector, DEFAULT_MAX_MATCH_VISITS, DEFAULT_MAX_SELECTOR_DEPTH, MatchContext,
    MatchError, MatchOptions, PseudoClass, SelectorList, SelectorParseError, SimpleSelector,
    Specificity, matches_selector, matches_selector_list, matches_selector_list_with_options,
    matches_selector_with_options, parse_selector, parse_selector_list,
    parse_selector_list_from_components,
};
pub use tokenizer::{
    Token, TokenError, TokenKind, TokenizeResult, Tokenizer, preprocess, tokenize,
};
