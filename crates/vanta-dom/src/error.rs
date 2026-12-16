use std::fmt;

/// Errors returned by DOM operations.
///
/// Failed operations are atomic: no tree links change when an error is
/// returned. [`DomError::exception_name`] maps each variant to the standard
/// DOMException name used by later Web IDL bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomError {
    /// The node handle does not refer to a node in this document.
    UnknownNode,
    /// The node handle belongs to a different document.
    ForeignNode,
    /// The operation requires a container node (document, fragment, element).
    NotAContainer,
    /// The operation requires an element node.
    NotAnElement,
    /// The operation requires a text node.
    NotATextNode,
    /// The operation requires a document type node.
    NotADocumentType,
    /// The operation requires a document fragment node.
    NotADocumentFragment,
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
    /// The operation is not allowed for this node's parent or position.
    NoModificationAllowed,
    /// A name is not a valid DOM name.
    InvalidCharacter,
    /// The node kind cannot be cloned by `clone_node`.
    NotCloneable,
    /// Template contents were already set on this template element.
    TemplateContentsAlreadySet,
    /// The node is not an HTML template element.
    NotATemplateElement,
    /// The template contents fragment is attached to a parent.
    TemplateFragmentAttached,
    /// The event is already being dispatched.
    EventDispatchInProgress,
    /// The listener id counter is exhausted.
    TooManyListeners,
    /// The arena reached the maximum number of nodes representable by `NodeId`.
    TooManyNodes,
    /// Internal tree invariants are broken.
    CorruptTree,
}

impl DomError {
    /// Returns the standard DOMException name for this error, suitable for
    /// later JavaScript exception objects.
    #[must_use]
    pub const fn exception_name(&self) -> &'static str {
        match self {
            Self::UnknownNode | Self::NotAChild | Self::ReferenceNotChild => "NotFoundError",
            Self::ForeignNode => "WrongDocumentError",
            Self::NoModificationAllowed => "NoModificationAllowedError",
            Self::InvalidCharacter => "InvalidCharacterError",
            Self::NotCloneable => "NotSupportedError",
            Self::EventDispatchInProgress => "InvalidStateError",
            Self::NotAContainer
            | Self::InvalidChildKind
            | Self::HierarchyViolation
            | Self::DoctypeOutsideDocument
            | Self::DuplicateDocumentElement => "HierarchyRequestError",
            Self::NotAnElement
            | Self::NotATextNode
            | Self::NotADocumentType
            | Self::NotADocumentFragment => "TypeError",
            Self::TemplateContentsAlreadySet
            | Self::NotATemplateElement
            | Self::TemplateFragmentAttached => "InvalidStateError",
            Self::TooManyListeners | Self::TooManyNodes => "QuotaExceededError",
            Self::CorruptTree => "InvalidStateError",
        }
    }
}

impl fmt::Display for DomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::UnknownNode => "node does not exist in this document",
            Self::ForeignNode => "node belongs to a different document",
            Self::NotAContainer => "node cannot contain children",
            Self::NotAnElement => "node is not an element",
            Self::NotATextNode => "node is not a text node",
            Self::NotADocumentType => "node is not a document type",
            Self::NotADocumentFragment => "node is not a document fragment",
            Self::InvalidChildKind => "node kind cannot be inserted as a child",
            Self::HierarchyViolation => "operation violates the document hierarchy",
            Self::DoctypeOutsideDocument => "doctype must be a child of the document",
            Self::DuplicateDocumentElement => "document already has a document element",
            Self::ReferenceNotChild => "reference node is not a child of the parent",
            Self::NotAChild => "node is not a child of the parent",
            Self::NoModificationAllowed => "operation is not allowed for this node",
            Self::InvalidCharacter => "string contains a character not allowed in a name",
            Self::NotCloneable => "node kind cannot be cloned into this document",
            Self::TemplateContentsAlreadySet => "template already has contents",
            Self::NotATemplateElement => "node is not a template element",
            Self::TemplateFragmentAttached => "template contents fragment is attached",
            Self::EventDispatchInProgress => "event is already being dispatched",
            Self::TooManyListeners => "document reached the event listener limit",
            Self::TooManyNodes => "document reached the node handle limit",
            Self::CorruptTree => "document tree invariants are broken",
        };
        f.write_str(message)
    }
}

impl std::error::Error for DomError {}
