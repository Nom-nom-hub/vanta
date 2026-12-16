use vanta::dom::{
    Attribute, AttributeNamespace, Doctype, Document, DomError, Namespace, NodeData, NodeId,
    NodeType, ReadyState,
};

fn element(document: &mut Document, name: &str) -> NodeId {
    document
        .create_element(Namespace::Html, name, Vec::new())
        .expect("create element")
}

fn parse_doc(input: &str) -> Document {
    let result = vanta::html::parse_document(input);
    assert!(result.document.check_invariants().is_ok());
    result.document
}

#[test]
fn should_expose_node_interface_views_and_node_names() {
    let mut document = Document::new();
    let root = document.root();
    let doctype = document
        .create_doctype(Doctype::new("html", None, None))
        .unwrap();
    let html = element(&mut document, "html");
    let div = document
        .create_element(Namespace::Html, "div", vec![Attribute::new("id", "main")])
        .unwrap();
    let text = document.create_text("hello").unwrap();
    let comment = document.create_comment("note").unwrap();
    let pi = document
        .create_processing_instruction("target", "data")
        .unwrap();
    let svg = document
        .create_element(Namespace::Svg, "linearGradient", Vec::new())
        .unwrap();
    document.append_child(root, doctype).unwrap();
    document.append_child(root, html).unwrap();
    document.append_child(html, div).unwrap();
    document.append_child(div, text).unwrap();
    document.append_child(div, comment).unwrap();
    document.append_child(div, pi).unwrap();
    document.append_child(div, svg).unwrap();

    let root_view = document.node(root).unwrap();
    assert_eq!(root_view.node_type(), NodeType::Document);
    assert_eq!(root_view.node_type_value(), 9);
    assert_eq!(root_view.node_name(), "#document");
    assert_eq!(root_view.node_value(), None);

    let doctype_view = document.doctype_node(doctype).unwrap();
    assert_eq!(doctype_view.name(), "html");
    assert_eq!(doctype_view.public_id(), "");
    assert_eq!(doctype_view.system_id(), "");
    assert_eq!(doctype_view.node().node_type(), NodeType::DocumentType);
    assert_eq!(doctype_view.node().node_name(), "html");

    let div_view = document.element_node(div).unwrap();
    assert_eq!(div_view.namespace(), Namespace::Html);
    assert_eq!(div_view.local_name(), "div");
    assert_eq!(div_view.tag_name(), "DIV");
    assert_eq!(div_view.id_attribute(), "main");
    assert_eq!(div_view.get_attribute("id").as_deref(), Some("main"));
    assert!(div_view.has_attribute("id"));
    assert_eq!(div_view.node().node_name(), "DIV");

    let svg_view = document.element_node(svg).unwrap();
    assert_eq!(svg_view.namespace(), Namespace::Svg);
    assert_eq!(svg_view.tag_name(), "linearGradient");
    assert_eq!(svg_view.node().node_name(), "linearGradient");

    let text_view = document.text_node(text).unwrap();
    assert_eq!(text_view.data(), "hello");
    assert_eq!(text_view.length(), 5);
    assert_eq!(text_view.node().node_name(), "#text");
    assert_eq!(text_view.node().node_value().as_deref(), Some("hello"));
    assert_eq!(text_view.node().node_type(), NodeType::Text);

    let comment_view = document.comment_node(comment).unwrap();
    assert_eq!(comment_view.data(), "note");
    assert_eq!(comment_view.node().node_name(), "#comment");
    assert_eq!(comment_view.node().node_value().as_deref(), Some("note"));

    let pi_view = document
        .node(pi)
        .unwrap()
        .as_processing_instruction()
        .unwrap();
    assert_eq!(pi_view.target(), "target");
    assert_eq!(pi_view.data(), "data");
    assert_eq!(pi_view.node().node_name(), "target");
    assert_eq!(pi_view.node().node_value().as_deref(), Some("data"));

    let fragment = document.create_fragment().unwrap();
    let fragment_view = document.fragment_node(fragment).unwrap();
    assert_eq!(fragment_view.node().node_type(), NodeType::DocumentFragment);
    assert_eq!(fragment_view.node().node_name(), "#document-fragment");
    assert_eq!(fragment_view.child_nodes().count(), 0);

    assert!(document.node(text).unwrap().as_element().is_none());
    assert!(document.node(div).unwrap().as_text().is_none());
    assert!(document.node(div).unwrap().as_document_fragment().is_none());
    assert!(document.node(div).unwrap().as_comment().is_none());
    assert!(document.node(div).unwrap().as_doctype().is_none());
}

