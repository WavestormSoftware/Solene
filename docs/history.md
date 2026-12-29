# Solene history

Last updated: 28 December 2026.

## Pins

| Component | Pin | Commit | Date |
|---|---|---|---|
| Ladybird | `2026.52.0` | `839165a3e293f736395ac4268ce3c5ea1f489e99` | tag `2026.52.0` |
| Rune | `dev` | `46d482a99c575cacd11a435662526dd2b35d618f` | 2026-12-27T14:35:43Z |

Rune pin commit message: `feat(rune-cli): add profile-guided startup splitting to rune split (#12762) (#12780)`.
The Rune skill was copied from `skills/rune/SKILL.md` at that commit
(sha256 `363ea9e83f469b2b60831c488b102c1c311b27278ec4bc5a14614a1843740b35`).

## Setup checks

- System: Artix Linux, x86-64, glibc 2.44, 32 cores, 30 GiB RAM, 382 GiB free on `/home`.
- Toolchain: `rust-toolchain.toml` pins Rust 1.99.0 with rust-analyzer, rustfmt and clippy; 1.98.0 and 1.99.0 toolchains are installed. clangd 23.1.7, cmake, ninja, zstd, gh (authenticated as `Damianttje`).
- `opencode.json`: valid JSON and valid against the OpenCode v2.6.7 config schema (`https://opencode.ai/config.json`).
- Language servers: `rust-analyzer` and `clangd` both answered an LSP `initialize` request.
- `rune` CLI installed from the pinned commit: `rune 0.0.1 (46d482a99c57)`. Its MCP entry is enabled in `opencode.json` and verified connected on a live `--inspect-socket`.

## Phase 0: engine SDK

