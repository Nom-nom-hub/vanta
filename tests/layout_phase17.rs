use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::layout::{
    BoxKind, LayoutDiagnosticKind, LayoutTree, SimpleFontMetrics, Size, layout_document,
};
use vanta::style::{
    MatchContext, MediaContext, Origin, StyleTree, compute_styles, default_user_agent_stylesheet,
    parse_stylesheet,
};

fn build(html: &str, css: &str) -> (Document, StyleTree) {
    let source = format!("<!doctype html><html><body>{html}</body></html>");
    let parsed = parse_document(&source);
    assert!(parsed.errors.is_empty(), "html errors: {:?}", parsed.errors);
    let document = parsed.document;
    let sheet = parse_stylesheet(css, Origin::Author);
    assert!(
        sheet.diagnostics.is_empty(),
        "css diagnostics: {:?}",
        sheet.diagnostics
    );
    let styles = compute_styles(
        &document,
        &[default_user_agent_stylesheet(), sheet],
        &MediaContext::default(),
        &MatchContext::new(),
    )
    .expect("styles");
    (document, styles)
}

fn layout_with(html: &str, css: &str, width: f32, height: f32) -> (Document, LayoutTree) {
    let (document, styles) = build(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(width, height),
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    (document, tree)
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

const RESET: &str = "html, body { display: block; margin: 0; padding: 0; }";

#[test]
fn should_split_inline_box_around_block_descendant() {
    let css = format!(
        "{RESET} #row {{ width: 200px; }} #link {{ color: blue; }} #block {{ height: 20px; }}"
    );
    let html = r#"<div id="row"><a id="link"><span id="before">before</span><div id="block">block</div><span id="after">after</span></a></div>"#;
    let (document, tree) = layout_with(html, &css, 300.0, 200.0);
    assert!(
        tree.diagnostics
            .iter()
            .all(|diagnostic| diagnostic.kind != LayoutDiagnosticKind::UnsupportedBlockInsideInline),
        "inline/block splitting must not emit diagnostics: {:?}",
        tree.diagnostics
    );
    let block = tree
        .box_for_node(by_id(&document, "block"))
        .expect("block box");
    assert_eq!(block.kind, BoxKind::Block);
    // Block child is hoisted into block flow and fills its parent width,
    // rather than shrink-to-fit as an inline-block.
    assert!((block.border_box.x - 0.0).abs() < 0.05);
    assert!((block.border_box.width - 200.0).abs() < 0.05);
    assert!((block.border_box.height - 20.0).abs() < 0.05);

    let before = tree
        .box_for_node(by_id(&document, "before"))
        .expect("before");
    let after = tree.box_for_node(by_id(&document, "after")).expect("after");
    assert!(
        before.border_box.bottom() <= block.border_box.y + 0.05,
        "inline content before the block must stay above it: before={:?} block={:?}",
        before.border_box,
        block.border_box
    );
    assert!(
        after.border_box.y >= block.border_box.bottom() - 0.05,
        "inline content after the block must flow below it: after={:?} block={:?}",
        after.border_box,
        block.border_box
    );
    assert!(
        after.border_box.y > before.border_box.y,
        "post-block inline fragment must be on a later line"
    );
}

#[test]
fn should_fill_grid_card_inside_inline_anchor_without_shrink_to_fit() {
    let css = format!(
        "{RESET} #cell {{ width: 244px; }} #card {{ display: grid; grid-template-columns: 1fr; }} #media {{ height: 120px; }} #title {{ height: 40px; }}"
    );
    let html = r#"<div id="cell"><a id="link"><div id="card"><div id="media"></div><div id="title">Story title</div></div></a></div>"#;
    let (document, tree) = layout_with(html, &css, 1024.0, 768.0);
    assert!(
        tree.diagnostics
            .iter()
            .all(|diagnostic| diagnostic.kind != LayoutDiagnosticKind::UnsupportedBlockInsideInline)
    );
    let card = tree.box_for_node(by_id(&document, "card")).expect("card");
    assert_eq!(card.kind, BoxKind::Grid);
    assert!(
        (card.border_box.width - 244.0).abs() < 0.05,
        "card width={}",
        card.border_box.width
    );
    assert!((card.border_box.bottom() - 160.0).abs() < 0.05);
    assert!(
        card.border_box.right() <= 244.05,
        "card must not extend past the cell"
    );
}

#[test]
fn should_split_nested_inline_boxes_around_blocks_without_diagnostics() {
    let css = format!(
        "{RESET} #outer {{ width: 300px; }} #inner {{ display: inline; }} #block {{ width: 120px; height: 24px; }}"
    );
    let html = r#"<div id="outer"><a id="a"><span id="inner">left<div id="block"></div>right</span></a></div>"#;
    let (document, tree) = layout_with(html, &css, 400.0, 300.0);
    assert!(
        tree.diagnostics
            .iter()
            .all(|diagnostic| diagnostic.kind != LayoutDiagnosticKind::UnsupportedBlockInsideInline),
        "nested inline/block splitting must not emit diagnostics: {:?}",
        tree.diagnostics
    );
    let block = tree.box_for_node(by_id(&document, "block")).expect("block");
    assert_eq!(block.kind, BoxKind::Block);
    assert!((block.border_box.width - 120.0).abs() < 0.05);
    assert!((block.border_box.height - 24.0).abs() < 0.05);
}
