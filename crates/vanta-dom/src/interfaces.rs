use std::fmt;

use crate::document::Document;
use crate::iter::{Ancestors, Children, Descendants, ElementChildren};
use crate::node::{
    Doctype, ElementData, Namespace, NodeData, NodeId, NodeRecord, ProcessingInstruction,
};

/// The kind of a DOM node, corresponding to the standard `Node.nodeType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeType {
    /// `ELEMENT_NODE` (1).
    Element,
    /// `TEXT_NODE` (3).
    Text,
    /// `PROCESSING_INSTRUCTION_NODE` (7).
    ProcessingInstruction,
    /// `COMMENT_NODE` (8).
    Comment,
    /// `DOCUMENT_NODE` (9).
    Document,
    /// `DOCUMENT_TYPE_NODE` (10).
    DocumentType,
    /// `DOCUMENT_FRAGMENT_NODE` (11).
    DocumentFragment,
}

impl NodeType {
    /// Returns the numeric `nodeType` value.
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        match self {
            Self::Element => 1,
            Self::Text => 3,
            Self::ProcessingInstruction => 7,
            Self::Comment => 8,
            Self::Document => 9,
            Self::DocumentType => 10,
            Self::DocumentFragment => 11,
        }
    }
}

/// Script-facing Node interface over an arena node.
///
/// A `Node` is a lightweight, copyable view borrowing its [`Document`]. It is
/// created only for a node owned by that document. Mutations are performed
/// through the owning [`Document`] so every operation can return a
/// [`crate::DomError`].
#[derive(Clone, Copy)]
pub struct Node<'a> {
    pub(crate) document: &'a Document,
    pub(crate) id: NodeId,
    pub(crate) record: &'a NodeRecord,
}

impl fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Node")
            .field("id", &self.id)
            .field("node_type", &self.node_type())
            .finish()
    }
}

impl PartialEq for Node<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Node<'_> {}

impl<'a> Node<'a> {
    /// Returns a node view when `id` exists in `document`.
    #[must_use]
    pub fn new(document: &'a Document, id: NodeId) -> Option<Self> {
        let record = document.record(id)?;
        Some(Self {
            document,
            id,
            record,
        })
    }

    /// Returns the node handle.
    #[must_use]
    pub fn id(self) -> NodeId {
        self.id
    }

