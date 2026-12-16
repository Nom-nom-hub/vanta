use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

use vanta::html::parse_document;
use vanta::layout::{SimpleFontMetrics, Size, layout_document};
use vanta::style::{
    MediaContext, Origin, compute_styles, parse_stylesheet as parse_style_stylesheet,
};

const SAMPLE_COUNT: usize = 15;
const MIN_SAMPLE_TIME: Duration = Duration::from_millis(10);
const MAX_BATCH: u64 = 1 << 24;
const VIEWPORT: Size = Size {
    width: 1024.0,
    height: 768.0,
};

fn build_css(rules: usize) -> String {
    let mut output = String::with_capacity(rules * 180 + 64);
    for index in 0..rules {
        let red = (index * 7) % 256;
        let green = (index * 13) % 256;
        let blue = (index * 29) % 256;
        writeln!(
            output,
            "#item-{index} {{ color: rgb({red}, {green}, {blue}); background-color: #112233; \
             font-size: {}px; margin: 4px 8px 4px 8px; padding: 2px 6px; \
             border: 1px solid #445566; width: {}px; height: 20px; display: block; }}",
            14 + (index % 5),
            100 + index
        )
        .unwrap();
    }
    output.push_str(
        ".card { border-top-color: #778899; background-color: rgba(1, 2, 3, 0.5); }\n\
         .label { font-weight: bold; font-style: italic; color: orange; text-align: center; }\n\
         div.card > span.label:hover { text-align: right; }\n",
    );
    output
}

fn build_html(elements: usize) -> String {
    let mut output = String::with_capacity(elements * 80 + 128);
    output.push_str("<!doctype html><html><body>");
    for index in 0..elements {
        write!(
            output,
            "<div id=\"item-{index}\" class=\"card\"><span class=\"label\">item {index}</span></div>"
        )
        .unwrap();
    }
    output.push_str("</body></html>");
    output
}

fn cpu_model() -> String {
    let Ok(info) = std::fs::read_to_string("/proc/cpuinfo") else {
        return "unknown".to_string();
    };
    for line in info.lines() {
        if let Some(value) = line.strip_prefix("model name")
            && let Some((_, value)) = value.split_once(':')
        {
            return value.trim().to_string();
        }
    }
    "unknown".to_string()
}

