# Subsystem specification: Browser shell (`vanta-browser`, `vanta-app`)

Status: **partially implemented in Phase 8** (2026-12-16). The delivered
window, chrome, navigation, unified host events, SQLite history/session
persistence, headless session, binary options, and verification boundary are
specified in [08-browser-shell.md](08-browser-shell.md), with ADRs 0033–0036.

> **Implementation note (Phase 8):** `vanta-browser` (toolkit-independent
> session, tabs, address bar, chrome model, display-list composition, loading
> indicator, error pages, event dispatch, SQLite calls, headless paint) and
> `vanta-app` (winit event loop, input mapping, `SurfacePresenter` calls) are
> implemented, plus the `vanta` binary. Only the first window feature set was
> delivered: no bookmarks, downloads, private-profile windows, settings UI,
> history UI, developer-tools panels, search provider, find-in-page, zoom,
> clipboard/context menus, or accessibility tree. The winit/GPU window path
> compiled and passed clippy but was **not run** on the build VM (no display
> server or adapter); headless behavior was tested. The broader scope below is
> the long-term target, not a claim of current functionality.

## 1. Purpose and ownership

- `vanta-browser` owns browser-level state and behavior: windows/tabs model,
  navigation state machines, session history, back/forward, bookmarks,
  downloads, private profiles, settings, permission state integration,
  and developer diagnostics. It coordinates the engine crates.
- `vanta-app` owns the desktop shell: window creation and event handling via
  `winit`, input routing (keyboard, mouse, focus), browser chrome rendering
  (tab strip, address bar, navigation buttons, dialogs), and presentation of
  renderer frames. It communicates with `vanta-browser` through commands and
  update events.

Neither crate parses HTML, implements CSS/layout, runs JavaScript, performs
raw network I/O, or accesses SQLite directly. The app is not a web page and
must not use a web runtime for its own UI.

## 2. Scope and non-goals

Phase 8 scope:

- Window with a browser chrome area and one content viewport per active tab.
- Address bar with URL/text input, commit/cancel behavior, and navigation to
  entered URLs/search only through explicit policy (search provider is a
  configured setting; no hidden network calls).
- Navigation controls: back, forward, reload, stop; keyboard shortcuts and
  menu actions for these.
- Tabs: create, close, select, reorder if scheduled, per-tab title/favicon
  metadata with fallbacks, loading indicators, error state display.
- Session history per tab with push/replace/go/back/forward semantics,
  cancellation of in-flight navigation on new commits, and restoration of
  committed entries.
- Bookmarks management (add/open/remove/folders), settings UI for supported
  settings, downloads list with progress/cancel/open/remove actions.
- Private profile windows/tabs with clear visual indicator, isolated storage,
  and no history/bookmark pollution.
- Developer diagnostics surface: page errors/parse diagnostics summary,
  navigation/network timing, memory/performance counters where available,
  and an explicit about/version view. No remote telemetry.
- Permission prompt UI for permissions that actually exist in later phases;
  the browser owns the prompt and decision, not the page.

Non-goals: tab dragging between windows if unscheduled, extension UI,
sync, reader mode, print, DevTools protocol compatibility, multi-user OS
profile switching, and native accessibility tree integration until
explicitly scheduled (accessibility is still a requirement to plan, not to
claim).

## 3. Inputs, outputs, and interfaces

Inputs:

- Window/input events from `vanta-app` (resize, close, keyboard, pointer,
  scroll, focus, IME/text composition as supported).
- User commands from chrome UI (navigate, back, forward, reload, stop, new
  tab, close tab, bookmark, download actions, settings changes).
- Page events from engine crates: load/commit/error status, title changes,
  DOM ready state, renderer frame/damage updates, script dialogs if later
  supported, permission requests.
- Network responses/errors through `vanta-network`.
- Storage query results through `vanta-storage`.

Outputs:

- Commands to engine crates: start/cancel navigation, resize viewport,
  dispatch input to page content, evaluate script when Phase 6 exists.
- Chrome view state and draw instructions for `vanta-app` chrome rendering.
- Commands to storage, network, and renderer through their public interfaces.
- User-visible error/diagnostic surfaces without leaking secrets.
- Download side effects only after explicit user action and validated
  destination paths.

Interfaces:

