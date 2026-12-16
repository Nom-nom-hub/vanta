use vanta::dom::{
    Attribute, AttributeNamespace, Doctype, Document, DomError, Namespace, NodeData,
    ProcessingInstruction, QuirksMode,
};

fn element(document: &mut Document, name: &str) -> vanta::dom::NodeId {
    document
        .create_element(Namespace::Html, name, Vec::new())
        .expect("create element")
}

#[test]
fn should_build_and_walk_an_arena_tree() {
    let mut document = Document::new();
    let root = document.root();
    assert_eq!(document.len(), 1);
    assert!(!document.is_empty());
    assert_eq!(document.quirks_mode(), QuirksMode::NoQuirks);

    let doctype = document
        .create_doctype(Doctype::new("html", None, None))
        .unwrap();
    let html = element(&mut document, "html");
    let body = element(&mut document, "body");
    let text = document.create_text("hello").unwrap();

    document.append_child(root, doctype).unwrap();
    document.append_child(root, html).unwrap();
    document.append_child(html, body).unwrap();
    document.append_child(body, text).unwrap();

    assert_eq!(document.document_element(), Some(html));
    assert_eq!(
        document.children(root).collect::<Vec<_>>(),
        vec![doctype, html]
    );
    assert_eq!(
        document.ancestors(text).collect::<Vec<_>>(),
        vec![body, html, root]
    );
    assert_eq!(document.parent(body), Some(html));
    assert_eq!(document.first_child(body), Some(text));
    assert_eq!(document.last_child(body), Some(text));
    assert_eq!(document.previous_sibling(html), Some(doctype));
    assert_eq!(document.next_sibling(doctype), Some(html));
    assert!(matches!(
        document.node(text).map(|node| node.data()),
        Some(NodeData::Text(value)) if value == "hello"
    ));
    assert!(document.check_invariants().is_ok());
}

#[test]
fn should_create_every_node_kind_and_keep_children_of_leaves_empty() {
    let mut document = Document::new();
    let comment = document.create_comment("a comment").unwrap();
    let pi = document
        .create_processing_instruction("target", "data")
        .unwrap();
    let fragment = document.create_fragment().unwrap();
    let text = document.create_text("t").unwrap();

    assert!(matches!(
        document.node(comment).map(|node| node.data()),
        Some(NodeData::Comment(value)) if value == "a comment"
    ));
    assert!(matches!(
        document.node(pi).map(|node| node.data()),
        Some(NodeData::ProcessingInstruction(
            ProcessingInstruction { .. }
        ))
    ));
    if let Some(NodeData::ProcessingInstruction(instruction)) = document.node(pi).map(|n| n.data())
    {
        assert_eq!(instruction.target(), "target");
        assert_eq!(instruction.data(), "data");
    }
    assert!(matches!(
        document.node(fragment).map(|node| node.data()),
        Some(NodeData::DocumentFragment)
    ));

    for leaf in [comment, pi, text] {
        assert_eq!(
            document.append_child(leaf, fragment),
            Err(DomError::NotAContainer)
        );
    }
    assert!(document.check_invariants().is_ok());
}

#[test]
fn should_enforce_document_and_hierarchy_rules_atomically() {
    let mut document = Document::new();
    let root = document.root();
    let first = element(&mut document, "html");
    let second = element(&mut document, "html");
    let child = element(&mut document, "body");
    let text = document.create_text("x").unwrap();
    let doctype = document
        .create_doctype(Doctype::new("html", None, None))
        .unwrap();
    let fragment = document.create_fragment().unwrap();

    assert_eq!(
        document.append_child(root, text),
        Err(DomError::HierarchyViolation)
    );
    assert_eq!(
        document.append_child(child, doctype),
        Err(DomError::DoctypeOutsideDocument)
    );
    let fragment_child = element(&mut document, "p");
    document.append_child(fragment, fragment_child).unwrap();
    document.append_child(child, fragment).unwrap();
    assert_eq!(document.parent(fragment_child), Some(child));
    assert_eq!(document.parent(fragment), None);
    assert_eq!(document.children(fragment).count(), 0);
    document.remove_child(child, fragment_child).unwrap();
    assert_eq!(
        document.append_child(first, first),
        Err(DomError::HierarchyViolation)
    );

    document.append_child(root, first).unwrap();
    assert_eq!(
        document.append_child(root, second),
        Err(DomError::DuplicateDocumentElement)
    );
    assert_eq!(
        document.insert_before(root, child, text),
        Err(DomError::ReferenceNotChild)
    );
    assert_eq!(document.remove_child(child, text), Err(DomError::NotAChild));

    document.append_child(first, child).unwrap();
    assert_eq!(
        document.append_child(child, first),
        Err(DomError::HierarchyViolation)
    );

    // Failed operations leave the tree unchanged.
    assert!(document.check_invariants().is_ok());
    assert_eq!(document.children(root).collect::<Vec<_>>(), vec![first]);
}

