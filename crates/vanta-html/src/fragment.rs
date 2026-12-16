use vanta_core::ByteSpan;
use vanta_dom::{Attribute, Document, DomError, Namespace, NodeId, QuirksMode};

use crate::errors::{ParseError, ParseErrorCode, ParseOptions};
use crate::input::preprocess;
use crate::token::{TokenKind, TokenizerMode};
use crate::tokenizer::Tokenizer;
use crate::tree_builder::TreeBuilder;

/// Context element information used by the HTML fragment parsing algorithm.
///
/// The context decides the tokenizer state (RCDATA for `title`/`textarea`,
/// RAWTEXT for `style`/`xmp`/`iframe`/`noembed`/`noframes`/`noscript`,
/// script data for `script`, plaintext for `plaintext`), the initial
/// insertion mode through `reset_insertion_mode`, foreign-content routing,
/// integration-point checks, the form element pointer, and quirks mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentContext {
    namespace: Namespace,
    local_name: String,
    attributes: Vec<Attribute>,
    quirks_mode: QuirksMode,
    form_ancestor: bool,
}

impl FragmentContext {
    /// Creates an HTML context element with no attributes.
    #[must_use]
    pub fn html(local_name: impl Into<String>) -> Self {
        Self::new(Namespace::Html, local_name)
    }

    /// Creates a context element in the given namespace with no attributes.
    #[must_use]
    pub fn new(namespace: Namespace, local_name: impl Into<String>) -> Self {
        Self {
            namespace,
            local_name: local_name.into(),
            attributes: Vec::new(),
            quirks_mode: QuirksMode::NoQuirks,
            form_ancestor: false,
        }
    }

    /// Builds a context from an element in an existing document, including
    /// its namespace, local name, attributes, document quirks mode, and
    /// nearest `form` ancestor (including the element itself).
    pub fn from_element(document: &Document, element: NodeId) -> Result<Self, DomError> {
        // Validate ownership and element kind with a checked operation.
        let _ = document.attribute_names(element)?;
        let data = document.element(element).ok_or(DomError::NotAnElement)?;
        let mut form_ancestor = false;
        let mut current = Some(element);
        while let Some(id) = current {
            if document.is_element_named(id, Namespace::Html, "form") {
                form_ancestor = true;
                break;
            }
            current = document.parent(id);
        }
        Ok(Self {
            namespace: data.namespace(),
            local_name: data.local_name().to_string(),
            attributes: data.attributes().to_vec(),
            quirks_mode: document.quirks_mode(),
            form_ancestor,
        })
    }

    /// Sets the context attributes.
    #[must_use]
    pub fn with_attributes(mut self, attributes: Vec<Attribute>) -> Self {
        self.attributes = attributes;
        self
    }

    /// Sets the context document quirks mode.
    #[must_use]
    pub fn with_quirks_mode(mut self, quirks_mode: QuirksMode) -> Self {
        self.quirks_mode = quirks_mode;
        self
    }

    /// Sets whether the context has a `form` ancestor.
    #[must_use]
    pub fn with_form_ancestor(mut self, form_ancestor: bool) -> Self {
        self.form_ancestor = form_ancestor;
        self
    }

    /// Returns the context element namespace.
    #[must_use]
    pub fn namespace(&self) -> Namespace {
        self.namespace
    }

    /// Returns the context element local name.
    #[must_use]
    pub fn local_name(&self) -> &str {
        &self.local_name
    }

    /// Returns the context element attributes.
    #[must_use]
    pub fn attributes(&self) -> &[Attribute] {
        &self.attributes
    }

    /// Returns the context quirks mode.
    #[must_use]
    pub fn quirks_mode(&self) -> QuirksMode {
        self.quirks_mode
    }

    /// Returns whether the context has a form ancestor.
    #[must_use]
    pub fn form_ancestor(&self) -> bool {
        self.form_ancestor
    }
}

/// Result of parsing an HTML fragment.
#[derive(Debug)]
pub struct FragmentParseResult {
    /// The temporary document that owns the fragment nodes.
    pub document: Document,
    /// A detached `DocumentFragment` containing the parsed children.
    pub fragment: NodeId,
    /// Retained diagnostics in discovery order.
    pub errors: Vec<ParseError>,
    /// Number of diagnostics discarded after `max_errors` was reached.
    pub dropped_errors: u64,
}

