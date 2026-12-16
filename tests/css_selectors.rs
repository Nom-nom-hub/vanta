use vanta::css::{
    CssErrorKind, MatchContext, MatchError, MatchOptions, SelectorList, Specificity,
    matches_selector, matches_selector_list, matches_selector_list_with_options,
    matches_selector_with_options, parse_selector, parse_selector_list,
};
use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;

const HTML: &str = r#"<!doctype html><html><body>
<div id="main" class="card hero" data-x="Foo bar" lang="en-US" data-empty="">
  <p id="p1" class="item first">one</p>
  <span id="s1" class="item">two</span>
  <p id="p2" class="item">three</p>
  <p id="p3"></p>
  <ul id="list"><li id="l1">1</li><li id="l2" class="mid">2</li><li id="l3">3</li><li id="l4">4</li></ul>
  <div id="types"><h2 id="h1"></h2><p id="pp1"></p><h2 id="h2" class="second"></h2><p id="pp2"></p></div>
  <div id="single"><span id="only"></span></div>
  <input id="in1" type="checkbox" checked="" disabled="">
  <input id="in2" type="text">
  <select id="sel"><option id="opt1" selected="">a</option><option id="opt2">b</option></select>
  <a id="a1" href="/x">link</a>
  <a id="a2">no href</a>
  <div id="empty1"></div>
  <div id="empty2"><!--comment--></div>
  <div id="empty3"> </div>
  <div id="empty4"><span></span></div>
</div>
</body></html>"#;

fn document() -> Document {
    let parsed = parse_document(HTML);
    assert!(
        parsed.errors.is_empty(),
        "HTML fixture errors: {:?}",
        parsed.errors
    );
    parsed.document
}

fn by_id(document: &Document, id: &str) -> NodeId {
    document
        .descendants(document.root())
        .find(|node| {
            document
                .element(*node)
                .is_some_and(|element| element.attribute("id") == Some(id))
        })
        .unwrap_or_else(|| panic!("missing element #{id}"))
}

fn matches(document: &Document, node: NodeId, selector: &str) -> bool {
    let selector = parse_selector(selector).expect("selector should parse");
    matches_selector(document, node, &selector, &MatchContext::new()).expect("matching")
}

#[test]
fn should_compute_specificity_per_selector_rules() {
    assert_eq!(
        parse_selector("#main .card > a:hover")
            .unwrap()
            .specificity(),
        Specificity::new(1, 2, 1)
    );
    assert_eq!(
        parse_selector("ul li:nth-child(2n+1)")
            .unwrap()
            .specificity(),
        Specificity::new(0, 1, 2)
    );
    assert_eq!(
        parse_selector("*").unwrap().specificity(),
        Specificity::new(0, 0, 0)
    );
    assert_eq!(
        parse_selector("div#id.a[href]").unwrap().specificity(),
        Specificity::new(1, 2, 1)
    );
    assert_eq!(
        parse_selector(":where(#x).a").unwrap().specificity(),
        Specificity::new(0, 1, 0)
    );
    assert_eq!(
        parse_selector(":is(#x, .a)").unwrap().specificity(),
        Specificity::new(1, 0, 0)
    );
    assert_eq!(
        parse_selector(":not(.a, #x)").unwrap().specificity(),
        Specificity::new(1, 0, 0)
    );
    assert_eq!(
        parse_selector(":where(#x):not(.a)").unwrap().specificity(),
        Specificity::new(0, 1, 0)
    );
    assert_eq!(
        parse_selector_list("div, #a").unwrap().specificity(),
        vec![Specificity::new(0, 0, 1), Specificity::new(1, 0, 0)]
    );
}

