#![forbid(unsafe_code)]
//! VANTA's custom document object model.
//!
//! Phase 1 provides an arena-backed [`Document`] with compact [`NodeId`]
//! handles. Nodes live in one contiguous vector owned by the document.
//! Linked parent, child, and sibling indexes give O(1) insertion and removal
//! without reference counting or `unsafe` code.
//!
//! This is the storage and tree-mutation layer used by `vanta-html`. The
//! full script-facing DOM interfaces arrive in Phase 2.

mod document;
mod error;
mod iter;
mod node;

pub use document::Document;
pub use error::DomError;
pub use iter::{Ancestors, Children};
pub use node::{
    Attribute, AttributeNamespace, Doctype, ElementData, Namespace, Node, NodeData, NodeId,
    ProcessingInstruction, QuirksMode,
};
