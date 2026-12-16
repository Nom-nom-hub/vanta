use std::collections::HashMap;

use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::layout::{
    BoxKind, LayoutOptions, LayoutTree, Point, SimpleFontMetrics, Size, layout_document,
    layout_document_with_options,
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

fn layout(html: &str, css: &str, width: f32, height: f32) -> LayoutTree {
    let (document, styles) = build(html, css);
    layout_document(
        &document,
        &styles,
        Size::new(width, height),
        &SimpleFontMetrics::new(),
    )
    .expect("layout")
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

fn box_id(tree: &LayoutTree, document: &Document, id: &str) -> vanta::layout::BoxId {
    let node = by_id(document, id);
    tree.box_for_node(node)
        .unwrap_or_else(|| panic!("missing layout box for #{id}"))
        .id
}

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.02,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn box_model_content_box_border_box_and_auto_margins() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        #content { display: block; width: 100px; height: 50px; padding: 10px; border: 2px solid black; margin: 5px; }
        #border { display: block; box-sizing: border-box; width: 100px; height: 40px; padding: 8px; border: 3px solid black; margin: 0; }
        #centered { display: block; width: 80px; height: 10px; margin: 0 auto; }
    "#;
    let html = r#"<div id="content"></div><div id="border"></div><div id="centered"></div>"#;
    let (document, styles) = build(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(300.0, 600.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let content = tree.get(box_id(&tree, &document, "content")).unwrap();
    approx(content.border_box.x, 5.0);
    approx(content.border_box.y, 5.0);
    approx(content.border_box.width, 124.0);
    approx(content.border_box.height, 74.0);
    approx(content.content_box.x, 17.0);
    approx(content.content_box.y, 17.0);
    approx(content.content_box.width, 100.0);
    approx(content.content_box.height, 50.0);
    let border = tree.get(box_id(&tree, &document, "border")).unwrap();
    approx(border.border_box.width, 100.0);
    approx(border.border_box.height, 40.0);
    approx(border.content_box.width, 78.0);
    approx(border.content_box.height, 18.0);
    approx(border.border_box.y, 84.0);
    let centered = tree.get(box_id(&tree, &document, "centered")).unwrap();
    approx(centered.border_box.x, 110.0);
    approx(centered.border_box.width, 80.0);
    approx(centered.margin.left, 110.0);
    approx(centered.margin.right, 110.0);
}

#[test]
fn block_flow_margin_collapsing_and_auto_heights() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        #parent { display: block; margin-top: 20px; }
        #first { display: block; height: 20px; margin-top: 10px; margin-bottom: 30px; }
        #second { display: block; height: 10px; margin-top: 20px; margin-bottom: 10px; }
        #after { display: block; height: 5px; margin-top: 15px; }
    "#;
    let html = r#"<div id="parent"><div id="first"></div><div id="second"></div></div><div id="after"></div>"#;
    let (document, styles) = build(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(300.0, 600.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let parent = tree.get(box_id(&tree, &document, "parent")).unwrap();
    let first = tree.get(box_id(&tree, &document, "first")).unwrap();
    let second = tree.get(box_id(&tree, &document, "second")).unwrap();
    let after = tree.get(box_id(&tree, &document, "after")).unwrap();
    // Parent top margin collapses with first child's top margin (20).
    approx(parent.border_box.y, 20.0);
    approx(first.border_box.y, 20.0);
    approx(parent.border_box.height, 60.0);
    // 20 + 20 = 40; first bottom margin 30 collapses with second top margin 20 -> gap 30.
    approx(second.border_box.y, 70.0);
    // Second bottom 10 collapses with after top 15 and parent bottom margin 0 -> gap 15.
    approx(after.border_box.y, 95.0);
    approx(parent.margin.top, 20.0);
}

#[test]
fn inline_formatting_line_breaking_white_space_and_alignment() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        #text { display: block; width: 40px; font-size: 16px; }
        #center { display: block; width: 100px; text-align: center; font-size: 16px; }
        #pre { display: block; width: 200px; white-space: pre; font-size: 16px; }
        #nowrap { display: block; width: 20px; white-space: nowrap; font-size: 16px; }
    "#;
    let html = r#"<div id="text">aa aa aa</div><div id="center">ab</div><div id="pre">a  b
c</div><div id="nowrap">aa aa</div>"#;
    let (document, styles) = build(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(300.0, 600.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let text_box = tree.get(box_id(&tree, &document, "text")).unwrap();
    let anon_id = text_box.children[0];
    let anon = tree.get(anon_id).unwrap();
    assert_eq!(anon.lines.len(), 2);
    let first_line: String = anon.lines[0]
        .fragments
        .iter()
        .map(|f| f.text.as_str())
        .collect();
    let second_line: String = anon.lines[1]
        .fragments
        .iter()
        .map(|f| f.text.as_str())
        .collect();
    assert_eq!(first_line, "aa aa");
    assert_eq!(second_line, "aa");
    approx(anon.lines[0].rect.height, 19.2);
    approx(anon.lines[1].rect.y, 19.2);
    approx(text_box.content_box.height, 38.4);

    let center = tree.get(box_id(&tree, &document, "center")).unwrap();
    let center_anon = tree.get(center.children[0]).unwrap();
    assert_eq!(center_anon.lines.len(), 1);
    // "ab" = 8 + 8 = 16px; centered in 100px -> x = 42.
    approx(center_anon.lines[0].fragments[0].rect.x, 42.0);

    let pre = tree.get(box_id(&tree, &document, "pre")).unwrap();
    let pre_anon = tree.get(pre.children[0]).unwrap();
    assert_eq!(pre_anon.lines.len(), 2);
    let pre_line1: String = pre_anon.lines[0]
        .fragments
        .iter()
        .map(|f| f.text.as_str())
        .collect();
    assert_eq!(pre_line1, "a  b");
    approx(pre_anon.lines[0].fragments[1].rect.width, 4.0);

    let nowrap = tree.get(box_id(&tree, &document, "nowrap")).unwrap();
    let nowrap_anon = tree.get(nowrap.children[0]).unwrap();
    assert_eq!(nowrap_anon.lines.len(), 1);
    let nowrap_text: String = nowrap_anon.lines[0]
        .fragments
        .iter()
        .map(|f| f.text.as_str())
        .collect();
    assert_eq!(nowrap_text, "aa aa");
}

#[test]
fn positioning_relative_absolute_fixed_and_z_order() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        #relative { display: block; position: relative; width: 200px; height: 100px; margin-left: 10px; margin-top: 20px; }
        #abs { display: block; position: absolute; left: 10px; top: 5px; width: 50px; height: 20px; }
        #corner { display: block; position: absolute; right: 0; bottom: 0; width: 30px; height: 10px; }
        #fixed { display: block; position: fixed; left: 0; top: 0; width: 20px; height: 20px; z-index: 5; }
        #shift { display: block; position: relative; left: 5px; top: 7px; width: 40px; height: 10px; z-index: 2; }
        #under { display: block; position: relative; width: 40px; height: 10px; z-index: -1; }
    "#;
    let html = r#"<div id="relative"><div id="abs"></div><div id="corner"></div></div><div id="shift"></div><div id="under"></div><div id="fixed"></div>"#;
    let (document, styles) = build(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(400.0, 300.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let relative = tree.get(box_id(&tree, &document, "relative")).unwrap();
    let abs = tree.get(box_id(&tree, &document, "abs")).unwrap();
    let corner = tree.get(box_id(&tree, &document, "corner")).unwrap();
    let fixed = tree.get(box_id(&tree, &document, "fixed")).unwrap();
    let shift = tree.get(box_id(&tree, &document, "shift")).unwrap();
    let under = tree.get(box_id(&tree, &document, "under")).unwrap();
    approx(relative.border_box.x, 10.0);
    approx(relative.border_box.y, 20.0);
    approx(abs.border_box.x, 20.0);
    approx(abs.border_box.y, 25.0);
    approx(corner.border_box.x, 180.0);
    approx(corner.border_box.y, 110.0);
    approx(fixed.border_box.x, 0.0);
    approx(fixed.border_box.y, 0.0);
    approx(shift.border_box.x, 5.0);
    approx(shift.border_box.y, 127.0);
    let relative_index = relative.id.index();
    let under_index = under.id.index();
    let shift_index = shift.id.index();
    let fixed_index = fixed.id.index();
    let paint: Vec<usize> = tree.paint_order.iter().map(|id| id.index()).collect();
    let pos = |needle: usize| paint.iter().position(|id| *id == needle).unwrap();
    assert!(pos(under_index) < pos(relative_index));
    assert!(pos(relative_index) < pos(shift_index));
    assert!(pos(shift_index) < pos(fixed_index));
    let _ = (tree
        .get(box_id(&tree, &document, "relative"))
        .unwrap()
        .border_box
        .x,);
}

#[test]
fn flex_row_justify_align_gap_and_order() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        #row { display: flex; width: 300px; height: 100px; justify-content: space-between; align-items: center; }
        #a { display: block; width: 50px; height: 20px; }
        #b { display: block; width: 50px; height: 40px; }
        #c { display: block; width: 50px; height: 20px; align-self: flex-end; }
        #gaprow { display: flex; width: 300px; column-gap: 10px; align-items: flex-start; }
        #g1 { display: block; width: 50px; height: 20px; }
        #g2 { display: block; width: 50px; height: 20px; order: -1; }
        #auto { display: flex; width: 200px; height: 20px; }
        #autoitem { display: block; width: 50px; height: 10px; margin-left: auto; }
    "#;
    let html = r#"
        <div id="row"><div id="a"></div><div id="b"></div><div id="c"></div></div>
        <div id="gaprow"><div id="g1"></div><div id="g2"></div></div>
        <div id="auto"><div id="autoitem"></div></div>
    "#;
    let (document, styles) = build(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(400.0, 600.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let a = tree.get(box_id(&tree, &document, "a")).unwrap();
    let b = tree.get(box_id(&tree, &document, "b")).unwrap();
    let c = tree.get(box_id(&tree, &document, "c")).unwrap();
    approx(a.border_box.x, 0.0);
    approx(b.border_box.x, 125.0);
    approx(c.border_box.x, 250.0);
    approx(a.border_box.y, 40.0);
    approx(b.border_box.y, 30.0);
    approx(c.border_box.y, 80.0);
    let g1 = tree.get(box_id(&tree, &document, "g1")).unwrap();
    let g2 = tree.get(box_id(&tree, &document, "g2")).unwrap();
    // order: -1 places g2 first; gap 10 between items.
    approx(g2.border_box.x, 0.0);
    approx(g1.border_box.x, 60.0);
    let autoitem = tree.get(box_id(&tree, &document, "autoitem")).unwrap();
    approx(autoitem.border_box.x, 150.0);
}

#[test]
fn flex_grow_shrink_wrap_column_and_reverse() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        #grow { display: flex; width: 300px; height: 20px; }
        #grow1 { display: block; flex-basis: 0px; flex-grow: 1; height: 10px; }
        #grow2 { display: block; flex-basis: 0px; flex-grow: 2; height: 10px; }
        #shrink { display: flex; width: 200px; height: 20px; }
        #shrink1 { display: block; flex-basis: 150px; flex-shrink: 1; height: 10px; }
        #shrink2 { display: block; flex-basis: 150px; flex-shrink: 1; height: 10px; }
        #wrap { display: flex; flex-wrap: wrap; width: 120px; row-gap: 10px; align-items: flex-start; margin-top: 5px; }
        #w1, #w2, #w3 { display: block; width: 60px; height: 20px; }
        #column { display: flex; flex-direction: column; justify-content: space-between; width: 100px; height: 100px; }
        #c1, #c2 { display: block; width: 20px; height: 20px; }
        #reverse { display: flex; flex-direction: row-reverse; width: 200px; height: 20px; }
        #r1, #r2 { display: block; width: 50px; height: 10px; }
    "#;
    let html = r#"
        <div id="grow"><div id="grow1"></div><div id="grow2"></div></div>
        <div id="shrink"><div id="shrink1"></div><div id="shrink2"></div></div>
        <div id="wrap"><div id="w1"></div><div id="w2"></div><div id="w3"></div></div>
        <div id="column"><div id="c1"></div><div id="c2"></div></div>
        <div id="reverse"><div id="r1"></div><div id="r2"></div></div>
    "#;
    let (document, styles) = build(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(400.0, 800.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let grow1 = tree.get(box_id(&tree, &document, "grow1")).unwrap();
    let grow2 = tree.get(box_id(&tree, &document, "grow2")).unwrap();
    approx(grow1.border_box.width, 100.0);
    approx(grow2.border_box.width, 200.0);
    approx(grow2.border_box.x, 100.0);
    let shrink1 = tree.get(box_id(&tree, &document, "shrink1")).unwrap();
    let shrink2 = tree.get(box_id(&tree, &document, "shrink2")).unwrap();
    approx(shrink1.border_box.width, 100.0);
    approx(shrink2.border_box.width, 100.0);
    let wrap = tree.get(box_id(&tree, &document, "wrap")).unwrap();
    approx(wrap.content_box.height, 50.0);
    approx(wrap.border_box.y, 45.0);
    let w1 = tree.get(box_id(&tree, &document, "w1")).unwrap();
    let w2 = tree.get(box_id(&tree, &document, "w2")).unwrap();
    let w3 = tree.get(box_id(&tree, &document, "w3")).unwrap();
    approx(w1.border_box.y, 45.0);
    approx(w2.border_box.x, 60.0);
    approx(w2.border_box.y, 45.0);
    approx(w3.border_box.x, 0.0);
    approx(w3.border_box.y, 75.0);
    let column = tree.get(box_id(&tree, &document, "column")).unwrap();
    approx(column.border_box.y, 95.0);
    let c1 = tree.get(box_id(&tree, &document, "c1")).unwrap();
    let c2 = tree.get(box_id(&tree, &document, "c2")).unwrap();
    approx(c1.border_box.y, 95.0);
    approx(c2.border_box.y, 175.0);
    let r1 = tree.get(box_id(&tree, &document, "r1")).unwrap();
    let r2 = tree.get(box_id(&tree, &document, "r2")).unwrap();
    approx(r1.border_box.y, 195.0);
    approx(r1.border_box.x, 150.0);
    approx(r2.border_box.x, 100.0);
}

#[test]
fn overflow_scroll_metrics_clipping_and_offsets() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        #scroll { display: block; width: 100px; height: 100px; overflow: auto; margin-left: 10px; margin-top: 5px; }
        #content { display: block; width: 200px; height: 200px; }
        #hidden { display: block; width: 50px; height: 50px; overflow: hidden; }
        #hiddenchild { display: block; width: 100px; height: 100px; }
    "#;
    let html = r#"<div id="scroll"><div id="content"></div></div><div id="hidden"><div id="hiddenchild"></div></div>"#;
    let (document, styles) = build(html, css);
    let base = layout_document(
        &document,
        &styles,
        Size::new(300.0, 300.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let scroll_id = box_id(&base, &document, "scroll");
    let scroll = base.get(scroll_id).unwrap();
    approx(scroll.padding_box.width, 100.0);
    approx(scroll.padding_box.height, 100.0);
    approx(scroll.scroll_width, 200.0);
    approx(scroll.scroll_height, 200.0);
    approx(scroll.scroll_max_x, 100.0);
    approx(scroll.scroll_max_y, 100.0);
    assert!(scroll.clip_rect.is_some());
    assert_eq!(scroll.clip_rect.unwrap().width, 100.0);
    let content = base.get(box_id(&base, &document, "content")).unwrap();
    approx(content.border_box.x, 10.0);
    approx(content.border_box.y, 5.0);
    let hidden = base.get(box_id(&base, &document, "hidden")).unwrap();
    approx(hidden.scroll_width, 100.0);
    slightly_less(hidden.clip_rect.unwrap().right(), hidden.border_box.right());

    let scroll_node = by_id(&document, "scroll");
    let mut offsets = HashMap::new();
    offsets.insert(scroll_node, Point::new(250.0, 500.0));
    let scrolled = layout_document_with_options(
        &document,
        &styles,
        &LayoutOptions {
            viewport: Size::new(300.0, 300.0),
            scroll_offsets: offsets,
        },
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let scrolled_scroll = scrolled.get(scroll_id).unwrap();
    approx(scrolled_scroll.scroll_offset.x, 100.0);
    approx(scrolled_scroll.scroll_offset.y, 100.0);
    let content = scrolled
        .get(box_id(&scrolled, &document, "content"))
        .unwrap();
    approx(content.border_box.x, -90.0);
    approx(content.border_box.y, -95.0);
}

fn slightly_less(left: f32, right: f32) {
    assert!(left <= right + 0.001);
}

#[test]
fn grid_and_sticky_report_diagnostics_with_honest_fallback() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        #grid { display: grid; width: 100px; }
        #gridchild { display: block; height: 10px; }
        #sticky { display: block; position: sticky; top: 0; height: 12px; }
    "#;
    let html = r#"<div id="grid"><div id="gridchild"></div></div><div id="sticky"></div>"#;
    let (document, styles) = build(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(300.0, 300.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let kinds: Vec<_> = tree.diagnostics.iter().map(|d| d.kind).collect();
    assert!(kinds.contains(&vanta::layout::LayoutDiagnosticKind::UnsupportedDisplayGrid));
    assert!(kinds.contains(&vanta::layout::LayoutDiagnosticKind::UnsupportedPositionSticky));
    let grid = tree.get(box_id(&tree, &document, "grid")).unwrap();
    assert_eq!(grid.kind, BoxKind::GridFallback);
    approx(grid.content_box.height, 10.0);
    let sticky = tree.get(box_id(&tree, &document, "sticky")).unwrap();
    approx(sticky.border_box.y, 10.0);
}

#[test]
fn snapshot_prints_box_tree() {
    let css = r#"
        html, body { display: block; margin: 0; padding: 0; }
        head { display: none; }
        #box { display: block; width: 100px; padding: 4px; margin: 2px; }
    "#;
    let html = r#"<div id="box">hi</div>"#;
    let tree = layout(html, css, 200.0, 100.0);
    let snapshot = tree.snapshot();
    let expected = "\
viewport 200x100
Block html border=(0.00,0.00,200.00,31.20) content=(0.00,0.00,200.00,31.20) margin=(0.00,0.00,0.00,0.00)
  Block body border=(0.00,2.00,200.00,27.20) content=(0.00,2.00,200.00,27.20) margin=(0.00,0.00,0.00,0.00)
    Block div border=(2.00,2.00,108.00,27.20) content=(6.00,6.00,100.00,19.20) margin=(2.00,2.00,2.00,2.00)
      AnonymousBlock anonymous border=(6.00,6.00,100.00,19.20) content=(6.00,6.00,100.00,19.20) margin=(0.00,0.00,0.00,0.00)
        line=(6.00,6.00,100.00,19.20)
        Text text \"hi\" border=(6.00,6.00,12.00,19.20) content=(6.00,6.00,12.00,19.20) margin=(0.00,0.00,0.00,0.00)
paint_order: 0 1 2 4 3
";
    println!("{snapshot}");
    assert_eq!(snapshot, expected);
}
