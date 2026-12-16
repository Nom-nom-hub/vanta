# VANTA Chrome Design (Phase 11)

Status: implemented 2026-12-16. This document records the Phase 11 visual
rebuild of the trusted browser chrome and error pages, the bundled default
fonts, and the evidence captured from the headless renderer.

## 1. Audit of the previous chrome

Before Phase 11 the window technically worked but looked like a 1989 utility:
one blue accent, mixed gray panels, a white address bar in a dark toolbar, a
flat white error page, and every label drawn with the 5×7 bitmap font. The
public site palette (dark neutral ramp, single orange `#ff5a1f`, Space Grotesk
and JetBrains Mono) was not reflected in the product.

| Area | What was wrong before | Effect | Fix in Phase 11 |
| --- | --- | --- | --- |
| Palette | 21 local colour constants in `compose.rs`; blue accent `#5c9dff`; mixed `#202328` / `#32363e` panels; light address field `#f8f9fb`; white error page `#ffffff` | No single product colour; bright address bar and error page were harsh against the dark window; nothing matched the site | Central token module `theme.rs`; dark ramp `#08090b`→`#222831`; one orange accent `#ff5a1f`; dark field `#0a0c0e`; dark error/new-tab pages on `#08090b` |
| Typography | Chrome text used the built-in 5×7 bitmap font (`font_family: []`), so labels were blocky; sizes were ad hoc (12/13/14/15/22 vs 18/3) | "Software from 1989"; no visual hierarchy | Embedded Space Grotesk (UI/sans) and JetBrains Mono (labels/URLs); chrome emits real `TextRun`s with named families; fixed 4-size ceiling per region; bitmap retained only as renderer fallback |
| Page default font | No web font meant no face in `FontStore`, so page text fell back to the bitmap font | Every plain HTML page rendered blocky | `vanta-font::bundled` embeds OFL Space Grotesk + JetBrains Mono via `include_bytes!`; `FontStore::with_bundled_defaults()`; UA CSS sets `html { font-family: "Space Grotesk", sans-serif; }` and monospace elements to JetBrains Mono |
| Chrome layout | Flat rectangles; tabs started at `x=4`; wordmark absent; tabs `48–180px`; status strip `18px`; reload button was the letter `R`; no hover/pressed states | No brand, no clear active/inactive tab treatment, controls felt like debug buttons | Brand rail (`104px`) with orange `V` + `ANTA`; token spacing on a 4/8 grid; tabs `72–200px` with rounded surfaces, accent underline, `×` close and `+` new tab; geometric transport/reload/lock/warning icons; hover and pressed states; transport disabled state |
| Address bar | Light field `#f8f9fb`, 1px gray border; editing changed border to blue; no connection indicator; no focus ring; loading bar 3px blue | Address bar looked pasted in; users could not see connection state; keyboard focus was easy to miss | Rounded dark field with `COLOR_CONTROL_BORDER`; 2px orange focus ring + soft halo; connection state as icon + text (`SECURE`, `NOT SECURE`, `INVALID ADDRESS`); 2px orange loading bar across the toolbar bottom |
| Error pages | Flat white page; red `#962020` heading; only heading, URL, error text and a bottom hint; no category, no guidance section, no retry control | Error page looked unrelated to the product; recovery action unclear | Dark error container (`max 560px`) on `#08090b`; category label; heading; mono URL; `WHAT HAPPENED` detail; `WHAT TO DO` guidance; orange `Retry` button (hover/pressed) plus "or press F5"; `ChromeHit::Retry` action reloads |
| New-tab page | White background with dark 22px bitmap heading and 12px bitmap hints | Bright flash, blocky text | Dark `#08090b` page with orange `NEW TAB` label, Space Grotesk title/body and JetBrains Mono hint |

## 2. Doctrine applied

