# Solene bridge

`libsolene_bridge.so` hosts Ladybird's `LibWebView` out of an installed engine
SDK and exposes the small pure C ABI in `include/solene_bridge.h` for
`crates/solene-engine/src/real/`. It does not touch the UI and builds nothing
from Ladybird.

## Add a command or an event

`bridge/protocol.schema` is the only place where a message is described. Its
header lists the types and attributes. For a new command:

1. Add it to the schema, one line per field. `request_id` is implied.

   ```text
   /// Mutes or unmutes a view.
   command SetMuted {
       view_id: view
       muted: bool
   }
   ```

2. Run `cargo xtask protocol`. It writes `crates/solene-engine/src/protocol.rs`,
   `bridge/src/protocol.h` and `bridge/src/protocol.cpp`. Commit them with the
   schema. `cargo xtask check` fails when they differ.

3. Write the handler in the `bridge/src` file for its topic. It runs on the
   engine thread. The declaration already exists; a missing handler is a link
   error. Reply exactly once, before any event the command causes.

   ```cpp
   void BridgeEngine::handle(commands::SetMuted const& command)
   {
       auto* view = view_for(command);
       if (!view)
           return; // view_for() has replied with "unknown view"
       view->set_page_mute_state(command.muted ? Muted : Unmuted);
       reply_ok(command);
   }
   ```

4. Use it in Rust: `engine.send(EngineCommand::SetMuted { .. })`. Give it an arm
   in `crates/solene-engine/src/mock/`; the compiler asks for it.

Put limits on plain values in the schema (`@nonzero`, `@max(1000)`, `@absolute`).
The bridge then refuses a bad command before it is queued. Checks that need a
view or the engine belong in the handler, as an error reply.

An event is the same in the other direction: add `event Name { .. }`, run
`cargo xtask protocol`, and emit it with designated initializers.

```cpp
emit(events::MutedChanged { .view_id = m_bridge_id, .muted = true });
```

The names after `command` and `event` become the variants of `EngineCommand` and
`EngineEvent`. `EngineEvent::view_id()` finds a field called `view_id`; mark
another field with `@about` when the event belongs to that view.

## Layout

- `include/solene_bridge.h`: the C ABI. Create, send, release a frame, shut
  down, destroy, and the versions.
- `src/api.cpp`: the C entry points. Decodes and checks a command, then queues
  it.
- `src/protocol.{h,cpp}` (generated) and `src/wire.h`: messages to bytes and
  back, bounds-checked.
- `src/engine.cpp`: engine thread, command queue, replies, start and shutdown.
  `src/application.h`: what LibWebView asks of its host.
  `src/helper_processes.cpp`: leaves no process behind.
- `src/view.cpp`, `src/view_commands.cpp`: a page's life. Loading, history,
  popups, resizing, closing.
- `src/frames.cpp`, `src/input.cpp`: pixels out, mouse and keys in.
- `src/basics.cpp`, `src/prompts.cpp`, `src/pickers.cpp`,
  `src/permissions_auth_files.cpp`: clipboard and everything a page asks.
- `src/page_features.cpp`, `src/media.cpp`, `src/find_zoom_context.cpp`,
  `src/logins.cpp`, `src/notifications.cpp`: what a page shows or can do.
- `src/site_data.cpp`, `src/content_blocking.cpp`, `src/preferences.cpp`,
  `src/history.cpp`, `src/autocomplete.cpp`, `src/downloads.cpp`,
  `src/fetch.cpp`, `src/processes.cpp`: the browser around the pages.
- `src/extension*.cpp`: WebExtensions.
- `test/`: `bridge-smoke`, `bridge-features` and their small client.

## Commands that need a patched engine

`SOLENE_ENGINE_PATCHED` in `src/bridge_internal.h` is 1 when the SDK carries the
patches in `engine/patches`. On a stock SDK these commands reply `Unsupported`:
`Screenshot`, `PrintToPdf`, `GetPageSource`, `RunScript`, `SnapshotView`,
`SetVolume`, `FillLogin`, `SetBlockList` with contents, `RemoveBlockList`, and
`SetProxy` with anything but the system proxy. No event comes for logins, media
or requests blocked in the whole browser, and page history has no titles.

