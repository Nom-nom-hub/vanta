//! Render an HTML file in a winit window through the wgpu backend.
//!
//! Usage: `cargo run --example render_window -- [page.html] [style.css]`
//! Without arguments a small built-in page is rendered. Requires a display
//! server and a wgpu-compatible adapter; failures are reported, not hidden.

use std::env;
use std::fs;

use vanta::html::parse_document;
use vanta::layout::{SimpleFontMetrics, Size, layout_document};
use vanta::renderer::{ImageStore, ImageTable, WindowConfig, build_display_list, run_window};
use vanta::style::{
    MatchContext, MediaContext, Origin, compute_styles, default_user_agent_stylesheet,
    parse_stylesheet,
};

const DEMO_HTML: &str = r#"<!doctype html>
<html><head><title>VANTA demo</title></head>
<body>
<main id="app">
  <h1>VANTA renderer</h1>
  <p>Phase 5 <strong>wgpu</strong> window path.</p>
</main>
</body></html>"#;

const DEMO_CSS: &str = r#"
html, body { margin: 0; padding: 0; display: block; }
html { background-color: #e8eef5; }
body { background-color: #ffffff; margin: 24px; padding: 16px; border: 2px solid #203040; }
h1 { color: #102030; margin: 0 0 8px 0; font-size: 32px; }
p { color: #334455; margin: 0; font-size: 18px; }
"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let html_path = args.next();
    let css_path = args.next();
    let html = match &html_path {
        Some(path) => fs::read_to_string(path)?,
        None => DEMO_HTML.to_string(),
    };
    let css = match &css_path {
        Some(path) => fs::read_to_string(path)?,
        None => DEMO_CSS.to_string(),
    };
    let parsed = parse_document(&html);
    for error in &parsed.errors {
        eprintln!("html diagnostic: {error:?}");
    }
    let ua = default_user_agent_stylesheet();
    let author = parse_stylesheet(&css, Origin::Author);
    for diagnostic in &author.diagnostics {
        eprintln!("css diagnostic: {diagnostic:?}");
    }
    let styles = compute_styles(
        &parsed.document,
        &[ua, author],
        &MediaContext::default(),
        &MatchContext::new(),
    )?;
    let viewport = Size::new(800.0, 600.0);
    let tree = layout_document(
        &parsed.document,
        &styles,
        viewport,
        &SimpleFontMetrics::new(),
    )?;
    let list = build_display_list(&tree, &ImageTable::new());
    for diagnostic in &list.diagnostics {
        eprintln!(
            "render diagnostic: {} box={}",
            diagnostic.kind.code(),
            diagnostic.box_id.index()
        );
    }
    let images = ImageStore::new();
    run_window(
        list,
        images,
        WindowConfig {
            title: "VANTA".to_string(),
            width: 800,
            height: 600,
        },
    )?;
    Ok(())
}
