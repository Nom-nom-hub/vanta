//! Phase 10 asset tests: first-party image decoders, image layout/paint,
//! web fonts, CSS `@import` ordering, and loader security policy for assets.

mod support;

use support::{TestServer, reply};
use vanta::browser::PageView;
use vanta::layout::Size;
use vanta::loader::{
    FetchedDocument, PageError, PageLoadOptions, PageLoader, assemble_page, prepare_document,
};
use vanta::network::{Headers, RequestTiming, Url};
use vanta::renderer::{Canvas, DrawCommand, ImageLimits, decode_image, sniff_image_format};
use vanta::style::{Color, MatchContext, MediaContext, compute_styles};

const PNG_4X4: &[u8] = include_bytes!("fixtures/png_rgba_4x4.png");
const PNG_4X2: &[u8] = include_bytes!("fixtures/png_indexed_4x2.png");
const TINY_JPEG: &[u8] = include_bytes!("fixtures/tiny.jpg");
const TINY_GIF: &[u8] = include_bytes!("fixtures/tiny.gif");
const TINY_SVG: &[u8] = include_bytes!("fixtures/tiny.svg");
const TINY_TTF: &[u8] = include_bytes!("fixtures/tiny.ttf");
const TINY_WOFF: &[u8] = include_bytes!("fixtures/tiny.woff");

fn synthetic_page(url: &str, headers: &[(&str, &str)], html: &str) -> vanta::loader::LoadedPage {
    let final_url = Url::parse(url).expect("url");
    let mut header_list = Headers::new();
    for (name, value) in headers {
        header_list.append(*name, *value).expect("header");
    }
    let fetched = FetchedDocument {
        final_url,
        status: 200,
        body_bytes: html.len(),
        timing: RequestTiming::default(),
        html: html.to_string(),
        headers: header_list,
    };
    let prepared = prepare_document(fetched, &PageLoadOptions::default());
    assemble_page(prepared, Vec::new(), true)
}

#[test]
fn should_decode_all_first_party_image_formats_and_reject_malformed() {
    let limits = ImageLimits::default();
    let png = decode_image(PNG_4X4, &limits).expect("png");
    assert_eq!((png.width(), png.height()), (4, 4));
    let jpeg = decode_image(TINY_JPEG, &limits).expect("jpeg");
    assert_eq!((jpeg.width(), jpeg.height()), (1, 1));
    let gif = decode_image(TINY_GIF, &limits).expect("gif");
    assert_eq!((gif.width(), gif.height()), (1, 1));
    let svg = decode_image(TINY_SVG, &limits).expect("svg");
    assert_eq!((svg.width(), svg.height()), (16, 16));
    assert_eq!(
        sniff_image_format(TINY_JPEG),
        Some(vanta::renderer::ImageFormat::Jpeg)
    );
    assert_eq!(
        sniff_image_format(TINY_GIF),
        Some(vanta::renderer::ImageFormat::Gif)
    );
    assert_eq!(
        sniff_image_format(TINY_SVG),
        Some(vanta::renderer::ImageFormat::Svg)
    );

    // WebP is sniffed and dispatched to the first-party VP8/VP8L decoder; a
    // truncated VP8L stream reports a typed truncation error.
    let webp = b"RIFF\x12\x00\x00\x00WEBPVP8L\x05\x00\x00\x00\x2f\x00\x00\x00\x00\x00";
    assert_eq!(
        sniff_image_format(webp),
        Some(vanta::renderer::ImageFormat::WebP)
    );
    assert!(matches!(
        decode_image(webp, &limits),
        Err(vanta::renderer::ImageError::Truncated(_))
    ));

    for (name, bytes) in [("jpeg", TINY_JPEG), ("gif", TINY_GIF), ("svg", TINY_SVG)] {
        let truncated = &bytes[..bytes.len().saturating_sub(3)];
        assert!(
            decode_image(truncated, &limits).is_err(),
            "{name} truncated input must fail"
        );
    }
    assert!(decode_image(b"", &limits).is_err());
    assert!(decode_image(b"not an image at all", &limits).is_err());
    let tiny = ImageLimits {
        max_encoded_bytes: 8,
        ..ImageLimits::default()
    };
    assert!(decode_image(TINY_JPEG, &tiny).is_err());
}

