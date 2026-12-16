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


## Phase 5 renderer measured run

- **Git revision:** Phase 5 worktree on local `main` on top of the local Phase
  4 commit `551d8d632e34805632680c7e53918695fbda5f3d` (measured before the
  Phase 5 commit).
- **Date:** 2026-12-16
- **Compiler:** `rustc 1.100.1 (20ddd0171 2026-11-25)` (cargo 1.100.1)
- **Build profile:** `cargo bench` (`bench` profile, optimized, derived from
  release)
- **Machine:** AMD Ryzen 7 3800X 8-Core Processor, 2 logical CPUs exposed to the
  VM; x86_64; Linux; no GPU adapter (`/dev/dri` absent) and no display server.
- **Command:** `cargo bench --bench phase5`
- **Method:** single-threaded `std::time::Instant` harness in
  `benches/phase5.rs` using the public facade and the CPU reference
  rasterizer (`vanta::renderer::Canvas`). Adaptive warmup selects a batch size
  so each timed sample covers at least 10 ms; 15 samples per workload; median
  is reported. Viewport is 1024×768 CSS pixels at 1× scale; the canvas is
  freshly allocated inside each full-paint operation. HTML parse, CSS cascade,
  and style computation are excluded; layout is excluded except in
  `frame-medium`. Fixtures are the Phase 4 tiny/medium generators with an
  added UA block rule and white html/body background. Before timing, the bench
  asserts that the display lists are non-empty and clip-balanced and that
  painting changes pixels. The GPU and window paths are not benchmarked (no
  adapter/display on this VM).
- **Workloads:**
  - `display-list-tiny` / `display-list-medium`: `build_display_list` only
    (42 / 962 commands, 34 / 770 layout boxes).
  - `paint-full-tiny` / `paint-full-medium`: clear 1024×768 canvas plus full
    CPU paint (glyphs 40 / 146, pixels written 519,321 / 1,664,494; the
    medium pixel count includes clearing and overlapping fills).
  - `paint-dirty-tiny-64x32` / `paint-dirty-medium-64x32`: includes one full
    paint plus one `paint_dirty` call with a 64×32 damage rectangle per
    operation, so these are **not** dirty-only costs.
  - `frame-medium`: layout + display-list build + full CPU paint on
    precomputed styles.
  - `paint-damage-only-medium`: `paint_dirty` alone on a canvas already
    seeded with the full frame; 64×32 damage rectangle.
- **Dirty-region comparison:** on the medium page, dirty-only repaint
  (83,698.4 ns median) is about 14.9× lower latency than full CPU paint
  (1,250,238.6 ns median) on the same seeded 1024×768 canvas with a 64×32
  damage rectangle. This is one measured CPU-reference comparison on a shared
  VM; it does not include layout, command-list rebuild, GPU upload, or window
  presentation, and is not a claim about GPU frame cost.

### Measured results (Phase 5, CPU reference rasterizer)

| Workload | HTML bytes | Median ns/op | Mean ns/op | Min ns/op | P95 ns/op | Median MiB/s | Batch | Notes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `display-list-tiny` | 593 | 1,081.0 | 1,128.5 | 1,068.4 | 1,394.4 | 523.18 | 16,384 | 42 commands, 34 boxes |
| `display-list-medium` | 13,837 | 37,823.2 | 41,924.4 | 36,208.8 | 63,405.7 | 348.89 | 512 | 962 commands, 770 boxes |
| `paint-full-tiny` | 593 | 590,039.6 | 590,329.4 | 568,908.3 | 625,326.2 | 0.96 | 32 | 40 glyphs, 519,321 pixels written |
| `paint-full-medium` | 13,837 | 1,250,238.6 | 1,251,724.3 | 1,227,717.2 | 1,290,809.9 | 10.55 | 8 | 146 glyphs, 1,664,494 pixels written |
| `paint-dirty-tiny-64x32` | 593 | 587,162.4 | 588,758.1 | 576,583.3 | 616,727.7 | 0.96 | 32 | includes full paint per op |
| `paint-dirty-medium-64x32` | 13,837 | 1,351,316.2 | 1,351,257.3 | 1,322,014.9 | 1,381,502.4 | 9.77 | 8 | includes full paint per op |
| `frame-medium` | 13,837 | 1,647,346.5 | 1,654,859.9 | 1,639,256.4 | 1,686,831.5 | 8.01 | 8 | layout + display list + full CPU paint |
| `paint-damage-only-medium` | 13,837 | 83,698.4 | 83,689.9 | 83,154.0 | 84,000.5 | 157.66 | 128 | dirty path only, seeded canvas, 64×32 damage |

