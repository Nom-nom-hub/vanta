use vanta_dom::{Attribute, NodeId};

use crate::errors::ParseErrorCode;

use super::{BuildResult, FormattingEntry, Scope, TreeBuilder};

#[derive(Debug, Clone, Copy)]
enum Bookmark {
    Index(usize),
    After(NodeId),
}

impl TreeBuilder {
    pub(super) fn afe_position(&self, element: NodeId) -> Option<usize> {
        self.afe
            .iter()
            .rposition(|entry| matches!(entry, FormattingEntry::Element(id) if *id == element))
    }

    pub(super) fn afe_contains(&self, element: NodeId) -> bool {
        self.afe_position(element).is_some()
    }

    pub(super) fn entry_in_open(&self, entry: FormattingEntry) -> bool {
        match entry {
            FormattingEntry::Marker => false,
            FormattingEntry::Element(id) => self.open.contains(&id),
        }
    }

    pub(super) fn push_active_formatting(&mut self, element: NodeId) {
        let marker_index = self
            .afe
            .iter()
            .rposition(|entry| *entry == FormattingEntry::Marker);
        let start = marker_index.map_or(0, |index| index + 1);
        let matching: Vec<usize> = (start..self.afe.len())
            .filter(|index| match self.afe[*index] {
                FormattingEntry::Marker => false,
                FormattingEntry::Element(existing) => {
                    self.formatting_elements_match(existing, element)
                }
            })
            .collect();
        if matching.len() >= 3 {
            // Noah's Ark clause: at most three matching formatting elements
            // survive after the last marker.
            self.report_current(ParseErrorCode::MisnestedFormatting);
            let remove_index = matching[0];
            self.afe.remove(remove_index);
        }
        self.afe.push(FormattingEntry::Element(element));
    }

    fn formatting_elements_match(&self, left: NodeId, right: NodeId) -> bool {
        let (Some(a), Some(b)) = (self.doc.element(left), self.doc.element(right)) else {
            return false;
        };
        a.namespace() == b.namespace()
            && a.local_name() == b.local_name()
            && attributes_match(a.attributes(), b.attributes())
    }

    pub(super) fn insert_marker(&mut self) {
        self.afe.push(FormattingEntry::Marker);
    }

    pub(super) fn clear_afe_to_marker(&mut self) {
        while let Some(entry) = self.afe.pop() {
            if entry == FormattingEntry::Marker {
                break;
            }
        }
    }

    pub(super) fn afe_has_after_marker(&self, name: &str) -> bool {
        let marker_index = self
            .afe
            .iter()
            .rposition(|entry| *entry == FormattingEntry::Marker);
        let start = marker_index.map_or(0, |index| index + 1);
        self.afe[start..]
            .iter()
            .any(|entry| matches!(entry, FormattingEntry::Element(id) if self.is_html(*id, name)))
    }

    pub(super) fn reconstruct_active_formatting(&mut self) -> BuildResult<()> {
        if self.afe.is_empty() {
            return Ok(());
        }
        let last = *self.afe.last().unwrap_or(&FormattingEntry::Marker);
        if last == FormattingEntry::Marker || self.entry_in_open(last) {
            return Ok(());
        }

        let len = self.afe.len();
        let mut index = len - 1;
        let mut found_stop = false;
        loop {
            if index == 0 {
                break;
            }
            let previous = self.afe[index - 1];
            if previous == FormattingEntry::Marker || self.entry_in_open(previous) {
                index -= 1;
                found_stop = true;
                break;
            }
            index -= 1;
        }
        let mut create_index = if found_stop { index + 1 } else { index };
        while create_index < len {
            let entry = self.afe[create_index];
            match entry {
                FormattingEntry::Marker => {
                    create_index += 1;
                }
                FormattingEntry::Element(old_element) => {
                    let new_element = self.clone_element_shallow(old_element)?;
                    self.insert_node_at_appropriate_place(new_element, None)?;
                    self.open.push(new_element);
                    self.afe[create_index] = FormattingEntry::Element(new_element);
                    create_index += 1;
                }
            }
        }
        Ok(())
    }

    fn clone_element_shallow(&mut self, element: NodeId) -> BuildResult<NodeId> {
        let Some(data) = self.doc.element(element) else {
            return Err(super::BuildError::Dom);
        };
        let namespace = data.namespace();
        let name = data.local_name().to_string();
        let attributes: Vec<Attribute> = data.attributes().to_vec();
        self.create_element(namespace, name, attributes)
    }

    pub(super) fn element_in_scope(&self, element: NodeId) -> bool {
        for id in self.open.iter().rev() {
            if *id == element {
                return true;
            }
            if self.is_scope_boundary(*id, Scope::Default) {
                return false;
            }
        }
        false
    }