impl FragmentParseResult {
    /// Returns true when the parse finished without a fatal error.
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

/// Parses an HTML fragment with the given context element using default
/// options.
#[must_use]
pub fn parse_fragment(input: &str, context: &FragmentContext) -> FragmentParseResult {
    parse_fragment_with_options(input, context, ParseOptions::default())
}

/// Parses an HTML fragment with the given context element and explicit
/// options. The algorithm follows the WHATWG HTML fragment parsing steps and
/// the returned fragment holds the children of the synthetic root element.
#[must_use]
pub fn parse_fragment_with_options(
    input: &str,
    context: &FragmentContext,
    options: ParseOptions,
) -> FragmentParseResult {
    let normalized = preprocess(input);
    let mut tokenizer = Tokenizer::new(&normalized);
    tokenizer.set_mode(initial_tokenizer_mode(context, options.scripting_enabled));
    let mut tokenizer_errors = Vec::new();

    let mut builder = match TreeBuilder::new_fragment(options, context) {
        Ok(builder) => builder,
        Err(error) => {
            let mut builder = TreeBuilder::new(options);
            builder.current_span = ByteSpan::new(0, 0);
            builder.record_fatal(error);
            return finish_fragment(builder);
        }
    };

    'outer: loop {
        let allow_cdata = builder
            .adjusted_current_node()
            .is_some_and(|id| !builder.is_html_namespace(id));
        tokenizer.set_allow_cdata(allow_cdata);
        let token = tokenizer.next_token();
        tokenizer.drain_errors(&mut tokenizer_errors);
        builder.sink.extend_from(&mut tokenizer_errors);

        let mut current = builder.prepare_token(token);
        let mut guard = 0u32;
        while let Some(token) = current.take() {
            let span = token.span;
            builder.current_span = span;
            let was_eof = matches!(token.kind, TokenKind::Eof);
            match builder.dispatch(token) {
                Ok(None) => {
                    if let Some(mode) = builder.pending_tokenizer_mode.take() {
                        tokenizer.set_mode(mode);
                    }
                    if was_eof {
                        builder.stopped = true;
                        break 'outer;
                    }
                }
                Ok(Some(reprocessed)) => {
                    guard = guard.saturating_add(1);
                    if guard > 100_000 {
                        builder.report_current(ParseErrorCode::DomInvariantViolation);
                        builder.stopped = true;
                        break 'outer;
                    }
                    current = Some(reprocessed);
                }
                Err(error) => {
                    builder.record_fatal(error);
                    break 'outer;
                }
            }
        }
        if let Some(mode) = builder.pending_tokenizer_mode.take() {
            tokenizer.set_mode(mode);
        }
        if builder.stopped {
            break;
        }
    }

    finish_fragment(builder)
}

fn finish_fragment(mut builder: TreeBuilder) -> FragmentParseResult {
    let fragment = if let Some(root_html) = builder.doc.document_element() {
        match builder.doc.create_fragment() {
            Ok(fragment) => {
                while let Some(child) = builder.doc.first_child(root_html) {
                    if let Err(error) = builder.doc.remove_child(root_html, child) {
                        builder.record_fatal(TreeBuilder::map_dom(error));
                        break;
                    }
                    if let Err(error) = builder.doc.append_child(fragment, child) {
                        builder.record_fatal(TreeBuilder::map_dom(error));
                        break;
                    }
                }
                fragment
            }
            Err(error) => {
                builder.record_fatal(TreeBuilder::map_dom(error));
                builder.doc.root()
            }
        }
    } else {
        builder.doc.root()
    };
    let (errors, dropped_errors) = builder.sink.into_parts();
    FragmentParseResult {
        document: builder.doc,
        fragment,
        errors,
        dropped_errors,
    }
}

fn initial_tokenizer_mode(context: &FragmentContext, scripting_enabled: bool) -> TokenizerMode {
    if context.namespace() != Namespace::Html {
        return TokenizerMode::Data;
    }
    match context.local_name() {
        "title" | "textarea" => TokenizerMode::Rcdata,
        "style" | "xmp" | "iframe" | "noembed" | "noframes" => TokenizerMode::Rawtext,
        "noscript" if scripting_enabled => TokenizerMode::Rawtext,
        "script" => TokenizerMode::ScriptData,
        "plaintext" => TokenizerMode::Plaintext,
        _ => TokenizerMode::Data,
    }
}
