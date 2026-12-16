use vanta::dom::{AttributeNamespace, Namespace, NodeData, NodeId, QuirksMode};
use vanta::html::{
    ParseErrorCode, ParseOptions, parse_document, parse_document_with_options, serialize_document,
};

fn parse_checked(input: &str) -> vanta::html::ParseResult {
    let result = parse_document(input);
    assert!(
        result.document.check_invariants().is_ok(),
        "DOM invariants failed for {input:?}"
    );
    result
}

fn serialize(input: &str) -> String {
    serialize_document(&parse_checked(input).document)
}

fn find_element(document: &vanta::dom::Document, name: &str) -> Option<NodeId> {
    let mut stack = vec![document.root()];
    while let Some(node) = stack.pop() {
        if document
            .element(node)
            .is_some_and(|element| element.local_name() == name)
        {
            return Some(node);
        }
        let children: Vec<_> = document.children(node).collect();
        stack.extend(children.into_iter().rev());
    }
    None
}

fn find_all_elements(document: &vanta::dom::Document, name: &str) -> Vec<NodeId> {
    let mut found = Vec::new();
    let mut stack = vec![document.root()];
    while let Some(node) = stack.pop() {
        if document
            .element(node)
            .is_some_and(|element| element.local_name() == name)
        {
            found.push(node);
        }
        let children: Vec<_> = document.children(node).collect();
        stack.extend(children.into_iter().rev());
    }
    found
}

#[test]
fn should_round_trip_a_complete_html_document() {
    let input = "<!DOCTYPE html><html><head><title>T</title></head><body><p>Hello <b>world</b></p></body></html>";
    let result = parse_checked(input);
    assert!(result.errors.is_empty());
    assert!(result.is_complete());
    assert_eq!(serialize_document(&result.document), input);
}

#[test]
fn should_imply_html_head_and_body_with_a_missing_doctype_diagnostic() {
    let result = parse_checked("hello");
    assert_eq!(
        serialize_document(&result.document),
        "<html><head></head><body>hello</body></html>"
    );
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.errors[0].code, ParseErrorCode::MissingDoctype);
    assert_eq!(result.errors[0].span.start(), 0);
    assert_eq!(result.errors[0].span.end(), 5);
    assert_eq!(result.document.quirks_mode(), QuirksMode::Quirks);
}

#[test]
fn should_auto_close_paragraphs_list_items_and_description_items() {
    assert_eq!(
        serialize("<!doctype html><p>one<p>two"),
        "<!DOCTYPE html><html><head></head><body><p>one</p><p>two</p></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><ul><li>a<li>b</ul>"),
        "<!DOCTYPE html><html><head></head><body><ul><li>a</li><li>b</li></ul></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><dl><dt>a<dd>b</dl>"),
        "<!DOCTYPE html><html><head></head><body><dl><dt>a</dt><dd>b</dd></dl></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><div><p>foo<div>bar</div>"),
        "<!DOCTYPE html><html><head></head><body><div><p>foo</p><div>bar</div></div></body></html>"
    );
}

#[test]
fn should_close_paragraphs_for_headings_and_only_close_nested_headings() {
    assert_eq!(
        serialize("<!doctype html><p>a<h1>b</h1>"),
        "<!DOCTYPE html><html><head></head><body><p>a</p><h1>b</h1></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><h1>Hello<h2>World"),
        "<!DOCTYPE html><html><head></head><body><h1>Hello</h1><h2>World</h2></body></html>"
    );
}

#[test]
fn should_apply_quirks_mode_table_in_paragraph_behavior() {
    let quirks = parse_checked("<p><table></table>");
    assert_eq!(quirks.document.quirks_mode(), QuirksMode::Quirks);
    assert_eq!(
        serialize_document(&quirks.document),
        "<html><head></head><body><p><table></table></p></body></html>"
    );

    let standards = parse_checked("<!doctype html><p><table></table>");
    assert_eq!(standards.document.quirks_mode(), QuirksMode::NoQuirks);
    assert_eq!(
        serialize_document(&standards.document),
        "<!DOCTYPE html><html><head></head><body><p></p><table></table></body></html>"
    );

    let html32 = parse_checked(
        "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 3.2//EN\" \"http://www.w3.org/TR/html4/strict.dtd\"><p><table></table>",
    );
    assert_eq!(html32.document.quirks_mode(), QuirksMode::Quirks);
    assert!(serialize_document(&html32.document).contains("<p><table></table></p>"));

    let limited = parse_checked(
        "<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\" \"http://www.w3.org/TR/html4/loose.dtd\"><p>x",
    );
    assert_eq!(limited.document.quirks_mode(), QuirksMode::LimitedQuirks);

    let no_system =
        parse_checked("<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\"><p>x");
    assert_eq!(no_system.document.quirks_mode(), QuirksMode::Quirks);
}