- `vanta-browser` is UI-toolkit independent. It exposes a session/tab model,
  command handlers, and state snapshots/notifications. `vanta-app` maps
  `winit` events into these commands and renders chrome from the model.
- The content viewport is a rectangle provided to the renderer; browser chrome
  and page content are composed by the app/renderer boundary without letting
  page content draw over trusted browser UI.
- Navigation is an explicit state machine per tab. A tab has one active
  navigation attempt at a time; cancellation and replacement are explicit.
- Page content cannot send commands to browser chrome, trigger downloads
  without user-visible policy, or control the address bar.

## 4. Invariants

- Browser chrome is always drawn in a trusted layer above page content; page
  pixels cannot cover or spoof the address bar, tab strip, permission prompts,
  or private-profile indicator.
- The committed URL/origin displayed by trusted chrome matches the active
  document's origin from the network/document pipeline. Untrusted page titles
  are displayed as text only and cannot inject UI commands.
- History entries are committed only when a navigation commits. A cancelled or
  failed navigation does not silently replace the current committed entry
  unless it is an explicit error page for that URL.
- Back/forward traversal moves through the tab's session history
  deterministically and updates the viewport.
- A closed tab cancels its in-flight navigation and releases page resources.
- Private profile tabs do not write history, cookies, cache, or bookmarks to
  normal profiles. Visual private indicator is shown for the window/tab.
- Downloads are written only to validated, user-approved paths; filenames are
  sanitized and contained in the chosen directory; downloads never auto-run.
- The UI thread owns chrome state and renderer surface presentation; blocking
  disk/network work is off the UI thread and returns through messages.
- Settings changes take effect through explicit subscriptions, not by global
  mutable state.
- All user-visible error states are reachable from real errors; no fake
  progress or hardcoded sample content.

## 5. Standards references

- WHATWG HTML: navigation/history concepts, origin display expectations, and
  scripting/event-loop interaction in later phases.
- WHATWG URL Standard for address-bar parsing through `vanta-network`.
- RFC 6265bis (private/profile cookie behavior via network/storage).
- Platform accessibility guidance (WCAG principles, OS accessibility APIs) as
  a design target for future accessibility work; no conformance claim yet.
- No Internet Explorer/Chromium UI conventions are required beyond familiar
  browser behavior; no existing browser runtime is embedded.

## 6. Error handling

- Navigation errors (DNS, TLS, network, policy block, renderer failure) show a
  browser-owned error view for the attempted URL, with the URL and error class
  visible. The view must not be styled to impersonate the destination page.
- Invalid address-bar input is handled explicitly: search only if configured,
  otherwise show an invalid-URL error. User input is never passed raw to the
  network.
- Renderer initialization failure is reported to the user with actionable
  text; no blank window pretending success.
- Storage failure disables the affected persisted feature and informs the
  user/diagnostics; browsing continues where safe.
- Download failures/cancellation update download state with error codes and
  keep partial files handled per documented policy (for example `.part`
  naming and cleanup on cancel).
- Uncaught page errors/diagnostics are collected for the diagnostics view;
  dialogs that would block the UI require explicit design review.
- Unknown commands or stale async responses (for example navigation completion
  for a cancelled tab) are ignored with debug diagnostics, not applied to the
  wrong tab.

## 7. Security considerations

- **UI trust:** browser chrome, permission prompts, error pages, and security
  indicators are trusted UI rendered by VANTA, never by page content. Pages
  cannot draw into chrome regions.
- **Origin display:** the address bar shows the actual committed URL with clear
  origin formatting. IDN/punycode and confusing-character handling are
  planned; no misleading simplification. TLS state comes only from the
  network verifier.
- **Private profiles:** clear indicator, no writes to normal profile storage,
  isolated cookies/cache/history, downloads still require explicit user
  action and are stored only where the user chooses.
- **Downloads/open:** sanitize filenames, reject traversal, require explicit
  action to open, and never execute downloaded files automatically. External
  protocol handlers require policy and confirmation.
- **Input to page:** keyboard/mouse events are routed only to the active
  content area with focus rules; trusted shortcuts cannot be triggered by page
  JavaScript.
- **Permission UI:** future permission decisions are made in browser UI and
  bound to an origin; pages cannot grant themselves permissions or fake
  prompts.
