//! Phase 12 visual fidelity tests: replaced image aspect ratios and
//! object-fit, background sizing/position/repeat, media-aware stylesheet
//! selection, flex sizing, inline baseline alignment, and new style values.

mod support;

use support::{TestServer, reply};
use vanta::browser::PageView;
use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::layout::{LayoutTree, Rect, SimpleFontMetrics, Size, layout_document};
use vanta::loader::PageLoader;
use vanta::renderer::DrawCommand;
use vanta::style::{
    BackgroundPosition, BackgroundRepeat, BackgroundSize, Color, ComputedLengthPercentage,
    MatchContext, MediaContext, Origin, StyleTree, compute_styles, parse_stylesheet,
};

const PNG_4X2: &[u8] = include_bytes!("fixtures/png_indexed_4x2.png");

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.05,
        "expected {expected}, got {actual}"
    );
}

fn approx_rect(actual: Rect, expected: Rect) {
    approx(actual.x, expected.x);
    approx(actual.y, expected.y);
    approx(actual.width, expected.width);
    approx(actual.height, expected.height);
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

fn layout(html: &str, css: &str, width: f32, height: f32) -> (Document, LayoutTree) {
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
    let tree = layout_document(
        &document,
        &styles,
        Size::new(width, height),
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    (document, tree)
}

fn image_rects(page: &PageView) -> Vec<Rect> {
    page.display_list
        .commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Image {
                rect,
                image: Some(_),
            } => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn should_preserve_natural_image_ratio_for_one_sided_and_object_fit_sizes() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><style>
                html, body { margin: 0; }
                img { display: block; }
                #container { width: 20px; }
                #ua { width: 200px; }
                #w { width: 80px; }
                #h { height: 60px; }
                #attr { width: 40px; }
                #contain { width: 80px; height: 80px; object-fit: contain; }
                #cover { width: 80px; height: 80px; object-fit: cover; }
                #none { width: 80px; height: 80px; object-fit: none; }
                #scaledown { width: 80px; height: 80px; object-fit: scale-down; }
                #fill { width: 80px; height: 80px; object-fit: fill; }
                #max { width: 200px; max-width: 100px; }
            </style></head><body>
                <div id="container"><img id="ua" src="/wide.png" alt="ua"></div>
                <img id="w" src="/wide.png" alt="w">
                <img id="h" src="/wide.png" alt="h">
                <img id="attr" src="/wide.png" width="80" height="40" alt="attr">
                <img id="contain" src="/wide.png" alt="contain">
                <img id="cover" src="/wide.png" alt="cover">
                <img id="none" src="/wide.png" alt="none">
                <img id="scaledown" src="/wide.png" alt="scaledown">
                <img id="fill" src="/wide.png" alt="fill">
                <img id="max" src="/wide.png" alt="max">
            </body></html>"#,
        ),
        "/wide.png" => reply(200, &[("Content-Type", "image/png")], PNG_4X2),
        _ => reply(404, &[], b"missing"),
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&server.url("/page")).expect("load");
    assert!(loaded.errors.is_empty(), "errors: {:?}", loaded.errors);
    let page = PageView::new(loaded, Size::new(800.0, 600.0));
    let rects = image_rects(&page);
    assert_eq!(rects.len(), 10, "one drawn image per img element");

    // Natural ratio of the 4x2 fixture is 2:1. Every image except the
    // explicit object-fit:fill case must keep that ratio.
    for (index, rect) in rects.iter().enumerate() {
        if index == 8 {
            continue;
        }
        let ratio = rect.width / rect.height;
        assert!(
            (ratio - 2.0).abs() < 0.01,
            "image {index} was stretched to {rect:?} (ratio {ratio})"
        );
    }

    // UA max-width:100% + height:auto shrinks the image to its 20px container.
    approx_rect(rects[0], Rect::new(0.0, 0.0, 20.0, 10.0));
    // Only width set: height follows the natural ratio.
    approx_rect(rects[1], Rect::new(0.0, 10.0, 80.0, 40.0));
    // Only height set: width follows the natural ratio.
    approx_rect(rects[2], Rect::new(0.0, 50.0, 120.0, 60.0));
    // HTML width/height attributes give the ratio when CSS sets one side.
    approx_rect(rects[3], Rect::new(0.0, 110.0, 40.0, 20.0));
    // object-fit: contain fits inside the 80x80 box and centers vertically.
    approx_rect(rects[4], Rect::new(0.0, 150.0, 80.0, 40.0));
    // object-fit: cover fills the box, overflows horizontally, and centers.
    approx_rect(rects[5], Rect::new(-40.0, 210.0, 160.0, 80.0));
    // object-fit: none draws the natural 4x2 image centered in the box.
    approx_rect(rects[6], Rect::new(38.0, 329.0, 4.0, 2.0));
    // object-fit: scale-down does not upscale a small natural image.
    approx_rect(rects[7], Rect::new(38.0, 409.0, 4.0, 2.0));
    // object-fit: fill is the explicit reason to stretch to the box.
    approx_rect(rects[8], Rect::new(0.0, 450.0, 80.0, 80.0));
    // max-width constrains the used width and height follows the ratio.
    approx_rect(rects[9], Rect::new(0.0, 530.0, 100.0, 50.0));
}

