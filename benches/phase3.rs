use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

use vanta::css::{Tokenizer, parse_stylesheet as parse_css_syntax};
use vanta::html::parse_document;
use vanta::style::{
    MediaContext, Origin, compute_styles, parse_stylesheet as parse_style_stylesheet,
};

const TINY_CSS: &str = "body { color: #123; margin: 0 auto; font-size: 16px; display: block; }";
const SAMPLE_COUNT: usize = 15;
const MIN_SAMPLE_TIME: Duration = Duration::from_millis(10);
const MAX_BATCH: u64 = 1 << 24;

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

fn build_malformed_css(rules: usize) -> String {
    let mut output = String::with_capacity(rules * 90 + 64);
    for index in 0..rules {
        writeln!(
            output,
            "div#bad-{index} {{ color: rgb(1, 2); width: -5px; unknown-{index}: 1px; \
             border: 1px solid; @unknown {{ x: y; }} }}"
        )
        .unwrap();
    }
    output.push_str("}}} @media screen and (unknown-feature: 1px) { a { color: red; } }");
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

fn css_style_sheet(rules: usize) -> vanta::style::Stylesheet {
    parse_style_stylesheet(&build_css(rules), Origin::Author)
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

fn tokenize_all(input: &str) -> usize {
    let mut tokenizer = Tokenizer::new(input);
    let mut count = 0usize;
    for _ in 0..100_000 {
        let token = tokenizer.next_token();
        count += 1;
        if matches!(token.kind, vanta::css::TokenKind::Eof) {
            break;
        }
    }
    count
}

fn main() {
    #[cfg(debug_assertions)]
    println!(
        "warning: debug assertions are enabled; use `cargo bench` or --release for representative results"
    );

    let css_medium = build_css(192);
    let css_malformed = build_malformed_css(64);
    let html_medium = build_html(192);
    let html_tiny = build_html(8);

    let parsed_html = parse_document(&html_medium);
    assert!(parsed_html.errors.is_empty());
    assert!(parsed_html.document.check_invariants().is_ok());
    let document_medium = parsed_html.document;
    let tiny_html = parse_document(&html_tiny);
    assert!(tiny_html.errors.is_empty());
    let document_tiny = tiny_html.document;
    let style_medium = css_style_sheet(192);
    let style_tiny_sheet = parse_style_stylesheet(&build_css(8), Origin::Author);
    assert!(
        style_medium.diagnostics.is_empty(),
        "{:?}",
        style_medium.diagnostics
    );
    assert!(style_tiny_sheet.diagnostics.is_empty());
    let media = MediaContext::default();
    let context = vanta::css::MatchContext::new();
    let tree = compute_styles(
        &document_medium,
        std::slice::from_ref(&style_medium),
        &media,
        &context,
    )
    .unwrap();
    let tiny_tree = compute_styles(
        &document_tiny,
        std::slice::from_ref(&style_tiny_sheet),
        &media,
        &context,
    )
    .unwrap();
    let element_count = |document: &vanta::dom::Document| {
        document
            .descendants(document.root())
            .filter(|node| document.element(*node).is_some())
            .count()
    };
    assert_eq!(tree.len(), element_count(&document_medium));
    assert_eq!(tiny_tree.len(), element_count(&document_tiny));
    let css_tokens = tokenize_all(&css_medium);
    assert!(css_tokens > 1000);
    let syntax_medium = parse_css_syntax(&css_medium);
    assert!(syntax_medium.diagnostics.is_empty());
    let syntax_malformed = parse_css_syntax(&css_malformed);
    assert!(!syntax_malformed.diagnostics.is_empty());
    let inline_style_document = {
        let parsed = parse_document(
            "<!doctype html><div id=\"a\" style=\"color: red; margin: 1px 2px;\"></div>",
        );
        assert!(parsed.errors.is_empty());
        parsed.document
    };
    let inline_tree = compute_styles(&inline_style_document, &[], &media, &context).unwrap();
    assert_eq!(inline_tree.len(), element_count(&inline_style_document));
    println!("VANTA phase 3 CSS benchmark (std only)");
    println!("cpu: {}", cpu_model());
    println!("rustc: {}", rustc_version());
    println!(
        "logical_cpus: {}",
        std::thread::available_parallelism().map_or(1, |count| count.get())
    );
    println!(
        "method: single thread, {} samples per workload, warmup batch >= {} ms, median for throughput",
        SAMPLE_COUNT,
        MIN_SAMPLE_TIME.as_millis()
    );
    println!(
        "{:<24} {:>9} {:>13} {:>13} {:>13} {:>13} {:>12}  notes",
        "workload", "bytes", "median_ns/op", "mean_ns/op", "min_ns/op", "p95_ns/op", "MiB/s"
    );

    let stats = measure(|| tokenize_all(black_box(TINY_CSS)));
    report(
        "tokenize-tiny",
        TINY_CSS.len(),
        &stats,
        &format!("batch={}", stats.batch),
    );

    let stats = measure(|| tokenize_all(black_box(&css_medium)));
    report(
        "tokenize-medium",
        css_medium.len(),
        &stats,
        &format!("batch={} tokens={}", stats.batch, css_tokens),
    );

    let stats = measure(|| tokenize_all(black_box(&css_malformed)));
    report(
        "tokenize-malformed",
        css_malformed.len(),
        &stats,
        &format!("batch={}", stats.batch),
    );

    let stats = measure(|| parse_css_syntax(black_box(&css_medium)));
    report(
        "parse-syntax-medium",
        css_medium.len(),
        &stats,
        &format!("batch={}", stats.batch),
    );

    let stats = measure(|| parse_css_syntax(black_box(&css_malformed)));
    report(
        "parse-syntax-malformed",
        css_malformed.len(),
        &stats,
        &format!("batch={}", stats.batch),
    );

    let stats = measure(|| parse_style_stylesheet(black_box(&css_medium), Origin::Author));
    report(
        "parse-style-medium",
        css_medium.len(),
        &stats,
        &format!("batch={}", stats.batch),
    );

    let stats = measure(|| {
        compute_styles(
            black_box(&document_tiny),
            black_box(std::slice::from_ref(&style_tiny_sheet)),
            &media,
            &context,
        )
    });
    report(
        "style-tiny",
        html_tiny.len(),
        &stats,
        &format!("batch={} elements={}", stats.batch, tiny_tree.len()),
    );

    let stats = measure(|| {
        compute_styles(
            black_box(&document_medium),
            black_box(std::slice::from_ref(&style_medium)),
            &media,
            &context,
        )
    });
    report(
        "style-medium",
        html_medium.len(),
        &stats,
        &format!("batch={} elements={}", stats.batch, tree.len()),
    );

    let stats = measure(|| {
        compute_styles(
            black_box(&inline_style_document),
            black_box(&[]),
            &media,
            &context,
        )
    });
    report(
        "style-inline-only",
        80,
        &stats,
        &format!("batch={}", stats.batch),
    );

    black_box(&style_medium);
    black_box(&style_tiny_sheet);
    black_box(&inline_tree);
}
