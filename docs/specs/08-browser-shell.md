# Subsystem specification: Browser window and shell (Phase 8)

Status: **implemented for the documented Phase 8 scope, with the Phase 11
visual rebuild** (2026-12-16). This specification describes the code that
exists in `vanta-storage`,
`vanta-browser`, `vanta-app`, the renderer surface presenter, the loader
two-phase fetch helpers, and the unified DOM/JavaScript event dispatch path.
It narrows the broader planned scope in [09-browser.md](09-browser.md) and
[08-storage.md](08-storage.md); those files list items that remain future
work.

## 1. Purpose and ownership

- **`vanta-storage`** owns the SQLite profile database. Phase 8 stores only
  browsing history and the session tab set.
- **`vanta-browser`** is UI-toolkit independent. It owns tabs, per-tab
  navigation/history state, loading/error state, address-bar editing, chrome
  geometry and hit testing, frame composition, unified host event dispatch,
  SQLite calls, the navigation worker channel, and headless CPU painting. It
  does not depend on `winit`.
- **`vanta-app`** owns the `winit` event loop, window creation, input mapping,
  wake-to-redraw scheduling, and calls to the renderer's
  `SurfacePresenter`. It contains no HTML/CSS/JS/network/SQLite logic.
- **`vanta-renderer`** owns `wgpu` completely. `SurfacePresenter` wraps window
  creation, surface/device setup, and display-list presentation; `wgpu` types
  never leave the renderer crate.
- **`vanta-loader`** provides two-phase fetch helpers (`fetch_document`,
  `prepare_document`, `fetch_resources`, `assemble_page`) so network work runs
  on a worker while DOM/JS/storage stay on the UI thread. Its synchronous
  `PageLoader::load_url` behavior is unchanged.
- **`vanta-dom` and `vanta-js`** expose host-coordinated dispatch hooks so one
  event path invokes Rust DOM listeners and JavaScript listeners with shared
  target, phase, cancellation, and propagation state.

## 2. Window and event loop

- The runnable binary is `vanta` (built from the root package, delegating to
  `vanta_app::run_cli`) with usage:
  `vanta [--profile PATH] [--no-restore] [--gpu-selfcheck] [URL]`.
- Default profile path: `$VANTA_PROFILE_DIR/profile.sqlite3` if set, else
  `$XDG_DATA_HOME/vanta/profile.sqlite3`, else
  `$HOME/.local/share/vanta/profile.sqlite3`, else `./vanta-profile.sqlite3`.
  `--profile` overrides it. `--no-restore` ignores saved session tabs.
- The winit event loop uses `ControlFlow::Wait`. Redraws are requested only
  when the session has damage (input, resize, worker wake with a state change,
  or surface recovery). No continuous frame loop or timer runs while idle.
- Window events mapped by `vanta-app`:
  - `CloseRequested` exits.
  - `Resized` / `ScaleFactorChanged` resize the surface and session in CSS
    pixels (`physical / scale_factor`) and mark the full window damaged.
  - `RedrawRequested` takes pending damage (`BrowserSession::take_present_frame`)
    and presents the composed display list through `SurfacePresenter::present`.
    If no damage is pending, nothing is drawn.
  - `CursorMoved`, `CursorLeft`, `MouseInput` (left button), `MouseWheel`
    (line delta × 40 or physical pixel delta divided by scale) map to session
    pointer and wheel methods in CSS coordinates.
  - `ModifiersChanged` and `KeyboardInput` map logical keys and text to
    session key/text methods. Plain text comes from `KeyEvent::text`;
    `Ime::Commit` is also accepted. IME preedit composition is not implemented.
  - `Focused`/`CursorEntered`/touch/clipboard events are not handled beyond
    the mappings above.
- Worker wakeups use `EventLoopProxy<UserEvent>::send_event(UserEvent::Wake)`.
  On wake, `BrowserSession::poll` drains results and requests a redraw only
  if state/damage changed.
- Window creation, GPU adapter/surface creation, and event-loop failures return
  an error message and nonzero exit status. **Phase 16:** if GPU/surface setup
  fails, the shell logs `GPU window device unavailable (...); falling back to
  the CPU renderer for the whole window (chrome and page)` and uses
  `CpuPresenter` (CPU-painted whole frame presented via softbuffer) instead of
  broken output; `--gpu-selfcheck` renders/readbacks the GPU test frame,
  compares with CPU, and writes `docs/screenshots/window-gpu.png` on an adapter.
  See [../WINDOW.md](../WINDOW.md).

