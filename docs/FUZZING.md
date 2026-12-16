# Fuzzing (Phase 9)

Status date: 2026-12-16. This document records the fuzzing targets and the short
real fuzz run executed on the build VM. It is a smoke/coverage run, not a proof
that the parsers are free of bugs.

## Tooling

- `cargo-fuzz 0.13.2` (installed for this run with
  `cargo install cargo-fuzz --locked`).
- `rustup` nightly toolchain `nightly-x86_64-unknown-linux-gnu`
  (`rustc 1.102.0-nightly (2c3183f9c 2026-12-15)`), required by
  `cargo-fuzz`/libFuzzer instrumentation (`-Zsanitizer=address`).
- `libfuzzer-sys 0.4.13` (Apache-2.0 OR MIT, fuzzing-only dependency). It is
  confined to the separate `fuzz/` crate; it is not a runtime dependency of
  VANTA and does not replace any engine subsystem.
- The `fuzz/` crate has its own empty `[workspace]` and `fuzz/Cargo.lock`, so it
  is outside the root workspace and does not change the root lockfile or
  checked-in binary dependencies.

## Targets (`fuzz/fuzz_targets/`)

All targets call public APIs from `vanta-network` or `vanta-renderer` with
small explicit limits so a single input stays cheap and bounded.

| Target | Code under test |
| --- | --- |
| `http_response` | `vanta_network::http::{read_response_head, read_response_body}` with `HttpLimits { max_head_bytes: 4096, max_headers: 32, max_header_line_bytes: 1024, max_body_bytes: 8192 }`, covering status/header parsing, 1xx handling, Content-Length, chunked framing, close-delimited errors, and HEAD suppression. |
| `url_parser` | `vanta_network::Url::parse` and `Url::join` (absolute/relative resolution against fixed http/https bases), followed by URL serialization/origin/fragment helpers. |
| `cookie_parser` | `CookieJar::store_cookie` on one `Set-Cookie`-style string against three fixed origins (`https://example.com`, `http://example.com`, `https://sub.example.com`), then `cookies_for_url`, `cookie_header`, and `prune`. |
| `deflate` | `vanta_network::compress::{inflate_raw, zlib_decompress, gunzip, inflate_deflate_body}` with output capped at 64 KiB. |
| `png_decoder` | `vanta_renderer::decode_png` with `ImageLimits { max_width: 512, max_height: 512, max_pixels: 262144, max_encoded_bytes: 65536 }`. |

Initial seeds were copied from existing small fixtures
(`tests/fixtures/png_*.png`, `tests/fixtures/network/body_*.{gz,zlib,raw}`,
`zeros.gz`) plus four small text seeds for HTTP, URL, and cookie parsers.
Generated corpus files, artifacts, and the fuzz target directory were removed
after the run; the initial seed files remain under `fuzz/corpus/`.

## Build and run commands

