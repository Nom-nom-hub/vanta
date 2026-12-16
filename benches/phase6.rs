//! Phase 6 benchmarks: tokenizer/parser throughput, small-script run cost, and
//! event-loop tick cost.
//!
//! Run with `cargo bench --bench phase6`. Reports medians over repeated runs.

use std::hint::black_box;
use std::time::Instant;

use vanta_dom::Document;
use vanta_js::{Runtime, SourceFile, parse_script};

const PARSE_SCRIPT: &str = r#"
function fib(n) {
  if (n < 2) return n;
  return fib(n - 1) + fib(n - 2);
}
function describe(value) {
  var out = [];
  for (var i = 0; i < value.length; i += 1) {
    var item = value[i];
    if (item % 2 === 0) {
      out.push("even:" + item);
    } else {
      out.push("odd:" + item);
    }
  }
  return out.join(", ");
}
var numbers = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
var config = {
  name: "bench",
  retries: 3,
  nested: { enabled: true, values: [1, 2, 3], ratio: 0.5 },
  run: function (limit) {
    var total = 0;
    for (var i = 0; i < limit; i += 1) {
      try {
        if (i % 3 === 0) {
          total += fib(5);
        } else if (i % 3 === 1) {
          total += describe(numbers).length;
        } else {
          total += i * 2;
        }
      } catch (err) {
        total -= 1;
      }
    }
    return total;
  }
};
"#;

const RUN_SCRIPT: &str = r#"
function sumTo(n) {
  var total = 0;
  for (var i = 1; i <= n; i += 1) {
    total += i;
  }
  return total;
}
var values = [];
for (var i = 0; i < 20; i += 1) {
  values.push(sumTo(i));
}
var text = values.join(",");
text.length + values[19];
"#;

const TICK_SCRIPT: &str = r#"
setTimeout(function () { globalThis.tick = 1; }, 0);
Promise.resolve(2).then(function (value) { globalThis.micro = value; });
"#;

fn median(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.total_cmp(b));
    let mid = samples.len() / 2;
    if samples.len() % 2 == 0 {
        (samples[mid - 1] + samples[mid]) / 2.0
    } else {
        samples[mid]
    }
}

fn cpu_model() -> String {
    if let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("model name") {
                if let Some((_, value)) = rest.split_once(':') {
                    return value.trim().to_string();
                }
            }
        }
    }
    "unknown CPU".to_string()
}

fn main() {
    println!("Phase 6 benchmarks");
    println!("machine cpu: {}", cpu_model());
    println!(
        "machine logical cpus: {}",
        std::thread::available_parallelism().map_or(0, |n| n.get())
    );
    println!(
        "build profile: {}",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );

    // 1. Parse throughput.
    let source = SourceFile::new("bench.js", PARSE_SCRIPT);
    let bytes = PARSE_SCRIPT.len() as f64;
    for _ in 0..50 {
        let _ = black_box(parse_script(&source));
    }
    let mut parse_samples = Vec::new();
    let iterations = 500u32;
    for _ in 0..9 {
        let start = Instant::now();
        for _ in 0..iterations {
            let program = parse_script(&source).expect("bench parse script is valid");
            black_box(&program);
        }
        parse_samples.push(start.elapsed().as_secs_f64() * 1e9 / f64::from(iterations));
    }
    let parse_ns = median(parse_samples);
    println!(
        "parse: median {:.1} us/parse, {:.1} MB/s, {:.0} bytes/parse",
        parse_ns / 1000.0,
        (bytes / parse_ns) * 1000.0,
        bytes
    );

    // 2. Run cost of a small script (fresh runtime per sample; runtime creation
    // is excluded by timing only `run_script`).
    let mut doc = Document::new();
    let mut run_samples = Vec::new();
    for _ in 0..31 {
        let mut rt = Runtime::new();
        rt.run_script(&mut doc, RUN_SCRIPT, "bench-run.js")
            .expect("bench run script is valid");
        rt.clear_console();
        let start = Instant::now();
        for _ in 0..200 {
            black_box(
                rt.run_script(&mut doc, RUN_SCRIPT, "bench-run.js")
                    .expect("bench run script is valid"),
            );
        }
        run_samples.push(start.elapsed().as_secs_f64() * 1e9 / 200.0);
    }
    let run_ns = median(run_samples);
    println!(
        "run: median {:.1} us per small script execution",
        run_ns / 1000.0
    );

    // 3. Event-loop tick cost: one macrotask plus one microtask per tick.
    // Script scheduling runs outside the timed region so only the event-loop
    // tick (timer task, microtask checkpoint, promise reaction) is measured.
    let mut tick_samples = Vec::new();
    for _ in 0..31 {
        let mut rt = Runtime::new();
        let mut tick_doc = Document::new();
        for _ in 0..20 {
            rt.run_script(&mut tick_doc, TICK_SCRIPT, "bench-tick.js")
                .expect("bench tick script is valid");
            rt.run_event_loop(&mut tick_doc)
                .expect("bench event loop completes");
        }
        let mut round = Vec::with_capacity(100);
        for _ in 0..100 {
            rt.run_script(&mut tick_doc, TICK_SCRIPT, "bench-tick.js")
                .expect("bench tick script is valid");
            let start = Instant::now();
            rt.run_event_loop(&mut tick_doc)
                .expect("bench event loop completes");
            round.push(start.elapsed().as_secs_f64() * 1e9);
        }
        tick_samples.push(median(round));
    }
    let tick_ns = median(tick_samples);
    println!(
        "event-loop tick: median {:.1} us per event-loop tick (1 timer macrotask + 1 promise microtask)",
        tick_ns / 1000.0
    );
}