#[test]
fn should_size_position_and_repeat_background_images_without_stretching() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><link rel="stylesheet" href="/style.css"></head><body>
                <div id="auto"></div>
                <div id="cover"></div>
                <div id="contain"></div>
                <div id="repeatx"></div>
                <div id="repeaty"></div>
                <div id="norepeat"></div>
            </body></html>"#,
        ),
        "/style.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            br#"html, body { margin: 0; }
                div { display: block; margin: 0; background-image: url(/wide.png); }
                #auto { width: 20px; height: 20px; background-repeat: no-repeat; }
                #cover { width: 40px; height: 40px; background-size: cover; background-repeat: no-repeat; background-position: center; }
                #contain { width: 40px; height: 40px; background-size: contain; background-repeat: no-repeat; background-position: right bottom; }
                #repeatx { width: 20px; height: 10px; background-repeat: repeat-x; background-position: 2px 3px; }
                #repeaty { width: 10px; height: 10px; background-repeat: repeat-y; background-position: 1px 2px; }
                #norepeat { width: 20px; height: 20px; background-repeat: no-repeat; background-position: 10px 5px; }"#,
        ),
        "/wide.png" => reply(200, &[("Content-Type", "image/png")], PNG_4X2),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&server.url("/page")).expect("load");
    assert!(loaded.errors.is_empty(), "errors: {:?}", loaded.errors);
    assert_eq!(loaded.images.len(), 1, "background image should load");
    let page = PageView::new(loaded, Size::new(800.0, 600.0));
    let rects = image_rects(&page);
    assert_eq!(rects.len(), 14, "background tile commands: {rects:?}");
    for rect in &rects {
        let ratio = rect.width / rect.height;
        assert!(
            (ratio - 2.0).abs() < 0.01,
            "background image was stretched to {rect:?} (ratio {ratio})"
        );
    }

    // auto + no-repeat: natural 4x2 at the top-left.
    approx_rect(rects[0], Rect::new(0.0, 0.0, 4.0, 2.0));
    // cover: scale uniformly to 80x40 and center in the 40x40 box.
    approx_rect(rects[1], Rect::new(-20.0, 20.0, 80.0, 40.0));
    // contain + right bottom: 40x20 aligned to the bottom-right corner.
    approx_rect(rects[2], Rect::new(0.0, 80.0, 40.0, 20.0));
    // repeat-x: five 4x2 tiles across 20px, offset by 2px horizontally and
    // 3px vertically.
    for (index, x) in [0.0_f32, 4.0, 8.0, 12.0, 16.0].into_iter().enumerate() {
        approx_rect(rects[3 + index], Rect::new(x, 103.0, 4.0, 2.0));
    }
    // repeat-y: five 4x2 tiles down 10px, offset by 1px horizontally and
    // 2px vertically.
    for (index, y) in [110.0_f32, 112.0, 114.0, 116.0, 118.0]
        .into_iter()
        .enumerate()
    {
        approx_rect(rects[8 + index], Rect::new(1.0, y, 4.0, 2.0));
    }
    // no-repeat with explicit pixel position.
    approx_rect(rects[13], Rect::new(10.0, 125.0, 4.0, 2.0));
}

