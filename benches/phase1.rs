use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

use vanta::html::{parse_document, serialize_document};

const TINY: &str = "<!doctype html><p>Hello VANTA</p>";
const SAMPLE_COUNT: usize = 15;
const MIN_SAMPLE_TIME: Duration = Duration::from_millis(10);
const MAX_BATCH: u64 = 1 << 24;

fn build_page(blocks: usize) -> String {
    let mut output = String::with_capacity(blocks * 280 + 160);
    output.push_str(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>VANTA benchmark page</title></head><body><main id=\"content\">",
    );
    for index in 0..blocks {
        write!(
            output,
            "<article id=\"article-{index}\" class=\"card\"><h2>Section {index}</h2>\
             <p>Text with <strong>bold</strong>, <em>italic</em>, and a \
             <a href=\"/page/{index}?x=1&amp;y=2\">link</a>.</p>\
             <ul><li>first item {index}</li><li>second item {index}</li></ul>\
             <img src=\"/img/{index}.png\" alt=\"image {index}\"></article>"
        )
        .unwrap();
    }
    output.push_str("</main></body></html>");
    output
}

fn build_malformed(blocks: usize) -> String {
    let chunk = "<div class=outer><p>one<i>two</b>three</i>\
                 <table><div>foster</div><tr><td>cell<td>next</table>\
                 <ul><li>a<li>b</ul><!-- broken --!>\
                 <p a=1 a=2 onclick=x>text &amp &unknown; <b><div>end";
    let mut output = String::with_capacity(chunk.len() * blocks + 32);
    output.push_str("<!doctype html>");
    for _ in 0..blocks {
        output.push_str(chunk);
    }
    output
}

fn cpu_model() -> String {
    let Ok(info) = std::fs::read_to_string("/proc/cpuinfo") else {
        return "unknown".to_string();
    };
    for line in info.lines() {
        if let Some(value) = line.strip_prefix("model name") {
            if let Some((_, value)) = value.split_once(':') {
                return value.trim().to_string();
            }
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
    // Warm up while choosing a batch size that makes each timed sample
    // long enough to dwarf clock granularity.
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
    let gib = 1024.0 * 1024.0;
    let mib_per_second = |ns: f64| bytes as f64 / (ns / 1e9) / gib;
    println!(
        "{name:<18} {bytes:>9} {:>13.1} {:>13.1} {:>13.1} {:>13.1} {:>12.2}  {}",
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

    let simple = build_page(12);
    let medium = build_page(1024);
    let malformed = build_malformed(24);

    // Validate each workload and its recovery properties before timing.
    let simple_parsed = parse_document(&simple);
    assert!(simple_parsed.is_complete());
    assert!(simple_parsed.errors.is_empty());
    assert_eq!(serialize_document(&simple_parsed.document), simple);
    let medium_parsed = parse_document(&medium);
    assert!(medium_parsed.is_complete());
    assert!(medium_parsed.errors.is_empty());
    let medium_document = medium_parsed.document;
    assert_eq!(serialize_document(&medium_document), medium);
    let malformed_parsed = parse_document(&malformed);
    assert!(malformed_parsed.document.check_invariants().is_ok());
    assert!(!malformed_parsed.errors.is_empty());
    let malformed_error_count =
        malformed_parsed.errors.len() as u64 + malformed_parsed.dropped_errors;
    let tiny_parsed = parse_document(TINY);
    assert!(tiny_parsed.errors.is_empty());

    println!("VANTA phase 1 benchmark (std only)");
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
        "{:<18} {:>9} {:>13} {:>13} {:>13} {:>13} {:>12}  notes",
        "workload", "bytes", "median_ns/op", "mean_ns/op", "min_ns/op", "p95_ns/op", "MiB/s"
    );

    let stats = measure(|| parse_document(black_box(TINY)));
    let note = format!("batch={}", stats.batch);
    report("parse-tiny", TINY.len(), &stats, &note);

    let stats = measure(|| parse_document(black_box(&simple)));
    let note = format!("batch={}", stats.batch);
    report("parse-simple", simple.len(), &stats, &note);

    let stats = measure(|| {
        let result = parse_document(black_box(&malformed));
        black_box(result.errors.len() as u64 + result.dropped_errors)
    });
    let note = format!("batch={} errors={}", stats.batch, malformed_error_count);
    report("parse-malformed", malformed.len(), &stats, &note);

    let stats = measure(|| parse_document(black_box(&medium)));
    let note = format!("batch={}", stats.batch);
    report("parse-medium", medium.len(), &stats, &note);

    let document = &simple_parsed.document;
    let stats = measure(|| serialize_document(black_box(document)));
    let note = format!("batch={}", stats.batch);
    report("serialize-simple", simple.len(), &stats, &note);

    let stats = measure(|| {
        let result = parse_document(black_box(&medium));
        let output = serialize_document(black_box(&result.document));
        black_box(output)
    });
    let note = format!("batch={}", stats.batch);
    report("roundtrip-medium", medium.len(), &stats, &note);

    // Keep the pre-validated medium document alive so its deallocation is not
    // charged to the timed round-trip workload.
    black_box(&medium_document);
}
