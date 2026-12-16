use std::collections::{HashMap, HashSet};
use std::fmt;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::class_list::ClassList;
use crate::error::DomError;
use crate::events::ListenerEntry;
use crate::interfaces::{Comment, DocumentFragment, DocumentType, Element, Node, Text};
use crate::iter::{
    Ancestors, Children, Descendants, ElementChildren, FollowingSiblings, PrecedingSiblings,
};
use crate::node::{
    Attribute, Doctype, ElementData, Namespace, NodeData, NodeId, NodeRecord,
    ProcessingInstruction, QuirksMode,
};

static NEXT_DOCUMENT_ID: AtomicU32 = AtomicU32::new(1);

fn next_document_id() -> NonZeroU32 {
    loop {
        let current = NEXT_DOCUMENT_ID.fetch_add(1, Ordering::Relaxed);
        if let Some(id) = NonZeroU32::new(current) {
            return id;
        }
    }
}

/// The document's ready state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ReadyState {
    /// The document is still loading.
    #[default]
    Loading,
    /// Parsing finished, but subresources are still loading.
    Interactive,
    /// All resources finished loading.
    Complete,
}

impl ReadyState {
    /// Returns the standard string value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Interactive => "interactive",
            Self::Complete => "complete",
        }
    }
}

/// An arena-backed DOM document.
///
/// All nodes belong to one document. Tree links are owner-tagged indexes into
/// the arena, which keeps nodes compact and avoids reference cycles. The
/// document owns its nodes for its whole lifetime; removing a node detaches
/// it but does not free its slot.
pub struct Document {
    nodes: Vec<NodeRecord>,
    document_id: NonZeroU32,
    root: NodeId,
    quirks_mode: QuirksMode,
    url: String,
    ready_state: ReadyState,
    pub(crate) listeners: HashMap<NodeId, Vec<ListenerEntry>>,
    pub(crate) next_listener_id: u64,
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("document_id", &self.document_id.get())
            .field("nodes", &self.nodes.len())
            .field("quirks_mode", &self.quirks_mode)
            .field("url", &self.url)
            .field("ready_state", &self.ready_state)
            .field("listener_targets", &self.listeners.len())
            .finish()
    }
}

impl Clone for Document {
    fn clone(&self) -> Self {
        let document_id = next_document_id();
        let root = NodeId::new(document_id, 0).expect("document root index fits");
        let mut nodes = Vec::with_capacity(self.nodes.len());
        for source in &self.nodes {
            let mut record = source.clone();
            record.parent = record
                .parent
                .map(|id| remap_id(id, self.document_id, document_id));
            record.first_child = record
                .first_child
                .map(|id| remap_id(id, self.document_id, document_id));
            record.last_child = record
                .last_child
                .map(|id| remap_id(id, self.document_id, document_id));
            record.previous_sibling = record
                .previous_sibling
                .map(|id| remap_id(id, self.document_id, document_id));
            record.next_sibling = record
                .next_sibling
                .map(|id| remap_id(id, self.document_id, document_id));
            if let NodeData::Element(element) = &mut record.data
                && let Some(contents) = element.template_contents
            {
                element.template_contents = Some(remap_id(contents, self.document_id, document_id));
            }
            nodes.push(record);
        }
        Self {
            nodes,
            document_id,
            root,
            quirks_mode: self.quirks_mode,
            url: self.url.clone(),
            ready_state: self.ready_state,
            listeners: HashMap::new(),
            next_listener_id: 0,
        }
    }
}

