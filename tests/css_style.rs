use vanta::css::CssErrorKind;
use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::style::{
    AbsoluteFontSize, BackgroundRepeat, BackgroundSize, BorderStyle, Color,
    ComputedLengthPercentage, ComputedLengthPercentageAuto, Display, FontFamily, FontStyle,
    GenericFamily, LengthUnit, MatchContext, MediaContext, MediaType, ObjectFit, Origin, StyleTree,
    TextAlign, compute_styles, default_user_agent_stylesheet, parse_inline_style, parse_stylesheet,
};

fn parse_document_no_errors(html: &str) -> Document {
    let source = format!("<!doctype html>{html}");
    let parsed = parse_document(&source);
    assert!(
        parsed.errors.is_empty(),
        "HTML fixture errors for {html:?}: {:?}",
        parsed.errors
    );
    assert!(parsed.document.check_invariants().is_ok());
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

fn compute(
    document: &Document,
    sheets: &[vanta::style::Stylesheet],
    media: &MediaContext,
) -> StyleTree {
    compute_styles(document, sheets, media, &MatchContext::new()).expect("style computation")
}

fn styled(document: &Document, css: &str, id: &str) -> vanta::style::ComputedStyle {
    let sheet = parse_stylesheet(css, Origin::Author);
    let tree = compute(document, &[sheet], &MediaContext::default());
    tree.get(by_id(document, id))
        .unwrap_or_else(|| panic!("no computed style for #{id}"))
        .clone()
}

fn px(value: f32) -> ComputedLengthPercentageAuto {
    ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Px(value))
}

#[test]
fn should_compute_initial_values_for_every_supported_property() {
    let document = parse_document_no_errors("<html><body><div id=\"x\"></div></body></html>");
    let style = styled(&document, "", "x");
    assert_eq!(style.color, Color::rgba(0, 0, 0, 1.0));
    assert_eq!(style.background_color, Color::rgba(0, 0, 0, 0.0));
    assert_eq!(
        style.font_family,
        vec![FontFamily::Generic(GenericFamily::Serif)]
    );
    assert_eq!(style.font_size, 16.0);
    assert_eq!(style.font_weight, 400.0);
    assert_eq!(style.font_style, FontStyle::Normal);
    assert_eq!(style.text_align, TextAlign::Start);
    assert_eq!(style.display, Display::Inline);
    assert_eq!(style.width, ComputedLengthPercentageAuto::Auto);
    assert_eq!(style.height, ComputedLengthPercentageAuto::Auto);
    assert_eq!(style.margin.top, px(0.0));
    assert_eq!(style.margin.right, px(0.0));
    assert_eq!(style.margin.bottom, px(0.0));
    assert_eq!(style.margin.left, px(0.0));
    assert_eq!(style.padding.top, ComputedLengthPercentage::Px(0.0));
    assert_eq!(style.padding.right, ComputedLengthPercentage::Px(0.0));
    assert_eq!(style.padding.bottom, ComputedLengthPercentage::Px(0.0));
    assert_eq!(style.padding.left, ComputedLengthPercentage::Px(0.0));
    for side in [
        style.border.top,
        style.border.right,
        style.border.bottom,
        style.border.left,
    ] {
        assert_eq!(side.style, BorderStyle::None);
        assert_eq!(side.width, 0.0);
        assert_eq!(side.color, Color::rgba(0, 0, 0, 1.0));
    }
    assert!(!style.layout_excluded);
    assert_eq!(style, vanta::style::ComputedStyle::initial());
}

#[test]
fn should_compute_all_properties_and_shorthands() {
    let document = parse_document_no_errors("<html><body><div id=\"box\"></div></body></html>");
    let style = styled(
        &document,
        r#"
        #box {
            color: #336699;
            background-color: rgba(10, 20, 30, 0.5);
            font-family: "Inter", Arial, sans-serif;
            font-size: 20px;
            font-weight: 600;
            font-style: italic;
            text-align: center;
            display: inline-block;
            width: 50%;
            height: 120px;
            margin: 10px 20px 30px 40px;
            padding: 5px 10px;
            border: 2px solid #ff0000;
        }
        "#,
        "box",
    );
    assert_eq!(style.color, Color::rgba(0x33, 0x66, 0x99, 1.0));
    assert_eq!(style.background_color, Color::rgba(10, 20, 30, 0.5));
    assert_eq!(
        style.font_family,
        vec![
            FontFamily::Named("Inter".to_string()),
            FontFamily::Named("Arial".to_string()),
            FontFamily::Generic(GenericFamily::SansSerif),
        ]
    );
    assert_eq!(style.font_size, 20.0);
    assert_eq!(style.font_weight, 600.0);
    assert_eq!(style.font_style, FontStyle::Italic);
    assert_eq!(style.text_align, TextAlign::Center);
    assert_eq!(style.display, Display::InlineBlock);
    assert_eq!(
        style.width,
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Percent(50.0))
    );
    assert_eq!(style.height, px(120.0));
    assert_eq!(style.margin.top, px(10.0));
    assert_eq!(style.margin.right, px(20.0));
    assert_eq!(style.margin.bottom, px(30.0));
    assert_eq!(style.margin.left, px(40.0));
    assert_eq!(style.padding.top, ComputedLengthPercentage::Px(5.0));
    assert_eq!(style.padding.right, ComputedLengthPercentage::Px(10.0));
    assert_eq!(style.padding.bottom, ComputedLengthPercentage::Px(5.0));
    assert_eq!(style.padding.left, ComputedLengthPercentage::Px(10.0));
    for side in [
        style.border.top,
        style.border.right,
        style.border.bottom,
        style.border.left,
    ] {
        assert_eq!(side.width, 2.0);
        assert_eq!(side.style, BorderStyle::Solid);
        assert_eq!(side.color, Color::rgba(255, 0, 0, 1.0));
    }
    assert!(!style.layout_excluded);
}

