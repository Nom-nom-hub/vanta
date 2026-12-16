use vanta::dom::{Attribute, Doctype, Document, Namespace, NodeData, NodeId};
use vanta::html::{parse_document, serialize_document, serialize_node};

fn parse(input: &str) -> Document {
    let result = parse_document(input);
    assert!(result.document.check_invariants().is_ok());
    result.document
}

fn find_element(document: &Document, name: &str) -> NodeId {
    let mut stack = vec![document.root()];
    while let Some(node) = stack.pop() {
        if document.element(node).is_some_and(|element| {
            element.namespace() == Namespace::Html && element.local_name() == name
        }) {
            return node;
        }
        let children: Vec<_> = document.children(node).collect();
        stack.extend(children.into_iter().rev());
    }
    panic!("element {name} not found");
}

#[test]
fn should_serialize_doctype_name_only_and_keep_identifiers_in_the_dom() {
    let document = parse(
        "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\" \"http://www.w3.org/TR/html4/strict.dtd\"><p>x",
    );
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head></head><body><p>x</p></body></html>"
    );
    let doctype_id = document
        .children(document.root())
        .find(|id| {
            matches!(
                document.node(*id).map(|node| node.data()),
                Some(NodeData::Doctype(_))
            )
        })
        .unwrap();
    if let Some(NodeData::Doctype(doctype)) = document.node(doctype_id).map(|node| node.data()) {
        assert_eq!(doctype.name(), "html");
        assert_eq!(doctype.public_id(), Some("-//W3C//DTD HTML 4.01//EN"));
        assert_eq!(
            doctype.system_id(),
            Some("http://www.w3.org/TR/html4/strict.dtd")
        );
    }
}

#[test]
fn should_serialize_void_html_elements_without_end_tags() {
    let document = parse("<!doctype html><br><img src=\"x\"><input disabled><hr>");
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head></head><body><br><img src=\"x\"><input disabled=\"\"><hr></body></html>"
    );

    let document = parse("<!doctype html><svg><path d=\"M0 0\"/><rect/></svg>");
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head></head><body><svg><path d=\"M0 0\"></path><rect></rect></svg></body></html>"
    );
}

#[test]
fn should_escape_text_and_attribute_values() {
    let document =
        parse("<!doctype html><p title=\"a&amp;b&quot;c\">x &lt; y &gt; z&nbsp;w &amp; v</p>");
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head></head><body><p title=\"a&amp;b&quot;c\">x &lt; y &gt; z&nbsp;w &amp; v</p></body></html>"
    );

    let document = parse("<!doctype html><div data-x=\"line\nbreak\">\u{00A0}</div>");
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head></head><body><div data-x=\"line\nbreak\">&nbsp;</div></body></html>"
    );
}

#[test]
fn should_serialize_raw_text_parents_literally() {
    let document = parse("<!doctype html><style>a < b & c</style>");
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head><style>a < b & c</style></head><body></body></html>"
    );

    let document = parse("<!doctype html><script>if (a < b && c > d) {}</script>");
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head><script>if (a < b && c > d) {}</script></head><body></body></html>"
    );

    let document = parse("<!doctype html><xmp><b>&amp;</b></xmp>");
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head></head><body><xmp><b>&amp;</b></xmp></body></html>"
    );
}

#[test]
fn should_serialize_comments_processing_instructions_and_templates() {
    let mut document = Document::new();
    let root = document.root();
    let comment = document.create_comment(" a -- b ").unwrap();
    let pi_empty = document.create_processing_instruction("pi", "").unwrap();
    let pi_data = document
        .create_processing_instruction("target", "data")
        .unwrap();
    document.append_child(root, comment).unwrap();
    document.append_child(root, pi_empty).unwrap();
    document.append_child(root, pi_data).unwrap();
    assert_eq!(
        serialize_document(&document),
        "<!-- a -- b --><?pi ?><?target data?>"
    );
    assert_eq!(serialize_node(&document, comment), "<!-- a -- b -->");
    assert_eq!(serialize_node(&document, pi_data), "<?target data?>");

    let document = parse("<!doctype html><template><p>x</p></template>");
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head><template><p>x</p></template></head><body></body></html>"
    );
    let template = find_element(&document, "template");
    assert_eq!(
        serialize_node(&document, template),
        "<template><p>x</p></template>"
    );
    let contents = document.template_contents(template).unwrap();
    assert_eq!(serialize_node(&document, contents), "<p>x</p>");
}