#[test]
fn should_traverse_parents_children_siblings_and_descendants_in_order() {
    let mut document = Document::new();
    let root = document.root();
    let html = element(&mut document, "html");
    let body = element(&mut document, "body");
    let comment = document.create_comment("c").unwrap();
    let first = element(&mut document, "div");
    let text = document.create_text("t").unwrap();
    let last = element(&mut document, "span");
    let inner_a = element(&mut document, "a");
    let inner_b = element(&mut document, "b");
    document.append_child(root, html).unwrap();
    document.append_child(html, body).unwrap();
    document.append_child(body, comment).unwrap();
    document.append_child(body, first).unwrap();
    document.append_child(body, text).unwrap();
    document.append_child(body, last).unwrap();
    document.append_child(first, inner_a).unwrap();
    document.append_child(first, inner_b).unwrap();

    let body_view = document.node(body).unwrap();
    // All nodes: comment, div, text, span.
    assert_eq!(
        body_view.child_nodes().collect::<Vec<_>>(),
        vec![comment, first, text, last]
    );
    assert_eq!(body_view.children().collect::<Vec<_>>(), vec![first, last]);
    assert_eq!(body_view.first_child().unwrap().id(), comment);
    assert_eq!(body_view.last_child().unwrap().id(), last);
    assert_eq!(body_view.first_element_child().unwrap().id(), first);
    assert_eq!(body_view.last_element_child().unwrap().id(), last);
    assert_eq!(body_view.child_element_count(), 2);
    assert!(body_view.has_child_nodes());

    let first_view = document.node(first).unwrap();
    assert_eq!(first_view.parent_node().unwrap().id(), body);
    assert_eq!(first_view.parent_element().unwrap().id(), body);
    assert_eq!(first_view.previous_sibling().unwrap().id(), comment);
    assert_eq!(first_view.next_sibling().unwrap().id(), text);
    assert_eq!(first_view.previous_element_sibling(), None);
    assert_eq!(first_view.next_element_sibling().unwrap().id(), last);
    assert_eq!(
        document
            .node(comment)
            .unwrap()
            .parent_element()
            .unwrap()
            .id(),
        body
    );

    let last_view = document.node(last).unwrap();
    assert_eq!(last_view.previous_element_sibling().unwrap().id(), first);
    assert_eq!(last_view.next_element_sibling(), None);
    assert_eq!(last_view.previous_sibling().unwrap().id(), text);

    // Descendants use pre-order and include every node kind: comment, first,
    // inner_a, inner_b, text, last.
    assert_eq!(
        body_view.descendants().collect::<Vec<_>>(),
        vec![comment, first, inner_a, inner_b, text, last]
    );
    assert_eq!(
        document
            .node(inner_a)
            .unwrap()
            .ancestors()
            .collect::<Vec<_>>(),
        vec![first, body, html, root]
    );
    assert_eq!(
        document
            .node(inner_a)
            .unwrap()
            .inclusive_ancestors()
            .collect::<Vec<_>>(),
        vec![inner_a, first, body, html, root]
    );
    assert_eq!(
        document.following_siblings(comment).collect::<Vec<_>>(),
        vec![first, text, last]
    );
    assert_eq!(
        document.preceding_siblings(last).collect::<Vec<_>>(),
        vec![text, first, comment]
    );
    assert_eq!(document.descendants(body).count(), 6);
    assert_eq!(
        document.element_children(body).collect::<Vec<_>>(),
        vec![first, last]
    );
    assert!(document.contains_node(body, inner_b).unwrap());
    assert!(document.contains_node(body, body).unwrap());
    assert!(!document.contains_node(first, last).unwrap());
    assert!(document.node(html).unwrap().contains(inner_b));
    assert!(document.node(root).unwrap().contains(root));
}