#[test]
fn should_insert_move_and_remove_children_with_correct_links() {
    let mut document = Document::new();
    let root = document.root();
    let parent = element(&mut document, "div");
    let a = element(&mut document, "a");
    let b = element(&mut document, "b");
    let c = element(&mut document, "c");
    document.append_child(root, parent).unwrap();

    document.append_child(parent, a).unwrap();
    document.append_child(parent, c).unwrap();
    document.insert_before(parent, b, c).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![a, b, c]);

    // Inserting a node before itself is a no-op.
    document.insert_before(parent, b, b).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![a, b, c]);

    // Moving an existing child updates both lists.
    document.insert_before(parent, c, a).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![c, a, b]);
    assert_eq!(document.first_child(parent), Some(c));
    assert_eq!(document.last_child(parent), Some(b));

    document.remove_child(parent, a).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![c, b]);
    assert_eq!(document.parent(a), None);
    assert_eq!(document.previous_sibling(a), None);
    assert_eq!(document.next_sibling(a), None);

    document.remove_from_parent(c).unwrap();
    document.remove_from_parent(c).unwrap();
    assert_eq!(document.children(parent).collect::<Vec<_>>(), vec![b]);
    assert!(document.check_invariants().is_ok());
}

#[test]
fn should_clone_elements_shallowly_with_their_attributes() {
    let mut document = Document::new();
    let original = document
        .create_element(
            Namespace::Html,
            "div",
            vec![
                Attribute::new("id", "x"),
                Attribute::namespaced(Some("xlink"), "href", AttributeNamespace::XLink, "target"),
            ],
        )
        .unwrap();
    let child = element(&mut document, "span");
    document.append_child(original, child).unwrap();

    let clone = document.shallow_clone_element(original).unwrap();
    assert_ne!(clone, original);
    assert_ne!(clone, child);
    let cloned = document.element(clone).unwrap();
    assert_eq!(cloned.local_name(), "div");
    assert_eq!(cloned.attributes().len(), 2);
    assert_eq!(cloned.attribute("id"), Some("x"));
    assert_eq!(document.children(clone).count(), 0);

    let text = document.create_text("x").unwrap();
    assert_eq!(
        document.shallow_clone_element(text),
        Err(DomError::NotAnElement)
    );
}