Caveats and scope limits for this run:

- One run on a shared VM with two logical CPUs; run-to-run noise is
  significant. No speedup or GPU performance claim is made beyond the
  measured dirty-vs-full CPU numbers above.
- The medium page's `paint-full` time includes clearing 1024×768 pixels and
  rasterizing overlapping rectangles and glyphs on the CPU. Glyph rasterization
  is a per-pixel software loop with no caching; the GPU path (unexecuted here)
  uses an atlas and quads.
- The dirty path replays all 962 commands and culls primitives against the
  damaged pixel rectangle; its benefit comes from rasterizing far fewer pixels,
  not fewer commands. The canvas in `paint-damage-only-medium` is reused
  across samples (the same frame is repainted repeatedly).
- No GPU frame timing, upload time, atlas build time, presentation latency,
  idle CPU, or memory measurements exist (no adapter/display on the VM).

## Reproduce

```sh
cargo bench --bench phase1
cargo bench --bench phase3
cargo bench --bench phase4
cargo bench --bench phase5
cargo bench --bench phase6
cargo bench --bench phase7
```

The benchmark prints the CPU model, Rust version, logical CPU count, method,
input sizes, batch sizes, and timing statistics. See ADR-0006 for the
measurement policy.

## Phase 6 JavaScript measured run

- **Git revision:** Phase 6 worktree on local `main` after the pushed Phase 5
  commit `114dc651a81fbb3831db6381146a56ee88e7f127`; final recorded numbers
  from the Phase 6 benchmark run before the local Phase 6 commit.
- **Date:** 2026-12-16
- **Compiler:** `rustc 1.100.1 (20ddd0171 2026-11-25)` (cargo 1.100.1)
- **Build profile:** `cargo bench` (`bench` profile, optimized, derived from
  release)
- **Machine:** AMD Ryzen 7 3800X 8-Core Processor, 2 logical CPUs exposed to
  the VM; x86_64; Linux (shared cloud VM).
- **Command:** `cargo bench --bench phase6`
- **Method:** single-threaded `std::time::Instant` harness in
  `benches/phase6.rs` using only public APIs and `std::hint::black_box`.
  Parse: 9 samples of 500 parses after 50 warm-up parses, median of sample
  means. Run: 31 rounds × 200 executions of the same script on one runtime
  (reusing the document; runtime creation excluded from the timed region),
  median of round means. Event-loop tick: 31 rounds × 100 timed
  `run_event_loop` calls after a setup script scheduled one 0 ms timer and one
  resolved-promise reaction; scheduling script execution is outside the timed
  region; each round’s median is taken and then the median of the 31 round
  medians. Inputs are deterministic synthetic scripts defined in the bench.
- **Workloads and results (this run):**
  - `parse`: 873-byte script (functions, recursion, loops, arrays, objects,
    `try`/`catch`, calls) — **median 53.5 µs/parse, 16.3 MB/s**.
  - `run`: small script (function loop, 20-element array build, join, string
    length) — **median 213.8 µs per execution**.
  - `event-loop tick`: 1 timer macrotask + 1 promise microtask — **median
    0.8 µs per tick**.
- **Noise and scope:** an earlier run of the same build measured 50.2 µs parse
  and 196.8 µs run (about 6–8% run-to-run variation); the final run above is
  reported. The tick benchmark excludes script setup and memory allocation
  of new runtimes. There are no benchmarks for DOM binding operations,
  object allocation, GC (none), startup, memory per object, or comparison
  against other engines. Numbers are a baseline on a shared 2-CPU VM, not a
  cross-machine guarantee.


## Phase 7 networking measured run

- **Git revision:** Phase 7 worktree on local `main` after the pushed Phase 6
  commit `3ad1a01`; numbers from the Phase 7 benchmark run before the Phase 7
  commit.
- **Date:** 2026-12-16
- **Compiler:** `rustc 1.100.1 (20ddd0171 2026-11-25)` (cargo 1.100.1)
- **Build profile:** `cargo bench` (`bench` profile, optimized, derived from
  release); workspace bench build completed in 2m04s (debug dependencies
  cached; includes the facade/renderer compile). Harness-only build time is
  not isolated.
- **Machine:** AMD Ryzen 7 3800X 8-Core Processor, 2 logical CPUs exposed to
  the VM; x86_64; Linux (shared cloud VM).