#[test]
fn should_read_and_mutate_attributes_and_class_list() {
    let mut document = Document::new();
    let div = document
        .create_element(
            Namespace::Html,
            "div",
            vec![
                Attribute::new("id", "x"),
                Attribute::namespaced(Some("xlink"), "href", AttributeNamespace::XLink, "u"),
            ],
        )
        .unwrap();
    let text = document.create_text("t").unwrap();
    assert_eq!(document.get_attribute(div, "id"), Ok(Some("x".to_string())));
    assert_eq!(document.get_attribute(div, "missing"), Ok(None));
    assert_eq!(document.has_attribute(div, "id"), Ok(true));
    assert_eq!(document.has_attribute(div, "xlink:href"), Ok(false));
    assert_eq!(
        document.attribute_names(div),
        Ok(vec!["id".to_string(), "xlink:href".to_string()])
    );
    assert_eq!(
        document.get_attribute(text, "id"),
        Err(DomError::NotAnElement)
    );
    assert_eq!(
        document.set_attribute(text, "id", "y"),
        Err(DomError::NotAnElement)
    );
    assert_eq!(
        document.set_attribute(div, "", "bad"),
        Err(DomError::InvalidCharacter)
    );
    assert_eq!(
        document.set_attribute(div, "bad name", "bad"),
        Err(DomError::InvalidCharacter)
    );

    document.set_attribute(div, "id", "first").unwrap();
    document.set_attribute(div, "data-role", "button").unwrap();
    assert_eq!(
        document.get_attribute(div, "id"),
        Ok(Some("first".to_string()))
    );
    assert_eq!(
        document.get_attribute(div, "data-role"),
        Ok(Some("button".to_string()))
    );
    // Updating keeps the existing attribute position.
    assert_eq!(
        document.attribute_names(div),
        Ok(vec![
            "id".to_string(),
            "xlink:href".to_string(),
            "data-role".to_string()
        ])
    );
    document.remove_attribute(div, "id").unwrap();
    document.remove_attribute(div, "absent").unwrap();
    assert_eq!(document.get_attribute(div, "id"), Ok(None));

    {
        let mut class_list = document.class_list(div).unwrap();
        assert_eq!(class_list.length().unwrap(), 0);
        assert_eq!(class_list.value().unwrap(), "");
        class_list.add(&["alpha", "beta", "alpha"]).unwrap();
        assert_eq!(class_list.value().unwrap(), "alpha beta");
        assert_eq!(class_list.length().unwrap(), 2);
        assert_eq!(class_list.item(0).unwrap().as_deref(), Some("alpha"));
        assert_eq!(class_list.item(2).unwrap(), None);
        assert!(class_list.contains("beta").unwrap());
        assert!(!class_list.contains("gamma").unwrap());
        assert!(class_list.toggle("gamma", None).unwrap());
        assert!(!class_list.toggle("beta", Some(false)).unwrap());
        assert!(class_list.replace("alpha", "delta").unwrap());
        assert!(!class_list.replace("missing", "other").unwrap());
        assert_eq!(class_list.to_vec().unwrap(), vec!["delta", "gamma"]);
        class_list.set_value("  one\ttwo\none ").unwrap();
        assert_eq!(class_list.to_vec().unwrap(), vec!["one", "two"]);
        assert_eq!(class_list.length().unwrap(), 2);
        class_list.remove(&["one", "two"]).unwrap();
        assert_eq!(class_list.value().unwrap(), "");
        assert_eq!(class_list.add(&[""]), Err(DomError::InvalidCharacter));
        assert_eq!(
            class_list.add(&["has space"]),
            Err(DomError::InvalidCharacter)
        );
        assert_eq!(class_list.remove(&[""]), Err(DomError::InvalidCharacter));
        assert_eq!(class_list.toggle("", None), Err(DomError::InvalidCharacter));
        assert_eq!(
            class_list.replace("one", "bad token"),
            Err(DomError::InvalidCharacter)
        );
    }
    assert_eq!(document.get_attribute(div, "class"), Ok(None));
    let element_view = document.element_node(div).unwrap();
    assert_eq!(element_view.class_name(), "");
    document.set_attribute(div, "class", "x y").unwrap();
    assert_eq!(
        document.element_node(div).unwrap().class_names(),
        vec!["x".to_string(), "y".to_string()]
    );

    assert_eq!(
        document.class_list(text).err(),
        Some(DomError::NotAnElement)
    );
    assert!(document.check_invariants().is_ok());
}

