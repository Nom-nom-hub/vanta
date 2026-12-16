//! Phase 11 chrome redesign, bundled default fonts, error retry, loading and
//! focus-state tests. All network traffic goes to local test servers only.

mod support;

use std::time::Duration;

use support::{TestServer, reply};
use vanta::browser::theme::{
    COLOR_ACCENT, COLOR_BG, COLOR_FIELD, COLOR_INK, COLOR_INK_SUBTLE, contrast_ratio,
};
use vanta::browser::{
    BrowserConfig, BrowserSession, ChromeHit, LoadError, TOP_CHROME_HEIGHT, measure_text,
};
use vanta::renderer::{BuiltInFont, DrawCommand};
use vanta::style::FontFamily;

fn config_with(start_url: Option<String>, width: u32, height: u32) -> BrowserConfig {
    BrowserConfig {
        width,
        height,
        render_scale: 1.0,
        start_url,
        profile_path: None,
        restore_session: false,
    }
}

fn open(server: &TestServer, path: &str) -> BrowserSession {
    let mut session = BrowserSession::new(config_with(Some(server.url(path)), 1024, 768));
    assert!(
        session.wait_until_idle(Duration::from_secs(5)),
        "session did not become idle"
    );
    session
}

fn frame_texts(session: &mut BrowserSession) -> Vec<String> {
    session
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::TextRun { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn page_with_text_server() -> TestServer {
    TestServer::http(|request, _index| {
        match request.target.as_str() {
        "/plain" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            b"<!doctype html><html><head><title>Plain Text Page</title></head><body><p>Hello from a plain page with no web font.</p></body></html>",
        ),
        "/slow" => {
            std::thread::sleep(Duration::from_millis(350));
            reply(
                200,
                &[("Content-Type", "text/html; charset=utf-8")],
                b"<!doctype html><html><head><title>Slow</title></head><body><p>slow</p></body></html>",
            )
        }
        _ => reply(404, &[], b"missing"),
    }
    })
}

#[test]
fn should_use_embedded_space_grotesk_for_plain_page_text_and_chrome() {
    let server = page_with_text_server();
    let mut session = open(&server, "/plain");
    assert!(
        session.fonts().has_bundled_defaults(),
        "embedded defaults must be registered"
    );
    let page = session.active_page().expect("page");
    assert_eq!(page.fonts.len(), 0, "no web font was loaded");
    assert!(page.fonts.has_bundled_defaults());
    let texts = frame_texts(&mut session);
    assert!(texts.iter().any(|text| text == "ANTA"), "texts: {texts:?}");
    assert!(
        texts.iter().any(|text| text == "Plain Text Page"),
        "texts: {texts:?}"
    );
    let display = session.display_list();
    let mut saw_page_text = false;
    for command in &display.commands {
        if let DrawCommand::TextRun {
            text, font_family, ..
        } = command
        {
            let first = font_family
                .first()
                .expect("every text run names a font family");
            assert!(
                matches!(
                    first,
                    FontFamily::Named(name)
                        if name == "Space Grotesk" || name == "JetBrains Mono"
                ),
                "chrome and page text must use bundled families, got {first:?} for {text:?}"
            );
            if text == "Hello" || text == "plain" {
                saw_page_text = true;
                assert!(
                    font_family.iter().any(
                        |family| matches!(family, FontFamily::Named(name) if name == "Space Grotesk")
                    ),
                    "plain page text must inherit Space Grotesk: {font_family:?}"
                );
            }
        }
    }
    assert!(saw_page_text, "expected page text runs in {texts:?}");

    // Real font metrics, not the built-in quarter-em bitmap table.
    let real = measure_text("Hello from a plain page", 16.0);
    let bitmap = BuiltInFont::text_width("Hello from a plain page", 16.0);
    assert!(real > 0.0);
    assert!(
        (real - bitmap).abs() > 0.25,
        "expected distinct real metrics: real={real}, bitmap={bitmap}"
    );

    session.request_full_repaint();
    let report = session.render_headless().expect("render");
    assert!(report.painted);
    assert_eq!(
        report.stats.missing_glyphs, 0,
        "bundled fonts cover all chrome and ASCII page glyphs"
    );
    assert!(report.stats.glyphs > 0);
    let canvas = session.canvas().expect("canvas");
    assert_eq!(
        canvas.pixel(0, 0),
        Some([COLOR_BG.red, COLOR_BG.green, COLOR_BG.blue, 255])
    );
}

#[test]
fn should_render_retry_button_and_reload_from_error_page() {
    let server = page_with_text_server();
    let mut session = BrowserSession::new(config_with(Some("not a url".to_string()), 1024, 768));
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    let error = session.active_tab().error().expect("error").clone();
    assert!(matches!(error, LoadError::InvalidUrl { .. }));
    let retry = session.layout().retry;
    let center = (retry.x + retry.width * 0.5, retry.y + retry.height * 0.5);
    assert_eq!(
        session.layout().hit_test_frame(center.0, center.1, true),
        ChromeHit::Retry
    );
    assert_eq!(
        session.layout().hit_test_frame(center.0, center.1, false),
        ChromeHit::Page
    );
    let texts = frame_texts(&mut session);
    for expected in [
        "ADDRESS ERROR",
        "WHAT HAPPENED",
        "WHAT TO DO",
        "Retry",
        "or press F5",
    ] {
        assert!(
            texts.iter().any(|text| text == expected),
            "missing {expected:?} in {texts:?}"
        );
    }
    assert!(texts.iter().any(|text| text == error.guidance()));
    assert!(texts.iter().any(|text| text == error.category()));

    session.request_full_repaint();
    let report = session.render_headless().expect("render error");
    assert!(report.painted);
    let canvas = session.canvas().expect("canvas");
    assert_eq!(
        canvas.pixel(
            (retry.x + 8.0) as u32,
            (retry.y + retry.height * 0.5) as u32
        ),
        Some([COLOR_ACCENT.red, COLOR_ACCENT.green, COLOR_ACCENT.blue, 255])
    );

    assert!(session.click(center.0, center.1));
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    let next = session.active_tab().error().expect("error after retry");
    assert!(
        matches!(next, LoadError::Network { .. }),
        "retry should reload the failed address and report the parse failure: {next:?}"
    );
    let _ = server;
}

#[test]
fn should_capture_loading_state_with_bar_and_address_focus_ring() {
    let server = page_with_text_server();
    let mut session = BrowserSession::new(config_with(Some(server.url("/slow")), 1024, 768));
    assert!(session.is_loading());
    session.focus_address();
    session.request_full_repaint();
    let report = session.render_headless().expect("render loading");
    assert!(report.painted);
    let canvas = session.canvas().expect("canvas");
    let width = session.layout().width as u32;
    assert_eq!(
        canvas.pixel(width / 2, (TOP_CHROME_HEIGHT - 2.0) as u32),
        Some([COLOR_ACCENT.red, COLOR_ACCENT.green, COLOR_ACCENT.blue, 255]),
        "loading bar uses the single accent colour"
    );
    let address = session.layout().address;
    assert_eq!(
        canvas.pixel(address.x as u32, (address.y + address.height * 0.5) as u32),
        Some([COLOR_ACCENT.red, COLOR_ACCENT.green, COLOR_ACCENT.blue, 255]),
        "focused address bar renders an accent focus ring"
    );
    assert!(session.wait_until_idle(Duration::from_secs(5)));
    assert_eq!(session.active_tab().title(), "Slow");
}

#[test]
fn should_expose_contrast_and_control_tokens_on_the_design_system() {
    assert!(contrast_ratio(COLOR_INK, COLOR_BG) >= 4.5);
    assert!(contrast_ratio(COLOR_INK_SUBTLE, COLOR_BG) >= 4.5);
    assert!(contrast_ratio(COLOR_INK, COLOR_FIELD) >= 4.5);
    let server = page_with_text_server();
    let session = open(&server, "/plain");
    let layout = session.layout().clone();
    assert!(layout.brand.width > 0.0);
    assert_eq!(layout.content.y, TOP_CHROME_HEIGHT);
    assert!(layout.tabs[0].x >= layout.brand.right());
    assert!(layout.retry.width > 0.0 && layout.retry.height > 0.0);
    assert!(layout.address.width > 200.0);
}
