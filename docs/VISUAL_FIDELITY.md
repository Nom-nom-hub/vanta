# Visual fidelity (Phase 13)

This report covers the six headless screenshots in `docs/screenshots/`,
rendered with the release `vanta-headless` binary at 1024x768, scale 1.
Every PNG was opened and inspected after the Phase 13 changes.

## General fixes behind the screenshots

- **Floats and clearing:** `float: left|right` and `clear: left|right|both`
  are parsed, computed, and laid out. Floated boxes are blockified, placed
  out of normal flow, tracked per block formatting context, and inline line
  boxes shorten and wrap beside active floats. Blocks with `clear` move below
  the matching floats. Floats contribute to their container's height.
- **Legacy colour attributes:** `bgcolor` on `body`, `table`, `tr`, `td`, and
  `th` is mapped to `background-color` when no CSS `background-color`
  declaration wins. CSS still overrides the attribute.
- **Background layers and gradients:** `background-image`,
  `background-size`, `background-repeat`, and `background-position` accept
  comma-separated layer lists. `linear-gradient()` and `radial-gradient()`
  are parsed and painted by the CPU rasterizer with per-pixel interpolation
  and alpha blending; the GPU path uses an average-colour approximation.
  `background-size` accepts explicit lengths/percentages (one or two values)
  in addition to `auto`, `cover`, and `contain`. Layers paint last-to-first
  so the first listed layer is on top.
- **`vertical-align`:** `baseline`, `top`, `middle`, `bottom`, `text-top`,
  `text-bottom`, `sub`, `super`, and length/percentage shifts align inline
  text and atomic inline-block/replaced boxes in each line box.
- **Viewport units:** `vh` and `vw` resolve against the media viewport width
  and height for lengths, font sizes, borders, margins, padding, insets,
  gaps, line heights, and background positions/sizes. Media-query lengths
  still reject viewport units.
- **Inline-block fallback:** a simple block child inside an inline element
  (for example a vote-arrow `div` inside a link) becomes an inline-block
  without an `UnsupportedBlockInsideInline` diagnostic. Complex nested block
  cases keep the fallback diagnostic.
- **Table-cell width distribution:** table rows with one auto-width cell
  fill the row; rows with several cells distribute leftover width to auto
  cells (weighted toward the widest natural cell), so right-aligned cells sit
  at the row edge instead of touching the previous cell.
- **JavaScript regex literals:** `vanta-js` now lexes and parses regex
  literals with `/` division disambiguation, supports flags `g i m s u y`,
  literals, anchors, classes, groups, alternation, and greedy/lazy
  quantifiers, and provides `RegExp` (`test`, `exec`, `toString`) plus
  regex-aware `String.prototype.match`. `hn.js` parses and runs its top-level
  code.

## Screenshot by screenshot

### `docs/screenshots/webfont-rust-lang.png` — https://www.rust-lang.org/

- **Before (Phase 12):** the gear logo, navigation, select, hero, button and
  "Why Rust?" section already rendered correctly.
- **After (Phase 13):** unchanged and still correct. The gear logo, header
  navigation, language select, hero, button, version and "Why Rust?" section
  do not overlap or clip.
- **Still wrong:** nothing visible in the 1024x768 viewport. Content below
  the fold was not reviewed. `page_errors: 7` remains from scripts that use
  unsupported JavaScript features.

### `docs/screenshots/plain-gnu.png` — GNU software page

- **Before (Phase 12):** the summary box stayed on the left and header icons
  sat slightly low.
- **Fixed:** the summary box now floats right and the intro paragraphs wrap
  beside it; the GNU head, "GNU Operating System" text, search icon and
  translations icon are vertically centred in the header.
- **After:** 6 images load, the fundraiser banner, maroon navigation, heading,
  rule, floating summary box and wrapped intro text render correctly.
  `layout_diagnostics: 0`, `page_errors: 0`.
- **Still wrong:** nothing visible in the 1024x768 viewport. The summary box
  and wrapped text continue below the fold.
- **Network note:** `www.gnu.org` timed out from the sandbox (HTTP 000 on
  both HTTPS and HTTP). This PNG was rendered by `vanta-headless` from a
  local mirror of the same page and assets (`http://127.0.0.1:8765/gnu.html`),
  so the address bar shows the local URL and "NOT SECURE". The page
  content, CSS and images are the GNU page snapshot.