    /// Returns the owning document.
    #[must_use]
    pub fn document(self) -> &'a Document {
        self.document
    }

    /// Returns the low-level node payload.
    #[must_use]
    pub fn data(self) -> &'a NodeData {
        &self.record.data
    }

    /// Returns the node type.
    #[must_use]
    pub fn node_type(self) -> NodeType {
        match &self.record.data {
            NodeData::Document => NodeType::Document,
            NodeData::DocumentFragment => NodeType::DocumentFragment,
            NodeData::Doctype(_) => NodeType::DocumentType,
            NodeData::Element(_) => NodeType::Element,
            NodeData::Text(_) => NodeType::Text,
            NodeData::Comment(_) => NodeType::Comment,
            NodeData::ProcessingInstruction(_) => NodeType::ProcessingInstruction,
        }
    }

    /// Returns the numeric `nodeType` value.
    #[must_use]
    pub fn node_type_value(self) -> u16 {
        self.node_type().as_u16()
    }

    /// Returns the standard `nodeName` string.
    #[must_use]
    pub fn node_name(self) -> String {
        match &self.record.data {
            NodeData::Document => "#document".to_string(),
            NodeData::DocumentFragment => "#document-fragment".to_string(),
            NodeData::Doctype(doctype) => doctype.name().to_string(),
            NodeData::Element(element) => {
                if element.namespace() == Namespace::Html {
                    element.local_name().to_ascii_uppercase()
                } else {
                    element.local_name().to_string()
                }
            }
            NodeData::Text(_) => "#text".to_string(),
            NodeData::Comment(_) => "#comment".to_string(),
            NodeData::ProcessingInstruction(pi) => pi.target().to_string(),
        }
    }

    /// Returns the standard `nodeValue` string when defined for this kind.
    #[must_use]
    pub fn node_value(self) -> Option<String> {
        match &self.record.data {
            NodeData::Text(text) => Some(text.clone()),
            NodeData::Comment(text) => Some(text.clone()),
            NodeData::ProcessingInstruction(pi) => Some(pi.data().to_string()),
            _ => None,
        }
    }

    /// Returns the parent node.
    #[must_use]
    pub fn parent_node(self) -> Option<Node<'a>> {
        self.record
            .parent
            .and_then(|id| Node::new(self.document, id))
    }

    /// Returns the parent when it is an element.
    #[must_use]
    pub fn parent_element(self) -> Option<Element<'a>> {
        self.parent_node().and_then(Node::as_element)
    }

    /// Returns the first child.
    #[must_use]
    pub fn first_child(self) -> Option<Node<'a>> {
        self.record
            .first_child
            .and_then(|id| Node::new(self.document, id))
    }

    /// Returns the last child.
    #[must_use]
    pub fn last_child(self) -> Option<Node<'a>> {
        self.record
            .last_child
            .and_then(|id| Node::new(self.document, id))
    }

    /// Returns the previous sibling.
    #[must_use]
    pub fn previous_sibling(self) -> Option<Node<'a>> {
        self.record
            .previous_sibling
            .and_then(|id| Node::new(self.document, id))
    }

    /// Returns the next sibling.
    #[must_use]
    pub fn next_sibling(self) -> Option<Node<'a>> {
        self.record
            .next_sibling
            .and_then(|id| Node::new(self.document, id))
    }

    /// Returns the previous sibling when it is an element.
    #[must_use]
    pub fn previous_element_sibling(self) -> Option<Element<'a>> {
        let mut current = self.record.previous_sibling;
        while let Some(id) = current {
            let node = self.document.node(id)?;
            if let Some(element) = node.as_element() {
                return Some(element);
            }
            current = node.record.previous_sibling;
        }
        None
    }

    /// Returns the next sibling when it is an element.
    #[must_use]
    pub fn next_element_sibling(self) -> Option<Element<'a>> {
        let mut current = self.record.next_sibling;
        while let Some(id) = current {
            let node = self.document.node(id)?;
            if let Some(element) = node.as_element() {
                return Some(element);
            }
            current = node.record.next_sibling;
        }
        None
    }

    /// Returns the first element child.
    #[must_use]
    pub fn first_element_child(self) -> Option<Element<'a>> {
        self.element_children()
            .find_map(|id| self.document.node(id).and_then(|node| node.as_element()))
    }

    /// Returns the last element child.
    #[must_use]
    pub fn last_element_child(self) -> Option<Element<'a>> {
        let mut child = self.record.last_child;
        while let Some(id) = child {
            let node = self.document.node(id)?;
            if let Some(element) = node.as_element() {
                return Some(element);
            }
            child = node.record.previous_sibling;
        }
        None
    }

    /// Returns the number of element children.
    #[must_use]
    pub fn child_element_count(self) -> usize {
        self.element_children().count()
    }

    /// Returns true when the node has at least one child.
    #[must_use]
    pub fn has_child_nodes(self) -> bool {
        self.record.first_child.is_some()
    }

    /// Returns an iterator over all children in tree order.
    #[must_use]
    pub fn child_nodes(self) -> Children<'a> {
        Children::new(self.document, self.record.first_child)
    }

    /// Returns an iterator over element children in tree order.
    #[must_use]
    pub fn children(self) -> ElementChildren<'a> {
        ElementChildren::new(self.document, self.record.first_child)
    }

    /// Returns an iterator over element children in tree order. This is an
    /// alias for [`Node::children`] that mirrors the DOM `children` concept.
    #[must_use]
    pub fn element_children(self) -> ElementChildren<'a> {
        ElementChildren::new(self.document, self.record.first_child)
    }

    /// Returns an iterator over ancestors, nearest first.
    #[must_use]
    pub fn ancestors(self) -> Ancestors<'a> {
        Ancestors::new(self.document, self.record.parent)
    }

    /// Returns an inclusive ancestor iterator starting with this node.
    pub fn inclusive_ancestors(self) -> impl Iterator<Item = NodeId> + 'a {
        std::iter::once(self.id).chain(self.ancestors())
    }

    /// Returns an iterator over all descendants in tree order, excluding this
    /// node.
    #[must_use]
    pub fn descendants(self) -> Descendants<'a> {
        Descendants::new(self.document, self.id)
    }

    /// Returns the concatenated text content, or `None` for Document and
    /// DocumentType nodes.
    #[must_use]
    pub fn text_content(self) -> Option<String> {
        crate::document::text_content_of(self.document, self.id)
    }

    /// Returns true when `other` is this node or a descendant of it.
    #[must_use]
    pub fn contains(self, other: NodeId) -> bool {
        if other == self.id {
            return true;
        }
        if !other.belongs_to(self.document.document_id_internal()) {
            return false;
        }
        let mut current = match self.document.record(other) {
            Some(record) => record.parent,
            None => return false,
        };
        while let Some(id) = current {
            if id == self.id {
                return true;
            }
            current = match self.document.record(id) {
                Some(record) => record.parent,
                None => return false,
            };
        }
        false
    }

    /// Converts this node to an Element view when it is an element.
    #[must_use]
    pub fn as_element(self) -> Option<Element<'a>> {
        match &self.record.data {
            NodeData::Element(data) => Some(Element { node: self, data }),
            _ => None,
        }
    }

    /// Converts this node to a Text view when it is a text node.
    #[must_use]
    pub fn as_text(self) -> Option<Text<'a>> {
        match &self.record.data {
            NodeData::Text(data) => Some(Text { node: self, data }),
            _ => None,
        }
    }

    /// Converts this node to a Comment view when it is a comment.
    #[must_use]
    pub fn as_comment(self) -> Option<Comment<'a>> {
        match &self.record.data {
            NodeData::Comment(data) => Some(Comment { node: self, data }),
            _ => None,
        }
    }

    /// Converts this node to a DocumentType view when it is a doctype.
    #[must_use]
    pub fn as_doctype(self) -> Option<DocumentType<'a>> {
        match &self.record.data {
            NodeData::Doctype(data) => Some(DocumentType { node: self, data }),
            _ => None,
        }
    }

    /// Converts this node to a ProcessingInstruction view when it is a PI.
    #[must_use]
    pub fn as_processing_instruction(self) -> Option<ProcessingInstructionView<'a>> {
        match &self.record.data {
            NodeData::ProcessingInstruction(data) => {
                Some(ProcessingInstructionView { node: self, data })
            }
            _ => None,
        }
    }

    /// Converts this node to a DocumentFragment view when it is a fragment.
    #[must_use]
    pub fn as_document_fragment(self) -> Option<DocumentFragment<'a>> {
        match &self.record.data {
            NodeData::DocumentFragment => Some(DocumentFragment { node: self }),
            _ => None,
        }
    }
}

