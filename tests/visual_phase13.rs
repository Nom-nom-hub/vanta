//! Phase 13 visual fidelity tests: floats and clear, legacy `bgcolor`,
//! multiple background layers and gradients, explicit background sizes,
//! `vertical-align`, viewport units, inline-block fallback, table-cell width
//! distribution, and regex literals.

use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::js::{Runtime, SourceFile, parse_script};
use vanta::layout::{
    BoxKind, LayoutDiagnosticKind, LayoutTree, SimpleFontMetrics, Size, layout_document,
};
use vanta::renderer::{DrawCommand, GradientKind, ImageTable, build_display_list};
use vanta::style::{
    BackgroundSize, Color, ComputedBackgroundImage, ComputedLengthPercentage,
    ComputedLengthPercentageAuto, MatchContext, MediaContext, Origin, StyleTree, compute_styles,
    default_user_agent_stylesheet, parse_stylesheet,
};

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.05,
        "expected {expected}, got {actual}"
    );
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

fn styles_for_full(source: &str, css: &str) -> (Document, StyleTree) {
    let parsed = parse_document(source);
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

fn styles_for(html: &str, css: &str) -> (Document, StyleTree) {
    let source = format!("<!doctype html><html><body>{html}</body></html>");
    styles_for_full(&source, css)
}

fn layout(html: &str, css: &str, width: f32, height: f32) -> (Document, LayoutTree) {
    let (document, styles) = styles_for(html, css);
    let tree = layout_document(
        &document,
        &styles,
        Size::new(width, height),
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    (document, tree)
}

#[test]
fn should_float_right_and_wrap_text_around_float_with_clear() {
    let (document, tree) = layout(
        r#"<div id="wrap"><div id="float"></div><p id="p">one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen</p><div id="clear"></div></div>"#,
        r#"
        html, body { margin: 0; }
        #wrap { width: 400px; }
        #float { float: right; width: 100px; height: 80px; }
        #p { margin: 0; }
        #clear { clear: both; height: 10px; }
        "#,
        400.0,
        300.0,
    );
    let float_box = tree
        .box_for_node(by_id(&document, "float"))
        .expect("float box");
    approx(float_box.border_box.x, 300.0);
    approx(float_box.border_box.width, 100.0);
    approx(float_box.border_box.y, 0.0);

    let paragraph = tree.box_for_node(by_id(&document, "p")).expect("p box");
    let anonymous = tree
        .get(paragraph.children[0])
        .expect("anonymous inline block");
    assert!(!anonymous.lines.is_empty());
    let first_line = &anonymous.lines[0];
    approx(first_line.rect.width, 300.0);
    assert!(anonymous.lines.len() > 1, "text must wrap beside the float");
    for line in &anonymous.lines {
        if line.rect.y < 80.0 {
            assert!(
                line.rect.right() <= 300.05,
                "line overlaps the right float: {:?}",
                line.rect
            );
        }
    }

    let clear_box = tree
        .box_for_node(by_id(&document, "clear"))
        .expect("clear box");
    assert!(
        clear_box.border_box.y >= 80.0 - 0.05,
        "clear must move below the float, got y={}",
        clear_box.border_box.y
    );
}

#[test]
fn should_apply_legacy_bgcolor_attributes_and_allow_css_override() {
    let (document, styles) = styles_for_full(
        r##"<!doctype html><html><body id="body" bgcolor="#ff6600"><table id="t" bgcolor="#f6f6ef"><tr id="r" bgcolor="#112233"><td id="d" bgcolor="red">x</td></tr></table><div id="override" bgcolor="#ff0000" style="background-color: #00ff00"></div></body></html>"##,
        "",
    );
    let body = styles.get(by_id(&document, "body")).expect("body style");
    assert_eq!(body.background_color, Color::rgba(255, 102, 0, 1.0));
    let table = styles.get(by_id(&document, "t")).expect("table style");
    assert_eq!(table.background_color, Color::rgba(246, 246, 239, 1.0));
    let row = styles.get(by_id(&document, "r")).expect("row style");
    assert_eq!(row.background_color, Color::rgba(17, 34, 51, 1.0));
    let cell = styles.get(by_id(&document, "d")).expect("cell style");
    assert_eq!(cell.background_color, Color::rgba(255, 0, 0, 1.0));
    let overridden = styles
        .get(by_id(&document, "override"))
        .expect("override style");
    assert_eq!(overridden.background_color, Color::rgba(0, 255, 0, 1.0));
}

#[test]
fn should_resolve_multiple_background_layers_gradients_and_explicit_sizes() {
    let (document, styles) = styles_for(
        r#"<div id="bg"></div>"#,
        r#"
        #bg {
            background-image: url("a.png"), linear-gradient(to bottom, red, blue), radial-gradient(circle at 50% 50%, rgba(255, 255, 255, 0), rgba(0, 0, 0, 1));
            background-size: 10px 20px, cover, 5px;
            background-repeat: no-repeat, repeat, no-repeat;
        }
        "#,
    );
    let style = styles.get(by_id(&document, "bg")).expect("bg style");
    assert_eq!(style.background_layers.len(), 3);
    assert!(matches!(
        style.background_layers[0].image,
        ComputedBackgroundImage::Url(ref url) if url == "a.png"
    ));
    assert_eq!(
        style.background_layers[0].size,
        BackgroundSize::Explicit {
            width: Some(ComputedLengthPercentage::Px(10.0)),
            height: Some(ComputedLengthPercentage::Px(20.0)),
        }
    );
    assert!(matches!(
        style.background_layers[1].image,
        ComputedBackgroundImage::LinearGradient(_)
    ));
    assert_eq!(style.background_layers[1].size, BackgroundSize::Cover);
    assert!(matches!(
        style.background_layers[2].image,
        ComputedBackgroundImage::RadialGradient(_)
    ));
    assert_eq!(
        style.background_layers[2].size,
        BackgroundSize::Explicit {
            width: Some(ComputedLengthPercentage::Px(5.0)),
            height: None,
        }
    );

    let (document, tree) = layout(
        r#"<div id="grad"></div>"#,
        r#"
        html, body { margin: 0; }
        #grad { width: 100px; height: 50px; background-image: linear-gradient(90deg, red, blue); }
        "#,
        200.0,
        100.0,
    );
    let _ = document;
    let list = build_display_list(&tree, &ImageTable::new());
    let gradients: Vec<_> = list
        .commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Gradient { kind, stops, .. } => Some((*kind, stops.len())),
            _ => None,
        })
        .collect();
    assert_eq!(gradients.len(), 1);
    assert!(matches!(
        gradients[0].0,
        GradientKind::Linear { angle_deg } if (angle_deg - 90.0).abs() < 0.01
    ));
    assert_eq!(gradients[0].1, 2);
}