#[test]
fn should_ignore_print_media_stylesheets_on_screen() {
    let server = TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head>
                <link rel="stylesheet" href="/screen.css">
                <link rel="stylesheet" href="/print.css" media="print">
                <style media="print">#box { display: none; width: 999px; background-color: rgb(255, 0, 0); }</style>
                <style media="screen">#box { height: 30px; }</style>
            </head><body><div id="box"></div></body></html>"#,
        ),
        "/screen.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            b"html, body { margin: 0; } #box { display: block; width: 50px; height: 20px; background-color: rgb(0, 255, 0); }",
        ),
        "/print.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            b"#box { display: none; width: 999px; background-color: rgb(255, 0, 0); }",
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&server.url("/page")).expect("load");
    assert!(loaded.errors.is_empty(), "errors: {:?}", loaded.errors);
    let page = PageView::new(loaded, Size::new(400.0, 300.0));
    let tree = page.layout.as_ref().expect("layout");
    let box_id = tree
        .box_for_node(by_id(&page.loaded.document, "box"))
        .expect("box layout")
        .id;
    let layout_box = tree.get(box_id).expect("box");
    approx(layout_box.border_box.width, 50.0);
    approx(layout_box.border_box.height, 30.0);
    let green = Color::rgba(0, 255, 0, 1.0);
    let red = Color::rgba(255, 0, 0, 1.0);
    assert!(page.display_list.commands.iter().any(|command| matches!(
        command,
        DrawCommand::FillRect { rect, color }
            if *color == green && (rect.width - 50.0).abs() < 0.05 && (rect.height - 30.0).abs() < 0.05
    )));
    assert!(!page.display_list.commands.iter().any(|command| matches!(
        command,
        DrawCommand::FillRect { color, .. } if *color == red
    )));
}

#[test]
fn should_fill_flex_column_free_space_and_sum_flex_row_intrinsic_width() {
    let (document, tree) = layout(
        r#"<main id="main"></main><footer id="footer"></footer>"#,
        r#"
        html, body { margin: 0; }
        body { display: flex; flex-direction: column; height: 100px; }
        main, footer { display: block; }
        main { flex: 1; }
        footer { height: 20px; }
        "#,
        200.0,
        100.0,
    );
    let main = tree
        .get(
            tree.box_for_node(by_id(&document, "main"))
                .expect("main")
                .id,
        )
        .expect("main box");
    let footer = tree
        .get(
            tree.box_for_node(by_id(&document, "footer"))
                .expect("footer")
                .id,
        )
        .expect("footer box");
    approx(main.border_box.height, 80.0);
    approx(footer.border_box.y, 80.0);
    approx(footer.border_box.height, 20.0);

    let (document, tree) = layout(
        r#"<div id="outer"><div id="row"><div id="a"></div> <div id="b"></div></div></div>"#,
        r#"
        html, body { margin: 0; }
        #outer { display: inline-block; }
        #row { display: flex; flex-direction: row; }
        #row div { display: block; width: 50px; height: 10px; }
        "#,
        200.0,
        100.0,
    );
    let row = tree
        .get(tree.box_for_node(by_id(&document, "row")).expect("row").id)
        .expect("row box");
    let outer = tree
        .get(
            tree.box_for_node(by_id(&document, "outer"))
                .expect("outer")
                .id,
        )
        .expect("outer box");
    approx(row.border_box.width, 100.0);
    approx(outer.border_box.width, 100.0);
}

#[test]
fn should_align_inline_replaced_element_on_the_text_baseline() {
    let (document, tree) = layout(
        r#"<div id="line"><img id="pic" src="x.png" width="40" height="20"> <span id="text">Text</span></div>"#,
        r#"
        html, body { margin: 0; }
        #line { display: block; font-size: 16px; line-height: 20px; }
        #pic { width: 40px; }
        "#,
        300.0,
        100.0,
    );
    let line_id = tree
        .box_for_node(by_id(&document, "line"))
        .expect("line")
        .id;
    let line_box = tree
        .boxes
        .iter()
        .find(|layout_box| layout_box.parent == Some(line_id) && !layout_box.lines.is_empty())
        .expect("anonymous line container");
    let line = line_box.lines.first().expect("line box");
    let pic = tree
        .get(tree.box_for_node(by_id(&document, "pic")).expect("pic").id)
        .expect("pic box");
    approx(pic.border_box.width, 40.0);
    approx(pic.border_box.height, 20.0);
    // The image's bottom margin edge sits on the line baseline, not floating
    // below the text or at the top of the line.
    approx(pic.border_box.bottom(), line.baseline);
    approx(pic.border_box.y, line.rect.y);
    let text_fragment = line
        .fragments
        .iter()
        .find(|fragment| fragment.text == "Text")
        .expect("text fragment");
    approx(text_fragment.baseline, line.baseline);
    approx(line.rect.height, 24.0);
}