#[test]
fn should_run_the_adoption_agency_algorithm_for_misnested_formatting() {
    let cases = [
        (
            "<b><i>1</b>2</i>",
            "<html><head></head><body><b><i>1</i></b><i>2</i></body></html>",
        ),
        (
            "<b><div>1</b>2</div>",
            "<html><head></head><body><b></b><div><b>1</b>2</div></body></html>",
        ),
        (
            "<p><b>bold <i>both</b> italic</i>",
            "<html><head></head><body><p><b>bold <i>both</i></b><i> italic</i></p></body></html>",
        ),
        (
            "<a href=\"1\">x<a href=\"2\">y</a>",
            "<html><head></head><body><a href=\"1\">x</a><a href=\"2\">y</a></body></html>",
        ),
        (
            "<p><b>1<i>2</b>3</i>4",
            "<html><head></head><body><p><b>1<i>2</i></b><i>3</i>4</p></body></html>",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(serialize(input), expected, "input: {input}");
    }

    let result = parse_checked("<b><i>1</b>2</i>");
    assert!(
        result
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::MisnestedFormatting)
    );
}

#[test]
fn should_close_rows_and_cells_and_foster_parent_misplaced_table_content() {
    assert_eq!(
        serialize("<!doctype html><table><tr><td>x<td>y</table>"),
        "<!DOCTYPE html><html><head></head><body><table><tbody><tr><td>x</td><td>y</td></tr></tbody></table></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><table><td></thead>A"),
        "<!DOCTYPE html><html><head></head><body><table><tbody><tr><td>A</td></tr></tbody></table></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><table><tbody><caption>x</caption><tr><td>y</table>"),
        "<!DOCTYPE html><html><head></head><body><table><tbody></tbody><caption>x</caption><tbody><tr><td>y</td></tr></tbody></table></body></html>"
    );

    let result =
        parse_checked("<!doctype html><table><div>foster</div><tr><td>cell</td></tr></table>");
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head></head><body><div>foster</div><table><tbody><tr><td>cell</td></tr></tbody></table></body></html>"
    );
    assert!(
        result
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::FosterParentedContent)
    );
}

#[test]
fn should_parse_select_content_using_the_current_in_body_rules() {
    assert_eq!(
        serialize("<select><div>div 1</div><button>button</button><option>option</select>"),
        "<html><head></head><body><select><div>div 1</div><button>button</button><option>option</option></select></body></html>"
    );
    assert_eq!(
        serialize("<select><svg><g>foo</g></svg></select>"),
        "<html><head></head><body><select><svg><g>foo</g></svg></select></body></html>"
    );
    assert_eq!(
        serialize("<select><hr><option>A<option>B</select>"),
        "<html><head></head><body><select><hr><option>A</option><option>B</option></select></body></html>"
    );
    assert_eq!(
        serialize("<select><option>a<option>b</select>"),
        "<html><head></head><body><select><option>a</option><option>b</option></select></body></html>"
    );
    assert_eq!(
        serialize("<select><optgroup label=g><option>1<option>2</optgroup><option>3</select>"),
        "<html><head></head><body><select><optgroup label=\"g\"><option>1</option><option>2</option></optgroup><option>3</option></select></body></html>"
    );
}