/// Script-facing Element interface.
#[derive(Clone, Copy)]
pub struct Element<'a> {
    node: Node<'a>,
    data: &'a ElementData,
}

impl fmt::Debug for Element<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Element")
            .field(&self.data.local_name())
            .finish()
    }
}

impl PartialEq for Element<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.node.id == other.node.id
    }
}

impl Eq for Element<'_> {}

impl<'a> Element<'a> {
    /// Returns an Element view when `id` is an element in `document`.
    #[must_use]
    pub fn new(document: &'a Document, id: NodeId) -> Option<Self> {
        Node::new(document, id)?.as_element()
    }

    /// Returns the underlying Node view.
    #[must_use]
    pub fn node(self) -> Node<'a> {
        self.node
    }

    /// Returns the node handle.
    #[must_use]
    pub fn id(self) -> NodeId {
        self.node.id()
    }

    /// Returns the owning document.
    #[must_use]
    pub fn document(self) -> &'a Document {
        self.node.document()
    }

    /// Returns the element namespace.
    #[must_use]
    pub fn namespace(self) -> Namespace {
        self.data.namespace()
    }

    /// Returns the element local name.
    #[must_use]
    pub fn local_name(self) -> &'a str {
        self.data.local_name()
    }

    /// Returns the qualified tag name (uppercase for HTML elements).
    #[must_use]
    pub fn tag_name(self) -> String {
        if self.namespace() == Namespace::Html {
            self.local_name().to_ascii_uppercase()
        } else {
            self.local_name().to_string()
        }
    }

    /// Returns all attributes in source order.
    #[must_use]
    pub fn attributes(self) -> &'a [crate::Attribute] {
        self.data.attributes()
    }

    /// Returns the `id` attribute value, or the empty string when absent.
    #[must_use]
    pub fn id_attribute(self) -> String {
        self.get_attribute("id").unwrap_or_default()
    }

    /// Returns the `class` attribute value, or the empty string when absent.
    #[must_use]
    pub fn class_name(self) -> String {
        self.get_attribute("class").unwrap_or_default()
    }

    /// Returns an attribute value by name.
    #[must_use]
    pub fn get_attribute(self, name: &str) -> Option<String> {
        self.data.attribute(name).map(ToString::to_string)
    }

    /// Returns true when the attribute exists.
    #[must_use]
    pub fn has_attribute(self, name: &str) -> bool {
        self.data.has_attribute(name)
    }

    /// Returns the element's class tokens.
    #[must_use]
    pub fn class_names(self) -> Vec<String> {
        self.class_name()
            .split(['\t', '\n', '\u{000C}', '\r', ' '])
            .filter(|token| !token.is_empty())
            .map(ToString::to_string)
            .collect()
    }

    /// Returns child elements.
    #[must_use]
    pub fn children(self) -> ElementChildren<'a> {
        self.node.children()
    }

    /// Returns descendants in tree order.
    #[must_use]
    pub fn descendants(self) -> Descendants<'a> {
        self.node.descendants()
    }
}

