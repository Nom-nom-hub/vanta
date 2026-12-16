# Performance Measurement

Status date: 2026-12-16. This file records measured Phase 1 baseline results.
No speedup claim is made; this is an initial measurement on one shared cloud
VM. Numbers must not be extrapolated to other hardware.

## Recorded run

- **Git revision:** `3c22444f61d3a911fcdc1d0109851d02ebed8fc4`
- **Date:** 2026-12-16
- **Compiler:** `rustc 1.100.1 (20ddd0171 2026-11-25)` (cargo 1.100.1)
- **Build profile:** `cargo bench` (`bench` profile, optimized, derived from
  release; no debug assertions in benchmark code)
- **Machine:** AMD Ryzen 7 3800X 8-Core Processor, 2 logical CPUs exposed to the
  VM (1 thread per core, 2 cores), x86_64; Linux 7.0.0-38-generic; Ubuntu
  24.04.5 LTS
- **Command:** `cargo bench --bench phase1`
- **Method:** single-threaded `std::time::Instant` harness in
  `benches/phase1.rs` using only public APIs and `std::hint::black_box`.
  Adaptive warmup selects a batch size so each timed sample covers at least
  10 ms of work; 15 timed samples per workload; throughput is computed from
  the median latency and input bytes. `min`/`p95` are order statistics of the
  15 samples. Inputs are generated deterministically in the benchmark and
  validated (completeness, error behavior, and exact round trip for the
  corpus) before timing.

## Inputs

| Workload | Input size | Description |
| --- | ---: | --- |
| `parse-tiny` | 33 B | `<!doctype html><p>Hello VANTA</p>` |
| `parse-simple` | 3,221 B | Full page with doctype, head/title, main, 12 `article` cards (headings, paragraphs, links with `&amp;`, lists, images). |
| `parse-malformed` | 4,359 B | 24 repeats of malformed markup (duplicate attributes, misnested formatting, foster-parented table content, comments, unknown entities, unclosed tags). Produces 263 diagnostics (256 retained, 7 dropped at the default cap). |
| `parse-medium` | 275,001 B | Same page generator with 1,024 `article` cards. |
| `serialize-simple` | 3,221 B | Pre-parsed simple page serialized once per operation; parse time and DOM drop are outside the timed operation. |
| `roundtrip-medium` | 275,001 B | Parse medium page, serialize it, and drop the temporary document/string inside the timed operation. |

## Measured results

| Workload | Bytes | Median ns/op | Mean ns/op | Min ns/op | P95 ns/op | Median MiB/s | Batch |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `parse-tiny` | 33 | 1,387.5 | 1,393.0 | 1,375.1 | 1,434.9 | 22.68 | 8,192 |
| `parse-simple` | 3,221 | 103,823.3 | 104,566.4 | 103,587.8 | 112,361.8 | 29.59 | 128 |
| `parse-malformed` | 4,359 | 352,647.5 | 356,847.0 | 351,832.8 | 387,714.4 | 11.79 | 32 |
| `parse-medium` | 275,001 | 9,326,118.5 | 9,276,947.1 | 8,937,177.5 | 9,619,988.5 | 28.12 | 2 |
| `serialize-simple` | 3,221 | 8,992.9 | 8,883.9 | 8,460.9 | 9,033.2 | 341.58 | 2,048 |
| `roundtrip-medium` | 275,001 | 8,616,527.5 | 8,616,289.8 | 8,488,407.5 | 8,759,177.5 | 30.44 | 2 |

## Observations and caveats

- **Malformed input is slower per byte** than well-formed input in this corpus
  (11.79 MiB/s vs 28–30 MiB/s median throughput), consistent with recovery
  work and 263 diagnostic records; this is an observation from one corpus, not
  a general claim.
- **Round-trip medium** was slightly faster than `parse-medium` alone in this
  run. The difference is within the noise spread of a shared VM; do not treat
  it as an effect of serialization.
- **Run-to-run noise is significant.** An earlier exploratory run of an
  equivalent tree on the same VM measured `parse-simple` at about 163 µs
  median versus 104 µs here. Small differences between runs, or between
  machine states, are not reliable evidence of a change. Repeated runs are
  required before claiming an optimization.
- **Scope limits:** parse timings include tokenizer, tree builder, DOM
  allocation, and dropping the result; there is no tokenizer-only benchmark.
  Serialization timings measure string construction; allocation counts, peak
  memory, startup time, and idle CPU are not measured yet. Inputs are
  synthetic and deterministic; real-world corpora and malformed-fuzz corpora
  are later work.
- **No optimization claim:** this is the first recorded baseline. Any future
  optimization must be measured against the same harness and corpus, with
  before/after numbers and noise context, before it is called an improvement.

## Reproduce

```sh
cargo bench --bench phase1
```

The benchmark prints the CPU model, Rust version, logical CPU count, method,
input sizes, batch sizes, and timing statistics. See ADR-0006 for the
measurement policy.
