use std::collections::HashMap;

use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::layout::{
    BoxKind, LayoutOptions, LayoutTree, Point, SimpleFontMetrics, Size, layout_document,
    layout_document_with_options,
};
use vanta::style::{
    ComputedLengthPercentage, GridBreadth, GridTrack, MatchContext, MediaContext, Origin,
    StyleTree, compute_styles, default_user_agent_stylesheet, parse_stylesheet,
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

fn bounds(tree: &LayoutTree, document: &Document, id: &str) -> (f32, f32, f32, f32) {
    let layout_box = tree
        .box_for_node(by_id(document, id))
        .unwrap_or_else(|| panic!("missing box for #{id}"));
    (
        layout_box.border_box.x,
        layout_box.border_box.y,
        layout_box.border_box.width,
        layout_box.border_box.height,
    )
}

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.05,
        "expected {expected}, got {actual}"
    );
}

const RESET: &str = "html, body { display: block; margin: 0; padding: 0; }";

#[test]
fn should_parse_min_max_content_and_fit_content_tracks() {
    let (document, styles) = build(
        "<div id=\"g\"></div>",
        "html, body { margin: 0; } #g { display: grid; grid-template-columns: min-content max-content fit-content(50px) minmax(min-content, 1fr); }",
    );
    let node = by_id(&document, "g");
    let columns = &styles.get(node).expect("style").grid_template_columns;
    assert_eq!(columns.len(), 4);
    assert_eq!(columns[0], GridTrack::Breadth(GridBreadth::MinContent));
    assert_eq!(columns[1], GridTrack::Breadth(GridBreadth::MaxContent));
    assert_eq!(
        columns[2],
        GridTrack::Breadth(GridBreadth::FitContent(ComputedLengthPercentage::Px(50.0)))
    );
    assert!(matches!(
        &columns[3],
        GridTrack::Breadth(GridBreadth::MinMax(min, max))
            if **min == GridBreadth::MinContent && **max == GridBreadth::Fr(1.0)
    ));
}

#[test]
fn should_size_intrinsic_and_fit_content_grid_columns() {
    let css = format!(
        "{RESET} #g {{ display: grid; width: 300px; grid-template-columns: min-content max-content fit-content(30px); }}"
    );
    let html = r#"<div id="g"><div id="a">aa bb cc</div><div id="b">aa bb cc</div><div id="c">aa bb cc</div></div>"#;
    let (document, tree) = layout_with(html, &css, 400.0, 200.0);
    let (ax, _, aw, _) = bounds(&tree, &document, "a");
    let (bx, _, bw, _) = bounds(&tree, &document, "b");
    let (cx, _, cw, _) = bounds(&tree, &document, "c");
    // SimpleFontMetrics at 16px: min-content is "aa" = 16px, max-content is
    // "aa bb cc" = 56px, fit-content(30px) clamps max-content to 30px.
    approx(ax, 0.0);
    approx(aw, 16.0);
    approx(bx, 16.0);
    approx(bw, 56.0);
    approx(cx, 72.0);
    approx(cw, 30.0);
}

#[test]
fn should_respect_min_content_floor_for_fit_content_and_minmax_fr() {
    let css = format!(
        "{RESET} #g {{ display: grid; width: 300px; gap: 0; grid-template-columns: fit-content(10px) minmax(min-content, 1fr) 100px; }}"
    );
    let html = r#"<div id="g"><div id="a">aa bb cc</div><div id="b">aa bb cc</div><div id="c"></div></div>"#;
    let (document, tree) = layout_with(html, &css, 400.0, 200.0);
    let (_, _, aw, _) = bounds(&tree, &document, "a");
    let (bx, _, bw, _) = bounds(&tree, &document, "b");
    let (cx, _, cw, _) = bounds(&tree, &document, "c");
    // fit-content(10px) never goes below min-content (16px). The flexible
    // minmax(min-content, 1fr) track takes the remaining 184px, and the fixed
    // last track stays at 100px.
    approx(aw, 16.0);
    approx(bx, 16.0);
    approx(bw, 184.0);
    approx(cx, 200.0);
    approx(cw, 100.0);
}

#[test]
fn should_pack_grid_dense_into_earlier_holes() {
    let base = format!(
        "{RESET} #g {{ display: grid; width: 300px; gap: 0; grid-template-columns: repeat(3, 1fr); grid-auto-flow: row{{dense}}; }} #a, #b, #c {{ height: 10px; }} #a, #b {{ grid-column: span 2; }}"
    );
    let html = r#"<div id="g"><div id="a"></div><div id="b"></div><div id="c"></div></div>"#;
    let sparse_css = base.replace("{dense}", "");
    let dense_css = base.replace("{dense}", " dense");
    let (document, sparse) = layout_with(html, &sparse_css, 400.0, 200.0);
    let (cx, cy, _, _) = bounds(&sparse, &document, "c");
    approx(cx, 200.0);
    approx(cy, 10.0);

    let (document, dense) = layout_with(html, &dense_css, 400.0, 200.0);
    let (dx, dy, _, _) = bounds(&dense, &document, "c");
    approx(dx, 200.0);
    approx(dy, 0.0);
}