/// Script-facing Text interface.
#[derive(Clone, Copy)]
pub struct Text<'a> {
    node: Node<'a>,
    data: &'a String,
}

impl fmt::Debug for Text<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Text").field(self.data).finish()
    }
}

impl PartialEq for Text<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.node.id == other.node.id
    }
}

impl Eq for Text<'_> {}

impl<'a> Text<'a> {
    /// Returns a Text view when `id` is a text node in `document`.
    #[must_use]
    pub fn new(document: &'a Document, id: NodeId) -> Option<Self> {
        Node::new(document, id)?.as_text()
    }

    /// Returns the underlying Node view.
    #[must_use]
    pub fn node(self) -> Node<'a> {
        self.node
    }

    /// Returns the node handle.
    #[must_use]
    pub fn id(self) -> NodeId {
        self.node.id()
    }

    /// Returns the text data.
    #[must_use]
    pub fn data(self) -> &'a str {
        self.data
    }

    /// Returns the number of UTF-16 code units, matching DOM `length`.
    #[must_use]
    pub fn length(self) -> usize {
        self.data.encode_utf16().count()
    }
}

/// Script-facing Comment interface.
#[derive(Clone, Copy)]
pub struct Comment<'a> {
    node: Node<'a>,
    data: &'a String,
}

impl fmt::Debug for Comment<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Comment").field(self.data).finish()
    }
}

impl PartialEq for Comment<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.node.id == other.node.id
    }
}

impl Eq for Comment<'_> {}

impl<'a> Comment<'a> {
    /// Returns a Comment view when `id` is a comment in `document`.
    #[must_use]
    pub fn new(document: &'a Document, id: NodeId) -> Option<Self> {
        Node::new(document, id)?.as_comment()
    }

