use crate::document::Document;
use crate::node::NodeId;

/// Read-only iterator over a node's children in tree order.
#[derive(Debug, Clone)]
pub struct Children<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl<'a> Children<'a> {
    pub(crate) fn new(document: &'a Document, first: Option<NodeId>) -> Self {
        Self {
            document,
            next: first,
        }
    }
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.next?;
        self.next = self
            .document
            .node(current)
            .and_then(|node| node.next_sibling);
        Some(current)
    }
}

/// Read-only iterator over a node's ancestors, nearest first.
#[derive(Debug, Clone)]
pub struct Ancestors<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl<'a> Ancestors<'a> {
    pub(crate) fn new(document: &'a Document, parent: Option<NodeId>) -> Self {
        Self {
            document,
            next: parent,
        }
    }
}

impl Iterator for Ancestors<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.next?;
        self.next = self.document.node(current).and_then(|node| node.parent);
        Some(current)
    }
}
