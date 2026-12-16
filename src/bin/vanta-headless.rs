//! Headless real-URL renderer: fetch a URL, render the composed browser frame
//! with the CPU rasterizer, and write a PNG plus a text summary.
//!
//! Uses the real network stack with mandatory TLS verification. This tool
//! never bypasses certificate or hostname checks.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use vanta::browser::{BrowserConfig, BrowserSession, LoadError, RenderReport};
use vanta::renderer::encode_png_rgba8;

const USAGE: &str = "\
Usage: vanta-headless [OPTIONS] <URL>

Loads a real URL over the network with VANTA's browser session, renders the
composed page/chrome frame with the CPU rasterizer, and writes:
  <out-dir>/<name>.png   rendered frame (RGBA8 PNG)
  <out-dir>/<name>.txt   text summary

Options:
  --out-dir <DIR>    Output directory (default: current directory)
  --name <NAME>      Output file prefix (default: derived from the URL)
  --width <PIXELS>   Window width in CSS pixels (default: 1024)
  --height <PIXELS>  Window height in CSS pixels (default: 768)
  --scale <FLOAT>    Device pixels per CSS pixel (default: 1.0)
  --timeout <SECS>   Maximum wait for navigation to finish (default: 30)
  --capture <MODE>   page (default) or loading (render while the request is
                     in flight, without waiting for navigation to finish)
  --focus-address    Focus the address bar before rendering (shows the focus ring)
  --extra-new-tab    Open one blank tab in the background before rendering
                     (shows active and inactive tab styling)
  -h, --help         Show this help

Exit status: 0 = page rendered, 1 = load/render/IO error, 2 = usage or timeout.
TLS certificate and hostname verification are always enabled.
";

#[derive(Debug)]
struct Args {
    url: String,
    out_dir: PathBuf,
    name: Option<String>,
    width: u32,
    height: u32,
    scale: f32,
    timeout: Duration,
    capture: CaptureMode,
    focus_address: bool,
    extra_new_tab: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureMode {
    Page,
    Loading,
}

enum Parsed {
    Help,
    Run(Args),
}

fn main() -> ExitCode {
    let parsed = match parse_args(std::env::args().skip(1)) {
        Ok(value) => value,
        Err(message) => {
            eprintln!("vanta-headless: {message}");
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let args = match parsed {
        Parsed::Help => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Parsed::Run(args) => args,
    };
    run(args)
}

fn parse_args<I>(mut iter: I) -> Result<Parsed, String>
where
    I: Iterator<Item = String>,
{
    let mut out_dir = PathBuf::from(".");
    let mut name = None;
    let mut width = 1024u32;
    let mut height = 768u32;
    let mut scale = 1.0f32;
    let mut timeout_secs = 30.0f64;
    let mut capture = CaptureMode::Page;
    let mut focus_address = false;
    let mut extra_new_tab = false;
    let mut url: Option<String> = None;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "--out-dir" => {
                out_dir = PathBuf::from(next_value(&mut iter, "--out-dir")?);
            }
            "--name" => {
                name = Some(next_value(&mut iter, "--name")?);
            }
            "--width" => {
                width = parse_u32(&next_value(&mut iter, "--width")?, "--width")?;
            }
            "--height" => {
                height = parse_u32(&next_value(&mut iter, "--height")?, "--height")?;
            }
            "--scale" => {
                let text = next_value(&mut iter, "--scale")?;
                scale = text
                    .parse::<f32>()
                    .map_err(|_| format!("invalid --scale value '{text}'"))?;
            }
            "--timeout" => {
                let text = next_value(&mut iter, "--timeout")?;
                timeout_secs = text
                    .parse::<f64>()
                    .map_err(|_| format!("invalid --timeout value '{text}'"))?;
            }
            "--capture" => {
                let text = next_value(&mut iter, "--capture")?;
                capture = match text.as_str() {
                    "page" => CaptureMode::Page,
                    "loading" => CaptureMode::Loading,
                    _ => return Err(format!("invalid --capture value '{text}'")),
                };
            }
            "--focus-address" => {
                focus_address = true;
            }
            "--extra-new-tab" => {
                extra_new_tab = true;
            }
            value if value.starts_with('-') => {
                return Err(format!("unknown option '{value}'"));
            }
            value => {
                if url.is_some() {
                    return Err(format!("unexpected extra argument '{value}'"));
                }
                url = Some(value.to_string());
            }
        }
    }

    let url = url.ok_or_else(|| "missing URL".to_string())?;
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err("width and height must be between 1 and 8192".to_string());
    }
    if !scale.is_finite() || scale <= 0.0 || scale > 8.0 {
        return Err("scale must be finite and in (0, 8]".to_string());
    }
    if !timeout_secs.is_finite() || timeout_secs <= 0.0 || timeout_secs > 600.0 {
        return Err("timeout must be finite and in (0, 600] seconds".to_string());
    }