#[test]
fn should_replace_children_with_correct_reference_order() {
    let mut document = Document::new();
    let root = document.root();
    let parent = element(&mut document, "div");
    document.append_child(root, parent).unwrap();
    let a = element(&mut document, "a");
    let b = element(&mut document, "b");
    let c = element(&mut document, "c");
    let d = element(&mut document, "d");
    document.append_child(parent, a).unwrap();
    document.append_child(parent, b).unwrap();
    document.append_child(parent, c).unwrap();

    // Replace middle with a detached node.
    document.replace_child(parent, d, b).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![a, d, c]);
    assert_eq!(document.parent(b), None);
    assert_eq!(document.parent(d), Some(parent));

    // Replace first with the last existing child.
    document.replace_child(parent, c, a).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![c, d]);
    assert_eq!(document.parent(a), None);

    // Replace an old node with its immediate next sibling.
    document.replace_child(parent, d, c).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![d]);
    assert_eq!(document.parent(c), None);

    // Replacing with the same node is a no-op.
    document.replace_child(parent, d, d).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![d]);

    // Errors are atomic.
    let other = element(&mut document, "span");
    let missing = element(&mut document, "em");
    document.append_child(parent, other).unwrap();
    assert_eq!(
        document.replace_child(parent, a, missing),
        Err(DomError::NotAChild)
    );
    assert_eq!(
        document.replace_child(other, a, d),
        Err(DomError::NotAChild)
    );
    let leaf_parent = document.create_text("leaf").unwrap();
    assert_eq!(
        document.replace_child(leaf_parent, d, other),
        Err(DomError::NotAContainer)
    );
    let inner = element(&mut document, "strong");
    document.append_child(other, inner).unwrap();
    let leaf = element(&mut document, "u");
    document.append_child(inner, leaf).unwrap();
    assert_eq!(
        document.replace_child(inner, other, leaf),
        Err(DomError::HierarchyViolation)
    );
    document.remove_child(inner, leaf).unwrap();
    document.remove_child(other, inner).unwrap();
    // Replacing with an empty fragment removes the old child.
    let fragment = document.create_fragment().unwrap();
    assert_eq!(document.replace_child(parent, fragment, d), Ok(()));
    assert_eq!(document.parent(d), None);
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![other]);
    let doctype = document
        .create_doctype(Doctype::new("html", None, None))
        .unwrap();
    assert_eq!(
        document.replace_child(parent, doctype, other),
        Err(DomError::DoctypeOutsideDocument)
    );
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![other]);
    assert_eq!(document.children(other).count(), 0);
    assert!(document.check_invariants().is_ok());

    // Document-level replacement accepts a new document element and rejects a
    // duplicate when one remains.
    let document2 = parse_doc("<!doctype html><html><body></body></html>");
    let mut document2 = document2;
    let html = document2.document_element().unwrap();
    let new_html = document2
        .create_element(Namespace::Html, "html", Vec::new())
        .unwrap();
    document2
        .replace_child(document2.root(), new_html, html)
        .unwrap();
    assert_eq!(document2.document_element(), Some(new_html));
    assert_eq!(document2.parent(html), None);
    let extra_html = document2
        .create_element(Namespace::Html, "html", Vec::new())
        .unwrap();
    let doctype2 = document2
        .children(document2.root())
        .find(|id| {
            matches!(
                document2.node(*id).map(|node| node.node_type()),
                Some(NodeType::DocumentType)
            )
        })
        .unwrap();
    assert_eq!(
        document2.replace_child(document2.root(), extra_html, doctype2),
        Err(DomError::DuplicateDocumentElement)
    );
    assert!(document2.check_invariants().is_ok());
}

