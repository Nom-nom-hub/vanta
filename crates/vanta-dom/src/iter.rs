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
        self.next = self.document.next_sibling(current);
        Some(current)
    }
}

/// Read-only iterator over a node's element children in tree order.
#[derive(Debug, Clone)]
pub struct ElementChildren<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl<'a> ElementChildren<'a> {
    pub(crate) fn new(document: &'a Document, first: Option<NodeId>) -> Self {
        Self {
            document,
            next: next_element(document, first),
        }
    }
}

fn next_element(document: &Document, mut current: Option<NodeId>) -> Option<NodeId> {
    while let Some(id) = current {
        if document.element(id).is_some() {
            return Some(id);
        }
        current = document.next_sibling(id);
    }
    None
}

impl Iterator for ElementChildren<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.next?;
        self.next = next_element(self.document, self.document.next_sibling(current));
        Some(current)
    }
}

/// Iterative pre-order iterator over a node's descendants, excluding the node
/// itself. Uses an explicit stack, so deep trees do not overflow the native
/// call stack.
#[derive(Debug, Clone)]
pub struct Descendants<'a> {
    document: &'a Document,
    stack: Vec<NodeId>,
}

impl<'a> Descendants<'a> {
    pub(crate) fn new(document: &'a Document, node: NodeId) -> Self {
        let mut stack = Vec::new();
        let mut child = document.last_child(node);
        while let Some(id) = child {
            stack.push(id);
            child = document.previous_sibling(id);
        }
        Self { document, stack }
    }
}

impl Iterator for Descendants<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.stack.pop()?;
        let mut child = self.document.last_child(current);
        while let Some(id) = child {
            self.stack.push(id);
            child = self.document.previous_sibling(id);
        }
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
        self.next = self.document.parent(current);
        Some(current)
    }
}

/// Iterator over following siblings, nearest first.
#[derive(Debug, Clone)]
pub struct FollowingSiblings<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl<'a> FollowingSiblings<'a> {
    pub(crate) fn new(document: &'a Document, next: Option<NodeId>) -> Self {
        Self { document, next }
    }
}

impl Iterator for FollowingSiblings<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.next?;
        self.next = self.document.next_sibling(current);
        Some(current)
    }
}

/// Iterator over preceding siblings, nearest first.
#[derive(Debug, Clone)]
pub struct PrecedingSiblings<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl<'a> PrecedingSiblings<'a> {
    pub(crate) fn new(document: &'a Document, next: Option<NodeId>) -> Self {
        Self { document, next }
    }
}

impl Iterator for PrecedingSiblings<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.next?;
        self.next = self.document.previous_sibling(current);
        Some(current)
    }
}