### Build-VM verification boundary

The build VM has no display server (`DISPLAY`, `WAYLAND_DISPLAY`, and
`WAYLAND_SOCKET` are unset), so `vanta` exits before creating a window with
`cannot create window event loop: ...`. The window path compiles, passes
clippy, and is exercised only through the headless browser session and CPU
rasterizer. **No window was opened, viewed, or measured on this machine.**
Keyboard shortcuts, pointer/IME mapping in `vanta-app`, surface presentation,
and GPU pixel output remain runtime-unverified.

## 3. First-party chrome and frame composition

Chrome is first-party data constructed as `DisplayList` commands in
`vanta-browser/src/compose.rs` (with top-bar paint in
`chrome_bars.rs` and shared paint helpers in `chrome_paint.rs`); it is never a web page and never uses a web runtime.
Every colour, type size, spacing step and radius comes from
`vanta-browser/src/theme.rs`. See [../CHROME_DESIGN.md](../CHROME_DESIGN.md)
for the token tables, the pre-Phase-11 audit, and screenshot evidence.

Geometry (`chrome.rs`, CSS pixels relative to window top-left):

- Brand rail: 104 px on the left with the orange `V` + ink `ANTA` wordmark.
- Tab strip: 32 px, starting after the brand rail at 8 px inset. Each tab has
  a body rect, rounded surface, active orange underline, and a 20×20 close
  button; a 28 px new-tab button (`+`) follows the last tab. Tab widths shrink
  with tab count and clamp to 72–200 px.
- Toolbar: 40 px (`TOP_CHROME_HEIGHT` = 72 px) with 32×32 Back/Forward
  controls, a geometric Reload control, and a 32 px-high rounded address field
  with a connection-state indicator (`SECURE`, `NOT SECURE`,
  `INVALID ADDRESS`), mono URL, placeholder/caret, hover border, and a 2 px
  orange focus ring plus soft halo while editing.
- Page viewport: `(0, 72, width, height - 72 - 24)`.
- Status strip: 24 px at the bottom with 11 px JetBrains Mono text and a
  semantic status dot. It shows loading, ready/new-tab state, load-failure
  summary, page render diagnostics, or the storage-disabled notice.
- Error page: centered container max 560 px with category label, heading,
  URL, `WHAT HAPPENED` detail, `WHAT TO DO` guidance, 104×40 `Retry` button,
  and `or press F5` hint. `ChromeHit::Retry` is hit-tested only on error pages;
  clicking it calls the existing reload path.

Composition:

- Full-window `DisplayList` background is `COLOR_BG`; chrome fills, labels,
  address field, controls, loading bar, and status text are emitted first.
- Page content is emitted under `PushClip(content_rect)`. Page commands from
  `build_display_list` are translated by `(content.x, content.y - scroll_y)`
  and keep balanced clips. Page commands therefore cannot draw over chrome.
- Loading indicator: a 2 px orange (`COLOR_ACCENT`) bar at the bottom of the
  toolbar while the active tab is loading.
- Active tab page is `PageView` (DOM, runtime, stylesheets, layout, display
  list, `scroll_y`, hover/focus/active state). Author stylesheets include
  fetched `<link rel=stylesheet>` results and inline `<style>` elements in
  document order; the default user-agent stylesheet precedes them and sets
  `html { font-family: "Space Grotesk", sans-serif; }` and monospace elements
  to JetBrains Mono. `compute_styles`, `layout_document`, and
  `build_display_list` run on load, resize, and after page events.
- Trusted error pages are drawn in the page viewport when a tab has a
  `LoadError`. They contain a category label, heading, URL/input when known,
  what-happened detail, what-to-do guidance, a Retry button and an F5 hint;
  page content is absent.
- Chrome and page text is emitted as real `TextRun`s naming bundled Space
  Grotesk or JetBrains Mono faces (`vanta-font::bundled`, embedded with
  `include_bytes!`); long chrome strings are truncated with `…` using real
  font advances. The 5×7 bitmap font remains only as the renderer's
  last-resort fallback when no face is available. No font file is read from
  disk at runtime.
