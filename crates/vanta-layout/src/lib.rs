//! Deterministic layout engine for VANTA.
//!
//! The engine consumes a DOM tree and Phase 3 computed styles, builds a box
//! tree, and produces geometry for block flow, inline formatting, flexbox,
//! positioning, overflow/scroll metrics, and a basic paint order.

#![forbid(unsafe_code)]

mod build;
mod engine;
mod finishing;
mod flex;
pub mod font;
pub mod geometry;
mod grid;
pub mod tree;

pub use engine::{
    LayoutOptions, layout_document, layout_document_with_media, layout_document_with_options,
};
pub use font::{FontMetrics, SimpleFontMetrics};
pub use geometry::{Edges, Point, Rect, Size};
pub use tree::{
    BoxId, BoxKind, InlineFragment, LayoutBox, LayoutDiagnostic, LayoutDiagnosticKind, LayoutError,
    LayoutTree, LineBox,
};
