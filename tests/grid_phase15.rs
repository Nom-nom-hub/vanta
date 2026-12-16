use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::layout::{
    BoxKind, LayoutDiagnosticKind, LayoutTree, SimpleFontMetrics, Size, layout_document,
};
use vanta::style::{
    MatchContext, MediaContext, Origin, StyleTree, compute_styles, parse_stylesheet,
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
        &[sheet],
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
    let node = by_id(document, id);
    let layout_box = tree
        .box_for_node(node)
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

const RESET: &str =
    "html, body { display: block; margin: 0; padding: 0; } * { box-sizing: border-box; }";

#[test]
fn should_lay_out_fr_columns_and_gap() {
    let css = format!(
        "{RESET} #g {{ display: grid; width: 310px; grid-template-columns: 1fr 2fr; gap: 10px; }} #a, #b {{ height: 20px; }}"
    );
    let html = r#"<div id="g"><div id="a"></div><div id="b"></div></div>"#;
    let (document, tree) = layout_with(html, &css, 400.0, 300.0);
    let (ax, ay, aw, ah) = bounds(&tree, &document, "a");
    let (bx, by, bw, bh) = bounds(&tree, &document, "b");
    approx(ax, 0.0);
    approx(ay, 0.0);
    approx(aw, 100.0);
    approx(ah, 20.0);
    approx(bx, 110.0);
    approx(by, 0.0);
    approx(bw, 200.0);
    approx(bh, 20.0);
    assert!(tree.diagnostics.is_empty());
}

#[test]
fn should_support_repeat_minmax_and_auto_columns() {
    let css = format!(
        "{RESET} #g {{ display: grid; width: 500px; grid-template-columns: repeat(3, minmax(100px, 1fr)); gap: 10px; }} .i {{ height: 20px; }}"
    );
    let html = r#"<div id="g"><div id="a" class="i"></div><div id="b" class="i"></div><div id="c" class="i"></div></div>"#;
    let (document, tree) = layout_with(html, &css, 600.0, 300.0);
    let (ax, _, aw, _) = bounds(&tree, &document, "a");
    let (bx, _, bw, _) = bounds(&tree, &document, "b");
    let (cx, _, cw, _) = bounds(&tree, &document, "c");
    approx(ax, 0.0);
    approx(aw, 160.0);
    approx(bx, 170.0);
    approx(bw, 160.0);
    approx(cx, 340.0);
    approx(cw, 160.0);

    let auto_css = format!(
        "{RESET} #g {{ display: grid; width: 400px; grid-template-columns: auto auto 1fr; gap: 10px; }} #a {{ width: 50px; height: 10px; }} #b {{ width: 70px; height: 10px; }} #c {{ height: 10px; }}"
    );
    let auto_html = r#"<div id="g"><div id="a"></div><div id="b"></div><div id="c"></div></div>"#;
    let (document, tree) = layout_with(auto_html, &auto_css, 500.0, 300.0);
    let (ax, _, aw, _) = bounds(&tree, &document, "a");
    let (bx, _, bw, _) = bounds(&tree, &document, "b");
    let (cx, _, cw, _) = bounds(&tree, &document, "c");
    approx(ax, 0.0);
    approx(aw, 50.0);
    approx(bx, 60.0);
    approx(bw, 70.0);
    approx(cx, 140.0);
    approx(cw, 260.0);
}

#[test]
fn should_support_rows_spans_auto_placement_and_grid_areas() {
    let css = format!(
        "{RESET} #g {{ display: grid; width: 300px; height: 200px; grid-template-columns: 100px 1fr; grid-template-rows: 40px 1fr; gap: 10px; }} #a {{ grid-column: 1; grid-row: 1; }} #b {{ grid-column: 2; grid-row: 1 / span 2; }} #c {{ grid-column: 1; grid-row: 2; }}"
    );
    let html = r#"<div id="g"><div id="a"></div><div id="b"></div><div id="c"></div></div>"#;
    let (document, tree) = layout_with(html, &css, 400.0, 300.0);
    let (ax, ay, aw, ah) = bounds(&tree, &document, "a");
    let (bx, by, bw, bh) = bounds(&tree, &document, "b");
    let (cx, cy, cw, ch) = bounds(&tree, &document, "c");
    approx(ax, 0.0);
    approx(ay, 0.0);
    approx(aw, 100.0);
    approx(ah, 40.0);
    approx(bx, 110.0);
    approx(by, 0.0);
    approx(bw, 190.0);
    approx(bh, 200.0);
    approx(cx, 0.0);
    approx(cy, 50.0);
    approx(cw, 100.0);
    approx(ch, 150.0);

    let area_css = format!(
        "{RESET} #g {{ display: grid; width: 300px; grid-template-columns: 100px 1fr; grid-template-rows: 30px 50px; grid-template-areas: \"head head\" \"side main\"; gap: 0; }} #a {{ grid-area: head; }} #b {{ grid-area: side; }} #c {{ grid-area: main; }}"
    );
    let area_html = r#"<div id="g"><div id="a"></div><div id="b"></div><div id="c"></div></div>"#;
    let (document, tree) = layout_with(area_html, &area_css, 400.0, 300.0);
    let (ax, ay, aw, ah) = bounds(&tree, &document, "a");
    let (bx, by, bw, bh) = bounds(&tree, &document, "b");
    let (cx, cy, cw, ch) = bounds(&tree, &document, "c");
    approx(ax, 0.0);
    approx(ay, 0.0);
    approx(aw, 300.0);
    approx(ah, 30.0);
    approx(bx, 0.0);
    approx(by, 30.0);
    approx(bw, 100.0);
    approx(bh, 50.0);
    approx(cx, 100.0);
    approx(cy, 30.0);
    approx(cw, 200.0);
    approx(ch, 50.0);

    // Auto-placement and column flow.
    let flow_css = format!(
        "{RESET} #g {{ display: grid; width: 200px; grid-template-rows: 30px 30px; grid-auto-flow: column; gap: 0; }} .i {{ width: 50px; height: 10px; }}"
    );
    let flow_html = r#"<div id="g"><div id="a" class="i"></div><div id="b" class="i"></div><div id="c" class="i"></div></div>"#;
    let (document, tree) = layout_with(flow_html, &flow_css, 300.0, 200.0);
    let (ax, ay, _, _) = bounds(&tree, &document, "a");
    let (bx, by, _, _) = bounds(&tree, &document, "b");
    let (cx, cy, _, _) = bounds(&tree, &document, "c");
    approx(ax, 0.0);
    approx(ay, 0.0);
    approx(bx, 0.0);
    approx(by, 30.0);
    approx(cx, 100.0);
    approx(cy, 0.0);
}

#[test]
fn should_support_auto_fill_auto_fit_and_alignment() {
    let fill_css = format!(
        "{RESET} #g {{ display: grid; width: 320px; grid-template-columns: repeat(auto-fill, minmax(100px, 1fr)); gap: 0; }} #a {{ height: 10px; }}"
    );
    let fill_html = r#"<div id="g"><div id="a"></div></div>"#;
    let (document, tree) = layout_with(fill_html, &fill_css, 400.0, 200.0);
    let (ax, _, aw, _) = bounds(&tree, &document, "a");
    approx(ax, 0.0);
    approx(aw, 320.0 / 3.0);

    let fit_css = format!(
        "{RESET} #g {{ display: grid; width: 320px; grid-template-columns: repeat(auto-fit, minmax(100px, 1fr)); gap: 0; }} #a {{ height: 10px; }}"
    );
    let fit_html = r#"<div id="g"><div id="a"></div></div>"#;
    let (document, tree) = layout_with(fit_html, &fit_css, 400.0, 200.0);
    let (ax, _, aw, _) = bounds(&tree, &document, "a");
    approx(ax, 0.0);
    approx(aw, 320.0);

    let align_css = format!(
        "{RESET} #g {{ display: grid; width: 300px; height: 200px; grid-template-columns: 100px 100px; grid-template-rows: 50px; gap: 10px; place-items: center; place-content: center; }} #a {{ width: 20px; height: 10px; }}"
    );
    let align_html = r#"<div id="g"><div id="a"></div></div>"#;
    let (document, tree) = layout_with(align_html, &align_css, 400.0, 300.0);
    let (ax, ay, aw, ah) = bounds(&tree, &document, "a");
    // 210px tracks+gap centered in 300 -> offset 45; item centered in 100x50 cell.
    approx(ax, 45.0 + 40.0);
    approx(ay, (200.0 - 50.0) / 2.0 + 20.0);
    approx(aw, 20.0);
    approx(ah, 10.0);
}

#[test]
fn should_support_sticky_without_unsupported_diagnostic() {
    let css = format!("{RESET} #s {{ display: block; position: sticky; top: 5px; height: 12px; }}");
    let html = r#"<div id="s"></div>"#;
    let (document, tree) = layout_with(html, &css, 300.0, 300.0);
    assert!(
        !tree
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LayoutDiagnosticKind::UnsupportedPositionSticky))
    );
    let sticky = tree
        .get(tree.box_for_node(by_id(&document, "s")).unwrap().id)
        .unwrap();
    assert_eq!(sticky.kind, BoxKind::Block);
    // top: 5px requests a 5px inset at scroll 0, but the 12px box cannot
    // leave its 12px-high containing block, so clamping keeps it at 0.
    approx(sticky.border_box.y, 0.0);
}

#[test]
fn should_resolve_negative_grid_lines_and_fr_rows() {
    let css = format!(
        "{RESET} #g {{ display: grid; width: 300px; height: 150px; grid-template-columns: 100px 1fr; grid-template-rows: 1fr 1fr; gap: 0; }} #a {{ grid-column: 1 / -1; grid-row: 1; height: 20px; }} #b {{ grid-column: 1; grid-row: 2; height: 20px; }}"
    );
    let html = r#"<div id="g"><div id="a"></div><div id="b"></div></div>"#;
    let (document, tree) = layout_with(html, &css, 400.0, 200.0);
    let (ax, ay, aw, ah) = bounds(&tree, &document, "a");
    let (bx, by, bw, bh) = bounds(&tree, &document, "b");
    approx(ax, 0.0);
    approx(ay, 0.0);
    approx(aw, 300.0);
    approx(ah, 20.0);
    approx(bx, 0.0);
    approx(by, 75.0);
    approx(bw, 100.0);
    approx(bh, 20.0);
}
