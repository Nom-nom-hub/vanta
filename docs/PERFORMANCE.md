# Performance Measurement

Status date: 2026-12-16. This file records measured baseline results for the
Phase 2 worktree (document-tagged 8-byte `NodeId`). No speedup claim is made;
this is a measurement on one shared cloud VM. Numbers must not be extrapolated
to other hardware.

## Recorded run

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

## Reproduce

```sh
cargo bench --bench phase1
```

The benchmark prints the CPU model, Rust version, logical CPU count, method,
input sizes, batch sizes, and timing statistics. See ADR-0006 for the
measurement policy.