- **Tokens before pixels:** every chrome colour, type size, spacing step and
  radius comes from `crates/vanta-browser/src/theme.rs`. `compose.rs`, `chrome_bars.rs` and
  `chrome_paint.rs` contain no raw colour literals.
- **One accent:** orange `#ff5a1f` is the only accent. It is used for the
  wordmark `V`, active-tab underline, focus ring, loading bar, primary Retry
  button, new-tab label and error category label. Green, amber, red and cyan
  are reserved for semantic connection/status feedback.
- **4/8 spacing grid:** spacing tokens are `4, 8, 12, 16, 24, 32, 40, 48, 64`.
  Controls are 32px high; top chrome is `32 + 40 = 72px`; status strip is 24px.
- **Type ceiling:** each region uses at most four sizes:
  - top bar: 10 (connection label), 12 (tab), 13 (address/controls), 18 (wordmark);
  - status strip: 11 only;
  - new-tab page: 10, 13, 14, 24;
  - error page: 10, 13, 14, 28;
  - error page detail/guidance only use 10/13/14/28.
- **Borders before shadows:** controls use 1px borders, fills and rounded
  corners. The only soft shadow-like effect is the focus halo (`COLOR_ACCENT_SOFT`)
  around the address field so focus reads clearly on the dark background.
- **Control states:** default, hover, pressed for tabs, close buttons, new-tab,
  back/forward/reload, address field and Retry; disabled for back/forward
  when there is no history; focus ring for the address field. Retry stays
  enabled on error pages and its keyboard path remains the existing `F5`
  shortcut.
- **Contrast:** body text targets WCAG 4.5:1 or more; control borders and
  accent targets 3:1 or more. Unit tests call `theme::contrast_ratio` and
  `tests/chrome_phase11.rs` checks the public token values.

### Measured WCAG contrast ratios

| Pair | Ratio | Target |
| --- | ---: | ---: |
| `COLOR_INK` on `COLOR_BG` | 17.79 | ≥ 4.5 |
| `COLOR_INK` on `COLOR_SURFACE` | 16.21 | ≥ 4.5 |
| `COLOR_INK_MUTED` on `COLOR_BG` | 9.92 | ≥ 4.5 |
| `COLOR_INK_SUBTLE` on `COLOR_BG` | 6.05 | ≥ 4.5 |
| `COLOR_INK_SUBTLE` on `COLOR_SURFACE` | 5.51 | ≥ 4.5 |
| `COLOR_ACCENT` on `COLOR_BG` | 6.39 | ≥ 4.5 |
| `COLOR_ACCENT` on `COLOR_FIELD` | 6.28 | ≥ 4.5 |
| `COLOR_ACCENT_CONTRAST` on `COLOR_ACCENT` | 6.29 | ≥ 4.5 |
| `COLOR_CONTROL_BORDER` on `COLOR_BG` | 3.15 | ≥ 3.0 |
| `COLOR_SUCCESS` on `COLOR_BG` | 12.25 | ≥ 4.5 |
| `COLOR_WARNING` on `COLOR_BG` | 11.13 | ≥ 4.5 |
| `COLOR_DANGER` on `COLOR_BG` | 8.70 | ≥ 4.5 |
| `COLOR_INFO` on `COLOR_BG` | 12.86 | ≥ 4.5 |

`COLOR_INK_DISABLED` (`#5f5e58`) is reserved for disabled controls, which WCAG
exempts from the text contrast minimum.

## 3. Token tables

### Colour tokens (`crates/vanta-browser/src/theme.rs`)