#[test]
fn should_parse_all_documented_color_forms() {
    let document = parse_document_no_errors("<html><body><div id=\"x\"></div></body></html>");
    let cases = [
        ("#abc", Color::rgba(170, 187, 204, 1.0)),
        ("#abcd", Color::rgba(170, 187, 204, 221.0 / 255.0)),
        ("#aabbccdd", Color::rgba(170, 187, 204, 221.0 / 255.0)),
        ("rgb(300, -10, 128)", Color::rgba(255, 0, 128, 1.0)),
        ("rgb(100%, 0%, 50%)", Color::rgba(255, 0, 128, 1.0)),
        ("rgb(10 20 30 / 50%)", Color::rgba(10, 20, 30, 0.5)),
        ("rgba(1, 2, 3, 4)", Color::rgba(1, 2, 3, 1.0)),
        ("hsl(120deg, 100%, 50%)", Color::rgba(0, 255, 0, 1.0)),
        ("hsl(0.5turn 100% 50%)", Color::rgba(0, 255, 255, 1.0)),
        ("hsla(0, 100%, 50%, 0.25)", Color::rgba(255, 0, 0, 0.25)),
        ("orange", Color::rgba(255, 165, 0, 1.0)),
        ("transparent", Color::rgba(0, 0, 0, 0.0)),
        ("red", Color::rgba(255, 0, 0, 1.0)),
        ("rebeccapurple", Color::rgba(102, 51, 153, 1.0)),
    ];
    for (color_text, expected) in cases {
        let css = format!("#x {{ color: {color_text}; }}");
        let style = styled(&document, &css, "x");
        assert_eq!(style.color, expected, "color {color_text}");
    }

    let style = styled(
        &document,
        "#x { color: rgb(1, 2, 3); background-color: currentColor; border-color: currentColor; }",
        "x",
    );
    assert_eq!(style.background_color, style.color);
    assert_eq!(style.border.top.color, style.color);
    assert_eq!(style.border.top.style, BorderStyle::None);
    assert_eq!(style.border.top.width, 0.0);

    let invalid = parse_stylesheet(
        "#x { color: rgb(1, 2); background-color: not-a-color; border: 1px solid rgb(); }",
        Origin::Author,
    );
    assert_eq!(invalid.rules.len(), 1);
    assert!(invalid.rules[0].declarations.is_empty());
    assert_eq!(
        invalid
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.kind == CssErrorKind::InvalidValue)
            .count(),
        3
    );
}

#[test]
fn should_resolve_font_sizes_weights_and_families() {
    let document = parse_document_no_errors(
        r#"<html><body>
        <div id="parent">
          <div id="em"></div><div id="rem"></div><div id="pct"></div>
          <div id="large"></div><div id="kw"></div><div id="zero"></div>
          <div id="bold"></div><div id="bolder"></div><div id="lighter"></div>
          <div id="letters"></div><div id="family"></div>
        </div>
        </body></html>"#,
    );
    let css = r#"
        html { font-size: 20px; color: blue; }
        #parent { font-size: 2em; }
        #em { font-size: 1.5em; }
        #rem { font-size: 2rem; }
        #pct { font-size: 50%; }
        #large { font-size: larger; }
        #kw { font-size: x-large; }
        #zero { font-size: 0; }
        #bold { font-weight: bold; }
        #bolder { font-weight: bolder; }
        #lighter { font-weight: lighter; }
        #letters { font-family: Times New Roman, serif; }
        #family { font-family: "A B", monospace; }
        #parent { font-weight: 400; }
    "#;
    assert_eq!(styled(&document, css, "parent").font_size, 40.0);
    assert_eq!(styled(&document, css, "em").font_size, 60.0);
    assert_eq!(styled(&document, css, "rem").font_size, 40.0);
    assert_eq!(styled(&document, css, "pct").font_size, 20.0);
    assert_eq!(styled(&document, css, "large").font_size, 48.0);
    assert_eq!(
        styled(&document, css, "kw").font_size,
        AbsoluteFontSize::XLarge.px()
    );
    assert_eq!(styled(&document, css, "zero").font_size, 0.0);
    assert_eq!(
        styled(&document, css, "em").color,
        Color::rgba(0, 0, 255, 1.0)
    );
    assert_eq!(styled(&document, css, "bold").font_weight, 700.0);
    assert_eq!(styled(&document, css, "bolder").font_weight, 700.0);
    assert_eq!(styled(&document, css, "lighter").font_weight, 100.0);
    assert_eq!(
        styled(&document, css, "letters").font_family,
        vec![
            FontFamily::Named("Times New Roman".to_string()),
            FontFamily::Generic(GenericFamily::Serif),
        ]
    );
    assert_eq!(
        styled(&document, css, "family").font_family,
        vec![
            FontFamily::Named("A B".to_string()),
            FontFamily::Generic(GenericFamily::Monospace),
        ]
    );

    let parent_bold = styled(
        &document,
        "#parent { font-weight: 700; } #bolder { font-weight: bolder; } #lighter { font-weight: lighter; }",
        "bolder",
    );
    assert_eq!(parent_bold.font_weight, 900.0);
    let parent_bold_lighter = styled(
        &document,
        "#parent { font-weight: 700; } #lighter { font-weight: lighter; }",
        "lighter",
    );
    assert_eq!(parent_bold_lighter.font_weight, 400.0);

    let url_units = styled(
        &document,
        "html { font-size: 20px; } #parent { font-size: 20px; } #em { font-size: 2em; width: 2em; margin-left: 1em; padding-left: 1rem; }",
        "em",
    );
    assert_eq!(url_units.width, px(80.0));
    assert_eq!(url_units.margin.left, px(40.0));
    assert_eq!(url_units.padding.left, ComputedLengthPercentage::Px(20.0));

    let invalid = parse_stylesheet(
        "#x { font-size: -1px; font-weight: 0; font-family: serif sans-serif; }",
        Origin::Author,
    );
    assert!(invalid.rules[0].declarations.is_empty());
    assert_eq!(invalid.diagnostics.len(), 3);
}

