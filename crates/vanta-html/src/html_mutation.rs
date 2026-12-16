use std::fmt;

use vanta_dom::{Document, DomError, Namespace, NodeId, NodeType};

use crate::errors::{ParseError, ParseOptions};
use crate::fragment::{FragmentContext, parse_fragment_with_options};
use crate::serializer::{serialize_children_checked, serialize_node_checked};

/// Diagnostics returned by an HTML mutation operation that changed the DOM.
#[derive(Debug, Clone)]
pub struct MutationDiagnostics {
    /// Retained parse diagnostics in discovery order.
    pub errors: Vec<ParseError>,
    /// Number of diagnostics discarded after the error cap.
    pub dropped_errors: u64,
}

impl MutationDiagnostics {
    /// Returns true when parsing completed without a fatal error.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self.errors.iter().any(|error| error.code.is_fatal())
    }

    /// Returns true when a fatal diagnostic was recorded.
    #[must_use]
    pub fn has_fatal_error(&self) -> bool {
        !self.is_complete()
    }
}

/// Error from an `innerHTML` or `outerHTML` setter.
#[derive(Debug, Clone)]
pub enum HtmlMutationError {
    /// A DOM check failed. The DOM was not changed.
    Dom(DomError),
    /// Fragment parsing hit a fatal error (for example the node limit). The
    /// diagnostics are returned and the target DOM was not changed.
    ParseFailure {
        /// Retained parse diagnostics.
        errors: Vec<ParseError>,
        /// Dropped diagnostic count.
        dropped_errors: u64,
    },
}

impl From<DomError> for HtmlMutationError {
    fn from(error: DomError) -> Self {
        Self::Dom(error)
    }
}

impl fmt::Display for HtmlMutationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dom(error) => write!(f, "{error}"),
            Self::ParseFailure { errors, .. } => {
                write!(
                    f,
                    "fragment parsing failed with {} diagnostic(s)",
                    errors.len()
                )
            }
        }
    }
}

impl std::error::Error for HtmlMutationError {}

/// Returns the `innerHTML` of an element. For an HTML template element this
/// serializes the template contents fragment.
pub fn inner_html(document: &Document, element: NodeId) -> Result<String, DomError> {
    let target = inner_target(document, element)?;
    serialize_children_checked(document, target)
}

/// Returns the `outerHTML` of an element.
pub fn outer_html(document: &Document, element: NodeId) -> Result<String, DomError> {
    let _ = document.attribute_names(element)?;
    serialize_node_checked(document, element)
}

/// Parses `html` in the context of `element` and replaces the children of
/// `element` (or its template contents for an HTML template element).
///
/// Recoverable parse errors are returned in [`MutationDiagnostics`]. Fatal
/// parse errors and DOM failures leave the target document unchanged.
pub fn set_inner_html(
    document: &mut Document,
    element: NodeId,
    html: &str,
    options: ParseOptions,
) -> Result<MutationDiagnostics, HtmlMutationError> {
    // Validate ownership and element kind before doing any work.
    let _ = document.attribute_names(element)?;
    let context = FragmentContext::from_element(document, element)?;
    let result = parse_fragment_with_options(html, &context, options);
    if !result.is_complete() {
        return Err(HtmlMutationError::ParseFailure {
            errors: result.errors,
            dropped_errors: result.dropped_errors,
        });
    }
    let target = inner_target(document, element)?;
    let staging = document.create_fragment()?;
    let source_children: Vec<NodeId> = result.document.children(result.fragment).collect();
    for child in source_children {
        let imported = document.import_node(&result.document, child)?;
        document.append_child(staging, imported)?;
    }
    let new_children: Vec<NodeId> = document.children(staging).collect();

    let old_children: Vec<NodeId> = document.children(target).collect();
    for old in old_children {
        document.remove_child(target, old)?;
    }
    for child in new_children {
        document.append_child(target, child)?;
    }
    Ok(MutationDiagnostics {
        errors: result.errors,
        dropped_errors: result.dropped_errors,
    })
}

/// Parses `html` in the context of the parent element and replaces `element`
/// with the resulting nodes.
///
/// Setting `outerHTML` on a node with no parent, or whose parent is the
/// Document, fails with `NoModificationAllowed`. Fatal parse errors and DOM
/// failures leave the target document unchanged.
pub fn set_outer_html(
    document: &mut Document,
    element: NodeId,
    html: &str,
    options: ParseOptions,
) -> Result<MutationDiagnostics, HtmlMutationError> {
    let _ = document.attribute_names(element)?;
    let parent = document
        .parent(element)
        .ok_or(DomError::NoModificationAllowed)?;
    let parent_node = document.node(parent).ok_or(DomError::CorruptTree)?;
    if parent_node.node_type() == NodeType::Document {
        return Err(HtmlMutationError::Dom(DomError::NoModificationAllowed));
    }
    let context = if parent_node.node_type() == NodeType::Element {
        FragmentContext::from_element(document, parent)?
    } else {
        FragmentContext::html("body").with_quirks_mode(document.quirks_mode())
    };
    let result = parse_fragment_with_options(html, &context, options);
    if !result.is_complete() {
        return Err(HtmlMutationError::ParseFailure {
            errors: result.errors,
            dropped_errors: result.dropped_errors,
        });
    }

    let staging = document.create_fragment()?;
    let source_children: Vec<NodeId> = result.document.children(result.fragment).collect();
    for child in source_children {
        let imported = document.import_node(&result.document, child)?;
        document.append_child(staging, imported)?;
    }
    let new_children: Vec<NodeId> = document.children(staging).collect();
    for child in new_children {
        document.insert_before(parent, child, element)?;
    }
    document.remove_child(parent, element)?;
    Ok(MutationDiagnostics {
        errors: result.errors,
        dropped_errors: result.dropped_errors,
    })
}

fn inner_target(document: &Document, element: NodeId) -> Result<NodeId, DomError> {
    let _ = document.attribute_names(element)?;
    if document.is_element_named(element, Namespace::Html, "template") {
        document
            .template_contents(element)
            .ok_or(DomError::CorruptTree)
    } else {
        Ok(element)
    }
}

/// Convenience extension methods for document-level HTML operations.
pub trait HtmlDocumentExt {
    /// Returns an element's `innerHTML`.
    fn inner_html(&self, element: NodeId) -> Result<String, DomError>;
    /// Returns an element's `outerHTML`.
    fn outer_html(&self, element: NodeId) -> Result<String, DomError>;
    /// Sets an element's `innerHTML`.
    fn set_inner_html(
        &mut self,
        element: NodeId,
        html: &str,
        options: ParseOptions,
    ) -> Result<MutationDiagnostics, HtmlMutationError>;
    /// Sets an element's `outerHTML`.
    fn set_outer_html(
        &mut self,
        element: NodeId,
        html: &str,
        options: ParseOptions,
    ) -> Result<MutationDiagnostics, HtmlMutationError>;
}

impl HtmlDocumentExt for Document {
    fn inner_html(&self, element: NodeId) -> Result<String, DomError> {
        inner_html(self, element)
    }

    fn outer_html(&self, element: NodeId) -> Result<String, DomError> {
        outer_html(self, element)
    }

    fn set_inner_html(
        &mut self,
        element: NodeId,
        html: &str,
        options: ParseOptions,
    ) -> Result<MutationDiagnostics, HtmlMutationError> {
        set_inner_html(self, element, html, options)
    }

    fn set_outer_html(
        &mut self,
        element: NodeId,
        html: &str,
        options: ParseOptions,
    ) -> Result<MutationDiagnostics, HtmlMutationError> {
        set_outer_html(self, element, html, options)
    }
}