On every engine `PrintToPdf` refuses headers and page ranges, and `SetProxy`
refuses a proxy script: Ladybird has none of these.

A command that waits for a page (`when_answered()`) replies with an error when
the page gives no answer in time or its view closes: 120 seconds for a PDF, 30
for a screenshot, the source or a script.

## C ABI contract

- `solene_bridge_send()` takes one encoded command, from any thread, and returns
  once it is queued. Each queued command gets exactly one `Reply` event with its
  request ID.
- A message that does not decode or breaks a rule of the schema is refused at
  once with `INVALID_REQUEST` and gets no reply, as do `NOT_RUNNING` and
  `CLOSED`. What only the engine can judge (unknown view, bad URL) comes back
  as an error reply.
- Both sides carry the hash of the schema. `solene_bridge_create()` refuses a
  host that was built from another one.
- Messages, pixels and file descriptors handed to the event callback are
  borrowed and valid only during the callback. Pixels and descriptors come
  beside the message, never in it.
- `mode` selects `SOLENE_BRIDGE_MODE_NORMAL` (no headless/test mode, persistent
  `--profile-path` from `profile_directory`, SQL database, helper sandboxes and
  zygote on, normal painting) or `SOLENE_BRIDGE_MODE_SMOKE_TEST`
  (`HeadlessMode::Test` + `IsTestMode::Yes`, temporary profile, CPU-only; only
  for smoke tests). Preflight validation rejects mismatched API version or
  unknown flags bits with `BACKEND_ERROR` (`SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE`
  is the only accepted bit, keeping history/favicons in memory for private
  runs) and rejects nonzero reserved fields,
  unknown modes, relative/non-UTF-8/embedded-NUL normal profile paths and
  embedded-NUL SDK paths with `INVALID_REQUEST`. Normal mode requires an
  absolute well-formed UTF-8, NUL-free `profile_directory`. The bridge never
  calls `setenv`; LibWebView parses `--profile-path=<dir>` from its arguments.
  Crash report saving, background networking and update checks are disabled in
  Settings right after Application creation; site issue reports are never
  requested by the host. On Linux helpers install no_new_privs + Landlock +
  seccomp (`disable_sandbox = No`). The WebContent zygote is left enabled in
  normal mode; after Application teardown the bridge enumerates remaining
  descendant `ladybird-*` processes (including the static zygote and renderers
  it forked) and reaps them with a short bounded SIGTERM/SIGKILL sequence so
  shutdown leaves no process behind and does not block the UI thread for
  seconds. A second process on an owned profile is detected by LibWebView's
  profile coordination: `Application::create` returns with
  `should_exit_after_profile_coordination()` true and no Settings, so the
  bridge logs `profile is already in use` and fails `solene_bridge_create`
  with `BACKEND_ERROR` instead of dereferencing a null Settings.
- The single callback runs on the engine thread, so it must be non-blocking and
  must not call `solene_bridge_destroy()`. Calling `solene_bridge_shutdown()`
  from the engine thread itself is rejected with
  `SOLENE_STATUS_INVALID_REQUEST` without joining; from any other thread it is
  blocking and idempotent, closing views,
  stopping the event loop, destroying the application, joining the engine
  thread and reaping helper processes. No callback runs after shutdown returns;
  `solene_bridge_destroy()` then frees the handle and must be called exactly
  once with no racing calls. The callback/userdata pair must stay valid until
  destroy returns. The Rust wrapper backs `user_data` with an own strong `Arc`,
  catches unwinding panics at the FFI boundary and around wake callbacks, and
  lets `Drop` hand destruction to a helper thread if the last handle is dropped
  on the engine thread. It gives malformed or rejected frames back through
  `solene_bridge_release_frame()`, which emits no reply. The Rust wrapper
  recycles owned CPU pixel buffers through an optional `BufferRecycler` and
  pulls events in bounded batches (`Engine::drain_events`) for frame
  coalescing.