    /// Returns the underlying Node view.
    #[must_use]
    pub fn node(self) -> Node<'a> {
        self.node
    }

    /// Returns the node handle.
    #[must_use]
    pub fn id(self) -> NodeId {
        self.node.id()
    }

    /// Returns the comment data.
    #[must_use]
    pub fn data(self) -> &'a str {
        self.data
    }
}

/// Script-facing DocumentType interface.
#[derive(Clone, Copy)]
pub struct DocumentType<'a> {
    node: Node<'a>,
    data: &'a Doctype,
}

impl fmt::Debug for DocumentType<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("DocumentType")
            .field(&self.data.name())
            .finish()
    }
}

impl PartialEq for DocumentType<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.node.id == other.node.id
    }
}

impl Eq for DocumentType<'_> {}

impl<'a> DocumentType<'a> {
    /// Returns a DocumentType view when `id` is a doctype in `document`.
    #[must_use]
    pub fn new(document: &'a Document, id: NodeId) -> Option<Self> {
        Node::new(document, id)?.as_doctype()
    }

    /// Returns the underlying Node view.
    #[must_use]
    pub fn node(self) -> Node<'a> {
        self.node
    }

    /// Returns the node handle.
    #[must_use]
    pub fn id(self) -> NodeId {
        self.node.id()
    }

    /// Returns the doctype name.
    #[must_use]
    pub fn name(self) -> &'a str {
        self.data.name()
    }

    /// Returns the public identifier.
    #[must_use]
    pub fn public_id(self) -> &'a str {
        self.data.public_id().unwrap_or("")
    }

    /// Returns the system identifier.
    #[must_use]
    pub fn system_id(self) -> &'a str {
        self.data.system_id().unwrap_or("")
    }
}

/// Script-facing ProcessingInstruction view.
#[derive(Clone, Copy)]
pub struct ProcessingInstructionView<'a> {
    node: Node<'a>,
    data: &'a ProcessingInstruction,
}

impl fmt::Debug for ProcessingInstructionView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ProcessingInstruction")
            .field(&self.data.target())
            .finish()
    }
}

impl PartialEq for ProcessingInstructionView<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.node.id == other.node.id
    }
}

impl Eq for ProcessingInstructionView<'_> {}

impl<'a> ProcessingInstructionView<'a> {
    /// Returns the underlying Node view.
    #[must_use]
    pub fn node(self) -> Node<'a> {
        self.node
    }

    /// Returns the node handle.
    #[must_use]
    pub fn id(self) -> NodeId {
        self.node.id()
    }

    /// Returns the target.
    #[must_use]
    pub fn target(self) -> &'a str {
        self.data.target()
    }

    /// Returns the data.
    #[must_use]
    pub fn data(self) -> &'a str {
        self.data.data()
    }
}

/// Script-facing DocumentFragment interface.
#[derive(Clone, Copy, Debug)]
pub struct DocumentFragment<'a> {
    node: Node<'a>,
}

impl PartialEq for DocumentFragment<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.node.id == other.node.id
    }
}

impl Eq for DocumentFragment<'_> {}

impl<'a> DocumentFragment<'a> {
    /// Returns a DocumentFragment view when `id` is a fragment in `document`.
    #[must_use]
    pub fn new(document: &'a Document, id: NodeId) -> Option<Self> {
        Node::new(document, id)?.as_document_fragment()
    }

    /// Returns the underlying Node view.
    #[must_use]
    pub fn node(self) -> Node<'a> {
        self.node
    }

    /// Returns the node handle.
    #[must_use]
    pub fn id(self) -> NodeId {
        self.node.id()
    }

    /// Returns an iterator over fragment children.
    #[must_use]
    pub fn child_nodes(self) -> Children<'a> {
        self.node.child_nodes()
    }

    /// Returns an iterator over element children.
    #[must_use]
    pub fn children(self) -> ElementChildren<'a> {
        self.node.children()
    }

    /// Returns descendants in tree order.
    #[must_use]
    pub fn descendants(self) -> Descendants<'a> {
        self.node.descendants()
    }
}