#[test]
fn should_load_imported_css_fonts_and_images_through_loader() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head>
            <link rel="stylesheet" href="/main.css">
            </head><body>
            <p id="text">Hello</p>
            <img id="pic" src="/pic.png" alt="Pic">
            <div id="bg" style="width:20px;height:20px;background-image:url(/bg.png)"></div>
            </body></html>"#,
        ),
        "/main.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            br#"@import url("/imported.css");
            @font-face { font-family: "Tiny"; src: url("/tiny.ttf") format("truetype"); }
            p { color: rgb(0, 0, 255); }
            #bg { background-image: url("/bg.png"); }"#,
        ),
        "/imported.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            b"p { color: rgb(255, 0, 0); }",
        ),
        "/pic.png" => reply(200, &[("Content-Type", "image/png")], PNG_4X4),
        "/bg.png" => reply(200, &[("Content-Type", "image/png")], PNG_4X2),
        "/tiny.ttf" => reply(200, &[("Content-Type", "font/ttf")], TINY_TTF),
        _ => reply(404, &[], b"missing"),
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&server.url("/page")).expect("load");
    assert!(loaded.errors.is_empty(), "errors: {:?}", loaded.errors);
    assert_eq!(loaded.stylesheets.len(), 2);
    assert_eq!(
        loaded.stylesheets[0].url.as_string(),
        server.url("/imported.css")
    );
    assert_eq!(
        loaded.stylesheets[1].url.as_string(),
        server.url("/main.css")
    );
    assert_eq!(loaded.images.len(), 2);
    assert_eq!(loaded.fonts.len(), 1);
    assert_eq!(loaded.fonts[0].family, "Tiny");
    assert_eq!(loaded.fonts[0].weight, 400.0);
    assert!(!loaded.fonts[0].italic);

    let page = PageView::new(loaded, Size::new(800.0, 600.0));
    assert_eq!(page.images.len(), 2);
    assert_eq!(page.fonts.len(), 1);
    let tree = page.layout.as_ref().expect("layout");
    let root = page.loaded.document.document_element().expect("root");
    let pic_node = page
        .loaded
        .document
        .descendants(root)
        .find(|node| {
            page.loaded
                .document
                .get_attribute(*node, "id")
                .ok()
                .flatten()
                .is_some_and(|id| id == "pic")
        })
        .expect("pic node");
    let pic_box = tree.box_for_node(pic_node).expect("pic box");
    assert_eq!(pic_box.content_box.width, 4.0);
    assert_eq!(pic_box.content_box.height, 4.0);
    assert_eq!(pic_box.alt.as_deref(), Some("Pic"));

    // Imported rule is overridden by the later parent rule.
    let media = MediaContext::screen(800.0, 600.0);
    let styles = compute_styles(
        &page.loaded.document,
        &page.stylesheets,
        &media,
        &MatchContext::new(),
    )
    .expect("styles");
    let text_node = page
        .loaded
        .document
        .descendants(root)
        .find(|node| {
            page.loaded
                .document
                .get_attribute(*node, "id")
                .ok()
                .flatten()
                .is_some_and(|id| id == "text")
        })
        .expect("text node");
    assert_eq!(
        styles.get(text_node).expect("style").color,
        Color::rgba(0, 0, 255, 1.0)
    );

    let mut canvas = Canvas::new(800, 600, Color::rgba(255, 255, 255, 1.0)).expect("canvas");
    let stats = canvas.paint_with_fonts(&page.display_list, &page.images, &page.fonts);
    assert!(stats.images >= 2, "images painted: {}", stats.images);
    assert!(stats.glyphs > 0, "text glyphs painted: {}", stats.glyphs);
}

#[test]
fn should_render_img_alt_object_fit_and_background_image() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><body>
            <img id="missing" src="/missing.png" alt="Logo alt" style="width:40px;height:20px">
            <img id="fit" src="/wide.png" style="width:40px;height:40px;object-fit:contain">
            <div id="bg" style="width:30px;height:30px;background-image:url(/wide.png)"></div>
            </body></html>"#,
        ),
        "/wide.png" => reply(200, &[("Content-Type", "image/png")], PNG_4X2),
        _ => reply(404, &[], b"missing"),
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&server.url("/page")).expect("load");
    let page = PageView::new(loaded, Size::new(800.0, 600.0));
    let commands = &page.display_list.commands;
    assert!(commands.iter().any(|command| matches!(
        command,
        DrawCommand::TextRun { text, .. } if text == "Logo alt"
    )));
    let fit_rect = commands.iter().find_map(|command| match command {
        DrawCommand::Image {
            rect,
            image: Some(_),
        } if (rect.width - 40.0).abs() < 0.01 && (rect.height - 20.0).abs() < 0.01 => Some(*rect),
        _ => None,
    });
    assert!(fit_rect.is_some(), "object-fit contain rect missing");
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, DrawCommand::Image { image: Some(_), .. }))
    );
    let mut canvas = Canvas::new(800, 600, Color::rgba(255, 255, 255, 1.0)).expect("canvas");
    let stats = canvas.paint_with_fonts(&page.display_list, &page.images, &page.fonts);
    assert!(stats.images >= 2);
    assert!(stats.text_runs >= 1);
}