#[test]
fn should_add_attributes_without_duplicates_and_keep_namespace_identity() {
    let mut document = Document::new();
    let div = element(&mut document, "div");
    let text = document.create_text("x").unwrap();

    assert_eq!(
        document.add_attribute(text, Attribute::new("id", "x")),
        Err(DomError::NotAnElement)
    );
    assert_eq!(
        document.add_attribute(div, Attribute::new("id", "first")),
        Ok(true)
    );
    assert_eq!(
        document.add_attribute(div, Attribute::new("id", "second")),
        Ok(false)
    );
    assert_eq!(
        document.add_attribute(
            div,
            Attribute::namespaced(None::<String>, "id", AttributeNamespace::Xml, "third")
        ),
        Ok(true)
    );

    let attributes = document.element(div).unwrap().attributes();
    assert_eq!(attributes.len(), 2);
    assert_eq!(attributes[0].value(), "first");
    assert_eq!(attributes[0].qualified_name(), "id");
    assert_eq!(attributes[1].name(), "id");
    assert_eq!(attributes[1].prefix(), None);
    assert_eq!(attributes[1].namespace(), Some(AttributeNamespace::Xml));
    assert_eq!(attributes[1].qualified_name(), "id");

    let xlink = Attribute::namespaced(
        Some("xlink"),
        "href",
        AttributeNamespace::XLink,
        "https://example.invalid/",
    );
    assert_eq!(xlink.name(), "href");
    assert_eq!(xlink.prefix(), Some("xlink"));
    assert_eq!(xlink.namespace(), Some(AttributeNamespace::XLink));
    assert_eq!(xlink.qualified_name(), "xlink:href");
    assert_eq!(
        AttributeNamespace::XLink.as_str(),
        "http://www.w3.org/1999/xlink"
    );
    assert_eq!(
        AttributeNamespace::Xml.as_str(),
        "http://www.w3.org/XML/1998/namespace"
    );
    assert_eq!(
        AttributeNamespace::XmlNs.as_str(),
        "http://www.w3.org/2000/xmlns/"
    );
}

#[test]
fn should_keep_template_contents_detached_and_unique() {
    let mut document = Document::new();
    let template = document
        .create_template(Namespace::Html, "template", vec![Attribute::new("id", "t")])
        .unwrap();
    let contents = document.template_contents(template).unwrap();
    assert!(matches!(
        document.node(contents).map(|node| node.data()),
        Some(NodeData::DocumentFragment)
    ));
    assert_eq!(document.parent(contents), None);

    let child = element(&mut document, "p");
    document.append_child(contents, child).unwrap();
    assert_eq!(document.parent(child), Some(contents));

    let normal = element(&mut document, "div");
    assert_eq!(
        document.set_template_contents(normal, contents),
        Err(DomError::NotATemplateElement)
    );
    let other_fragment = document.create_fragment().unwrap();
    assert_eq!(
        document.set_template_contents(template, other_fragment),
        Err(DomError::TemplateContentsAlreadySet)
    );

    let second = document
        .create_template(Namespace::Html, "template", Vec::new())
        .unwrap();
    let second_contents = document.template_contents(second).unwrap();
    let third = document
        .create_template(Namespace::Html, "template", Vec::new())
        .unwrap();
    // Every template gets its own fragment at creation, so setting contents
    // on another template reports the already-set error first.
    assert_eq!(
        document.set_template_contents(third, second_contents),
        Err(DomError::TemplateContentsAlreadySet)
    );
    assert!(document.template_contents(third).is_some());
    assert!(document.check_invariants().is_ok());
}

#[test]
fn should_build_and_drop_a_deep_chain_without_recursion() {
    let mut document = Document::new();
    let root = document.root();
    let html = element(&mut document, "html");
    document.append_child(root, html).unwrap();
    let mut current = html;
    for _ in 0..4_000 {
        let node = element(&mut document, "div");
        document.append_child(current, node).unwrap();
        current = node;
    }
    assert!(document.check_invariants().is_ok());
    assert_eq!(document.len(), 4_002);
    drop(document);
}

#[test]
fn should_reject_non_template_creation_and_invalid_doctype_placement() {
    let mut document = Document::new();
    assert_eq!(
        document.create_template(Namespace::Html, "div", Vec::new()),
        Err(DomError::NotATemplateElement)
    );
    assert_eq!(
        document.create_template(Namespace::Svg, "template", Vec::new()),
        Err(DomError::NotATemplateElement)
    );

    let text = document.create_text("x").unwrap();
    assert!(matches!(
        document.node(text).map(|node| node.data()),
        Some(NodeData::Text(value)) if value == "x"
    ));
    assert!(document.check_invariants().is_ok());

    // The document keeps the last quirks mode set.
    document.set_quirks_mode(QuirksMode::Quirks);
    assert_eq!(document.quirks_mode(), QuirksMode::Quirks);
    document.set_quirks_mode(QuirksMode::LimitedQuirks);
    assert_eq!(document.quirks_mode(), QuirksMode::LimitedQuirks);
}
