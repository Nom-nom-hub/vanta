use std::fmt;
use std::num::NonZeroU32;

/// A compact handle to a node owned by a [`crate::Document`].
///
/// The handle is a one-based index into the document arena. `Option<NodeId>`
/// has the same size as `u32` because the inner value is non-zero.
///
/// Handles are valid only with the document that created them. Passing a
/// handle from another document is a caller contract violation; callers must
/// validate handles before sharing them across documents.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(NonZeroU32);

impl NodeId {
    /// The root document node is always at index 0 (raw value 1).
    pub(crate) const ROOT: Self = Self(NonZeroU32::MIN);

    pub(crate) fn from_index(index: usize) -> Option<Self> {
        let raw = index.checked_add(1)?;
        let raw = u32::try_from(raw).ok()?;
        NonZeroU32::new(raw).map(Self)
    }

    pub(crate) fn index(self) -> usize {
        // The inner value is non-zero, so the subtraction cannot underflow.
        self.0.get() as usize - 1
    }

    /// Returns the one-based raw handle value.
    #[must_use]
    pub fn raw(self) -> u32 {
        self.0.get()
    }
}

impl fmt::Debug for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NodeId({})", self.0.get())
    }
}

/// The element namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Namespace {
    /// The HTML namespace.
    Html,
    /// The SVG namespace.
    Svg,
    /// The MathML namespace.
    MathMl,
}

impl Namespace {
    /// Returns the standard namespace string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Html => "http://www.w3.org/1999/xhtml",
            Self::Svg => "http://www.w3.org/2000/svg",
            Self::MathMl => "http://www.w3.org/1998/Math/MathML",
        }
    }
}

/// Namespaces for foreign-content attributes defined by HTML parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttributeNamespace {
    /// The XLink namespace.
    XLink,
    /// The XML namespace.
    Xml,
    /// The XMLNS namespace.
    XmlNs,
}

impl AttributeNamespace {
    /// Returns the namespace URI.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::XLink => "http://www.w3.org/1999/xlink",
            Self::Xml => "http://www.w3.org/XML/1998/namespace",
            Self::XmlNs => "http://www.w3.org/2000/xmlns/",
        }
    }
}

/// An element attribute. Names are stored as inserted; the HTML parser
/// lowercases HTML attribute names and applies foreign-content adjustments.
///
/// For a namespaced attribute (for example `xlink:href`), `name()` returns
/// the local name (`href`), `prefix()` returns the prefix (`xlink`), and
/// `namespace()` returns the namespace. [`Attribute::qualified_name`] returns
/// the serialized form with the prefix.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Attribute {
    name: String,
    prefix: Option<String>,
    namespace: Option<AttributeNamespace>,
    value: String,
}

impl Attribute {
    /// Creates an attribute with no namespace or prefix.
    #[must_use]
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            prefix: None,
            namespace: None,
            value: value.into(),
        }
    }

    /// Creates a namespaced attribute.
    #[must_use]
    pub fn namespaced(
        prefix: Option<impl Into<String>>,
        name: impl Into<String>,
        namespace: AttributeNamespace,
        value: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            prefix: prefix.map(Into::into),
            namespace: Some(namespace),
            value: value.into(),
        }
    }

    /// Returns the attribute local name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the namespace prefix, if any.
    #[must_use]
    pub fn prefix(&self) -> Option<&str> {
        self.prefix.as_deref()
    }

    /// Returns the attribute namespace, if any.
    #[must_use]
    pub fn namespace(&self) -> Option<AttributeNamespace> {
        self.namespace
    }

    /// Returns the qualified name (`prefix:local`) or the local name.
    #[must_use]
    pub fn qualified_name(&self) -> String {
        match &self.prefix {
            Some(prefix) => format!("{prefix}:{}", self.name),
            None => self.name.clone(),
        }
    }

    /// Returns the attribute value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

/// A doctype node's data.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Doctype {
    name: String,
    public_id: Option<String>,
    system_id: Option<String>,
}