#[test]
fn should_reject_invalid_and_unsupported_selectors() {
    assert!(parse_selector_list("div,").is_err());
    assert!(parse_selector_list(":not()").is_err());
    assert!(parse_selector_list("#1").is_err());
    assert!(parse_selector_list("[a=]").is_err());
    assert!(parse_selector_list("div >").is_err());
    assert_eq!(
        parse_selector(".x:unknown").unwrap_err().kind,
        CssErrorKind::UnsupportedSelector
    );
    assert_eq!(
        parse_selector("div::before").unwrap_err().kind,
        CssErrorKind::UnsupportedSelector
    );
    // Forgiving lists drop invalid branches.
    let list = parse_selector_list(":is(div, :unknown, ::bad)").unwrap();
    assert_eq!(list.selectors.len(), 1);
    let where_list = parse_selector_list(":where()").unwrap();
    assert_eq!(where_list.selectors.len(), 1);
    // Invalid selector list is rejected as a whole.
    assert!(parse_selector_list("div, :unknown").is_err());

    // Deep nesting is bounded.
    let mut nested = "div".to_string();
    for _ in 0..40 {
        nested = format!(":is({nested})");
    }
    assert_eq!(
        parse_selector(&nested).unwrap_err().kind,
        CssErrorKind::LimitExceeded
    );
}

#[test]
fn should_match_types_classes_ids_and_attributes() {
    let document = document();
    let main = by_id(&document, "main");
    let p1 = by_id(&document, "p1");
    assert!(matches(&document, main, "div"));
    assert!(matches(&document, main, "DIV"));
    assert!(matches(&document, main, "*"));
    assert!(matches(&document, main, ".card"));
    assert!(matches(&document, main, ".card.hero"));
    assert!(!matches(&document, main, ".missing"));
    assert!(matches(&document, main, "#main"));
    assert!(matches(&document, p1, "p.item.first"));
    assert!(matches(&document, main, "[data-x]"));
    assert!(!matches(&document, main, "[missing]"));
    assert!(matches(&document, main, "[data-x=\"Foo bar\"]"));
    assert!(matches(&document, main, "[data-x~=\"bar\"]"));
    assert!(!matches(&document, main, "[data-x~=\"foo\"]"));
    assert!(matches(&document, main, "[lang|=\"en\"]"));
    assert!(!matches(&document, main, "[lang|=\"US\"]"));
    assert!(matches(&document, main, "[data-x^=\"Foo\"]"));
    assert!(matches(&document, main, "[data-x$=\"bar\"]"));
    assert!(matches(&document, main, "[data-x*=\"o b\"]"));
    assert!(!matches(&document, main, "[data-x*=\"\"]"));
    assert!(!matches(&document, main, "[data-empty^=\"\"]"));
    assert!(matches(&document, main, "[data-x=\"foo BAR\" i]"));
    assert!(!matches(&document, main, "[data-x=\"foo BAR\"]"));
    assert!(matches(&document, main, "[data-x=\"Foo bar\" s]"));
    assert!(!matches(&document, main, "[lang=\"en-us\" s]"));
    assert!(matches(&document, main, "[lang=\"EN-us\" i]"));
    // HTML attribute names match ASCII case-insensitively.
    assert!(matches(&document, main, "[DATA-X]"));
}

#[test]
fn should_match_all_combinators() {
    let document = document();
    let p1 = by_id(&document, "p1");
    let p2 = by_id(&document, "p2");
    let p3 = by_id(&document, "p3");
    let s1 = by_id(&document, "s1");
    assert!(matches(&document, p1, "#main p"));
    assert!(matches(&document, p1, "#main > p"));
    assert!(!matches(&document, p1, "#main > p > p"));
    assert!(matches(&document, p1, "body #main > p.item"));
    assert!(matches(&document, s1, "p + span"));
    assert!(!matches(&document, s1, "span + span"));
    assert!(!matches(&document, p2, "p + p"));
    assert!(matches(&document, p3, "p + p"));
    assert!(matches(&document, p2, "p ~ p"));
    assert!(matches(&document, p3, "p ~ p"));
    assert!(matches(&document, p2, "span + p"));
    assert!(!matches(&document, p1, "p ~ p"));
    assert!(matches(&document, p1, "#main > p:first-child"));
    assert!(matches(
        &document,
        by_id(&document, "only"),
        "#single > span:only-child"
    ));
    assert!(!matches(
        &document,
        by_id(&document, "h2"),
        "#types > h2:only-of-type"
    ));
}