#[test]
fn should_size_auto_height_flexible_rows_to_content() {
    let css = format!(
        "{RESET} #g {{ display: grid; width: 300px; gap: 16px; grid-template-columns: 200px 100px; grid-template-rows: min-content minmax(0, 1fr); }} #tall {{ grid-column: 2; grid-row: 1 / span 2; align-self: start; }} #inner {{ display: grid; row-gap: 16px; }} .card {{ height: 100px; }}"
    );
    let html = r#"<div id="g"><div id="left" style="height: 40px"></div><div id="tall"><div id="inner"><div class="card"></div><div class="card"></div><div class="card"></div></div></div></div>"#;
    let (document, tree) = layout_with(html, &css, 400.0, 600.0);
    let (_, _, _, tall_h) = bounds(&tree, &document, "tall");
    // Three 100px cards + two 16px gaps in an auto-height minmax(0, 1fr) row.
    approx(tall_h, 332.0);
    let inner = tree.box_for_node(by_id(&document, "inner")).expect("inner");
    approx(inner.border_box.height, 332.0);
}

#[test]
fn should_clamp_sticky_within_scroll_container() {
    let css = format!(
        "{RESET} #scroller {{ height: 120px; overflow-y: auto; }} #spacer {{ height: 50px; }} #section {{ height: 200px; }} #sticky {{ position: sticky; top: 20px; height: 30px; }}"
    );
    let html = r#"<div id="scroller"><div id="spacer"></div><div id="section"><div id="sticky"></div></div><div style="height: 400px"></div></div>"#;
    let (document, styles) = build(html, &css);
    let scroller = by_id(&document, "scroller");

    let tree = layout_document_with_options(
        &document,
        &styles,
        &LayoutOptions::new(Size::new(400.0, 300.0)),
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    let sticky = tree
        .box_for_node(by_id(&document, "sticky"))
        .expect("sticky");
    approx(sticky.border_box.y, 50.0);

    let mut offsets = HashMap::new();
    offsets.insert(scroller, Point::new(0.0, 100.0));
    let tree = layout_document_with_options(
        &document,
        &styles,
        &LayoutOptions {
            viewport: Size::new(400.0, 300.0),
            scroll_offsets: offsets,
        },
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    let sticky = tree
        .box_for_node(by_id(&document, "sticky"))
        .expect("sticky");
    // Translated by -100 to y=-50, then stuck 20px from scrollport top.
    approx(sticky.border_box.y, 20.0);

    let mut offsets = HashMap::new();
    offsets.insert(scroller, Point::new(0.0, 300.0));
    let tree = layout_document_with_options(
        &document,
        &styles,
        &LayoutOptions {
            viewport: Size::new(400.0, 300.0),
            scroll_offsets: offsets,
        },
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    let sticky = tree
        .box_for_node(by_id(&document, "sticky"))
        .expect("sticky");
    let section = tree
        .box_for_node(by_id(&document, "section"))
        .expect("section");
    // The section has scrolled to y=-250..-50. The 30px sticky box clamps to
    // the section bottom rather than staying pinned at viewport y=20.
    approx(section.border_box.y, -250.0);
    approx(section.border_box.bottom(), -50.0);
    approx(sticky.border_box.y, -80.0);
    assert!((sticky.border_box.bottom() - section.border_box.bottom()).abs() < 0.05);
}

#[test]
fn should_not_shift_sticky_nav_below_its_inset_at_scroll_zero() {
    let css = format!(
        "{RESET} #header {{ position: sticky; top: 0; height: 80px; }} #nav {{ position: sticky; top: 80px; height: 40px; }}"
    );
    let html = r#"<div id="header"></div><div id="nav"></div><div style="height: 500px"></div>"#;
    let (document, tree) = layout_with(html, &css, 400.0, 300.0);
    let (_, hy, _, _) = bounds(&tree, &document, "header");
    let (_, ny, _, _) = bounds(&tree, &document, "nav");
    approx(hy, 0.0);
    // Normal position 80 is already at the top:80 sticky inset. Old code
    // added the inset and pushed nav to y=160.
    approx(ny, 80.0);
}

#[test]
fn should_keep_grid_kind_for_intrinsic_tracks() {
    let css = format!(
        "{RESET} #g {{ display: grid; width: 200px; grid-template-columns: min-content max-content; }}"
    );
    let (document, tree) = layout_with("<div id=\"g\"><span>abc</span></div>", &css, 300.0, 200.0);
    let grid = tree.box_for_node(by_id(&document, "g")).expect("grid");
    assert_eq!(grid.kind, BoxKind::Grid);
}
