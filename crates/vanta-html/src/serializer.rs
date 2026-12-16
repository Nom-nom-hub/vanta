use vanta_dom::{Document, DomError, Namespace, NodeData, NodeId};

/// HTML void elements in the HTML namespace.
const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input",
    "keygen", "link", "meta", "param", "source", "track", "wbr",
];

/// Elements whose text children are serialized literally.
const RAW_TEXT_ELEMENTS: &[&str] = &[
    "style",
    "script",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
    "noscript",
];

/// Serializes the children of the document root.
#[must_use]
pub fn serialize_document(document: &Document) -> String {
    serialize_node(document, document.root())
}

/// Serializes a node and fails when the handle is unknown or belongs to a
/// different document.
pub fn serialize_node_checked(document: &Document, node: NodeId) -> Result<String, DomError> {
    check_node(document, node)?;
    Ok(serialize_node(document, node))
}

/// Serializes the children of a node in order and fails when the handle is
/// unknown or belongs to a different document.
pub fn serialize_children_checked(document: &Document, node: NodeId) -> Result<String, DomError> {
    check_node(document, node)?;
    let mut output = String::new();
    for child in document.children(node) {
        output.push_str(&serialize_node(document, child));
    }
    Ok(output)
}

fn check_node(document: &Document, node: NodeId) -> Result<(), DomError> {
    if document.node(node).is_none() {
        return Err(if node.document_id() == document.document_id() {
            DomError::UnknownNode
        } else {
            DomError::ForeignNode
        });
    }
    Ok(())
}

/// Serializes a node and its descendants as HTML.
///
/// For a document or document fragment node, this serializes its children.
/// For an element, text, comment, or doctype node, this serializes the node
/// itself. An unknown `NodeId` returns an empty string.
///
/// Serialization follows the WHATWG HTML fragment serialization rules. It is
/// not a sanitizer and does not guarantee byte-identical round trips for
/// malformed input.
#[must_use]
pub fn serialize_node(document: &Document, node: NodeId) -> String {
    if document.node(node).is_none() {
        return String::new();
    }
    let mut output = String::new();
    let mut stack = vec![Work::Node(node)];
    while let Some(work) = stack.pop() {
        match work {
            Work::CloseTag(name) => {
                output.push_str("</");
                output.push_str(&name);
                output.push('>');
            }
            Work::Node(id) => {
                let Some(current) = document.node(id) else {
                    continue;
                };
                match current.data() {
                    NodeData::Document | NodeData::DocumentFragment => {
                        push_children(document, id, &mut stack);
                    }
                    NodeData::Doctype(doctype) => {
                        output.push_str("<!DOCTYPE ");
                        output.push_str(doctype.name());
                        output.push('>');
                    }
                    NodeData::Comment(data) => {
                        output.push_str("<!--");
                        output.push_str(data);
                        output.push_str("-->");
                    }
                    NodeData::ProcessingInstruction(pi) => {
                        output.push_str("<?");
                        output.push_str(pi.target());
                        output.push(' ');
                        output.push_str(pi.data());
                        output.push_str("?>");
                    }
                    NodeData::Text(data) => {
                        if is_raw_text_parent(document, id) {
                            output.push_str(data);
                        } else {
                            escape_text(data, &mut output);
                        }
                    }
                    NodeData::Element(element) => {
                        let name = element.local_name();
                        let is_html = element.namespace() == Namespace::Html;
                        output.push('<');
                        output.push_str(name);
                        for attribute in element.attributes() {
                            output.push(' ');
                            output.push_str(&attribute.qualified_name());
                            output.push_str("=\"");
                            escape_attribute(attribute.value(), &mut output);
                            output.push('"');
                        }
                        output.push('>');
                        if is_html && VOID_ELEMENTS.contains(&name) {
                            continue;
                        }
                        stack.push(Work::CloseTag(name.to_string()));
                        if is_html && name == "template" {
                            if let Some(contents) = element.template_contents() {
                                stack.push(Work::Node(contents));
                            }
                        } else {
                            push_children(document, id, &mut stack);
                        }
                    }
                }
            }
        }
    }
    output
}

enum Work {
    Node(NodeId),
    CloseTag(String),
}

fn push_children(document: &Document, node: NodeId, stack: &mut Vec<Work>) {
    let mut child = document.last_child(node);
    while let Some(id) = child {
        stack.push(Work::Node(id));
        child = document.previous_sibling(id);
    }
}

fn is_raw_text_parent(document: &Document, node: NodeId) -> bool {
    let Some(parent) = document.parent(node) else {
        return false;
    };
    let Some(element) = document.element(parent) else {
        return false;
    };
    // The serializer applies the raw-text rule by parent local name. The
    // parser's text-mode elements are HTML elements; `noscript` is included
    // so a scripting-enabled parse round-trips.
    RAW_TEXT_ELEMENTS.contains(&element.local_name())
}

fn escape_text(text: &str, output: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '\u{00A0}' => output.push_str("&nbsp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            _ => output.push(ch),
        }
    }
}

fn escape_attribute(value: &str, output: &mut String) {
    for ch in value.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '\u{00A0}' => output.push_str("&nbsp;"),
            '"' => output.push_str("&quot;"),
            _ => output.push(ch),
        }
    }
}