#[test]
fn should_keep_template_contents_in_a_detached_fragment() {
    let result =
        parse_checked("<!doctype html><div><template id=\"t\"><p>inside</p></template></div>");
    let document = &result.document;
    let div = find_element(document, "div").unwrap();
    let template = document.first_child(div).unwrap();
    assert!(document.is_element_named(template, Namespace::Html, "template"));
    assert_eq!(
        document.element(template).unwrap().attribute("id"),
        Some("t")
    );
    assert_eq!(document.children(template).count(), 0);
    let contents = document.template_contents(template).unwrap();
    assert!(matches!(
        document.node(contents).map(|node| node.data()),
        Some(NodeData::DocumentFragment)
    ));
    assert_eq!(document.parent(contents), None);
    let paragraph = document.first_child(contents).unwrap();
    assert!(document.is_element_named(paragraph, Namespace::Html, "p"));
    assert_eq!(document.parent(paragraph), Some(contents));
    assert_eq!(
        serialize_document(document),
        "<!DOCTYPE html><html><head></head><body><div><template id=\"t\"><p>inside</p></template></div></body></html>"
    );

    // A template before body content belongs to head, and table/form template
    // interactions preserve the form inside the template contents.
    assert_eq!(
        serialize("<!doctype html><template><table><form></table></template>"),
        "<!DOCTYPE html><html><head><template><table><form></form></table></template></head><body></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><body><table><template><td></tr><div></template></table>"),
        "<!DOCTYPE html><html><head></head><body><table><template><td><div></div></td></template></table></body></html>"
    );
}

#[test]
fn should_place_foreign_elements_in_svg_and_mathml_namespaces() {
    let result = parse_checked(
        "<!doctype html><svg viewBox=\"0 0 10 10\"><linearGradient></linearGradient></svg>",
    );
    let document = &result.document;
    let svg = find_element(document, "svg").unwrap();
    assert_eq!(document.element(svg).unwrap().namespace(), Namespace::Svg);
    assert_eq!(
        document.element(svg).unwrap().attribute("viewBox"),
        Some("0 0 10 10")
    );
    let gradient = document.first_child(svg).unwrap();
    assert_eq!(
        document.element(gradient).unwrap().namespace(),
        Namespace::Svg
    );
    assert_eq!(
        document.element(gradient).unwrap().local_name(),
        "linearGradient"
    );
    assert_eq!(
        serialize_document(document),
        "<!DOCTYPE html><html><head></head><body><svg viewBox=\"0 0 10 10\"><linearGradient></linearGradient></svg></body></html>"
    );

    let result = parse_checked(
        "<!doctype html><math definitionurl=\"u\"><annotation-xml><svg viewBox=\"0 0 1 1\"></svg></annotation-xml></math>",
    );
    let document = &result.document;
    let math = find_element(document, "math").unwrap();
    assert_eq!(
        document.element(math).unwrap().namespace(),
        Namespace::MathMl
    );
    assert_eq!(
        document.element(math).unwrap().attribute("definitionURL"),
        Some("u")
    );
    let svg = find_element(document, "svg").unwrap();
    assert_eq!(document.element(svg).unwrap().namespace(), Namespace::Svg);
    let annotation = document.parent(svg).unwrap();
    assert_eq!(
        document.element(annotation).unwrap().namespace(),
        Namespace::MathMl
    );
    assert_eq!(
        serialize_document(document),
        "<!DOCTYPE html><html><head></head><body><math definitionURL=\"u\"><annotation-xml><svg viewBox=\"0 0 1 1\"></svg></annotation-xml></math></body></html>"
    );
}

#[test]
fn should_handle_integration_points_and_foreign_breakout_rules() {
    let result =
        parse_checked("<!doctype html><svg><foreignObject><p>hi</p></foreignObject></svg>");
    let document = &result.document;
    let foreign_object = find_element(document, "foreignObject").unwrap();
    let paragraph = find_element(document, "p").unwrap();
    assert_eq!(document.parent(paragraph), Some(foreign_object));
    assert_eq!(
        document.element(paragraph).unwrap().namespace(),
        Namespace::Html
    );

    let result = parse_checked("<!doctype html><table><tr><td><svg><desc><td></desc><circle>");
    let document = &result.document;
    assert_eq!(
        serialize_document(document),
        "<!DOCTYPE html><html><head></head><body><table><tbody><tr><td><svg><desc></desc></svg></td><td><circle></circle></td></tr></tbody></table></body></html>"
    );
    let cells = find_all_elements(document, "td");
    assert_eq!(cells.len(), 2);
    assert_eq!(
        document.element(cells[1]).unwrap().namespace(),
        Namespace::Html
    );
    let circle = find_element(document, "circle").unwrap();
    assert_eq!(
        document.element(circle).unwrap().namespace(),
        Namespace::Html
    );

    assert_eq!(
        serialize("<!doctype html><svg><p>breakout</p></svg>"),
        "<!DOCTYPE html><html><head></head><body><svg></svg><p>breakout</p></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><svg></p><foo>"),
        "<!DOCTYPE html><html><head></head><body><svg></svg><p></p><foo></foo></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><math></br><foo>"),
        "<!DOCTYPE html><html><head></head><body><math></math><br><foo></foo></body></html>"
    );
}