- Tabs, close buttons, new-tab, transport, reload, address bar and Retry
  render default/hover/pressed states; Back/Forward render a disabled state
  when no history exists; the address bar renders focus/editing state.
  Chrome-wide keyboard focus traversal and motion tweening are not
  implemented.

## 4. Navigation state machine and tabs

- Each tab has a stable session-local id, title, requested URL, loaded URL,
  per-tab URL history `Vec<String>` plus index, state
  (`Blank`, `Restored`, `Loading(job_id)`, `Loaded`, `Error`), optional
  `LoadError`, and optional `PageView`.
- Starting a navigation truncates forward history when it is a new navigation,
  pushes the requested URL, and starts a job with a monotonic `job_id` and
  pending record keyed by `job_id`. Back/forward/reload reuse the current
  history entry.
- Worker protocol (sequential, plain `Send` data):
  1. UI sends `FetchDocument { job_id, url }` to the navigation thread.
  2. Worker returns `FetchedDocument` (final URL, status, timing, bytes,
     decoded HTML) or `NetworkError`. **Phase 16:** the worker initializes
     `PageLoader` once and keeps its typed initialization error for every
     document/resource response instead of replacing it with a generic
     placeholder. Individual malformed platform certificates are skipped while
     usable system roots remain; an empty usable store still returns a typed
     `TrustStore` error. Error pages therefore show the real DNS/TLS/connection/
     timeout/trust-store reason.
  3. UI parses HTML and plans resource fetches/stylesheets/scripts; if there
     are subresources it sends `FetchResources { job_id, plan }` and retains
     the non-`Send` prepared document on the UI thread.
  4. Worker returns `Vec<FetchOutcome>` (fetched text, HTTP status, network, or
     decode failure).
  5. UI parses CSS, runs scripts, and builds `LoadedPage` via
     `vanta_loader::assemble_page`.
- Completions are applied only if the pending job exists and its tab is still
  in `Loading(job_id)`; stale results (after another navigation, close, or
  error) are discarded. The in-flight blocking network call cannot be
  cancelled; a new navigation waits behind it in the worker queue (documented
  gap).
- HTTP status ≥ 400 for the document shows an `HttpStatus` error page; 2xx
  loads the document. Subresource failures are recorded in
  `LoadedPage::errors` and do not replace the page with an error page.
- A failed or invalid load clears the page view and sets an error state. The
  error page shows the typed `LoadError` display string under `WHAT HAPPENED`
  (up to four wrapped lines, ellipsized only if still longer), so a screenshot
  identifies the actual failure reason.
- Successful load sets the final redirect URL and document title, updates the
  current per-tab history entry to the final URL, appends a profile history
  row, and saves the session tabs.
- `open_url` accepts full URLs and host-like text (prefixes `http://` when no
  scheme is present); invalid input shows an `InvalidUrl` error page without a
  network request. There is no search engine integration.
- Link activation: an uncanceled `click` on an `<a href>` descendant resolves
  the href against the page's final URL and starts a navigation. JavaScript or
  Rust listeners can cancel the click; cancellation suppresses navigation.
- Tabs: `open_new_tab`, `select_tab`, `close_tab`, `open_url_in_new_tab`.
  Restored tabs load lazily when selected; the initially active restored tab
  loads at startup. Closing the last tab leaves a blank tab. Closing a tab
  drops its page and session entry; stale worker results for its id are
  ignored.
- Address bar: clicking it or `Ctrl+L` focuses it with all text selected;
  `text_input` replaces or inserts text; Backspace/Delete/Left/Right/Home/End
  edit; Enter commits; Escape reverts. `Ctrl+T`, `Ctrl+W`, `Ctrl+R`/`F5`,
  `Alt+Left/Right`, and `Ctrl+Tab` are trusted shell shortcuts when the
  address bar is not editing. Page keydown events do not trigger them.

## 5. Unified host event model

- `Runtime::dispatch_host_event(doc, target, &HostEventInit)` traverses the
  event path once (capture, target, bubble). At each node it invokes Rust DOM
  listeners through `Document::invoke_event_listeners_at`, synchronizes
  `preventDefault`/`stopPropagation`/`stopImmediatePropagation` state, then
  invokes JavaScript listeners through `vanta-js` `invoke_listeners`.
  `Event::set_host_dispatch_state`, `mark_canceled`, and
  `finish_host_dispatch` expose only the state hooks needed for this.