- One engine per process lifetime (LibCore keeps process-global event-loop
  signal state; sequential engines after destroy are also rejected with
  `BACKEND_ERROR`). View IDs start at 1; 0 means "no view/opener". A view ID
  stops being valid when its `ViewClosed` event is delivered.
- `ShutdownRequested` is emitted when LibWebView's session signal
  handlers receive SIGINT/SIGTERM (normal persistent-profile mode). The bridge
  overrides `Application::quit_for_signal()` so the engine keeps running until
  the host handles the event and calls shutdown; calling shutdown from the
  engine thread is rejected as above. Smoke/test mode does not install those
  session signal handlers (LibWebView headless/test mode sets
  `m_persists_sessions = false`).
- Frames are CPU frames by default and dma-buf frames after
  `ConfigurePresentationGpu` + `SetViewCpuFrames(use_cpu=false)`.
  `BGRA8888` is premultiplied, `RGBA8888` premultiplied,
  and `BGRx8888`/`RGBx8888` are reported with their own opaque format codes
  (unused x byte ignored). Emitted dimensions use the painted
  `PageBackingStores::Frame::size` clamped to the bitmap (with the bitmap's
  real stride), never an over-allocated compositor backing store left over
  from resizing. Outstanding frame IDs are never evicted by newer frames; the
  host must release every emitted frame, and frames remain releasable until
  released or until their view closes. Unknown frames or duplicate releases
  reply `InvalidRequest`; `solene_bridge_release_frame()` never replies. With a NULL
  callback no frame IDs are recorded.
- Resizes: consecutive `Resize` commands for the same view in one engine batch
  are coalesced to the last one while each command still replies; the bridge
  skips redundant same-size resizes. The host controls the viewport size; page
  `window.resizeTo()` does not change it. Hidden-to-visible transitions emit
  the current displayed frame immediately.
- Unknown flag bits, invalid enum values and malformed UTF-8 do not decode. NaN
  geometry, and any input, focus gain or clipboard copy/cut/paste for a hidden
  view get an `InvalidRequest` reply. Clipboard host text is validated as
  well-formed UTF-8 (WTF-8 rejected) and the bridge also updates
  `WebView::Application::m_clipboard` so page reads and paste-origin checks see
  the same text. In normal mode the view installs
  `on_request_paste_confirmation` and auto-accepts page clipboard reads for
  the mirrored clipboard; smoke/test mode runs LibWebView's test mode, which
  auto-denies external paste confirmation (page-owned clipboard data reads
  still resolve).
- Suppressed popup dialogs are queued without entering the pending-dialog
  map; early answers to guessed dialog IDs are rejected. On accept they are
  tracked and replayed; a suppressed popup that closes itself before accept is
  dropped and observed through its opener's `window.closed` before rejection.
  The view's screen rectangles report the actual device viewport size rather
  than a hardcoded desktop size. A dialog answer with malformed text is refused
  and leaves the dialog open. The layout of the options struct is checked by
  C++ `static_assert`s and a Rust test.
- A page that wants to keep the user (`beforeunload`) sends a `BeforeUnload`
  dialog; closing the view does not ask. A link for another app sends
  `ExternalLinkRequested`; the engine never opens one itself.
- Passwords are never written to a log or repeated in an error.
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
the tests `bridge-smoke` and `bridge-features`. The bridge compiles with C++23, the SDK's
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
  `target/solene-bridge`). Each git worktree has its own `target`, so it builds
  and links its own bridge.
- `SOLENE_BRIDGE_SKIP_BUILD=1` — skip CMake if the library already exists.
- `SOLENE_BRIDGE_CXX` / `CXX` — compiler for a fresh CMake configure.

## Feature test

```sh
env -u DISPLAY -u WAYLAND_DISPLAY ./target/solene-bridge/bridge-features
env -u DISPLAY -u WAYLAND_DISPLAY ./target/solene-bridge/bridge-features --profile /new/folder
```

Runs every command in the sections "Page features", "Sites and data" and
"Logins" of the schema against pages on a local server. What needs a patched
engine must reply `Unsupported` on a stock one and work on a patched one. The
second form starts a normal engine for what the test engine lacks: links to
other apps and data in the database.