| Token | Value | Role |
| --- | --- | --- |
| `COLOR_BG` | `#08090b` | Window, brand rail, status strip, error/new-tab background |
| `COLOR_BG_ELEVATED` | `#0e1013` | Raised chrome band |
| `COLOR_SURFACE` | `#13161a` | Active tab, card surface |
| `COLOR_SURFACE_HOVER` | `#1a1e24` | Hover surface |
| `COLOR_SURFACE_ACTIVE` | `#222831` | Pressed/selected surface |
| `COLOR_FIELD` | `#0a0c0e` | Address field |
| `COLOR_LINE` | `#1e2126` | Subtle separators |
| `COLOR_LINE_STRONG` | `#2a2e35` | Stronger borders |
| `COLOR_CONTROL_BORDER` | `#5a606c` | Control border (3.15:1 on bg) |
| `COLOR_INK` | `#f4f2ec` | Primary text |
| `COLOR_INK_MUTED` | `#b9b7af` | Secondary/body text |
| `COLOR_INK_SUBTLE` | `#8f8e86` | Labels and hints |
| `COLOR_INK_DISABLED` | `#5f5e58` | Disabled controls |
| `COLOR_ACCENT` | `#ff5a1f` | Single accent |
| `COLOR_ACCENT_HOVER` | `#ff7442` | Accent hover |
| `COLOR_ACCENT_PRESSED` | `#e84b12` | Accent pressed |
| `COLOR_ACCENT_SOFT` | `rgba(255,90,31,0.22)` | Focus halo |
| `COLOR_ACCENT_CONTRAST` | `#170800` | Text on accent fills |
| `COLOR_FOCUS_RING` | `#ff5a1f` | Address focus ring |
| `COLOR_SUCCESS` | `#7ee08a` | Secure connection / ready dot |
| `COLOR_WARNING` | `#f2b84b` | Not-secure warning |
| `COLOR_DANGER` | `#ff8a7a` | Invalid address / error status |
| `COLOR_INFO` | `#7ddcff` | Informational status |
| `COLOR_PAGE_BG` | `#ffffff` | Page viewport fallback |

### Typography tokens

Family tokens: `FONT_SANS = "Space Grotesk"`, `FONT_MONO = "JetBrains Mono"`.
Weights: `400` regular, `500` medium, `700` bold.

| Token | px | Use |
| --- | ---: | --- |
| `TYPE_LABEL` | 10 | Uppercase labels, error category, connection state, URL in error page |
| `TYPE_STATUS` | 11 | Bottom status strip |
| `TYPE_TAB` | 12 | Tab titles |
| `TYPE_BODY` | 13 | Address bar, transport glyphs |
| `TYPE_COPY` | 14 | Error/new-tab body copy and Retry label |
| `TYPE_WORDMARK` | 18 | `VANTA` wordmark |
| `TYPE_TITLE` | 24 | New-tab heading |
| `TYPE_HEADING` | 28 | Error page heading |

### Spacing, radius and geometry tokens

- Spacing: `SPACE_1 = 4`, `SPACE_2 = 8`, `SPACE_3 = 12`, `SPACE_4 = 16`,
  `SPACE_5 = 24`, `SPACE_6 = 32`, `SPACE_7 = 40`, `SPACE_8 = 48`,
  `SPACE_10 = 64`.
- Radius: `RADIUS_SM = 6`, `RADIUS_MD = 8`, `RADIUS_LG = 12`.
- Motion tokens (`MOTION_FAST_MS = 120`, `MOTION_BASE_MS = 160`,
  `MOTION_EASING = cubic-bezier(0.2, 0.7, 0.2, 1)`) are recorded for future
  animated transitions; the current display-list renderer paints discrete
  states and does not run a tween loop.
- Geometry: brand rail 104px; tab strip 32px; toolbar 40px; top chrome 72px;
  status strip 24px; controls 32px; transport buttons 32px; new-tab button
  28px; tabs clamp to 72–200px; error container max 560px; Retry button
  104×40px.
- Tabs and buttons use strip-based rounded fills (small horizontal rects) so
  the same display-list commands paint identically on the CPU and GPU paths;
  no `unsafe` is involved.

## 4. Bundled default fonts

- `assets/fonts/space-grotesk/`: `SpaceGrotesk-Regular.ttf`,
  `SpaceGrotesk-Medium.ttf`, `SpaceGrotesk-Bold.ttf`, `OFL.txt`
  (SIL Open Font License 1.1).
