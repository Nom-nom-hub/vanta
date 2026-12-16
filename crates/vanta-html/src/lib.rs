#![forbid(unsafe_code)]
//! VANTA's custom HTML parser, serializer, and fragment parsing hooks.
//!
//! The crate implements a WHATWG-aligned tokenizer, tree builder, error
//! recovery, HTML serializer, HTML fragment parsing with context element
//! rules, and `innerHTML`/`outerHTML` operations over the arena DOM. Input is
//! already-decoded UTF-8 text; encoding sniffing is outside this phase.

mod char_ref;
mod entities;
mod errors;
mod fragment;
mod html_mutation;
mod input;
mod quirks;
mod serializer;
mod token;
mod tokenizer;
mod tree_builder;

pub use errors::{ParseError, ParseErrorCode, ParseOptions, ParseResult};
pub use fragment::{
    FragmentContext, FragmentParseResult, parse_fragment, parse_fragment_with_options,
};
pub use html_mutation::{
    HtmlDocumentExt, HtmlMutationError, MutationDiagnostics, inner_html, outer_html,
    set_inner_html, set_outer_html,
};
pub use serializer::{
    serialize_children_checked, serialize_document, serialize_node, serialize_node_checked,
};
pub use token::{
    DoctypeToken, ProcessingInstructionToken, TagToken, Token, TokenKind, TokenizerMode,
};
pub use tokenizer::Tokenizer;

use vanta_dom::Document;

/// Parses a complete HTML document with default options.
///
/// The input is preprocessed (leading BOM removed, CRLF and lone CR normalized
/// to LF), tokenized, and tree-constructed into a [`Document`]. Recoverable
/// parse errors are returned as diagnostics. A fatal `node-limit-exceeded`
/// diagnostic marks an incomplete parse.
#[must_use]
pub fn parse_document(input: &str) -> ParseResult {
    parse_document_with_options(input, ParseOptions::default())
}

/// Parses a complete HTML document with explicit options.
#[must_use]
pub fn parse_document_with_options(input: &str, options: ParseOptions) -> ParseResult {
    tree_builder::parse(input, options)
}

// Keep the facade import available to downstream crates that re-export this
// crate's serializer without depending on vanta-dom directly.
#[allow(dead_code)]
fn _document_type_anchor(_: &Document) {}