    Ok(Parsed::Run(Args {
        url,
        out_dir,
        name,
        width,
        height,
        scale,
        timeout: Duration::from_secs_f64(timeout_secs),
        capture,
        focus_address,
        extra_new_tab,
    }))
}

fn next_value<I: Iterator<Item = String>>(iter: &mut I, option: &str) -> Result<String, String> {
    iter.next()
        .ok_or_else(|| format!("missing value for {option}"))
}

fn parse_u32(text: &str, option: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .map_err(|_| format!("invalid {option} value '{text}'"))
}

fn sanitize_component(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.truncate(64);
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "page".to_string()
    } else {
        out
    }
}

fn output_stem(args: &Args) -> String {
    match &args.name {
        Some(name) => sanitize_component(name),
        None => {
            let without_scheme = args
                .url
                .split_once("://")
                .map_or(args.url.as_str(), |(_, rest)| rest);
            sanitize_component(without_scheme)
        }
    }
}

struct LoadFacts {
    outcome: &'static str,
    final_url: Option<String>,
    http_status: Option<u16>,
    title: String,
    dom_nodes: Option<usize>,
    arena_slots: Option<usize>,
    body_bytes: Option<usize>,
    stylesheets_fetched: Option<usize>,
    page_stylesheets: Option<usize>,
    images_loaded: Option<usize>,
    fonts_loaded: Option<usize>,
    embedded_fonts: Option<bool>,
    css_diagnostics: usize,
    layout_diagnostics: usize,
    layout_diagnostic_details: Vec<String>,
    scripts_total: Option<usize>,
    scripts_executed: Option<usize>,
    script_records: Vec<String>,
    page_errors: Vec<String>,
    html_errors: Option<usize>,
    dropped_html_errors: Option<u64>,
    html_error_details: Vec<String>,
    console_entries: usize,
    console_lines: Vec<String>,
    uncaught_errors: Vec<String>,
    page_rebuild_error: Option<String>,
    page_event_error: Option<String>,
    storage_error: Option<String>,
    timing: Option<vanta::network::RequestTiming>,
    load_error_heading: Option<String>,
    load_error_class: Option<String>,
    load_error_detail: Option<String>,
    timeout: bool,
}

impl LoadFacts {
    fn base_from_tab(tab: &vanta::browser::Tab) -> Self {
        Self {
            outcome: "unknown",
            final_url: tab.loaded_url().map(str::to_string),
            http_status: None,
            title: tab.title().to_string(),
            dom_nodes: None,
            arena_slots: None,
            body_bytes: None,
            stylesheets_fetched: None,
            page_stylesheets: None,
            images_loaded: None,
            fonts_loaded: None,
            embedded_fonts: None,
            css_diagnostics: 0,
            layout_diagnostics: 0,
            layout_diagnostic_details: Vec::new(),
            scripts_total: None,
            scripts_executed: None,
            script_records: Vec::new(),
            page_errors: Vec::new(),
            html_errors: None,
            dropped_html_errors: None,
            html_error_details: Vec::new(),
            console_entries: 0,
            console_lines: Vec::new(),
            uncaught_errors: Vec::new(),
            page_rebuild_error: None,
            page_event_error: None,
            storage_error: None,
            timing: None,
            load_error_heading: None,
            load_error_class: None,
            load_error_detail: None,
            timeout: false,
        }
    }
}