The VM has 2 logical CPUs and 3.9 GiB RAM. A first build with default parallel
compilation (`cargo +nightly fuzz build`) was killed by the kernel (SIGKILL)
while compiling `wgpu-core`/`x11rb-protocol` because `vanta-renderer` pulls in
the renderer's GPU/window dependencies. Building single-threaded fixed it:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd fuzz
CARGO_BUILD_JOBS=1 cargo +nightly fuzz build
```

Observed build result: `Finished release profile [optimized + partial debuginfo] target(s) in 3m 36s`.

Each target then ran for 10 seconds of fuzzing (11 seconds wall time):

```sh
cargo +nightly fuzz run <target> -- -max_total_time=10 -rss_limit_mb=1024 -max_len=8192
```

## Results (one short run per target, 2026-12-16)

| Target | Runs | Coverage (`cov`) | Features (`ft`) | Exec/s | Peak RSS | Crashes / OOM / timeouts | Artifacts |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `http_response` | 480,264 | 769 | 2,553 | 43,660 | 374 MiB | none | none |
| `url_parser` | 263,478 | 879 | 2,576 | 23,952 | 505 MiB | none | none |
| `cookie_parser` | 257,683 | 744 | 1,693 | 23,425 | 492 MiB | none | none |
| `deflate` | 229,677 | 388 | 1,263 | 20,879 | 436 MiB | none | none |
| `png_decoder` | 1,801,923 | 388 | 559 | 163,811 | 459 MiB | none | none |

All five runs ended with libFuzzer `DONE` and exit code 0. `fuzz/artifacts/`
contained no files. The reported `cov`/`ft` values are libFuzzer's own edge
counters for the instrumented targets, not line coverage and not a
conformance measure.

## Limits of this run

- Total fuzz time was about 50 seconds of execution across five targets; this
  is a smoke run only. Longer scheduled runs, multiple seeds/corpora, and
  mutation of larger inputs were not performed.
- The `png_decoder` target links the whole `vanta-renderer` crate and therefore
  the heavy `wgpu`/`winit` dependencies; only the in-house PNG/DEFLATE code is
  called. The single-threaded build requirement is a VM memory limit, not a
  defect in the fuzz targets.
- Targets call the parsers directly, not through the full browser/loader path.
  HTTP fuzzing does not cover TLS framing, DNS, or the client state machine;
  cookie fuzzing does not exercise the network; image fuzzing covers the PNG
  subset and DEFLATE only (no font decoder exists yet).
- No crash was found in these runs. Absence of a crash in a short run is not
  evidence that the decoders are safe against all inputs. Fuzzing is not yet
  wired into CI, and no corpus regression job exists.


## Phase 10 decoder and font fuzz runs (2026-12-16)

Five new targets were added to the separate `fuzz/` crate:
`jpeg_decoder`, `gif_decoder`, `svg_decoder`, `webp_decoder`, and
`font_parser`. Each uses bounded limits (512×512 / 262,144 pixels / 64 KiB
encoded input for images; 64 KiB input, 1,024 glyphs, 4,096 points, 512 px
raster dimension for fonts). Seeds are in `fuzz/corpus/<target>/`.

Build (single-threaded because the VM has 3.9 GiB RAM and `vanta-renderer`
pulls in wgpu/winit):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd fuzz
CARGO_BUILD_JOBS=1 cargo +nightly fuzz build
```

Run command per target:

```sh
cargo +nightly fuzz run <target> -- -max_total_time=10 -rss_limit_mb=1024 -max_len=8192
```

| Target | Runs | Coverage (`cov`) | Features (`ft`) | Exec/s | Peak RSS | Result |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `jpeg_decoder` | 718,241 | 602 | 1,720 | 65,294 | 516 MiB | DONE, exit 0, no artifacts |
| `gif_decoder` | 1,318,450 | 320 | 771 | 119,859 | 320 MiB | DONE, exit 0, no artifacts |
| `svg_decoder` (after fix) | 105,188 | 1,087 | 2,898 | 9,562 | 382 MiB | DONE, exit 0, no artifacts |
| `webp_decoder` | 2,580,493 | 123 | 174 | 234,590 | 426 MiB | DONE, exit 0, no artifacts |
| `font_parser` | 377,370 | 1,053 | 2,353 | 34,306 | 413 MiB | DONE, exit 0, no artifacts |

**Crash found and fixed:** the first `svg_decoder` run found a panic on a
`viewBox` attribute with fewer than four numbers: `.then_some((values[0], ...))`
eagerly indexed the vector even when the length check was false. The decoder
was fixed to use an explicit `if` and a regression test
(`should_reject_nul_byte_in_attribute_without_crashing`) was added; the rerun
above completed with no artifacts. The crash artifact was removed after the
fix.

These are short smoke runs, not proof of safety. The targets call decoders
directly, not through the full loader/browser path; WebP fuzzing covers
container validation only because pixel decoding is not implemented.
