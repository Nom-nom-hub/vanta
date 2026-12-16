# Phase 9 real-site compatibility report

Date: 2026-12-16. Environment: Linux build VM (AMD Ryzen 7 3800X, 2 logical
CPUs), Rust 1.100.1, no display server and no GPU adapter. Tested build: final
Phase 9 working tree on top of accepted Phase 8 `d8747300` (same-site/cookie,
CSP, CORS, mixed-content, secure-context, origin Web Storage, layout depth,
and header-parsing fixes applied; `cargo test --workspace` passed).

This report records only what the headless tool observed on seven public pages
plus two control failures. It is **not** a conformance score or a claim about
the web as a whole.

## Tool and commands

The tool is the root binary `vanta-headless` (`src/bin/vanta-headless.rs`). It
drives the real `vanta-browser` `BrowserSession` (async network worker, real
TLS with mandatory certificate and hostname verification), waits for navigation
to become idle, paints the composed chrome + page display list with the CPU
`Canvas`, and writes a PNG using the first-party RGBA8 PNG encoder in
`crates/vanta-renderer/src/png_encode.rs`. It also writes a text summary with
the final URL, HTTP status, title, connected DOM node count, body bytes,
stylesheet/script counts, page/HTML/CSS/layout errors, console output, request
timings, total elapsed time, render report, and PNG path/dimensions/bytes.
Exit codes: `0` page rendered, `1` load/render/IO error, `2` usage error or
timeout.

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --bin vanta-headless
mkdir -p /tmp/vanta-compat-final
./target/debug/vanta-headless --out-dir /tmp/vanta-compat-final --name <name> \
  --timeout 45 <url>
```

Outputs were written to `/tmp/vanta-compat-final/` (outside the repository); no
PNG or downloaded page artifact is committed. Each PNG is 1024×768 RGBA8 and
is 3,146,804 bytes because the first-party encoder uses valid stored
(uncompressed) DEFLATE blocks. `file` reports `PNG image data, 1024 x 768,
8-bit/color RGBA, non-interlaced` for every output. The images were **not
visually inspected** by a human or compared pixel-for-pixel with another
browser.

"Loaded" below means HTTP 200, a parsed DOM, computed styles/layout, and a
painted CPU frame. It does not mean that page scripts or visual fidelity match
a modern browser. Page JavaScript errors are recorded by the loader and usually
do not stop the static document from rendering.

## Results (final Phase 9 run)

| Name | Final URL | Outcome | HTTP | Body bytes | Title | DOM nodes | Fetched CSS / page sheets | Scripts run / total | Page errors | HTML errors | CSS diag | Layout diag | Request ms | Elapsed ms |
|---|---|---|---|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| example | `https://example.com/` | loaded | 200 | 577 | Example Domain | 16 | 0 / 2 | 0 / 1 | 1 | 0 | 0 | 0 | 319.649 | 675.132 |
| wikipedia-rust | `https://en.wikipedia.org/wiki/Rust_(programming_language)` | loaded | 200 | 1,085,007 | Rust (programming language) - Wikipedia | 19,459 | 2 / 20 | 2 / 5 | 2 | 15 | 287 | 50 | 179.238 | 9,560.717 |
| rust-lang | `https://rust-lang.org/` (redirected from `https://www.rust-lang.org/`) | loaded | 200 | 18,595 | Rust Programming Language | 639 | 4 / 5 | 1 / 4 | 3 | 0 | 372 | 0 | 106.101 | 733.400 |
| mdn | `https://developer.mozilla.org/en-US/` | loaded | 200 | 122,434 | MDN Web Docs | 1,987 | 20 / 21 | 0 / 6 | 1 | 4 | 567 | 102 | 43.666 | 592.365 |
| hacker-news | `https://news.ycombinator.com/` | loaded | 200 | 32,627 | Hacker News | 1,201 | 1 / 2 | 0 / 1 | 1 | 2 | 48 | 31 | 669.554 | 1,182.593 |
| bbc-news | `https://www.bbc.com/news` | loaded | 200 | 399,641 | BBC News - Breaking news, video and the latest top stories from the U.S. and around the world | 1,729 | 0 / 3 | 8 / 59 | 48 | 0 | 0 | 229 | 81.942 | 3,785.669 |
| gnu-free-sw | `https://www.gnu.org/philosophy/free-sw.en.html` | loaded | 200 | 51,084 | What is Free Software? - GNU Project - Free Software Foundation | 1,417 | 3 / 7 | 0 / 0 | 0 | 0 | 160 | 1 | 100.340 | 662.673 |

All seven documents fetched over HTTPS with normal certificate/hostname
verification and returned HTTP 200. No tested page failed at the document fetch
stage. Page-level failures were JavaScript execution errors, skipped non-JS
types, one CSP-blocked inline script (MDN), and recorded CSS/layout
diagnostics. PNG output for every page was
`/tmp/vanta-compat-final/<name>.png`, 1024×768, 3,146,804 bytes (the summary
`.txt` files are alongside them).