#[test]
fn should_clone_deep_subtrees_and_template_contents_without_sharing_nodes() {
    let mut document = Document::new();
    let root = document.root();
    let parent = element(&mut document, "div");
    document.append_child(root, parent).unwrap();
    let child = document
        .create_element(Namespace::Html, "span", vec![Attribute::new("id", "child")])
        .unwrap();
    let text = document.create_text("text").unwrap();
    let comment = document.create_comment("comment").unwrap();
    let template = document
        .create_template(Namespace::Html, "template", Vec::new())
        .unwrap();
    let template_contents = document.template_contents(template).unwrap();
    let inside = element(&mut document, "p");
    document.append_child(template_contents, inside).unwrap();
    document.append_child(parent, child).unwrap();
    document.append_child(child, text).unwrap();
    document.append_child(parent, comment).unwrap();
    document.append_child(parent, template).unwrap();

    let shallow = document.clone_node(parent, false).unwrap();
    assert_ne!(shallow, parent);
    assert_eq!(document.children(shallow).count(), 0);
    assert_eq!(document.element(shallow).unwrap().local_name(), "div");
    let deep = document.clone_node(parent, true).unwrap();
    assert_ne!(deep, parent);
    assert_eq!(document.parent(deep), None);
    let cloned_children: Vec<NodeId> = document.children(deep).collect();
    assert_eq!(cloned_children.len(), 3);
    assert_ne!(cloned_children[0], child);
    assert!(matches!(
        document.node(cloned_children[0]).unwrap().data(),
        NodeData::Element(data) if data.attribute("id") == Some("child")
    ));
    assert_eq!(document.children(cloned_children[0]).count(), 1);
    assert!(matches!(
        document.node(document.first_child(cloned_children[0]).unwrap()).unwrap().data(),
        NodeData::Text(value) if value == "text"
    ));
    assert!(matches!(
        document.node(cloned_children[1]).unwrap().data(),
        NodeData::Comment(value) if value == "comment"
    ));
    let cloned_template = cloned_children[2];
    assert_ne!(cloned_template, template);
    let cloned_contents = document.template_contents(cloned_template).unwrap();
    assert_ne!(cloned_contents, template_contents);
    assert_eq!(document.children(cloned_contents).count(), 1);
    let cloned_inside = document.first_child(cloned_contents).unwrap();
    assert_ne!(cloned_inside, inside);
    assert_eq!(document.element(cloned_inside).unwrap().local_name(), "p");

    // Clone kinds and error cases.
    let cloned_text = document.clone_node(text, true).unwrap();
    assert!(matches!(
        document.node(cloned_text).unwrap().data(),
        NodeData::Text(value) if value == "text"
    ));
    let pi = document
        .create_processing_instruction("target", "data")
        .unwrap();
    let cloned_pi = document.clone_node(pi, false).unwrap();
    assert!(matches!(
        document.node(cloned_pi).unwrap().data(),
        NodeData::ProcessingInstruction(value)
            if value.target() == "target" && value.data() == "data"
    ));
    assert_eq!(
        document.clone_node(root, false),
        Err(DomError::NotCloneable)
    );
    assert!(document.clone_node(pi, true).is_ok());
    assert!(document.check_invariants().is_ok());

    // Document cloning gets a fresh owner id and rejects old handles.
    let source =
        parse_doc("<!doctype html><html lang=\"en\"><body><p id=\"p\">x</p></body></html>");
    let old_html = source.document_element().unwrap();
    let cloned = source.clone();
    assert_ne!(source.document_id(), cloned.document_id());
    assert!(cloned.node(old_html).is_none());
    assert_eq!(
        cloned.get_attribute(old_html, "lang"),
        Err(DomError::ForeignNode)
    );
    assert_eq!(cloned.element(old_html), None);
    assert!(cloned.check_invariants().is_ok());

    // Explicit import copies into another document without making the source
    // handle valid in the destination.
    let mut destination = Document::new();
    let imported = destination.import_node(&source, old_html).unwrap();
    assert!(destination.parent(imported).is_none());
    assert_eq!(
        destination.element_node(imported).unwrap().local_name(),
        "html"
    );
    assert_eq!(
        destination.get_attribute(old_html, "lang"),
        Err(DomError::ForeignNode)
    );
    let imported_p = destination
        .descendants(imported)
        .find(|id| destination.is_element_named(*id, Namespace::Html, "p"))
        .unwrap();
    assert_eq!(
        destination.text_content(imported_p).unwrap().as_deref(),
        Some("x")
    );
    assert!(destination.check_invariants().is_ok());
}