- **Diagnostics/logging:** do not display or log cookies, auth headers, or
  private-profile data; redact URLs only where policy requires, preserving
  enough for user diagnosis.
- **Startup/update:** no hidden network requests for telemetry or updates in
  Phase 8; any update mechanism needs its own security design and consent.
- No `unsafe` in browser logic; `winit`/renderer platform boundary rules apply
  to the app.

## 8. Dependencies

- `vanta-app`: `vanta-browser`, `vanta-renderer`, `winit` (window/event loop),
  and the renderer's display mechanism for chrome if it uses the GPU pipeline.
  Direct `wgpu` use stays in `vanta-renderer`.
- `vanta-browser`: `vanta-html`, `vanta-dom`, later `vanta-style`,
  `vanta-layout`, `vanta-js`, `vanta-network`, `vanta-storage`, and renderer
  view interfaces. It must not depend on `winit` types.
- Persistence and networking occur only through their crate interfaces.

## 9. Test strategy

- Unit tests for navigation state machine, history push/replace/go/back/forward,
  tab lifecycle, cancellation races, stale-event rejection, bookmark/settings
  models, private-profile isolation flags, download state machine, URL-bar
  input decision logic, and filename sanitization.
- Integration tests with mock engine/network/storage services to verify tab
  and window coordination without needing a GPU or real network.
- UI logic tests for keyboard shortcuts, focus routing, and chrome state
  rendering inputs. Browser chrome visual inspection is manual/automated where
  the environment supports a window; unviewed UI is reported as unverified.
- Error-state tests: every network/TLS/renderer error path produces an
  explicit browser error view/state.
- Security tests: page content cannot affect chrome rectangles; address-bar
  origin comes from committed document metadata; private-profile writes are
  absent from normal stores; download paths cannot escape destination.
- Performance benchmarks: startup to first window, new-tab time, navigation
  overhead, memory per tab, idle CPU with chrome and content idle.
- Accessibility checks are planned with explicit scope; no claim before work
  and review exist.

## 10. Phase status and failure modes

Phase status: **implemented for documented Phase 8–9 scope** (2026-12-16);
window/GPU runtime remains unverified on the display-less build VM.

| Failure | Detection | Handling |
| --- | --- | --- |
| Page spoofs browser UI | Chrome rendered above content; UI tests | Page content is clipped to viewport; chrome never drawn by page |
| Address bar shows wrong origin | Navigation state tests | Display URL/origin from committed document metadata only |
| Stale async completion updates wrong tab | Cancellation/version tests | Per-navigation IDs; ignore stale completions |
| Private data leaks to normal profile | Isolation tests | Ephemeral stores and no persistence calls for private tabs |
| Malicious download filename escapes directory | Path sanitization tests | Sanitize name, reject traversal, contain under chosen directory |
| UI freezes on network/storage work | Profiling and architecture rules | Move blocking work to workers; UI uses messages |
| Renderer failure leaves blank window | Error propagation tests | Show explicit error state; report diagnostics |
| Hidden network request on startup | Network trace/tests | No telemetry/update calls; all requests originate from user navigation |

## 11. Phase 9 browser update (2026-12-16)

- Navigation/subresource requests carry SameSite cookie contexts (document
  site for subresources; initiating page site for page link clicks). The
  worker fetches resources with CORS/preflight metadata and response headers;
  CSP/CORS/mixed-content checks are applied in loader planning and assembly.
- `PageView` enforces CSP for inline `<style>` elements (nonce-aware) and
  reports violations to the JS console and `LoadedPage::errors`.
- Origin Web Storage is installed into page runtimes from a shared
  `SharedWebStorage` backend; `localStorage` persists per origin in SQLite v2
  and `sessionStorage` is per browser session. `window.isSecureContext` is
  exposed.
- Headless real-URL tool `vanta-headless` is in `src/bin/vanta-headless.rs`;
  results are in `docs/COMPATIBILITY_PHASE9.md`.
- Browser/security limits: single process, no sandbox/site isolation, no
  permissions UI/prompts, no JS fetch/XHR, no frame/iframe support, and CSP
  inline style attributes are not enforced. See
  `docs/specs/09-security-and-real-sites.md` and `docs/KNOWN_GAPS.md`.
