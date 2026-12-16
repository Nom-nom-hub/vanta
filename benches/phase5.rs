use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

use vanta::html::parse_document;
use vanta::layout::{SimpleFontMetrics, Size, layout_document};
use vanta::renderer::{Canvas, DisplayList, ImageStore, ImageTable, build_display_list};
use vanta::style::{
    Color, MatchContext, MediaContext, Origin, compute_styles, default_user_agent_stylesheet,
    parse_stylesheet as parse_style_stylesheet,
};

const SAMPLE_COUNT: usize = 15;
const MIN_SAMPLE_TIME: Duration = Duration::from_millis(10);
const MAX_BATCH: u64 = 1 << 24;
const VIEWPORT: Size = Size {
    width: 1024.0,
    height: 768.0,
};
const CANVAS_WIDTH: u32 = 1024;
const CANVAS_HEIGHT: u32 = 768;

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
         html, body { display: block; margin: 0; padding: 0; background-color: #ffffff; }\n",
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
        "{name:<28} {bytes:>9} {:>13.1} {:>13.1} {:>13.1} {:>13.1} {:>12.2}  {}",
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
    let ua = default_user_agent_stylesheet();
    let sheet_medium = parse_style_stylesheet(&css_medium, Origin::Author);
    let sheet_tiny = parse_style_stylesheet(&build_css(8), Origin::Author);
    assert!(sheet_medium.diagnostics.is_empty());
    assert!(sheet_tiny.diagnostics.is_empty());
    let media = MediaContext::default();
    let context = MatchContext::new();
    let styles_medium = compute_styles(
        &medium.document,
        &[ua.clone(), sheet_medium],
        &media,
        &context,
    )
    .unwrap();
    let styles_tiny = compute_styles(&tiny.document, &[ua, sheet_tiny], &media, &context).unwrap();
    let metrics = SimpleFontMetrics::new();
    let tree_medium =
        layout_document(&medium.document, &styles_medium, VIEWPORT, &metrics).unwrap();
    let tree_tiny = layout_document(&tiny.document, &styles_tiny, VIEWPORT, &metrics).unwrap();
    let images = ImageStore::new();
    let table = ImageTable::new();
    let list_medium = build_display_list(&tree_medium, &table);
    let list_tiny = build_display_list(&tree_tiny, &table);
    assert!(list_medium.clips_balanced());
    assert!(list_tiny.clips_balanced());
    assert!(!list_medium.commands.is_empty());
    assert!(!list_tiny.commands.is_empty());

    // Smoke-check the CPU rasterizer before timing: the pages must paint
    // non-background pixels.
    let mut canvas =
        Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT, Color::rgba(255, 255, 255, 1.0)).unwrap();
    let smoke_stats = canvas.paint(&list_medium, &images);
    assert!(smoke_stats.pixels_written > 0);
    assert!(
        canvas
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| *pixel != [255, 255, 255, 255]),
        "medium page must contain painted pixels"
    );
    let mut tiny_canvas =
        Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT, Color::rgba(255, 255, 255, 1.0)).unwrap();
    let tiny_stats = tiny_canvas.paint(&list_tiny, &images);
    assert!(tiny_stats.pixels_written > 0);

    println!("VANTA phase 5 renderer benchmark (CPU reference rasterizer, std only)");
    println!("cpu: {}", cpu_model());
    println!("rustc: {}", rustc_version());
    println!(
        "logical_cpus: {}",
        std::thread::available_parallelism().map_or(1, |count| count.get())
    );
    println!(
        "method: single thread, {} samples per workload, warmup batch >= {} ms, median; viewport {}x{} CSS px, 1x scale, full repaint unless noted",
        SAMPLE_COUNT,
        MIN_SAMPLE_TIME.as_millis(),
        VIEWPORT.width as u32,
        VIEWPORT.height as u32
    );
    println!(
        "{:<28} {:>9} {:>13} {:>13} {:>13} {:>13} {:>12}  notes",
        "workload", "html_bytes", "median_ns/op", "mean_ns/op", "min_ns/op", "p95_ns/op", "MiB/s"
    );

    let stats = measure(|| build_display_list(black_box(&tree_tiny), &table));
    report(
        "display-list-tiny",
        html_tiny.len(),
        &stats,
        &format!(
            "batch={} commands={} boxes={}",
            stats.batch,
            list_tiny.commands.len(),
            tree_tiny.boxes.len()
        ),
    );
    let stats = measure(|| build_display_list(black_box(&tree_medium), &table));
    report(
        "display-list-medium",
        html_medium.len(),
        &stats,
        &format!(
            "batch={} commands={} boxes={}",
            stats.batch,
            list_medium.commands.len(),
            tree_medium.boxes.len()
        ),
    );

    let stats = measure(|| {
        let mut canvas =
            Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT, Color::rgba(255, 255, 255, 1.0)).unwrap();
        canvas.paint(black_box(&list_tiny), &images)
    });
    report(
        "paint-full-tiny",
        html_tiny.len(),
        &stats,
        &format!(
            "batch={} commands={} glyphs={} pixels_written={}",
            stats.batch,
            list_tiny.commands.len(),
            tiny_stats.glyphs,
            tiny_stats.pixels_written
        ),
    );
    let stats = measure(|| {
        let mut canvas =
            Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT, Color::rgba(255, 255, 255, 1.0)).unwrap();
        canvas.paint(black_box(&list_medium), &images)
    });
    report(
        "paint-full-medium",
        html_medium.len(),
        &stats,
        &format!(
            "batch={} commands={} glyphs={} pixels_written={}",
            stats.batch,
            list_medium.commands.len(),
            smoke_stats.glyphs,
            smoke_stats.pixels_written
        ),
    );

    let damage_tiny = [vanta::layout::Rect::new(0.0, 0.0, 64.0, 32.0)];
    let stats = measure(|| {
        let mut local =
            Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT, Color::rgba(255, 255, 255, 1.0)).unwrap();
        local.paint(&list_tiny, &images);
        local.paint_dirty(black_box(&list_tiny), &images, &damage_tiny)
    });
    report(
        "paint-dirty-tiny-64x32",
        html_tiny.len(),
        &stats,
        &format!(
            "batch={} damage=64x32 (includes one full paint per op)",
            stats.batch
        ),
    );

    let damage_medium = [vanta::layout::Rect::new(0.0, 0.0, 64.0, 32.0)];
    let stats = measure(|| {
        let mut local =
            Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT, Color::rgba(255, 255, 255, 1.0)).unwrap();
        local.paint(&list_medium, &images);
        local.paint_dirty(black_box(&list_medium), &images, &damage_medium)
    });
    report(
        "paint-dirty-medium-64x32",
        html_medium.len(),
        &stats,
        &format!(
            "batch={} damage=64x32 (includes one full paint per op)",
            stats.batch
        ),
    );

    let stats = measure(|| {
        let tree = layout_document(
            black_box(&medium.document),
            &styles_medium,
            VIEWPORT,
            &metrics,
        )
        .unwrap();
        let list = build_display_list(&tree, &table);
        let mut canvas =
            Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT, Color::rgba(255, 255, 255, 1.0)).unwrap();
        canvas.paint(&list, &images);
        (tree.boxes.len(), list.commands.len())
    });
    report(
        "frame-medium",
        html_medium.len(),
        &stats,
        &format!(
            "batch={} layout + display list + full paint; styles precomputed",
            stats.batch
        ),
    );

    // Measure the dirty path alone (canvas already holds the full frame) so
    // the dirty cost is not mixed with the full paint used to seed it.
    let mut seeded =
        Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT, Color::rgba(255, 255, 255, 1.0)).unwrap();
    seeded.paint(&list_medium, &images);
    let stats = measure(|| seeded.paint_dirty(black_box(&list_medium), &images, &damage_medium));
    report(
        "paint-damage-only-medium",
        html_medium.len(),
        &stats,
        &format!(
            "batch={} dirty path only on a seeded canvas, 64x32 damage",
            stats.batch
        ),
    );

    black_box(&tree_medium);
    black_box(&tree_tiny);
    black_box(&list_medium);
    black_box(&list_tiny);
    let _: Option<DisplayList> = None;
}