**Gate passed on Artix Linux (glibc 2.44), 27 Dec 2026.** Current engine key:
`cd1fb1dde71a6beef22314cbd402ddc486cc0159dc7de2e47dee594fc48e7e70`. Image pin:
Fedora 43 by manifest-list digest (glibc 2.42, Qt 6.10.3). Key contract and SDK
layout are in `engine/README.md`; `engine/fix-sdk-headers.sh` is written from
scratch, runs after install, and is part of the key. CI run
[52151292141](https://github.com/WavestormSoftware/Solene/actions/runs/52151292141)
succeeded and published the SDK release asset. The cache was emptied, then
`cargo xtask engine fetch` verified checksum `5db5ae07…` and extracted the SDK
outside its build folder. Phase 1 followed on branch `phase-1`.

### Source-check findings (27 Dec 2026)

Contradictions between `plan.md` and the pinned sources, recorded in
`docs/api-notes.md`:

- `UI/Qt/Application.cpp` and `UI/Qt/RemoteView.cpp` are Hub IPC clients/proxies,
  not subclasses of `WebView::Application`/`ViewImplementation`. Real examples:
  `Services/Hub/Application.h`, `Services/Hub/View.h`,
  `Tests/LibWebView/HeadlessTest.h`, `Libraries/LibWebView/HeadlessWebView.h`.
  Solene hosts LibWebView in its own process.
- Frame handoff: `ViewImplementation::backing_stores()` is public;
  `displayed_frame()->shared_image_buffer->linux_dmabuf_handle()` exposes the
  dma-buf with `USE_VULKAN_DMABUF_IMAGES`. `did_accept_presented_backing_store()`
  and `release_backing_store()` are protected virtuals to override in the view
  subclass. Rune exposes `NativeSurface::push_bytes(ByteFrame, u64)`,
  `NativeSurface::push_dmabuf(linux::Dmabuf, u64)`, `Dmabuf::on_read(...)` and
  `GpuFrame::on_release(...)`.
- Header install omissions include `RustFFI.h`, LibMediaCodecs FFI headers,
  `Services/RequestServer/SiteBinding.h`, `Compositor/*Endpoint.h` include path,
  and `LibWebView/BuildInformation.h`.
- Rune `dx` hot reload additionally requires `[features] hot` and the exact
  `dx 0.7.10`; Windows defaults to watch-and-restart.
- Rune MSRV matches `plan.md` (1.99), but the machine default Rust is 1.97.1;
  rustup has 1.99.0 available. A workspace `rust-toolchain.toml` is needed.
- Reference-project findings that need private names are recorded in `plan.md`.
- `.gitignore` keeps `plan.md` and `kickoff.md` private and untracked.

## Phase 1: UI on the mock engine

**Merged to `main` at `df99caf` and pushed (27 Dec 2026); phase 2 branched from
it.** Housekeeping commit added `/reference/` to
`.gitignore`, made `engine.yml` skip existing release assets (no `--clobber`),
smoke-test the packed SDK before publish, and set `persist-credentials: false`;
`plan.md` was corrected from `docs/api-notes.md`.

- Interfaces committed: `solene-core` IDs/state/config types, `solene-engine`
  Engine trait/commands/events/frames, `solene-ui` theme tokens, Rune workspace
  pins. Rune CLI `rune 0.0.1 (46d482a99c57)` installed; MCP enabled in
  `opencode.json` and verified connected (`✓ rune connected`) on a live
  `--inspect-socket`.
- `solene-core`: full TOML config parsing with 1-based line errors, validation,
  last-good retention and mtime reload; tabs/navigation state actions.
- `solene-engine` mock: async replies with request IDs, fake pages, slow loads
  with progress, CPU frames, errors, crashes, popups, history, resize, stop,
  close; `solene://newtab`, `solene://slow`, `solene://error`, `solene://crash`,
  `solene://popup`. 17 mock tests + 19 core tests.
- `solene-ui`: Rune window with custom 40 px titlebar/toolbar, address bar with
  host/full URL, suggestions, bookmark star, back/forward/reload, sidebar
  160–360 resizable/snaps to 200, collapsed 44 px rail, left/right, vertical
  tabs (32 px rows, 8 px radius, hover/active close, fade, pinned divider, New
  Tab row), page card with loading/error/crash/new-tab loaded mock page states,
  frameless hide/reveal, menus/extensions placeholders, full keyboard/focus
  labels. Neutral light/dark and Wavestorm themes; Lucide 1.96.0 icons (ISC +
  MIT notice in `THIRD_PARTY_NOTICES.md`); Solene split-sun logo from
  `solene-logos/`.
- Config reload verified live: changing `mode = "light"` to `"dark"` in the
  config file changed the inspect snapshot without restart; bad config shows a
  line-number banner and keeps the last good settings. `rune check --a11y`:
  no issues; reduced-motion tree reports `true`.
- `cargo xtask dev --mock` launches via `rune dev --manifest-path
  crates/solene/Cargo.toml` (watch-and-restart because `dx` 0.7.10 is absent)
  and passes `--inspect-socket` when `XDG_RUNTIME_DIR` is set; falls back to
  `cargo run`. Headless snapshot args go through `cargo run`.
- Headless gate images: 36 PNGs in `target/ui-check/` (ignored): all 10 states
  × 3 themes (1280×800 @2× = 2560×1600; small window 720×480 @2× = 1440×960) +
  6 supplementary states. `target/ui-check/README.md` lists commands.
- Phase 2 headless half: `bridge/` C ABI + `libsolene_bridge.so`, engine thread,
  `WebView::Application`/`ViewImplementation` host, create/close/navigate/
  resize, CPU frames, popups with replay, crash events, XDG restore, zygote/
  helper cleanup; `RealEngine` implements the fixed `Engine` trait behind the
  `real` feature; `real-smoke` passes (phase 2 connected it to the UI).
- Headless bridge test loads `https://example.com`, `https://wikipedia.org`,
  `https://github.com`, resizes Wikipedia to 900×700, closes a slow local page
  while loading, tests load failure/popup reject/accept/duplicate-engine/no
  descendants, saves PNGs (`target/bridge-smoke/`), quits cleanly with no
  `ladybird-*` processes. Reviewer re-check: no remaining blockers.

## Phase 2: real pages (gate complete; review fixes on `phase-2`)

Branch `phase-2` from main `df99caf`; the gate commit is `488926f`, followed by
the review-fix batch on the same branch. Run with `cargo xtask dev` (or
`cargo xtask dev --url <url>`); `cargo xtask dev --mock` still works without an
SDK. Default profile root is `~/.local/share/solene/profile`, overridden by
`SOLENE_PROFILE` or `--profile-dir`; `--url`/`SOLENE_URL`/a bare URL opens a
page at startup.

- Host mode: `solene_bridge_options.mode = SOLENE_BRIDGE_MODE_NORMAL` leaves
  `headless_mode` empty, SQL database on, `is_test_mode = No`, helper sandboxes
  on, and zygote on; `SOLENE_BRIDGE_MODE_SMOKE_TEST` keeps the old
  HeadlessMode::Test/IsTestMode::Yes path only for smoke tests. Normal mode
  passes `--profile-path=<profile>` in LibWebView args, so helpers read that
  profile with no `setenv` anywhere in the bridge.
- Process signals and engine lifetime: the bridge overrides
  `WebView::Application::quit_for_signal()` to emit
  `SOLENE_EVENT_SHUTDOWN_REQUESTED` instead of stopping the engine thread; the
  Rune poll loop calls `tx.quit()` so the normal `on_quit` path runs
  `engine.shutdown()`. `RealEngine` keeps an explicit strong `Arc` for the C
  callback `user_data`, catches unwinding panics at the FFI boundary and inside
  the wake callback, acknowledges malformed/rejected frame events through
  `ReleaseFrame`, and defers destroy to a helper thread when the last handle is
  dropped on the engine thread. Calling bridge shutdown from the engine thread
  returns `SOLENE_STATUS_INVALID_REQUEST` rather than self-joining.
- Normal-host verification: `real-smoke --normal` loads real pages with CPU
  frames, creates `<profile>/data/Ladybird.db` and
  `<profile>/config/Settings.json` with `crashReportSending: never` and
  `backgroundNetworking.enabled: false`, with no update-check files; helper
  sandboxes install `NoNewPrivs: 1` + `Seccomp: 2` on net, GPU, image and
  media helpers and the forked renderer (`net=3 gpu=1 render=2 zygote=1
  image=2 media=1`), with exactly one unsandboxed render zygote; shutdown
  leaves zero `ladybird-*` processes. It also sends SIGTERM to itself and
  observes `ShutdownRequested` while the engine stays alive, launches a second
  process on the same profile and asserts exit status 1 with the profile
  conflict message, and exercises the page clipboard round trip (page-owned
  write/read plus external `readText()` through the paste-confirmation
  callback). Smoke mode checks the same clipboard write/read path through
  LibWebView test mode, where external paste confirmation is auto-denied by
  design. The SDK is built with `LADYBIRD_ENABLE_UPDATE_CHECK=OFF` (no
  `UpdateChecker` symbols); site reports are never triggered. Normal profile
  paths from `SOLENE_PROFILE`, `--profile-dir` and the fallback are resolved
  to absolute paths before reaching the bridge; the bridge rejects NUL-bearing
  SDK paths and non-absolute, NUL-bearing or non-well-formed-UTF-8 profile
  paths, and a second process whose profile is already owned exits cleanly
  with status 1 (`profile is already in use`) instead of aborting on a null
  Settings.
- Real window and pages: CPU frames arrive in the bridge and move into Rune
  `NativeSurface` (`push_bytes`/`push_strided_bytes`; RGBA is swizzled to BGRA
  per padded row, and BGRx/RGBx are carried as opaque formats instead of being
  mislabelled premultiplied). Only the visible tab's frames are pushed; every
  emitted frame is released once, including frames for closed/hidden tabs, and
  the bridge keeps all outstanding frame IDs until released or until the view
  closes (no 256-frame eviction). Page viewport is measured on the page
  surface canvas (1078×758 at 1280×800 in the headless layout test), not the
  card chrome, and is resized with scale clamped to 1–2×;
  loading/error/crash/certificate pages render in the page card, and address
  bar/sidebar/tabs follow the real engine state.
- Input and IME: Rune pointer, wheel, keyboard, text/IME, cursor, focus and
  visibility flow through `crates/solene-ui/src/input_map.rs` and
  `state.rs/view/page.rs` to the bridge; held keys get synthetic key-up,
  held pointer gestures cancel to the view that received the press, and stray
  drag Move/Up events after tab switch/window focus loss/view close are
  suppressed. IME caret rectangles drive the Rune IME cursor, and cursor shape
  updates reach the page surface. Bridge handlers validate reserved fields,
  modifiers, UTF-8/WTF-8 input and reject hidden-view input, focus gains and
  clipboard copy/cut/paste with `SOLENE_STATUS_INVALID_REQUEST`.
- Everyday basics: `bridge/src/basics.cpp`, `crates/solene-ui/src/basics.rs`
  and `view/basics.rs` implement clipboard, visibility and alert/confirm/prompt
  dialogs. Copy/cut/paste and page clipboard events are wired both ways; the
  system clipboard is mirrored into the engine on Rune `on_clipboard_change`
  and on the first poll, and host clipboard updates also keep
  `WebView::Application::m_clipboard` in sync for page reads and paste-origin
  checks. In normal mode the view installs an `on_request_paste_confirmation`
  callback that accepts page clipboard reads for the mirrored clipboard; no
  prompt UI exists yet. Stale asynchronous clipboard reads are ignored if the
  tab/page lost focus or switched, and malformed UTF-8/WTF-8 clipboard input is
  rejected synchronously. Dialog queue/focus/buttons/Enter/Esc work, modal
  dialogs block global tab/window shortcuts, the scrim no longer hides the
  dialog accessibility subtree, stale dialog edit events cannot panic after a
  dialog is pruned, and dialogs belonging to a closed or crashed view are
  pruned; invalid UTF-8 prompt replies are rejected without dropping the
  pending dialog. Suppressed popup dialogs are queued without entering the
  pending-dialog map (early answers are rejected), and are tracked/replayed
  only if the popup is accepted; a self-closing suppressed popup is observed
  before rejection. Popups open as tabs (activating or background, inheriting
  private state) with event-based bridge tests. Renderer crashes show a crash
  page; reload restores the tab.
- Persistence and shutdown: `on_close` and `on_quit` both call
  `engine.shutdown()` (Rune's inspect/Ctrl+Q/menu quit path only runs
  `on_quit`), so the profile SQLite/CookieJar flushes on every clean quit.
  Verified login cookie survives restart on `/protected` (DB row
  `solene_session=ok`) and clean quit returns in ~0.2 s. A live normal-mode
  window launched with a relative `--profile-dir` resolved the profile to the
  working directory, a second process on that profile exited 1 with the
  profile-conflict message while the first stayed alive, and SIGTERM to the
  first made it exit cleanly with status 0. Shutdown scans `/proc` for all
  descendant `ladybird-*` processes (including the static zygote and
  zygote-forked renderers) and reaps them with a bounded SIGTERM/SIGKILL
  sequence, leaving no processes and creating no CrashReports/UpdateCheck
  files. Settings telemetry remains `crashReportSending: never`,
  `backgroundNetworking.enabled: false`, filter updates off.
- Split and review: A = bridge input (`bridge/src/input.cpp`, event-based
  input smoke tests), B = UI page view/input (`input_map.rs`, `state.rs`,
  `view/page.rs`, `app.rs`), C = everyday basics (`basics.cpp`, `basics.rs`,
  `view/basics.rs`); lead owns host/integration, FFI/ABI, docs and gate.
  Reviewer checked every bridge/unsafe/threading diff; C++ `static_assert`s
  now cover every ABI field offset and mirror the Rust layout test.
  Follow-up fixes covered suppressed popup event leaks, bounded non-blocking
  helper reaping with start-time PID reuse guards, Tab focus escape on
  non-view pages, well-formed UTF-8 output strings, pending-dialog cleanup on
  renderer crash, superseded CreateView orphan closing, popup cursor/IME
  replay, press-view pointer release, nested-popup and suppressed-shutdown
  event isolation, queued suppressed clipboard replay, clipboard UTF-8
  sanitization, crash-cleared cursor/IME state, and automated gate coverage
  (normal host checks, renderer kill/reload and pending-dialog crash cleanup,
  normal-mode 20-tab shutdown with exact zygote assertion, YouTube smoke page,
  clipboard hook/priming/copy assertions and frame byte/stride assertions).
  The post-gate review batch fixed the remaining UAF/lifetime issues (owned
  callback state, panic containment, deferred engine-thread Drop, deferred
  close-callback lifetime token, no frame eviction), signal forwarding and
  self-shutdown rejection, profile absolutization/NUL/UTF-8 validation and
  second-instance handling, hidden-view/field validation, BGRx/RGBx formats,
  clipboard Application sync plus paste-confirmation handling, stale-paste
  and drag cancellation, modal-dialog accessibility/shortcut handling,
  stale-dialog/crash pruning, surface-measured viewport, docs accuracy and
  targeted tests for wake panic, rejected-frame acknowledgement and
  engine-thread shutdown/drop, viewport/frame-size/frame-pool/recycling and
  focus-ring polish, bounded per-poll engine drain budget and stricter
  coalesced-resize/silent-release/held-frame tests. Reviewer re-check: no
  remaining blockers.

### Gate checks and results

- `cargo xtask check`: pass (fmt, clippy `-D warnings`, boundary/forbidden-name/
  notice checks; 5 `solene` + 20 `solene-core` + 17 mock + 62 `solene-ui` +
  30 `xtask` tests, 0 failures). It does not run the `--features real` tests,
  `bridge-smoke`, `real-smoke` or ASan; those are separate commands below.
- Real-feature tests/clippy: `cargo test -p solene-engine --features real`
  runs the 6 layout/geometry/rejected-frame/callback-panic/buffer-pool/strided
  packing tests; `cargo clippy -p solene-engine --features real --all-targets
  -- -D warnings` and the same for `solene` pass.
- `bridge-smoke` (run twice, exit 0 both): loads example.com, Wikipedia,
  GitHub and YouTube and saves their PNGs (`target/bridge-smoke/`); includes
  input/IME/cursor/wheel, clipboard round trip with malformed UTF-8/WTF-8
  rejection, hidden-view input/focus/clipboard rejection, invalid
  modifiers/reserved-field validation, mouse leave and `pointercancel` DOM
  events and `screen:400x300` geometry, frame dimensions clamped to the painted
  viewport across resize and a resize burst settling at its exact final size,
  alert/confirm/prompt
  checks, event-based popup tests, suppressed-popup dialog/clipboard/copy
  gating (early answer rejected before accept), accepted-popup
  dialog/clipboard/IME replay, nested-popup dropping, self-closing suppressed
  popup observed then rejected after a bounded settle, unanswered suppressed
  popup at shutdown (all event streams checked against exposed view IDs),
  pending-dialog cleanup on view close, well-formed UTF-8 title encoding for
  lone surrogates, slow-load close, a 20-view shutdown check, no-descendant
  shutdown check, preflight option validation (API
  version/flags/reserved/mode/relative profile/invalid UTF-8/NUL in profile,
  embedded NUL in SDK paths), create-after-destroy rejection, shutdown called
  from the engine
  callback returning `INVALID_REQUEST`, silent frame release emitting no
  reply (both unknown and known frames), more than 256 held frames retaining
  the oldest releasable frame, and automatic release of every emitted frame
  with no release failures.
- `real-smoke` and `real-smoke --normal <profile>`: exit 0, including input
  focus/key/text, clipboard paste, visibility and prompt answer through the
  real engine trait, page clipboard write/read and clipboard events, automated
  renderer kill -> Crashed -> reload -> recovered load/frame, and a second
  renderer-kill test with an alert pending that rejects the stale dialog
  answer. Engine-thread `shutdown()` called from the wake callback is
  rejected without deadlock, and `real-smoke --drop-on-engine-thread` passes
  the last-handle-drop-on-engine-thread probe. Normal mode also asserts
  SIGTERM delivers `ShutdownRequested`, a second process on the same profile
  exits 1 cleanly, external page `readText()` resolves through the
  paste-confirmation callback, asserts resized frame dimensions match the
  requested viewport instead of over-allocated backing stores, opens 20 loaded
  tabs before shutdown, asserts every view reports closed, the profile DB and
  `Settings.json` telemetry/filter-update values, absence of
  crash/update/report files, NoNewPrivs+Seccomp on net/GPU/image/media helpers
  and the forked renderer (`net=3 gpu=1 render=2 zygote=1 image=2 media=1`),
  exactly one unsandboxed render zygote, and zero `ladybird-*` descendants
  after shutdown. `cargo xtask dev` (real) and `cargo xtask dev --mock` both
  opened a window via inspect socket and exited cleanly via inspect quit
  (no-args `cargo xtask dev` fixed to pass `--inspect-socket` after `--`).
- Live normal-mode checks (28 Dec 2026): launched `target/debug/solene
  --profile-dir rel-profile` from `/tmp/opencode/live-real-test`; profile was
  created at the absolute working-directory path; a second process on the
  same profile exited 1 with `profile is already in use` while the first
  stayed alive; `kill -TERM` made the first process exit 0 with no
  `ladybird-*` leftovers.
- Headless UI check after the viewport/dialog changes: regenerated
  `target/ui-check/neutral-dark-page-{loading,error,crashed}.png`,
  `neutral-{light,dark}-sidebar-open-tabs-one-address-idle.png`,
  `wavestorm-sidebar-open-tabs-one-address-idle.png` and
  `neutral-light-size-small-720x480.png`; inspected all — page card content
  fits, 1 px card padding is even, no text clipping or overlap. `rune check
  --a11y` reports no issues (31 files checked).
- Renderer kill by hand: killed the active `ladybird-render` PID -> crash page
  appeared; another tab continued to load and scroll (`Wheel 120` title
  update); Ctrl+R on the crashed tab restored `Scroll Test`; no crash/update
  report files; zero leftover processes. GPU kill by hand: killed
  `ladybird-gpu` PID -> a new GPU PID appeared, window stayed idle/responsive,
  tabs remained, clean exit with zero leftovers.
- Fast resize: 30 rapid `window.resize` calls (`awaitFrame: false`) completed
  in 0.156 s with 0 failures; final 1280×800 settled (`Size 1080x760 dpr1`),
  window idle, clean exit.
- Tab switching/closing while loading: `/slow` streams for 25 s; created it in
  a new tab, switched to the loaded `/scrollprobe` tab while it loaded
  (scrolling still worked), switched back and closed the loading tab; app
  stayed idle and exited cleanly with zero leftovers.
- Quit with 20 tabs: opened 20 loaded `/scroll` tabs (20 tab keys and 20
  `Scroll Test` titles in tree), quit via inspect `quit`; clean exit, zero
  leftovers. Same-origin tabs share one WebContent renderer (plus zygote), so
  the two renderer processes are expected.
- Login + restart: form login reached `Protected OK`; clean quit wrote SQLite
  cookie (`solene_session=ok`, persistent=1) in 0.158 s; fresh process on
  `/protected` reached `Protected OK`; zero leftovers.
- ASan (rerun 28 Dec after the review and frame-pipeline fixes): built
  `target/asan-bridge` with clang++ 23 and `-fsanitize=address` for
  `solene_bridge` + `bridge-smoke`. Full smoke test passes with
  `ASAN_OPTIONS=detect_leaks=0` (exit 0, output `target/asan-bridge-out/`, no
  AddressSanitizer errors, includes frame-size, held-frame, silent-release and
  engine-thread shutdown checks). Default leak detection exits nonzero (1 in
  the 28 Dec rerun) reporting 599 bytes leaked in 6 allocations from system
  fontconfig (`FcPatternObject...`/`FcValueSave`) in the prebuilt unsanitized
  SDK environment; no bridge allocation leaked. This is a known environment
  limitation, not a test failure.
- Real-window screenshots (1280×800, in `target/phase2-gate/`):
  `wikipedia.png` (Web browser article), `github.png` (GitHub home), and
  `youtube.png` (YouTube home after rejecting the cookie consent page);
  reviewed visually. Headless gate PNGs remain in `target/ui-check/`.
- Viewport scaling, smoothness, and chrome polish pass (28 Dec 2026):
  - Fixed initial tab & post-resize webview scaling/clipping: `BridgeView`
    now emits `PageBackingStores::Frame::size` (clamped to `bitmap.size()`)
    instead of over-allocated `+256×+256` compositor backing-store dimensions;
    `page-surface` measures the page viewport on frame 0 (before first frame);
    `initial_viewport_for_config` matches the default 1280×800 shell layout;
    `loading-line` is overlaid with `.absolute(0.0, 0.0)` to avoid a 3 px
    layout shift on load start/finish; the bridge skips redundant same-size
    resizes while the UI tracks per-view viewport state and updates active tabs
    immediately.
  - Bridge robustness & smoothness: coalesces consecutive `Resize` commands per
    view in `BridgeEngine::process_commands`, tracks `m_outstanding_frames` in
    an `unordered_set` for O(1) release, emits the current frame on
    `hidden -> visible` transitions, and ignores script `window.resizeTo()`
    viewport hijacks.
  - CPU frame pipeline performance: `RealEngine` reuses a bounded 4-buffer
    `CpuBufferPool` wired through Rune's `PlaneRecycler`
    (`push_bytes_with_recycler` / `push_strided_bytes_with_recycler`), packs
    strided rows tightly during copy, batches event draining (`drain_events`),
    and `State::drain_engine` coalesces bursts of `FrameReady` events per view
    (uploading only the newest visible frame while releasing and recycling all
    superseded/hidden frames). `State::update_viewport` ignores degenerate
    rects and resizes only the active tab immediately (background tabs catch up
    on activation).
  - Removed chrome focus/selection highlight borders (`Cx::focus_ring` set
    transparent, `focus_border()` uses idle border + `.no_focus_ring()`, and
    `page-card` keeps `page_card_border` without an accent focus outline).
  - Verified live `solene` (`--features real`, 1280×800) screenshots inspected
    visually: `target/ui-check/real-wavestorm-first-tab.png` (first tab from
    New Tab -> `wavestorm.nl`), `real-github.png`, `real-wikipedia.png`, and
    `real-wikipedia-resized.png` (0.4 s after sidebar collapse, inside
    Ladybird's 2 s backing-store shrink window) — all render 100% edge-to-edge
    with zero focus borders; headless `target/ui-check/{dark-loaded,dark-address-focused,dark-loading,light-loaded,wavestorm-loaded}.png`
    verified clean; `bridge-smoke`, ASan `bridge-smoke` (`detect_leaks=0`),
    `real-smoke` (smoke + `--normal`), and `cargo xtask check` all pass with
    zero leftover `ladybird-*` processes.

### Known problems (ordered by daily-use impact)

1. CPU frames only: page pixels are copied from LibWebView CPU backing stores
   and pushed into Rune `NativeSurface`; no GPU/DMA-BUF frame path yet, so
   large/animated pages spend more CPU and are not expected to hit high frame
   rates. Frame times below are debug-build measurements.
2. Not yet browser-parity basics: no history, bookmarks, downloads, find,
   tab restore or extension UI; popup blocker UI is absent (phase 2 accepts
   every popup), and permission prompts are auto-dismissed while certificate
   failures show an error page.
3. Page viewport scale is clamped to 1.0–2.0×; displays/HiDPI with a larger
   scale will show a scaled-down/blurred page until viewport scale handling
   is widened.
4. Clipboard covers plain text only; external clipboard changes are watched
   and mirrored asynchronously, and page copy/cut/paste is event-driven.
   Normal-mode page `navigator.clipboard.readText()` auto-accepts LibWebView's
   paste-confirmation callback (no permission UI yet), while smoke-test mode
   uses LibWebView test mode which denies external paste confirmation. Rich
   MIME/HTML/file clipboard workflows are not supported yet.
5. IME state C ABI still carries full before/after text strings (validated by
   bridge tests); the Rust engine event drops them to avoid copying, but a
   very large composition field still pays the bridge conversion cost.
6. A single engine per process lifetime is supported (LibCore process-global
   event loop state; recreating after destroy is rejected), and calling bridge
   shutdown from the engine thread returns `INVALID_REQUEST`; no multi-window
   support yet. Crash recovery is manual reload of the crashed tab (renderer
   kill tested; repeated GPU failures rely on SDK fallback behavior).
7. Phase 1 placeholders remain: horizontal tabs are ignored until phase 5;
   custom theme files and accents beyond sunset are not loaded; extension
   buttons appear only in the fixture; frameless/menus remain shell-only.

## What works

- Repository scaffolding, setup checks, clean root history.
- Engine pin, key script, header-fix script, SDK layout documentation.
- `cargo xtask engine status/fetch/build`, `cargo xtask dev --mock`, and
  `cargo xtask check` (fmt, clippy, tests, forbidden-name, boundary, code-safety
  and notice checks).
- `.github/workflows/engine.yml`: pinned container, split deps/engine jobs,
  caches, SDK smoke test before publish, immutable release assets.
- `engine fetch` from empty cache; committed checksum verification; SDK `ldd`
  check all resolved.
- `tools/sdk-smoke` and `tools/bridge-smoke` real-page headless runs.
- Phase 1 mock UI, themes, config reload, snapshots, and headless real engine
  bridge/real wrapper.
- Phase 2 real window: `cargo xtask dev` runs LibWebView pages in the Rune
  window (input/IME/cursor/focus/visibility, clipboard, dialogs, popups,
  crash/certificate pages, persistent cookie/profile, CPU frames, clean
  shutdown); `cargo xtask dev --mock` remains SDK-free. Screenshots and
  measurement evidence are in `target/phase2-gate/` and above.
- Review fixes on `phase-2`: FFI callback/lifetime ownership and panic
  containment, engine-thread drop/shutdown safety, signal forwarding and clean
  Rune quit, profile coordination/validation, hidden-view and field validation,
  BGRx/RGBx formats, frame-release accounting without eviction, clipboard
  sync/paste-confirmation/stale-read guards, modal dialog accessibility and
  shortcut gating, surface-measured viewport, and expanded bridge/real tests.

## What does not work yet

- Phase 2 limits are listed under "Known problems" above: CPU frames only
  (DMA-BUF structs declared, not emitted), no history/bookmarks/downloads/
  extensions UI, all popups accepted, page scale clamped 1–2×, plain-text
  clipboard, and single engine per process. Bridge tests are now event-based
  for popups; renderer/GPU kills and 20-tab quit are tested in the live window.
- Phase 1 placeholders: horizontal tabs ignored until phase 5; custom theme
  files and accents beyond sunset not loaded; extension buttons appear only in
  the fixture; popup requests are auto-accepted (no blocker UI in either mock
  or real mode).
- `reference/helium.png` review at matching 16:9 proportions (1280×720 @2×):
  before `target/phase1-review/before-1280x720.png`, after
  `target/phase1-review/after-1280x720.png`. Fixed unintentional differences:
  address bar now uses a filled neutral-grey field with centered idle text (was
  white outlined, left-aligned); the page card is flush against the sidebar and
  toolbar (was inset by an 8 px grey gutter). Intentional differences kept:
  Solene's palette and split-sun logo, accessible Lucide icons, mock page
  content, right-side window buttons on Linux, and prescribed 40 px toolbar.

## Measurements

- SDK tarball asset: 120,766,669 bytes (115.2 MiB).
- Extracted SDK: 399,867,428 bytes; `lib/` 310,396,383 bytes, `include/`
  11,589,016 bytes (203 entries in `lib/`, 12 helpers in `libexec/`).
- Gate CI run `52151292141`: total 12m53s. Dependency job 2m23s with warm
  caches (cold first build 19m58s); engine job 10m16s with warm ccache (cold
  compile reached 53m03s before the header-fix iteration).
- `cargo xtask engine fetch`: ~55 s download, checksum verified.
- `tools/sdk-smoke` clean configure + build: 2.46 s; output 800×726 PNG.
- Bridge clean CMake configure 0.286 s + build 3.032 s = 3.318 s; incremental
  rebuild after touching `view.cpp`: 2.503 s; `bridge-smoke` twice and
  `real-smoke` exit 0; PNGs: example.com 800×600 (44,689 B), wikipedia.org
  1024×768 (105,157 B), github.com 1200×800 (52,947 B), resized wikipedia
  900×700 (91,184 B); no leftover processes.
- UI edit-to-restart latency via `cargo xtask dev --mock` (`rune dev`
  watch-and-restart, `dx` not installed): 3.99 s measured (incremental rebuild
  ~1.23 s + restart/ready); headless Rune snapshot ~0.1 s after startup; scale
  1×/1.25×/1.5×/2× snapshots produced valid 1280×800-equivalent PNGs.
- Tests: `cargo xtask check` passes (20 core, 17 mock, 62 UI, 5 solene, 30
  xtask; separate `solene-engine --features real` has 6 tests, plus
  `bridge-smoke`, `real-smoke` smoke/normal/drop-probe, and ASan `bridge-smoke`).
- `engine-flags.cmake`: `USE_FONTCONFIG=1`, `USE_VULKAN=1`,
  `USE_VULKAN_DMABUF_IMAGES=1`, `USE_VAAPI=1`, `HAVE_PULSEAUDIO=1`.
- Phase 2 startup (debug build `target/debug/solene`, Artix/X11, local
  `/scroll`): fresh profile spawn-to-page-title **0.686 s**; warm runs
  0.613 s / 0.600 s / 0.615 s = median **0.613 s** (socket ready 0.26–0.34 s).
  Rune's own first-frame log: 334–390 ms (setup 264–323 ms, first view
  21–23 ms, window+GPU 45–56 ms).
- Phase 2 memory (debug build, total RSS of process tree, sums shared library
  pages across processes): 1 loaded tab **594,472 kB (~580 MiB)** vs 20 loaded
  `/scroll` tabs **788,380 kB (~770 MiB)**, delta **193,908 kB (~189 MiB)**,
  about 10.2 MB per extra tab; process count stayed 1 app + 2 net + 1 GPU +
  2 renderer (one zygote, one same-origin shared renderer).
- Phase 2 scroll frame time (debug measurement build with
  `RUNE_FRAME_LOG` / `--features real,rune/frame-profile`, 30 wheel events on
  `/scroll` = 30 scroll frames): total frame **median 8.1 ms, p95 9.0 ms,
  max 9.8 ms**; CPU median 8.1 ms (build 6.8 ms, paint 3.0 ms, commit 3.2 ms
  sub-phases overlap); view/paint work dominated, upload/encode/submit small.
- Phase 2 idle CPU (same debug build, 10 s sample after idle): **0.040 s total
  across the whole process tree = 0.4% of one core** (4 ticks; helpers 0).
- Phase 2 ASan: bridge+bridge-smoke built with `-fsanitize=address`;
  `detect_leaks=0` run exit 0; default LSan reports 599 B system fontconfig
  leak (see Gate checks).

## Phase 3-5 work on `phase-3-5` (started 28 Dec 2026)

### Part A: foundation

- `crates/solene-ui/src/state.rs` split into `state/{mod,tabs,address,frames,
  input,dialogs,config,actions,scenes}.rs` with tests split under
  `state/tests/{core,tabs,address,frames,input,dialogs,config,actions}.rs`
  (behaviour preserved; all 62 UI tests still pass before new tests).
  `state/dialogs.rs` now owns page dialogs, clipboard, errors, popups and the
  shared prompt queue.
- `bridge/src/engine.cpp` split into `engine.cpp` (host/lifecycle), 
  `commands.cpp` (command dispatch/handlers), `frames.cpp` (frame emit/release
  and view frame hooks), `api.cpp` (C ABI wrappers) and a new `prompts.cpp`.
  `crates/solene-engine/src/real.rs` split into `real/{mod,ffi,events,commands,
  tests}.rs`. Bridge builds cleanly.
- Bridge API version raised to 3. Clipboard reads no longer auto-accept:
  `SOLENE_EVENT_CLIPBOARD_READ_REQUESTED` + `solene_bridge_answer_clipboard_read`
  replace the automatic `on_answer(true)`; pending reads are denied on view
  close/crash. The UI shows a modal prompt naming the site; safe choice is
  `Block` and focused; navigating away/crashing/closing the view closes the
  prompt and denies the read. `real-smoke --normal` now waits for the prompt
  event and answers allow explicitly; smoke/test mode keeps LibWebView's
  auto-deny.
- Shared prompt system in `state/dialogs.rs` +
  `view/prompts.rs`: one queue/renderer for clipboard, popups and future
  permissions/downloads/extensions; modal prompts are rendered last at the root
  over a hit-blocking scrim, labelled `alertdialog`, with the safe action
  autofocused and the site named; prompts are tied to their tab/view and closed
  on navigation/crash/close.
- Popup blocker: popups need a deliberate recent user gesture on the active,
  visible opener tab (Primary/Middle pointer press, or non-repeat unmodified
  Enter or Space outside IME, within 1.5 s) or an `allow for this site` entry;
  otherwise `AnswerPopup` is rejected and a small `popup-blocked-notice` card
  (with `Keep blocked` and `Allow for this site`) is shown for that tab. One
  gesture authorizes one popup; navigation, scroll, tab switch, visibility
  hide, and focus loss clear it, and background tabs cannot use an old gesture.
  Allowing records the origin (scheme, host and port; private origins use a
  separate `private:` scope), opens the blocked URL in a tab, and allows later
  popups from that origin. Notices close on navigation/tab close. Untrusted
  pages and extensions cannot open `solene://` or unsafe schemes via popups,
  context-menu links, or `windows.create`.
  Review fixes: crash cancels pending clipboard reads, view destruction detaches
  handlers before cancelling reads (and detached/no-callback views deny
  immediately), and `PopupRequest` keeps the opener's private flag so a popup
  whose opener closed before `ViewCreated` still opens private.
- Action list in `solene-core/src/actions.rs` (36 named actions, labels, default
  chords); `state/actions.rs` dispatches through it, menus and toolbar buttons
  call `run_action`, and shortcut defaults/fallback come from the same list.
- Keyboard-only focus outline: removed transparent/no-focus-ring overrides on
  chrome and set Rune's default `focus_ring(2.0, 2.0, accent)`; Rune shows it
  only after keyboard focus, not after mouse presses.
- Multi-window design: Rune supports shared-state secondary windows
  (`SharedWindowSpec` + `App::shared_window`/`Tx::open_shared_window`) and
  LibWebView supports many views in one Application; added `WindowId`,
  `WindowState` and `WindowSet` to `solene-core` (main window ID 1, private flag,
  active/focus/visibility) for phase 3 private windows and phase 4 window
  reports.

### Part B: phase 3 everyday features

State: implemented and verified on branch `phase-3-5` (uncommitted at the
time of writing this section; committed together with this note).

#### What works

- **Session restore and closed tabs:** tabs (URL, title, pinned, active index)
  persist to `<data>/session.toml` through `solene-core::SessionStore` using
  locked atomic temp+rename writes. Damaged session/bookmark files are backed up
  or preserved instead of silently clobbered, and concurrent bookmark stores
  merge instead of overwriting each other. Restore creates only the saved active
  tab's engine view; background tabs are lazy and load when selected. Debounced
  session saves (~1 s) are coalesced onto a background `solene-session-io`
  thread off the UI thread, and flushed synchronously on close/quit. Closing a
  non-private tab records it on a 20-entry reopen stack (`Ctrl+Shift+T` /
  action). Private windows neither restore nor write a session file.
- **History and bookmarks:** `solene://history` and `solene://bookmarks` are
  native Rune pages (no engine view). History uses LibWebView `HistoryStore`
  backed by `<profile-data>/History.db` (SQLite, with FaviconStore schema
  migrations; temporary profiles and smoke tests use the transient in-memory
  store). Loaded pages are recorded by `BridgeView::did_visit_page` /
  `did_change_visited_page_title`; private views and internal schemes are
  skipped. The page lists entries with title/URL/visits/last-visited time,
  filters by query, opens entries, removes entries (`HistoryRemove`) and shows
  loading/empty states. Bookmarks persist to `<data>/bookmarks.toml`, support
  add/remove/open, and import Netscape HTML bookmark files from an in-page path
  panel (`~/` expansion; private windows reject writes). Navigating directly to
  `solene://history` or `solene://downloads` triggers the corresponding engine
  sync request.
- **Downloads:** `FileDownloaderObserver` streams added/updated/removed events
  with status, progress, sizes, retry/resume flags and error. `solene://downloads`
  lists rows with progress bars, status-specific Pause/Cancel/Resume/Retry/
  Remove actions and Open/Show in folder for completed local files (only
  absolute engine-supplied paths), filtered by private mode. Opening a download
  via `xdg-open` requires modal confirmation (`PromptKind::OpenDownload`, Cancel
  focused) and warns on `.desktop` launchers, scripts, executables,
  ELF/`#!`/`MZ`/`[Desktop Entry]` headers, executable bits, symlinks, double
  extensions, bidi RLO spoofing, and space-padded filenames.
  Downloads start from links/context menu or `DownloadUrl`; path confirmation
  uses a modal prompt (`Save download as`, safe Cancel, validated absolute
  path) when the host is not headless. Smoke/test mode saves downloads to a
  per-process temporary directory instead of the user's Downloads folder.
- **Find in page:** action/shortcut opens a focusable bar (`Ctrl+F`, F3 etc.);
  typing sends `FindInPage`, Enter/Shift+Enter and prev/next buttons send
  next/previous, count shows `n of total` or `No results`, Escape closes and
  sends `FindEnd`. Results are active-view scoped via LibWebView's find
  callback.
- **Per-site zoom:** Zoom in/out/reset send engine commands; `ZoomChanged`
  updates a toolbar zoom indicator (e.g. `110%`) and reset; LibWebView persists
  zoom per host through its Settings store.
- **Context menus:** Right-click emits `ContextMenuRequested` with kind/position
  and page/link/image/media/selection fields; native overlay menus offer link
  (open new tab, copy link, download/save link), image (copy, open, save), media
  (play/pause, mute, controls, loop, statistics, PiP, fullscreen), edit
  (cut/copy/paste/select all when editable), selection search/copy, page
  back/forward/reload/open in another browser. Escape/scrim closes; keyboard
  focus restores to the page.
- **Permission prompts, HTTP auth, file picker and download path dialogs:**
  `PermissionRequest` (camera, geolocation, microphone, notifications; question
  and system-denied notice) shows a modal naming the site with safe `Block`,
  `Allow once` and `Allow always` (system-denied has only safe Close);
  `AnswerPermission` maps all outcomes and cancels stale prompts on navigation/
  crash/close. HTTP 401 `AuthenticationRequest` shows host + username/password
  modal (password secure input, safe Cancel focused, no logging); answers send
  credentials or cancel. File picker modal lists directories/files (dirs first,
  cap 200), supports single/multiple selection, accepted types text, Up and
  Cancel/Open, and sends absolute selected paths. Download path modal is
  app-level, prefilled with the suggested path, validates absolute non-NUL
  paths and safe Cancel.
- **Search engines, bangs, suggestions:** address bar supports configured
  engines (duckduckgo, google, bing, brave, startpage, kagi, ecosia, mojeek,
  qwant, yahoo, yandex), config bangs, and recent/bookmark/history/suggestions
  merging with dedup/cap 8. `ConfigureSearch` sends the configured engine and
  `suggestions` flag once at app setup and on config reload/typing;
  `search.suggestions` defaults to **false**. With suggestions off, the bridge
  never starts a remote request; autocomplete returns local history only.
  When enabled, remote suggestions use LibWebView's configured search engine
  suggestions URL via RequestServer and JSON parsing, merging with local
  results.
- **Open in another browser:** action launches the active non-internal URL via
  `SOLENE_OTHER_BROWSER`/`BROWSER`, then common browsers, then `xdg-open`,
  passing the URL as a literal argument (no shell).
- **Private windows:** `--private` (and the `window.private` action, which
  spawns the current executable with tooling/URL flags stripped, `--profile-dir`
  preserved, and `--private` added) starts a separate process with an ephemeral
  LibWebView profile under `/tmp/solene-private-<pid>-<nanos>` and an ephemeral
  Solene data directory (`/tmp/solene-private-data-<pid>-<nanos>`), both created
  mode `0700` with an advisory lockfile (`.solene-live.lock`). The toolbar shows
  a `Private` badge pill, remote search suggestions are force-disabled even if
  enabled in config, and engine views use LibWebView's private browsing session.
  Bookmarks toggling/import and session saves are disabled; page downloads stay
  private-session. Private mode calls Rune's `orderly_exit()` so post-run
  cleanup removes both temporary directories on clean quit, and startup scans
  and removes stale private temp directories left by crashed (`SIGKILL`) private
  windows via non-blocking `try_lock()` without touching any still-running
  private window.
- **GPU frames (dma-buf):** Bridge API v8 passes initial GPU presentation config
  (`presentation_gpu_enabled`, render node major:minor, `DRM_FORMAT_ARGB8888`
  modifiers) in `solene_bridge_options` via `DeferredRealEngine` before
  `ladybird-gpu` spawns, eliminating the startup modifier race.
  `solene_dmabuf_frame` reports both full allocated `width`/`height` (matching
  plane pitches and DRM modifier) and `painted_width`/`painted_height`; the UI
  imports the full buffer via `DmabufBuffer::from_planes` +
  `VideoFrame::builder_from_gpu(...).crop_insets(...)` + `on_release(...)` and
  pushes via `surface.push_video_frame`, sending `ReleaseFrame` exactly once
  after the GPU finishes reading (including on close, tab switch, crash,
  coalescing, and fallback). Any conversion/push error or
  `NativeSurface::last_error()` switches the affected view to CPU frames
  (`SetViewCpuFrames use_cpu=true`) without a restart; diagnostics offers Retry
  GPU frames and Use CPU frames. Frame delivery accepts scale factors 1–4×.
- **Diagnostics:** `solene://diagnostics` shows presentation mode (GPU dma-buf /
  CPU / fallback), GPU configuration, render node, modifier count, dma-buf vs
  CPU frame counts, last import error, fallback view list, engine capabilities,
  viewport size/scale, active view and private flag.
- **Mock scenes / screenshots:** added 13 scenes (`history`, `bookmarks`,
  `bookmarks-import`, `downloads`, `find`, `context-menu`, `popup-blocked`,
  `prompt-permission`, `prompt-auth`, `prompt-file-picker`,
  `prompt-download-path`, `diagnostics-gpu`, `diagnostics-cpu`) rendered in
  neutral light, neutral dark and wavestorm at 1280×800 @2×:
  `target/ui-check/{neutral-light,neutral-dark,wavestorm}-<scene>.png` (39 new
  images; reviewed via contact sheets).

#### Tests and checks

- `cargo xtask check` (fmt, clippy `-D warnings`, workspace tests, boundary
  checks, layout/forbidden-name checks) — passed after Part B changes and after
  the Part B review fixes.
- UI tests: **127 passed** (`cargo test -p solene-ui`), including new session,
  history/bookmark view, downloads, find/zoom, context-menu, dialogs/permission/
  auth/file picker/download path, address suggestions/bangs, private window,
  diagnostics and scene tests. Core tests: 29 passed (including bare-ampersand
  bookmark import coverage).
- `cargo test -p solene-engine --features real` — 6 passed, including updated
  C ABI layout assertions for all API v4/v5 structs (event size 104).
- `real-smoke` smoke and `--normal` pass with added end-to-end checks on the
  local feature server: find in page (2 matches), zoom in/reset events,
  history list/remove, autocomplete local results with suggestions off,
  right-click context menu request, download completion (path prompt answered
  in normal mode; safe temp dir in smoke mode), Basic auth prompt + credentials,
  multiple file picker selection, and geolocation permission block.
- `bridge-smoke` passed twice consecutively after the new API v5 wrappers
  and download smoke-directory changes.
- Live real-window verification (Wayland/X11, AMD RX 7900 XTX):
  `solene://diagnostics` reported **GPU presentation (dma-buf frames)**,
  render node `226:128`, 11 modifiers, 6,646 dma-buf frames / 1 CPU frame on a
  loaded Wikipedia page. Using diagnostics' **Use CPU frames** button switched
  view 2 to **CPU fallback for views** and subsequent frames incremented CPU
  frames (1→4) while dma-buf stayed 6; **Retry GPU frames** returned to GPU
  mode. No import errors were logged. `solene://history` listed the SQLite-
  persisted visits and removed entries correctly; session restore reopened the
  active internal page lazily. Private mock/real runs left no
  `/tmp/solene-private-*` directories and no XDG files after graceful quit.
- **CPU vs GPU frame measurement** (debug measurement build
  `--features real,rune/frame-profile`, `RUNE_FRAME_LOG`, local 200-paragraph
  `/scroll.html`, 30 wheel events = 30 scroll frames; CPU run switched via
  diagnostics before scrolling):
  - GPU dma-buf: total frame median **5.43 ms**, p95 6.37 ms, max 6.65 ms;
    build 4.83 ms, paint 2.95 ms, upload 0.20 ms, encode 0.13 ms, submit 0.12 ms,
    present 0.08 ms.
  - CPU frames: total frame median **10.20 ms**, p95 11.33 ms, max 12.31 ms;
    build 9.30 ms, paint 6.63 ms, upload 0.54 ms, encode 0.14 ms, submit 0.09 ms,
    present 0.08 ms.

#### Known problems / limitations

- Clipboard/popup approval still attributes iframe requests to the top-level
  site (LibWebView callbacks do not include the requesting frame origin); see
  Part A note. This is a privacy-limitation caveat, not a functional blocker for
  top-level prompts.
- Remote search suggestions are implemented only when `search.suggestions=true`
  and the configured engine has a suggestions URL; live network suggestions
  were not required for the default (off) configuration and real-smoke verifies
  local-only behavior plus the opt-in flag path. Provider-specific suggestion
  JSON shapes outside the common `[query,[...]]` / `suggestions` / `ac` arrays
  are ignored.
- Downloads in LibWebView smoke/test mode bypass the path prompt by design
  (`headless_mode` chooses `default_path_for_downloaded_file`); Solene keeps
  those files in a temp directory and normal mode exercises the real prompt.
  Pause/resume/retry buttons are rendered and wired; real-smoke exercises
  completion/remove, not network interruption/resume.
- Permission prompts cover camera/geolocation/microphone/notifications but do
  not expose multi-device selection from `PermissionPromptRequest.devices`;
  system-denied notice has only Close. Real-smoke covers geolocation Block.
- File picker uses a native Rune directory browser capped at 200 entries and
  absolute OS paths; there is no manual path entry or type-ahead filter yet.
- Search engine choosing/management UI and settings editing UI arrive in phase
  5; phase 3 uses `solene.toml` `[search]`.
- GPU fallback is tested by unit test for invalid dma-buf frames and live via
  the diagnostics CPU switch; a real GPU import failure was not induced on this
  machine (AMD RADV imported successfully). If Vulkan probing or modifier/device
  matching fails, views stay on CPU frames automatically.
- Private cleanup runs on graceful quit/close (enforced with `orderly_exit`),
  and startup automatically removes stale `/tmp/solene-private-*` /
  `/tmp/solene-private-data-*` directories left behind by crashed (`SIGKILL`)
  private windows via non-blocking `.solene-live.lock` checks without touching
  still-running private windows. Both temporary directories are created
  atomically with mode `0700`.
- Session restore stores one window's tabs; multi-window session persistence is
  deferred to phase 5. Closed-tab history keeps URLs/titles/pinned only.

### Part C: phase 4 extensions

State: implemented and verified live on `phase-3-5` (committed as the Part C
commit; Phase 5 settings/theme work landed alongside as groundwork, with
palette/horizontal-tab additions in Part D).

#### What works

- **Bridge API v6 (`SOLENE_BRIDGE_API_VERSION 6`):** extension list/state
  queries, install/answer install, answer permission, enable/disable/remove,
  pin/unpin, private-browsing-allowed toggle, allow-unsigned developer setting,
  click action, open options page, toggle sidebar, dispatch command shortcut,
  reserve browser shortcuts, close popup, window reports and window-request
  acknowledgements. Events: `EXTENSIONS_CHANGED`, `EXTENSIONS_STATE`,
  `EXTENSION_INSTALL_PROMPT`, `EXTENSION_PERMISSION_PROMPT`,
  `EXTENSION_PERMISSION_CLOSED`, `EXTENSION_NOTICE`,
  `EXTENSION_WINDOW_REQUEST`. Layout tests/static asserts cover all new
  structs (event size remains 104) and `bridge-smoke` passes with API 6.
- **Engine integration:** `BridgeApplication` overrides the extension hooks
  and routes them to the Rust UI; `ExtensionRegistry`, `ExtensionActions`,
  `ExtensionTabs` and `ExtensionToolbarIcons` are used directly (no duplicate
  extension database in Rust). Installed-state JSON includes name/version/
  enabled/loaded/blocked/load_error/private flags/pin state/permissions/
  action title/badge text and RGBA colors/icons present/options/sidebar flags.
  Toolbar items and action state are hidden for extensions that may not run in
  the current (private) view. Install errors include the engine's detailed
  message (e.g. unsupported MV3 background service worker) instead of the
  generic “extension is damaged” sentence. Options pages open in a new tab via
  the existing popup-request view path.
- **Prompts:** install confirmation modal (permission groups, kept groups,
  unsigned warning, notice/version/intro, Cancel focused safe default, Add),
  optional-permission modal (Deny focused, Allow), and dismissible notice
  toasts/banner. Prompt answers send `AnswerExtensionInstall` /
  `AnswerExtensionPermission`; permission-closed events remove stale prompts.
  Verified live with a popup that requested an optional `bookmarks` permission:
  modal showed the permission group, Allow closed it and the popup changed to
  `granted`.
- **Toolbar and menus:** pinned extension buttons (`tb-ext-action-<index>`)
  with title/badge text and badge colors (fallback theme colors), disabled state
  and click actions; extensions menu lists installed extensions and wires
  Install from file/Manage extensions. Unpinned extensions stay in the manager
  and can be pinned/unpinned there.
- **Manager page (`solene://extensions`):** native Rune page with honest limits
  (MV3 background-service-worker-only extensions refused, preliminary support,
  unsigned blocked by default with developer toggle, no Chrome Web Store
  promise), absolute-path `.xpi` install field, Refresh, Allow unsigned
  developer switch with warning, installed cards with loaded/disabled/blocked
  status and load error, permissions list, pin/unpin, enable/disable, remove,
  private-window toggle (disabled with explanation when `private_refused`),
  Options when supported, and action badge preview. Works in neutral
  light/dark and Wavestorm.
- **Popups and side panel:** real `BridgeView`-backed `ExtensionPopup` and
  `ExtensionSidebar` subclasses render extension pages through the normal
  frame pipeline (CPU/dma-buf) with pointer, wheel, keyboard, clipboard and IME
  forwarding. Popup panel is anchored to its toolbar button
  (`El::anchored(...)`), closes on scrim/close button/Escape, sizes from the
  extension page (clamped 25..800×600), and renders early frames that arrive
  before the first extension state refresh. Side panel renders beside the page
  (opposite vertical tab sidebar, right in horizontal layout), has a close
  button, resizes its bridge view to the measured panel, and is opened by
  `sidebar_action`/`_execute_sidebar_action` shortcuts. Optional sidebar
  headers keep close controls reachable.
- **Tabs/windows model:** bridge reports
  `ui_places_tabs_in_windows() == true`, installs
  `set_ui_window_request_handler`, validates/forwards `WindowReport`, and
  translates bridge view ids to extension tab ids. UI sends single-window
  reports (`window_key: 1`, bounds, view ids, current index, focused/private,
  moved tab) after view creation/tab create-close-activate-pin-move/before close
  and on shutdown, and handles window requests (activate, pin, move, create
  tabs/urls, update acknowledge; close is refused with a clear single-window
  message). Verified live with a probe extension whose badge became `1/1` from
  `tabs.query({currentWindow:true})` and `windows.getAll()`.
- **Shortcuts:** browser chords from config + action defaults are reserved via
  `ExtensionReserveShortcuts` and re-sent when config keys change; extension
  command chords from the state JSON are dispatched (case-insensitive chord
  normalization) while browser shortcuts win. Verified live with Bitwarden
  (`Alt+Shift+U` opened its side panel).
- **Private windows and extensions:** `--private` parses the main profile's
  `InstalledExtensions.json` and copies only enabled, non-removed extensions
  with `privateBrowsingAllowed: true` (plus filtered metadata and rewritten
  `ExtensionUUIDs.json` paths) into the `0700` ephemeral profile. It never
  copies extension `Storage/` databases or full `Settings.json` (carrying only
  `extensions.allow_unsigned` when an allowed unsigned extension requires it).
  Nothing is written to the main profile, graceful quit removes temp dirs, and
  startup cleans up any leftover dirs from crashed private windows via
  `.solene-live.lock`. Because private windows run in a separate process without
  copying `Storage/`, private extensions start with clean ephemeral
  `browser.storage`. Private history remains memory-only
  (`SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE`).
- **GPU fallback bug fixed while verifying Phase 4:** a `NativeSurface` error
  was never cleared by `clear()`, so the error loop wiped every fresh CPU frame
  after a GPU import failure (static pages/popups stayed blank). The UI now
  clears the error once when requesting fallback, the bridge re-emits the
  current frame as a CPU bitmap and requests a repaint after
  `SetViewCpuFrames`, and `emit_current_frame` respects per-view CPU
  presentation. Live auto-fallback now renders pages/popups; regression test
  added (`surface_error_fallback_clears_error_once_and_keeps_later_cpu_frames`).
  Diagnostics still reports the last import error for visibility.

#### Extension test set results (live real engine)

Fixtures were downloaded/build under `/tmp/opencode/ext-fixtures` (not in the
repo): AMO current signed XPIs for uBlock Origin 1.78.2, Bitwarden Password
Manager 2026.11.2 and Dark Reader 4.9.138; small test XPIs for a working MV3
extension (action popup + content script, no service worker), a refused MV3
service-worker-only extension, an MV2 sidebar/sidebar-action extension, a tabs/
window probe, and an optional-permission probe.

| Extension | Install / load | Popup / UI | Restart | Notes |
|---|---|---|---|---|
| uBlock Origin 1.78.2 (signed AMO) | Install prompt accepted via engine harness; pinned toolbar button live | Popup 252×394 live; The Verge showed badge 12 and popup “Blocked on this page 12 (3%)”, “Domains connected 13 out of 19”, “Blocked since install 18 (3%)” | Loaded after fresh process restart; live profile reopened | Private off by default; after Allow in private windows, private Verge badge 12 |
| Bitwarden 2026.11.2 (signed AMO) | Install prompt accepted | Popup 480×600 rendered live; `Alt+Shift+U` opened 360 px side panel beside page | Loaded after fresh process restart | Has both browser_action and sidebar_action; shortcut dispatch verified live |
| Dark Reader 4.9.138 (signed AMO) | Install prompt accepted | Popup 276×580 rendered live; page dark theme applied automatically | Loaded after fresh process restart | `Alt+Shift+D` shortcut present in state |
| Working MV3 1.0.0 (unsigned fixture) | Blocked by default with clear notice; after Allow unsigned: install prompt with groups → Add → loaded | Popup 172×120 rendered; Tab+Enter clicked button and repainted “Clicked!”; manager card Loaded with Unpin/Disable/Remove/Private toggle | Loaded after app restart; toolbar popup worked again | Unsigned setting persisted in profile Settings.json |
| Refused MV3 service-worker 1.0.0 (unsigned fixture) | Refused before prompt with notice: `Couldn’t install extension: The extension is damaged. Invalid manifest.json: background.service_worker: Background service workers are not supported: the background needs "scripts" or "page"` | No card added | — | Clear message includes engine detail |
| Sidebar MV2 fixture | Loaded | Sidebar 360×600 rendered via extension harness; live Bitwarden sidebar also verified | — | Bridge toggle sidebar emits state + frames |
| Tabs/window probe MV2 | Loaded | Badge `1/1` after one window report (tabs.query/windows.getAll) | — | Validates reports/events |
| Permission probe MV2 | Loaded | Popup button → optional permission modal (“Read and change your bookmarks”, Deny safe); Allow changed popup to `granted` | — | Optional permission prompt verified live |

- **AMO “Add to Solene”** was not added: file install works, but Mozilla's
  Websites & Communications Terms of Use (`mozilla.org/about/legal/terms/mozilla/`,
  section 3) restrict use of Mozilla content/trademarks without advance written
  permission, and Solene has no AMO content-injection integration. The manager
  page documents file install only; no Chrome Web Store promise.
- **Bridge/engine/UI tests:** `cargo xtask check` passed; UI tests **179
  passed** (extensions, palette, frames, settings, scenes); core **42 passed**;
  engine workspace **17 passed**; `cargo test -p solene-engine --features real`
  passed; `bridge-smoke` passed; `real-smoke` smoke and `--normal` passed;
  `real-smoke --private-history` passed (no `History.db` in private profile).
- **Screenshots:** 12 scenes updated/added in neutral-light, neutral-dark and
  wavestorm at 1280×800 @2× (`target/ui-check/`): `horizontal-tabs`,
  `layout-wide`, `palette`, `settings`, `theme-error`, `extensions`,
  `extensions-manager`, `extensions-install-prompt`,
  `extensions-permission-prompt`, `extensions-toolbar-popup`,
  `extensions-sidebar`, `menu-extensions` (36 images; reviewed via contact
  sheets plus full-size popup/manager/prompt checks).

#### Known problems / limitations (Phase 4)

- Support is preliminary: MV3 extensions whose only background is a service
  worker are refused by Ladybird; some installed extensions may still
  misbehave. Test set uses Firefox builds / MV2 where needed.
- Unsigned extensions are blocked by default and only installable after the
  developer setting is enabled; setting can be toggled in the manager (warning
  shown). Signed AMO XPIs are the normal path.
- Single-window model: extension `windows.create` opens tabs in the existing
  window (and rejects `solene://` / unsafe schemes); `windows.update`
  bounds/state is acknowledged only; `windows.remove` is refused with a clear
  error. A window report uses key `1`.
- Native messaging is not wired.
- Options pages open in a new tab each time (no dedupe/show-existing focus).
- Private windows run in a separate process with filtered `.xpi` copies and
  never copy `Storage/`; extensions allowed in private windows therefore start
  with fresh ephemeral `browser.storage`, and toggling private allowed inside a
  private window affects only that ephemeral copy.
- Test-fixture paths under `/tmp` and AMO downloads are not committed;
  re-download/build for repeated test runs.

### Part D: phase 5 customization

State: implemented and verified live on `phase-3-5` (palette/horizontal tab
files and Part D docs committed as Part D; Settings/theme foundation from
D-Config was already in the Part C commit alongside its side-by-side work).

#### What works

- **Config editing (`~/.config/solene/solene.toml`):** `ConfigStore::save_config`
  writes atomically and keeps in-memory store metadata in sync; lenient config
  parsing (`parse_config_lenient`) tolerates and preserves unknown keys,
  unknown sections, and comments, reports line-numbered errors for invalid
  values, and applies all other valid settings while retaining last-good/default
  values only for the invalid field. `update_config_text` updates known keys in
  place while preserving full-line and trailing comments, ordering, blank lines
  and multi-line arrays; missing sections/keys are appended; `[keys]` bindings
  add/update/remove cleanly; strings/arrays/enums/bools/ints round-trip through
  TOML. Settings edits save live through this path.
- **Full Settings page (`solene://settings`):** scrollable native Rune page in
  all three themes with Appearance (mode, built-in/custom themes + refresh,
  density, five accent palettes with swatches), Layout (Classic/Wide presets,
  vertical/horizontal tabs, sidebar side/width 160–360, collapsed/frameless/
  page-card switches), Toolbar (left/right reorder, remove, add without
  duplicates, address bar centered/fill and host/full), Search (11 engines,
  bangs, opt-in suggestions off by default with privacy note), Shortcuts
  (action list, effective bindings from config+defaults, chord validation,
  conflict editor naming the conflicting action with Replace/Cancel, per-action
  reset, reset all), and About (config/themes path, version/engine, reload).
  Every control has role/key/label and focus styling; filtered a11y audit over
  settings controls is clean in all themes.
- **Theme folder (`<config dir>/themes/*.toml`):** data-only TOML files parsed
  with line-numbered errors, supporting `base`, boolean flags (`dark`,
  `square`, `uppercase_mono`, `grid_lines`), `spacing` 0.8–1.4, `[colors]`
  (28 theme color fields), `[radii]` (window/card/tab/address/button) and
  `[fonts]` (`sans`/`mono`). Selected custom themes overlay built-in tokens
  with configured accent; `spacing` scales page/section/card/menu/sidebar
  paddings, gaps and row heights, `sans` selects the UI/input font family,
  `mono` the uppercase/mono font family, and `radius_window` controls the main
  window corner radius (zeroed by `square`); mtime changes live-reload on the
  0.5 s config poll; a bad file shows a banner + inline Settings error with
  file/line while keeping the last good theme; fixing the file clears the error. Built-ins and
  Wavestorm preserve exact existing colors/radii/fonts. Accent choices sunset,
  ocean, forest, amethyst, mono keep accent-text contrast >= 4.5.
- **Toolbar editing and shortcut dispatch:** toolbar layout comes from
  `config.toolbar` and updates live; Settings reorders/removes/adds and writes
  the config file. Keyboard dispatch uses config overrides + shared action
  defaults; conflict replacement unbinds the other action and writes the
  override. Browser chords are reserved with the extension registry whenever
  config keys change; extension chords dispatch after browser actions.
- **Command palette:** `Ctrl+Shift+P` opens a modal searchable palette over
  the shared action list (filters id/label, Up/Down wraps, Enter runs, Esc/scrim
  closes and restores focus, 38 actions excluding palette loop/dismiss and
  unimplemented single-window `window.new`); scene `palette` plus live run of
  “new tab” verified.
- **Horizontal tabs & sidebar sides:** horizontal layout renders a scrollable
  tab strip under the toolbar (pinned tabs, badges, pin/close on hover/active,
  new-tab button) and hides the vertical sidebar; vertical layout keeps the
  existing left/right sidebar and resizes page viewport. Scenes
  `horizontal-tabs` and `layout-wide` cover both; live Wide preset screenshot
  verified Wavestorm square corners and fill address bar.
- **Theme/config error banners:** `config-banner` and `theme-banner` appear at
  the top of chrome with line-numbered File errors and keep the last good
  view; Settings also shows inline errors.

#### Live gate verification (Phase 5)

Using an isolated config `/tmp/opencode/p5-config/solene.toml` with comments and
custom theme `themes/aurora.toml` (spacing 1.1, custom colours/radii/font):
- **Reachable from Settings alone + survive restart:** Settings → Classic
  preset wrote vertical/left/neutral/centered values, tree showed `sidebar` and
  no `tab-bar`; quit/relaunch same config/data still showed vertical sidebar and
  Settings page. Settings → Wide preset wrote horizontal/right/320/fill/
  wavestorm; tree showed `tab-bar` and no `sidebar`; quit/relaunch still showed
  horizontal tab strip, Wavestorm, and Settings page. Comments (top file,
  inline `# keep mode comment`, `# keep bangs comment`) survived edits.
- **Bad config value:** editing `tabs = "diagonal"` live produces
  `config-banner` with the line-numbered error while keeping the last good value
  for `layout.tabs` and still applying any other valid fields; unknown keys and
  unknown sections are tolerated and preserved (Settings refuses to overwrite
  an invalid on-disk file). Fixing the file removes the banner.
- **Theme folder live reload:** selecting `aurora` saved `theme = "aurora"`
  and rendered warm background/green accent/spacing 1.10; editing the theme file
  to purple accent live-reloaded accent_soft pixels to `(233,221,251)` without
  restart; writing invalid `accent = "#12"` showed banner/inline “line 6:
  theme color `colors.accent` must be #rrggbb or #rrggbbaa, got `#12`” while
  keeping the last good theme; restoring removed the error.
- **Other Settings controls:** accent ocean and density compact saved live;
  removing Back from left toolbar changed config and add-back restored it;
  shortcut conflict on `ctrl+w` showed “Ctrl+W is already bound to Close tab.
  Choose Replace…” with config unchanged on Cancel and `"ctrl+w" = "tab.new"`
  plus Close tab unbound on Replace; Reset all restored defaults; sidebar right
  produced sidebar bounds x=1080 (right side) and saved
  `sidebar_side = "right"`.
- **Command palette:** `Ctrl+Shift+P` opened 38-action palette; typing “new tab”
  and Enter created a New Tab tab and closed/restored focus.

#### Tests and checks (Parts C + D)

- `cargo xtask check` — passes (fmt, clippy `-D warnings` mock workspace,
  workspace tests, boundary/forbidden-name/notice checks).
- UI: **182 passed**; Core: **42 passed**; workspace engine: **17 passed**;
  `cargo test -p solene-engine --features real` passed (layout assertions for
  API v6); `cargo clippy -p solene-engine --features real --all-targets --
  -D warnings` passed (fixed two stale doc-comment clippy warnings and one
  real-smoke clippy issue). Bridge-smoke passed; real-smoke smoke and
  `--normal` passed; `real-smoke --private-history` passed; extension-smoke
  install/manage/restart/popup/sidebar probes passed; ASan `bridge-smoke`
  (`ASAN_OPTIONS=detect_leaks=0`, clang++ 23 `-fsanitize=address`, built in
  `target/asan-bridge`) passed with no AddressSanitizer errors.
- Live real-window checks (Wayland/X11, AMD RX 7900 XTX) on `phase-3-5`
  initially hit `VK_ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT` on
  dma-buf import (falling back to CPU); this root cause was fixed on
  `review-3-5` (`7246ef8`) and GPU presentation now stays active across resizes
  at 1×/1.5×/2× and throughout the 1-hour soak (see Senior review below).
- **Screenshots:** 36 new scene images (12 scenes × 3 themes) plus 3 settings
  small-window (720×480) images in `target/ui-check/`, plus live captures in
  `/tmp/opencode/` for uBlock news/popup, Bitwarden popup/sidebar, Dark Reader
  popup, install/permission prompts, private window, custom theme and Wide
  layout.

#### Known problems / limitations (overall, ordered by daily impact)

1. **MV3 service-worker-only extensions are refused** by the engine; many
   Chrome extensions cannot install. Firefox MV2/MV3 builds are more likely to
   work. Shown clearly in install refusal notice and manager limits.
2. **Preliminary extension support:** some installed extensions may still
   misbehave, and native messaging is not wired. (Toolbar/manager RGBA icons,
   headerless popups, and `ExtensionMenus` right-click context menu items are
   wired and verified live.)
3. **Single window only:** extension `windows.create` opens tabs in the one
   window, `windows.update` bounds ignored, `windows.remove` refused; session
   persistence stores one window; multi-window deferred.
4. **Custom theme dark flag:** tokens render dark when `dark = true`, but Rune's
   requested window color scheme follows `appearance.mode`/Wavestorm only;
   titlebar/widget tint can stay light until the scheme helper is extended.
5. **AMO “Add to Solene” not implemented** (Mozilla terms/trademarks and no AMO
   integration); file install only. No Chrome Web Store compatibility claim.
6. **Private window extensions start with fresh ephemeral storage:** `--private`
   copies only `privateBrowsingAllowed: true` `.xpi` packages and filtered
   metadata (never `Storage/` or full `Settings.json`), so extensions in private
   windows do not read normal-mode storage/settings and do not persist changes.
7. **Command palette** omits `window.new` (unimplemented) and does not list
   extension commands; it uses browser actions only.
8. **Iframe prompt attribution caveat:** LibWebView clipboard/popup callbacks
   do not supply the requesting iframe's origin, so prompts attribute them to
   the top-level site (HTTP auth subresource prompts do warn about embedded
   frames).

### Part E: final pass on `phase-3-5` (historical; superseded by `review-3-5` below)

- Prior whole-diff pass on `phase-3-5` fixed empty known section insertion in
  `settings_edit.rs`, horizontal tab strip scrolling/pinned controls, custom
  theme `spacing`/`fonts`/`radius_window`, and opened PR #1 into `main`.

## Senior review (`review-3-5`, 28 Dec 2026)

Branched `review-3-5` from `phase-3-5` (`9621a9f`) and audited all ~42,000 added
lines across Phases 3–5, verifying every lead and running live real-engine
checks, fault-injection mutations, stress tests, and a 1-hour automated browsing
soak test. `engine/` remains completely untouched (prebuilt SDK only).

### Verified fixes landed on `review-3-5`

1. **GPU DMA-BUF import & modifier startup race (`7246ef8`):** Bridge API v8
   passes both full allocated buffer dimensions (`width`/`height`) and
   `painted_width`/`painted_height` in `solene_dmabuf_frame`, filters Rune's
   `import_formats()` to `DRM_FORMAT_ARGB8888`, passes initial GPU config in
   `solene_bridge_options` via `DeferredRealEngine` before `ladybird-gpu`
   starts, and imports at full allocated size via
   `VideoFrame::builder_from_gpu(...).crop_insets(...)` + `on_release(...)`.
   Live-verified across 4 resizes (`1100×700 → 900×600 → 1240×780 → 960×640`)
   at scales **1×, 1.5×, and 2×**: all stayed 100%
   `GPU presentation (dma-buf frames)` with 0 CPU frames and 0 Vulkan errors.
2. **Frame buffer lifetime & release synchronization (`3606b6e`):** Fixed 6
   lifetime/release edge cases across view close, tab switch, renderer crash,
   event coalescing, and CPU fallback so every emitted frame is released once
   only after GPU reads complete.
3. **Private window extension isolation & crashed cleanup (`28574d8`):** Parses
   `InstalledExtensions.json`, copies only `enabled && !removed &&
   privateBrowsingAllowed` `.xpi` files, never copies `Storage/` or full
   `Settings.json`, preserves `--profile-dir` on `window.private`, fixes
   `view_is_private` for `view_id == 0`, and cleans up crashed
   `/tmp/solene-private-*` / `/tmp/solene-private-data-*` directories at next
   startup via `.solene-live.lock` (`File::try_lock`) without touching live
   private windows.
4. **`bridge-smoke` mouse-leave flake (`417fded`):** Suppressed bootstrap
   `about:blank` backing-store frames in `BridgeView` before navigation commits,
   and waited for `#target` (`#ddd`) paint plus `MouseMove` delivery before
   sending `MouseLeave` in `bridge/test/bridge_smoke.cpp` (eliminating the
   Compositor-vs-Hub two-socket ordering race). Verified **30/30 consecutive
   passes** (down from 4/30 failures in baseline).
5. **Lenient config parser (`29d0e5c`):** Replaced `#[serde(deny_unknown_fields)]`
   with `parse_config_lenient` so unknown keys, unknown sections, and comments
   are tolerated and preserved, and one invalid field keeps only its own
   last-good/default value (with line-numbered error) while all other valid
   settings apply.
6. **Download open confirmation (`3340a3e`):** Added modal
   `PromptKind::OpenDownload` (Cancel focused) before spawning `xdg-open`,
   flagging `.desktop` files, scripts, executables, ELF/`#!`/`MZ`/`[Desktop
   Entry]` magic bytes, executable bits, symlinks, double extensions, bidi RLO
   spoofing, and space-padded names.
7. **Popup user-gesture hardening (`e7fd407`):** Restricted popup activation to
   Primary/Middle clicks and non-repeat unmodified Enter or Space outside IME
   within a **1.5 s** window, cleared on focus loss, visibility hide, scroll,
   tab switch, and navigation.
8. **Extension popup chrome, real icons, and context menus (`0e915b0`):**
   Removed the extra 32 px popup header (closes on Escape/scrim), wired real
   RGBA extension icons (`ExtensionToolbarIcons` / `icon_rgba`) into toolbar and
   manager cards, wired `ExtensionMenus` items into right-click context menus
   (API v8), fixed duplicate sibling keys in `view/extensions.rs`, and fixed
   `Options` button navigation from `solene://extensions`. Live-verified with a
   real `.xpi` (32×32 icon, headerless popup, options page, context menu click
   setting badge `OK`).
9. **Security, privacy, data loss, bridge, performance, polish, dead code:**
   - Blocked untrusted pages and extensions from opening `solene://` or unsafe
     schemes (`cfa7ab0`).
   - Hardened prompt site formatting against lookalikes/bidi/long hostnames and
     capped theme/bookmark file reads (`fd09e11`).
   - Disabled remote search suggestions in private windows and stopped sending
     URL-like inputs to remote search suggestion endpoints (`44e808c`).
   - Locked concurrent bookmark/session writes and preserved damaged files with
     `.corrupt` backups instead of silently clobbering (`fe62893`).
   - Fixed bridge view teardown re-entrancy, owner popup/sidebar cleanup, and
     shutdown ordering (`5e28da5`).
   - Offloaded debounced session writes onto a background `solene-session-io`
     thread (`622d6f6`).
   - Added toolbar `Private` badge pill, omitted hardcoded mock `RECENTS` on the
     real engine, preserved Settings themes-folder path casing verbatim under
     Wavestorm, and added Settings selected-item sunset gradient (`086e943`).
   - Removed all 36 `allow(dead_code)` / `allow(unused_imports)` suppressions
     and deleted dead fields/methods (`2126ef0`).

### Verified checks and measurements (`review-3-5`)

- `cargo xtask check`: **pass** (fmt, clippy `-D warnings`, boundary,
  forbidden-name, notice checks; 9 `solene` + 46 `solene-core` + 17 mock +
  195 `solene-ui` + 30 `xtask` = **297 tests, 0 failures**).
- Real-engine tests & clippy: `cargo test -p solene-engine --features real
  --lib` (**6/6 pass**, API v8 ABI layout assertions), `cargo test -p solene
  --features real` (**9/9 pass**), `cargo clippy -p solene-engine --features
  real --all-targets -- -D warnings` (**clean**), `cargo clippy -p solene
  --features real --all-targets -- -D warnings` (**clean**).
- `rune check --a11y`: **no issues found (62 files checked)**; `rune check
  --pins-only`: **Rune pins agree**.
- `bridge-smoke`: **30/30 consecutive passes** (0 failures); ASan
  `bridge-smoke` (`ASAN_OPTIONS=detect_leaks=0 ./target/asan-bridge/bridge-smoke`,
  API 8): **pass**, 0 AddressSanitizer errors.
- `real-smoke`: all 4 modes (**default, `--normal`, `--private-history`,
  `--drop-on-engine-thread`**) **pass** with 0 leftover `ladybird-*` processes.
- Visual UI check (`solene-ui-check`): rendered and visually inspected Settings,
  headerless extension popup, and Private window badge across Neutral Light,
  Neutral Dark, and Wavestorm at 1280×800 @2×.
- Fault-injection test audit: 5/5 targeted mutations (disabling `solene://`
  popup guard, widening popup gesture window to 5 s, breaking DMA-BUF
  `crop_insets`, skipping `.corrupt` session backup, leaking `Storage/` into
  private profile) were caught immediately by unit tests.
- Live real-browser stress suite (isolated temp profiles, real engine):
  - **20 tabs + restart:** 20/20 tabs loaded simultaneously, GPU presentation
    (`dma-buf frames`) active in `solene://diagnostics`, clean `SIGTERM` exit
    with 0 leftover helpers, and 20/20 tabs restored on restart.
  - **Helper kills:** `SIGKILL` of `ladybird-render` displayed crash UI without
    crashing Solene and `Ctrl+R` recovered the tab; `SIGKILL` of `ladybird-gpu`
    kept Solene alive and navigable to a new page.
  - **Private window isolation & crash cleanup:** clean exit removed both `0700`
    temp dirs with 0 normal profile writes (`session.toml`, `History.db`
    absent); `SIGKILL` of one private window while a second private window ran
    caused the next startup to delete the crashed dirs while preserving the live
    private window's dirs.
- **1-hour automated browsing soak test** (real `solene` binary, isolated temp
  profile, continuous local HTTP articles/redirects/canvas/SVG/scroll/find/tab
  open-close/history/diagnostics):
  - **Duration:** `60.06 min` (`1,464` cycles, **`2,165` navigations**,
    **`491` tabs opened / `488` closed**, `0` errors).
  - **Memory (RSS):** `solene` `234.0 MiB` (0m) → `252.0 MiB` (30m) →
    **`233.9 MiB`** (60m, peak `256.3 MiB`); 6-process tree `589.6 MiB` (0m) →
    `627.0 MiB` (30m) → **`608.0 MiB`** (60m, peak `629.2 MiB`). No memory leak.
  - **Open FDs:** `solene` `134` → `129` → **`123`** (peak `134`);
    `ladybird-gpu` `43` → `38` → **`37`**; `ladybird-render` `47` → `45` →
    **`45`**; `ladybird-net` bounded sawtooth `86–267` (periodic pool cleanup,
    ending at `86`); total tree FDs `315` → `479` → **`291`** (peak `481`). No
    FD leak.
  - **GPU mode & exit:** `GPU presentation (dma-buf frames)` active for the full
    hour (`cpu_fallback: false`), clean `SIGTERM` exit (`code 0`), **0 leftover
    `ladybird-*` processes**.