#[test]
fn should_get_and_set_text_content_for_every_node_kind() {
    let mut document = Document::new();
    let root = document.root();
    let html = element(&mut document, "html");
    let body = element(&mut document, "body");
    document.append_child(root, html).unwrap();
    document.append_child(html, body).unwrap();
    let text_a = document.create_text("a").unwrap();
    let comment = document.create_comment("ignored").unwrap();
    let nested = element(&mut document, "span");
    let text_b = document.create_text("b").unwrap();
    document.append_child(body, text_a).unwrap();
    document.append_child(body, comment).unwrap();
    document.append_child(body, nested).unwrap();
    document.append_child(nested, text_b).unwrap();
    let pi = document
        .create_processing_instruction("target", "data")
        .unwrap();
    let doctype = document
        .create_doctype(Doctype::new("html", None, None))
        .unwrap();

    assert_eq!(document.text_content(body), Ok(Some("ab".to_string())));
    assert_eq!(document.text_content(text_a), Ok(Some("a".to_string())));
    assert_eq!(
        document.text_content(comment),
        Ok(Some("ignored".to_string()))
    );
    assert_eq!(document.text_content(pi), Ok(Some("data".to_string())));
    assert_eq!(document.text_content(root), Ok(None));
    assert_eq!(document.text_content(doctype), Ok(None));
    assert_eq!(
        document.node(body).unwrap().text_content().as_deref(),
        Some("ab")
    );

    document.set_text_content(body, Some("replaced")).unwrap();
    assert_eq!(document.children(body).count(), 1);
    assert_eq!(
        document.text_content(body),
        Ok(Some("replaced".to_string()))
    );
    assert_eq!(document.parent(text_a), None);
    assert_eq!(document.parent(comment), None);
    assert_eq!(document.parent(nested), None);

    document.set_text_content(body, Some("")).unwrap();
    assert_eq!(document.children(body).count(), 0);
    assert_eq!(document.text_content(body), Ok(Some(String::new())));

    document.set_text_content(text_a, Some("new text")).unwrap();
    assert!(matches!(
        document.node(text_a).unwrap().data(),
        NodeData::Text(value) if value == "new text"
    ));
    document
        .set_text_content(comment, Some("new comment"))
        .unwrap();
    assert!(matches!(
        document.node(comment).unwrap().data(),
        NodeData::Comment(value) if value == "new comment"
    ));
    document.set_text_content(pi, Some("new data")).unwrap();
    assert_eq!(document.text_content(pi), Ok(Some("new data".to_string())));
    // Document and DocumentType setters do nothing.
    document.set_text_content(root, Some("ignored")).unwrap();
    document.set_text_content(doctype, Some("ignored")).unwrap();
    assert_eq!(document.text_content(root), Ok(None));
    assert_eq!(document.text_content(doctype), Ok(None));
    assert_eq!(document.node(root).unwrap().text_content(), None);
    assert!(document.check_invariants().is_ok());
}

#[test]
fn should_expose_document_metadata_and_title() {
    let mut document = parse_doc(
        "<!doctype html><html><head><title>Old</title></head><body><p>x</p></body></html>",
    );
    assert_eq!(document.title(), "Old");
    assert_eq!(document.url(), "about:blank");
    assert_eq!(document.ready_state(), ReadyState::Loading);
    assert_eq!(ReadyState::Interactive.as_str(), "interactive");
    document.set_url("https://example.invalid/page");
    document.set_ready_state(ReadyState::Complete);
    assert_eq!(document.url(), "https://example.invalid/page");
    assert_eq!(document.ready_state(), ReadyState::Complete);
    document.set_title("New").unwrap();
    assert_eq!(document.title(), "New");
    assert!(document.document_element().is_some());
    assert!(document.check_invariants().is_ok());

    let mut bare = Document::new();
    bare.set_title("Created").unwrap();
    assert_eq!(bare.title(), "Created");
    assert!(
        bare.descendants(bare.root())
            .any(|id| bare.is_element_named(id, Namespace::Html, "title"))
    );
    assert!(bare.check_invariants().is_ok());
}