#[test]
fn should_serialize_qualified_foreign_attribute_names() {
    let document = parse(
        "<!doctype html><svg xlink:href=\"x\" xml:lang=\"en\" xml:base=\"b\" xmlns:xlink=\"u\"></svg>",
    );
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html><head></head><body><svg xlink:href=\"x\" xml:lang=\"en\" xml:base=\"b\" xmlns:xlink=\"u\"></svg></body></html>"
    );
}

#[test]
fn should_serialize_single_nodes_and_subtrees() {
    let document = parse("<!doctype html><body><p id=\"p\">a <b>b</b></p><!--c--></body>");
    let body = find_element(&document, "body");
    assert_eq!(
        serialize_node(&document, body),
        "<body><p id=\"p\">a <b>b</b></p><!--c--></body>"
    );
    let paragraph = find_element(&document, "p");
    assert_eq!(
        serialize_node(&document, paragraph),
        "<p id=\"p\">a <b>b</b></p>"
    );
    let text = document.first_child(paragraph).unwrap();
    assert_eq!(serialize_node(&document, text), "a ");

    let doctype_id = document.children(document.root()).next().unwrap();
    assert_eq!(serialize_node(&document, doctype_id), "<!DOCTYPE html>");
    assert_eq!(
        serialize_node(&document, document.root()),
        serialize_document(&document)
    );
}

#[test]
fn should_parse_and_serialize_deeply_nested_elements_without_recursion() {
    const DEPTH: usize = 4_000;
    let mut input = String::with_capacity(DEPTH * 11 + 64);
    input.push_str("<!doctype html>");
    for _ in 0..DEPTH {
        input.push_str("<div>");
    }
    input.push('x');
    for _ in 0..DEPTH {
        input.push_str("</div>");
    }

    let result = parse_document(&input);
    assert!(result.document.check_invariants().is_ok());
    assert!(
        result.errors.is_empty(),
        "unexpected diagnostics: {:?}",
        result.errors
    );
    let output = serialize_document(&result.document);
    assert_eq!(
        output.len(),
        input.len() + "<html><head></head><body>".len() + "</body></html>".len()
    );
    assert!(output.starts_with("<!DOCTYPE html><html><head></head><body><div>"));
    assert!(output.contains("x</div>"));
    assert!(output.ends_with("</div></body></html>"));
}

#[test]
fn should_serialize_a_manually_built_document_with_every_node_kind() {
    let mut document = Document::new();
    let root = document.root();
    let doctype = document
        .create_doctype(Doctype::new("html", None, None))
        .unwrap();
    let html = document
        .create_element(Namespace::Html, "html", vec![Attribute::new("lang", "en")])
        .unwrap();
    let body = document
        .create_element(Namespace::Html, "body", Vec::new())
        .unwrap();
    let text = document.create_text("a & b < c").unwrap();
    let comment = document.create_comment("note").unwrap();
    document.append_child(root, doctype).unwrap();
    document.append_child(root, html).unwrap();
    document.append_child(html, body).unwrap();
    document.append_child(body, text).unwrap();
    document.append_child(body, comment).unwrap();
    assert_eq!(
        serialize_document(&document),
        "<!DOCTYPE html><html lang=\"en\"><body>a &amp; b &lt; c<!--note--></body></html>"
    );
    assert!(document.check_invariants().is_ok());
}
