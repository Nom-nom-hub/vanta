use vanta::dom::{Attribute, Document, DomError, Namespace, NodeData, NodeId, QuirksMode};
use vanta::html::{
    FragmentContext, HtmlDocumentExt, HtmlMutationError, ParseErrorCode, ParseOptions, inner_html,
    outer_html, parse_fragment, serialize_node, serialize_node_checked, set_inner_html,
    set_outer_html,
};

fn fragment_serialized(input: &str, context: &FragmentContext) -> String {
    let result = parse_fragment(input, context);
    assert!(
        result.document.check_invariants().is_ok(),
        "invariants failed for fragment input {input:?} context {:?}",
        context
    );
    assert!(result.is_complete());
    serialize_node(&result.document, result.fragment)
}

fn parse_checked(input: &str) -> Document {
    let result = vanta::html::parse_document(input);
    assert!(result.document.check_invariants().is_ok());
    result.document
}

fn find_element(document: &Document, name: &str) -> NodeId {
    let mut stack: Vec<NodeId> = document.children(document.root()).collect();
    stack.reverse();
    while let Some(id) = stack.pop() {
        if document.is_element_named(id, Namespace::Html, name) {
            return id;
        }
        let mut children: Vec<NodeId> = document.children(id).collect();
        children.reverse();
        stack.extend(children);
    }
    panic!("element {name} not found");
}

fn first_child_element(result: &vanta::html::FragmentParseResult) -> NodeId {
    result
        .document
        .element_children(result.fragment)
        .next()
        .expect("an element child")
}

fn only_text(result: &vanta::html::FragmentParseResult) -> String {
    let children: Vec<NodeId> = result.document.children(result.fragment).collect();
    assert_eq!(children.len(), 1);
    match result.document.node(children[0]).unwrap().data() {
        NodeData::Text(data) => data.clone(),
        other => panic!("expected text, got {other:?}"),
    }
}

#[test]
fn should_choose_tokenizer_state_from_context_element() {
    let title = parse_fragment("<b>x</b>&amp;", &FragmentContext::html("title"));
    assert_eq!(only_text(&title), "<b>x</b>&");
    let textarea = parse_fragment("<b>x</b>&amp;", &FragmentContext::html("textarea"));
    assert_eq!(only_text(&textarea), "<b>x</b>&");
    let style = parse_fragment("<b>&amp;</b>", &FragmentContext::html("style"));
    assert_eq!(only_text(&style), "<b>&amp;</b>");
    let script = parse_fragment("<b>&amp;</b>", &FragmentContext::html("script"));
    assert_eq!(only_text(&script), "<b>&amp;</b>");
    let plaintext = parse_fragment("<b>x", &FragmentContext::html("plaintext"));
    assert_eq!(only_text(&plaintext), "<b>x");
    let div = parse_fragment("<p>a</p>", &FragmentContext::html("div"));
    assert_eq!(serialize_node(&div.document, div.fragment), "<p>a</p>");
    // Foreign namespaces use the data state even for local names that would
    // be RCDATA in HTML (an SVG `title` context parses markup, not text).
    let svg_title = parse_fragment(
        "<circle></circle>",
        &FragmentContext::new(Namespace::Svg, "g"),
    );
    let svg_circle = first_child_element(&svg_title);
    assert_eq!(
        svg_title.document.element(svg_circle).unwrap().namespace(),
        Namespace::Svg
    );
    assert_eq!(
        svg_title.document.element(svg_circle).unwrap().local_name(),
        "circle"
    );
}

#[test]
fn should_apply_table_select_template_and_html_fragment_contexts() {
    let tr = FragmentContext::html("tr");
    assert_eq!(
        fragment_serialized("<td>a<td>b", &tr),
        "<td>a</td><td>b</td>"
    );

    let table = FragmentContext::html("table");
    assert_eq!(
        fragment_serialized("<tr><td>x", &table),
        "<tbody><tr><td>x</td></tr></tbody>"
    );

    // Context select ignores input and nested select start tags.
    let select = FragmentContext::html("select");
    assert_eq!(
        fragment_serialized("<input><option>", &select),
        "<option></option>"
    );

    // Template context keeps nested forms because the form pointer is ignored
    // inside template contents.
    let template = FragmentContext::html("template");
    assert_eq!(
        fragment_serialized("<form><form>", &template),
        "<form><form></form></form>"
    );

    // Regression: end html in a fragment context is ignored in after-body, so
    // a following comment remains a child of the fragment root.
    let html = FragmentContext::html("html");
    let result = parse_fragment("</html><!--abc-->", &html);
    let names: Vec<String> = result
        .document
        .children(result.fragment)
        .map(|id| result.document.node(id).unwrap().node_name())
        .collect();
    assert_eq!(names, vec!["HEAD", "BODY", "#comment"]);
    let comment = result.document.children(result.fragment).last().unwrap();
    assert_eq!(
        result.document.text_content(comment).unwrap().as_deref(),
        Some("abc")
    );
}