- `HostEventInit` sets event type, bubbles, cancelable, and own properties
  `clientX`, `clientY`, `deltaY`, `key`, `data` on the JavaScript event
  object. Rust listeners see the same `Event` target/phase/cancellation.
- Page routing in `PageView`:
  - Pointer coordinates are page-viewport CSS pixels. Hit testing scans
    `LayoutTree::paint_order` in reverse for the first box containing the
    point in document coordinates; text/anonymous boxes map to the nearest
    element ancestor.
  - `mousemove` updates `:hover` (including ancestors) and dispatches.
  - `mousedown` sets `:active` and focus (focusable elements: `input`,
    `textarea`, `button`, `select`, `a[href]`), dispatches `blur`/`focus` on
    change, then dispatches `mousedown`.
  - `mouseup` dispatches; when press and release hit the same element, it
    dispatches `click` and activates links if not canceled.
  - `wheel` dispatches a cancelable event; if not canceled it adds `delta_y`
    to `scroll_y`, clamped to the maximum box bottom minus viewport height.
  - `keydown` targets the focused element or the document element.
  - `input` targets the focused element with `data` text.
  - After page events, styles/layout/display list are recomputed.
- Shell clicks are handled on mouse release when press and release hit the
  same chrome control; chrome actions mark appropriate damage:
  full window for tab changes/navigation/error/resize, page viewport for page
  events and scroll, address-field rect for editing/typing (plus chrome on
  loading state changes).
- Damage is painted headlessly with full `Canvas::paint_scaled` when the
  damage covers the window, otherwise `Canvas::paint_dirty_scaled` clipped to
  merged damage rectangles. GPU presentation redraws the composed list when
  damage is present (no GPU partial repaint). Idle sessions issue no redraws.

## 6. Persistence

SQLite schema version 1 (`PRAGMA user_version = 1`, ADR-0036):

- `history (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL,
  title TEXT NOT NULL, visited_at_ms INTEGER NOT NULL)` with index
  `(visited_at_ms DESC, id DESC)`.
- `session_tabs (position INTEGER PRIMARY KEY, url TEXT, title TEXT NOT NULL
  DEFAULT '', active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0,1)))`.
- Open runs busy timeout (2 s), enables foreign keys, rejects unsupported
  schema versions, runs `PRAGMA integrity_check`, and creates schema v1 in a
  transaction when the version is 0. All values are bound parameters.
- Profile open failure (corrupt bytes, permission/I/O, newer schema, invalid
  saved session) disables storage for the session, records the error, shows
  `Profile storage disabled: ...` in the status strip, and browsing continues
  in memory without overwriting the profile. It does not silently delete or
  reset the file.
- History rows are appended only on successful document loads (final URL,
  page title, Unix milliseconds). Session snapshots are replaced in a
  transaction on tab/navigation/load changes with ordered positions and one
  active flag. No cookies, cache, bookmarks, settings, downloads, credentials,
  or page storage are persisted.

## 7. Error handling

- Network/DNS/connect/timeout/TLS errors show a trusted error page with an
  appropriate heading (`Secure connection failed` for TLS/trust-store errors,
  `This site cannot be reached` for connect/DNS/timeout, otherwise
  `This page could not be loaded`) and the typed `NetworkError` text.
- HTTP document status ≥ 400 shows `The server returned an error` with URL and
  status. Invalid address text shows `This address is not valid` with reason.
- Internal worker/loader failures show `The browser could not start this
  load`. Renderer/canvas errors return `BrowserError` to the caller; the app
  reports them and exits.
- Page style/layout failures are recorded in `PageView::rebuild_error` and
  shown in the status strip as a render error; the tab remains usable.
- Storage failures after open are recorded in `storage_error` and shown in the
  status strip; the session continues.
- Worker spawning failure does not panic: navigations fail with a typed
  internal error page.

## 8. Testing and benchmarks

- `vanta-headless` renders the complete window (chrome + page) to a 1024×768
  PNG with a `.txt` summary. Phase 11 adds `--capture loading` (render before
  navigation settles), `--focus-address`, `--extra-new-tab` (background tab
  for active/inactive tab captures), and the `embedded_default_fonts` summary
  line. Evidence is under `docs/screenshots/`; see
  [../CHROME_DESIGN.md](../CHROME_DESIGN.md).