- **Command:** `cargo bench --bench phase7`
- **Method:** single-threaded `std::time::Instant` harness in
  `benches/phase7.rs` using only public APIs and `std::hint::black_box`.
  Each measurement runs warm-up iterations, then 31 samples/batches and prints
  the median. Request build: `encode_request` with GET, headers and a fixed
  URL. Response parse: `read_response_head` + `read_response_body` over an
  in-memory reader for a Content-Length response and a chunked response.
  Decode: `gunzip` / `zlib_decompress` on a 2564-byte synthetic repetitive
  text payload (76-byte gzip stream, 64-byte zlib stream). Loopback GET: a
  local HTTP/1.1 keep-alive server and one reused connection, sequential
  requests, measured end-to-end through `Client::get` (excluding server
  startup and the first connection).
- **Workloads and results (this run):**
  - Request build: **median 54.3 ns/request**.
  - Response parse (Content-Length): **median 1.93 µs/response**.
  - Response parse (chunked): **median 1.47 µs/response**.
  - gzip decode: **median 9.49 µs/decode** for 76 → 2564 bytes
    (**270.1 MB/s** output).
  - deflate (zlib) decode: **median 10.69 µs/decode** for 64 → 2564 bytes
    (**239.8 MB/s** output).
  - Loopback HTTP GET (keep-alive, reused connection):
    **median 22.32 µs/request**.
- **Noise and scope:** one run is reported; run-to-run variance was not
  quantified for this phase. The loopback benchmark includes the local test
  server thread and OS socket round-trip on a shared 2-CPU VM, not a kernel
  bypass; its absolute number is a local baseline, not a network guarantee.
  Not benchmarked: TLS handshake/session cost, DNS latency, gzip decompression
  of large/random payloads, cache lookup/eviction, cookie matching at scale,
  page-loader end-to-end time, per-connection memory, startup cost, or binary
  size.


## Phase 8 browser shell measurements (2026-12-16)

Run on the same build VM: AMD Ryzen 7 3800X, 2 logical CPUs, Rust 1.100.1,
optimized bench profile. Harness: `benches/phase8.rs` (standard library only).
Command: `cargo bench --bench phase8` (workspace bench build took 2m23s from a
warm debug dependency cache). All measurements use the **headless CPU path**
and synthetic local loopback serving; no window, display, or GPU adapter was
available. Each figure is the median of the harness samples in one run; run-to
-run variance was not quantified.

| Workload | Median |
|---|---|
| Startup to first full frame: create blank-tab session (in-memory SQLite profile), lay out/compose chrome, CPU-paint 1024×768, take frame | **1.302 ms** |
| Navigation to first layout: loopback HTTP fetch + HTML parse + inline `<style>` CSS + JS + style/layout/display-list (no full-window paint counted) | **4.559 ms** |
| Repaint: full window 1024×768 (compose + CPU raster) | **2.298 ms** |
| Repaint: dirty address field (one damage rectangle) | **0.069 ms** |
| Repaint: dirty page viewport (one damage rectangle after scroll) | **2.327 ms** |

Observations:

- Startup work measured here is headless session/SQLite-in-memory and CPU
  chrome paint only. It excludes winit window creation, GPU surface/adapter
  init, and any OS window mapping; those paths were not run here.
- Navigation time includes local loopback HTTP, parsing, CSS/JS/layout and
  document assembly, but not waiting on a real network, DNS, TLS, process
  startup, or GPU presentation.
- Dirty address-field repaint is much cheaper than full repaint because its
  damage is confined to a small chrome rect. Dirty page-viewport repaint is
  nearly as expensive as full-window repaint because the page viewport covers
  almost the whole window and CPU dirty painting clips/replays page commands.
- GPU presentation currently repaints the whole composed display list on any
  damage, so these partial-paint numbers do **not** apply to the GPU path.
- Not measured: real window startup, idle CPU, memory per tab/process, real
  disk profile open/write latency, GPU frame time, compile time/binary size
  delta from bundled SQLite, or navigation over a real network.

## Phase 9 headless real-page measurements (2026-12-16)

Measured on the shared VM with `vanta-headless` (release build, 1024×768 CPU
rasterizer, TLS verification on). Times are wall-clock load+render from the
tool's summary output; no retry/median was computed, so treat them as one-run
observations, not benchmarks. Full output paths and console/error details are
in `docs/COMPATIBILITY_PHASE9.md`.