impl Doctype {
    /// Creates a doctype. Missing identifiers are stored as `None`.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        public_id: Option<String>,
        system_id: Option<String>,
    ) -> Self {
        Self {
            name: name.into(),
            public_id,
            system_id,
        }
    }

    /// Returns the doctype name (empty when the source omitted it).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the public identifier, if present.
    #[must_use]
    pub fn public_id(&self) -> Option<&str> {
        self.public_id.as_deref()
    }

    /// Returns the system identifier, if present.
    #[must_use]
    pub fn system_id(&self) -> Option<&str> {
        self.system_id.as_deref()
    }
}

/// A processing instruction node's data.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProcessingInstruction {
    target: String,
    data: String,
}

impl ProcessingInstruction {
    /// Creates a processing instruction.
    #[must_use]
    pub fn new(target: impl Into<String>, data: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            data: data.into(),
        }
    }

    /// Returns the processing instruction target.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Returns the processing instruction data (empty when absent).
    #[must_use]
    pub fn data(&self) -> &str {
        &self.data
    }
}

/// The document's quirks mode, determined by the doctype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum QuirksMode {
    /// Standards mode.
    #[default]
    NoQuirks,
    /// Limited quirks (almost standards) mode.
    LimitedQuirks,
    /// Quirks mode.
    Quirks,
}

/// Element-specific node data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementData {
    pub(crate) namespace: Namespace,
    pub(crate) local_name: String,
    pub(crate) attributes: Vec<Attribute>,
    pub(crate) template_contents: Option<NodeId>,
}

impl ElementData {
    /// Returns the element namespace.
    #[must_use]
    pub fn namespace(&self) -> Namespace {
        self.namespace
    }

    /// Returns the element's local name as stored.
    #[must_use]
    pub fn local_name(&self) -> &str {
        &self.local_name
    }

    /// Returns attributes in insertion order.
    #[must_use]
    pub fn attributes(&self) -> &[Attribute] {
        &self.attributes
    }

    /// Returns the value of the first attribute with an exact name match.
    #[must_use]
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attr| attr.name == name)
            .map(|attr| attr.value.as_str())
    }

    /// Returns true when an attribute with an exact name match exists.
    #[must_use]
    pub fn has_attribute(&self, name: &str) -> bool {
        self.attributes.iter().any(|attr| attr.name == name)
    }

    /// Returns the template contents fragment for an HTML template element.
    #[must_use]
    pub fn template_contents(&self) -> Option<NodeId> {
        self.template_contents
    }
}

/// The payload of a DOM node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeData {
    /// The root document node.
    Document,
    /// A document fragment. Used for template contents.
    DocumentFragment,
    /// A doctype node.
    Doctype(Doctype),
    /// An element node.
    Element(ElementData),
    /// A text node.
    Text(String),
    /// A comment node.
    Comment(String),
    /// A processing instruction node.
    ProcessingInstruction(ProcessingInstruction),
}

/// A DOM node stored in the document arena.
#[derive(Debug, Clone)]
pub struct Node {
    pub(crate) parent: Option<NodeId>,
    pub(crate) first_child: Option<NodeId>,
    pub(crate) last_child: Option<NodeId>,
    pub(crate) previous_sibling: Option<NodeId>,
    pub(crate) next_sibling: Option<NodeId>,
    pub(crate) data: NodeData,
}

impl Node {
    pub(crate) fn new(data: NodeData) -> Self {
        Self {
            parent: None,
            first_child: None,
            last_child: None,
            previous_sibling: None,
            next_sibling: None,
            data,
        }
    }

    /// Returns the node payload.
    #[must_use]
    pub fn data(&self) -> &NodeData {
        &self.data
    }

    /// Returns the parent node, if any.
    #[must_use]
    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    /// Returns the first child, if any.
    #[must_use]
    pub fn first_child(&self) -> Option<NodeId> {
        self.first_child
    }

    /// Returns the last child, if any.
    #[must_use]
    pub fn last_child(&self) -> Option<NodeId> {
        self.last_child
    }

    /// Returns the previous sibling, if any.
    #[must_use]
    pub fn previous_sibling(&self) -> Option<NodeId> {
        self.previous_sibling
    }

    /// Returns the next sibling, if any.
    #[must_use]
    pub fn next_sibling(&self) -> Option<NodeId> {
        self.next_sibling
    }
}
