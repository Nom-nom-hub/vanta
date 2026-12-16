# Visual fidelity (Phase 12)

This report covers the six headless screenshots in `docs/screenshots/`,
rendered with the release `vanta-headless` binary at 1024x768, scale 1.
Every PNG was opened and inspected after the Phase 12 changes.

## General fixes behind the screenshots

- Replaced elements use their natural aspect ratio when only width or only
  height is set; HTML `width`/`height` attributes supply a ratio hint.
  `object-fit` supports `fill`, `contain`, `cover`, `none` and `scale-down`.
  The UA sheet applies `img { max-width: 100%; height: auto; }`.
- Inline replaced elements align on the text baseline; block replaced
  elements use normal block flow.
- Background images support `background-size: cover|contain|auto`,
  `background-position`, and repeat axes without stretching.
- Stylesheet filtering honours `media` on `<style>` and `<link>`; print
  stylesheets no longer apply on screen.
- Layout fixes: max/min width and height constraints, flex column
  percentage-basis measurement, flex-row intrinsic sums, whitespace
  collapse in intrinsic widths, inline baseline alignment, table/table-cell
  fallback, and UA display rules for table rows/cells and `center`.
- SVG path arcs and smooth curves, `fill-rule`, select option text, inline
  decoration paint order, and inline `<style>` background-image discovery
  in the loader.

## Screenshot by screenshot

### `docs/screenshots/webfont-rust-lang.png` — https://www.rust-lang.org/

- **Before:** the Rust gear logo was malformed, header text and navigation
  overlapped or clipped, the language select was blank, and large blocks
  stacked on each other.
- **Fixed:** SVG arc/smooth-curve parsing and `fill-rule` for the logo;
  replaced sizing and UA `max-width` for images; inline baseline and flex
  layout for the header/navigation; selected option text for `<select>`;
  intrinsic-width whitespace handling.
- **After:** the gear logo is correct, navigation links sit on one row, the
  select shows `English (en-US)`, and the hero, button, version and
  "Why Rust?" section do not overlap or clip.
- **Still wrong:** nothing visible in the 1024x768 viewport. Content below
  the fold was not reviewed.

### `docs/screenshots/plain-gnu.png` — GNU software page

- **Before:** the GNU header image and section images were missing, the
  fundraiser background was absent, and blocks were pushed far apart.
- **Fixed:** media-aware stylesheet filtering (print CSS ignored on
  screen), background image sizing/position/repeat, table/table-cell
  fallback, max-width constraints, and header/summary intrinsic widths.
- **After:** 6 images load (GNU head, search, translations, FSF logo and
  section images), the blue fundraiser banner renders with its background,
  the maroon two-row navigation is intact, and the heading, rule and
  summary box are spaced normally.
- **Still wrong:** the summary box stays on the left instead of floating
  right (floats are unsupported), and header icons sit slightly low
  (`vertical-align` is unsupported).
- **Network note:** `www.gnu.org` timed out from the sandbox (HTTP 000 on
  both HTTPS and HTTP). This PNG was rendered by `vanta-headless` from a
  local mirror of the same page and assets (`http://127.0.0.1:8765/gnu.html`),
  so the address bar shows the local URL and "NOT SECURE". The page
  content, CSS and images are the GNU page snapshot.

### `docs/screenshots/plain-example.png` — https://example.com/

- **Before:** Phase 11 looked right; the live page has since changed to a
  single paragraph with `padding: 25vh 2em 2em` and no heading.
- **After:** the paragraph is centered with the correct `max-width: 26em`;
  no stretched images, overlap, clipping or missing images.
- **Still wrong:** viewport units (`vh`) are unsupported, so the `25vh`
  top padding is missing and the paragraph sits at the top of the page.
  The live page no longer contains the old `Example Domain` heading.

### `docs/screenshots/plain-hacker-news.png` — https://news.ycombinator.com/

- **Before:** table rows and cells were laid out inline, so rank, title,
  site, points and comments ran together; a title's closing `)` wrapped to
  its own line; vote arrows were missing.
- **Fixed:** UA display rules for `table`, `tr`, `td`, `th` and `center`;
  table cells left-align their content; intrinsic widths preserve a single
  leading/trailing space across inline boundaries; inline `<style>`
  background images are discovered.
- **After:** each story has a title line and a separate subtext line,
  titles and sites fit on one line, and rows are left-aligned without
  overlapping text.
- **Still wrong:** vote arrows are missing (multiple background layers /
  gradients and explicit `background-size` lengths are unsupported); the
  orange header bar and beige page background are missing (HTML `bgcolor`
  attributes are not mapped); table cell widths are approximate, so
  `submit` and `login` touch; `hn.js` fails to parse (unsupported syntax);
  30 `UnsupportedBlockInsideInline` diagnostics remain for the vote-arrow
  `div` inside its link.

### `docs/screenshots/error-page.png` — http://127.0.0.1:1/

- **Before/after:** centered error text, Retry button and F5 hint; no
  images. Looks correct; no visible defects.

### `docs/screenshots/loading-state.png` — local slow HTTP server

- **Before/after:** focused address bar with orange ring, orange progress
  bar, "Loading..." status and New Tab page; no images. Looks correct; no
  visible defects.

## Proof and checks

- New tests in `tests/visual_phase12.rs` (7 tests): image aspect ratio with
  one side set, `object-fit` contain/cover/none, UA `max-width`/`height:auto`,
  HTML width/height ratio hints, background cover/contain/auto/position/
  repeat, print media filtering, flex column/row, inline baseline, style
  parsing, SVG arcs and even-odd fill.
- `cargo test --workspace`: 320 passed, 0 failed (61 test binaries ok).
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- Render summaries: Rust `images_loaded: 9`, `fonts_loaded: 45`,
  `layout_diagnostics: 0`; GNU mirror `images_loaded: 6`,
  `layout_diagnostics: 0`, `page_errors: 0`; Hacker News `images_loaded: 2`,
  `layout_diagnostics: 30`, `page_errors: 1`; example.com
  `layout_diagnostics: 0`, `page_errors: 1`.

## Remaining general gaps

Floats, `vertical-align`, viewport units (`vh`/`vw`), multiple background
layers and gradients, explicit `background-size` lengths, HTML `bgcolor`
presentation attributes, full CSS table layout, and some JavaScript syntax
remain unsupported. These are the causes of the remaining visible issues
listed above.