#[test]
fn should_match_structural_and_nth_pseudo_classes() {
    let document = document();
    let l1 = by_id(&document, "l1");
    let l2 = by_id(&document, "l2");
    let l3 = by_id(&document, "l3");
    let l4 = by_id(&document, "l4");
    assert!(matches(&document, l1, "li:first-child"));
    assert!(!matches(&document, l2, "li:first-child"));
    assert!(matches(&document, l4, "li:last-child"));
    assert!(!matches(&document, l3, "li:last-child"));
    assert!(matches(&document, l1, "li:nth-child(odd)"));
    assert!(matches(&document, l2, "li:nth-child(even)"));
    assert!(matches(&document, l2, "li:nth-child(2n)"));
    assert!(matches(&document, l4, "li:nth-child(2n)"));
    assert!(!matches(&document, l3, "li:nth-child(2n)"));
    assert!(matches(&document, l3, "li:nth-child(2n+1)"));
    assert!(matches(&document, l3, "li:nth-last-child(2)"));
    assert!(matches(&document, l4, "li:nth-last-child(1)"));
    assert!(!matches(&document, l1, "li:nth-last-child(2)"));
    assert!(matches(&document, l2, "li:nth-child(-n+2)"));
    assert!(!matches(&document, l3, "li:nth-child(-n+2)"));

    let h1 = by_id(&document, "h1");
    let h2 = by_id(&document, "h2");
    let pp1 = by_id(&document, "pp1");
    let pp2 = by_id(&document, "pp2");
    assert!(matches(&document, h1, "h2:first-of-type"));
    assert!(matches(&document, h2, "h2:last-of-type"));
    assert!(matches(&document, h2, "h2:nth-of-type(2)"));
    assert!(!matches(&document, h1, "h2:nth-of-type(2)"));
    assert!(matches(&document, pp1, "p:first-of-type"));
    assert!(matches(&document, pp2, "p:last-of-type"));
    assert!(matches(&document, pp2, "p:nth-last-of-type(1)"));
    assert!(matches(
        &document,
        by_id(&document, "only"),
        "#single > span:only-of-type"
    ));
    assert!(matches(
        &document,
        by_id(&document, "only"),
        "#single > span:only-child"
    ));
    assert!(matches(
        &document,
        by_id(&document, "s1"),
        "span:only-of-type"
    ));
}