#[test]
fn should_adjust_foreign_attributes_and_their_namespaces() {
    let result = parse_checked(
        "<!doctype html><svg xlink:href=\"x\" xml:lang=\"en\" xml:base=\"b\" xmlns:xlink=\"u\" viewbox=\"0 0 1 1\"></svg>",
    );
    let document = &result.document;
    let svg = find_element(document, "svg").unwrap();
    let attributes = document.element(svg).unwrap().attributes();
    let xlink = attributes
        .iter()
        .find(|attribute| attribute.name() == "href")
        .unwrap();
    assert_eq!(xlink.prefix(), Some("xlink"));
    assert_eq!(xlink.namespace(), Some(AttributeNamespace::XLink));
    assert_eq!(xlink.value(), "x");
    let xml_lang = attributes
        .iter()
        .find(|attribute| attribute.name() == "lang")
        .unwrap();
    assert_eq!(xml_lang.prefix(), Some("xml"));
    assert_eq!(xml_lang.namespace(), Some(AttributeNamespace::Xml));
    let xml_base = attributes
        .iter()
        .find(|attribute| attribute.name() == "xml:base")
        .unwrap();
    assert_eq!(xml_base.prefix(), None);
    assert_eq!(xml_base.namespace(), None);
    let xmlns = attributes
        .iter()
        .find(|attribute| attribute.name() == "xlink")
        .unwrap();
    assert_eq!(xmlns.prefix(), Some("xmlns"));
    assert_eq!(xmlns.namespace(), Some(AttributeNamespace::XmlNs));
    assert_eq!(
        document.element(svg).unwrap().attribute("viewBox"),
        Some("0 0 1 1")
    );

    assert_eq!(
        serialize_document(document),
        "<!DOCTYPE html><html><head></head><body><svg xlink:href=\"x\" xml:lang=\"en\" xml:base=\"b\" xmlns:xlink=\"u\" viewBox=\"0 0 1 1\"></svg></body></html>"
    );

    let math = parse_checked("<!doctype html><math definitionurl=\"u\" xlink:title=\"t\"></math>");
    let math_node = find_element(&math.document, "math").unwrap();
    let attributes = math.document.element(math_node).unwrap().attributes();
    assert!(attributes.iter().any(|attribute| {
        attribute.name() == "definitionURL"
            && attribute.value() == "u"
            && attribute.prefix().is_none()
    }));
    assert!(attributes.iter().any(|attribute| {
        attribute.name() == "title"
            && attribute.prefix() == Some("xlink")
            && attribute.namespace() == Some(AttributeNamespace::XLink)
    }));
}

#[test]
fn should_insert_processing_instructions_and_convert_invalid_targets_to_comments() {
    let result = parse_checked("<!DOCTYPE html><body><?pi data?><p>x");
    let document = &result.document;
    let body = find_element(document, "body").unwrap();
    let pi = document.first_child(body).unwrap();
    match document.node(pi).map(|node| node.data()) {
        Some(NodeData::ProcessingInstruction(instruction)) => {
            assert_eq!(instruction.target(), "pi");
            assert_eq!(instruction.data(), "data");
        }
        other => panic!("expected processing instruction, got {other:?}"),
    }
    assert_eq!(
        serialize_document(document),
        "<!DOCTYPE html><html><head></head><body><?pi data?><p>x</p></body></html>"
    );

    let result = parse_checked("<?xml version=\"1.0\"?><p>x");
    let document = &result.document;
    let first = document
        .children(document.root())
        .find(|id| {
            matches!(
                document.node(*id).map(|n| n.data()),
                Some(NodeData::Comment(_))
            )
        })
        .unwrap();
    if let Some(NodeData::Comment(data)) = document.node(first).map(|node| node.data()) {
        assert_eq!(data, "?xml version=\"1.0\"?");
    }
    assert!(
        result
            .errors
            .iter()
            .any(|error| error.code == ParseErrorCode::DisallowedProcessingInstructionTarget)
    );
    assert_eq!(
        serialize_document(document),
        "<!--?xml version=\"1.0\"?--><html><head></head><body><p>x</p></body></html>"
    );
}