    /// Runs the adoption agency algorithm with `subject` as the end tag name.
    pub(super) fn adoption_agency(&mut self, subject: &str) -> BuildResult<()> {
        if let Some(current) = self.current_node()
            && self.is_html(current, subject)
            && !self.afe_contains(current)
        {
            self.open.pop();
            return Ok(());
        }

        let mut outer_counter = 0usize;
        loop {
            if outer_counter >= 8 {
                return Ok(());
            }
            outer_counter += 1;

            let marker_index = self
                .afe
                .iter()
                .rposition(|entry| *entry == FormattingEntry::Marker);
            let start = marker_index.map_or(0, |index| index + 1);
            let formatting_entry_index = (start..self.afe.len()).rev().find(|index| {
                matches!(
                    self.afe[*index],
                    FormattingEntry::Element(id) if self.is_html(id, subject)
                )
            });
            let Some(afe_index) = formatting_entry_index else {
                self.any_other_end_tag(subject);
                return Ok(());
            };
            let FormattingEntry::Element(formatting_element) = self.afe[afe_index] else {
                return Ok(());
            };

            let Some(fe_open_index) = self.open_position(formatting_element) else {
                self.report_current(ParseErrorCode::MisnestedFormatting);
                self.afe.remove(afe_index);
                return Ok(());
            };
            if !self.element_in_scope(formatting_element) {
                self.report_current(ParseErrorCode::MisnestedFormatting);
                return Ok(());
            }
            if self.current_node() != Some(formatting_element) {
                self.report_current(ParseErrorCode::MisnestedFormatting);
            }

            let furthest_index = (fe_open_index + 1..self.open.len())
                .find(|index| self.is_special(self.open[*index]));
            let Some(furthest_index) = furthest_index else {
                while let Some(popped) = self.pop() {
                    if popped == formatting_element {
                        break;
                    }
                }
                self.remove_afe_element(formatting_element);
                return Ok(());
            };
            let furthest_block = self.open[furthest_index];
            if fe_open_index == 0 {
                return Ok(());
            }
            let common_ancestor = self.open[fe_open_index - 1];

            let mut bookmark = Bookmark::Index(afe_index);
            let mut last_node = furthest_block;
            let mut node_index = furthest_index;
            let mut inner_counter = 0usize;

            loop {
                inner_counter += 1;
                if node_index == 0 {
                    break;
                }
                node_index -= 1;
                let node = self.open[node_index];
                if node == formatting_element {
                    break;
                }
                if inner_counter > 3
                    && let Some(position) = self.afe_position(node)
                {
                    self.remove_afe_entry(position, &mut bookmark);
                }
                if self.afe_position(node).is_none() {
                    self.open.remove(node_index);
                    continue;
                }

                let new_element = self.clone_element_shallow(node)?;
                if let Some(position) = self.afe_position(node) {
                    self.afe[position] = FormattingEntry::Element(new_element);
                }
                self.open[node_index] = new_element;
                if last_node == furthest_block {
                    bookmark = Bookmark::After(new_element);
                }
                self.doc
                    .append_child(new_element, last_node)
                    .map_err(Self::map_dom)?;
                last_node = new_element;
            }

            self.insert_node_at_appropriate_place(last_node, Some(common_ancestor))?;

            let new_element = self.clone_element_shallow(formatting_element)?;
            while let Some(child) = self.doc.first_child(furthest_block) {
                self.doc
                    .append_child(new_element, child)
                    .map_err(Self::map_dom)?;
            }
            self.doc
                .append_child(furthest_block, new_element)
                .map_err(Self::map_dom)?;

            self.remove_afe_entry_with_bookmark(formatting_element, &mut bookmark);
            match bookmark {
                Bookmark::Index(index) => {
                    let index = index.min(self.afe.len());
                    self.afe
                        .insert(index, FormattingEntry::Element(new_element));
                }
                Bookmark::After(anchor) => {
                    let index = self
                        .afe_position(anchor)
                        .map_or(self.afe.len(), |position| position + 1);
                    self.afe
                        .insert(index, FormattingEntry::Element(new_element));
                }
            }

            self.remove_from_open(formatting_element);
            let fb_position = self
                .open_position(furthest_block)
                .unwrap_or(self.open.len());
            let insert_at = (fb_position + 1).min(self.open.len());
            self.open.insert(insert_at, new_element);
        }
    }

    fn remove_afe_entry(&mut self, index: usize, bookmark: &mut Bookmark) {
        if let Bookmark::Index(bookmark_index) = bookmark
            && index < *bookmark_index
        {
            *bookmark_index -= 1;
        }
        self.afe.remove(index);
    }

    fn remove_afe_element(&mut self, element: NodeId) {
        if let Some(position) = self.afe_position(element) {
            self.afe.remove(position);
        }
    }

    fn remove_afe_entry_with_bookmark(&mut self, element: NodeId, bookmark: &mut Bookmark) {
        if let Some(position) = self.afe_position(element) {
            self.remove_afe_entry(position, bookmark);
        }
    }

    /// The "any other end tag" algorithm from the in-body insertion mode.
    pub(super) fn any_other_end_tag(&mut self, name: &str) {
        let mut index = self.open.len();
        while index > 0 {
            index -= 1;
            let node = self.open[index];
            if self.is_html(node, name) {
                self.generate_implied_end_tags(Some(name));
                if self.open.get(index) != Some(&node) {
                    // Implied end tags cannot pop the node itself, but guard
                    // against a malformed stack before truncating.
                    if let Some(position) = self.open_position(node) {
                        index = position;
                    } else {
                        return;
                    }
                }
                if self.current_node() != Some(node) {
                    self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                }
                self.open.truncate(index);
                return;
            }
            if self.is_special(node) {
                self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
                return;
            }
        }
    }
}

fn attributes_match(left: &[Attribute], right: &[Attribute]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter().all(|attribute| {
        right.iter().any(|other| {
            attribute.name() == other.name()
                && attribute.prefix() == other.prefix()
                && attribute.namespace() == other.namespace()
                && attribute.value() == other.value()
        })
    })
}
