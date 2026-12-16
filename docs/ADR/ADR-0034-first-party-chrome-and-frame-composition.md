# ADR-0034: First-party chrome and trusted frame composition

Status: **Accepted** (Phase 8, 2026-12-16)

## Context

The browser needs usable chrome: address bar, back/forward/reload, a multi-tab
strip, loading indicator, and plain error pages. Chrome must be trusted UI that
page content cannot cover or spoof, and it must be testable headlessly. The
brief forbids web runtimes/Tauri for UI and requires first-party rendering.

## Decision

1. Chrome is a toolkit-independent model in `vanta-browser/src/chrome.rs`:
   fixed CSS-pixel metrics (32 px tab strip, 40 px toolbar, 18 px status strip),
   computed rectangles for tabs, close buttons, new-tab button, navigation
   buttons, address field, page viewport, and status strip, plus hit testing.
2. Chrome and page are composed by `vanta-browser/src/compose.rs` into one
   window `DisplayList`:
   - chrome fills/borders/text are emitted first;
   - page content is emitted inside `PushClip(page_viewport)` with page
     commands translated by `(0, chrome_height - scroll_y)`;
   - page background is painted only inside the page clip;
   - trusted error pages and a new-tab hint are drawn by the browser in the
     page viewport when no page is displayed.
3. Chrome text uses the Phase 5 built-in bitmap font through `TextRun`
   commands and measured truncation; all chrome colors, labels, and layout are
   first-party constants.
4. Error pages are drawn by the browser from `LoadError` values (typed network,
   HTTP status, invalid address, internal). They never render untrusted page
   HTML, and headings are selected from error class (TLS failures say
   `Secure connection failed`, unreachable hosts say `This site cannot be
   reached`, etc.).
5. Page styling uses the same Phase 3–5 pipeline: default user-agent sheet,
   author `<link>` stylesheets loaded by `vanta-loader`, and inline `<style>`
   elements collected in document order by `PageView` (adding inline style
   application without changing the Phase 7 loader contract/tests). Then
   `compute_styles` → `layout_document` → `build_display_list`.
6. Loading state and one damage rectangle per affected region drive repaint:
   full window for navigation/tab/resize/error, page viewport for page
   interaction/scroll, address field for editing, chrome strip on loading
   changes. Headless paint uses `Canvas::paint_scaled` or
   `paint_dirty_scaled`.

## Alternatives considered

- **HTML/CSS chrome rendered through the engine:** would require a full browser
  UI runtime beyond the brief and expand the trusted computing base; the brief
  requires first-party chrome drawn by us, and simple native display-list
  chrome is smaller and unambiguous. Rejected.
- **Separate child window/surface for chrome:** adds platform complexity and
  compositing coordination, while a single clipped display list enforces page
  cannot draw over chrome structurally. Rejected.
- **Letting the page display list render at window origin under chrome without
  clipping:** would allow page fills to cover trusted UI and would break
  scrolling/error placement. Clipping and translation are mandatory.
- **Adding inline `<style>` support to `vanta-loader`:** would change the
  Phase 7 loader result contract and break existing loader test expectations
  that count only fetched stylesheets. Collecting inline style blocks in the
  browser `PageView` keeps the loader contract stable while making real pages
  with `<style>` work. Documented limitation: ordering relative to fetched
  sheets is handled by walking document order, but dynamically inserted style
  elements are not tracked after load.

## Consequences

- Chrome hit testing, address editing, tab actions, loading bar, and error page
  output are testable via `DisplayList` inspection and CPU pixels without a
  display.
- Chrome is a simple visual design (flat rectangles, built-in bitmap font, no
  icons beyond ASCII glyphs, no rounded corners, no accessibility tree).
- Page content cannot paint into chrome because the page clip excludes all
  chrome rectangles.
- Chrome geometry is fixed at the top/bottom; small windows shrink the page
  viewport rather than resizing chrome, and many tabs can overflow the strip
  (width clamped; no tab scrolling).
- Error page text wrapping is character-advance based on the built-in ASCII
  font; non-ASCII URLs are displayed with missing glyphs (no font fallback).