#[test]
fn should_reject_foreign_handles_in_every_document_operation() {
    let mut first = Document::new();
    let mut second = Document::new();
    let first_html = element(&mut first, "html");
    let first_div = element(&mut first, "div");
    let first_text = first.create_text("x").unwrap();
    let first_template = first
        .create_template(Namespace::Html, "template", Vec::new())
        .unwrap();
    let first_fragment = first.create_fragment().unwrap();
    first.append_child(first.root(), first_html).unwrap();
    first.append_child(first_html, first_div).unwrap();
    first.append_child(first_div, first_text).unwrap();
    assert!(first.check_invariants().is_ok());

    let second_html = element(&mut second, "html");
    let second_div = element(&mut second, "div");
    second.append_child(second.root(), second_html).unwrap();
    second.append_child(second_html, second_div).unwrap();
    let local_text = second.create_text("local").unwrap();
    second.append_child(second_div, local_text).unwrap();
    let local_fragment = second.create_fragment().unwrap();
    let local_template = second
        .create_template(Namespace::Html, "template", Vec::new())
        .unwrap();
    let local_contents = second.template_contents(local_template).unwrap();
    assert!(second.check_invariants().is_ok());

    // Read paths return None or describe the owner mismatch.
    assert!(second.node(first_div).is_none());
    assert!(second.element_node(first_div).is_none());
    assert!(second.text_node(first_text).is_none());
    assert!(second.comment_node(first_div).is_none());
    assert!(second.doctype_node(first_div).is_none());
    assert!(second.fragment_node(first_fragment).is_none());
    assert!(second.element(first_div).is_none());
    assert!(second.document_element() != Some(first_html));
    assert_eq!(second.parent(first_div), None);
    assert_eq!(second.first_child(first_div), None);
    assert_eq!(second.last_child(first_div), None);
    assert_eq!(second.next_sibling(first_div), None);
    assert_eq!(second.previous_sibling(first_div), None);
    assert_eq!(second.template_contents(first_template), None);
    assert_eq!(second.children(first_div).count(), 0);
    assert_eq!(second.ancestors(first_div).count(), 0);
    assert_eq!(second.descendants(first_div).count(), 0);

    // Checked reads and attribute operations report ForeignNode.
    for result in [
        second.get_attribute(first_div, "id").map(|_| ()),
        second.has_attribute(first_div, "id").map(|_| ()),
        second.attribute_names(first_div).map(|_| ()),
        second.text_content(first_div).map(|_| ()),
        second.clone_node(first_div, false).map(|_| ()),
        second.shallow_clone_element(first_div).map(|_| ()),
        second.contains_node(first_html, first_div).map(|_| ()),
        second.set_attribute(first_div, "id", "y"),
        second.remove_attribute(first_div, "id"),
        second.set_text_content(first_div, Some("y")),
        second.append_text(first_text, "more"),
        second.remove_from_parent(first_div),
        second
            .add_attribute(first_div, Attribute::new("id", "y"))
            .map(|_| ()),
        second.set_template_contents(local_template, first_fragment),
        second.set_template_contents(first_template, local_contents),
        second.class_list(first_div).map(|_| ()),
        second.append_child(second_div, first_text),
        second.append_child(first_div, local_text),
        second.append_child(first_div, first_text),
        second.insert_before(second_div, first_div, local_text),
        second.insert_before(first_div, local_text, local_text),
        second.remove_child(second_div, first_text),
        second.remove_child(first_div, local_text),
        second.replace_child(second_div, local_text, first_text),
        second.replace_child(second_div, first_div, local_text),
        second.replace_child(first_div, local_text, local_text),
        second
            .add_event_listener(first_div, "click", Default::default(), |_| {})
            .map(|_| ()),
        second.remove_event_listener(first_div, "click", 1),
        second
            .dispatch_event(
                first_div,
                &mut vanta::dom::Event::new("click", Default::default()),
            )
            .map(|_| ()),
    ] {
        assert_eq!(
            result,
            Err(DomError::ForeignNode),
            "expected foreign-node error"
        );
    }

    // Local second-document operations still work and the tree is intact.
    second.set_attribute(second_div, "id", "local").unwrap();
    let local_span = element(&mut second, "span");
    second.append_child(second_div, local_span).unwrap();
    // Appending an empty fragment is a successful no-op.
    second.append_child(second_div, local_fragment).unwrap();
    assert_eq!(
        second.get_attribute(second_div, "id"),
        Ok(Some("local".to_string()))
    );
    assert_eq!(second.parent(local_fragment), None);
    assert_eq!(
        second.children(second_div).collect::<Vec<_>>(),
        vec![local_text, local_span]
    );
    assert!(second.check_invariants().is_ok());
    assert!(first.check_invariants().is_ok());
    assert_eq!(
        first.children(first_div).collect::<Vec<_>>(),
        vec![first_text]
    );
}