#[test]
fn should_load_woff_and_fallback_when_font_decode_fails() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head>
            <link rel="stylesheet" href="/style.css">
            </head><body><p>A</p></body></html>"#,
        ),
        "/style.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            br#"@font-face { font-family: "TinyWoff"; src: url("/tiny.woff") format("woff"); }
            @font-face { font-family: "Broken"; src: url("/broken.ttf") format("truetype"); }
            body { font-family: "Broken", "TinyWoff"; }"#,
        ),
        "/tiny.woff" => reply(200, &[("Content-Type", "font/woff")], TINY_WOFF),
        "/broken.ttf" => reply(200, &[("Content-Type", "font/ttf")], b"not a font"),
        _ => reply(404, &[], b"missing"),
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&server.url("/page")).expect("load");
    assert_eq!(loaded.fonts.len(), 2);
    let page = PageView::new(loaded, Size::new(800.0, 600.0));
    assert_eq!(page.fonts.len(), 1);
    assert!(page.loaded.errors.iter().any(|error| matches!(
        error,
        PageError::Asset { url, .. } if url.ends_with("/broken.ttf")
    )));
    let mut canvas = Canvas::new(800, 600, Color::rgba(255, 255, 255, 1.0)).expect("canvas");
    let stats = canvas.paint_with_fonts(&page.display_list, &page.images, &page.fonts);
    assert!(
        stats.glyphs > 0,
        "stats: {stats:?} commands: {:?}",
        page.display_list.commands
    );
}

#[test]
fn should_enforce_csp_mixed_content_and_cors_for_images_and_fonts() {
    // CSP blocks image and font fetches before they are sent.
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/page" => reply(
            200,
            &[
                ("Content-Type", "text/html; charset=utf-8"),
                ("Content-Security-Policy", "img-src 'none'; font-src 'none'"),
            ],
            br#"<!doctype html><html><head>
            <link rel="stylesheet" href="/style.css">
            </head><body><img src="/pic.png"></body></html>"#,
        ),
        "/style.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            br#"@font-face { font-family: "Tiny"; src: url("/tiny.ttf") format("truetype"); }"#,
        ),
        "/pic.png" => reply(200, &[("Content-Type", "image/png")], PNG_4X4),
        "/tiny.ttf" => reply(200, &[("Content-Type", "font/ttf")], TINY_TTF),
        _ => reply(404, &[], b"missing"),
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&server.url("/page")).expect("load");
    assert!(loaded.images.is_empty());
    assert!(loaded.fonts.is_empty());
    assert!(
        loaded
            .errors
            .iter()
            .any(|error| matches!(error, PageError::Csp { .. }))
    );
    let targets: Vec<String> = server
        .requests()
        .into_iter()
        .map(|request| request.target)
        .collect();
    assert!(!targets.iter().any(|target| target == "/pic.png"));
    assert!(!targets.iter().any(|target| target == "/tiny.ttf"));

    // Mixed content: an HTTPS document referencing an HTTP image is blocked
    // during planning.
    let mixed = synthetic_page(
        "https://example.com/",
        &[],
        r#"<html><body><img src="http://example.org/pic.png"></body></html>"#,
    );
    assert!(mixed.images.is_empty());
    assert!(
        mixed
            .errors
            .iter()
            .any(|error| matches!(error, PageError::MixedContent { .. })),
        "errors: {:?}",
        mixed.errors
    );

    // CORS: a cross-origin font without Access-Control-Allow-Origin is blocked.
    let font_server = TestServer::http(|request, _index| match request.target.as_str() {
        "/tiny.ttf" => reply(200, &[("Content-Type", "font/ttf")], TINY_TTF),
        _ => reply(404, &[], b"missing"),
    });
    let page_server = TestServer::http(move |request, _index| {
        match request.target.as_str() {
        "/page" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            br#"<!doctype html><html><head><link rel="stylesheet" href="/style.css"></head><body>text</body></html>"#,
        ),
        "/style.css" => reply(
            200,
            &[("Content-Type", "text/css")],
            format!(
                r#"@font-face {{ font-family: "Tiny"; src: url("{}") format("truetype"); }}"#,
                font_server.url("/tiny.ttf")
            )
            .as_bytes(),
        ),
        _ => reply(404, &[], b"missing"),
    }
    });
    let mut loader = PageLoader::new().expect("loader");
    let loaded = loader.load(&page_server.url("/page")).expect("load");
    assert!(loaded.fonts.is_empty());
    assert!(
        loaded
            .errors
            .iter()
            .any(|error| matches!(error, PageError::Cors { .. }))
    );
}
