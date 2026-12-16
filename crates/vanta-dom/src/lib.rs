#![forbid(unsafe_code)]
//! VANTA's custom document object model.
//!
//! The DOM is backed by an arena owned by [`Document`]. [`NodeId`] handles
//! pack a document owner id and an arena index, so a handle from another
//! document is detected and rejected instead of addressing the wrong node.
//!
//! Phase 2 adds script-facing [`Node`], [`Element`], [`Text`], [`Comment`],
//! [`DocumentType`], and [`DocumentFragment`] views, traversal iterators,
//! checked mutation operations, attributes, [`ClassList`], `innerHTML`
//! integration points via `vanta-html`, and the event dispatch foundation.

mod class_list;
mod document;
mod error;
mod events;
mod interfaces;
mod iter;
mod node;

pub use class_list::ClassList;
pub use document::{Document, ReadyState};
pub use error::DomError;
pub use events::{AddEventListenerOptions, Event, EventInit, EventListenerId, EventPhase};
pub use interfaces::{
    Comment, DocumentFragment, DocumentType, Element, Node, NodeType, ProcessingInstructionView,
    Text,
};
pub use iter::{
    Ancestors, Children, Descendants, ElementChildren, FollowingSiblings, PrecedingSiblings,
};
pub use node::{
    Attribute, AttributeNamespace, Doctype, ElementData, Namespace, NodeData, NodeId,
    ProcessingInstruction, QuirksMode,
};