#[test]
fn should_insert_fragment_children_and_empty_the_fragment() {
    let mut document = Document::new();
    let parent = element(&mut document, "div");
    let fragment = document.create_fragment().unwrap();
    let a = element(&mut document, "a");
    let b = element(&mut document, "b");
    document.append_child(fragment, a).unwrap();
    document.append_child(fragment, b).unwrap();
    document.append_child(parent, fragment).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![a, b]);
    assert_eq!(document.children(fragment).count(), 0);
    assert_eq!(document.parent(fragment), None);

    let c = element(&mut document, "c");
    let second_fragment = document.create_fragment().unwrap();
    document.append_child(second_fragment, c).unwrap();
    document.insert_before(parent, second_fragment, b).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![a, c, b]);
    assert_eq!(document.children(second_fragment).count(), 0);

    let d = element(&mut document, "d");
    let replace_fragment = document.create_fragment().unwrap();
    document.append_child(replace_fragment, d).unwrap();
    document.replace_child(parent, replace_fragment, c).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![a, d, b]);
    assert_eq!(document.parent(c), None);
    assert_eq!(document.children(replace_fragment).count(), 0);
    assert!(document.check_invariants().is_ok());

    // A fragment cannot be inserted into itself or into its own descendant.
    let outer = document.create_fragment().unwrap();
    let inside = element(&mut document, "span");
    document.append_child(outer, inside).unwrap();
    assert_eq!(
        document.append_child(outer, outer),
        Err(DomError::HierarchyViolation)
    );
    let nested_fragment = document.create_fragment().unwrap();
    document.append_child(nested_fragment, inside).unwrap();
    let parent_inside = element(&mut document, "p");
    document.append_child(inside, parent_inside).unwrap();
    // `inside` is now a child of nested_fragment; inserting nested_fragment
    // into `parent_inside` would create a cycle.
    assert_eq!(
        document.append_child(parent_inside, nested_fragment),
        Err(DomError::HierarchyViolation)
    );
    assert!(document.check_invariants().is_ok());

    // Document fragment insertion respects document child constraints.
    let doc_fragment = document.create_fragment().unwrap();
    let first_html = element(&mut document, "html");
    let second_html = element(&mut document, "html");
    document.append_child(doc_fragment, first_html).unwrap();
    document.append_child(doc_fragment, second_html).unwrap();
    assert_eq!(
        document.append_child(document.root(), doc_fragment),
        Err(DomError::DuplicateDocumentElement)
    );
    assert_eq!(document.parent(first_html), Some(doc_fragment));
    assert!(document.check_invariants().is_ok());
}

#[test]
fn should_return_standard_exception_names_for_dom_errors() {
    assert_eq!(DomError::UnknownNode.exception_name(), "NotFoundError");
    assert_eq!(DomError::ForeignNode.exception_name(), "WrongDocumentError");
    assert_eq!(
        DomError::HierarchyViolation.exception_name(),
        "HierarchyRequestError"
    );
    assert_eq!(
        DomError::NoModificationAllowed.exception_name(),
        "NoModificationAllowedError"
    );
    assert_eq!(DomError::NotCloneable.exception_name(), "NotSupportedError");
    assert_eq!(
        DomError::EventDispatchInProgress.exception_name(),
        "InvalidStateError"
    );
}
