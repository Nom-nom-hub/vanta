use vanta::dom::{Document, NodeId};
use vanta::html::parse_document;
use vanta::layout::{SimpleFontMetrics, Size, layout_document};
use vanta::renderer::{
    Canvas, DamageTracker, DirtyRegion, DisplayList, DisplayListDiagnosticKind, DrawCommand,
    GpuError, GpuRenderer, ImageError, ImageLimits, ImageStore, ImageTable, PaintStats,
    build_display_list, decode_png,
};
use vanta::style::{
    Color, MatchContext, MediaContext, Origin, default_user_agent_stylesheet, parse_stylesheet,
};

const WHITE: [u8; 4] = [255, 255, 255, 255];

fn pixel(canvas: &Canvas, x: u32, y: u32) -> [u8; 4] {
    canvas.pixel(x, y).expect("pixel in bounds")
}

fn assert_pixel(canvas: &Canvas, x: u32, y: u32, expected: [u8; 4]) {
    let actual = pixel(canvas, x, y);
    assert_eq!(actual, expected, "pixel at ({x},{y})");
}

fn assert_pixel_near(canvas: &Canvas, x: u32, y: u32, expected: [u8; 4], tolerance: u8) {
    let actual = pixel(canvas, x, y);
    for channel in 0..4 {
        let diff = actual[channel].abs_diff(expected[channel]);
        assert!(
            diff <= tolerance,
            "pixel at ({x},{y}) = {actual:?}, expected near {expected:?}"
        );
    }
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

fn compute_page_styles(document: &Document, css: &str) -> vanta::style::StyleTree {
    let ua = default_user_agent_stylesheet();
    assert!(
        ua.diagnostics.is_empty(),
        "UA diagnostics: {:?}",
        ua.diagnostics
    );
    let author = parse_stylesheet(css, Origin::Author);
    assert!(
        author.diagnostics.is_empty(),
        "CSS diagnostics: {:?}",
        author.diagnostics
    );
    vanta::style::compute_styles(
        document,
        &[ua, author],
        &MediaContext::default(),
        &MatchContext::new(),
    )
    .expect("computed styles")
}

struct Page {
    document: Document,
    canvas: Canvas,
    display_list: DisplayList,
    stats: PaintStats,
}

fn render_page(html: &str, css: &str, width: u32, height: u32) -> Page {
    let parsed = parse_document(html);
    let styles = compute_page_styles(&parsed.document, css);
    let tree = layout_document(
        &parsed.document,
        &styles,
        Size::new(width as f32, height as f32),
        &SimpleFontMetrics::new(),
    )
    .expect("layout");
    let table = ImageTable::new();
    let images = ImageStore::new();
    let display_list = build_display_list(&tree, &table);
    assert!(display_list.clips_balanced(), "clip stack must be balanced");
    let mut canvas = Canvas::new(width, height, Color::rgba(255, 255, 255, 1.0)).expect("canvas");
    let stats = canvas.paint(&display_list, &images);
    Page {
        document: parsed.document,
        canvas,
        display_list,
        stats,
    }
}

const FIXTURE_CSS: &str = r#"
html, body { margin: 0; padding: 0; }
html { background-color: #ffffff; }
#box { display: block; position: absolute; left: 10px; top: 10px; width: 60px; height: 40px;
       padding: 4px; border: 2px solid #0000ff; background-color: #ff0000; }
#clip { display: block; position: absolute; left: 100px; top: 10px; width: 40px; height: 40px;
        overflow: hidden; background-color: #00ff00; }
#inner { display: block; width: 80px; height: 80px; background-color: #0000ff; }
#under { display: block; position: absolute; left: 160px; top: 10px; width: 30px; height: 30px;
         background-color: #111111; z-index: 1; }
#over { display: block; position: absolute; left: 170px; top: 20px; width: 30px; height: 30px;
        background-color: #eeeeee; z-index: 5; }
#text { display: block; position: absolute; left: 10px; top: 100px; width: 200px;
        color: #000000; font-size: 16px; line-height: 20px; }
#missing { display: block; position: absolute; left: 10px; top: 140px; width: 100px;
           color: #000000; font-size: 16px; line-height: 20px; }
"#;

const FIXTURE_HTML: &str = r#"<!doctype html><html><body>
<div id="box"></div><div id="clip"><div id="inner"></div></div>
<div id="under"></div><div id="over"></div>
<div id="text">VANTA</div><div id="missing">é</div>
</body></html>"#;

#[test]
fn should_paint_backgrounds_borders_text_clipping_and_z_order_from_layout() {
    let page = render_page(FIXTURE_HTML, FIXTURE_CSS, 240, 180);
    let canvas = &page.canvas;

    // Canvas and outside areas stay white.
    assert_pixel(canvas, 0, 0, WHITE);
    assert_pixel(canvas, 230, 170, WHITE);

    // #box border box: x 10..82, y 10..62; 2px blue border, red background.
    assert_pixel(canvas, 10, 10, [0, 0, 255, 255]);
    assert_pixel(canvas, 11, 11, [0, 0, 255, 255]);
    assert_pixel(canvas, 20, 12, [255, 0, 0, 255]);
    assert_pixel(canvas, 45, 45, [255, 0, 0, 255]);
    assert_pixel(canvas, 20, 61, [0, 0, 255, 255]);
    assert_pixel(canvas, 81, 30, [0, 0, 255, 255]);
    assert_pixel(canvas, 83, 30, WHITE);

    // #clip clips #inner to its padding box 100..140 x 10..50.
    assert_pixel(canvas, 105, 15, [0, 0, 255, 255]);
    assert_pixel(canvas, 139, 49, [0, 0, 255, 255]);
    assert_pixel(canvas, 141, 25, WHITE);

    // z-order: #over (z=5) paints over #under (z=1).
    assert_pixel(canvas, 162, 12, [0x11, 0x11, 0x11, 255]);
    assert_pixel(canvas, 175, 25, [0xEE, 0xEE, 0xEE, 255]);
    assert_pixel(canvas, 195, 45, [0xEE, 0xEE, 0xEE, 255]);
    assert_pixel(canvas, 195, 12, WHITE);

    // Text "VANTA" occupies the line band y=100..120; glyph ink is at the
    // baseline-derived rows y=104..116, columns x=10..80.
    let mut glyph_pixels = 0u32;
    for y in 100..120 {
        for x in 10..80 {
            if pixel(canvas, x, y) == [0, 0, 0, 255] {
                glyph_pixels += 1;
            }
        }
    }
    assert!(
        glyph_pixels > 20,
        "expected text glyph pixels, got {glyph_pixels}"
    );
    for y in 100..120 {
        for x in 10..80 {
            if !(104..116).contains(&y) {
                assert_eq!(
                    pixel(canvas, x, y),
                    WHITE,
                    "no ink above/below glyph rows at ({x},{y})"
                );
            }
        }
    }
    for y in 122..138 {
        for x in 0..240 {
            assert_eq!(
                pixel(canvas, x, y),
                WHITE,
                "no ink between text lines at ({x},{y})"
            );
        }
    }
    assert!(page.stats.text_runs >= 2);
    assert!(page.stats.glyphs >= 5);
    assert_eq!(page.stats.missing_glyphs, 1);
    assert_eq!(page.stats.missing_glyph_sample, vec!['é']);

    // The non-ASCII glyph is not drawn as a fake box.
    for y in 140..160 {
        for x in 10..110 {
            assert_eq!(
                pixel(canvas, x, y),
                WHITE,
                "missing glyph must not draw at ({x},{y})"
            );
        }
    }

    // Display list contains the expected command kinds and clipping.
    assert!(
        page.display_list
            .commands
            .iter()
            .any(|command| matches!(command, DrawCommand::FillRect { .. }))
    );
    assert!(
        page.display_list
            .commands
            .iter()
            .any(|command| matches!(command, DrawCommand::Border { .. }))
    );
    assert!(
        page.display_list
            .commands
            .iter()
            .any(|command| matches!(command, DrawCommand::TextRun { .. }))
    );
    assert!(
        page.display_list
            .commands
            .iter()
            .any(|command| matches!(command, DrawCommand::PushClip { .. }))
    );
    assert!(page.document.check_invariants().is_ok());
}

#[test]
fn should_paint_html_fixture_pixels_with_default_ua_styles() {
    let html = include_str!("fixtures/simple.html");
    let css = r#"
html { background-color: #203040; }
body { background-color: #f0f0f0; color: #000000; margin: 0; padding: 8px; width: 320px; }
h1 { color: #0000ff; margin: 0; font-size: 24px; }
p { margin: 4px 0 0 0; }
"#;
    let parsed = parse_document(html);
    assert!(
        parsed.errors.is_empty(),
        "fixture errors: {:?}",
        parsed.errors
    );
    let styles = compute_page_styles(&parsed.document, css);
    let tree = layout_document(
        &parsed.document,
        &styles,
        Size::new(400.0, 300.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let list = build_display_list(&tree, &ImageTable::new());
    assert!(list.clips_balanced());
    let images = ImageStore::new();
    let mut canvas = Canvas::new(400, 300, Color::rgba(255, 255, 255, 1.0)).unwrap();
    let stats = canvas.paint(&list, &images);

    // Known background points: body background inside body padding, html
    // background outside the body width, canvas white beyond the html box.
    assert_pixel(&canvas, 2, 2, [0xF0, 0xF0, 0xF0, 255]);
    assert_pixel(&canvas, 360, 2, [0x20, 0x30, 0x40, 255]);
    assert_pixel(&canvas, 398, 298, WHITE);

    // The h1 is blue and must have glyph pixels in its layout band.
    let app_node = by_id(&parsed.document, "app");
    assert!(tree.box_for_node(app_node).is_some());
    let h1_box = tree
        .boxes
        .iter()
        .find(|layout_box| layout_box.tag.as_deref() == Some("h1"))
        .expect("h1 box");
    let band = h1_box.border_box;
    let mut blue_pixels = 0u32;
    for y in (band.y as u32)..(band.bottom() as u32).min(300) {
        for x in (band.x as u32)..(band.right() as u32).min(400) {
            let p = pixel(&canvas, x, y);
            if p[2] > 150 && p[0] < 100 && p[1] < 100 {
                blue_pixels += 1;
            }
        }
    }
    assert!(
        blue_pixels > 30,
        "expected blue h1 glyph pixels, got {blue_pixels}"
    );
    // Black paragraph glyph pixels exist below the h1 band.
    let mut black_below = 0u32;
    let start_y = band.bottom() as u32;
    for y in start_y..(start_y + 40).min(300) {
        for x in 8..336 {
            let p = pixel(&canvas, x, y);
            if p[0] < 80 && p[1] < 80 && p[2] < 80 {
                black_below += 1;
            }
        }
    }
    assert!(
        black_below > 20,
        "expected paragraph glyph pixels, got {black_below}"
    );
    assert!(stats.text_runs >= 3);
    assert_eq!(stats.missing_glyphs, 0);
}

#[test]
fn should_paint_malformed_fixture_without_panicking() {
    let html = include_str!("fixtures/malformed.html");
    let css =
        "html, body { margin: 0; display: block; background-color: #ffffff; color: #000000; }";
    let parsed = parse_document(html);
    assert!(!parsed.errors.is_empty());
    let styles = compute_page_styles(&parsed.document, css);
    let tree = layout_document(
        &parsed.document,
        &styles,
        Size::new(500.0, 400.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let list = build_display_list(&tree, &ImageTable::new());
    assert!(list.clips_balanced());
    let mut canvas = Canvas::new(500, 400, Color::rgba(255, 255, 255, 1.0)).unwrap();
    let stats = canvas.paint(&list, &ImageStore::new());
    assert!(
        stats.text_runs > 0,
        "malformed fixture should still paint its text"
    );
    let dark_pixels = canvas
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] < 100 && p[1] < 100 && p[2] < 100)
        .count();
    assert!(dark_pixels > 50, "expected text pixels, got {dark_pixels}");
}

const IMAGE_CSS: &str = r#"
html, body { margin: 0; padding: 0; }
html { background-color: #ffffff; }
img { display: block; position: absolute; left: 20px; top: 10px; width: 4px; height: 4px; }
#placeholder { left: 40px; top: 10px; width: 20px; height: 12px; }
"#;

const IMAGE_HTML: &str = r#"<!doctype html><html><body>
<img id="pic" src="data:image/png;base64,ignored" alt="pic">
<img id="placeholder" src="missing.png">
</body></html>"#;

#[test]
fn should_draw_decoded_png_image_and_placeholder_from_display_list() {
    let parsed = parse_document(IMAGE_HTML);
    let styles = compute_page_styles(&parsed.document, IMAGE_CSS);
    let tree = layout_document(
        &parsed.document,
        &styles,
        Size::new(100.0, 50.0),
        &SimpleFontMetrics::new(),
    )
    .unwrap();
    let bytes = include_bytes!("fixtures/png_rgba_4x4.png");
    let decoded = decode_png(bytes, &ImageLimits::default()).expect("decode fixture PNG");
    let mut images = ImageStore::new();
    let image_id = images.insert(decoded);
    let mut table = ImageTable::new();
    table.insert(by_id(&parsed.document, "pic"), image_id);
    let list = build_display_list(&tree, &table);
    assert!(list.clips_balanced());
    assert_eq!(list.diagnostics.len(), 1);
    assert_eq!(
        list.diagnostics[0].kind,
        DisplayListDiagnosticKind::ImagePlaceholder
    );
    let mut canvas = Canvas::new(100, 50, Color::rgba(255, 255, 255, 1.0)).unwrap();
    let stats = canvas.paint(&list, &images);
    assert_eq!(stats.images, 1);
    assert_eq!(stats.placeholders, 1);
    // The 4x4 PNG maps 1:1 onto the 4x4 element at (20,10).
    assert_pixel(&canvas, 20, 10, [255, 0, 0, 255]);
    assert_pixel(&canvas, 21, 10, [0, 255, 0, 255]);
    assert_pixel(&canvas, 20, 11, [255, 0, 255, 255]);
    assert_pixel(&canvas, 23, 13, [255, 255, 255, 255]);
    // Placeholder occupies (40..60, 10..22): border and fill, not white.
    assert_pixel(&canvas, 40, 10, [0x80, 0x80, 0x80, 255]);
    let center = pixel(&canvas, 50, 16);
    assert_ne!(center, WHITE, "placeholder center must be visible");
}

fn simple_list(commands: Vec<DrawCommand>) -> DisplayList {
    DisplayList {
        viewport: Size::new(100.0, 100.0),
        background: Color::rgba(255, 255, 255, 1.0),
        commands,
        diagnostics: Vec::new(),
    }
}

#[test]
fn should_clip_and_blend_commands_in_display_list() {
    let list = simple_list(vec![
        DrawCommand::FillRect {
            rect: vanta::layout::Rect::new(0.0, 0.0, 100.0, 100.0),
            color: Color::rgba(0, 255, 0, 1.0),
        },
        DrawCommand::PushClip {
            rect: vanta::layout::Rect::new(10.0, 10.0, 20.0, 20.0),
        },
        DrawCommand::FillRect {
            rect: vanta::layout::Rect::new(0.0, 0.0, 100.0, 100.0),
            color: Color::rgba(255, 0, 0, 1.0),
        },
        DrawCommand::PopClip,
        DrawCommand::FillRect {
            rect: vanta::layout::Rect::new(50.0, 50.0, 10.0, 10.0),
            color: Color::rgba(0, 0, 0, 0.5),
        },
    ]);
    let images = ImageStore::new();
    let mut canvas = Canvas::new(100, 100, Color::rgba(255, 255, 255, 1.0)).unwrap();
    let stats = canvas.paint(&list, &images);
    assert_pixel(&canvas, 5, 5, [0, 255, 0, 255]);
    assert_pixel(&canvas, 15, 15, [255, 0, 0, 255]);
    assert_pixel(&canvas, 35, 35, [0, 255, 0, 255]);
    // 50% black over green: green channel about 127.
    assert_pixel_near(&canvas, 55, 55, [0, 127, 0, 255], 1);
    assert_eq!(stats.clip_underflows, 0);
    assert_eq!(stats.clip_overflows, 0);
}

#[test]
fn should_repaint_only_dirty_regions() {
    let red = Color::rgba(255, 0, 0, 1.0);
    let green = Color::rgba(0, 255, 0, 1.0);
    let blue = Color::rgba(0, 0, 255, 1.0);
    let yellow = Color::rgba(255, 255, 0, 1.0);
    let list_a = simple_list(vec![
        DrawCommand::FillRect {
            rect: vanta::layout::Rect::new(0.0, 0.0, 50.0, 50.0),
            color: red,
        },
        DrawCommand::FillRect {
            rect: vanta::layout::Rect::new(60.0, 0.0, 20.0, 20.0),
            color: green,
        },
    ]);
    let list_b = simple_list(vec![
        DrawCommand::FillRect {
            rect: vanta::layout::Rect::new(0.0, 0.0, 50.0, 50.0),
            color: blue,
        },
        DrawCommand::FillRect {
            rect: vanta::layout::Rect::new(60.0, 0.0, 20.0, 20.0),
            color: yellow,
        },
    ]);
    let images = ImageStore::new();
    let mut canvas = Canvas::new(100, 100, Color::rgba(255, 255, 255, 1.0)).unwrap();
    canvas.paint(&list_a, &images);
    assert_pixel(&canvas, 10, 10, [255, 0, 0, 255]);
    assert_pixel(&canvas, 65, 10, [0, 255, 0, 255]);

    let damage = [vanta::layout::Rect::new(0.0, 0.0, 50.0, 50.0)];
    let stats = canvas.paint_dirty(&list_b, &images, &damage);
    assert_eq!(stats.damage_rects, 1);
    assert_pixel(&canvas, 10, 10, [0, 0, 255, 255]);
    // Outside the damaged rect the old frame stays even though list_b
    // would paint yellow there.
    assert_pixel(&canvas, 65, 10, [0, 255, 0, 255]);
    assert_pixel(&canvas, 90, 90, WHITE);
    // Damage inside the second changed region yields the new color.
    let second = canvas.paint_dirty(
        &list_b,
        &images,
        &[vanta::layout::Rect::new(60.0, 0.0, 20.0, 20.0)],
    );
    assert_eq!(second.damage_rects, 1);
    assert_pixel(&canvas, 65, 10, [255, 255, 0, 255]);

    let mut tracker = DamageTracker::new();
    assert!(tracker.is_empty());
    tracker.mark(vanta::layout::Rect::new(1.0, 2.0, 3.0, 4.0));
    assert!(!tracker.is_empty());
    let taken = tracker.take();
    assert_eq!(taken.rects().len(), 1);
    assert!(tracker.is_empty());
    assert_eq!(tracker.frames_requested(), 1);

    let mut region = DirtyRegion::new();
    region.add(vanta::layout::Rect::new(0.0, 0.0, 10.0, 10.0));
    region.add(vanta::layout::Rect::new(5.0, 5.0, 10.0, 10.0));
    assert_eq!(
        region.rects(),
        &[vanta::layout::Rect::new(0.0, 0.0, 15.0, 15.0)]
    );
}

fn crc32_test(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::new();
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32_test(&crc_input).to_be_bytes());
    out
}

fn minimal_png(ihdr_data: &[u8], chunks_before_idat: &[u8], idat: &[u8]) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    out.extend_from_slice(&png_chunk(b"IHDR", ihdr_data));
    out.extend_from_slice(chunks_before_idat);
    out.extend_from_slice(&png_chunk(b"IDAT", idat));
    out.extend_from_slice(&png_chunk(b"IEND", b""));
    out
}

#[test]
fn should_decode_png_variants_and_reject_invalid_input() {
    let limits = ImageLimits::default();
    let image = decode_png(include_bytes!("fixtures/png_rgba_4x4.png"), &limits).unwrap();
    assert_eq!((image.width(), image.height()), (4, 4));
    let expected = [
        ([0, 0], [255, 0, 0, 255]),
        ([1, 0], [0, 255, 0, 255]),
        ([2, 0], [0, 0, 255, 255]),
        ([3, 0], [255, 255, 0, 128]),
        ([0, 1], [255, 0, 255, 255]),
        ([3, 1], [200, 100, 50, 255]),
        ([0, 2], [1, 2, 3, 4]),
        ([3, 2], [13, 14, 15, 16]),
        ([0, 3], [250, 251, 252, 253]),
        ([2, 3], [0, 0, 0, 0]),
        ([3, 3], [255, 255, 255, 255]),
    ];
    for (coords, value) in expected {
        assert_eq!(image.pixel(coords[0], coords[1]), Some(value));
    }

    let indexed = decode_png(include_bytes!("fixtures/png_indexed_4x2.png"), &limits).unwrap();
    assert_eq!(indexed.pixel(0, 0), Some([255, 0, 0, 255]));
    assert_eq!(indexed.pixel(1, 0), Some([0, 255, 0, 128]));
    assert_eq!(indexed.pixel(2, 0), Some([0, 0, 255, 0]));
    assert_eq!(indexed.pixel(3, 0), Some([255, 255, 255, 255]));
    assert_eq!(indexed.pixel(0, 1), Some([255, 255, 255, 255]));
    assert_eq!(indexed.pixel(3, 1), Some([255, 0, 0, 255]));

    let gray = decode_png(include_bytes!("fixtures/png_gray_2x2.png"), &limits).unwrap();
    assert_eq!(gray.pixel(0, 0), Some([128, 128, 128, 0]));
    assert_eq!(gray.pixel(1, 0), Some([200, 200, 200, 255]));
    assert_eq!(gray.pixel(0, 1), Some([50, 50, 50, 255]));
    assert_eq!(gray.pixel(1, 1), Some([255, 255, 255, 255]));

    let rgb = decode_png(include_bytes!("fixtures/png_rgb_2x2.png"), &limits).unwrap();
    assert_eq!(rgb.pixel(0, 0), Some([255, 0, 0, 0]));
    assert_eq!(rgb.pixel(1, 0), Some([0, 255, 0, 255]));
    assert_eq!(rgb.pixel(0, 1), Some([0, 0, 255, 255]));
    assert_eq!(rgb.pixel(1, 1), Some([255, 255, 255, 255]));

    // Corrupt inputs fail explicitly.
    let valid = include_bytes!("fixtures/png_rgba_4x4.png");
    let mut bad_sig = valid.to_vec();
    bad_sig[0] = 0;
    assert_eq!(
        decode_png(&bad_sig, &limits).unwrap_err(),
        ImageError::BadSignature
    );
    assert!(matches!(
        decode_png(&valid[..valid.len() - 8], &limits).unwrap_err(),
        ImageError::Truncated(_) | ImageError::ChunkError(_)
    ));
    let mut bad_crc = valid.to_vec();
    bad_crc[40] ^= 0xFF;
    assert!(matches!(
        decode_png(&bad_crc, &limits).unwrap_err(),
        ImageError::ChunkError(_)
    ));
    let small_limits = ImageLimits {
        max_width: 2,
        max_height: 2,
        max_pixels: 16,
        max_encoded_bytes: 1024,
    };
    assert_eq!(
        decode_png(valid, &small_limits).unwrap_err(),
        ImageError::InvalidDimensions
    );
    let pixel_limits = ImageLimits {
        max_pixels: 8,
        ..limits
    };
    assert_eq!(
        decode_png(valid, &pixel_limits).unwrap_err(),
        ImageError::PixelLimitExceeded
    );
    let tiny_input = ImageLimits {
        max_encoded_bytes: 10,
        ..limits
    };
    assert_eq!(
        decode_png(valid, &tiny_input).unwrap_err(),
        ImageError::InputTooLarge
    );

    // Unsupported but valid PNG features are reported, not misdecoded.
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.push(16); // 16-bit depth unsupported
    ihdr.push(6);
    ihdr.extend_from_slice(&[0, 0, 0]);
    let png16 = minimal_png(&ihdr, &[], &[]);
    assert!(matches!(
        decode_png(&png16, &limits).unwrap_err(),
        ImageError::Unsupported(_)
    ));
    let mut ihdr_interlaced = ihdr.clone();
    ihdr_interlaced[8] = 8;
    ihdr_interlaced[12] = 1; // Adam7
    let png_interlaced = minimal_png(&ihdr_interlaced, &[], &[]);
    assert!(matches!(
        decode_png(&png_interlaced, &limits).unwrap_err(),
        ImageError::Unsupported(_)
    ));

    // Unknown critical chunk is rejected.
    let mut ihdr8 = Vec::new();
    ihdr8.extend_from_slice(&1u32.to_be_bytes());
    ihdr8.extend_from_slice(&1u32.to_be_bytes());
    ihdr8.extend_from_slice(&[8, 0, 0, 0, 0]);
    let critical = minimal_png(&ihdr8, &png_chunk(b"ABCD", b"x"), &[]);
    assert_eq!(
        decode_png(&critical, &limits).unwrap_err(),
        ImageError::UnknownCriticalChunk(*b"ABCD")
    );

    // Bad zlib data is reported.
    let bad_zlib = minimal_png(&ihdr8, &[], &[0x00, 0x01, 0x02, 0x03]);
    assert!(matches!(
        decode_png(&bad_zlib, &limits).unwrap_err(),
        ImageError::Inflate(_)
    ));
}

#[test]
fn should_match_cpu_reference_or_report_no_adapter_on_headless_gpu() {
    let renderer = match GpuRenderer::new_headless(64, 48) {
        Ok(renderer) => renderer,
        Err(GpuError::NoAdapter) => {
            eprintln!("GPU headless test skipped: no wgpu adapter on this machine");
            return;
        }
        Err(other) => panic!("unexpected GPU initialization error: {other}"),
    };
    assert_eq!(renderer.width(), 64);
    assert_eq!(renderer.height(), 48);
    let list = DisplayList {
        viewport: Size::new(64.0, 48.0),
        background: Color::rgba(255, 255, 255, 1.0),
        commands: vec![
            DrawCommand::FillRect {
                rect: vanta::layout::Rect::new(4.0, 4.0, 20.0, 16.0),
                color: Color::rgba(255, 0, 0, 1.0),
            },
            DrawCommand::TextRun {
                rect: vanta::layout::Rect::new(4.0, 28.0, 50.0, 16.0),
                baseline: 40.0,
                text: "HELLO".to_string(),
                font_size: 16.0,
                color: Color::rgba(0, 0, 0, 1.0),
                font_family: Vec::new(),
                font_weight: 400.0,
                font_italic: false,
            },
        ],
        diagnostics: Vec::new(),
    };
    let readback = renderer
        .render_to_texture(&list, &ImageStore::new(), 1.0)
        .expect("headless GPU render");
    assert_eq!(readback.pixels.len(), 64 * 48 * 4);
    let inside = readback.pixel(10, 10).unwrap();
    assert_eq!(inside, [255, 0, 0, 255]);
    assert_eq!(readback.pixel(50, 40).unwrap(), [255, 255, 255, 255]);

    // Compare against the CPU reference in the red rectangle.
    let mut canvas = Canvas::new(64, 48, Color::rgba(255, 255, 255, 1.0)).unwrap();
    canvas.paint(&list, &ImageStore::new());
    assert_eq!(canvas.pixel(10, 10), Some(inside));
}