#[test]
fn should_resolve_lengths_percentages_auto_and_border_widths() {
    let document = parse_document_no_errors("<html><body><div id=\"x\"></div></body></html>");
    let style = styled(
        &document,
        r#"
        html { font-size: 10px; }
        #x {
            font-size: 2em;
            width: 2em;
            height: 1rem;
            margin: auto 1in 1cm 0;
            padding: 1pt 1pc 2.54cm 25.4mm;
            border-top: thin solid red;
            border-right: medium dashed currentColor;
            border-bottom: thick dotted #0f0;
            border-left: 1em double blue;
        }
        "#,
        "x",
    );
    assert_eq!(style.font_size, 20.0);
    assert_eq!(style.width, px(40.0));
    assert_eq!(style.height, px(10.0));
    assert_eq!(style.margin.top, ComputedLengthPercentageAuto::Auto);
    assert_eq!(style.margin.right, px(96.0));
    assert_eq!(style.margin.bottom, px(96.0 / 2.54));
    assert_eq!(style.margin.left, px(0.0));
    assert_eq!(style.padding.top, ComputedLengthPercentage::Px(96.0 / 72.0));
    assert_eq!(style.padding.right, ComputedLengthPercentage::Px(16.0));
    assert_eq!(style.padding.bottom, ComputedLengthPercentage::Px(96.0));
    assert_eq!(style.padding.left, ComputedLengthPercentage::Px(96.0));
    assert_eq!(style.border.top.width, 1.0);
    assert_eq!(style.border.top.style, BorderStyle::Solid);
    assert_eq!(style.border.top.color, Color::rgba(255, 0, 0, 1.0));
    assert_eq!(style.border.right.width, 3.0);
    assert_eq!(style.border.right.style, BorderStyle::Dashed);
    assert_eq!(style.border.right.color, style.color);
    assert_eq!(style.border.bottom.width, 5.0);
    assert_eq!(style.border.bottom.style, BorderStyle::Dotted);
    assert_eq!(style.border.bottom.color, Color::rgba(0, 255, 0, 1.0));
    assert_eq!(style.border.left.width, 20.0);
    assert_eq!(style.border.left.style, BorderStyle::Double);
    assert_eq!(style.border.left.color, Color::rgba(0, 0, 255, 1.0));
    assert_eq!(style.display, Display::Inline);

    let style = styled(
        &document,
        "#x { border-width: 2px 4px; border-style: solid dashed dotted; border-color: red green blue; }",
        "x",
    );
    assert_eq!(style.border.top.width, 2.0);
    assert_eq!(style.border.right.width, 4.0);
    assert_eq!(style.border.bottom.width, 2.0);
    assert_eq!(style.border.left.width, 4.0);
    assert_eq!(style.border.top.style, BorderStyle::Solid);
    assert_eq!(style.border.right.style, BorderStyle::Dashed);
    assert_eq!(style.border.bottom.style, BorderStyle::Dotted);
    assert_eq!(style.border.left.style, BorderStyle::Dashed);
    assert_eq!(style.border.top.color, Color::rgba(255, 0, 0, 1.0));
    assert_eq!(style.border.right.color, Color::rgba(0, 128, 0, 1.0));
    assert_eq!(style.border.bottom.color, Color::rgba(0, 0, 255, 1.0));
    assert_eq!(style.border.left.color, Color::rgba(0, 128, 0, 1.0));

    let style = styled(
        &document,
        "#x { border-top-width: 7px; border-top-style: solid; border-right-style: solid; border-width: 9px; }",
        "x",
    );
    assert_eq!(style.border.top.width, 9.0);
    assert_eq!(style.border.right.width, 9.0);
    assert_eq!(style.border.bottom.width, 0.0);
    assert_eq!(style.border.left.width, 0.0);
    assert_eq!(style.border.bottom.style, BorderStyle::None);
    assert_eq!(style.border.right.style, BorderStyle::Solid);

    let style = styled(
        &document,
        "#x { width: auto; height: 25%; margin: 0; padding: 0; }",
        "x",
    );
    assert_eq!(style.width, ComputedLengthPercentageAuto::Auto);
    assert_eq!(
        style.height,
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Percent(25.0))
    );
    assert_eq!(style.margin.top, px(0.0));
    assert_eq!(style.padding.left, ComputedLengthPercentage::Px(0.0));

    let invalid = parse_stylesheet(
        "#x { width: -1px; height: 10; margin: 1px 2px 3px 4px 5px; padding: -1px; border-width: -2px; border-style: bogus; }",
        Origin::Author,
    );
    assert!(invalid.rules[0].declarations.is_empty());
    assert_eq!(invalid.diagnostics.len(), 6);
    assert!(
        invalid
            .diagnostics
            .iter()
            .all(|d| d.kind == CssErrorKind::InvalidValue)
    );
    let _ = LengthUnit::Px;
}