fn rustc_version() -> String {
    std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

struct Stats {
    batch: u64,
    min_ns: f64,
    median_ns: f64,
    mean_ns: f64,
    p95_ns: f64,
}

fn measure<F: FnMut() -> T, T>(mut operation: F) -> Stats {
    let mut batch = 1_u64;
    loop {
        let start = Instant::now();
        for _ in 0..batch {
            black_box(operation());
        }
        let elapsed = start.elapsed();
        if elapsed >= MIN_SAMPLE_TIME || batch >= MAX_BATCH {
            break;
        }
        batch = (batch * 2).min(MAX_BATCH);
    }
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let start = Instant::now();
        for _ in 0..batch {
            black_box(operation());
        }
        let elapsed = start.elapsed();
        samples.push(elapsed.as_nanos() as f64 / batch as f64);
    }
    samples.sort_by(|left, right| left.total_cmp(right));
    let min_ns = samples[0];
    let median_ns = samples[samples.len() / 2];
    let mean_ns = samples.iter().sum::<f64>() / samples.len() as f64;
    let p95_index = ((samples.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(samples.len() - 1);
    let p95_ns = samples[p95_index];
    Stats {
        batch,
        min_ns,
        median_ns,
        mean_ns,
        p95_ns,
    }
}

fn report(name: &str, bytes: usize, stats: &Stats, extra: &str) {
    let mib = 1024.0 * 1024.0;
    let mib_per_second = |ns: f64| bytes as f64 / (ns / 1e9) / mib;
    println!(
        "{name:<24} {bytes:>9} {:>13.1} {:>13.1} {:>13.1} {:>13.1} {:>12.2}  {}",
        stats.median_ns,
        stats.mean_ns,
        stats.min_ns,
        stats.p95_ns,
        mib_per_second(stats.median_ns),
        extra
    );
}

fn main() {
    #[cfg(debug_assertions)]
    println!(
        "warning: debug assertions are enabled; use `cargo bench` or --release for representative results"
    );

    let css_medium = build_css(192);
    let html_medium = build_html(192);
    let html_tiny = build_html(8);
    let medium = parse_document(&html_medium);
    assert!(medium.errors.is_empty());
    let tiny = parse_document(&html_tiny);
    assert!(tiny.errors.is_empty());
    let sheet_medium = parse_style_stylesheet(&css_medium, Origin::Author);
    let sheet_tiny = parse_style_stylesheet(&build_css(8), Origin::Author);
    assert!(sheet_medium.diagnostics.is_empty());
    assert!(sheet_tiny.diagnostics.is_empty());
    let media = MediaContext::default();
    let context = vanta::css::MatchContext::new();
    let styles_medium =
        compute_styles(&medium.document, &[sheet_medium], &media, &context).unwrap();
    let styles_tiny = compute_styles(&tiny.document, &[sheet_tiny], &media, &context).unwrap();
    let inline_document = {
        let parsed = parse_document(
            "<!doctype html><div id=\"a\" style=\"color: red; margin: 1px 2px;\"></div>",
        );
        assert!(parsed.errors.is_empty());
        parsed.document
    };
    let inline_styles = compute_styles(&inline_document, &[], &media, &context).unwrap();
    let metrics = SimpleFontMetrics::new();
    let tree_medium =
        layout_document(&medium.document, &styles_medium, VIEWPORT, &metrics).unwrap();
    let tree_tiny = layout_document(&tiny.document, &styles_tiny, VIEWPORT, &metrics).unwrap();
    let tree_inline =
        layout_document(&inline_document, &inline_styles, VIEWPORT, &metrics).unwrap();
    assert!(!tree_medium.boxes.is_empty());
    assert!(!tree_tiny.boxes.is_empty());
    assert!(!tree_inline.boxes.is_empty());
    let box_count = |tree: &vanta::layout::LayoutTree| tree.boxes.len();
    println!("VANTA phase 4 layout benchmark (std only, SimpleFontMetrics)");
    println!("cpu: {}", cpu_model());
    println!("rustc: {}", rustc_version());
    println!(
        "logical_cpus: {}",
        std::thread::available_parallelism().map_or(1, |count| count.get())
    );
    println!(
        "method: single thread, {} samples per workload, warmup batch >= {} ms, median for throughput; layout only on precomputed styles",
        SAMPLE_COUNT,
        MIN_SAMPLE_TIME.as_millis()
    );
    println!(
        "{:<24} {:>9} {:>13} {:>13} {:>13} {:>13} {:>12}  notes",
        "workload", "bytes", "median_ns/op", "mean_ns/op", "min_ns/op", "p95_ns/op", "MiB/s"
    );

    let stats = measure(|| {
        layout_document(
            black_box(&tiny.document),
            black_box(&styles_tiny),
            VIEWPORT,
            &metrics,
        )
    });
    report(
        "layout-tiny",
        html_tiny.len(),
        &stats,
        &format!(
            "batch={} elements={} boxes={}",
            stats.batch,
            styles_tiny.len(),
            box_count(&tree_tiny)
        ),
    );

    let stats = measure(|| {
        layout_document(
            black_box(&medium.document),
            black_box(&styles_medium),
            VIEWPORT,
            &metrics,
        )
    });
    report(
        "layout-medium",
        html_medium.len(),
        &stats,
        &format!(
            "batch={} elements={} boxes={}",
            stats.batch,
            styles_medium.len(),
            box_count(&tree_medium)
        ),
    );

    let stats = measure(|| {
        layout_document(
            black_box(&inline_document),
            black_box(&inline_styles),
            VIEWPORT,
            &metrics,
        )
    });
    report(
        "layout-inline-only",
        80,
        &stats,
        &format!(
            "batch={} elements={} boxes={}",
            stats.batch,
            inline_styles.len(),
            box_count(&tree_inline)
        ),
    );

    black_box(&tree_medium);
    black_box(&tree_tiny);
    black_box(&tree_inline);
}
