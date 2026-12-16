//! First-party JavaScript engine for the VANTA Phase 6 subset.
//!
//! The engine has a hand-written tokenizer, recursive-descent parser with
//! early errors, and a tree-walking interpreter. It binds to the Phase 2 DOM
//! and runs a deterministic, host-driven event loop.
#![forbid(unsafe_code)]

/// Abstract syntax tree types.
pub mod ast;
mod builtins;
mod collections;
mod date;
/// Host DOM and event bindings.
pub mod dom;
mod env;
mod error;
mod eval;
mod event_loop;
mod host_event;
mod json;
/// Host network hook for script-driven requests.
pub mod net;
/// Recursive-descent parser.
pub mod parser;
/// First-party regular-expression parser and matcher.
pub mod regex;
mod runtime;
/// Source positions and parse errors.
pub mod source;
/// Tokenizer types and entry point.
pub mod token;
mod value;
mod web;
mod web_storage;

pub use error::{JsError, StackFrame};
pub use host_event::HostEventInit;
pub use net::{FetchRequest, FetchResponse, NetworkHost, NetworkHostRef};
pub use parser::{ParserOptions, parse_script, parse_script_with};
pub use runtime::{
    ConsoleEntry, ConsoleLevel, DEFAULT_STEP_LIMIT, ErrorKind, MAX_ARRAY_LENGTH, MAX_CONSOLE_BYTES,
    MAX_CONSOLE_ENTRIES, Runtime,
};
pub use source::{ParseError, ParseErrorKind, SourceFile, Span};
pub use token::{Keyword, Punct, Token, TokenKind, tokenize};
pub use value::{ObjRef, Property, PropertyKind, Value};
pub use web_storage::{WebStorageHost, WebStorageKind};
