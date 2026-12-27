# Solene bridge

`libsolene_bridge.so` hosts Ladybird's `LibWebView` out of an installed engine
SDK and exposes the small pure C ABI in `include/solene_bridge.h` for
`crates/solene-engine/src/real.rs`. It does not touch the UI and builds nothing
from Ladybird.

## Layout

- `include/solene_bridge.h` — C ABI: opaque `solene_bridge` engine handle,
  opaque 64-bit view/frame/popup IDs, explicit pointer+length UTF-8 strings,
  callback events, request-ID replies, version functions.
- `src/engine.cpp` — engine thread, `WebView::Application` subclass, command
  queue and wake pipe, event marshalling, C API entry points, clean shutdown.
- `src/view.cpp` — `WebView::ViewImplementation` subclass: navigation/title/
  history/load/crash/popup callbacks and CPU frame capture from the displayed
  backing store.
- `src/input.cpp` — mouse, wheel, keyboard, IME, focus, visibility, cursor
  events and input-method state.
- `src/basics.cpp` — clipboard, page dialogs (alert/confirm/prompt) and
  visibility commands.
- `test/bridge_smoke.cpp` — headless C++ smoke test (links the bridge and the
  SDK's `LibGfx` PNG writer).

## C ABI contract

- Commands may be called from any thread and return after being queued; each
  queued command emits exactly one `SOLENE_EVENT_REPLY` with its request ID.
  Synchronous errors (`SOLENE_STATUS_NOT_RUNNING`, `CLOSED`, invalid arguments)
  emit no reply. Command-level errors (unknown view/popup/frame, bad URL) arrive
  as non-OK reply events.
- Strings and frame pixels handed to the event callback are borrowed and valid
  only during the callback. The Rust wrapper copies them immediately.
- `mode` selects `SOLENE_BRIDGE_MODE_NORMAL` (no headless/test mode, persistent
  `--profile-path` from `profile_directory`, SQL database, helper sandboxes and
  zygote on, normal painting) or `SOLENE_BRIDGE_MODE_SMOKE_TEST`
  (`HeadlessMode::Test` + `IsTestMode::Yes`, temporary profile, CPU-only; only
  for smoke tests). Normal mode requires an absolute `profile_directory`.
  The bridge never calls `setenv`; LibWebView parses `--profile-path=<dir>`
  from its arguments. Crash report saving, background networking and update
  checks are disabled in Settings right after Application creation; site issue
  reports are never requested by the host. On Linux helpers install
  no_new_privs + Landlock + seccomp (`disable_sandbox = No`). The WebContent
  zygote is left enabled in normal mode; after Application teardown the bridge
  enumerates remaining descendant `ladybird-*` processes (including the static
  zygote and renderers it forked) and reaps them with a short bounded
  SIGTERM/SIGKILL sequence so shutdown leaves no process behind and does not
  block the UI thread for seconds. Dialog replies validate UTF-8/WTF-8 with
  `Utf16String::from_well_formed_utf8` and leave the pending dialog open on an
  invalid reply; the C ABI layout is checked by C++ `static_assert`s as well as
  the Rust layout test.
- The single callback runs on the engine thread, so it must be non-blocking and
  must not call shutdown/destroy. Call `solene_bridge_shutdown()` (blocking,
  idempotent) to close views, stop the event loop, destroy the application,
  join the engine thread and reap helper processes; then
  `solene_bridge_destroy()` to free the handle. No callback runs after shutdown
  returns. Smoke-test mode disables the LibWebView zygote; normal mode reaps it
  during teardown.
- One engine per process (LibCore keeps process-global event-loop signal state,
  so sequential engines after destroy are not supported). View IDs start at 1;
  0 means "no view/opener".
- API version 2 emits CPU frames only (`SOLENE_FRAME_KIND_CPU`). Shared CPU
  buffers are normally `BGRA8888` premultiplied; `BGRx8888` maps to
  `BGRA8888_PREMULTIPLIED` and `RGBA8888`/`RGBx8888` map to
  `RGBA8888_PREMULTIPLIED`. The dma-buf payload structs are declared in the
  header for a later version and are not emitted yet. Version 2 adds normal
  host mode, mouse/key/IME input commands, cursor and input-method state
  events, clipboard commands/events, and page dialog events/commands.
- The C++ bridge is built with `-fno-exceptions`; allocation failure there
  terminates rather than returning a status.

## Build

```sh
key="$(engine/build-sdk.sh key)"
sdk="$HOME/.cache/solene/engine/$key"

cmake -S bridge -B target/solene-bridge -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_CXX_COMPILER=clang++ \
    -DSOLENE_ENGINE_SDK="$sdk"
cmake --build target/solene-bridge
```

This builds `target/solene-bridge/libsolene_bridge.so` and
`target/solene-bridge/bridge-smoke`. The bridge compiles with C++23, the SDK's
`engine-flags.cmake` definitions (`USE_VULKAN`, `USE_VULKAN_DMABUF_IMAGES`,
etc. — class layout depends on them), `-fno-exceptions`, and an RPATH to
`$sdk/lib`. It links only SDK libraries (`Lagom::WebView`, `Lagom::Gfx`,
`Lagom::Core`, `Lagom::URL`, `Lagom::IPC`, `Lagom::AK`); no Qt.

The crate can also build/link the bridge itself:

```sh
cargo check -p solene-engine --features real
cargo build -p solene-engine --features real --bin real-smoke
```

With the `real` feature, `crates/solene-engine/build.rs` configures and builds
`bridge/` into `target/solene-bridge` using `SOLENE_ENGINE_SDK` (or the cached
SDK for `engine/build-sdk.sh key`), then links `libsolene_bridge` and adds an
RPATH for the build directory. Environment overrides:

- `SOLENE_ENGINE_SDK` — SDK directory (otherwise the cached keyed SDK).
- `SOLENE_BRIDGE_LIB_DIR` — link this existing `libsolene_bridge.so` without
  running CMake.
- `SOLENE_BRIDGE_BUILD_DIR` — CMake build directory (default
  `target/solene-bridge`).
- `SOLENE_BRIDGE_SKIP_BUILD=1` — skip CMake if the library already exists.
- `SOLENE_BRIDGE_CXX` / `CXX` — compiler for a fresh CMake configure.

## Smoke test

```sh
env -u DISPLAY -u WAYLAND_DISPLAY \
    ./target/solene-bridge/bridge-smoke --output-dir target/bridge-smoke
```

The test checks:
- bridge/API version strings, duplicate-engine rejection with valid options,
  and mismatched options API version rejection;
- unknown view/popup/frame error replies, frame release and release errors;
- loading `https://example.com`, `https://wikipedia.org`, `https://github.com`
  and `https://www.youtube.com/`, saving a PNG of each CPU frame with
  `Gfx::PNGWriter` (recording the actual redirected URLs), resizing the
  Wikipedia view to 900x700 and saving that frame;
- closing a view while it loads a local slow HTTP page, verifying the engine
  still answers;
- `LoadFailed` from a local server that closes without a response (`/fail`);
- popup rejection via a local `window.open` page (no leaked events, pending
  popup cleared), accepting a loaded popup (replayed URL/title/load state), and
  accepting a popup while it is still loading (replayed in-progress state plus
  later title events);
- real-page input: cursor shapes, focus/visibility state, mouse buttons,
  wheel, keyboard/text input and IME composition state;
- clipboard round trip with a local page (set clipboard text, paste into a
  textarea, copy selection publishes `ClipboardChanged`) and error replies;
- page dialogs with a local page: alert/confirm/prompt payloads, alert ignore
  of accept flag, prompt accept/cancel, invalid UTF-8 rejection without
  clearing the pending dialog, reason to reject unknown dialog IDs, suppressed
  popup dialog/clipboard/copy gating, accepted-popup replay of queued
  dialog/clipboard/IME state, dropped nested popups, unanswered suppressed
  popup at shutdown (no unexposed `ViewClosed`), and pending-dialog cleanup when
  a view closes;
- outgoing title UTF-8 sanitization for lone surrogates; raw clipboard bytes
  are converted with replacement-character decoding before reaching the ABI;
- event-based popup waits for reject/accept/slow states (the suppressed-alert
  pre-accept negative check allows a short settle so the old leak path runs);
- a 20-view shutdown set (all views must report `ViewClosed`), shutdown
  leaving no descendant helper/zygote processes while the test process is
  still alive, command-after-shutdown returning `CLOSED`, idempotent shutdown,
  and exit status 0.

It runs in `SOLENE_BRIDGE_MODE_SMOKE_TEST` mode (temporary test profile). The
`Crashed` event is wired to `on_web_content_crashed` and mapped in Rust; the
live-window gate test kills a real renderer and reloads the crash page.
`bridge-smoke` can be run twice in a row.

The same trait path is exercised by `real-smoke` (load, CPU frame, renderer
kill/crash/reload, a second renderer killed while an alert is pending with the
stale dialog answer rejected, resize, close while loading, frame release,
unknown view error, input focus/key/text, clipboard paste, visibility, prompt
dialog answer, no-descendant shutdown), and `real-smoke --normal <profile-dir>`
runs the same checks through the normal persistent-profile host and
additionally creates 20 loaded tabs before shutdown, asserts the profile
DB/settings/telemetry files, exact zygote presence, helper NoNewPrivs+Seccomp
sandboxing, all views closed and zero `ladybird-*` descendants:

```sh
env -u DISPLAY -u WAYLAND_DISPLAY ./target/debug/real-smoke
```

## LibWebView API references

Checked against Ladybird `2026.52.0` (`839165a3e293f736395ac4268ce3c5ea1f489e99`):

- `Libraries/LibWebView/Application.h:601` protected
  `Application(Optional<ByteString> ladybird_binary_path)`; `:608`
  `create_platform_options`; `:614` default
  `should_coordinate_browser_process()` returns true; `:1041`
  `WEB_VIEW_APPLICATION` macro.
- `Libraries/LibWebView/Application.cpp:811` only parsed command-line headless
  mode and the `should_coordinate_browser_process()` virtual gate browser
  process coordination; the bridge sets `BrowserOptions.headless_mode` in
  `create_platform_options` (not the CLI argument) and leaves
  `should_coordinate_browser_process()` at its default true, so coordination
  still runs against the temporary profile. `:1578-1592` test mode forces a
  temporary profile; `:4302` maps `allow_popups` to popup blocking (the
  headless bridge sets `AllowPopups::Yes` so popup requests reach the host).
- `Libraries/LibWebCommon/WebView/Utilities.cpp:52-59,73-112` the constructor
  argument is a directory used to find `<prefix>/share/Lagom` and helpers under
  `<prefix>/libexec` then `<prefix>/bin`.
- `Libraries/LibWebView/ViewImplementation.h:299`
  `set_presents_from_cpu_memory(bool)`; `:327` `load_from_browser_ui`;
  `:721` `backing_stores() const`; `:752-776` navigation/title/url/load
  callbacks; `:761` `on_new_web_view`; `:890` `on_web_content_crashed`;
  `:971` `did_accept_presented_backing_store`; `:975`
  `release_backing_store`; `:950-952` pure virtual `viewport_size()`,
  `to_content_position()`, `to_widget_position()`; `:1064` `initialize_tab`.
- `Libraries/LibWebView/ViewImplementation.cpp:619-636` `server_did_paint` calls
  `release_backing_store` then `did_accept_presented_backing_store`;
  `:1017-1023` `set_presents_from_cpu_memory` delegates to the compositor.
- `Libraries/LibWebView/PageBackingStores.h:29-39` `Frame` fields and
  `displayed_frame()`; `.cpp:11-18` returns the front bitmap or backup.
- `Libraries/LibGfx/SharedImageBuffer.h:46` `bitmap_if_present()`; `:51`
  `linux_dmabuf_handle()` (dma-buf, not used in v1);
  `Libraries/LibGfx/SharedImageBuffer.cpp:35-36,89` CPU shared buffers are
  `BGRA8888` premultiplied.
- `Libraries/LibGfx/Bitmap.h:88-112,244` scanline/pitch/format/data size.
- `Libraries/LibGfx/ImageFormats/PNGWriter.h:37` `PNGWriter::encode`.
- `Libraries/LibWebView/WebContentPage.cpp:290-293,4997` error pages have
  `about:error` creation URL; `:5224,5307` dialogs/beforeunload callbacks (the
  bridge auto-dismisses alerts/confirms/prompts since there is no UI yet).
- `Libraries/LibWebView/WebContentClient.cpp:886-893` deferred crash callback.
- `Libraries/LibWebView/Process.cpp:376` `disable_zygote == Yes` skips the
  static-storage zygote; `:323-326` helpers are spawned with
  `die_with_parent` and their own process group.
- `Libraries/LibWebView/WebContentPage.cpp:5400-5424` `on_new_web_view` popup
  path and `Libraries/LibWebView/ViewImplementation.h:761` callback.
- `Tests/LibWebView/HeadlessTest.h:15-24` and
  `Tests/LibWebView/TestFullPageScreenshot.cpp:60-64` headless application /
  initial `about:blank` load pattern, followed by `Core::EventLoop::exec()`.