| URL | Result | ms | Layout nodes | Errors |
| --- | --- | ---: | ---: | ---: |
| https://example.com/ | HTTP 200, PNG written | 675.132 | 16 | 1 |
| https://en.wikipedia.org/wiki/Web_browser | HTTP 200, PNG written | 9560.717 | 19459 | 2 |
| https://www.rust-lang.org/ | HTTP 200, PNG written | 733.400 | 639 | 3 |
| https://developer.mozilla.org/en-US/ | HTTP 200, PNG written | 592.365 | 1987 | 1 (CSP) |
| https://news.ycombinator.com/ | HTTP 200, PNG written | 1182.593 | 1201 | 1 |
| https://www.bbc.com/news | HTTP 200, PNG written | 3785.669 | 1729 | 48 |
| https://www.gnu.org/software/ | HTTP 200, PNG written | 662.673 | 1417 | 0 |

All seven PNG files were 1024×768 and reported 3,146,804 bytes by
`wc -c`. This measures reachability and crash-free headless rendering of real
pages under the TLS-verifying stack; it is not a compatibility score. No new
benchmark claims are made for the Phase 9 policy layer.


## Phase 10 asset benchmarks (2026-12-16)

Command: `cargo bench --bench phase10` (release profile, same build VM,
2 logical CPUs). Each figure is the median of 15 samples; decode figures are
microseconds per image, paint figures are milliseconds per 512×512 frame.
Fixtures are in `tests/fixtures/` (PNG 4×4, JPEG 1×1, GIF 1×1, SVG 16×16,
tiny TTF).

| Workload | Median |
| --- | ---: |
| Decode PNG 4×4 | **3.14 µs/image** |
| Decode baseline JPEG 1×1 | **0.91 µs/image** |
| Decode GIF 1×1 | **0.25 µs/image** |
| Decode SVG 16×16 | **5.79 µs/image** |
| Paint decoded 64×64 image scaled to 256×256 on 512×512 | **0.2536 ms/frame** |
| Paint built-in text (225 chars) on 512×512 | **0.1956 ms/frame** |
| Paint web-font text (64 glyphs) on 512×512 | **0.4677 ms/frame** |

These are small-fixture microbenchmarks; they do not measure large-photo
decode, complex SVG, shaping, or real-page paint. No before/after speedup
claim is made for Phase 10.

## Phase 10 real-site headless observations (2026-12-16)

Release `vanta-headless`, 1024×768 CPU rasterizer, TLS verification on. Full
table and caveats are in `docs/COMPATIBILITY_PHASE10.md`; Phase 9 numbers are
from `docs/COMPATIBILITY_PHASE9.md` and are not a controlled comparison.

| Site | Phase 9 ms | Phase 10 ms | Images | Fonts | Errors (9 → 10) |
| --- | ---: | ---: | ---: | ---: | --- |
| example.com | 675.132 | 74.435 | 0 | 0 | 1 → 1 |
| Wikipedia Rust article | 9,560.717 | 882.169 | 26 | 0 | 2 → 2 |
| rust-lang.org | 733.400 | 2,362.484 | 9 | 45 | 3 → 3 |
| MDN home | 592.365 | 153.448 | 1 | 0 | 1 → 14 |
| Hacker News | 1,182.593 | 3,825.635 | 2 | 0 | 1 → 1 |
| BBC News | 3,785.669 | 2,825.957 | 1 | 0 | 48 → 71 |
| GNU free-sw | 662.673 | 275.433 | 5 | 0 | 0 → 0 |


## Phase 11 headless chrome observations (2026-12-16)

Release `vanta-headless`, 1024×768 CPU rasterizer, TLS verification on. Times
are one-run wall-clock load+render observations from the tool's summary, not
benchmarks; no before/after speedup claim is made and no Phase 11 benchmark
harness was added.

| Screenshot | URL | Outcome | Elapsed ms | Images | Web fonts | Page errors |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| `plain-example.png` | https://example.com/ | ok | 78.842 | 0 | 0 | 1 |
| `plain-gnu.png` | https://www.gnu.org/software/ | ok | 417.638 | 6 | 0 | 0 |
| `plain-hacker-news.png` | https://news.ycombinator.com/ | ok | 567.817 | 2 | 0 | 1 |
| `webfont-rust-lang.png` | https://www.rust-lang.org/ | ok | 1,069.564 | 9 | 45 | 3 |
| `error-page.png` | http://127.0.0.1:1/ | error (connect refused) | 34.113 | — | — | 0 |
| `loading-state.png` | local 4 s-delay HTTP server | loading | 30.915 | — | — | 0 |

All six PNGs are 1024×768 RGBA8 and 3,146,804 bytes each (the first-party PNG
encoder still writes stored DEFLATE blocks); all report
`embedded_default_fonts: ready`. Chrome rendering uses the embedded Space
Grotesk/JetBrains Mono faces through the same CPU text path. The winit/GPU
window and GPU font-atlas paths were not executed on this VM, so no window
frame rate or GPU paint number is measured.