## Smoke test

```sh
env -u DISPLAY -u WAYLAND_DISPLAY \
    ./target/solene-bridge/bridge-smoke --output-dir target/bridge-smoke
```

The test checks:
- bridge/API version strings, duplicate-engine rejection with valid options
  (and create-after-destroy rejection), preflight validation (API version,
  flags, reserved, mode, relative profile, embedded NUL in profile/SDK), and
  shutdown called from the engine callback returning `INVALID_REQUEST`;
- unknown view/popup/frame error replies, automatic release of every emitted
  frame, duplicate/unknown release errors, silent release emitting no reply, a
  view with more than 256 held frames releasing its oldest frame successfully
  (no eviction), and no unreleased frames at shutdown;
- loading `https://example.com`, `https://wikipedia.org`, `https://github.com`
  and `https://www.youtube.com/`, saving a PNG of each CPU frame with
  `Gfx::PNGWriter` (recording the actual redirected URLs), resizing the
  Wikipedia view to 900x700 and saving that frame, rejecting over-allocated
  frame dimensions across resize and checking a resize burst settles at its
  exact final dimensions;
- closing a view while it loads a local slow HTTP page, verifying the engine
  still answers;
- `LoadFailed` from a local server that closes without a response (`/fail`);
- popup rejection via a local `window.open` page (no leaked events, pending
  popup cleared), accepting a loaded popup (replayed URL/title/load state), and
  accepting a popup while it is still loading (replayed in-progress state plus
  later title events);
- real-page input: cursor shapes, focus/visibility, mouse buttons/wheel,
  mouse leave and `pointercancel` DOM events, screen geometry, keyboard/text
  input and IME composition state, hidden-view input/focus/clipboard
  rejection, and reserved/modifier/UTF-8 validation errors;
- clipboard round trip with a local page (set clipboard text, paste into a
  textarea, copy selection publishes `ClipboardChanged`), invalid UTF-8 and
  WTF-8 clipboard rejection, and error replies;
- page dialogs with a local page: alert/confirm/prompt payloads, alert ignore
  of accept flag, prompt accept/cancel, invalid UTF-8 rejection without
  clearing the pending dialog, reason to reject unknown dialog IDs, suppressed
  popup dialog/clipboard/copy gating, early answer to a suppressed dialog
  rejected before accept, accepted-popup replay of queued dialog/clipboard/IME
  state, dropped nested popups, self-closing suppressed popup observed through
  the opener then rejected after the bounded settle, unanswered suppressed
  popup at shutdown (no unexposed `ViewClosed`), and pending-dialog cleanup
  when a view closes;
- outgoing title UTF-8 sanitization for lone surrogates; raw clipboard bytes
  are converted with replacement-character decoding before reaching the ABI;
- event-based popup waits for reject/accept/slow states; the suppressed-alert
  pre-accept negative check and the self-close negative check each use one
  documented bounded `100ms` settle (alert IPC delivery and the deferred
  `on_close` callback), so the suite is not wholly sleep-free;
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
stale dialog answer rejected, resize, close while loading, all emitted frames
released, unknown view/frame errors, input focus/key/text, clipboard paste and
page clipboard write/read plus `ClipboardChanged`, visibility, prompt dialog
answer, frame dimensions matching the requested painted viewport after resize,
engine-thread shutdown rejection in the wake callback, no-descendant
shutdown). `real-smoke --normal <profile-dir>` runs the same checks through the
normal persistent-profile host and additionally checks SIGTERM delivers
`ShutdownRequested`, a second process on the same profile exits 1 with the
profile-conflict message, external page `readText()` resolves through the
paste-confirmation callback, 20 loaded tabs before shutdown, profile
DB/settings/telemetry files, absence of crash/update/report files, exact
zygote presence, NoNewPrivs+Seccomp sandboxing of net/GPU/render/image/media
helpers (image and media required), all views closed and zero `ladybird-*`
descendants. `real-smoke --drop-on-engine-thread` exercises dropping the last
`RealEngine` handle from a wake callback on the engine thread (deferred destroy
via helper thread) and checks engine-thread shutdown is rejected:

```sh
env -u DISPLAY -u WAYLAND_DISPLAY ./target/debug/real-smoke
env -u DISPLAY -u WAYLAND_DISPLAY ./target/debug/real-smoke --normal /abs/profile
env -u DISPLAY -u WAYLAND_DISPLAY ./target/debug/real-smoke --drop-on-engine-thread
```

## LibWebView API references

Checked against Ladybird `2026.52.0` (`839165a3e293f736395ac4268ce3c5ea1f489e99`). Solene uses
`2026.53.1` now, so the line numbers have moved:

- `Libraries/LibWebView/Application.h:601` protected
  `Application(Optional<ByteString> ladybird_binary_path)`; `:608`
  `create_platform_options`; `:614` default
  `should_coordinate_browser_process()` returns true; `:1041`
  `WEB_VIEW_APPLICATION` macro.
- `Libraries/LibWebView/Application.cpp:811-830` profile coordination sets
  `m_should_exit_after_profile_coordination` (`Application.h:107`) before
  `Settings`/services exist; `:1588-1592` test mode ignores profile paths.
  `Application::quit_for_signal()` (`Application.h:628`,
  `Application.cpp:421-424`) is virtual and registered for SIGINT/SIGTERM only
  when `m_persists_sessions` (`Application.cpp:3055-3063`), which is false for
  headless/test (`Application.cpp:2982-3027`). `m_clipboard` and
  `set_clipboard_text` are `Application.h:519,523,1023`,
  `Application.cpp:4178-4190`.
- Clipboard policy: `Libraries/LibWeb/Bindings/Rust/src/clipboard/clipboard.rs`
  `check_clipboard_read_permission` `:257-311` (Denied / Granted /
  AskThroughPasteElement), `read`/`read_text` `:487-565`;
  `Libraries/LibWeb/DOM/Document.h:1692-1697`
  `ClipboardAccessGrantedByEmbedder`; `Libraries/LibWebView/ViewImplementation.h:849-850`
  `on_request_paste_confirmation`/`on_cancel_paste_confirmation`,
  `ViewImplementation.cpp:374-415` (test mode auto-denies; callback weak-ptr
  settle); `Libraries/LibWebView/WebContentPage.cpp:4044-4120`
  clipboard entry request/paste-confirmation flow; page-owned write check
  `ViewImplementation.cpp:4054-4083`.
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
- `Libraries/LibWebView/PageBackingStores.h:29-39` `Frame` fields (including
  `size`, the painted viewport size used to clamp emitted frames) and
  `displayed_frame()`; `.cpp:11-18` returns the front bitmap or backup.
- `Libraries/LibGfx/SharedImageBuffer.h:46` `bitmap_if_present()`; `:51`
  `linux_dmabuf_handle()`;
  `Libraries/LibGfx/SharedImageBuffer.cpp:35-36,89` CPU shared buffers are
  `BGRA8888` premultiplied.
- `Libraries/LibGfx/Bitmap.h:88-112,244` scanline/pitch/format/data size.
- `Libraries/LibGfx/ImageFormats/PNGWriter.h:37` `PNGWriter::encode`.
- `Libraries/LibWebView/WebContentPage.cpp:290-293,4997` error pages have
  `about:error` creation URL; `:5224,5307` dialogs/beforeunload callbacks
  (forwarded as `DialogRequested`; suppressed popup requests
  are queued until popup accept).
- `Libraries/LibWebView/WebContentClient.cpp:886-893` deferred crash callback.
- `Libraries/LibWebView/Process.cpp:376` `disable_zygote == Yes` skips the
  static-storage zygote; `:323-326` helpers are spawned with
  `die_with_parent` and their own process group.
- `Libraries/LibWebView/WebContentPage.cpp:5400-5424` `on_new_web_view` popup
  path and `Libraries/LibWebView/ViewImplementation.h:761` callback.
- `Tests/LibWebView/HeadlessTest.h:15-24` and
  `Tests/LibWebView/TestFullPageScreenshot.cpp:60-64` headless application /
  initial `about:blank` load pattern, followed by `Core::EventLoop::exec()`.