#[test]
fn should_apply_foreign_content_and_integration_point_context_rules() {
    let svg_path = FragmentContext::new(Namespace::Svg, "path");
    let breakout = parse_fragment("<font color></font>X", &svg_path);
    // A foreign-content breakout is a parse error that recovers to HTML.
    assert!(
        breakout
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::UnexpectedTokenInForeignContent)
    );
    let font = first_child_element(&breakout);
    assert_eq!(
        breakout.document.element(font).unwrap().namespace(),
        Namespace::Html
    );
    assert_eq!(
        breakout.document.element(font).unwrap().local_name(),
        "font"
    );
    assert_eq!(
        breakout.document.element(font).unwrap().attribute("color"),
        Some("")
    );

    let no_breakout = parse_fragment("<font></font>X", &svg_path);
    assert!(no_breakout.errors.is_empty());
    let svg_font = first_child_element(&no_breakout);
    assert_eq!(
        no_breakout.document.element(svg_font).unwrap().namespace(),
        Namespace::Svg
    );
    assert_eq!(
        no_breakout.document.element(svg_font).unwrap().local_name(),
        "font"
    );

    let integration = FragmentContext::new(Namespace::MathMl, "annotation-xml")
        .with_attributes(vec![Attribute::new("encoding", "text/html")]);
    let nested = parse_fragment("<div>x</div>", &integration);
    let div = first_child_element(&nested);
    assert_eq!(
        nested.document.element(div).unwrap().namespace(),
        Namespace::Html
    );
    assert_eq!(nested.document.element(div).unwrap().local_name(), "div");
}

#[test]
fn should_build_fragment_context_from_a_document_element() {
    let document = parse_checked("<form><div class=\"box\"><p id=\"p\">x</p></div></form>");
    // No doctype means quirks mode in the document.
    assert_eq!(document.quirks_mode(), QuirksMode::Quirks);
    let div = document
        .descendants(document.root())
        .find(|id| document.is_element_named(*id, Namespace::Html, "div"))
        .unwrap();
    let context = FragmentContext::from_element(&document, div).unwrap();
    assert_eq!(context.namespace(), Namespace::Html);
    assert_eq!(context.local_name(), "div");
    assert_eq!(context.attributes().len(), 1);
    assert_eq!(context.attributes()[0].name(), "class");
    assert_eq!(context.attributes()[0].value(), "box");
    assert_eq!(context.quirks_mode(), QuirksMode::Quirks);
    assert!(context.form_ancestor());

    let p = document
        .descendants(div)
        .find(|id| document.is_element_named(*id, Namespace::Html, "p"))
        .unwrap();
    assert!(
        FragmentContext::from_element(&document, p)
            .unwrap()
            .form_ancestor()
    );
    let text = document.first_child(p).unwrap();
    assert_eq!(
        FragmentContext::from_element(&document, text),
        Err(DomError::NotAnElement)
    );
    let mut foreign_document = Document::new();
    let foreign = foreign_document
        .create_element(Namespace::Html, "div", Vec::new())
        .unwrap();
    assert_eq!(
        FragmentContext::from_element(&document, foreign),
        Err(DomError::ForeignNode)
    );
}

#[test]
fn should_read_and_set_inner_html_with_recoverable_diagnostics() {
    let mut document = parse_checked(
        "<!doctype html><html><body><div id=\"root\" class=\"a\"><p>old</p></div></body></html>",
    );
    let div = find_element(&document, "div");
    assert_eq!(inner_html(&document, div), Ok("<p>old</p>".to_string()));
    assert_eq!(
        outer_html(&document, div),
        Ok("<div id=\"root\" class=\"a\"><p>old</p></div>".to_string())
    );
    assert_eq!(document.inner_html(div), Ok("<p>old</p>".to_string()));

    let diagnostics = set_inner_html(
        &mut document,
        div,
        "<span>new &amp; bold</span><!--c-->",
        ParseOptions::default(),
    )
    .unwrap();
    assert!(diagnostics.errors.is_empty());
    assert!(diagnostics.is_complete());
    assert_eq!(
        document.inner_html(div),
        Ok("<span>new &amp; bold</span><!--c-->".to_string())
    );
    assert!(document.check_invariants().is_ok());

    // Recoverable parse errors are returned rather than swallowed.
    let diagnostics = set_inner_html(
        &mut document,
        div,
        "<table><div>misplaced</div></table>",
        ParseOptions::default(),
    )
    .unwrap();
    assert!(diagnostics.is_complete());
    assert!(!diagnostics.errors.is_empty());
    assert!(
        diagnostics
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::FosterParentedContent)
    );
    assert_eq!(
        document.inner_html(div),
        Ok("<div>misplaced</div><table></table>".to_string())
    );
    assert!(document.check_invariants().is_ok());

    // A template element's innerHTML reads and writes template contents.
    let mut template_document = parse_checked("<!doctype html><template id=\"t\"></template>");
    let template = find_element(&template_document, "template");
    assert_eq!(template_document.inner_html(template), Ok(String::new()));
    template_document
        .set_inner_html(template, "<form><form>", ParseOptions::default())
        .unwrap();
    assert_eq!(
        template_document.inner_html(template),
        Ok("<form><form></form></form>".to_string())
    );
    let contents = template_document.template_contents(template).unwrap();
    assert_eq!(template_document.children(contents).count(), 1);
    assert!(template_document.check_invariants().is_ok());

    // Non-element targets are rejected.
    let text = template_document.create_text("x").unwrap();
    assert_eq!(
        template_document.inner_html(text),
        Err(DomError::NotAnElement)
    );
    assert!(matches!(
        template_document.set_inner_html(text, "x", ParseOptions::default()),
        Err(HtmlMutationError::Dom(DomError::NotAnElement))
    ));
}