#[test]
fn should_handle_css_wide_keywords_and_inheritance() {
    let document = parse_document_no_errors(
        r#"<html><body>
        <div id="parent">
          <div id="child"></div>
          <div id="width-inherit"></div>
          <div id="border-inherit"></div>
          <div id="unset"></div>
        </div>
        </body></html>"#,
    );
    let css = r#"
        #parent {
            color: rgb(255, 0, 0);
            font-size: 20px;
            font-family: monospace;
            font-weight: 600;
            font-style: italic;
            text-align: center;
            background-color: rgb(0, 128, 0);
            display: block;
            width: 100px;
            height: 50px;
            margin: 10px;
            padding: 7px;
            border: 3px solid blue;
        }
        #child {
            color: inherit;
            font-size: 2em;
            font-family: initial;
            font-weight: unset;
            font-style: unset;
            text-align: inherit;
            text-align: unset;
            width: initial;
            height: unset;
            margin: inherit;
            padding: unset;
            border-color: inherit;
            background-color: currentColor;
            display: unset;
        }
        #width-inherit { width: inherit; color: red; }
        #border-inherit { border: inherit; }
        #unset { color: unset; width: unset; margin: unset; }
    "#;
    let parent = styled(&document, css, "parent");
    assert_eq!(parent.color, Color::rgba(255, 0, 0, 1.0));
    assert_eq!(parent.font_size, 20.0);
    let child = styled(&document, css, "child");
    assert_eq!(child.color, Color::rgba(255, 0, 0, 1.0));
    assert_eq!(child.font_size, 40.0);
    assert_eq!(
        child.font_family,
        vec![FontFamily::Generic(GenericFamily::Serif)]
    );
    assert_eq!(child.font_weight, 600.0);
    assert_eq!(child.font_style, FontStyle::Italic);
    assert_eq!(child.text_align, TextAlign::Center);
    assert_eq!(child.width, ComputedLengthPercentageAuto::Auto);
    assert_eq!(child.height, ComputedLengthPercentageAuto::Auto);
    assert_eq!(child.margin.top, px(10.0));
    assert_eq!(child.margin.right, px(10.0));
    assert_eq!(child.margin.bottom, px(10.0));
    assert_eq!(child.margin.left, px(10.0));
    assert_eq!(child.padding.top, ComputedLengthPercentage::Px(0.0));
    assert_eq!(child.background_color, child.color);
    assert_eq!(child.display, Display::Inline);
    assert_eq!(child.border.top.color, Color::rgba(0, 0, 255, 1.0));
    assert_eq!(child.border.top.style, BorderStyle::None);
    assert_eq!(child.border.top.width, 0.0);

    let width_inherit = styled(&document, css, "width-inherit");
    assert_eq!(width_inherit.width, px(100.0));
    assert_eq!(width_inherit.color, Color::rgba(255, 0, 0, 1.0));

    let border_inherit = styled(&document, css, "border-inherit");
    for side in [
        border_inherit.border.top,
        border_inherit.border.right,
        border_inherit.border.bottom,
        border_inherit.border.left,
    ] {
        assert_eq!(side.width, 3.0);
        assert_eq!(side.style, BorderStyle::Solid);
        assert_eq!(side.color, Color::rgba(0, 0, 255, 1.0));
    }
    assert_eq!(border_inherit.margin.top, px(0.0));

    let unset = styled(&document, css, "unset");
    assert_eq!(unset.color, Color::rgba(255, 0, 0, 1.0));
    assert_eq!(unset.width, ComputedLengthPercentageAuto::Auto);
    assert_eq!(unset.margin.top, px(0.0));

    // Root inherit falls back to initial values.
    let root_style = styled(
        &document,
        "html { color: inherit; font-size: inherit; width: unset; }",
        "parent",
    );
    assert_eq!(root_style.color, Color::rgba(0, 0, 0, 1.0));
    assert_eq!(root_style.font_size, 16.0);

    // Parent computed value is inherited, not the parent's specified value.
    let computed_inherit = styled(
        &document,
        "#parent { font-size: 10px; } #child { font-size: 150%; width: 2em; margin-left: 5%; } #width-inherit { width: inherit; font-size: inherit; }",
        "child",
    );
    assert_eq!(computed_inherit.font_size, 15.0);
    assert_eq!(computed_inherit.width, px(30.0));
    assert_eq!(
        computed_inherit.margin.left,
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Percent(5.0))
    );
    let width_inherit = styled(
        &document,
        "#parent { font-size: 10px; width: 2em; margin-left: 5%; } #width-inherit { width: inherit; margin-left: inherit; }",
        "width-inherit",
    );
    assert_eq!(width_inherit.width, px(20.0));
    assert_eq!(
        width_inherit.margin.left,
        ComputedLengthPercentageAuto::Length(ComputedLengthPercentage::Percent(5.0))
    );
}