#[test]
fn should_parse_background_shorthand_position_repeat_and_size_limits() {
    let document = parse_document(
        "<!doctype html><html><body><div id=\"a\"></div><div id=\"b\"></div><div id=\"c\"></div><div id=\"d\"></div></body></html>",
    )
    .document;
    let sheet = parse_stylesheet(
        r#"
        #a {
            background: #0065ff url("x.png") no-repeat center/cover;
            max-width: 100%;
            min-width: 10px;
            max-height: 50%;
            min-height: 2em;
        }
        #b { background-repeat: repeat-x; }
        #c { background-repeat: repeat-y; }
        #d { background-position: right bottom; }
        "#,
        Origin::Author,
    );
    assert!(
        sheet.diagnostics.is_empty(),
        "css diagnostics: {:?}",
        sheet.diagnostics
    );
    let styles: StyleTree = compute_styles(
        &document,
        &[sheet],
        &MediaContext::default(),
        &MatchContext::new(),
    )
    .expect("styles");
    let a = styles.get(by_id(&document, "a")).expect("a style");
    assert_eq!(a.background_color, Color::rgba(0, 101, 255, 1.0));
    assert_eq!(a.background_image.as_deref(), Some("x.png"));
    assert_eq!(a.background_repeat, BackgroundRepeat::NoRepeat);
    assert_eq!(a.background_size, BackgroundSize::Cover);
    assert_eq!(
        a.background_position,
        BackgroundPosition {
            x: ComputedLengthPercentage::Percent(50.0),
            y: ComputedLengthPercentage::Percent(50.0),
        }
    );
    assert_eq!(a.max_width, Some(ComputedLengthPercentage::Percent(100.0)));
    assert_eq!(a.min_width, Some(ComputedLengthPercentage::Px(10.0)));
    assert_eq!(a.max_height, Some(ComputedLengthPercentage::Percent(50.0)));
    assert_eq!(a.min_height, Some(ComputedLengthPercentage::Px(32.0)));

    let b = styles.get(by_id(&document, "b")).expect("b style");
    assert_eq!(b.background_repeat, BackgroundRepeat::RepeatX);
    let c = styles.get(by_id(&document, "c")).expect("c style");
    assert_eq!(c.background_repeat, BackgroundRepeat::RepeatY);
    let d = styles.get(by_id(&document, "d")).expect("d style");
    assert_eq!(
        d.background_position,
        BackgroundPosition {
            x: ComputedLengthPercentage::Percent(100.0),
            y: ComputedLengthPercentage::Percent(100.0),
        }
    );
}

#[test]
fn should_decode_svg_arcs_and_evenodd_holes() {
    // A ring made from two arcs plus an even-odd inner hole. This guards the
    // path features used by real logo SVGs such as the Rust logo.
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32">
        <path d="M16 2 A14 14 0 1 0 16 30 A14 14 0 1 0 16 2 Z M16 10 A6 6 0 1 1 16 22 A6 6 0 1 1 16 10 Z" fill="#000000" fill-rule="evenodd"/>
    </svg>"##;
    let image = vanta::renderer::decode_svg(svg, &vanta::renderer::ImageLimits::default())
        .expect("svg decode");
    assert_eq!((image.width(), image.height()), (32, 32));
    let pixels = image.pixels();
    let pixel = |x: u32, y: u32| {
        let index = ((y * image.width() + x) * 4) as usize;
        [
            pixels[index],
            pixels[index + 1],
            pixels[index + 2],
            pixels[index + 3],
        ]
    };
    // Outer ring is filled, the center hole is transparent.
    assert!(pixel(16, 5)[3] > 0, "outer ring should be painted");
    assert_eq!(pixel(16, 16)[3], 0, "even-odd hole should be transparent");
}