fn remap_id(id: NodeId, old: NonZeroU32, new: NonZeroU32) -> NodeId {
    if id.belongs_to(old) {
        NodeId::new(new, id.index()).unwrap_or(id)
    } else {
        id
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// Creates an empty document with its root document node.
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(8)
    }

    /// Creates an empty document with space reserved for `capacity` nodes.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let document_id = next_document_id();
        let root = NodeId::new(document_id, 0).expect("document root index fits");
        let capacity = capacity.max(1);
        let mut nodes = Vec::with_capacity(capacity);
        nodes.push(NodeRecord::new(NodeData::Document));
        Self {
            nodes,
            document_id,
            root,
            quirks_mode: QuirksMode::NoQuirks,
            url: "about:blank".to_string(),
            ready_state: ReadyState::Loading,
            listeners: HashMap::new(),
            next_listener_id: 0,
        }
    }

    pub(crate) fn document_id_internal(&self) -> NonZeroU32 {
        self.document_id
    }

    pub(crate) fn error_for(&self, id: NodeId) -> DomError {
        if id.belongs_to(self.document_id) {
            DomError::UnknownNode
        } else {
            DomError::ForeignNode
        }
    }

    pub(crate) fn record(&self, id: NodeId) -> Option<&NodeRecord> {
        if !id.belongs_to(self.document_id) {
            return None;
        }
        self.nodes.get(id.index())
    }

    fn record_mut(&mut self, id: NodeId) -> Option<&mut NodeRecord> {
        if !id.belongs_to(self.document_id) {
            return None;
        }
        self.nodes.get_mut(id.index())
    }

    fn record_checked(&self, id: NodeId) -> Result<&NodeRecord, DomError> {
        self.record(id).ok_or_else(|| self.error_for(id))
    }

    /// Returns the document's unique owner id.
    #[must_use]
    pub fn document_id(&self) -> u32 {
        self.document_id.get()
    }

    /// Returns the number of node slots in the arena, including detached nodes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Returns true when the document has no nodes. A document always has at
    /// least its root node, so this is always false for a live document.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Returns the root document node handle.
    #[must_use]
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// Returns the script-facing Node view for `id`, or `None` when the
    /// handle is unknown or belongs to another document.
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<Node<'_>> {
        Node::new(self, id)
    }

    /// Returns an Element view for `id` when it is an element in this document.
    #[must_use]
    pub fn element_node(&self, id: NodeId) -> Option<Element<'_>> {
        Element::new(self, id)
    }

    /// Returns a Text view for `id` when it is a text node in this document.
    #[must_use]
    pub fn text_node(&self, id: NodeId) -> Option<Text<'_>> {
        Text::new(self, id)
    }

    /// Returns a Comment view for `id` when it is a comment in this document.
    #[must_use]
    pub fn comment_node(&self, id: NodeId) -> Option<Comment<'_>> {
        Comment::new(self, id)
    }

    /// Returns a DocumentType view for `id` when it is a doctype in this
    /// document.
    #[must_use]
    pub fn doctype_node(&self, id: NodeId) -> Option<DocumentType<'_>> {
        DocumentType::new(self, id)
    }

    /// Returns a DocumentFragment view for `id` when it is a fragment in this
    /// document.
    #[must_use]
    pub fn fragment_node(&self, id: NodeId) -> Option<DocumentFragment<'_>> {
        DocumentFragment::new(self, id)
    }

    /// Returns the document's quirks mode.
    #[must_use]
    pub fn quirks_mode(&self) -> QuirksMode {
        self.quirks_mode
    }

    /// Sets the document's quirks mode.
    pub fn set_quirks_mode(&mut self, mode: QuirksMode) {
        self.quirks_mode = mode;
    }

    /// Returns the document URL string.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Sets the document URL string. No fetching or URL parsing is performed.
    pub fn set_url(&mut self, url: impl Into<String>) {
        self.url = url.into();
    }

    /// Returns the document ready state.
    #[must_use]
    pub fn ready_state(&self) -> ReadyState {
        self.ready_state
    }

    /// Sets the document ready state.
    pub fn set_ready_state(&mut self, state: ReadyState) {
        self.ready_state = state;
    }

    fn alloc(&mut self, data: NodeData) -> Result<NodeId, DomError> {
        let index = self.nodes.len();
        let id = NodeId::new(self.document_id, index).ok_or(DomError::TooManyNodes)?;
        self.nodes.push(NodeRecord::new(data));
        Ok(id)
    }

    /// Creates an element node. The node is not attached to the tree.
    pub fn create_element(
        &mut self,
        namespace: Namespace,
        local_name: impl Into<String>,
        attributes: Vec<Attribute>,
    ) -> Result<NodeId, DomError> {
        self.alloc(NodeData::Element(ElementData {
            namespace,
            local_name: local_name.into(),
            attributes,
            template_contents: None,
        }))
    }

    /// Creates a document fragment node. The node is not attached to the tree.
    pub fn create_fragment(&mut self) -> Result<NodeId, DomError> {
        self.alloc(NodeData::DocumentFragment)
    }

    /// Creates a text node. The node is not attached to the tree.
    pub fn create_text(&mut self, text: impl Into<String>) -> Result<NodeId, DomError> {
        self.alloc(NodeData::Text(text.into()))
    }

    /// Creates a comment node. The node is not attached to the tree.
    pub fn create_comment(&mut self, data: impl Into<String>) -> Result<NodeId, DomError> {
        self.alloc(NodeData::Comment(data.into()))
    }

    /// Creates a processing instruction node. The node is not attached to the
    /// tree.
    pub fn create_processing_instruction(
        &mut self,
        target: impl Into<String>,
        data: impl Into<String>,
    ) -> Result<NodeId, DomError> {
        self.alloc(NodeData::ProcessingInstruction(ProcessingInstruction::new(
            target, data,
        )))
    }

    /// Creates a doctype node. The node is not attached to the tree.
    pub fn create_doctype(&mut self, doctype: Doctype) -> Result<NodeId, DomError> {
        self.alloc(NodeData::Doctype(doctype))
    }

    /// Creates an HTML template element with empty template contents.
    ///
    /// The template contents fragment is detached and referenced only by the
    /// template element.
    pub fn create_template(
        &mut self,
        namespace: Namespace,
        local_name: impl Into<String>,
        attributes: Vec<Attribute>,
    ) -> Result<NodeId, DomError> {
        let local_name = local_name.into();
        if namespace != Namespace::Html || local_name != "template" {
            return Err(DomError::NotATemplateElement);
        }
        let template = self.create_element(namespace, local_name, attributes)?;
        let fragment = self.create_fragment()?;
        self.set_template_contents(template, fragment)?;
        Ok(template)
    }

    /// Returns the element data for an element node.
    #[must_use]
    pub fn element(&self, id: NodeId) -> Option<&ElementData> {
        match &self.record(id)?.data {
            NodeData::Element(data) => Some(data),
            _ => None,
        }
    }

    /// Returns true when `id` names an element in the given namespace and
    /// has the exact local name.
    #[must_use]
    pub fn is_element_named(&self, id: NodeId, namespace: Namespace, local_name: &str) -> bool {
        self.element(id).is_some_and(|element| {
            element.namespace == namespace && element.local_name == local_name
        })
    }

    /// Returns the template contents fragment of an HTML template element.
    #[must_use]
    pub fn template_contents(&self, id: NodeId) -> Option<NodeId> {
        self.element(id).and_then(ElementData::template_contents)
    }

    /// Sets the template contents fragment for an HTML template element.
    ///
    /// The fragment must be detached and not already referenced by another
    /// template element. Setting contents twice is an error.
    pub fn set_template_contents(
        &mut self,
        template: NodeId,
        fragment: NodeId,
    ) -> Result<(), DomError> {
        let record = self.record_checked(template)?;
        match &record.data {
            NodeData::Element(element)
                if element.namespace == Namespace::Html && element.local_name == "template" => {}
            _ => return Err(DomError::NotATemplateElement),
        }
        let fragment_error = self.error_for(fragment);
        let fragment_record = self.record(fragment).ok_or(fragment_error)?;
        match &fragment_record.data {
            NodeData::DocumentFragment => {
                if fragment_record.parent.is_some() {
                    return Err(DomError::TemplateFragmentAttached);
                }
            }
            _ => return Err(DomError::HierarchyViolation),
        }
        let already_set = self
            .element(template)
            .is_some_and(|element| element.template_contents.is_some());
        if already_set {
            return Err(DomError::TemplateContentsAlreadySet);
        }
        let referenced = self.nodes.iter().any(|node| {
            matches!(
                &node.data,
                NodeData::Element(element) if element.template_contents == Some(fragment)
            )
        });
        if referenced {
            return Err(DomError::TemplateFragmentAttached);
        }
        if let Some(node) = self.record_mut(template)
            && let NodeData::Element(element) = &mut node.data
        {
            element.template_contents = Some(fragment);
        }
        Ok(())
    }

    /// Adds an attribute to an element when no attribute with that exact
    /// qualified name exists. Returns `true` when the attribute was added,
    /// `false` when a duplicate was ignored.
    pub fn add_attribute(
        &mut self,
        element: NodeId,
        attribute: Attribute,
    ) -> Result<bool, DomError> {
        let error = self.error_for(element);
        let node = self.record_mut(element).ok_or(error)?;
        let NodeData::Element(data) = &mut node.data else {
            return Err(DomError::NotAnElement);
        };
        if data.attributes.iter().any(|existing| {
            existing.name() == attribute.name()
                && existing.prefix() == attribute.prefix()
                && existing.namespace() == attribute.namespace()
        }) {
            return Ok(false);
        }
        data.attributes.push(attribute);
        Ok(true)
    }

    fn validate_attribute_name(name: &str) -> Result<(), DomError> {
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            return Err(DomError::InvalidCharacter);
        };
        if !is_name_start_char(first) || !chars.all(is_name_char) {
            return Err(DomError::InvalidCharacter);
        }
        Ok(())
    }

    /// Returns an attribute value by qualified name.
    pub fn get_attribute(&self, element: NodeId, name: &str) -> Result<Option<String>, DomError> {
        let record = self.record_checked(element)?;
        let NodeData::Element(data) = &record.data else {
            return Err(DomError::NotAnElement);
        };
        Ok(data.attribute(name).map(ToString::to_string))
    }

    /// Returns true when an attribute exists.
    pub fn has_attribute(&self, element: NodeId, name: &str) -> Result<bool, DomError> {
        let record = self.record_checked(element)?;
        let NodeData::Element(data) = &record.data else {
            return Err(DomError::NotAnElement);
        };
        Ok(data.has_attribute(name))
    }

    /// Sets an attribute value, adding the attribute when it does not exist.
    /// Existing attributes keep their position in the attribute list.
    pub fn set_attribute(
        &mut self,
        element: NodeId,
        name: &str,
        value: impl Into<String>,
    ) -> Result<(), DomError> {
        Self::validate_attribute_name(name)?;
        let error = self.error_for(element);
        let record = self.record_mut(element).ok_or(error)?;
        let NodeData::Element(data) = &mut record.data else {
            return Err(DomError::NotAnElement);
        };
        let value = value.into();
        if let Some(existing) = data.attributes.iter_mut().find(|attribute| {
            attribute.prefix().is_none()
                && attribute.namespace().is_none()
                && attribute.name() == name
        }) {
            existing.set_value(value);
        } else {
            data.attributes.push(Attribute::new(name, value));
        }
        Ok(())
    }

    /// Removes an attribute by qualified name. Removing an absent attribute is
    /// a successful no-op.
    pub fn remove_attribute(&mut self, element: NodeId, name: &str) -> Result<(), DomError> {
        let error = self.error_for(element);
        let record = self.record_mut(element).ok_or(error)?;
        let NodeData::Element(data) = &mut record.data else {
            return Err(DomError::NotAnElement);
        };
        data.attributes.retain(|attribute| {
            !(attribute.prefix().is_none()
                && attribute.namespace().is_none()
                && attribute.name() == name)
        });
        Ok(())
    }

    /// Returns attribute qualified names in source order.
    pub fn attribute_names(&self, element: NodeId) -> Result<Vec<String>, DomError> {
        let record = self.record_checked(element)?;
        let NodeData::Element(data) = &record.data else {
            return Err(DomError::NotAnElement);
        };
        Ok(data
            .attributes
            .iter()
            .map(Attribute::qualified_name)
            .collect())
    }

    /// Returns a mutable `classList` view for an element.
    pub fn class_list(&mut self, element: NodeId) -> Result<ClassList<'_>, DomError> {
        ClassList::new(self, element)
    }

    /// Appends `text` to an existing text node.
    pub fn append_text(&mut self, node: NodeId, text: &str) -> Result<(), DomError> {
        let error = self.error_for(node);
        let node = self.record_mut(node).ok_or(error)?;
        match &mut node.data {
            NodeData::Text(existing) => {
                existing.push_str(text);
                Ok(())
            }
            _ => Err(DomError::NotATextNode),
        }
    }

    /// Appends `child` as the last child of `parent`.
    ///
    /// If `child` already has a parent, it is moved. A node cannot be inserted
    /// into itself or a descendant. A document accepts at most one element
    /// child and no text children.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), DomError> {
        self.insert_node(parent, child, None)
    }

    /// Inserts `new_child` into `parent` immediately before `reference`.
    ///
    /// `reference` must be a child of `parent`. Passing the same node as
    /// `new_child` and `reference` is a no-op. All validation happens before
    /// any link changes.
    pub fn insert_before(
        &mut self,
        parent: NodeId,
        new_child: NodeId,
        reference: NodeId,
    ) -> Result<(), DomError> {
        self.insert_node(parent, new_child, Some(reference))
    }

    fn validate_insertion(
        &self,
        parent: NodeId,
        child: NodeId,
        reference: Option<NodeId>,
        removed_old_child: Option<NodeId>,
    ) -> Result<(), DomError> {
        let parent_node = self.record_checked(parent)?;
        if !is_container(&parent_node.data) {
            return Err(DomError::NotAContainer);
        }
        let child_node = self.record_checked(child)?;
        if matches!(
            child_node.data,
            NodeData::Document | NodeData::DocumentFragment
        ) {
            return Err(DomError::InvalidChildKind);
        }
        let child_is_element = matches!(child_node.data, NodeData::Element(_));
        let child_is_doctype = matches!(child_node.data, NodeData::Doctype(_));
        let child_is_text = matches!(child_node.data, NodeData::Text(_));
        let parent_is_document = matches!(parent_node.data, NodeData::Document);

        if parent == child || self.is_ancestor_of(child, parent) {
            return Err(DomError::HierarchyViolation);
        }
        if child_is_doctype && !parent_is_document {
            return Err(DomError::DoctypeOutsideDocument);
        }
        if parent_is_document && child_is_text {
            return Err(DomError::HierarchyViolation);
        }
        if let Some(reference_id) = reference {
            let reference_node = self.record_checked(reference_id)?;
            if reference_node.parent != Some(parent) {
                return Err(DomError::ReferenceNotChild);
            }
            if reference_id == child {
                return Ok(());
            }
        }
        if parent_is_document && child_is_element {
            let mut current = parent_node.first_child;
            while let Some(existing) = current {
                let Some(node) = self.record(existing) else {
                    return Err(DomError::CorruptTree);
                };
                if matches!(node.data, NodeData::Element(_))
                    && existing != child
                    && Some(existing) != removed_old_child
                {
                    return Err(DomError::DuplicateDocumentElement);
                }
                current = node.next_sibling;
            }
        }
        Ok(())
    }

    fn validate_fragment_children(
        &self,
        parent: NodeId,
        children: &[NodeId],
        removed_old_child: Option<NodeId>,
    ) -> Result<(), DomError> {
        let parent_node = self.record_checked(parent)?;
        if !is_container(&parent_node.data) {
            return Err(DomError::NotAContainer);
        }
        let parent_is_document = matches!(parent_node.data, NodeData::Document);
        let mut inserted_elements = 0usize;
        for &child in children {
            let child_node = self.record_checked(child)?;
            if matches!(
                child_node.data,
                NodeData::Document | NodeData::DocumentFragment
            ) {
                return Err(DomError::InvalidChildKind);
            }
            if parent == child || self.is_ancestor_of(child, parent) {
                return Err(DomError::HierarchyViolation);
            }
            if matches!(child_node.data, NodeData::Doctype(_)) && !parent_is_document {
                return Err(DomError::DoctypeOutsideDocument);
            }
            if parent_is_document && matches!(child_node.data, NodeData::Text(_)) {
                return Err(DomError::HierarchyViolation);
            }
            if parent_is_document && matches!(child_node.data, NodeData::Element(_)) {
                inserted_elements += 1;
            }
        }
        if parent_is_document && inserted_elements > 1 {
            return Err(DomError::DuplicateDocumentElement);
        }
        if parent_is_document && inserted_elements > 0 {
            let mut current = parent_node.first_child;
            while let Some(existing) = current {
                let Some(node) = self.record(existing) else {
                    return Err(DomError::CorruptTree);
                };
                if matches!(node.data, NodeData::Element(_)) && Some(existing) != removed_old_child
                {
                    return Err(DomError::DuplicateDocumentElement);
                }
                current = node.next_sibling;
            }
        }
        Ok(())
    }

    fn insert_fragment_node(
        &mut self,
        parent: NodeId,
        fragment: NodeId,
        reference: Option<NodeId>,
    ) -> Result<(), DomError> {
        let parent_node = self.record_checked(parent)?;
        if !is_container(&parent_node.data) {
            return Err(DomError::NotAContainer);
        }
        if parent == fragment {
            return Err(DomError::HierarchyViolation);
        }
        if let Some(reference_id) = reference {
            let reference_node = self.record_checked(reference_id)?;
            if reference_node.parent != Some(parent) {
                return Err(DomError::ReferenceNotChild);
            }
        }
        let children: Vec<NodeId> = self.children(fragment).collect();
        if children.is_empty() {
            return Ok(());
        }
        self.validate_fragment_children(parent, &children, None)?;
        for child in children {
            if let Some(old_parent) = self.record(child).and_then(|node| node.parent) {
                self.unlink_child(old_parent, child);
            }
            match reference {
                None => self.link_as_last_child(parent, child),
                Some(reference_id) => self.link_before(parent, child, reference_id),
            }
        }
        Ok(())
    }

    fn insert_node(
        &mut self,
        parent: NodeId,
        child: NodeId,
        reference: Option<NodeId>,
    ) -> Result<(), DomError> {
        let error = self.error_for(child);
        let child_record = self.record(child).ok_or(error)?;
        if matches!(child_record.data, NodeData::DocumentFragment) {
            return self.insert_fragment_node(parent, child, reference);
        }
        self.validate_insertion(parent, child, reference, None)?;
        if reference == Some(child) {
            return Ok(());
        }
        if let Some(old_parent) = self.record(child).and_then(|node| node.parent) {
            self.unlink_child(old_parent, child);
        }
        match reference {
            None => self.link_as_last_child(parent, child),
            Some(reference_id) => self.link_before(parent, child, reference_id),
        }
        Ok(())
    }

    /// Replaces `old_child` of `parent` with `new_child`.
    ///
    /// Passing the same node for both arguments is a no-op after validation.
    /// The operation is atomic: all checks happen before any link changes.
    pub fn replace_child(
        &mut self,
        parent: NodeId,
        new_child: NodeId,
        old_child: NodeId,
    ) -> Result<(), DomError> {
        let parent_node = self.record_checked(parent)?;
        if !is_container(&parent_node.data) {
            return Err(DomError::NotAContainer);
        }
        let old_node = self.record_checked(old_child)?;
        if old_node.parent != Some(parent) {
            return Err(DomError::NotAChild);
        }
        if new_child == old_child {
            let _ = self.record_checked(new_child)?;
            return Ok(());
        }
        let new_node = self.record_checked(new_child)?;
        if matches!(new_node.data, NodeData::DocumentFragment) {
            if parent == new_child {
                return Err(DomError::HierarchyViolation);
            }
            let old_next = old_node.next_sibling;
            let children: Vec<NodeId> = self.children(new_child).collect();
            self.validate_fragment_children(parent, &children, Some(old_child))?;
            self.unlink_child(parent, old_child);
            for child in children {
                if let Some(old_parent) = self.record(child).and_then(|node| node.parent) {
                    self.unlink_child(old_parent, child);
                }
                match old_next {
                    None => self.link_as_last_child(parent, child),
                    Some(reference_id) => self.link_before(parent, child, reference_id),
                }
            }
            return Ok(());
        }
        let old_next = old_node.next_sibling;
        let next_of_new = new_node.next_sibling;
        let reference = if old_next == Some(new_child) {
            next_of_new
        } else {
            old_next
        };
        self.validate_insertion(parent, new_child, reference, Some(old_child))?;

        if let Some(new_old_parent) = self.record(new_child).and_then(|node| node.parent) {
            self.unlink_child(new_old_parent, new_child);
        }
        self.unlink_child(parent, old_child);
        match reference {
            None => self.link_as_last_child(parent, new_child),
            Some(reference_id) => self.link_before(parent, new_child, reference_id),
        }
        Ok(())
    }

    fn is_ancestor_of(&self, ancestor: NodeId, node: NodeId) -> bool {
        let mut current = Some(node);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.record(id).and_then(|item| item.parent);
        }
        false
    }

    fn link_as_last_child(&mut self, parent: NodeId, child: NodeId) {
        let previous = self.nodes[parent.index()].last_child;
        if let Some(previous_id) = previous {
            self.nodes[previous_id.index()].next_sibling = Some(child);
        } else {
            self.nodes[parent.index()].first_child = Some(child);
        }
        self.nodes[parent.index()].last_child = Some(child);
        {
            let child_node = &mut self.nodes[child.index()];
            child_node.parent = Some(parent);
            child_node.previous_sibling = previous;
            child_node.next_sibling = None;
        }
    }

    fn link_before(&mut self, parent: NodeId, child: NodeId, reference: NodeId) {
        let previous = self.nodes[reference.index()].previous_sibling;
        if let Some(previous_id) = previous {
            self.nodes[previous_id.index()].next_sibling = Some(child);
        } else {
            self.nodes[parent.index()].first_child = Some(child);
        }
        self.nodes[reference.index()].previous_sibling = Some(child);
        {
            let child_node = &mut self.nodes[child.index()];
            child_node.parent = Some(parent);
            child_node.previous_sibling = previous;
            child_node.next_sibling = Some(reference);
        }
    }

    fn unlink_child(&mut self, parent: NodeId, child: NodeId) {
        let (previous, next) = {
            let child_node = &self.nodes[child.index()];
            (child_node.previous_sibling, child_node.next_sibling)
        };
        if let Some(previous_id) = previous {
            self.nodes[previous_id.index()].next_sibling = next;
        } else {
            self.nodes[parent.index()].first_child = next;
        }
        if let Some(next_id) = next {
            self.nodes[next_id.index()].previous_sibling = previous;
        } else {
            self.nodes[parent.index()].last_child = previous;
        }
        let child_node = &mut self.nodes[child.index()];
        child_node.parent = None;
        child_node.previous_sibling = None;
        child_node.next_sibling = None;
    }

    /// Removes `child` from `parent`. The child keeps its own subtree and
    /// stays allocated in the arena.
    pub fn remove_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), DomError> {
        self.record_checked(parent)?;
        let child_node = self.record_checked(child)?;
        if child_node.parent != Some(parent) {
            return Err(DomError::NotAChild);
        }
        self.unlink_child(parent, child);
        Ok(())
    }

    /// Detaches `node` from its parent, if it has one.
    pub fn remove_from_parent(&mut self, node: NodeId) -> Result<(), DomError> {
        let parent = self.record_checked(node)?.parent;
        if let Some(parent) = parent {
            self.unlink_child(parent, node);
        }
        Ok(())
    }

    fn clone_shallow_node(&mut self, node: NodeId) -> Result<NodeId, DomError> {
        let data = self.record_checked(node)?.data.clone();
        match data {
            NodeData::Document => Err(DomError::NotCloneable),
            NodeData::DocumentFragment => self.create_fragment(),
            NodeData::Doctype(doctype) => self.create_doctype(doctype),
            NodeData::Element(element) => {
                if element.namespace == Namespace::Html && element.local_name == "template" {
                    self.create_template(element.namespace, element.local_name, element.attributes)
                } else {
                    self.create_element(element.namespace, element.local_name, element.attributes)
                }
            }
            NodeData::Text(text) => self.create_text(text),
            NodeData::Comment(data) => self.create_comment(data),
            NodeData::ProcessingInstruction(pi) => {
                self.create_processing_instruction(pi.target().to_string(), pi.data().to_string())
            }
        }
    }

    /// Clones a node. A shallow clone copies only the node itself and its
    /// attributes/data; a deep clone copies the whole subtree (and template
    /// contents for an HTML template element). The clone is detached.
    pub fn clone_node(&mut self, node: NodeId, deep: bool) -> Result<NodeId, DomError> {
        let clone = self.clone_shallow_node(node)?;
        if deep {
            let mut work = vec![(node, clone)];
            while let Some((source, target)) = work.pop() {
                if let (Some(source_contents), Some(target_contents)) = (
                    self.template_contents(source),
                    self.template_contents(target),
                ) {
                    work.push((source_contents, target_contents));
                }
                let children: Vec<NodeId> = self.children(source).collect();
                for child in children {
                    let child_clone = self.clone_shallow_node(child)?;
                    self.append_child(target, child_clone)?;
                    work.push((child, child_clone));
                }
            }
        }
        Ok(clone)
    }

    fn import_shallow_from(&mut self, source: &Document, node: NodeId) -> Result<NodeId, DomError> {
        let record = source.record_checked(node)?;
        match record.data.clone() {
            NodeData::Document => Err(DomError::NotCloneable),
            NodeData::DocumentFragment => self.create_fragment(),
            NodeData::Doctype(doctype) => self.create_doctype(doctype),
            NodeData::Element(element) => {
                if element.namespace == Namespace::Html && element.local_name == "template" {
                    self.create_template(element.namespace, element.local_name, element.attributes)
                } else {
                    self.create_element(element.namespace, element.local_name, element.attributes)
                }
            }
            NodeData::Text(text) => self.create_text(text),
            NodeData::Comment(data) => self.create_comment(data),
            NodeData::ProcessingInstruction(pi) => {
                self.create_processing_instruction(pi.target().to_string(), pi.data().to_string())
            }
        }
    }

    /// Deep-copies a subtree from `source` into this document and returns the
    /// new detached root. The source handle is validated in `source`; it is
    /// never interpreted as a handle in this document.
    pub fn import_node(&mut self, source: &Document, node: NodeId) -> Result<NodeId, DomError> {
        if std::ptr::eq(source, self) {
            return self.clone_node(node, true);
        }
        let root = self.import_shallow_from(source, node)?;
        let mut work = vec![(node, root)];
        while let Some((source_node, target_node)) = work.pop() {
            if let (Some(source_contents), Some(target_contents)) = (
                source.template_contents(source_node),
                self.template_contents(target_node),
            ) {
                work.push((source_contents, target_contents));
            }
            let children: Vec<NodeId> = source.children(source_node).collect();
            for child in children {
                let cloned = self.import_shallow_from(source, child)?;
                self.append_child(target_node, cloned)?;
                work.push((child, cloned));
            }
        }
        Ok(root)
    }

    /// Creates a shallow clone of an element with the same namespace, name,
    /// and attributes. Template contents are not copied.
    pub fn shallow_clone_element(&mut self, node: NodeId) -> Result<NodeId, DomError> {
        let record = self.record_checked(node)?;
        let data = match &record.data {
            NodeData::Element(element) => (
                element.namespace,
                element.local_name.clone(),
                element.attributes.clone(),
            ),
            _ => return Err(DomError::NotAnElement),
        };
        self.create_element(data.0, data.1, data.2)
    }

    /// Returns the concatenated text content for Element, Fragment, Text,
    /// Comment, and PI nodes. Document and DocumentType return `None`.
    pub fn text_content(&self, node: NodeId) -> Result<Option<String>, DomError> {
        self.record_checked(node)?;
        Ok(text_content_of(self, node))
    }

    /// Sets text content following the DOM `Node.textContent` setter rules.
    /// Element and Fragment children are replaced by one text node when the
    /// value is non-empty; Text, Comment, and PI data is replaced directly;
    /// Document and DocumentType are left unchanged.
    pub fn set_text_content(&mut self, node: NodeId, value: Option<&str>) -> Result<(), DomError> {
        let kind = match &self.record_checked(node)?.data {
            NodeData::Document | NodeData::Doctype(_) => return Ok(()),
            NodeData::Text(_) => 0,
            NodeData::Comment(_) => 1,
            NodeData::ProcessingInstruction(_) => 2,
            NodeData::Element(_) | NodeData::DocumentFragment => 3,
        };
        let text = value.unwrap_or("");
        match kind {
            0 => {
                if let Some(record) = self.record_mut(node)
                    && let NodeData::Text(data) = &mut record.data
                {
                    *data = text.to_string();
                }
                Ok(())
            }
            1 => {
                if let Some(record) = self.record_mut(node)
                    && let NodeData::Comment(data) = &mut record.data
                {
                    *data = text.to_string();
                }
                Ok(())
            }
            2 => {
                if let Some(record) = self.record_mut(node)
                    && let NodeData::ProcessingInstruction(pi) = &mut record.data
                {
                    pi.set_data(text);
                }
                Ok(())
            }
            _ => {
                let children: Vec<NodeId> = self.children(node).collect();
                for child in children {
                    self.remove_child(node, child)?;
                }
                if !text.is_empty() {
                    let text_node = self.create_text(text)?;
                    self.append_child(node, text_node)?;
                }
                Ok(())
            }
        }
    }

    /// Returns the parent of a node.
    #[must_use]
    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.record(node).and_then(|item| item.parent)
    }

    /// Returns the first child of a node.
    #[must_use]
    pub fn first_child(&self, node: NodeId) -> Option<NodeId> {
        self.record(node).and_then(|item| item.first_child)
    }

    /// Returns the last child of a node.
    #[must_use]
    pub fn last_child(&self, node: NodeId) -> Option<NodeId> {
        self.record(node).and_then(|item| item.last_child)
    }

    /// Returns the next sibling of a node.
    #[must_use]
    pub fn next_sibling(&self, node: NodeId) -> Option<NodeId> {
        self.record(node).and_then(|item| item.next_sibling)
    }

    /// Returns the previous sibling of a node.
    #[must_use]
    pub fn previous_sibling(&self, node: NodeId) -> Option<NodeId> {
        self.record(node).and_then(|item| item.previous_sibling)
    }

    /// Returns a read-only iterator over the children of `node`.
    #[must_use]
    pub fn children(&self, node: NodeId) -> Children<'_> {
        Children::new(self, self.first_child(node))
    }

    /// Returns a read-only iterator over the element children of `node`.
    #[must_use]
    pub fn element_children(&self, node: NodeId) -> ElementChildren<'_> {
        ElementChildren::new(self, self.first_child(node))
    }

    /// Returns a read-only iterator over the ancestors of `node`, nearest first.
    #[must_use]
    pub fn ancestors(&self, node: NodeId) -> Ancestors<'_> {
        Ancestors::new(self, self.parent(node))
    }

    /// Returns a read-only iterator over the descendants of `node` in tree
    /// order, excluding the node itself.
    #[must_use]
    pub fn descendants(&self, node: NodeId) -> Descendants<'_> {
        Descendants::new(self, node)
    }

    /// Returns an iterator over following siblings.
    #[must_use]
    pub fn following_siblings(&self, node: NodeId) -> FollowingSiblings<'_> {
        FollowingSiblings::new(self, self.next_sibling(node))
    }

    /// Returns an iterator over preceding siblings.
    #[must_use]
    pub fn preceding_siblings(&self, node: NodeId) -> PrecedingSiblings<'_> {
        PrecedingSiblings::new(self, self.previous_sibling(node))
    }

    /// Returns true when `other` is `node` or a descendant of `node`.
    /// Returns errors for unknown or foreign handles.
    pub fn contains_node(&self, node: NodeId, other: NodeId) -> Result<bool, DomError> {
        self.record_checked(node)?;
        self.record_checked(other)?;
        let mut current = Some(other);
        while let Some(id) = current {
            if id == node {
                return Ok(true);
            }
            current = self.parent(id);
        }
        Ok(false)
    }

    /// Returns the document element (the first element child of the root).
    #[must_use]
    pub fn document_element(&self) -> Option<NodeId> {
        self.children(self.root()).find(|id| {
            matches!(
                self.record(*id).map(|node| &node.data),
                Some(NodeData::Element(_))
            )
        })
    }

    /// Returns the document title. When a document `title` element exists, its
    /// text content is returned; otherwise an empty string is returned.
    #[must_use]
    pub fn title(&self) -> String {
        if let Some(title) = self.find_title_element() {
            return text_content_of(self, title).unwrap_or_default();
        }
        String::new()
    }

    /// Sets the document title. Creates an HTML `html`/`head`/`title`
    /// structure only when no title element exists.
    pub fn set_title(&mut self, title: &str) -> Result<(), DomError> {
        if let Some(existing) = self.find_title_element() {
            return self.set_text_content(existing, Some(title));
        }
        let html = match self.document_element() {
            Some(element) => element,
            None => {
                let element = self.create_element(Namespace::Html, "html", Vec::new())?;
                self.append_child(self.root, element)?;
                element
            }
        };
        let head = self
            .element_children(html)
            .find(|id| self.is_element_named(*id, Namespace::Html, "head"));
        let head = match head {
            Some(head) => head,
            None => {
                let head = self.create_element(Namespace::Html, "head", Vec::new())?;
                let first = self.first_child(html);
                match first {
                    Some(reference) => self.insert_before(html, head, reference)?,
                    None => self.append_child(html, head)?,
                }
                head
            }
        };
        let title_element = self.create_element(Namespace::Html, "title", Vec::new())?;
        self.append_child(head, title_element)?;
        self.set_text_content(title_element, Some(title))
    }

    fn find_title_element(&self) -> Option<NodeId> {
        let mut stack: Vec<NodeId> = self.children(self.root()).collect();
        stack.reverse();
        while let Some(node) = stack.pop() {
            if self.is_element_named(node, Namespace::Html, "title") {
                return Some(node);
            }
            let mut children: Vec<NodeId> = self.children(node).collect();
            children.reverse();
            stack.extend(children);
        }
        None
    }

    /// Checks the structural invariants of the whole arena.
    ///
    /// This walks every parent/child list, verifies sibling links and
    /// parent links, rejects cycles and invalid node kinds, and checks
    /// document and template constraints. It is intended for tests, debug
    /// assertions, and diagnostics.
    pub fn check_invariants(&self) -> Result<(), DomError> {
        let mut seen_children: HashSet<NodeId> = HashSet::new();
        let mut referenced_fragments: HashSet<NodeId> = HashSet::new();

        for (index, node) in self.nodes.iter().enumerate() {
            let id = NodeId::new(self.document_id, index).ok_or(DomError::CorruptTree)?;
            if id == self.root {
                if node.parent.is_some()
                    || node.previous_sibling.is_some()
                    || node.next_sibling.is_some()
                {
                    return Err(DomError::CorruptTree);
                }
            } else if node.parent.is_none()
                && (node.previous_sibling.is_some() || node.next_sibling.is_some())
            {
                return Err(DomError::CorruptTree);
            }

            if let Some(parent) = node.parent {
                let parent_node = self.record(parent).ok_or(DomError::CorruptTree)?;
                if !is_container(&parent_node.data) {
                    return Err(DomError::CorruptTree);
                }
                if matches!(node.data, NodeData::Document | NodeData::DocumentFragment) {
                    return Err(DomError::CorruptTree);
                }
            }

            let is_container_node = is_container(&node.data);
            if !is_container_node && (node.first_child.is_some() || node.last_child.is_some()) {
                return Err(DomError::CorruptTree);
            }
            if !is_container_node {
                continue;
            }

            let mut previous: Option<NodeId> = None;
            let mut current = node.first_child;
            let mut steps = 0usize;
            while let Some(child_id) = current {
                steps += 1;
                if steps > self.nodes.len() {
                    return Err(DomError::CorruptTree);
                }
                if !seen_children.insert(child_id) {
                    return Err(DomError::CorruptTree);
                }
                let child = self.record(child_id).ok_or(DomError::CorruptTree)?;
                if child.parent != Some(id) {
                    return Err(DomError::CorruptTree);
                }
                if child.previous_sibling != previous {
                    return Err(DomError::CorruptTree);
                }
                if matches!(child.data, NodeData::Document | NodeData::DocumentFragment) {
                    return Err(DomError::CorruptTree);
                }
                previous = Some(child_id);
                current = child.next_sibling;
            }
            if previous != node.last_child {
                return Err(DomError::CorruptTree);
            }
            if let Some(last_id) = node.last_child {
                let last = self.record(last_id).ok_or(DomError::CorruptTree)?;
                if last.next_sibling.is_some() {
                    return Err(DomError::CorruptTree);
                }
            }
            if let Some(first_id) = node.first_child {
                let first = self.record(first_id).ok_or(DomError::CorruptTree)?;
                if first.previous_sibling.is_some() {
                    return Err(DomError::CorruptTree);
                }
            }

            match &node.data {
                NodeData::Document => {
                    let mut element_count = 0usize;
                    let mut child = node.first_child;
                    while let Some(child_id) = child {
                        let child_node = self.record(child_id).ok_or(DomError::CorruptTree)?;
                        match &child_node.data {
                            NodeData::Element(_) => element_count += 1,
                            NodeData::Doctype(_)
                            | NodeData::Comment(_)
                            | NodeData::ProcessingInstruction(_) => {}
                            _ => return Err(DomError::CorruptTree),
                        }
                        child = child_node.next_sibling;
                    }
                    if element_count > 1 {
                        return Err(DomError::CorruptTree);
                    }
                }
                NodeData::Element(element) => {
                    if let Some(fragment) = element.template_contents {
                        if element.namespace != Namespace::Html || element.local_name != "template"
                        {
                            return Err(DomError::CorruptTree);
                        }
                        let fragment_node = self.record(fragment).ok_or(DomError::CorruptTree)?;
                        if !matches!(fragment_node.data, NodeData::DocumentFragment)
                            || fragment_node.parent.is_some()
                        {
                            return Err(DomError::CorruptTree);
                        }
                        if !referenced_fragments.insert(fragment) {
                            return Err(DomError::CorruptTree);
                        }
                    }
                }
                _ => {}
            }
        }

        Ok(())
    }
}