#[test]
fn should_align_inline_and_atomic_boxes_with_vertical_align() {
    let (document, tree) = layout(
        r#"<div id="line"><span id="small">x</span><span id="big"></span></div>"#,
        r#"
        html, body { margin: 0; }
        #line { font-size: 16px; line-height: 16px; }
        #small { vertical-align: middle; }
        #big { display: inline-block; width: 10px; height: 40px; vertical-align: middle; }
        "#,
        200.0,
        100.0,
    );
    let line_box = tree
        .box_for_node(by_id(&document, "line"))
        .expect("line box");
    let anonymous = tree
        .get(line_box.children[0])
        .expect("anonymous inline block");
    let line = anonymous.lines.first().expect("line");
    let text_fragment = line
        .fragments
        .iter()
        .find(|fragment| fragment.text == "x")
        .expect("text fragment");
    let text_center = text_fragment.rect.y + text_fragment.rect.height * 0.5;
    let line_center = line.rect.y + line.rect.height * 0.5;
    approx(text_center, line_center);

    let big = tree.box_for_node(by_id(&document, "big")).expect("big box");
    let big_center = big.border_box.y + big.border_box.height * 0.5;
    approx(big_center, line_center);
}

#[test]
fn should_resolve_viewport_units_against_media_context() {
    let source = "<!doctype html><html><body><div id=\"box\"></div></body></html>";
    let parsed = parse_document(source);
    assert!(parsed.errors.is_empty());
    let document = parsed.document;
    let sheet = parse_stylesheet(
        "#box { width: 50vw; height: 25vh; padding-top: 10vh; }",
        Origin::Author,
    );
    assert!(sheet.diagnostics.is_empty());
    let media = MediaContext {
        width: 800.0,
        height: 600.0,
        ..MediaContext::default()
    };
    let styles = compute_styles(
        &document,
        &[default_user_agent_stylesheet(), sheet],
        &media,
        &MatchContext::new(),
    )
    .expect("styles");
    let style = styles.get(by_id(&document, "box")).expect("box style");
    assert_eq!(
        style.width,
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(400.0))
    );
    assert_eq!(
        style.height,
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(150.0))
    );
    assert_eq!(style.padding.top, ComputedLengthPercentage::Px(60.0));

    let tree = layout_document(
        &document,
        &styles,
        Size::new(800.0, 600.0),
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    let box_layout = tree.box_for_node(by_id(&document, "box")).expect("box");
    approx(box_layout.border_box.width, 400.0);
    approx(box_layout.border_box.height, 210.0);
}

#[test]
fn should_convert_simple_block_in_inline_and_distribute_table_cell_widths() {
    let (document, tree) = layout(
        r#"<div id="row"><a id="link"><div id="arrow"></div></a></div><table id="t" style="width: 400px"><tr><td id="a" style="width: 20px">A</td><td id="b">middle</td><td id="c" style="text-align: right">login</td></tr></table>"#,
        r#"
        html, body { margin: 0; }
        #arrow { width: 10px; height: 10px; }
        "#,
        400.0,
        300.0,
    );
    assert!(
        tree.diagnostics
            .iter()
            .all(|diagnostic| diagnostic.kind != LayoutDiagnosticKind::UnsupportedBlockInsideInline),
        "simple block inside inline must not emit a diagnostic: {:?}",
        tree.diagnostics
    );
    let arrow = tree
        .box_for_node(by_id(&document, "arrow"))
        .expect("arrow box");
    assert_eq!(arrow.kind, BoxKind::InlineBlock);

    let a = tree.box_for_node(by_id(&document, "a")).expect("cell a");
    let b = tree.box_for_node(by_id(&document, "b")).expect("cell b");
    let c = tree.box_for_node(by_id(&document, "c")).expect("cell c");
    approx(a.border_box.width, 20.0);
    assert!(b.border_box.width > 100.0, "auto cell should expand");
    approx(c.border_box.right(), 400.0);
    assert!(c.border_box.x > 200.0, "right cell should move right");
}

#[test]
fn should_parse_and_run_regex_literals() {
    let script = r#"var r = /[0-9]+/; var m = "abc123".match(r); console.log(m[0]);"#;
    let source = SourceFile::new("regex.js", script);
    parse_script(&source).expect("regex literal must parse");
    let mut document = Document::new();
    let mut runtime = Runtime::new();
    runtime
        .run_script(&mut document, script, "regex.js")
        .expect("regex script must run");
    let lines: Vec<String> = runtime
        .console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect();
    assert_eq!(lines, vec!["123"]);
}
