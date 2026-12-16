# Performance Measurement

Status date: 2026-12-16. This file records measured baseline results for the
Phase 2 HTML/DOM worktree (document-tagged 8-byte `NodeId`), the Phase 3
CSS/style worktree, and the Phase 4 layout worktree. No speedup claim is made; these are measurements on one
shared cloud VM. Numbers must not be extrapolated to other hardware.

## Recorded Phase 2 run

- **Git revision:** Phase 2 worktree based on `b01299c` (uncommitted changes at
  run time; `NodeId` packed into `NonZeroU64`)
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

Phase 2 run (document-tagged 8-byte `NodeId`):

| Workload | Bytes | Median ns/op | Mean ns/op | Min ns/op | P95 ns/op | Median MiB/s | Batch |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `parse-tiny` | 33 | 1,606.7 | 1,615.6 | 1,572.3 | 1,734.8 | 19.59 | 8,192 |
| `parse-simple` | 3,221 | 117,836.4 | 149,588.1 | 108,835.4 | 223,692.2 | 26.07 | 128 |
| `parse-malformed` | 4,359 | 382,026.3 | 382,784.4 | 379,575.0 | 391,878.2 | 10.88 | 32 |
| `parse-medium` | 275,001 | 9,549,393.5 | 9,619,762.4 | 9,269,783.0 | 9,995,403.5 | 27.46 | 2 |
| `serialize-simple` | 3,221 | 10,898.2 | 11,131.3 | 10,485.1 | 13,145.9 | 281.86 | 1,024 |
| `roundtrip-medium` | 275,001 | 9,951,209.0 | 10,000,400.1 | 9,724,508.0 | 10,357,799.0 | 26.35 | 1 |

For comparison, the Phase 1 baseline (revision `3c22444`, 4-byte
`NodeId`) recorded `parse-simple` median 103,823.3 ns/op, `parse-medium`
9,326,118.5 ns/op, and `roundtrip-medium` 8,616,527.5 ns/op. The Phase 2 run
is slower on those workloads, consistent with larger node links, but this was
one run on a shared VM with significant noise; it is not a controlled
before/after optimization measurement and no performance claim is made.

## Observations and caveats

- **Malformed input is slower per byte** than well-formed input in this corpus
  (10.88 MiB/s vs 26–27 MiB/s median throughput), consistent with recovery
  work and 263 diagnostic records; this is an observation from one corpus, not
  a general claim.
- **Run-to-run noise is significant.** An earlier exploratory run of an
  equivalent tree on the same VM measured `parse-simple` at about 163 µs
  median versus 118 µs here. Small differences between runs, or between
  machine states, are not reliable evidence of a change. Repeated runs are
  required before claiming an optimization.
- **Node handle size:** `NodeId` grew from 4 to 8 bytes and optional tree
  links from 4 to 8 bytes to carry a document owner id (ADR-0010). This is a
  deliberate correctness trade for rejecting cross-document handles.
- **Scope limits:** parse timings include tokenizer, tree builder, DOM
  allocation, and dropping the result; there is no tokenizer-only benchmark.
  Serialization timings measure string construction; allocation counts, peak
  memory, startup time, and idle CPU are not measured yet. Inputs are
  synthetic and deterministic; real-world corpora and malformed-fuzz corpora
  are later work.
- **No optimization claim:** any future optimization must be measured against
  the same harness and corpus, with before/after numbers and noise context,
  before it is called an improvement.

## Phase 3 CSS/style measured run

- **Git revision:** Phase 3 worktree on local `main` after the pushed Phase 2
  commit `c33bd773128e0df6a31c903492ab9f40eaa8da44`; these are the final
  recorded numbers from the Phase 3 benchmark run before the local Phase 3
  commit.
- **Date:** 2026-12-16
- **Compiler:** `rustc 1.100.1 (20ddd0171 2026-11-25)` (cargo 1.100.1)
- **Build profile:** `cargo bench` (`bench` profile, optimized, derived from
  release)
- **Machine:** AMD Ryzen 7 3800X 8-Core Processor, 2 logical CPUs exposed to the
  VM; x86_64; Linux 7.0.0-38-generic; Ubuntu 24.04.5 LTS
- **Command:** `cargo bench --bench phase3`
- **Method:** single-threaded `std::time::Instant` harness in
  `benches/phase3.rs` using only public APIs and `std::hint::black_box`.
  Adaptive warmup selects a batch size so each timed sample covers at least
  10 ms; 15 timed samples per workload; throughput uses median latency and
  input bytes. Inputs are deterministic synthetic CSS/DOM fixtures generated
  in the benchmark and checked with assertions before timing.
- **Workloads:**
  - `tokenize-tiny`: 70 B tiny stylesheet.
  - `tokenize-medium`: 38,051 B generated stylesheet, 15,444 tokens (batch=32).
  - `tokenize-malformed`: 6,510 B malformed stylesheet with recovery cases.
  - `parse-syntax-medium`: CSS Syntax tokenizer + parser over the 38,051 B
    stylesheet (`vanta_css::parse_stylesheet`), including result allocation and
    drop.
  - `parse-syntax-malformed`: syntax parse over the 6,510 B malformed input.
  - `parse-style-medium`: `vanta_style::parse_stylesheet` over the 38,051 B
    stylesheet (syntax parse, selector parsing, media/at-rule handling,
    shorthand expansion, property value parsing).
  - `style-tiny`: style computation on a 593 B stylesheet and 19 connected
    elements (8 generated rules plus implied `html`/`head`/`body`).
  - `style-medium`: style computation on a 13,837 B stylesheet and 387
    connected elements (192 cards with child spans plus document elements).
  - `style-inline-only`: style computation with an empty sheet on a 4-element
    document carrying an inline `style` attribute.