pub(crate) fn text_content_of(document: &Document, node: NodeId) -> Option<String> {
    let record = document.record(node)?;
    match &record.data {
        NodeData::Document | NodeData::Doctype(_) => None,
        NodeData::Text(text) | NodeData::Comment(text) => Some(text.clone()),
        NodeData::ProcessingInstruction(pi) => Some(pi.data().to_string()),
        NodeData::Element(_) | NodeData::DocumentFragment => {
            let mut output = String::new();
            let mut stack: Vec<NodeId> = document.children(node).collect();
            stack.reverse();
            while let Some(id) = stack.pop() {
                let Some(current) = document.record(id) else {
                    continue;
                };
                match &current.data {
                    NodeData::Text(text) => output.push_str(text),
                    NodeData::Element(_) | NodeData::DocumentFragment => {
                        let mut children: Vec<NodeId> = document.children(id).collect();
                        children.reverse();
                        stack.extend(children);
                    }
                    _ => {}
                }
            }
            Some(output)
        }
    }
}

fn is_container(data: &NodeData) -> bool {
    matches!(
        data,
        NodeData::Document | NodeData::DocumentFragment | NodeData::Element(_)
    )
}

fn is_name_start_char(ch: char) -> bool {
    ch == ':' || ch == '_' || ch.is_alphabetic()
}

fn is_name_char(ch: char) -> bool {
    is_name_start_char(ch) || ch.is_ascii_digit() || matches!(ch, '-' | '.' | '\u{00B7}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_pack_document_id_and_index_into_node_id() {
        assert_eq!(std::mem::size_of::<NodeId>(), 8);
        assert_eq!(std::mem::size_of::<Option<NodeId>>(), 8);
    }

    #[test]
    fn should_reject_a_handle_from_another_document() {
        let mut first = Document::new();
        let mut second = Document::new();
        let node = first
            .create_element(Namespace::Html, "div", Vec::new())
            .expect("create element");
        assert_eq!(second.get_attribute(node, "id"), Err(DomError::ForeignNode));
        assert_eq!(second.parent(node), None);
        assert!(second.node(node).is_none());
        assert_eq!(
            second.append_child(second.root(), node),
            Err(DomError::ForeignNode)
        );
        let other = second
            .create_element(Namespace::Html, "span", Vec::new())
            .expect("create element");
        assert_eq!(second.append_child(other, node), Err(DomError::ForeignNode));
    }
}