#[test]
fn should_replace_a_node_with_outer_html_and_reject_invalid_positions() {
    let mut document = parse_checked(
        "<!doctype html><html><body><div id=\"parent\"><span id=\"old\">o</span><em>e</em></div></body></html>",
    );
    let span = find_element(&document, "span");
    let parent = document.parent(span).unwrap();
    assert_eq!(
        outer_html(&document, span),
        Ok("<span id=\"old\">o</span>".to_string())
    );
    let diagnostics = set_outer_html(
        &mut document,
        span,
        "<b>b</b><i>i</i>",
        ParseOptions::default(),
    )
    .unwrap();
    assert!(diagnostics.errors.is_empty());
    let names: Vec<String> = document
        .element_children(parent)
        .map(|id| document.element(id).unwrap().local_name().to_string())
        .collect();
    assert_eq!(names, vec!["b", "i", "em"]);
    assert_eq!(document.parent(span), None);
    assert!(document.check_invariants().is_ok());

    // A detached node cannot be replaced.
    let detached = document
        .create_element(Namespace::Html, "div", Vec::new())
        .unwrap();
    assert!(matches!(
        set_outer_html(&mut document, detached, "<p>x</p>", ParseOptions::default()),
        Err(HtmlMutationError::Dom(DomError::NoModificationAllowed))
    ));
    // The document element cannot be replaced; its parent is the Document.
    let html = document.document_element().unwrap();
    let before = document.children(document.root()).collect::<Vec<_>>();
    assert!(matches!(
        set_outer_html(
            &mut document,
            html,
            "<html></html>",
            ParseOptions::default()
        ),
        Err(HtmlMutationError::Dom(DomError::NoModificationAllowed))
    ));
    assert_eq!(
        document.children(document.root()).collect::<Vec<_>>(),
        before
    );
}

#[test]
fn should_leave_the_dom_unchanged_when_fragment_parsing_is_fatal() {
    let mut document =
        parse_checked("<!doctype html><html><body><div><p>old</p></div></body></html>");
    let div = find_element(&document, "div");
    let options = ParseOptions {
        max_nodes: 1,
        ..ParseOptions::default()
    };
    let error = set_inner_html(&mut document, div, "<span>x</span>", options).unwrap_err();
    match error {
        HtmlMutationError::ParseFailure { errors, .. } => {
            assert!(
                errors
                    .iter()
                    .any(|error| error.code == ParseErrorCode::NodeLimitExceeded)
            );
        }
        other => panic!("expected ParseFailure, got {other:?}"),
    }
    assert_eq!(inner_html(&document, div), Ok("<p>old</p>".to_string()));
    assert!(document.check_invariants().is_ok());
}

#[test]
fn should_reject_foreign_and_unknown_handles_in_fragment_and_html_operations() {
    let first = parse_checked("<!doctype html><div id=\"one\"><p>one</p></div>");
    let mut second = parse_checked("<!doctype html><div id=\"two\"><p>two</p></div>");
    let first_div = find_element(&first, "div");
    let second_div = find_element(&second, "div");
    assert_eq!(inner_html(&second, first_div), Err(DomError::ForeignNode));
    assert_eq!(outer_html(&second, first_div), Err(DomError::ForeignNode));
    assert_eq!(
        serialize_node_checked(&second, first_div),
        Err(DomError::ForeignNode)
    );
    assert_eq!(
        FragmentContext::from_element(&second, first_div),
        Err(DomError::ForeignNode)
    );
    assert!(matches!(
        set_inner_html(&mut second, first_div, "<b>x</b>", ParseOptions::default()),
        Err(HtmlMutationError::Dom(DomError::ForeignNode))
    ));
    assert!(matches!(
        set_outer_html(&mut second, first_div, "<b>x</b>", ParseOptions::default()),
        Err(HtmlMutationError::Dom(DomError::ForeignNode))
    ));
    // The second document is unchanged.
    assert_eq!(
        inner_html(&second, second_div),
        Ok("<p>two</p>".to_string())
    );
    assert!(second.check_invariants().is_ok());
}