- `assets/fonts/jetbrains-mono/`: `JetBrainsMono-Regular.ttf`,
  `JetBrainsMono-Medium.ttf`, `OFL.txt` (SIL Open Font License 1.1).
- `crates/vanta-font/src/bundled.rs` embeds each face with `include_bytes!`
  and caches the parsed `Arc<FontFace>` per face in a `OnceLock`. The binary
  never reads font files from disk at runtime.
- `FontStore::with_bundled_defaults()` installs Space Grotesk and JetBrains
  Mono as fallback faces without adding them to the web-font entry count.
  Author web fonts win for the same family name; unmatched named families
  fall back to bundled Space Grotesk; generic `monospace`/`ui-monospace` falls
  back to bundled JetBrains Mono. A bare `FontStore::new()` still falls back
  to the bitmap font, and the bitmap font remains the renderer's last resort.
- The user-agent stylesheet uses `"Space Grotesk", sans-serif` for `html` and
  `"JetBrains Mono", monospace` for `code, pre, kbd, samp`.
- Font files are assets, not crates; no dependency was added in Phase 11.

## 5. Chrome composition

- `chrome.rs` owns geometry and hit testing, including `ChromeHit::Retry` and
  `error_page_layout(content)`. `compose.rs` composes the full window;
  `chrome_bars.rs` paints the top bar, tabs, toolbar, address bar and status
  strip; `chrome_paint.rs` holds shared text/rounding/measurement helpers.
- **Top bar:** brand rail with orange `V` and ink `ANTA`, separator, tab strip
  (`×` close, active accent underline, hover/pressed fills), `+` new-tab
  button, transport buttons (`←`, `→`, geometric reload ring), rounded
  address field with connection state (icon + text), mono URL/placeholder and
  editing caret. A 2px accent loading bar runs across the toolbar bottom
  while loading.
- **Address focus:** focused editing shows a 2px orange ring plus a 2px soft
  halo around the field, in addition to the caret.
- **Status strip:** 24px high, 11px JetBrains Mono status text, semantic dot.
- **Error page:** trusted dark page centered in the content viewport with
  category label, 28px heading, mono URL, `WHAT HAPPENED` detail, `WHAT TO DO`
  guidance, orange Retry button and `or press F5`. Retry hit testing exists
  only on error pages and calls the existing reload path.
- **New-tab page:** dark page with orange `NEW TAB` label, 24px title, body
  copy and mono hint.

## 6. Headless proof and artifacts

Existing `vanta-headless` renders the full window (chrome + page) to a PNG.
Phase 11 adds:

- `--capture loading`: renders while the request is still in flight instead
  of waiting for idle.
- `--focus-address`: focuses the address bar before rendering (shows the
  focus ring).
- `--extra-new-tab`: opens one blank background tab before rendering so the
  screenshot shows active and inactive tab states.
- Summary line `embedded_default_fonts: ready|unavailable` from
  `FontStore::has_bundled_defaults()`.

Commands (release build, Linux VM, Rust 1.100.1, TLS verification on):

```sh
cargo build --release --bin vanta-headless
./target/release/vanta-headless --out-dir docs/screenshots --name plain-example https://example.com/
./target/release/vanta-headless --out-dir docs/screenshots --name plain-gnu --extra-new-tab https://www.gnu.org/software/
./target/release/vanta-headless --out-dir docs/screenshots --name plain-hacker-news --extra-new-tab https://news.ycombinator.com/
./target/release/vanta-headless --out-dir docs/screenshots --name webfont-rust-lang https://www.rust-lang.org/
./target/release/vanta-headless --out-dir docs/screenshots --name error-page http://127.0.0.1:1/
./target/release/vanta-headless --out-dir docs/screenshots --name loading-state --capture loading \
  --focus-address http://127.0.0.1:18765/slow   # local HTTP server delaying 4 s
```

