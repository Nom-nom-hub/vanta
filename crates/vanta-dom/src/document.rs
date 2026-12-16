use std::collections::HashSet;

use crate::error::DomError;
use crate::iter::{Ancestors, Children};
use crate::node::{
    Attribute, Doctype, ElementData, Namespace, Node, NodeData, NodeId, ProcessingInstruction,
    QuirksMode,
};

/// An arena-backed DOM document.
///
/// All nodes belong to one document. Tree links are indexes into the arena,
/// which keeps nodes compact and avoids reference cycles. The document owns
/// its nodes for its whole lifetime; removing a node detaches it but does not
/// free its slot.
#[derive(Debug, Clone)]
pub struct Document {
    nodes: Vec<Node>,
    quirks_mode: QuirksMode,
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
        let mut nodes = Vec::with_capacity(8);
        nodes.push(Node::new(NodeData::Document));
        Self {
            nodes,
            quirks_mode: QuirksMode::NoQuirks,
        }
    }

    /// Creates an empty document with space reserved for `capacity` nodes.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        let mut nodes = Vec::with_capacity(capacity);
        nodes.push(Node::new(NodeData::Document));
        Self {
            nodes,
            quirks_mode: QuirksMode::NoQuirks,
        }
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
    pub const fn root(&self) -> NodeId {
        NodeId::ROOT
    }

    /// Returns the node for `id`, or `None` when the handle is out of range.
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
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

    fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(id.index())
    }

    fn alloc(&mut self, data: NodeData) -> Result<NodeId, DomError> {
        let index = self.nodes.len();
        let id = NodeId::from_index(index).ok_or(DomError::TooManyNodes)?;
        self.nodes.push(Node::new(data));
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
        match &self.node(id)?.data {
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
        match self.node(template) {
            Some(node) => match &node.data {
                NodeData::Element(element)
                    if element.namespace == Namespace::Html && element.local_name == "template" => {
                }
                _ => return Err(DomError::NotATemplateElement),
            },
            None => return Err(DomError::UnknownNode),
        }
        match self.node(fragment) {
            Some(node) if matches!(node.data, NodeData::DocumentFragment) => {
                if node.parent.is_some() {
                    return Err(DomError::TemplateFragmentAttached);
                }
            }
            Some(_) => return Err(DomError::HierarchyViolation),
            None => return Err(DomError::UnknownNode),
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
        if let Some(node) = self.node_mut(template)
            && let NodeData::Element(element) = &mut node.data
        {
            element.template_contents = Some(fragment);
        }
        Ok(())
    }

    /// Adds an attribute to an element when no attribute with that exact name
    /// exists. Returns `true` when the attribute was added, `false` when a
    /// duplicate was ignored.
    pub fn add_attribute(
        &mut self,
        element: NodeId,
        attribute: Attribute,
    ) -> Result<bool, DomError> {
        let node = self.node_mut(element).ok_or(DomError::UnknownNode)?;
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

    /// Appends `text` to an existing text node.
    pub fn append_text(&mut self, node: NodeId, text: &str) -> Result<(), DomError> {
        let node = self.node_mut(node).ok_or(DomError::UnknownNode)?;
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

    fn insert_node(
        &mut self,
        parent: NodeId,
        child: NodeId,
        reference: Option<NodeId>,
    ) -> Result<(), DomError> {
        let parent_node = self.node(parent).ok_or(DomError::UnknownNode)?;
        if !is_container(&parent_node.data) {
            return Err(DomError::NotAContainer);
        }
        let child_node = self.node(child).ok_or(DomError::UnknownNode)?;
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
            let reference_node = self.node(reference_id).ok_or(DomError::UnknownNode)?;
            if reference_node.parent != Some(parent) {
                return Err(DomError::ReferenceNotChild);
            }
            if reference_id == child {
                return Ok(());
            }
        }
        if parent_is_document && child_is_element {
            let existing_element = self
                .nodes
                .get(parent.index())
                .and_then(|node| node.first_child)
                .and_then(|mut current| {
                    loop {
                        let node = self.nodes.get(current.index())?;
                        if matches!(node.data, NodeData::Element(_)) {
                            break Some(current);
                        }
                        current = node.next_sibling?;
                    }
                });
            if let Some(existing) = existing_element
                && existing != child
            {
                return Err(DomError::DuplicateDocumentElement);
            }
        }

        if let Some(old_parent) = self.nodes[child.index()].parent {
            self.unlink_child(old_parent, child);
        }

        match reference {
            None => self.link_as_last_child(parent, child),
            Some(reference_id) => self.link_before(parent, child, reference_id),
        }
        Ok(())
    }

    fn is_ancestor_of(&self, ancestor: NodeId, node: NodeId) -> bool {
        let mut current = Some(node);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.nodes.get(id.index()).and_then(|item| item.parent);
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
        if self.node(parent).is_none() || self.node(child).is_none() {
            return Err(DomError::UnknownNode);
        }
        if self.nodes[child.index()].parent != Some(parent) {
            return Err(DomError::NotAChild);
        }
        self.unlink_child(parent, child);
        Ok(())
    }

    /// Detaches `node` from its parent, if it has one.
    pub fn remove_from_parent(&mut self, node: NodeId) -> Result<(), DomError> {
        if self.node(node).is_none() {
            return Err(DomError::UnknownNode);
        }
        if let Some(parent) = self.nodes[node.index()].parent {
            self.unlink_child(parent, node);
        }
        Ok(())
    }

    /// Creates a shallow clone of an element with the same namespace, name,
    /// and attributes. Template contents are not copied.
    pub fn shallow_clone_element(&mut self, node: NodeId) -> Result<NodeId, DomError> {
        let data = match self.element(node) {
            Some(element) => (
                element.namespace,
                element.local_name.clone(),
                element.attributes.clone(),
            ),
            None => {
                return Err(if self.node(node).is_some() {
                    DomError::NotAnElement
                } else {
                    DomError::UnknownNode
                });
            }
        };
        self.create_element(data.0, data.1, data.2)
    }

    /// Returns the parent of a node.
    #[must_use]
    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.node(node).and_then(|item| item.parent)
    }

    /// Returns the first child of a node.
    #[must_use]
    pub fn first_child(&self, node: NodeId) -> Option<NodeId> {
        self.node(node).and_then(|item| item.first_child)
    }

    /// Returns the last child of a node.
    #[must_use]
    pub fn last_child(&self, node: NodeId) -> Option<NodeId> {
        self.node(node).and_then(|item| item.last_child)
    }

    /// Returns the next sibling of a node.
    #[must_use]
    pub fn next_sibling(&self, node: NodeId) -> Option<NodeId> {
        self.node(node).and_then(|item| item.next_sibling)
    }

    /// Returns the previous sibling of a node.
    #[must_use]
    pub fn previous_sibling(&self, node: NodeId) -> Option<NodeId> {
        self.node(node).and_then(|item| item.previous_sibling)
    }

    /// Returns a read-only iterator over the children of `node`.
    #[must_use]
    pub fn children(&self, node: NodeId) -> Children<'_> {
        Children::new(self, self.first_child(node))
    }

    /// Returns a read-only iterator over the ancestors of `node`, nearest first.
    #[must_use]
    pub fn ancestors(&self, node: NodeId) -> Ancestors<'_> {
        Ancestors::new(self, self.parent(node))
    }

    /// Returns the document element (the first element child of the root).
    #[must_use]
    pub fn document_element(&self) -> Option<NodeId> {
        self.children(self.root()).find(|id| {
            matches!(
                self.node(*id).map(|node| &node.data),
                Some(NodeData::Element(_))
            )
        })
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
            let id = NodeId::from_index(index).ok_or(DomError::CorruptTree)?;
            if id == self.root() {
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
                let parent_node = self
                    .nodes
                    .get(parent.index())
                    .ok_or(DomError::CorruptTree)?;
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
                let child = self
                    .nodes
                    .get(child_id.index())
                    .ok_or(DomError::CorruptTree)?;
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
                let last = self
                    .nodes
                    .get(last_id.index())
                    .ok_or(DomError::CorruptTree)?;
                if last.next_sibling.is_some() {
                    return Err(DomError::CorruptTree);
                }
            }
            if let Some(first_id) = node.first_child {
                let first = self
                    .nodes
                    .get(first_id.index())
                    .ok_or(DomError::CorruptTree)?;
                if first.previous_sibling.is_some() {
                    return Err(DomError::CorruptTree);
                }
            }

            match &node.data {
                NodeData::Document => {
                    let mut element_count = 0usize;
                    let mut child = node.first_child;
                    while let Some(child_id) = child {
                        let child_node = self
                            .nodes
                            .get(child_id.index())
                            .ok_or(DomError::CorruptTree)?;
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
                        let fragment_node = self
                            .nodes
                            .get(fragment.index())
                            .ok_or(DomError::CorruptTree)?;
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

        // Detached fragments and templates referenced by a detached template
        // are still validated by the loops above.
        Ok(())
    }
}

fn is_container(data: &NodeData) -> bool {
    matches!(
        data,
        NodeData::Document | NodeData::DocumentFragment | NodeData::Element(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_keep_node_id_option_compact_when_niche_optimized() {
        assert_eq!(std::mem::size_of::<NodeId>(), 4);
        assert_eq!(std::mem::size_of::<Option<NodeId>>(), 4);
    }
}