fn collect_page_facts(tab: &vanta::browser::Tab) -> LoadFacts {
    let mut facts = LoadFacts::base_from_tab(tab);
    let Some(page) = tab.page() else {
        return facts;
    };
    let loaded = &page.loaded;
    let document = &loaded.document;
    let root = document.root();
    facts.outcome = "ok";
    facts.final_url = Some(loaded.final_url.as_string());
    facts.http_status = Some(loaded.status);
    facts.title = {
        let title = document.title();
        let source = if title.trim().is_empty() {
            tab.title().to_string()
        } else {
            title
        };
        source.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    facts.dom_nodes = Some(1 + document.descendants(root).count());
    facts.arena_slots = Some(document.len());
    facts.body_bytes = Some(loaded.body_bytes);
    facts.stylesheets_fetched = Some(loaded.stylesheets.len());
    facts.page_stylesheets = Some(page.stylesheets.len());
    facts.images_loaded = Some(page.images.len());
    facts.fonts_loaded = Some(page.fonts.len());
    facts.css_diagnostics = loaded
        .stylesheets
        .iter()
        .map(|sheet| sheet.stylesheet.diagnostics.len())
        .sum();
    if let Some(layout) = &page.layout {
        facts.layout_diagnostics = layout.diagnostics.len();
        facts.layout_diagnostic_details = layout
            .diagnostics
            .iter()
            .take(10)
            .map(|diag| format!("{diag:?}"))
            .collect();
    }
    facts.scripts_total = Some(loaded.scripts.len());
    facts.scripts_executed = Some(
        loaded
            .scripts
            .iter()
            .filter(|script| script.executed)
            .count(),
    );
    for (index, script) in loaded.scripts.iter().take(200).enumerate() {
        let kind = if script.inline { "inline" } else { "external" };
        let url = script
            .url
            .as_ref()
            .map_or_else(|| "-".to_string(), |url| url.as_string());
        let reason = script.skip_reason.as_deref().unwrap_or("-");
        facts.script_records.push(format!(
            "script[{index}]: kind={kind} executed={} bytes={} url={url} skip_reason={reason}",
            script.executed, script.source_bytes
        ));
    }
    for (index, error) in loaded.errors.iter().enumerate() {
        facts
            .page_errors
            .push(format!("page_error[{index}]: {error}"));
    }
    facts.html_errors = Some(loaded.html_errors.len());
    facts.dropped_html_errors = Some(loaded.dropped_html_errors);
    facts.html_error_details = loaded
        .html_errors
        .iter()
        .take(10)
        .map(|error| format!("{error:?}"))
        .collect();
    let console = loaded.runtime.console_entries();
    facts.console_entries = console.len();
    facts.console_lines = console
        .iter()
        .take(60)
        .map(|entry| format!("[{:?}] {}", entry.level, entry.text))
        .collect();
    let uncaught = loaded.runtime.uncaught_errors();
    facts.uncaught_errors = uncaught
        .iter()
        .take(20)
        .map(|error| error.to_string())
        .collect();
    facts.page_rebuild_error = page.rebuild_error.clone();
    facts.page_event_error = page.event_error.clone();
    facts.timing = Some(loaded.timing.clone());
    facts
}

fn collect_error_facts(tab: &vanta::browser::Tab) -> LoadFacts {
    let mut facts = LoadFacts::base_from_tab(tab);
    facts.outcome = "error";
    if let Some(error) = tab.error() {
        facts.load_error_heading = Some(error.heading().to_string());
        facts.load_error_detail = Some(error.to_string());
        facts.load_error_class = match error {
            LoadError::Network { error, .. } => Some(error.class().as_str().to_string()),
            LoadError::HttpStatus { status, .. } => Some(format!("http_status_{status}")),
            LoadError::InvalidUrl { .. } => Some("invalid_url".to_string()),
            LoadError::Internal { .. } => Some("internal".to_string()),
        };
        facts.http_status = match error {
            LoadError::HttpStatus { status, .. } => Some(*status),
            _ => None,
        };
    } else {
        facts.load_error_detail = Some("navigation ended without page or error".to_string());
    }
    facts
}

fn summary_text(
    args: &Args,
    facts: &LoadFacts,
    render: Option<&RenderReport>,
    png: Option<(&Path, usize, u32, u32)>,
    elapsed: Duration,
) -> String {
    let mut lines = Vec::new();
    lines.push("vanta-headless summary".to_string());
    lines.push(format!("requested_url: {}", args.url));
    lines.push(format!("outcome: {}", facts.outcome));
    lines.push(format!(
        "viewport: {}x{} scale={}",
        args.width, args.height, args.scale
    ));
    lines.push(format!("elapsed_ms: {:.3}", elapsed.as_secs_f64() * 1000.0));
    if let Some(url) = &facts.final_url {
        lines.push(format!("final_url: {url}"));
    }
    if let Some(status) = facts.http_status {
        lines.push(format!("http_status: {status}"));
    }
    lines.push(format!("title: {}", facts.title));
    if let Some(nodes) = facts.dom_nodes {
        lines.push(format!("dom_node_count: {nodes}"));
    }
    if let Some(slots) = facts.arena_slots {
        lines.push(format!("dom_arena_slots: {slots}"));
    }
    if let Some(bytes) = facts.body_bytes {
        lines.push(format!("body_bytes: {bytes}"));
    }
    if let Some(timing) = &facts.timing {
        lines.push(format!(
            "timing_dns_ms: {:.3}",
            timing.dns.as_secs_f64() * 1000.0
        ));
        lines.push(format!(
            "timing_connect_ms: {:.3}",
            timing.connect.as_secs_f64() * 1000.0
        ));
        lines.push(format!(
            "timing_tls_ms: {:.3}",
            timing.tls.as_secs_f64() * 1000.0
        ));
        lines.push(format!(
            "timing_write_ms: {:.3}",
            timing.write.as_secs_f64() * 1000.0
        ));
        lines.push(format!(
            "timing_read_ms: {:.3}",
            timing.read.as_secs_f64() * 1000.0
        ));
        lines.push(format!(
            "timing_request_total_ms: {:.3}",
            timing.total.as_secs_f64() * 1000.0
        ));
    }
    if let Some(sheets) = facts.stylesheets_fetched {
        lines.push(format!("author_stylesheets_fetched: {sheets}"));
    }
    if let Some(sheets) = facts.page_stylesheets {
        lines.push(format!(
            "page_stylesheets_total: {sheets} (user-agent + inline + fetched)"
        ));
    }
    if let Some(images) = facts.images_loaded {
        lines.push(format!("images_loaded: {images}"));
    }
    if let Some(fonts) = facts.fonts_loaded {
        lines.push(format!("fonts_loaded: {fonts}"));
    }
    if let Some(ready) = facts.embedded_fonts {
        lines.push(format!(
            "embedded_default_fonts: {}",
            if ready { "ready" } else { "unavailable" }
        ));
    }
    if facts.dom_nodes.is_some() {
        lines.push(format!("css_diagnostics: {}", facts.css_diagnostics));
        lines.push(format!("layout_diagnostics: {}", facts.layout_diagnostics));
        for diag in &facts.layout_diagnostic_details {
            lines.push(format!("  layout_diag: {diag}"));
        }
    }
    if let Some(total) = facts.scripts_total {
        lines.push(format!("scripts_total: {total}"));
    }
    if let Some(executed) = facts.scripts_executed {
        lines.push(format!("scripts_executed: {executed}"));
    }
    for record in &facts.script_records {
        lines.push(format!("  {record}"));
    }
    lines.push(format!("page_errors: {}", facts.page_errors.len()));
    for error in &facts.page_errors {
        lines.push(format!("  {error}"));
    }
    if let Some(errors) = facts.html_errors {
        lines.push(format!(
            "html_errors: {errors} (dropped={})",
            facts.dropped_html_errors.unwrap_or(0)
        ));
        for detail in &facts.html_error_details {
            lines.push(format!("  html_error: {detail}"));
        }
    }
    if facts.dom_nodes.is_some() {
        lines.push(format!("console_entries: {}", facts.console_entries));
        for line in &facts.console_lines {
            lines.push(format!("  console: {line}"));
        }
        if facts.console_entries > facts.console_lines.len() {
            lines.push(format!(
                "  console: ... {} more entries not shown",
                facts.console_entries - facts.console_lines.len()
            ));
        }
        lines.push(format!("uncaught_errors: {}", facts.uncaught_errors.len()));
        for error in &facts.uncaught_errors {
            lines.push(format!("  uncaught: {error}"));
        }
    }
    if let Some(error) = &facts.page_rebuild_error {
        lines.push(format!("page_rebuild_error: {error}"));
    }
    if let Some(error) = &facts.page_event_error {
        lines.push(format!("page_event_error: {error}"));
    }
    if let Some(error) = &facts.storage_error {
        lines.push(format!("storage_error: {error}"));
    }
    if let Some(heading) = &facts.load_error_heading {
        lines.push(format!("load_error_heading: {heading}"));
    }
    if let Some(class) = &facts.load_error_class {
        lines.push(format!("load_error_class: {class}"));
    }
    if let Some(detail) = &facts.load_error_detail {
        lines.push(format!("load_error_detail: {detail}"));
    }
    if let Some(render) = render {
        lines.push(format!(
            "render: painted={} full={} damage_rects={} canvas={}x{}",
            render.painted, render.full, render.damage_rects, render.width, render.height
        ));
        lines.push(format!(
            "render_pixels_written: {}",
            render.stats.pixels_written
        ));
    }
    if let Some((path, bytes, width, height)) = png {
        lines.push(format!("png_path: {}", path.display()));
        lines.push(format!("png_dimensions: {width}x{height}"));
        lines.push(format!("png_bytes: {bytes}"));
    } else {
        lines.push("png_path: none".to_string());
    }
    lines.join("\n") + "\n"
}

fn run(args: Args) -> ExitCode {
    let started = Instant::now();
    if let Err(error) = fs::create_dir_all(&args.out_dir) {
        eprintln!(
            "vanta-headless: cannot create output directory {}: {error}",
            args.out_dir.display()
        );
        return ExitCode::from(1);
    }
    let stem = output_stem(&args);
    let png_path = args.out_dir.join(format!("{stem}.png"));
    let summary_path = args.out_dir.join(format!("{stem}.txt"));

    let config = BrowserConfig {
        width: args.width,
        height: args.height,
        render_scale: args.scale,
        start_url: Some(args.url.clone()),
        profile_path: None,
        restore_session: false,
    };
    let mut session = BrowserSession::new(config);
    let (facts, exit_code) = if args.capture == CaptureMode::Loading {
        if session.is_loading() {
            let mut facts = LoadFacts::base_from_tab(session.active_tab());
            facts.outcome = "loading";
            facts.final_url = session.active_tab().url().map(str::to_string);
            facts.title = session.active_tab().display_title().to_string();
            (facts, 0)
        } else {
            let mut facts = LoadFacts::base_from_tab(session.active_tab());
            facts.outcome = "capture_error";
            facts.load_error_detail = Some(
                "navigation reached a settled state before a loading frame could be captured"
                    .to_string(),
            );
            (facts, 1)
        }
    } else {
        let idle = session.wait_until_idle(args.timeout);
        if !idle {
            let mut facts = LoadFacts::base_from_tab(session.active_tab());
            facts.outcome = "timeout";
            facts.timeout = true;
            facts.load_error_detail = Some(format!(
                "navigation did not finish within {:.3} s",
                args.timeout.as_secs_f64()
            ));
            (facts, 2)
        } else if session.active_tab().error().is_some() || session.active_tab().page().is_none() {
            let facts = collect_error_facts(session.active_tab());
            (facts, 1)
        } else {
            let facts = collect_page_facts(session.active_tab());
            (facts, 0)
        }
    };
    let mut facts = facts;
    facts.storage_error = session.storage_error().map(str::to_string);
    facts.embedded_fonts = Some(session.fonts().has_bundled_defaults());

    let mut render_report: Option<RenderReport> = None;
    let mut png_info: Option<(PathBuf, usize, u32, u32)> = None;

    if !facts.timeout
        && (session.active_tab().page().is_some()
            || session.active_tab().error().is_some()
            || facts.outcome == "loading")
    {
        if args.extra_new_tab && args.capture == CaptureMode::Page {
            session.open_new_tab();
            session.select_tab(0);
        }
        if args.focus_address {
            session.focus_address();
        }
        session.request_full_repaint();
        match session.render_headless() {
            Ok(report) => {
                if let Some(canvas) = session.canvas() {
                    match encode_png_rgba8(canvas.width(), canvas.height(), canvas.pixels()) {
                        Ok(bytes) => {
                            if let Err(error) = fs::write(&png_path, &bytes) {
                                eprintln!(
                                    "vanta-headless: cannot write {}: {error}",
                                    png_path.display()
                                );
                                facts.outcome = "io_error";
                                return finish_error(&args, &facts, &summary_path, started);
                            }
                            png_info = Some((
                                png_path.clone(),
                                bytes.len(),
                                canvas.width(),
                                canvas.height(),
                            ));
                            render_report = Some(report);
                        }
                        Err(error) => {
                            eprintln!("vanta-headless: PNG encoding failed: {error}");
                            facts.outcome = "render_error";
                            facts.load_error_detail = Some(format!("PNG encoding failed: {error}"));
                            return finish_error(&args, &facts, &summary_path, started);
                        }
                    }
                } else {
                    eprintln!("vanta-headless: render finished without a canvas");
                    facts.outcome = "render_error";
                    facts.load_error_detail = Some("render finished without a canvas".to_string());
                    return finish_error(&args, &facts, &summary_path, started);
                }
            }
            Err(error) => {
                eprintln!("vanta-headless: render failed: {error}");
                facts.outcome = "render_error";
                facts.load_error_detail = Some(format!("render failed: {error}"));
                return finish_error(&args, &facts, &summary_path, started);
            }
        }
    }

    let elapsed = started.elapsed();
    let png_ref = png_info
        .as_ref()
        .map(|(path, bytes, width, height)| (path.as_path(), *bytes, *width, *height));
    let summary = summary_text(&args, &facts, render_report.as_ref(), png_ref, elapsed);
    if let Err(error) = fs::write(&summary_path, summary.as_bytes()) {
        eprintln!(
            "vanta-headless: cannot write {}: {error}",
            summary_path.display()
        );
        return ExitCode::from(1);
    }
    print!("{summary}");
    if facts.timeout {
        eprintln!(
            "vanta-headless: timeout: {}",
            facts.load_error_detail.as_deref().unwrap_or("timed out")
        );
    } else if exit_code != 0 {
        eprintln!(
            "vanta-headless: load failed: {}",
            facts
                .load_error_detail
                .as_deref()
                .unwrap_or("unknown error")
        );
    }
    ExitCode::from(exit_code)
}

fn finish_error(args: &Args, facts: &LoadFacts, summary_path: &Path, started: Instant) -> ExitCode {
    let summary = summary_text(args, facts, None, None, started.elapsed());
    if let Err(error) = fs::write(summary_path, summary.as_bytes()) {
        eprintln!(
            "vanta-headless: cannot write {}: {error}",
            summary_path.display()
        );
    } else {
        print!("{summary}");
    }
    ExitCode::from(1)
}