`error-page` exits 1 by design (load failed) after writing the PNG. The
loading capture uses a local test server that delays its response 4 seconds;
the outcome line is `loading` and the PNG is written with exit 0.

| Artifact | URL | Outcome | Elapsed ms | Images | Web fonts | Page errors | Bytes |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| `docs/screenshots/plain-example.png` | https://example.com/ | ok | 78.842 | 0 | 0 | 1 | 3,146,804 |
| `docs/screenshots/plain-gnu.png` | https://www.gnu.org/software/ | ok | 417.638 | 6 | 0 | 0 | 3,146,804 |
| `docs/screenshots/plain-hacker-news.png` | https://news.ycombinator.com/ | ok | 567.817 | 2 | 0 | 1 | 3,146,804 |
| `docs/screenshots/webfont-rust-lang.png` | https://www.rust-lang.org/ | ok | 1,069.564 | 9 | 45 | 3 | 3,146,804 |
| `docs/screenshots/error-page.png` | http://127.0.0.1:1/ | error (`connect`, refused) | 34.113 | — | — | 0 | 3,146,804 |
| `docs/screenshots/loading-state.png` | http://127.0.0.1:18765/slow | loading | 30.915 | — | — | 0 | 3,146,804 |

Every PNG is 1024×768 RGBA8. Each has a matching `.txt` summary from the
tool. Times are one-run wall-clock observations, not benchmarks. Every PNG
reports `embedded_default_fonts: ready`.

### Visual inspection notes (2026-12-16)

All six PNGs were opened and inspected:

- **Chrome:** one left edge for tab strip and transport controls; brand rail
  at 16px; active tab is legible with orange underline, inactive `New Tab`
  is clearly dimmer; close `×` and `+` controls do not clip; wordmark `V` is
  orange and `ANTA` is ink; address labels/URLs fit at 1024px; status text
  is readable and baseline-aligned; focus ring and loading bar are visible in
  `loading-state.png`; error page has one centered left edge for all text and
  the Retry button.
- **Plain pages:** `plain-example.png` and `plain-gnu.png` report
  `fonts_loaded: 0` and render page text with the embedded Space Grotesk face
  (smooth outlines, not 5×7 blocks). `plain-hacker-news.png` likewise has no
  web font and shows real glyphs.
- **Web-font page:** `webfont-rust-lang.png` reports 45 loaded faces and
  uses them, confirming bundled defaults do not displace author web fonts.
  The rust-lang page layout itself still shows existing engine limits (image
  scaling/overlap, footer line wrapping); that is a page-layout compatibility
  gap, not chrome or default-font fallback.
- **Error/loading:** `error-page.png` shows the network error heading, URL,
  detail, guidance, Retry and F5 hint; `loading-state.png` shows the orange
  loading bar, focused address ring, caret and `Loading...` status.

## 7. Remaining gaps and unverified parts

- The winit window/GPU path still compiles and passes clippy but was **not
  executed** on this display-less VM (no window observed). Chrome pixel proof
  comes from the CPU headless rasterizer; GPU font atlas and window painting
  are compile/lint-only.
- Rounded corners are strip-approximated and not anti-aliased; font glyphs are
  rasterized with coverage. There are no animations or transitions yet
  despite motion tokens; no chrome-wide keyboard focus traversal, no
  accessibility tree, and no tab drag/reorder or overflow scrolling.
- Chrome text is Latin-only from the bundled faces; the built-in bitmap font
  remains the last-resort fallback for glyphs outside the bundled coverage.
- Error Retry has default/hover/pressed states and the existing `F5` shortcut;
  it has no separate keyboard-focus ring because chrome focus traversal does
  not exist yet.
- PNG output is uncompressed stored-DEFLATE at 3,146,804 bytes per 1024×768
  frame (existing encoder behavior).