#[test]
fn should_apply_cascade_origins_importance_specificity_and_source_order() {
    let document = parse_document_no_errors(
        r#"<html><body>
        <div id="normal"></div>
        <div id="author-important"></div>
        <div id="user-important"></div>
        <div id="ua-important"></div>
        <div id="specificity" class="a" data-k="1"></div>
        <div id="order" class="a"></div>
        <div id="zero-specificity" class="a"></div>
        </body></html>"#,
    );
    let ua = parse_stylesheet(
        r#"
        div { color: rgb(0, 128, 0); }
        #author-important { color: rgb(0, 128, 0); }
        #user-important { color: rgb(0, 128, 0); }
        #ua-important { color: rgb(0, 128, 0) !important; }
        #specificity { color: rgb(255, 0, 0); }
        "#,
        Origin::UserAgent,
    );
    let user = parse_stylesheet(
        r#"
        div { color: rgb(128, 128, 0); }
        #user-important { color: rgb(255, 255, 0) !important; }
        #ua-important { color: rgb(255, 255, 0) !important; }
        "#,
        Origin::User,
    );
    let author = parse_stylesheet(
        r#"
        div { color: rgb(0, 0, 255); }
        #normal { color: rgb(255, 0, 0); }
        #author-important { color: rgb(255, 0, 0) !important; }
        #user-important { color: rgb(255, 0, 0) !important; }
        #ua-important { color: rgb(255, 0, 0) !important; }
        div.a[data-k="1"] { color: rgb(0, 0, 255); }
        .a { color: rgb(255, 0, 0); }
        #order { color: rgb(255, 0, 0); }
        #order { color: rgb(0, 255, 0); }
        #order { color: rgb(0, 0, 255); color: rgb(1, 2, 3); }
        div#zero-specificity { color: rgb(255, 0, 0); }
        :where(#zero-specificity) { color: rgb(0, 255, 0); }
        "#,
        Origin::Author,
    );
    let tree = compute(&document, &[ua, user, author], &MediaContext::default());

    assert_eq!(
        tree.get(by_id(&document, "normal")).unwrap().color,
        Color::rgba(255, 0, 0, 1.0)
    );
    assert_eq!(
        tree.get(by_id(&document, "author-important"))
            .unwrap()
            .color,
        Color::rgba(255, 0, 0, 1.0)
    );
    assert_eq!(
        tree.get(by_id(&document, "user-important")).unwrap().color,
        Color::rgba(255, 255, 0, 1.0)
    );
    assert_eq!(
        tree.get(by_id(&document, "ua-important")).unwrap().color,
        Color::rgba(0, 128, 0, 1.0)
    );
    assert_eq!(
        tree.get(by_id(&document, "specificity")).unwrap().color,
        Color::rgba(0, 0, 255, 1.0)
    );
    assert_eq!(
        tree.get(by_id(&document, "order")).unwrap().color,
        Color::rgba(1, 2, 3, 1.0)
    );
    assert_eq!(
        tree.get(by_id(&document, "zero-specificity"))
            .unwrap()
            .color,
        Color::rgba(255, 0, 0, 1.0)
    );
}

#[test]
fn should_apply_inline_styles_with_importance_and_specificity() {
    let document = parse_document_no_errors(
        r#"<html><body>
        <div id="x" style="color: rgb(128, 0, 128); background-color: rgb(1, 2, 3) !important; width: 10px; width: 20px;"></div>
        <div id="y" style="color: rgb(128, 0, 128) !important;"></div>
        </body></html>"#,
    );
    let author = parse_stylesheet(
        r#"
        div#x { color: rgb(255, 165, 0); background-color: rgb(255, 255, 255) !important; width: 30px; }
        #y { color: rgb(255, 165, 0) !important; }
        "#,
        Origin::Author,
    );
    let tree = compute(&document, &[author], &MediaContext::default());
    let x = tree.get(by_id(&document, "x")).unwrap();
    assert_eq!(x.color, Color::rgba(128, 0, 128, 1.0));
    assert_eq!(x.background_color, Color::rgba(1, 2, 3, 1.0));
    assert_eq!(x.width, px(20.0));
    let y = tree.get(by_id(&document, "y")).unwrap();
    assert_eq!(y.color, Color::rgba(128, 0, 128, 1.0));
}

#[test]
fn should_evaluate_media_queries_and_skip_unsupported_at_rules() {
    let document = parse_document_no_errors(
        r#"<html><body>
        <div id="a"></div><div id="b"></div><div id="c"></div><div id="d"></div>
        <div id="e"></div><div id="f"></div><div id="g"></div><div id="h"></div>
        <div id="i"></div><div id="bad"></div><div id="tv"></div><div id="nested"></div>
        <div id="supports"></div><div id="unknown"></div>
        </body></html>"#,
    );
    let css = r#"
        @media screen { #a { color: rgb(255, 0, 0); } }
        @media print { #b { color: rgb(0, 0, 255); } }
        @media screen and (min-width: 800px) { #c { width: 100px; } }
        @media screen and (max-width: 500px) { #d { width: 50px; } }
        @media (orientation: landscape) { #e { height: 10px; } }
        @media (orientation: portrait) { #f { height: 20px; } }
        @media not screen { #g { color: rgb(0, 128, 0); } }
        @media screen, print { #h { color: rgb(128, 0, 128); } }
        @media (min-width: 2em) { #i { height: 7px; } }
        @media screen and (unknown-feature: 1px) { #bad { color: rgb(255, 0, 0); } }
        @media tv { #tv { color: rgb(255, 0, 0); } }
        @media screen { @media (min-width: 100px) { #nested { color: rgb(0, 255, 0); } } }
        @supports (display: block) { #supports { color: rgb(255, 0, 0); } }
        @unknown foo { #unknown { color: rgb(255, 0, 0); } }
    "#;
    let sheet = parse_stylesheet(css, Origin::Author);
    let kinds: Vec<CssErrorKind> = sheet.diagnostics.iter().map(|d| d.kind).collect();
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == CssErrorKind::UnsupportedAtRule)
            .count(),
        2
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == CssErrorKind::InvalidMediaQuery)
            .count(),
        1
    );
    assert!(!kinds.contains(&CssErrorKind::InvalidValue));

    let screen = compute(
        &document,
        std::slice::from_ref(&sheet),
        &MediaContext::default(),
    );
    assert_eq!(
        screen.get(by_id(&document, "a")).unwrap().color,
        Color::rgba(255, 0, 0, 1.0)
    );
    assert_eq!(
        screen.get(by_id(&document, "b")).unwrap().color,
        Color::rgba(0, 0, 0, 1.0)
    );
    assert_eq!(screen.get(by_id(&document, "c")).unwrap().width, px(100.0));
    assert_eq!(
        screen.get(by_id(&document, "d")).unwrap().width,
        ComputedLengthPercentageAuto::Auto
    );
    assert_eq!(screen.get(by_id(&document, "e")).unwrap().height, px(10.0));
    assert_eq!(
        screen.get(by_id(&document, "f")).unwrap().height,
        ComputedLengthPercentageAuto::Auto
    );
    assert_eq!(
        screen.get(by_id(&document, "g")).unwrap().color,
        Color::rgba(0, 0, 0, 1.0)
    );
    assert_eq!(
        screen.get(by_id(&document, "h")).unwrap().color,
        Color::rgba(128, 0, 128, 1.0)
    );
    assert_eq!(screen.get(by_id(&document, "i")).unwrap().height, px(7.0));
    assert_eq!(
        screen.get(by_id(&document, "bad")).unwrap().color,
        Color::rgba(0, 0, 0, 1.0)
    );
    assert_eq!(
        screen.get(by_id(&document, "tv")).unwrap().color,
        Color::rgba(0, 0, 0, 1.0)
    );
    assert_eq!(
        screen.get(by_id(&document, "nested")).unwrap().color,
        Color::rgba(0, 255, 0, 1.0)
    );
    assert_eq!(
        screen.get(by_id(&document, "supports")).unwrap().color,
        Color::rgba(0, 0, 0, 1.0)
    );
    assert_eq!(
        screen.get(by_id(&document, "unknown")).unwrap().color,
        Color::rgba(0, 0, 0, 1.0)
    );

    let print = compute(
        &document,
        std::slice::from_ref(&sheet),
        &MediaContext::print(1024.0, 768.0),
    );
    assert_eq!(
        print.get(by_id(&document, "a")).unwrap().color,
        Color::rgba(0, 0, 0, 1.0)
    );
    assert_eq!(
        print.get(by_id(&document, "b")).unwrap().color,
        Color::rgba(0, 0, 255, 1.0)
    );
    assert_eq!(
        print.get(by_id(&document, "g")).unwrap().color,
        Color::rgba(0, 128, 0, 1.0)
    );
    assert_eq!(
        print.get(by_id(&document, "h")).unwrap().color,
        Color::rgba(128, 0, 128, 1.0)
    );

    let small_portrait = compute(&document, &[sheet], &MediaContext::screen(400.0, 600.0));
    assert_eq!(
        small_portrait.get(by_id(&document, "c")).unwrap().width,
        ComputedLengthPercentageAuto::Auto
    );
    assert_eq!(
        small_portrait.get(by_id(&document, "d")).unwrap().width,
        px(50.0)
    );
    assert_eq!(
        small_portrait.get(by_id(&document, "e")).unwrap().height,
        ComputedLengthPercentageAuto::Auto
    );
    assert_eq!(
        small_portrait.get(by_id(&document, "f")).unwrap().height,
        px(20.0)
    );

    let context = MediaContext::screen(800.0, 600.0);
    assert_eq!(context.media_type, MediaType::Screen);
}

#[test]
fn should_recover_from_invalid_declarations_and_report_diagnostics() {
    let document = parse_document_no_errors("<html><body><div id=\"x\"></div></body></html>");
    let css = r#"
        #x {
            color: red;
            unknown-prop: 1px;
            width: -5px;
            color: blue !important;
            background-color: rgb(1, 2);
            padding: 1px 2px;
            margin: 1px 2px 3px 4px 5px;
            border: 1px solid;
        }
        @unknown foo { #x { color: green; } }
        div::before { color: yellow; }
        @import "other.css";
        @font-face { font-family: "X"; src: local("X"); }
        @keyframes spin { from { color: red; } }
        @supports (display: block) { #x { color: green; } }
        @charset "utf-8";
        @namespace svg url(http://www.w3.org/2000/svg);
        @layer base { #x { color: green; } }
    "#;
    let sheet = parse_stylesheet(css, Origin::Author);
    let kinds: Vec<CssErrorKind> = sheet.diagnostics.iter().map(|d| d.kind).collect();
    assert!(kinds.contains(&CssErrorKind::UnsupportedProperty));
    assert!(kinds.contains(&CssErrorKind::InvalidValue));
    assert!(kinds.contains(&CssErrorKind::UnsupportedSelector));
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == CssErrorKind::UnsupportedAtRule)
            .count(),
        6
    );
    assert!(sheet.rules.iter().all(|rule| rule.declarations.iter().all(
        |decl| decl.property.name() != "color"
            || decl.value.clone()
                != vanta::style::SpecifiedValue::Wide(vanta::style::CssWideKeyword::Initial)
    )));

    let tree = compute(&document, &[sheet], &MediaContext::default());
    let style = tree.get(by_id(&document, "x")).unwrap();
    assert_eq!(style.color, Color::rgba(0, 0, 255, 1.0));
    assert_eq!(style.background_color, Color::rgba(0, 0, 0, 0.0));
    assert_eq!(style.width, ComputedLengthPercentageAuto::Auto);
    assert_eq!(style.padding.top, ComputedLengthPercentage::Px(1.0));
    assert_eq!(style.padding.right, ComputedLengthPercentage::Px(2.0));
    assert_eq!(style.padding.bottom, ComputedLengthPercentage::Px(1.0));
    assert_eq!(style.padding.left, ComputedLengthPercentage::Px(2.0));
    assert_eq!(style.margin.top, px(0.0));
    assert_eq!(style.border.top.style, BorderStyle::Solid);
    assert_eq!(style.border.top.width, 1.0);
    assert_eq!(style.border.top.color, style.color);
}

#[test]
fn should_exclude_display_none_subtrees_and_report_inline_diagnostics() {
    let document = parse_document_no_errors(
        r#"<html><body>
        <div id="hidden" style="display: none; color: red;"><div id="child"></div></div>
        <div id="shown" style="display: block; margin: 1px 2px; color: rgb(0, 0, 255) !important; width: not-a-width;"></div>
        </body></html>"#,
    );
    let author = parse_stylesheet(
        r#"
        #hidden { color: blue; }
        #shown { color: green !important; margin-left: 9px; padding-left: 4px; }
        "#,
        Origin::Author,
    );
    let tree = compute(&document, &[author], &MediaContext::default());
    let hidden = tree.get(by_id(&document, "hidden")).unwrap();
    let child = tree.get(by_id(&document, "child")).unwrap();
    assert_eq!(hidden.display, Display::None);
    assert!(hidden.layout_excluded);
    assert_eq!(hidden.color, Color::rgba(255, 0, 0, 1.0));
    assert!(child.layout_excluded);
    assert_eq!(child.color, Color::rgba(255, 0, 0, 1.0));

    let shown = tree.get(by_id(&document, "shown")).unwrap();
    assert_eq!(shown.display, Display::Block);
    assert!(!shown.layout_excluded);
    assert_eq!(shown.color, Color::rgba(0, 0, 255, 1.0));
    assert_eq!(shown.margin.top, px(1.0));
    assert_eq!(shown.margin.left, px(2.0));
    assert_eq!(shown.padding.left, ComputedLengthPercentage::Px(4.0));
    assert_eq!(tree.diagnostics.len(), 1);
    let diagnostic = tree.diagnostics[0];
    assert_eq!(diagnostic.kind, CssErrorKind::InvalidValue);
    assert_eq!(diagnostic.element, Some(by_id(&document, "shown")));
    assert_eq!(tree.dropped_diagnostics, 0);
}

#[test]
fn should_recompute_after_dom_mutation_and_support_default_ua_sheet() {
    let mut document = parse_document_no_errors("<html><body><div id=\"x\"></div></body></html>");
    let sheet = parse_stylesheet("#x { color: red; }", Origin::Author);
    let tree = compute(
        &document,
        std::slice::from_ref(&sheet),
        &MediaContext::default(),
    );
    let x = by_id(&document, "x");
    assert_eq!(tree.get(x).unwrap().color, Color::rgba(255, 0, 0, 1.0));

    document
        .set_attribute(x, "style", "color: blue;")
        .expect("set inline style");
    let tree = compute(
        &document,
        std::slice::from_ref(&sheet),
        &MediaContext::default(),
    );
    assert_eq!(tree.get(x).unwrap().color, Color::rgba(0, 0, 255, 1.0));

    document
        .remove_attribute(x, "style")
        .expect("remove inline style");
    let tree = compute(&document, &[sheet], &MediaContext::default());
    assert_eq!(tree.get(x).unwrap().color, Color::rgba(255, 0, 0, 1.0));

    let ua_document = parse_document_no_errors(
        "<html><body><div id=\"d\"></div><h1 id=\"h\">Title</h1><script id=\"s\"></script></body></html>",
    );
    let ua = default_user_agent_stylesheet();
    assert!(
        ua.diagnostics.is_empty(),
        "UA diagnostics: {:?}",
        ua.diagnostics
    );
    assert_eq!(ua.origin, Origin::UserAgent);
    let tree = compute(&ua_document, &[ua], &MediaContext::default());
    let d = tree.get(by_id(&ua_document, "d")).unwrap();
    assert_eq!(d.display, Display::Block);
    let body = ua_document
        .document_element()
        .and_then(|html| {
            ua_document.element_children(html).find(|n| {
                ua_document
                    .element(*n)
                    .is_some_and(|e| e.local_name() == "body")
            })
        })
        .unwrap();
    assert_eq!(tree.get(body).unwrap().margin.top, px(8.0));
    let h1 = tree.get(by_id(&ua_document, "h")).unwrap();
    assert_eq!(h1.display, Display::Block);
    assert_eq!(h1.font_size, 32.0);
    assert_eq!(h1.font_weight, 700.0);
    let s = tree.get(by_id(&ua_document, "s")).unwrap();
    assert_eq!(s.display, Display::None);
    assert!(s.layout_excluded);
}

#[test]
fn should_parse_inline_style_standalone_and_bound_diagnostics() {
    let parsed =
        parse_inline_style("color: red !important; margin: 1px 2px; unknown: 1; width: bad;");
    assert_eq!(parsed.declarations.len(), 5);
    assert!(parsed.declarations[0].important);
    assert_eq!(parsed.diagnostics.len(), 2);
    assert_eq!(
        parsed.diagnostics[0].kind,
        CssErrorKind::UnsupportedProperty
    );
    assert_eq!(parsed.diagnostics[1].kind, CssErrorKind::InvalidValue);
    assert_eq!(parsed.dropped_diagnostics, 0);

    let many = "x:1;".repeat(300);
    let parsed = parse_inline_style(&many);
    assert_eq!(parsed.diagnostics.len(), 256);
    assert!(parsed.dropped_diagnostics > 0);
}

#[test]
fn should_parse_import_and_font_face_rules() {
    let css = r#"
        @import "base.css";
        @import url("print.css") print;
        @font-face {
            font-family: "Vanta Sans";
            src: local("Vanta Sans"), url("/fonts/vanta.woff2") format("woff2"), url("/fonts/vanta.ttf") format("truetype");
            font-weight: bold;
            font-style: normal;
        }
        @font-face { font-family: "Broken"; src: local("Broken"); }
        body { color: black; }
    "#;
    let sheet = parse_stylesheet(css, Origin::Author);
    assert_eq!(sheet.imports.len(), 2);
    assert_eq!(sheet.imports[0].href, "base.css");
    assert_eq!(sheet.imports[0].media, None);
    assert_eq!(sheet.imports[1].href, "print.css");
    assert_eq!(sheet.imports[1].media.as_deref(), Some("print"));
    assert_eq!(sheet.font_faces.len(), 1);
    let face = &sheet.font_faces[0];
    assert_eq!(face.family, "Vanta Sans");
    assert_eq!(face.sources.len(), 2);
    assert_eq!(face.sources[0].url, "/fonts/vanta.woff2");
    assert_eq!(face.sources[0].format.as_deref(), Some("woff2"));
    assert_eq!(face.sources[1].url, "/fonts/vanta.ttf");
    assert_eq!(face.sources[1].format.as_deref(), Some("truetype"));
    assert_eq!(face.font_weight.as_deref(), Some("bold"));
    assert_eq!(face.font_style.as_deref(), Some("normal"));
    assert!(
        sheet
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == CssErrorKind::InvalidValue)
    );
    assert!(sheet.rules.iter().any(|rule| {
        rule.declarations
            .iter()
            .any(|declaration| declaration.property.name() == "color")
    }));
}

#[test]
fn should_parse_image_and_object_fit_properties() {
    let document = parse_document_no_errors(
        "<html><body><img id=\"pic\" src=\"x.png\"><div id=\"bg\"></div></body></html>",
    );
    let style = styled(
        &document,
        r#"
        #pic { object-fit: contain; }
        #bg {
            background-image: url("images/bg.png");
            background-size: cover;
            background-repeat: no-repeat;
        }
        "#,
        "pic",
    );
    assert_eq!(style.object_fit, ObjectFit::Contain);
    assert_eq!(style.background_image, None);
    assert_eq!(style.background_size, BackgroundSize::Auto);
    assert_eq!(style.background_repeat, BackgroundRepeat::Repeat);

    let bg = styled(
        &document,
        r#"
        #bg {
            background-image: url("images/bg.png");
            background-size: cover;
            background-repeat: no-repeat;
        }
        "#,
        "bg",
    );
    assert_eq!(bg.background_image.as_deref(), Some("images/bg.png"));
    assert_eq!(bg.background_size, BackgroundSize::Cover);
    assert_eq!(bg.background_repeat, BackgroundRepeat::NoRepeat);
    assert_eq!(bg.object_fit, ObjectFit::Fill);

    let initial = styled(&document, "", "bg");
    assert_eq!(initial.background_image, None);
    assert_eq!(initial.background_size, BackgroundSize::Auto);
    assert_eq!(initial.background_repeat, BackgroundRepeat::Repeat);
    assert_eq!(initial.object_fit, ObjectFit::Fill);

    let explicit = styled(&document, "#bg { background-size: 10px 20px; }", "bg");
    assert_eq!(
        explicit.background_size,
        BackgroundSize::Explicit {
            width: Some(ComputedLengthPercentage::Px(10.0)),
            height: Some(ComputedLengthPercentage::Px(20.0)),
        }
    );

    let invalid = parse_stylesheet(
        "#bg { background-image: url(); object-fit: stretch; }",
        Origin::Author,
    );
    assert_eq!(
        invalid
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.kind == CssErrorKind::InvalidValue)
            .count(),
        2
    );
}
