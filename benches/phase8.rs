//! Phase 8 browser shell benchmarks using std timing and public APIs.
//!
//! Measures:
//! - startup work: profile + session setup + first full frame composition/raster
//! - navigation to first layout over loopback HTTP (loader, DOM, CSS, layout)
//! - repaint cost: full window, dirty chrome (address field), dirty page viewport

#[path = "../tests/support/mod.rs"]
mod support;

use std::hint::black_box;
use std::time::{Duration, Instant};

use support::{TestServer, reply};
use vanta::browser::{BrowserConfig, BrowserSession};

const PAGE: &str = r#"<!doctype html><html><head><title>Bench Page</title>
<style>
html, body { margin: 0; padding: 0; background-color: #ffffff; }
#red { height: 40px; background-color: #ff0000; }
#tall { height: 2400px; background-color: #0000ff; }
.card { margin: 8px; padding: 6px; border: 1px solid #334455; background-color: #f4f4f4; }
</style></head><body>
<div id="red"></div><div id="tall"></div>
<div id="cards">
<div class="card">one</div><div class="card">two</div><div class="card">three</div>
<div class="card">four</div><div class="card">five</div><div class="card">six</div>
</div>
<script>document.getElementById("red").textContent = "ready";</script>
</body></html>"#;

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    values[values.len() / 2]
}

fn flat_config(start_url: Option<String>) -> BrowserConfig {
    BrowserConfig {
        width: 1024,
        height: 768,
        render_scale: 1.0,
        start_url,
        profile_path: None,
        restore_session: false,
    }
}

fn main() {
    let server = TestServer::http(|request, _index| match request.target.as_str() {
        "/bench" => reply(
            200,
            &[("Content-Type", "text/html; charset=utf-8")],
            PAGE.as_bytes(),
        ),
        _ => reply(404, &[], b"missing"),
    });
    let url = server.url("/bench");

    // Startup work: new session, profile open, worker thread, chrome frame,
    // and first full software raster of a blank window.
    let mut samples = Vec::new();
    for _ in 0..15 {
        let started = Instant::now();
        let mut session = BrowserSession::new(flat_config(None));
        let list_len = session.display_list().len();
        let report = session.render_headless().expect("startup render");
        black_box((list_len, report.stats.commands));
        samples.push(started.elapsed().as_secs_f64() * 1e3);
    }
    println!(
        "startup to first full frame (blank tab, in-memory profile): median {:.3} ms",
        median(samples)
    );

    // Navigation to first layout over loopback HTTP.
    let mut samples = Vec::new();
    for _ in 0..15 {
        let started = Instant::now();
        let mut session = BrowserSession::new(flat_config(Some(url.clone())));
        assert!(
            session.wait_until_idle(Duration::from_secs(10)),
            "bench navigation timed out"
        );
        assert!(session.active_page().is_some(), "page must be laid out");
        let boxes = session
            .active_page()
            .and_then(|page| page.layout.as_ref())
            .map_or(0, |layout| layout.boxes.len());
        black_box(boxes);
        samples.push(started.elapsed().as_secs_f64() * 1e3);
    }
    println!(
        "navigation to first layout (loopback HTTP + CSS + layout): median {:.3} ms",
        median(samples)
    );

    // Repaint benchmarks on a loaded scrollable page.
    let mut session = BrowserSession::new(flat_config(Some(url.clone())));
    assert!(session.wait_until_idle(Duration::from_secs(10)));
    let initial = session.render_headless().expect("initial render");
    assert!(initial.full && initial.painted);
    let content = session.layout().content;
    let (page_x, page_y) = (content.x + 60.0, content.y + 120.0);

    // Full window repaint.
    let mut samples = Vec::new();
    for _ in 0..41 {
        session.request_full_repaint();
        let started = Instant::now();
        let report = session.render_headless().expect("full repaint");
        let elapsed = started.elapsed().as_secs_f64() * 1e3;
        assert!(report.full && report.painted);
        black_box(report.stats.commands);
        samples.push(elapsed);
    }
    println!(
        "repaint full window 1024x768 (compose + CPU raster): median {:.3} ms",
        median(samples)
    );

    // Dirty chrome repaint: focus the address field (one damage rect).
    session.focus_address();
    let _ = session.render_headless().expect("settle address damage");
    let mut samples = Vec::new();
    for _ in 0..41 {
        session.focus_address();
        let started = Instant::now();
        let report = session.render_headless().expect("dirty chrome repaint");
        let elapsed = started.elapsed().as_secs_f64() * 1e3;
        assert!(report.painted && !report.full && report.damage_rects == 1);
        black_box(report.stats.commands);
        samples.push(elapsed);
    }
    println!(
        "repaint dirty address field (one damage rect): median {:.3} ms",
        median(samples)
    );

    // Dirty page repaint: wheel scroll down and up alternating.
    session.key_down("Escape", Default::default());
    let _ = session.render_headless().expect("settle address cancel");
    let mut samples = Vec::new();
    let mut scroll_delta = 40.0_f32;
    for _ in 0..41 {
        let turned = session.wheel(page_x, page_y, scroll_delta);
        assert!(turned, "wheel should hit page viewport");
        if session
            .active_page()
            .is_some_and(|page| page.scroll_y <= 0.0)
        {
            scroll_delta = 40.0;
        } else if session
            .active_page()
            .is_some_and(|page| page.scroll_y >= page.max_scroll_y())
        {
            scroll_delta = -40.0;
        }
        let started = Instant::now();
        let report = session.render_headless().expect("dirty page repaint");
        let elapsed = started.elapsed().as_secs_f64() * 1e3;
        assert!(report.painted && !report.full && report.damage_rects == 1);
        black_box(report.stats.commands);
        samples.push(elapsed);
    }
    println!(
        "repaint dirty page viewport (one damage rect, scroll): median {:.3} ms",
        median(samples)
    );
}
