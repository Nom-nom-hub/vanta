# ADR-0006: Performance Measurement Method

- **Status:** Accepted (Phase 1)
- **Date:** 2026-12-16
- **Deciders:** VANTA engineering

## Context

VANTA's primary objectives include low memory use, fast startup, fast HTML
parsing and DOM construction, efficient style/layout/rendering, and low idle
CPU. The owner states: "Performance must be measured, not assumed" and "Every
optimization must have benchmark evidence." Phase 1 needs a reproducible way
to measure tokenization, parsing, DOM construction, and serialization without
adding a benchmarking dependency before the project needs one.

## Constraints

- Phase 1 dependency policy is std-only (ADR-0005).
- Results must be reproducible enough to detect meaningful regressions.
- Benchmarks must measure real public behavior and avoid synthetic shortcuts
  that do not reflect real HTML.
- No hardcoded rendering or parsing results; benchmark inputs are real input
  data.
- No security tradeoff for benchmark speed (for example, disabling limits by
  default).
- Measurements must record environment and corpus details so numbers are
  comparable over time.

## Options Considered

### Option A: Criterion.rs

Use the widely used statistical benchmarking crate.

- **Pros:** Mature statistics (confidence intervals, outlier detection),
  HTML reports, regression detection, familiar ecosystem.
- **Cons:** Adds a sizeable dependency tree and compile time in Phase 1; its
  statistics are still wall-clock based; it does not report allocation counts
  or instruction counts by itself. It conflicts with the Phase 1 zero-dependency
  goal unless justified, and the project has no baseline yet that requires its
  advanced analysis.

### Option B: Custom `std::time` harness (`harness = false`)

Write a small in-repo benchmark binary using `std::time::Instant`, explicit
warmup, fixed repetition counts, and percentile reporting.

- **Pros:** Zero dependencies; transparent methodology; fast compile; easy to
  tailor to parse/serialize/diagnostic phases; outputs median, mean, p95, and
  throughput; results can be pasted into `docs/PERFORMANCE.md`.
- **Cons:** Wall-clock noise from scheduling, frequency scaling, and shared
  machines; no built-in statistical significance tests; the harness itself
  must be reviewed for fairness.

### Option C: Instruction-count benchmarking (for example, callgrind/iai)

Measure deterministic instruction counts instead of time.

- **Pros:** Very low noise; useful for micro-regressions.
- **Cons:** Requires external tools not present in the Phase 1 environment;
  instruction counts do not translate directly to wall-clock latency,
  throughput, startup, or memory; setup cost is high.

## Decision

Use **Option B** for Phase 1, with the option to add Criterion or
instruction-count tooling later when a concrete measurement question needs
it.

### Harness requirements

- Benchmarks live in `benches/` at the workspace root, are built in release
  mode (`cargo bench`), and use only public APIs of the facade/workspace crates.
- Each benchmark has an adaptive warmup batch (at least 10 ms of work) and 15
  timed samples by default. Inputs are prepared before timing starts where
  possible. The harness prints each workload's batch size.
- Timing starts before the measured operation and ends after its result is
  consumed. Results are black-boxed (for example, via `std::hint::black_box`)
  so the compiler cannot remove the work without an observable effect.
- Each benchmark reports:
  - case name, input size in bytes, and recovery notes (error count for the
    malformed workload),
  - median, mean, minimum, and p95 latency in nanoseconds per operation,
  - throughput in MiB/s based on input bytes processed per operation,
  - batch size chosen by warmup.
- The benchmark must fail loudly (nonzero exit) if a case cannot run; it must
  not silently skip cases.

### Measurement discipline

1. Record the machine description (CPU/architecture, OS/kernel), Rust
   compiler version, build profile, and date alongside results in
   `docs/PERFORMANCE.md`.
2. Measure a baseline before changing parser code for speed. Keep before/after
   numbers for every optimization claim.
3. Change one variable at a time; do not combine an optimization with an
   unrelated refactor in a performance claim.
4. Run the same benchmark binary and corpus for before/after comparisons.
   Note run-to-run variance (for example, the spread across repeated runs).
   Do not claim a speedup smaller than the observed noise.
5. Separate phases where practical: tokenizer only, full parse (document
   construction), and serialization. Also track peak allocation proxies or
   node/byte counts when relevant; do not infer memory use from speed.
6. Benchmark under default safe options. A separate case may measure tighter
   limits, but limits are never disabled to make a number look better.
7. Corpus inputs are generated deterministically in `benches/phase1.rs` and
   documented with their sizes (tiny document, 3.2 KB simple page, 4.4 KB
   malformed page, 275 KB medium page); fixture-based inputs are not required
   because the generated pages contain headings, links, lists, images,
   attributes, text, and encoded ampersands. Benchmarks do not contain fake
   compatibility output. Current inputs are synthetic and do not represent all
   real-world markup shapes; add measured corpus cases when needed.
8. Benchmarks are not correctness tests. Correctness is established by unit
   and integration tests; a benchmark result is valid only when tests pass.

### Reporting template

`docs/PERFORMANCE.md` records for each run: date, git revision, compiler
version, profile, machine, command, corpus, repetitions, and a table with
median/mean/p95 and throughput per case. Unrun or unavailable measurements
are marked as such, never estimated.

## Consequences

### Positive

- Phase 1 stays dependency-free and fast to compile.
- The measurement method is simple to inspect and produces the numbers the
  project needs for parser optimization decisions.
- Results include repeated-sample statistics and explicit environment data.
- The first baseline run is recorded in `docs/PERFORMANCE.md`; it is a
  single-machine baseline on a shared VM, not an optimization claim and not a
  cross-platform guarantee.

### Negative

- Wall-clock timings on shared virtual machines can be noisy; small
  differences may not be measurable.
- The team maintains the harness and percentile calculation itself.
- No instruction-level profiling or allocation tracking is built in yet.

### Follow-up

- Revisit Criterion when advanced regression tracking or HTML reports are
  needed, especially for rendering benchmarks in later phases.
- Add allocation-count measurement and startup/memory benchmarks when the
  renderer, app shell, and storage crates exist.
- Record every optimization's evidence in the relevant pull request and in
  `docs/PERFORMANCE.md`.

## Failure Modes and Mitigations

| Failure mode | Detection | Mitigation |
| --- | --- | --- |
| Compiler optimizes away measured work | Suspiciously tiny timings; inspecting generated benchmark loop | Consume results through `black_box`; keep timing around the full public call |
| Benchmark measures setup instead of the target | Review of timing boundaries | Prepare inputs before timing; time only the measured operation |
| Noise causes false speedup claims | Repeated-run spread; p95 vs median | Report spread; only claim changes above observed noise |
| Corpus is unrepresentative | Corpus review | Include multiple input shapes and documented provenance |
| Benchmark defaults bypass safety limits | Comparing options in benchmark review | Benchmarks use default safe options; separate limit cases are labeled |
| Results cannot be compared over time | Missing metadata | Record environment, compiler, corpus, and repetition settings in PERFORMANCE.md |

## References

- Owner brief: primary objectives 1-8, "Measure performance, do not assume",
  "Every optimization must have benchmark evidence", Phase 0 benchmarking
  strategy.
- ADR-0005 (dependency policy), ADR-0008 (testing strategy).
- `docs/PERFORMANCE.md`, `benches/`.