### Measured results (Phase 3)

| Workload | Bytes | Median ns/op | Mean ns/op | Min ns/op | P95 ns/op | Median MiB/s | Batch | Notes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `tokenize-tiny` | 70 | 968.3 | 980.4 | 948.9 | 1,072.5 | 68.94 | 16,384 | |
| `tokenize-medium` | 38,051 | 609,484.3 | 613,088.0 | 600,931.1 | 648,284.0 | 59.54 | 32 | 15,444 tokens |
| `tokenize-malformed` | 6,510 | 106,142.1 | 107,387.4 | 104,651.3 | 115,023.0 | 58.49 | 128 | |
| `parse-syntax-medium` | 38,051 | 1,619,435.2 | 1,642,102.7 | 1,510,296.2 | 1,924,645.4 | 22.41 | 8 | |
| `parse-syntax-malformed` | 6,510 | 315,839.0 | 395,736.2 | 302,231.2 | 770,700.0 | 19.66 | 32 | |
| `parse-style-medium` | 38,051 | 2,484,289.6 | 2,491,736.5 | 2,386,465.8 | 2,589,137.2 | 14.61 | 8 | |
| `style-tiny` | 593 | 13,684.3 | 14,334.5 | 13,339.6 | 20,378.3 | 41.33 | 1,024 | 19 elements |
| `style-medium` | 13,837 | 1,742,036.5 | 1,763,301.1 | 1,712,727.8 | 2,059,014.4 | 7.58 | 8 | 387 elements |
| `style-inline-only` | 80 | 3,162.7 | 3,561.8 | 3,105.4 | 5,513.4 | 24.12 | 4,096 | |

Caveats and scope limits for this run:

- These are one-run baseline numbers on a shared VM with two logical CPUs.
  Run-to-run noise is significant; no speedup or comparison claim is made.
- Style computation currently re-matches all rules against each connected
  element and recomputes all styles from scratch. `style-medium` timing
  includes that full scan; no invalidation cache or optimization is claimed.
- Parse timings include allocation and dropping of result structures.
  Memory/allocation counters, startup time, and idle CPU are not measured.
- Inputs are synthetic and deterministic; real-world CSS/DOM corpora are not
  benchmarked yet.
- Any future optimizer must use the same harness and corpus with before/after
  measurements recorded here before it is called an improvement.

## Phase 4 layout measured run

- **Git revision:** Phase 4 worktree on local `main` on top of the local Phase
  3 commit `feabd395a1b0e01895045239dc8f38c7a0288795` (measured before the
  Phase 4 commit).
- **Date:** 2026-12-16
- **Compiler:** `rustc 1.100.1 (20ddd0171 2026-11-25)` (cargo 1.100.1)
- **Build profile:** `cargo bench` (`bench` profile, optimized, derived from
  release)
- **Machine:** AMD Ryzen 7 3800X 8-Core Processor, 2 logical CPUs exposed to the
  VM; x86_64; Linux 7.0.0-38-generic; Ubuntu 24.04.5 LTS
- **Command:** `cargo bench --bench phase4`
- **Method:** single-threaded `std::time::Instant` harness in
  `benches/phase4.rs` using the public facade and
  `vanta::layout::SimpleFontMetrics`; layout only on precomputed style trees
  (HTML parse + style computation are excluded). Adaptive warmup selects a
  batch size so each timed sample covers at least 10 ms; 15 samples per
  workload; throughput uses median latency and HTML fixture bytes. Fixtures
  are the same synthetic generators as `benches/phase3.rs`, at a fixed
  1024x768 viewport.
- **Workloads:**
  - `layout-tiny`: 593 B generated HTML, 19 elements, 8 cards plus document
    elements; 36 layout boxes.
  - `layout-medium`: 13,837 B generated HTML, 387 elements, 192 cards with
    inline label spans; 772 layout boxes (including anonymous wrappers and
    text boxes).
  - `layout-inline-only`: 80 B document with one inline-styled element and
    document elements; 5 layout boxes.

### Measured results (Phase 4)

| Workload | Bytes | Median ns/op | Mean ns/op | Min ns/op | P95 ns/op | Median MiB/s | Batch | Notes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `layout-tiny` | 593 | 19,850.2 | 19,828.9 | 19,672.0 | 19,937.2 | 28.49 | 256 | 19 elements, 36 boxes |
| `layout-medium` | 13,837 | 406,544.1 | 406,953.6 | 401,518.8 | 411,147.6 | 32.46 | 32 | 387 elements, 772 boxes |
| `layout-inline-only` | 80 | 2,303.1 | 2,318.7 | 2,287.8 | 2,437.9 | 33.13 | 4,096 | 4 elements, 5 boxes |

Caveats and scope limits for this run:

- These are one-run baseline numbers on a shared VM with two logical CPUs;
  run-to-run noise is significant and no speedup or comparison claim is made.
- Layout recomputes the whole box tree and geometry on every call. No
  incremental relayout, layout cache, or allocation accounting exists yet.
- Inputs are synthetic and deterministic. Grid and sticky fallbacks are not
  separately benchmarked; real-world pages and WPT/reftest suites are not
  benchmarked.

## Reproduce

```sh
cargo bench --bench phase1
cargo bench --bench phase3
cargo bench --bench phase4
```

The benchmark prints the CPU model, Rust version, logical CPU count, method,
input sizes, batch sizes, and timing statistics. See ADR-0006 for the
measurement policy.