#[test]
fn should_parse_rcdata_rawtext_script_data_plaintext_and_noscript() {
    assert_eq!(
        serialize("<!doctype html><title>a &amp; <b></title>"),
        "<!DOCTYPE html><html><head><title>a &amp; &lt;b&gt;</title></head><body></body></html>"
    );
    let result = parse_checked("<!doctype html><textarea>\nhello &amp; <b></textarea>");
    let textarea = find_element(&result.document, "textarea").unwrap();
    let text = result.document.first_child(textarea).unwrap();
    if let Some(NodeData::Text(data)) = result.document.node(text).map(|node| node.data()) {
        assert_eq!(data, "hello & <b>");
    }
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head></head><body><textarea>hello &amp; &lt;b&gt;</textarea></body></html>"
    );

    assert_eq!(
        serialize("<!doctype html><style>p { color: red; }</style><p>x</p>"),
        "<!DOCTYPE html><html><head><style>p { color: red; }</style></head><body><p>x</p></body></html>"
    );

    let result = parse_checked("<!doctype html><script><!--<script></script>--></script>after");
    let script = find_element(&result.document, "script").unwrap();
    let text = result.document.first_child(script).unwrap();
    if let Some(NodeData::Text(data)) = result.document.node(text).map(|node| node.data()) {
        assert_eq!(data, "<!--<script></script>-->");
    }
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head><script><!--<script></script>--></script></head><body>after</body></html>"
    );

    let result = parse_checked("<!doctype html><plaintext><b>x</b>");
    let plaintext = find_element(&result.document, "plaintext").unwrap();
    let text = result.document.first_child(plaintext).unwrap();
    if let Some(NodeData::Text(data)) = result.document.node(text).map(|node| node.data()) {
        assert_eq!(data, "<b>x</b>");
    }
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html><head></head><body><plaintext><b>x</b></plaintext></body></html>"
    );

    let scripting = parse_checked("<!doctype html><noscript><p>x</p></noscript>");
    let noscript = find_element(&scripting.document, "noscript").unwrap();
    assert!(matches!(
        scripting
            .document
            .node(scripting.document.first_child(noscript).unwrap())
            .map(|n| n.data()),
        Some(NodeData::Text(_))
    ));

    let options = ParseOptions {
        scripting_enabled: false,
        ..ParseOptions::default()
    };
    let no_scripting = parse_document_with_options(
        "<!doctype html><body><noscript><p>x</p></noscript>",
        options,
    );
    assert!(no_scripting.document.check_invariants().is_ok());
    let noscript = find_element(&no_scripting.document, "noscript").unwrap();
    let paragraph = no_scripting.document.first_child(noscript).unwrap();
    assert!(
        no_scripting
            .document
            .is_element_named(paragraph, Namespace::Html, "p")
    );
}

#[test]
fn should_build_framesets_and_reset_frameset_ok_for_an_implicit_body() {
    assert_eq!(
        serialize(
            "<!doctype html><html><head></head><frameset><frame src=\"a\"></frameset></html>"
        ),
        "<!DOCTYPE html><html><head></head><frameset><frame src=\"a\"></frameset></html>"
    );
    let result = parse_checked("<head><template></template></head><p><frameset>");
    assert_eq!(
        serialize_document(&result.document),
        "<html><head><template></template></head><frameset></frameset></html>"
    );
}

#[test]
fn should_merge_html_and_body_attributes_and_keep_after_body_children_in_place() {
    let result =
        parse_checked("<!doctype html><html lang=en><head></head><body><html lang=fr class=x>");
    assert_eq!(
        serialize_document(&result.document),
        "<!DOCTYPE html><html lang=\"en\" class=\"x\"><head></head><body></body></html>"
    );
    assert_eq!(
        serialize("<!doctype html><div></div></body></html><!--after-->"),
        "<!DOCTYPE html><html><head></head><body><div></div></body></html><!--after-->"
    );
    let result = parse_checked("<body><html lang=en><div>x</div>");
    assert_eq!(
        serialize_document(&result.document),
        "<html lang=\"en\"><head></head><body><div>x</div></body></html>"
    );
}
