mod body;
mod foreign;
mod formatting;
mod head;
mod tables;

use vanta_core::ByteSpan;
use vanta_dom::{Attribute, Doctype, Document, DomError, Namespace, NodeData, NodeId, QuirksMode};

use crate::errors::{DiagnosticSink, ParseError, ParseErrorCode, ParseOptions, ParseResult};
use crate::input::preprocess;
use crate::quirks::quirks_mode_for_doctype;
use crate::token::{DoctypeToken, TagToken, Token, TokenKind, TokenizerMode};
use crate::tokenizer::Tokenizer;

/// Fatal parser failures. Recoverable syntax errors are diagnostics instead.
#[derive(Debug)]
pub(crate) enum BuildError {
    NodeLimit,
    Dom,
}

type BuildResult<T> = Result<T, BuildError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InsertionMode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    AfterHead,
    InBody,
    Text,
    InTable,
    InTableText,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormattingEntry {
    Marker,
    Element(NodeId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Default,
    ListItem,
    Button,
    Table,
}

/// Tree builder state. It consumes tokens and builds a `vanta_dom::Document`.
pub(crate) struct TreeBuilder {
    pub(crate) doc: Document,
    pub(crate) sink: DiagnosticSink,
    pub(crate) open: Vec<NodeId>,
    pub(crate) afe: Vec<FormattingEntry>,
    pub(crate) mode: InsertionMode,
    pub(crate) original_mode: InsertionMode,
    pub(crate) template_modes: Vec<InsertionMode>,
    pub(crate) head: Option<NodeId>,
    pub(crate) form: Option<NodeId>,
    pub(crate) frameset_ok: bool,
    pub(crate) foster_parenting: bool,
    pub(crate) pending_table_text: String,
    pub(crate) pending_table_text_non_space: bool,
    pub(crate) ignore_next_lf: bool,
    pub(crate) scripting: bool,
    pub(crate) max_nodes: usize,
    pub(crate) stopped: bool,
    pub(crate) pending_tokenizer_mode: Option<TokenizerMode>,
    pub(crate) current_span: ByteSpan,
    pub(crate) fragment_context: Option<NodeId>,
    pub(crate) fragment_form: bool,
}

pub(crate) fn parse(input: &str, options: ParseOptions) -> ParseResult {
    let normalized = preprocess(input);
    let mut tokenizer = Tokenizer::new(&normalized);
    let mut builder = TreeBuilder::new(options);
    let mut tokenizer_errors = Vec::new();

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
                        builder.report(ParseErrorCode::DomInvariantViolation, span);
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

    let (errors, dropped_errors) = builder.sink.into_parts();
    ParseResult {
        document: builder.doc,
        errors,
        dropped_errors,
    }
}

impl TreeBuilder {
    pub(crate) fn new(options: ParseOptions) -> Self {
        let capacity = options.max_nodes.saturating_add(1).min(4096);
        Self {
            doc: Document::with_capacity(capacity),
            sink: DiagnosticSink::new(options.max_errors),
            open: Vec::with_capacity(32),
            afe: Vec::new(),
            mode: InsertionMode::Initial,
            original_mode: InsertionMode::Initial,
            template_modes: Vec::new(),
            head: None,
            form: None,
            frameset_ok: true,
            foster_parenting: false,
            pending_table_text: String::new(),
            pending_table_text_non_space: false,
            ignore_next_lf: false,
            scripting: options.scripting_enabled,
            max_nodes: options.max_nodes,
            stopped: false,
            pending_tokenizer_mode: None,
            current_span: ByteSpan::default(),
            fragment_context: None,
            fragment_form: false,
        }
    }

    pub(crate) fn new_fragment(
        options: ParseOptions,
        context: &crate::fragment::FragmentContext,
    ) -> BuildResult<Self> {
        let mut builder = Self::new(options);
        builder.doc.set_quirks_mode(context.quirks_mode());
        builder.fragment_form = context.form_ancestor();
        let root = builder
            .doc
            .create_element(Namespace::Html, "html", Vec::new())
            .map_err(Self::map_dom)?;
        builder
            .doc
            .append_child(builder.doc.root(), root)
            .map_err(Self::map_dom)?;
        let context_node = builder
            .doc
            .create_element(
                context.namespace(),
                context.local_name().to_string(),
                context.attributes().to_vec(),
            )
            .map_err(Self::map_dom)?;
        builder.fragment_context = Some(context_node);
        builder.open.push(root);
        if context.namespace() == Namespace::Html && context.local_name() == "template" {
            builder.template_modes.push(InsertionMode::InTemplate);
        }
        builder.reset_insertion_mode();
        Ok(builder)
    }

    pub(crate) fn prepare_token(&mut self, token: Token) -> Option<Token> {
        if !self.ignore_next_lf {
            return Some(token);
        }
        self.ignore_next_lf = false;
        if let TokenKind::Character(text) = &token.kind
            && let Some(rest) = text.strip_prefix('\n')
        {
            if rest.is_empty() {
                return None;
            }
            return Some(Token {
                kind: TokenKind::Character(rest.to_string()),
                span: ByteSpan::new(token.span.start().saturating_add(1), token.span.end()),
            });
        }
        Some(token)
    }

    pub(crate) fn record_fatal(&mut self, error: BuildError) {
        let code = match error {
            BuildError::NodeLimit => ParseErrorCode::NodeLimitExceeded,
            BuildError::Dom => ParseErrorCode::DomInvariantViolation,
        };
        self.report(code, self.current_span);
        self.stopped = true;
    }

    pub(crate) fn report(&mut self, code: ParseErrorCode, span: ByteSpan) {
        self.sink.push(ParseError::new(code, span));
    }

    pub(crate) fn map_dom(error: DomError) -> BuildError {
        match error {
            DomError::TooManyNodes => BuildError::NodeLimit,
            _ => BuildError::Dom,
        }
    }

    pub(crate) fn ensure_nodes(&self, count: usize) -> BuildResult<()> {
        let created = self.doc.len().saturating_sub(1);
        if created.saturating_add(count) > self.max_nodes {
            Err(BuildError::NodeLimit)
        } else {
            Ok(())
        }
    }

    pub(crate) fn create_element(
        &mut self,
        namespace: Namespace,
        name: impl Into<String>,
        attributes: Vec<Attribute>,
    ) -> BuildResult<NodeId> {
        self.ensure_nodes(1)?;
        self.doc
            .create_element(namespace, name, attributes)
            .map_err(Self::map_dom)
    }

    pub(crate) fn create_template_element(
        &mut self,
        attributes: Vec<Attribute>,
    ) -> BuildResult<NodeId> {
        self.ensure_nodes(2)?;
        self.doc
            .create_template(Namespace::Html, "template", attributes)
            .map_err(Self::map_dom)
    }

    pub(crate) fn create_text(&mut self, text: String) -> BuildResult<NodeId> {
        self.ensure_nodes(1)?;
        self.doc.create_text(text).map_err(Self::map_dom)
    }

    pub(crate) fn create_comment(&mut self, data: String) -> BuildResult<NodeId> {
        self.ensure_nodes(1)?;
        self.doc.create_comment(data).map_err(Self::map_dom)
    }

    pub(crate) fn create_processing_instruction(
        &mut self,
        target: String,
        data: String,
    ) -> BuildResult<NodeId> {
        self.ensure_nodes(1)?;
        self.doc
            .create_processing_instruction(target, data)
            .map_err(Self::map_dom)
    }

    pub(crate) fn create_doctype(&mut self, doctype: Doctype) -> BuildResult<NodeId> {
        self.ensure_nodes(1)?;
        self.doc.create_doctype(doctype).map_err(Self::map_dom)
    }

    // ---- Dispatcher ----

    pub(crate) fn dispatch(&mut self, token: Token) -> BuildResult<Option<Token>> {
        if !self.uses_html_rules(&token) {
            return self.process_foreign(token);
        }
        self.dispatch_by_mode(token)
    }

    /// Dispatches to the current insertion mode without foreign-content
    /// routing. Used by the foreign-content rules when a token must be
    /// processed according to HTML rules.
    pub(crate) fn dispatch_by_mode(&mut self, token: Token) -> BuildResult<Option<Token>> {
        let mode = self.mode;
        match mode {
            InsertionMode::Initial => self.mode_initial(token),
            InsertionMode::BeforeHtml => self.mode_before_html(token),
            InsertionMode::BeforeHead => self.mode_before_head(token),
            InsertionMode::InHead => self.mode_in_head(token),
            InsertionMode::InHeadNoscript => self.mode_in_head_noscript(token),
            InsertionMode::AfterHead => self.mode_after_head(token),
            InsertionMode::InBody => self.mode_in_body(token),
            InsertionMode::Text => self.mode_text(token),
            InsertionMode::InTable => self.mode_in_table(token),
            InsertionMode::InTableText => self.mode_in_table_text(token),
            InsertionMode::InCaption => self.mode_in_caption(token),
            InsertionMode::InColumnGroup => self.mode_in_column_group(token),
            InsertionMode::InTableBody => self.mode_in_table_body(token),
            InsertionMode::InRow => self.mode_in_row(token),
            InsertionMode::InCell => self.mode_in_cell(token),
            InsertionMode::InTemplate => self.mode_in_template(token),
            InsertionMode::AfterBody => self.mode_after_body(token),
            InsertionMode::InFrameset => self.mode_in_frameset(token),
            InsertionMode::AfterFrameset => self.mode_after_frameset(token),
            InsertionMode::AfterAfterBody => self.mode_after_after_body(token),
            InsertionMode::AfterAfterFrameset => self.mode_after_after_frameset(token),
        }
    }

    fn uses_html_rules(&self, token: &Token) -> bool {
        let Some(current) = self.adjusted_current_node() else {
            return true;
        };
        if self.is_html_namespace(current) {
            return true;
        }
        if matches!(token.kind, TokenKind::Eof) {
            return true;
        }
        match &token.kind {
            TokenKind::Character(_) => {
                self.is_mathml_text_integration_point(current)
                    || self.is_html_integration_point(current)
            }
            TokenKind::StartTag(tag) => {
                let annotation_xml_svg = tag.name == "svg"
                    && self.doc.element(current).is_some_and(|element| {
                        element.namespace() == Namespace::MathMl
                            && element.local_name() == "annotation-xml"
                    });
                if annotation_xml_svg {
                    true
                } else if self.is_mathml_text_integration_point(current) {
                    tag.name != "mglyph" && tag.name != "malignmark"
                } else {
                    self.is_html_integration_point(current)
                }
            }
            _ => false,
        }
    }

    // ---- Basic node / stack queries ----

    pub(crate) fn current_node(&self) -> Option<NodeId> {
        self.open.last().copied()
    }

    pub(crate) fn adjusted_current_node(&self) -> Option<NodeId> {
        if self.open.len() == 1
            && let Some(context) = self.fragment_context
        {
            return Some(context);
        }
        self.current_node()
    }

    pub(crate) fn is_html_namespace(&self, id: NodeId) -> bool {
        self.doc
            .element(id)
            .is_some_and(|element| element.namespace() == Namespace::Html)
    }

    pub(crate) fn namespace_of(&self, id: NodeId) -> Option<Namespace> {
        self.doc.element(id).map(|element| element.namespace())
    }

    pub(crate) fn is_html(&self, id: NodeId, name: &str) -> bool {
        self.doc.is_element_named(id, Namespace::Html, name)
    }

    pub(crate) fn is_mathml_text_integration_point(&self, id: NodeId) -> bool {
        self.doc.element(id).is_some_and(|element| {
            element.namespace() == Namespace::MathMl
                && matches!(element.local_name(), "mi" | "mo" | "mn" | "ms" | "mtext")
        })
    }

    pub(crate) fn is_html_integration_point(&self, id: NodeId) -> bool {
        let Some(element) = self.doc.element(id) else {
            return false;
        };
        match element.namespace() {
            Namespace::MathMl => {
                element.local_name() == "annotation-xml"
                    && element.attribute("encoding").is_some_and(|encoding| {
                        encoding.eq_ignore_ascii_case("text/html")
                            || encoding.eq_ignore_ascii_case("application/xhtml+xml")
                    })
            }
            Namespace::Svg => {
                matches!(element.local_name(), "foreignObject" | "desc" | "title")
            }
            Namespace::Html => false,
        }
    }

    pub(crate) fn is_special(&self, id: NodeId) -> bool {
        let Some(element) = self.doc.element(id) else {
            return false;
        };
        match element.namespace() {
            Namespace::Html => matches!(
                element.local_name(),
                "address"
                    | "applet"
                    | "area"
                    | "article"
                    | "aside"
                    | "base"
                    | "basefont"
                    | "bgsound"
                    | "blockquote"
                    | "body"
                    | "br"
                    | "button"
                    | "caption"
                    | "center"
                    | "col"
                    | "colgroup"
                    | "dd"
                    | "details"
                    | "dir"
                    | "div"
                    | "dl"
                    | "dt"
                    | "embed"
                    | "fieldset"
                    | "figcaption"
                    | "figure"
                    | "footer"
                    | "form"
                    | "frame"
                    | "frameset"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "head"
                    | "header"
                    | "hgroup"
                    | "hr"
                    | "html"
                    | "iframe"
                    | "img"
                    | "input"
                    | "keygen"
                    | "li"
                    | "link"
                    | "listing"
                    | "main"
                    | "marquee"
                    | "menu"
                    | "meta"
                    | "nav"
                    | "noembed"
                    | "noframes"
                    | "noscript"
                    | "object"
                    | "ol"
                    | "p"
                    | "param"
                    | "plaintext"
                    | "pre"
                    | "script"
                    | "search"
                    | "section"
                    | "select"
                    | "source"
                    | "style"
                    | "summary"
                    | "table"
                    | "tbody"
                    | "td"
                    | "template"
                    | "textarea"
                    | "tfoot"
                    | "th"
                    | "thead"
                    | "title"
                    | "tr"
                    | "track"
                    | "ul"
                    | "wbr"
                    | "xmp"
            ),
            Namespace::MathMl => matches!(
                element.local_name(),
                "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"
            ),
            Namespace::Svg => {
                matches!(element.local_name(), "foreignObject" | "desc" | "title")
            }
        }
    }

    pub(crate) fn has_open_html(&self, name: &str) -> bool {
        self.open.iter().any(|id| self.is_html(*id, name))
    }

    pub(crate) fn open_position(&self, id: NodeId) -> Option<usize> {
        self.open.iter().rposition(|open| *open == id)
    }

    pub(crate) fn remove_from_open(&mut self, id: NodeId) -> bool {
        if let Some(position) = self.open_position(id) {
            self.open.remove(position);
            true
        } else {
            false
        }
    }

    pub(crate) fn pop(&mut self) -> Option<NodeId> {
        self.open.pop()
    }

    pub(crate) fn pop_until_html(&mut self, name: &str) {
        while let Some(id) = self.pop() {
            if self.is_html(id, name) {
                break;
            }
        }
    }

    pub(crate) fn pop_until_one_of(&mut self, names: &[&str]) {
        while let Some(id) = self.pop() {
            if names.iter().any(|name| self.is_html(id, name)) {
                break;
            }
        }
    }

    pub(crate) fn current_is(&self, name: &str) -> bool {
        self.current_node().is_some_and(|id| self.is_html(id, name))
    }

    pub(crate) fn has_template_on_stack(&self) -> bool {
        self.has_open_html("template") || !self.template_modes.is_empty()
    }

    pub(crate) fn has_open_template(&self) -> bool {
        self.has_open_html("template")
    }

    pub(crate) fn has_form_pointer(&self) -> bool {
        self.form.is_some() || self.fragment_form
    }

    pub(crate) fn is_scope_boundary(&self, id: NodeId, scope: Scope) -> bool {
        if scope == Scope::Table {
            return self.is_html(id, "html")
                || self.is_html(id, "table")
                || self.is_html(id, "template");
        }
        let Some(element) = self.doc.element(id) else {
            return false;
        };
        match element.namespace() {
            Namespace::Html => {
                matches!(
                    element.local_name(),
                    "applet"
                        | "caption"
                        | "html"
                        | "table"
                        | "td"
                        | "th"
                        | "marquee"
                        | "object"
                        | "select"
                        | "template"
                ) || (scope == Scope::ListItem && matches!(element.local_name(), "ol" | "ul"))
                    || (scope == Scope::Button && element.local_name() == "button")
            }
            Namespace::MathMl => matches!(
                element.local_name(),
                "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"
            ),
            Namespace::Svg => {
                matches!(element.local_name(), "foreignObject" | "desc" | "title")
            }
        }
    }

    pub(crate) fn has_in_scope(&self, name: &str, scope: Scope) -> bool {
        for id in self.open.iter().rev() {
            if self.is_html(*id, name) {
                return true;
            }
            if self.is_scope_boundary(*id, scope) {
                return false;
            }
        }
        false
    }

    pub(crate) fn has_any_in_scope(&self, names: &[&str], scope: Scope) -> bool {
        for id in self.open.iter().rev() {
            if names.iter().any(|name| self.is_html(*id, name)) {
                return true;
            }
            if self.is_scope_boundary(*id, scope) {
                return false;
            }
        }
        false
    }

    pub(crate) fn generate_implied_end_tags(&mut self, except: Option<&str>) {
        while let Some(current) = self.current_node() {
            let Some(element) = self.doc.element(current) else {
                break;
            };
            if element.namespace() != Namespace::Html {
                break;
            }
            let name = element.local_name();
            let implied = matches!(
                name,
                "dd" | "dt" | "li" | "optgroup" | "option" | "p" | "rb" | "rp" | "rt" | "rtc"
            );
            if !implied || except == Some(name) {
                break;
            }
            self.open.pop();
        }
    }

    pub(crate) fn generate_implied_end_tags_thoroughly(&mut self) {
        while let Some(current) = self.current_node() {
            let Some(element) = self.doc.element(current) else {
                break;
            };
            if element.namespace() != Namespace::Html {
                break;
            }
            let implied = matches!(
                element.local_name(),
                "caption"
                    | "colgroup"
                    | "dd"
                    | "dt"
                    | "li"
                    | "optgroup"
                    | "option"
                    | "p"
                    | "rb"
                    | "rp"
                    | "rt"
                    | "rtc"
                    | "tbody"
                    | "td"
                    | "tfoot"
                    | "th"
                    | "thead"
                    | "tr"
            );
            if !implied {
                break;
            }
            self.open.pop();
        }
    }

    pub(crate) fn close_p_element(&mut self) {
        self.generate_implied_end_tags(Some("p"));
        if !self.current_is("p") {
            self.report_current(ParseErrorCode::UnexpectedEndTagInBody);
        }
        self.pop_until_html("p");
    }

    pub(crate) fn clear_stack_back_to_table_context(&mut self) {
        while let Some(current) = self.current_node() {
            if self.is_html(current, "table")
                || self.is_html(current, "template")
                || self.is_html(current, "html")
            {
                break;
            }
            self.open.pop();
        }
    }

    pub(crate) fn clear_stack_back_to_table_body_context(&mut self) {
        while let Some(current) = self.current_node() {
            if self.is_html(current, "tbody")
                || self.is_html(current, "tfoot")
                || self.is_html(current, "thead")
                || self.is_html(current, "template")
                || self.is_html(current, "html")
            {
                break;
            }
            self.open.pop();
        }
    }

    pub(crate) fn clear_stack_back_to_table_row_context(&mut self) {
        while let Some(current) = self.current_node() {
            if self.is_html(current, "tr")
                || self.is_html(current, "template")
                || self.is_html(current, "html")
            {
                break;
            }
            self.open.pop();
        }
    }

    pub(crate) fn report_current(&mut self, code: ParseErrorCode) {
        let span = self.current_span;
        self.report(code, span);
    }

    pub(crate) fn reset_insertion_mode(&mut self) {
        if self.open.is_empty() {
            self.mode = InsertionMode::InBody;
            return;
        }
        let mut last = false;
        let mut index = self.open.len() - 1;
        // In the fragment case index 0 is replaced by the context element.
        loop {
            if index == 0 {
                last = true;
            }
            let node = if index == 0
                && let Some(context) = self.fragment_context
            {
                context
            } else {
                self.open[index]
            };
            self.mode = if (self.is_html(node, "td") || self.is_html(node, "th")) && !last {
                InsertionMode::InCell
            } else if self.is_html(node, "tr") {
                InsertionMode::InRow
            } else if self.is_html(node, "tbody")
                || self.is_html(node, "thead")
                || self.is_html(node, "tfoot")
            {
                InsertionMode::InTableBody
            } else if self.is_html(node, "caption") {
                InsertionMode::InCaption
            } else if self.is_html(node, "colgroup") {
                InsertionMode::InColumnGroup
            } else if self.is_html(node, "table") {
                InsertionMode::InTable
            } else if self.is_html(node, "template") {
                self.template_modes
                    .last()
                    .copied()
                    .unwrap_or(InsertionMode::InTemplate)
            } else if self.is_html(node, "head") && !last {
                InsertionMode::InHead
            } else if self.is_html(node, "body") {
                InsertionMode::InBody
            } else if self.is_html(node, "frameset") {
                InsertionMode::InFrameset
            } else if self.is_html(node, "html") {
                if self.head.is_none() {
                    InsertionMode::BeforeHead
                } else {
                    InsertionMode::AfterHead
                }
            } else if last {
                InsertionMode::InBody
            } else {
                self.mode
            };
            if self.changed_mode_reset(node, last) || index == 0 {
                return;
            }
            index -= 1;
        }
    }

    fn changed_mode_reset(&self, node: NodeId, last: bool) -> bool {
        ((self.is_html(node, "td") || self.is_html(node, "th")) && !last)
            || self.is_html(node, "tr")
            || self.is_html(node, "tbody")
            || self.is_html(node, "thead")
            || self.is_html(node, "tfoot")
            || self.is_html(node, "caption")
            || self.is_html(node, "colgroup")
            || self.is_html(node, "table")
            || self.is_html(node, "template")
            || (self.is_html(node, "head") && !last)
            || self.is_html(node, "body")
            || self.is_html(node, "frameset")
            || self.is_html(node, "html")
            || last
    }

    // ---- Insertion ----

    pub(crate) fn appropriate_place(
        &self,
        override_target: Option<NodeId>,
    ) -> (NodeId, Option<NodeId>) {
        let Some(mut target) = override_target.or_else(|| self.current_node()) else {
            return (self.doc.root(), None);
        };
        let mut reference: Option<NodeId> = None;

        let target_is_table_ish = self.is_html(target, "table")
            || self.is_html(target, "tbody")
            || self.is_html(target, "tfoot")
            || self.is_html(target, "thead")
            || self.is_html(target, "tr");
        if self.foster_parenting && target_is_table_ish {
            let last_template_or_table = self
                .open
                .iter()
                .rev()
                .copied()
                .find(|id| self.is_html(*id, "template") || self.is_html(*id, "table"));
            match last_template_or_table {
                None => {
                    if let Some(first) = self.open.first().copied() {
                        target = first;
                    }
                }
                Some(last) if self.is_html(last, "template") => {
                    target = last;
                }
                Some(table) => {
                    if let Some(parent) = self.doc.parent(table) {
                        target = parent;
                        reference = Some(table);
                    } else if let Some(position) = self.open_position(table) {
                        if position > 0 {
                            target = self.open[position - 1];
                        } else if let Some(first) = self.open.first().copied() {
                            target = first;
                        }
                    }
                }
            }
        }

        if self.is_html(target, "template") {
            if let Some(contents) = self.doc.template_contents(target) {
                return (contents, None);
            }
        }
        (target, reference)
    }

    pub(crate) fn insert_node_at_appropriate_place(
        &mut self,
        node: NodeId,
        override_target: Option<NodeId>,
    ) -> BuildResult<()> {
        let (parent, reference) = self.appropriate_place(override_target);
        if let Some(old_parent) = self.doc.parent(node) {
            self.doc
                .remove_child(old_parent, node)
                .map_err(Self::map_dom)?;
        }
        match reference {
            Some(reference) => self
                .doc
                .insert_before(parent, node, reference)
                .map_err(Self::map_dom),
            None => self.doc.append_child(parent, node).map_err(Self::map_dom),
        }
    }

    pub(crate) fn insert_text(&mut self, text: &str) -> BuildResult<()> {
        if text.is_empty() {
            return Ok(());
        }
        let (parent, reference) = self.appropriate_place(None);
        let previous = match reference {
            Some(reference) => self.doc.previous_sibling(reference),
            None => self.doc.last_child(parent),
        };
        if let Some(previous) = previous
            && matches!(
                self.doc.node(previous).map(|node| node.data()),
                Some(NodeData::Text(_))
            )
        {
            return self.doc.append_text(previous, text).map_err(Self::map_dom);
        }
        let node = self.create_text(text.to_string())?;
        match reference {
            Some(reference) => self
                .doc
                .insert_before(parent, node, reference)
                .map_err(Self::map_dom),
            None => self.doc.append_child(parent, node).map_err(Self::map_dom),
        }
    }

    pub(crate) fn insert_comment(
        &mut self,
        data: String,
        override_target: Option<NodeId>,
    ) -> BuildResult<()> {
        let node = self.create_comment(data)?;
        let (parent, reference) = self.appropriate_place(override_target);
        match reference {
            Some(reference) => self
                .doc
                .insert_before(parent, node, reference)
                .map_err(Self::map_dom),
            None => self.doc.append_child(parent, node).map_err(Self::map_dom),
        }
    }

    pub(crate) fn insert_processing_instruction(
        &mut self,
        target: String,
        data: String,
        override_target: Option<NodeId>,
    ) -> BuildResult<()> {
        let node = self.create_processing_instruction(target, data)?;
        let (parent, reference) = self.appropriate_place(override_target);
        match reference {
            Some(reference) => self
                .doc
                .insert_before(parent, node, reference)
                .map_err(Self::map_dom),
            None => self.doc.append_child(parent, node).map_err(Self::map_dom),
        }
    }

    pub(crate) fn insert_element(
        &mut self,
        namespace: Namespace,
        name: impl Into<String>,
        attributes: Vec<Attribute>,
        override_target: Option<NodeId>,
    ) -> BuildResult<NodeId> {
        let node = self.create_element(namespace, name, attributes)?;
        let (parent, reference) = self.appropriate_place(override_target);
        match reference {
            Some(reference) => self
                .doc
                .insert_before(parent, node, reference)
                .map_err(Self::map_dom)?,
            None => self.doc.append_child(parent, node).map_err(Self::map_dom)?,
        }
        self.open.push(node);
        Ok(node)
    }

    pub(crate) fn insert_html_element(&mut self, token: &TagToken) -> BuildResult<NodeId> {
        self.insert_element(
            Namespace::Html,
            token.name.clone(),
            token.attributes.clone(),
            None,
        )
    }

    pub(crate) fn insert_html_element_override(
        &mut self,
        token: &TagToken,
        override_target: Option<NodeId>,
    ) -> BuildResult<NodeId> {
        self.insert_element(
            Namespace::Html,
            token.name.clone(),
            token.attributes.clone(),
            override_target,
        )
    }

    pub(crate) fn insert_implied_html(&mut self, name: &str) -> BuildResult<NodeId> {
        self.insert_element(Namespace::Html, name, Vec::new(), None)
    }

    pub(crate) fn insert_implied_html_override(
        &mut self,
        name: &str,
        override_target: Option<NodeId>,
    ) -> BuildResult<NodeId> {
        self.insert_element(Namespace::Html, name, Vec::new(), override_target)
    }

    pub(crate) fn insert_template(&mut self, token: &TagToken) -> BuildResult<NodeId> {
        let node = self.create_template_element(token.attributes.clone())?;
        let (parent, reference) = self.appropriate_place(None);
        match reference {
            Some(reference) => self
                .doc
                .insert_before(parent, node, reference)
                .map_err(Self::map_dom)?,
            None => self.doc.append_child(parent, node).map_err(Self::map_dom)?,
        }
        self.open.push(node);
        Ok(node)
    }

    pub(crate) fn merge_attributes(&mut self, element: NodeId, attributes: &[Attribute]) {
        for attribute in attributes {
            // Duplicate attributes on html/body are ignored, not parse errors.
            let _ = self.doc.add_attribute(element, attribute.clone());
        }
    }

    pub(crate) fn insert_doctype(&mut self, token: &DoctypeToken) -> BuildResult<()> {
        let doctype = Doctype::new(
            token.name.clone().unwrap_or_default(),
            token.public_id.clone(),
            token.system_id.clone(),
        );
        let node = self.create_doctype(doctype)?;
        self.doc
            .append_child(self.doc.root(), node)
            .map_err(Self::map_dom)
    }

    pub(crate) fn apply_doctype_quirks(&mut self, token: &DoctypeToken) -> QuirksMode {
        let mode = quirks_mode_for_doctype(token);
        self.doc.set_quirks_mode(mode);
        mode
    }

    pub(crate) fn start_text_mode(&mut self, tokenizer_mode: TokenizerMode) {
        self.original_mode = self.mode;
        self.mode = InsertionMode::Text;
        self.pending_tokenizer_mode = Some(tokenizer_mode);
    }

    pub(crate) fn generic_raw_text(
        &mut self,
        token: &TagToken,
        tokenizer_mode: TokenizerMode,
    ) -> BuildResult<()> {
        self.insert_html_element(token)?;
        self.start_text_mode(tokenizer_mode);
        Ok(())
    }

    pub(crate) fn take_leading_whitespace_rest(
        &self,
        token: Token,
    ) -> Option<(String, Option<Token>)> {
        let TokenKind::Character(text) = &token.kind else {
            return None;
        };
        let split = text
            .char_indices()
            .find(|(_, ch)| !is_html_whitespace(*ch))
            .map(|(index, _)| index)
            .unwrap_or(text.len());
        let (whitespace, rest) = text.split_at(split);
        let rest_token = if rest.is_empty() {
            None
        } else {
            Some(Token {
                kind: TokenKind::Character(rest.to_string()),
                span: ByteSpan::new(token.span.start().saturating_add(split), token.span.end()),
            })
        };
        Some((whitespace.to_string(), rest_token))
    }
}

pub(crate) fn is_html_whitespace(ch: char) -> bool {
    matches!(ch, '\t' | '\n' | '\u{0C}' | '\r' | ' ')
}

pub(crate) fn tag_attribute<'a>(tag: &'a TagToken, name: &str) -> Option<&'a str> {
    tag.attributes
        .iter()
        .find(|attr| attr.name() == name)
        .map(Attribute::value)
}