#[test]
fn should_match_root_empty_dynamic_form_link_and_logical_pseudos() {
    let document = document();
    let html = document.document_element().unwrap();
    let main = by_id(&document, "main");
    let p1 = by_id(&document, "p1");
    let p2 = by_id(&document, "p2");
    let s1 = by_id(&document, "s1");
    assert!(matches(&document, html, ":root"));
    assert!(!matches(&document, main, ":root"));
    assert!(matches(
        &document,
        by_id(&document, "empty1"),
        "#empty1:empty"
    ));
    assert!(matches(
        &document,
        by_id(&document, "empty2"),
        "#empty2:empty"
    ));
    assert!(!matches(
        &document,
        by_id(&document, "empty3"),
        "#empty3:empty"
    ));
    assert!(!matches(
        &document,
        by_id(&document, "empty4"),
        "#empty4:empty"
    ));

    assert!(matches(
        &document,
        by_id(&document, "in1"),
        "input:disabled"
    ));
    assert!(!matches(
        &document,
        by_id(&document, "in1"),
        "input:enabled"
    ));
    assert!(matches(&document, by_id(&document, "in2"), "input:enabled"));
    assert!(matches(&document, by_id(&document, "in1"), "input:checked"));
    assert!(!matches(
        &document,
        by_id(&document, "in2"),
        "input:checked"
    ));
    assert!(matches(
        &document,
        by_id(&document, "opt1"),
        "option:checked"
    ));
    assert!(!matches(
        &document,
        by_id(&document, "opt2"),
        "option:checked"
    ));

    assert!(matches(&document, by_id(&document, "a1"), "a:any-link"));
    assert!(matches(&document, by_id(&document, "a1"), "a:link"));
    assert!(!matches(&document, by_id(&document, "a2"), "a:any-link"));
    assert!(!matches(&document, by_id(&document, "a2"), "a:link"));

    let mut context = MatchContext::new();
    let selector_hover = parse_selector("*:hover").unwrap();
    let selector_focus = parse_selector("*:focus").unwrap();
    let selector_active = parse_selector("*:active").unwrap();
    let selector_visited = parse_selector(":visited").unwrap();
    assert!(!matches_selector(&document, main, &selector_hover, &context).unwrap());
    assert!(!matches_selector(&document, main, &selector_focus, &context).unwrap());
    assert!(!matches_selector(&document, main, &selector_active, &context).unwrap());
    assert!(!matches_selector(&document, main, &selector_visited, &context).unwrap());
    context.hovered.insert(main);
    context.focused.insert(main);
    context.active.insert(main);
    context.visited.insert(main);
    assert!(matches_selector(&document, main, &selector_hover, &context).unwrap());
    assert!(matches_selector(&document, main, &selector_focus, &context).unwrap());
    assert!(matches_selector(&document, main, &selector_active, &context).unwrap());
    assert!(matches_selector(&document, main, &selector_visited, &context).unwrap());

    assert!(!matches(&document, p1, ":not(.item)"));
    assert!(matches(&document, p1, ":not(.missing)"));
    assert!(!matches(&document, p1, "li:not(:first-child)"));
    assert!(matches(
        &document,
        by_id(&document, "l2"),
        "li:not(:first-child)"
    ));
    assert!(matches(&document, p1, ":is(#p1, #missing)"));
    assert!(matches(&document, p1, ":where(.item)"));
    assert!(matches(&document, p1, ":is(#main > p)"));
    assert!(matches(&document, p1, "p:not(span):not(.missing)"));
    let list = parse_selector_list("p, span").unwrap();
    assert!(matches_selector_list(&document, s1, &list, &MatchContext::new()).unwrap());
    assert!(
        !matches_selector_list(
            &document,
            main,
            &parse_selector_list("p, span").unwrap(),
            &MatchContext::new()
        )
        .unwrap()
    );
    let _ = p2;
}

#[test]
fn should_return_typed_match_errors_and_enforce_visit_budget() {
    let document = document();
    let p1 = by_id(&document, "p1");
    let selector = parse_selector("#main p").unwrap();
    let options = MatchOptions { max_visits: 1 };
    assert_eq!(
        matches_selector_with_options(&document, p1, &selector, &MatchContext::new(), &options),
        Err(MatchError::BudgetExceeded)
    );
    assert_eq!(
        matches_selector_list_with_options(
            &document,
            p1,
            &SelectorList {
                selectors: vec![selector.clone()],
            },
            &MatchContext::new(),
            &options
        ),
        Err(MatchError::BudgetExceeded)
    );

    let text_parent = by_id(&document, "p1");
    let text = document
        .children(text_parent)
        .find(|node| document.element(*node).is_none())
        .unwrap();
    assert_eq!(
        matches_selector(&document, text, &selector, &MatchContext::new()),
        Err(MatchError::NotAnElement(text))
    );

    let other = parse_document("<div id=x></div>").document;
    let foreign = by_id(&other, "x");
    assert_eq!(
        matches_selector(&document, foreign, &selector, &MatchContext::new()),
        Err(MatchError::ForeignNode(foreign))
    );
}