### `docs/screenshots/plain-example.png` — https://example.com/

- **Before (Phase 12):** the paragraph sat at the top because `25vh` padding
  was unsupported.
- **Fixed:** `vh` resolves against the viewport height, so the paragraph is
  pushed down by the `25vh` top padding and stays centred horizontally with
  `max-width: 26em`.
- **After:** no stretched images, overlap, clipping or missing images.
- **Still wrong:** the live page's external `s.js` still fails to parse
  (`page_errors: 1`, spread syntax is unsupported); it does not affect the
  visible page. The live page no longer contains the old `Example Domain`
  heading.

### `docs/screenshots/plain-hacker-news.png` — https://news.ycombinator.com/

- **Before (Phase 12):** vote arrows were missing, the orange header and
  beige page background were missing, `submit` and `login` touched, `hn.js`
  failed to parse, and 30 `UnsupportedBlockInsideInline` diagnostics were
  reported.
- **Fixed:** legacy `bgcolor` paints the orange header bar and beige page
  background; multiple background layers, gradients and explicit
  `background-size` draw the vote arrows; simple block children inside
  inline links become inline-blocks; table-cell width distribution moves
  `login` to the right edge; regex literals let `hn.js` parse and execute.
- **After:** orange header bar, beige background, HN logo, vote arrows,
  story rows and subtext lines are visible; `submit` and `login` are
  separated at opposite ends of the header; `layout_diagnostics: 0`,
  `scripts_executed: 1`, `page_errors: 0`.
- **Still wrong:** table layout is still approximate (no full CSS table
  algorithm, column spanning, or `cellpadding`/`cellspacing` attributes), and
  `hn.js` click handlers still need DOM/network APIs that are not implemented
  (`innerHTML`/`outerHTML`, `nextElementSibling`, `insertAdjacentHTML`,
  `fetch`, `XMLHttpRequest`, `URL`, `URLSearchParams`, `location`,
  `encodeURIComponent`, `scrollIntoView`). The top-level script runs without
  errors; interactive voting/collapsing is not verified.

### `docs/screenshots/error-page.png` — http://127.0.0.1:1/

- **Before/after:** centred error text, Retry button and F5 hint; no images.
  Looks correct; no visible defects.

### `docs/screenshots/loading-state.png` — local slow HTTP server

- **Before/after:** focused address bar with orange ring, orange progress
  bar, "Loading..." status and New Tab page; no images. Looks correct; no
  visible defects.

## Proof and checks

- New tests in `tests/visual_phase13.rs` (7 tests): float right with text
  wrapping and `clear`, legacy `bgcolor` with CSS override, multiple
  background layers/gradients/explicit sizes and gradient display commands,
  `vertical-align` for text and atomic boxes, `vh`/`vw` resolution, simple
  block-in-inline conversion and table-cell width distribution, and regex
  literal parse/run.
- New tests in `crates/vanta-js/tests/regex_literals.rs` (4 tests) cover
  regex/division disambiguation, flags/classes/groups/quantifiers, invalid
  patterns, and `RegExp`/`String.match`.
- `cargo test --workspace`: passed (all test binaries ok).
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- Render summaries: Rust `images_loaded: 9`, `fonts_loaded: 45`,
  `layout_diagnostics: 0`, `page_errors: 7`; GNU mirror `images_loaded: 6`,
  `layout_diagnostics: 0`, `page_errors: 0`; Hacker News `images_loaded: 3`,
  `layout_diagnostics: 0`, `scripts_executed: 1`, `page_errors: 0`;
  example.com `layout_diagnostics: 0`, `page_errors: 1` (external `s.js`
  spread syntax).

## Remaining general gaps

Full CSS table layout (column spanning, `cellpadding`/`cellspacing`, complex
row/column sizing), full float avoidance/clearance edge cases, `vmin`/`vmax`,
`calc()`/`min()`/`max()`/`clamp()`, full named-colour and Color 4 spaces,
`background-clip`/`background-origin`/`background-attachment`, gradient
colour interpolation spaces and repeating gradients, GPU gradient rendering
(the GPU path uses an average colour), and the remaining JavaScript syntax
and DOM/network APIs listed in `docs/KNOWN_GAPS.md` are still unsupported.