Controls in this run:

- `http://127.0.0.1:1/` (connection refused): exit **1**, outcome `error`
  (255.9 ms), no PNG.
- `not-a-url` (invalid input): exit **1**, outcome `error` (329.7 ms), no PNG.
  The tool reports invalid URL text as a load error, not as a usage error.

### Per-page observations

- **example.com** (`example`): Static HTML + inline CSS rendered. One external
  script (`/s.js`) failed with `SyntaxError: spread elements is not supported in
  the Phase 6 JS subset` at 1:959. No fetched stylesheets, HTML errors, CSS or
  layout diagnostics. This is the simplest successful frame.
- **Wikipedia Rust article** (`wikipedia-rust`): Large article document parsed
  (19,459 connected nodes, 1,085,007 body bytes, 2 fetched stylesheets plus
  inline styles; layout/render took ~9.6 s). Two inline scripts ran and 2
  failed plus 1 `application/ld+json` block skipped; both failed scripts hit
  `SyntaxError: unexpected character '\\'`. 15 HTML diagnostics, 287 CSS
  diagnostics, and 50 layout diagnostics were recorded (including
  `UnsupportedPositionSticky` and `UnsupportedBlockInsideInline` examples). The
  article text and static layout render; interactive menus/script-initialized
  UI do not, and `<img>` resources are not fetched by the browser shell.
- **rust-lang.org** (`rust-lang`): Redirected to `https://rust-lang.org/`, then
  parsed and laid out (639 nodes, 0 layout diagnostics despite 372 CSS
  diagnostics). One inline script executed; `highlight.pack.js` failed with
  `SyntaxError: unexpected character '#'` at 6:555, `init.js` then failed with
  `ReferenceError: hljs is not defined`, and `languages.js` failed with
  `SyntaxError: template literals are not supported`. Static text and CSS rules
  render; syntax highlighting and script-driven navigation do not.
- **MDN home** (`mdn`): 20 fetched stylesheets parsed (567 CSS diagnostics: the
  Phase 3 property/selector subset is smaller than MDN's CSS) and 102 layout
  diagnostics recorded, mostly `UnsupportedDisplayGrid`, plus sticky/block-inline
  cases. MDN's HTTP `Content-Security-Policy` was parsed and enforced: its
  inline script has no allowed nonce/hash, so it was blocked instead of run and
  logged as `CSP violation: inline blocked by directive 'script-src-elem' ...`
  in the console and as one typed page error. All five `type="module"` scripts
  were skipped as unsupported. Because the inline script was blocked, the old
  `localStorage is not defined` warning no longer appears on MDN, but
  `localStorage`/`sessionStorage` are installed for pages that run scripts
  (covered by local server tests, including persistence and origin isolation).
- **Hacker News** (`hacker-news`): Static list rendered (1,201 nodes, 1 fetched
  stylesheet, 2 HTML diagnostics, 48 CSS diagnostics, 31
  `UnsupportedBlockInsideInline` layout diagnostics). The single external
  `hn.js` failed with a parser error, so voting/collapsing/title interactions
  that depend on it did not run.
- **BBC News** (`bbc-news`): Large dynamic page (1,729 nodes, 399,641 bytes, no
  fetched external stylesheets; 3 page sheets from user-agent + inline styles).
  59 script records: 8 inline scripts ran, 3 non-JS records were skipped
  (`application/ld+json`, `module`, `application/json`), and 48 failed with
  parser or runtime errors (for example `SyntaxError: unexpected character '\\'`
  in Next.js chunks, `Set is not defined`, and template-literal errors). Console
  recorded `[Error] NGAS load timeout`. 229 layout diagnostics
  (grid/sticky/block-inline) were recorded; text/cards render with fallback
  layout, but the script-driven interactive page and images do not.
- **GNU Free Software Definition** (`gnu-free-sw`): Plain article page with no
  scripts. Three fetched stylesheets plus inline styles, 160 CSS diagnostics,
  one `UnsupportedBlockInsideInline` layout diagnostic, no page errors, clean
  HTML (0 diagnostics). This is the cleanest article-page result.

No CORS denial, mixed-content block, or cookie error appeared on these seven
pages; those paths are exercised by local-server tests in `tests/security_phase9.rs`.
The page errors shown above are almost entirely JavaScript-subset syntax errors;
they reflect the documented Phase 6 subset limits, not network/TLS failures.

## What this shows and does not show

- Shows: real HTTPS pages load through the first-party stack with verification
  on, parse into a DOM, style/layout with documented fallbacks, paint a real
  PNG frame headlessly, and enforce an observed site CSP (MDN).
- Does not show: modern-browser visual fidelity, JavaScript compatibility for
  modern bundles, image fetching, fixed window/GPU execution, or security
  isolation beyond the documented single-process policy layer. See
  [SECURITY_REVIEW_PHASE9.md](SECURITY_REVIEW_PHASE9.md) and
  [KNOWN_GAPS.md](KNOWN_GAPS.md).