- `tests/chrome_phase11.rs` (4 tests, local HTTP only): embedded font defaults
  on a plain page with no web font, chrome/page families, zero missing glyphs,
  real advances; error page labels/guidance/Retry layout and click-to-reload;
  loading bar and focused address ring pixels; token contrast and geometry.
- `tests/browser_phase8.rs` (10 tests, local HTTP/raw TCP servers only):
  headless navigation/CSS/JS mutation/layout/chrome/page pixel checks; unified
  Rust+JS event dispatch and cancellation/stop propagation; window click to
  page scripts, Rust listeners, link activation, text input focus/input event;
  link navigation, back/forward via chrome buttons, reload; canceled link
  click; address bar editing, new tab/select/close, loading indicator pixels,
  invalid-address error page; network-refused and TLS handshake failure pages
  with typed classes and headings; SQLite session/history persistence and lazy
  restored tabs; corrupt profile notice while navigation works; wheel scroll
  with `preventDefault`, partial address damage, resize/full repaint.
- `tests/storage_phase8.rs` (2 tests) plus `vanta-storage` unit tests (6):
  history/session roundtrip, ordering, validation, file reopen, corruption,
  newer schema rejection, injection-like text, integrity checks.
- Existing Phase 7 loader tests continue to pass after the two-phase helper
  refactor.
- `benches/phase8.rs` (`cargo bench --bench phase8`) measures headless startup
  to first full frame, loopback navigation to first layout, and full/dirty
  repaint costs; numbers are recorded in `docs/PERFORMANCE.md`.

## 9. Known Phase 8 gaps

- Window/GPU path not executed on the build VM; no interactive visual review
  of an open window, idle CPU, real startup, or memory-per-tab measurements;
  no Windows/macOS window
  backend feature validation.
- No stop button/cancellation of in-flight network; worker is sequential; one
  window only; no tab reorder/drag, no history/bookmarks/settings/downloads
  UI, no private profile windows, no search provider, no persistent cookies or
  cache, no zoom, no clipboard, no context menus, no accessibility tree.
- No favicons or image/font resource loading in the browser shell; page
  images render as placeholders (or require an external image store, which the
  shell leaves empty).
- Inline style collection in `PageView` supports `<style>` and loaded
  `<link>`; CSS `@import`, dynamic stylesheet loading, and full cascade order
  for unusual mixed markup are not implemented. Classes do not update for
  dynamically inserted style elements after load.
- Unified event dispatch order at one node runs Rust listeners before JS
  listeners in each capture/non-capture group; DOM default actions are limited
  to link activation, focus/hover/active state, scrolling, and address-bar
  editing. Form submission, input value mutation, selection, keyboard scrolling
  and editable text controls are not implemented.
- JavaScript timers/microtasks run only during page assembly
  (`run_event_loop`), not on real wall-clock timers while the window is open;
  page scripts cannot schedule future redraws.
- Headless dirty page repaint still replays all commands clipped to the page
  viewport (the viewport is nearly the full window), so it is only slightly
  cheaper than a full repaint; GPU presentation is full-list on damage.
- No window or process isolation, site isolation, CSP, permissions, or
  sandbox; browser chrome boundaries are enforced by draw order/clipping only.

## 11. Phase 9 security integration update (2026-12-16)

- `vanta-loader` parses enforcing CSP from document headers and meta tags,
  screens planned stylesheets/scripts for CSP and mixed content, enforces
  `crossorigin` CORS responses, and logs typed violations to the console.
- Browser navigation passes link-click initiator site context for SameSite
  cookies; page views expose `localStorage`/`sessionStorage` scoped to the
  document origin with SQLite v2 persistence for localStorage.
- `vanta-headless` (root binary) loads real URLs over the TLS-verifying stack,
  renders a 1024×768 CPU PNG, and writes a text summary; the seven-page final
  run is in `docs/COMPATIBILITY_PHASE9.md`.
- Isolation remains single-process: no sandbox, site-isolated renderer, or
  permissions UI exists. CSP hash/strict-dynamic/report-only/frame-ancestors
  and inline style attributes are not enforced. See ADR-0037–ADR-0040.
