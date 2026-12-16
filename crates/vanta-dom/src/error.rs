use std::fmt;

/// Errors returned by DOM operations.
///
/// Failed operations are atomic: no tree links change when an error is
/// returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomError {
    /// The node handle does not refer to a node in this document.
    UnknownNode,
    /// The operation requires a container node (document, fragment, element).
    NotAContainer,
    /// The operation requires an element node.
    NotAnElement,
    /// The operation requires a text node.
    NotATextNode,
    /// A document element or document fragment cannot be inserted as a child.
    InvalidChildKind,
    /// The insertion would create a cycle or use a forbidden parent/child pair.
    HierarchyViolation,
    /// A doctype can only be a child of the document node.
    DoctypeOutsideDocument,
    /// A document may contain at most one document element.
    DuplicateDocumentElement,
    /// The reference node is not a child of the given parent.
    ReferenceNotChild,
    /// The node is not a child of the given parent.
    NotAChild,
    /// Template contents were already set on this template element.
    TemplateContentsAlreadySet,
    /// The node is not an HTML template element.
    NotATemplateElement,
    /// The template contents fragment is attached to a parent.
    TemplateFragmentAttached,
    /// The arena reached the maximum number of nodes representable by `NodeId`.
    TooManyNodes,
    /// Internal tree invariants are broken.
    CorruptTree,
}

impl fmt::Display for DomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::UnknownNode => "node does not exist in this document",
            Self::NotAContainer => "node cannot contain children",
            Self::NotAnElement => "node is not an element",
            Self::NotATextNode => "node is not a text node",
            Self::InvalidChildKind => "node kind cannot be inserted as a child",
            Self::HierarchyViolation => "operation violates the document hierarchy",
            Self::DoctypeOutsideDocument => "doctype must be a child of the document",
            Self::DuplicateDocumentElement => "document already has a document element",
            Self::ReferenceNotChild => "reference node is not a child of the parent",
            Self::NotAChild => "node is not a child of the parent",
            Self::TemplateContentsAlreadySet => "template already has contents",
            Self::NotATemplateElement => "node is not a template element",
            Self::TemplateFragmentAttached => "template contents fragment is attached",
            Self::TooManyNodes => "document reached the node handle limit",
            Self::CorruptTree => "document tree invariants are broken",
        };
        f.write_str(message)
    }
}

impl std::error::Error for DomError {}
