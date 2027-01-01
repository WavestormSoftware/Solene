# API notes

Facts checked against pinned sources so they do not need looking up twice.
Line numbers are from the pinned source tree; paths are relative to each repo.

Line numbers for Ladybird are from the commit named at each section. The engine is at
`2026.53.1` (`bfaa25584bf46c235452176ab9225e4927d68e03`) now; see the end of `engine-capabilities.md`.

## Ladybird `2026.52.0` (`839165a3e293f736395ac4268ce3c5ea1f489e99`)

### LibWebView host API

- `WebView::Application`: `Libraries/LibWebView/Application.h:91`. Protected ctor
  `explicit Application(Optional<ByteString> ladybird_binary_path = {})` `:601`.
  `ErrorOr<int> execute()` `:99`. Macro `WEB_VIEW_APPLICATION(Type)` `:1041`
  provides `static ErrorOr<NonnullOwnPtr<ApplicationType>> create(Main::Arguments const&, ApplicationArguments&&...)`
  `:1044`. Existing subclasses: `Services/Hub/Application.h:29-30`,
  `Tests/LibWebView/HeadlessTest.h:15-16`.
- `WebView::ViewImplementation`: `Libraries/LibWebView/ViewImplementation.h:152`.
  Protected ctor `explicit ViewImplementation(IsPrivate = IsPrivate::No)` `:984`.
  Pure virtuals `viewport_size()`, `to_content_position()`, `to_widget_position()`
  `:950-952`. Protected `initialize_tab(...)` `:1064`. Existing subclasses:
  `Services/Hub/View.h:15`, `Libraries/LibWebView/HeadlessWebView.h:20`.
- `Documentation/Porting.md` exists and says to subclass both (`:38`, `:43`).
- `UI/Qt/Application.cpp` is a Hub IPC client, **not** a `WebView::Application`
  subclass: `UI/Qt/Application.h:67-69`. Its `platform_presentation_*` methods
  (`:365`, `:367`) send `Hub::UIInfo` (`UI/Qt/Application.cpp:600-602`). The real
  overrides live in `Services/Hub/Application.cpp:874-892`.
- `UI/Qt/RemoteView.cpp` is the Hub proxy, **not** a `ViewImplementation`
  (`UI/Qt/RemoteView.h:29-32`); `set_presents_from_cpu_memory` forwards IPC at
  `UI/Qt/RemoteView.cpp:100`.
- `virtual bool should_coordinate_browser_process() const { return true; }`
  `Application.h:614`. Ownership is passed to extensions as
  `ProfileOwnership::Owner` when true (`Application.cpp:930`), but forced false
  for headless, WebDriver and stats (`Application.cpp:811`).
- `void ViewImplementation::set_presents_from_cpu_memory(bool)`
  `ViewImplementation.h:299`, implementation `ViewImplementation.cpp:1017`.
  It sets a Compositor context flag.
- `platform_presentation_gpu_device()`, `platform_presentation_drm_format_modifiers()`,
  `platform_presentation_render_node()` are virtuals with empty defaults at
  `Application.h:283-285`.
- Frame handoff (public path): `PageBackingStores const& ViewImplementation::backing_stores() const`
  `ViewImplementation.h:721` (public; class public starts `:159`, protected
  `:954`). `PageBackingStores::Frame` has `Gfx::SharedImageBuffer const* shared_image_buffer`,
  `Gfx::IntSize size`, `double device_pixel_ratio`, `Optional<i32> bitmap_id`
  (`Libraries/LibWebView/PageBackingStores.h:29-35`); `Optional<Frame> displayed_frame() const`
  `PageBackingStores.h:39` (implementation `.cpp:11-18`).
  `Gfx::SharedImageBuffer::linux_dmabuf_handle() const` returns
  `LinuxDmaBufHandle const*` under `#elif defined(USE_VULKAN_DMABUF_IMAGES)`
  (`Libraries/LibGfx/SharedImageBuffer.h:50-51`); `LinuxDmaBufHandle` has
  `size`, `drm_format`, `modifier`, `objects`, `planes`
  (`LibGfx/LinuxDmaBufHandle.h:26-35`).
- Protected virtual hooks to override in the view subclass:
  `virtual void did_accept_presented_backing_store(i32, Gfx::IntRect) { }`
  `ViewImplementation.h:971`, and `virtual void release_backing_store(i32 bitmap_id)`
  `ViewImplementation.h:975` (comment: lets the Compositor paint into a backing
  store again; a view whose frames something else still reads may wait first).
  Called from `server_did_paint` at `ViewImplementation.cpp:626,629`; default
  implementation `ViewImplementation.cpp:675`. Frames can also arrive through
  Compositor remote layers (`Application.h:440-455`) or via
  `take_frame_snapshot(...)` `ViewImplementation.h:314` and
  `take_screenshot(...)` `:731`.
- A minimal host: subclass `WebView::Application` + `WEB_VIEW_APPLICATION`,
  override `create_platform_options`, call `ApplicationType::create(...)`.
  `execute()` at `Application.cpp:3896-3940`; in headless mode it requires
  exactly one URL `:3904-3917`, and `HeadlessMode::Test` hits
  `VERIFY_NOT_REACHED` `:3933-3934` (tests spin
  `Core::EventLoop::current().spin_until`, see
  `Tests/LibWebView/TestCompositorStartup.cpp:94-100`).
- `HeadlessWebView::create(theme, size)` `HeadlessWebView.h:25`.
  `load_from_browser_ui(...)` `ViewImplementation.h:327`, `load_html(...)`
  `:351`. Completion callbacks `on_ready_to_paint` `:758`,
  `on_load_finish` `:775`. `take_frame_snapshot` pattern:
  `Tests/LibWebView/TestFullPageScreenshot.cpp:143-148`; note initial
  `about:blank` load at `:60-64`.
- Helper/resource path resolution (`LibWebCommon/WebView/Utilities.cpp`):
  `s_ladybird_binary_path` (the `Application` ctor argument) is treated as a
  directory (`:52-59`), not an executable path. `find_prefix` strips
  compile-time `libexec_path` if present else takes the parent (`:61-71`);
  resource root is `<prefix>/share/Lagom` (`:73-84`, installed at `:86`).
  `Application` ctor calls `platform_init(...)` (`Application.cpp:243,263`);
  ctor signature `Application(Optional<ByteString> ladybird_binary_path = {})`
  `Application.h:601`. `get_paths_for_helper_process` (`Utilities.h:26-30`,
  `Utilities.cpp:89-112`) tries `<prefix>/<libexec>/<name>`, `<prefix>/bin/<name>`,
  then `<app_dir>/<name>`; it never searches `PATH`. Helpers are installed in
  `libexec` (output names `ladybird-gpu`, `ladybird-net`, `ladybird-render`,
  `ladybird-image`, `ladybird-media`, `ladybird-audio`, `ladybird-camera`,
  `ladybird-video`, `ladybird-webrtc`, `ladybird-hub`, `ladybird-probe`,
  `ladybird-symbolizer`; `ProcessManager.cpp:18-44`). Passing `<sdk>/bin` or
  `<sdk>/libexec` as the `Application` directory argument makes prefix/sdk
  resolve; resources at `<sdk>/share/Lagom` and helpers at `<sdk>/libexec`.
- Minimal smoke host pattern: `WebView::Application` subclass with
  `WEB_VIEW_APPLICATION`, override `create_platform_options(...)` (`:608`),
  `create_platform_event_loop()` (`:610`), `should_coordinate_browser_process()`
  (`:614`) as `Tests/LibWebView/HeadlessTest.h:15-24` does (Test mode, no
  SQLite, IsTestMode::Yes, current event loop, false). Load theme from
  `s_ladybird_resource_root/themes/Default.ini`, create
  `HeadlessWebView::create(theme, {800,600})`, wait out initial `about:blank`
  load, then `load_from_browser_ui(URL::Parser::basic_parse(...))`; spin
  `Core::EventLoop::current().spin_until(...)` instead of `Application::execute()`
  (`HeadlessMode::Test` hits `VERIFY_NOT_REACHED` at `Application.cpp:3933-3934`).
  `take_screenshot(ScreenshotType::Full)` returns a `Core::Promise<LexicalPath>`
  (`ViewImplementation.h:731`); attach both resolved/rejected callbacks before
  spinning. `PNGWriter::encode` (`LibGfx/ImageFormats/PNGWriter.h:37`) is the
  direct PNG encoder; `--screenshot-path` sets `browser_options().screenshot_path`
  (`Application.cpp:506,735-736`). Installed CMake package is `LagomConfig.cmake`
  (`Meta/CMake/lagom_install.cmake:9-25`), target alias `Lagom::WebView`
  (`Meta/CMake/targets.cmake:165-180`).

### Extensions

- `Application::begin_extension_install(StringView, ExtensionInstallSource = ExtensionInstallSource::File)`
  `Application.h:172`; `answer_extension_install(u64, bool)` `:173`.
  `show_extension_install_prompt(ExtensionInstallPrompt const&)` `:297`.
- `show_extension_permission_prompt(ExtensionPermissionPrompt const&)` `:300`;
  `answer_extension_permission_prompt(u64, bool)` `:190`.
- `ExtensionActions` is a namespace (`Libraries/LibWebView/ExtensionActions.h:24`).
  `WEBVIEW_API bool dispatch_command(ViewImplementation&, StringView shortcut, bool repeat = false)`
  `:33`.
- `ExtensionRegistry::set_pinned_to_toolbar(StringView id, bool pinned)`
  `ExtensionRegistry.h:160`.
  `reserve_browser_shortcuts(Vector<String> const&)` `:138`.
  `installed() const` `:209`; `InstalledExtension` `:71-92`.
- `create_extension_popup(ViewImplementation&, String)` `Application.h:291`,
  `ExtensionPopup` `ExtensionPopup.h:30`, pure virtual `view()` `:50`.
- `create_extension_sidebar(ViewImplementation&, u64, String)` `Application.h:290`,
  `ExtensionSidebar` `ExtensionSidebar.h:17`, pure virtual `view()` `:26`.
- `virtual bool ui_places_tabs_in_windows() const { return false; }`
  `Application.h:470`; Hub override `Services/Hub/Application.cpp:353`.
- MV3 service-worker-only manifests refused: `Rust/src/web_extensions/manifest.rs:1089-1091`.
  Since patch 0008 they run as an ordinary background page.
  Unsigned extensions blocked unless `allow_unsigned`:
  `Rust/src/web_extensions/registry.rs:554,1186`, setting wired at
  `Application.cpp:942`.

### Build, SDK and toolchain

- CMake options (`Meta/CMake/cmake_options.cmake`): `BUILD_SHARED_LIBS` ON `:1`,
  `ENABLE_GUI_TARGETS` ON `:37`, `ENABLE_INSTALL_HEADERS` ON `:39`,
  `LADYBIRD_ENABLE_UPDATE_CHECK` ON `:42`, `LADYBIRD_BASELINE_CPU_TARGET` OFF
  `:50`, `LADYBIRD_ENABLE_CCACHE` ON `:79`, `LADYBIRD_ENABLE_LTO` OFF `:82`.
  `BUILD_TESTING` comes from `include(CTest)` at `CMakeLists.txt:133-136`
  (default ON). `CMAKE_BUILD_TYPE` is standard CMake; preset `Release` is actually
  `RelWithDebInfo` (`Meta/CMake/presets/CMakeBasePresets.json:23-27`), while
  `Distribution` is Release + static + LTO + baseline CPU (`:84-90`).
- `ENABLE_GUI_TARGETS=ON` builds helpers (`CMakeLists.txt:139-141`) but also
  gates LibWebView/LibWeb/LibGfx (`Libraries/CMakeLists.txt:32-50`) and the Qt
  app, so it requires Qt. `LADYBIRD_ENABLE_UPDATE_CHECK=OFF` removes the public
  `LADYBIRD_HAS_UPDATE_CHECK` define (`Libraries/LibWebView/CMakeLists.txt:242-244`),
  changing public headers (`Application.h:504,838`, `Settings.h:196,273,412`).
- Header install rules cover `<LibX>/*.h` (`Meta/CMake/targets.cmake:46-61`),
  generated `Export.h` (`:185-187`), LibWeb generated headers
  (`Meta/CMake/libweb_generators.cmake`), service IPC endpoints
  (`Libraries/LibWebCommon/CMakeLists.txt:206-218`). Libraries in `lib/`,
  binaries in `bin/`, helpers in `libexec/`, resources in `share/Lagom`
  (`UI/cmake/InstallRules.cmake:14-16,39-61,107-121,361-363`).
- Headers still missing for LibWebView consumers at this tag:
  - `RustFFI.h` has no install rule (`LibWebView/CMakeLists.txt:249`), needed by
    installed `LibWebView/SecurityKeyFFI.h:12`, `LibGC/BlockDescriptor.h:15`,
    `LibRegex/RustRegex.h:16`.
  - `LibMediaCodecs/VocabularyRustFFI.h` and `FFmpeg/FFmpegShimRustFFI.h`
    generated at `LibMediaCodecs/CMakeLists.txt:4-11` but not installed; needed
    by installed `CodecID.h:12`, `DecoderError.h:15`, `Limits.h:10`,
    `TrackType.h:9`.
  - `Services/RequestServer/SiteBinding.h` not installed; needed by installed
    `LibWebView/Application.h:71`, `RequestServerManager.h:25`,
    `HelperProcess.h:23`.
  - Compositor `*Endpoint.h` install under `include/Libraries/LibCompositing`
    (`Meta/CMake/code_generators.cmake:35,80`), but `CompositorClient.h:10-11`
    and `CompositorPresentationClient.h:11-12` include `<Compositor/...>`.
  - `LibWebView/BuildInformation.h` (`LibWebView/CMakeLists.txt:213`) not installed.
- Qt minimum 6.10 (`Meta/CMake/check_for_dependencies.cmake:237,244`,
  `Documentation/BuildInstructionsLadybird.md:5`); Linux Qt components include
  DBus, Positioning and pkg-config `gio-2.0`, `gio-unix-2.0`, `xcb-icccm`
  (`UI/Qt/CMakeLists.txt:5-12`). Compiler minima Clang 19 / GCC 14 / Xcode 16.3
  (`Meta/Utils/find_compiler.py:21-23`), C++23
  (`Meta/CMake/compile_options.cmake:2-4`); docs use clang-22/gcc-16.
  CMake presets need 3.30 (`CMakePresets.json:3-7`), though `CMakeLists.txt:1`
  declares 3.25. Ninja, nasm, Python 3, Git, pkg-config, vcpkg, autoconf/automake/
  libtool/zip/unzip/tar; optional ccache/sccache
  (`Meta/CMake/setup_ccache.cmake:9-11`).
- Rust pinned `1.98.0` + rustfmt/clippy (`rust-toolchain.toml:1-3`). LGPL list
  `Meta/CMake/lgpl-libraries.txt` (`Meta/CMake/licenses.cmake:16`).
- Helper processes (`Meta/CMake/ladybird_helper_processes.cmake:1-13`):
  AudioServer, CameraServer, Compositor, Hub, ImageDecoder, MediaServer,
  RequestServer, SystemProbe, VideoDecoderServer, WebContent, WebRTCClient,
  plus Linux CrashSymbolizer `:16-18`. Installed to libexecdir; output names
  `ladybird-*` (e.g. WebContent → `ladybird-render`,
  `Services/WebContent/CMakeLists.txt:63`).
- Vulkan flags are auto-detected, not CMake options:
  `Meta/CMake/check_for_dependencies.cmake:94-117` sets global `USE_VULKAN=1`
  and Linux `USE_VULKAN_DMABUF_IMAGES=1` when Vulkan + glslang are found;
  `ENABLE_VAAPI` default ON (`cmake_options.cmake:23`) requires libva 1.8+ with
  dmabuf images (`check_for_dependencies.cmake:121-131`). Also `USE_FONTCONFIG`
  `:90-91`; `HAVE_PULSEAUDIO=1` PRIVATE on LibWebView
  (`LibWebView/CMakeLists.txt:274`). Export derived values, not as options.

### Host features around a page (29 Dec 2026)

Ladybird `839165a3`. "(P)" means the line is in the tree with `engine/patches`
applied. Files are in `Libraries/LibWebView` unless named.

- Session history: `set_reports_session_history(true)` makes the engine call
  `did_change_session_history()` for every change, also `pushState` and
  fragments. It does not turn on tab discarding, as `supports_discarding()` is
  false. `session_history_traversal_items(-1 or 1)` leaves out the current entry
  and starts with the nearest (`ViewImplementation.cpp:1442` (P)).
- Leaving a page: `WebContentPage.cpp:5302` (P) `did_request_before_unload`.
  Without a callback the engine leaves at once. Its text argument is the origin.
- Other apps: `ViewImplementation.cpp:1889` (P) `handle_external_url` asks
  `Application::resolve_external_url_handler` (`Application.h:514` (P), default:
  nobody) before `on_request_external_url_confirmation`. A `mailto:` link the
  user clicked skips the question and calls `ExternalURLHandler::launch`. In
  headless mode every such link only gives an error dialog.
- Pickers: `ViewImplementation.cpp:3941-4021` (P). The select rectangle is the
  whole control in device pixels. A text field with a `<datalist>` uses the same
  callback with `DataListSuggestion` items on every key press.
- Fullscreen: the page waits until `set_is_fullscreen(Yes)`; the size may stay
  the same (`ViewImplementation.cpp:3791` (P)).
- Notifications: `NotificationManager::the()` is static and owns the backend
  until the process ends, so the backend must check that the bridge lives.
  `PlatformNotification::page_id` is that of `traversable().display_page()`.
- Site data: `storage_keys_in_range()` of `StorageJar`, `IndexedDBStore` and
  `FileSystemStore` only lists what is in the database, so nothing in test mode.
  A storage key is the serialized origin (`LibWebCommon/StorageAPI/StorageKey.h:26`).
  `CookieJar::delete_all_cookies(url)` misses cookies of other paths; expire each
  one through `update_cookie()`.
- `Application::clear_browsing_data` leaves a history store of the host alone
  (`Application.cpp:4479` (P)).
- Requests of the browser: RequestServer follows no redirect
  (`Services/RequestServer/Rust/src/client.rs:876` (P)); the caller does.
  `start_request` sends cookies unless `IncludeCredentials::No` is given.
- Content blocker counts (`blocked_request_count`, `BlockedResource::count`) and
  `on_requests_blocked` exist only with patch 0003.

## Rune `dev` (`46d482a99c575cacd11a435662526dd2b35d618f`)

- MSRV is Rust 1.99: root `Cargo.toml:215` (`rust-version = "1.99"`),
  `rust-toolchain.toml:2` (`channel = "1.99.1"`), inherited by
  `crates/rune/Cargo.toml:5`. Plan's "Rune needs 1.99 or newer" matches source;
  this machine currently has Rust 1.97.1.
- Native surface (`crates/rune-media-surface/src/native_surface/`):
  - `pub fn push_bytes(&self, frame: ByteFrame, frame_id: u64) -> Result<(), String>`
    `mod.rs:331`.
  - `pub fn push_dmabuf(&self, frame: linux::Dmabuf, frame_id: u64) -> Result<(), String>`
    `mod.rs:521-522`, Linux only.
  - `ByteFrame` fields `width, height, format, color, planes: [Vec<u8>; 2]`
    `types.rs:257-263`.
  - `Dmabuf::on_read(self, f: impl FnOnce(Result<(), String>) + Send + 'static) -> Self`
    Linux `linux.rs:350`. Fires after GPU sampling finishes / copy completes;
    replacing the callback drops the old one; keep 2-3 buffers (`linux.rs:315-349`).
  - `GpuFrame::on_release(mut self, f: impl FnOnce() + Send + 'static) -> Self`
    `gpu_frame.rs:464`.
  - GPU selection: `linux::import_target() -> Option<ImportTarget>` `linux.rs:426`,
    `linux::import_formats() -> Vec<(u32, u64)>` `:433`,
    `linux::device_uuid() -> Option<[u8; 16]>` `:419`. Explicit modifiers only;
    `DRM_FORMAT_MOD_INVALID` forbidden (`linux.rs:5-6`).
  - **Not found in Rune:** `release_backing_store`,
    `platform_presentation_gpu_device`, `platform_presentation_drm_format_modifiers`.
- `rune` re-exports `NativeSurface` and `native_surface` with the default `media`
  feature (`crates/rune/src/lib.rs:874-880`, `Cargo.toml:11,229`). `rune-kit`
  only re-exports `rune-kit-core` (`crates/rune-kit/src/lib.rs:3-12`). No
  `[patch.crates-io]` is needed (`README.md:56-57`).
- CLI flags in `crates/rune-host/src/app/flags.rs`: `--snap` `:150`, `--settle`
  `:245`, `--size` `:255`, `--scale` `:265` (default 2), `--tree` `:396`,
  `--script` `:295`, `--inspect-socket` `:213` (experimental; optional headless
  with `--realtime`). Parsed only when `dev_tooling_enabled()` `:8-13`: debug +
  default `devtools`, or `hot`/`tooling`. Release builds need
  `features = ["tooling"]` (`crates/rune/README.md:466-468`,
  `crates/rune/Cargo.toml:129-136`).
- `rune inspect mcp --socket <path>` requires `--socket`
  (`crates/rune-cli/src/inspect/parse.rs:69,101-106`); binary is package
  `rune-cli` (`crates/rune-cli/Cargo.toml:2,9-10`, `publish = false` `:6`).
- Hot reload via `dx`: exact `dioxus-cli 0.7.10` (`REQUIRED_DX_VERSION`,
  `crates/rune-cli/src/lib.rs:53`; `dx.rs:43-46`) **and** project `[features] hot`;
  other versions skipped unless `RUNE_DX`/`RUNE_DX_UNPINNED=1`
  (`crates/rune-cli/README.md:21-22`). On Windows stock `dx 0.7.10` is skipped
  and `rune dev` defaults to watch-and-restart (`crates/rune-cli/src/dev/mod.rs:94,209-210`).
- Headless works without a display (`crates/rune/README.md:79,466-481`); no-Vulkan
  falls back to `CpuPainter` (`:79-80,432-436`). Linux runtime needs
  `libxkbcommon.so.0`, `libwayland-client.so.0` via `dlopen` (`:65-77`).

### Rune UI APIs used in phase 1

- App/state: `rune::run`, `AppSpec<S>` fields `title,size,min_size,init,view,scenes,fonts,families,setup,poll,on_key`
  (`crates/rune-host/src/app/spec.rs:9-58`); `App::titlebar(Titlebar::new(h))`,
  `Titlebar::controls/own_frame`, `App::color_scheme(ColorScheme::{System,Light,Dark})`,
  `Tx::minimize/toggle_maximized/set_full_screen/set_title/resize_window`;
  `Cx::chrome_insets` / `titlebar_inset` and `El::window_drag`; Linux native
  frame handling in `crates/rune-host/src/window/titlebar/linux.rs`.
- App wiring: `App::init/with_state` moves handles into state; `AppSpec.setup`
  gives a `Waker`; `AppSpec.poll: fn(&mut S, f64, &mut Tx)->bool` runs each
  frame; `Tx::wake_after`, `Tx::request_poll`, `AppHandle::update`; background
  `Waker`/`Latest<T>`/`task::spawn/queue` (`crates/rune-core/src/{latest,task}.rs`).
- Theme/system: `Cx::system_dark`, `Cx::is_reduced_motion`,
  `Tx::set_color_scheme`, `tok::theme(dark)`; Inter is bundled by default
  (`crates/rune-text-fonts/src/fonts/default_fonts.rs:20-26`).
- Style/interaction: `fill/color/radius/corners/border/border_gradient/gradient/linear_gradient/shadow`,
  `hover/press/on_press/on_drag/on_pointer_move/on_hover_change`,
  `focusable/tab_index/focus_ring/focus_highlight/on_key/on_focus_change`,
  `role/label/description/checked/a11y_selected/a11y_hidden`, `el/row/col/text`.
- Input/list: free fn `rune::text_input(&TextEdit, TextStyle)`, `on_edit`,
  `placeholder`, `on_submit`, `on_input_change`, `on_escape`, `select_all_on_focus`;
  `El::virtual_rows`, `El::scroll`, `Tx::focus/blur`; `KeyEvent { key, mods }`.
- Images: `ImageCache::new(waker)`, `load/load_scaled/svg`, `Image::pixels`,
  `El::pixels`/pixels_fit, `rune::icon`; SVG/PNG supported.
- Headless: `--snap OUT --settle --size WxH --scale N --tree OUT --script FILE`,
  `--theme dark|light` (default dark), `--scene NAME`, `--at`, `--frames`;
  `--script` JSON array or `{"events":[...]}` with tap/type/key/resize/wait/mark.
  Headless snapshot of a `NativeSurface` requires GPU; avoid it for phase 1
  snapshots. Tree JSON has `accessibility`, roles/names/rects/focus.
- NativeSurface: `NativeSurface::new()`, keep clone in state; `El::native_surface(&surface, SurfaceFit)`,
  `push_bytes(ByteFrame, frame_id)`, `push_bytes_with_recycler`, `push_dmabuf(linux::Dmabuf, frame_id)`
  with `Dmabuf::on_read`/`GpuFrame::on_release`; no widget registration/input
  bridge; `SurfaceFit::{Fit,Fill,Stretch}`; clear() removes frames.
- Hot reload: `[features] hot = ["rune/hot"]`, `[profile.rune-hot]`, `rune.toml`
  `[dev] patch = [...] bin = ...`; `rune dev` uses dx 0.7.10 hot patch when
  installed with that feature, else watch-and-restart. Rune CLI `rune 0.0.1
  (46d482a99c57)` installed from the pin.

### Bridge implementation notes

- `bridge/README.md` records the LibWebView source file:line citations used by
  the real engine host (`WebView::Application`, `ViewImplementation`, backing
  stores, PNG writer, headless test pattern).
- CPU frames come from `ViewImplementation::backing_stores().displayed_frame()`
  in `did_accept_presented_backing_store`; `set_presents_from_cpu_memory(true)`.
  `release_backing_store` stays with the base implementation after the copy.
  BGRx/RGBx bitmaps are emitted as opaque formats (the x byte is ignored)
  rather than mislabeled premultiplied formats.
- `DisableZygote::Yes` in the headless bridge avoids a surviving zygote after
  `solene_bridge_shutdown`; XDG env overrides are restored on engine-thread exit.
  In normal mode the zygote is left on and helpers/descendants are reaped after
  Application teardown.
- Bridge ABI v2 emits CPU frames only (BGRA/RGBA premultiplied plus opaque
  BGRx/RGBx); DMA-BUF structs are declared for later. One engine per process
  lifetime, including after destroy (LibCore event-loop static state). Popup
  requests are replayed on accept; crash events are wired and killed renderers
  are smoke-tested. Frame IDs stay in an `unordered_set` until released or the
  view closes; emitted dimensions are clamped to `PageBackingStores::Frame::size`
  with the bitmap's real stride. `solene_bridge_release_frame_silent()`
  acknowledges rejected frame events without a host Reply. Consecutive Resize
  commands for one view are coalesced in `BridgeEngine::process_commands`, and
  hidden->visible transitions emit the current backing-store frame. Signal
  forwarding, clipboard permission and profile coordination details found
  during the post-gate review are recorded below.


### Phase 2 host, input and UI notes (checked 27 Dec 2026)

Ladybird `839165a3e293f736395ac4268ce3c5ea1f489e99`:

- Normal host: leave `BrowserOptions.headless_mode` empty, `disable_sql_database =
  No`, `disable_sandbox = No`, `disable_zygote = No`, `is_test_mode = No`;
  test mode forces a temporary profile, strips languages, exposes test
  interfaces, forces CPU painting and clears forced GPU features
  (`Libraries/LibWebView/Application.cpp:843-884,1588-1592`). Options are set in
  `create_platform_options` (`Application.h:608`).
- Profile: `--profile-path <absolute>` is parsed by `BrowserArguments`
  (`Application.cpp:533`, `Profile.cpp:105-121`) and gives one self-contained
  root with `config/`, `data/`, `cache/`, `runtime/`. No public `ProfileRoots`
  override exists; setting XDG env after threads start is unsafe. The bridge
  passes `--profile-path=<dir>` in `Main::Arguments.strings` and never calls
  setenv. SQL database is `<profile>/data/Ladybird.db`
  (`Application.cpp:2932-2934`).
- Sandbox (Linux): helpers install `PR_SET_NO_NEW_PRIVS`, Landlock filesystem /
  network-scope restrictions, then seccomp-BPF (`LibSandbox/Sandbox.cpp:73-79,
  884-1030`, `Seccomp.h:16-65`; renderer `Services/WebContent/main.cpp:352-356`,
  compositor `Services/Compositor/main.cpp:133-166`, RequestServer
  `Services/RequestServer/main.cpp:118-137`). No bubblewrap is used.
  `disable_sandbox` is the only switch; test mode does not disable it.
- Zygote: `Process.cpp:370-403` starts a static `Core::Zygote`; its socket lives
  in a function-local `NeverDestroyed` and has no public stop API. The bridge
  leaves it on in normal mode and, after destroying `Application`, scans `/proc`
  for descendant `ladybird-*` processes (including the zygote and renderers it
  forked) and reaps them with a bounded SIGTERM/SIGKILL sequence so shutdown
  leaves none behind without a long UI-blocking wait. In test mode
  `disable_zygote = Yes`.
- Telemetry: `Settings` keys `crashReportSending = "never"` and
  `backgroundNetworking.enabled = false` (plus filter updates off) are set
  immediately after `Application` creation (`Settings.h:269-274`,
  `Settings.cpp:1022-1034`); `Process::save_crash_report` skips saving when
  `NeverSend` (`Process.cpp:68-78`); `captures_browser_crashes()` stays false
  (`Application.h:617`). SDK built with `LADYBIRD_ENABLE_UPDATE_CHECK=OFF`
  removes UpdateChecker symbols/strings (`Libraries/LibWebView/CMakeLists.txt:242-244`).
  Site issue reports only run from the host hook `report_website_issue()`; the
  bridge never exposes/answers it.
- Frames: `ViewImplementation::set_presents_from_cpu_memory(true)` only stops
  GPU image sharing/early handoff; compositor still paints with GPU Skia when
  available (`Services/Compositor/Rust/src/core/presenting.rs:604-609,907`,
  `presenting/mod.rs:528`). Displayed CPU bitmap is read in
  `did_accept_presented_backing_store` from `backing_stores()`.
- Input: `ViewImplementation::enqueue_input_event(Web::InputEvent)`
  (`ViewImplementation.h:413`) is the single entry point; `InputEvent =
  Variant<KeyEvent, MouseEvent, DragEvent, PinchEvent>` (`QueuedInputEvent.h:20`).
  Mouse/key fields in `Libraries/LibWebCommon/Page/InputEvent.h:29-58,172-209`;
  wheel tick helper `:113-123`; key code enum/helpers `UIEvents/KeyCode.h`.
  IME methods `ViewImplementation.h:646-662` (`set_marked_text_from_input_method`,
  `commit_text_from_input_method`, `unmark_text_from_input_method`,
  `input_method_state`, `on_input_method_state_change`). Focus
  `set_has_system_focus(bool)` `:325`; visibility
  `set_system_visibility_state(VisibilityState)` `:263`; cursor
  `on_cursor_change` `:781`, `Gfx::Cursor`/`StandardCursor`
  `Libraries/LibGfx/Cursor.h:17-102`.
- Dialogs: callbacks `on_request_alert/confirm/prompt` `ViewImplementation.h:786-790`;
  answers `alert_closed()`, `confirm_closed(bool)`, `prompt_closed(Optional<Utf16String>)`
  `:613-616`. New windows: `on_new_web_view(ActivateTab, WebViewHints,
  CanonicalTraversable&)` `:761`; hints `ActivateTab.h:9-12`,
  `WebViewHints.h:25-33`.
- Clipboard: host hooks `clipboard_item()`, `read_clipboard_item(Function)`,
  `insert_clipboard_item(SystemClipboardItem)` `ViewImplementation.h:967-969`;
  `SystemClipboardItem` `LibWebCommon/Clipboard/SystemClipboard.h:12-30`;
  page actions `copy_selection()/cut_selection()/paste_from_clipboard(PasteMode)`
  `:640-642`.
- Crash: `on_web_content_crashed` `ViewImplementation.h:890`;
  `reload()` recovers the same view via
  `prepare_for_navigation_after_crash()` (`ViewImplementation.cpp:1268-1271`).
  Killing a renderer triggers `WebContentClient::did_lose_process()` ->
  `handle_web_content_process_crash` (`Application.cpp:4041-4049`,
  `WebContentClient.cpp:834,872-894`); killing the compositor triggers restart
  up to 3 quick failures then disables GPU painting or crashes
  (`Application.cpp:3419-3515`).

Rune `46d482a99c575cacd11a435662526dd2b35d618f`:

- `NativeSurface` is a cloneable latest-wins mailbox (`rune-media-surface/src/native_surface/mod.rs:214-220,331-438`):
  `push_bytes(ByteFrame, frame_id)` and
  `push_strided_bytes(StridedByteFrame, frame_id)` move planes without copying;
  replacing drops the old frame. `set_waker(Waker)` wakes redraw on push
  (`mod.rs:254,609-640`). `El::native_surface(&surface, SurfaceFit)`
  `rune-el/src/el/visuals/image.rs:142-149`; give it explicit size. Headless
  `--snap` captures CPU frames on the GPU path; software CPU painter treats
  NativeSurface as NeedsGpu (`rune-cpu-boot/src/lib.rs:518-519,571-572`).
- Input: `PointerEvent` local coords and fields
  `rune-el/src/el/handlers/pointer.rs:294-309`; `on_pointer_move_local`
  `rune-el/src/el/layout/pointer.rs:280`; press/drag callbacks
  `rune-el/src/el/handlers/press_drag.rs:35,109,150,184,206,248`;
  `on_wheel(Fn(WheelEvent,Tx)->bool)` `rune-el/src/el/handlers/canvas_input.rs:523`,
  WheelEvent fields `:82-138`. Key: `KeyEvent { key, mods }`
  `rune-core/src/keys.rs:471-475`; `Key` variants `:305-386`; `El::on_key`
  `rune-el/src/el/focus.rs:258`, `on_input_key` only on `text_input`
  `rune-el/src/el/input.rs:390`, app `App::on_key_capture`
  `rune-host/src/app/options.rs:182`. `App::on_ime(fn(&mut S,&Ime,&mut Tx)->bool)`
  `rune-host/src/app/hooks.rs:142`; IME enum `rune-edit/src/ime.rs:12-30`;
  needs `El::ime_cursor` (`rune-el/src/el/layout/pointer.rs:122`). Cursor
  `El::cursor(Cursor)` `rune-el/src/el/layout/pointer.rs:10`, enum
  `rune/src/input/cursor.rs:31-118`. Focus `Tx::focus/blur`
  `rune-el/src/el/tx/focus.rs:48,60`; window focus `Cx::window_focused()`
  `rune-el/src/runtime/cx.rs:355`; visibility `Tx::window_visible()`
  `rune-el/src/el/tx/window.rs:668`; `App::on_focus`/`on_visibility`
  `rune-host/src/app/hooks.rs:46,76`. Clipboard `Tx::copy`
  `rune-el/src/clipboard/tx.rs:167`, `Tx::read_clipboard`
  `:510` (callback a later frame). `App::on_clipboard_change`
  `rune-host/src/app/hooks.rs:374` registers the lazy OS watcher; Solene also
  mirrors the initial clipboard on the first poll.
- Lifecycle: `App::on_close` runs on window close
  (`rune-host/src/window/host/lifecycle/close.rs:415`), while programmatic quit
  (inspect `quit`, Ctrl+Q/menu) runs `App::on_quit`
  (`rune-host/src/app/hooks.rs:279`, `rune-devtools/.../live.rs:338,354`)
  without `on_close`. Solene calls `engine.shutdown()` from both hooks so the
  profile SQLite/CookieJar teardown flushes on every clean quit. UTF-8/WTF-8
  validation uses `Utf16String::from_well_formed_utf8`
  (`AK/Utf16String.h:62-66`, `Utf16String.cpp:67-75`).
- Frame profile evidence: `RUNE_FRAME_LOG=FILE` with Rune's `frame-profile`
  feature writes one JSON row per drawn frame (`rune-host/src/frame/live_log.rs:1-4,66`;
  `rune/Cargo.toml:174`). The feature can be enabled for a measurement build
  with `cargo build -p solene --features real,rune/frame-profile`; normal
  builds omit the instrumentation.

### Post-gate review facts (28 Dec 2026)

Ladybird `839165a3e293f736395ac4268ce3c5ea1f489e99`:

- Clipboard read policy lives in
  `Libraries/LibWeb/Bindings/Rust/src/clipboard/clipboard.rs:257-311`
  (`check_clipboard_read_permission` returning Denied / Granted /
  AskThroughPasteElement) and `read`/`read_text` `:468-565`. A focused, visible
  document with transient activation still gets `AskThroughPasteElement` for
  external clipboard data; `WebContentPage::did_request_clipboard_entries`
  (`WebContentPage.cpp:4061-4120`) then calls
  `ViewImplementation::request_paste_confirmation` (`ViewImplementation.cpp:374-415`,
  callback field `ViewImplementation.h:849-850`) unless the data was written
  by the same page origin (`ViewImplementation.cpp:4054-4083`). In LibWebView
  test mode (`IsTestMode::Yes`) there is no callback: it auto-denies when no
  test answer is set. The embedder grant hook is
  `Document::ClipboardAccessGrantedByEmbedder` (`DOM/Document.h:1692-1697`);
  `Application`'s clipboard is `m_clipboard` / `set_clipboard_text`
  (`Application.h:519,523,1023`, `Application.cpp:4178-4190`), so host
  clipboard updates must keep both the bridge copy and that field in sync.
  Smoke-mode `real-smoke` therefore expects external `readText()` denial,
  while normal mode installs an `on_request_paste_confirmation` callback that
  accepts.
- Signals: `Application::quit_for_signal()` is virtual
  (`Application.h:628`, default `Application.cpp:421-424`) and is registered
  for SIGINT/SIGTERM only when `m_persists_sessions` is true
  (`Application.cpp:3055-3063`); that is false for headless/test mode because
  `might_share_profile` includes `headless_mode` (`Application.cpp:2982-3027`).
  Normal persistent-profile mode installs the handlers; the bridge override
  emits `SOLENE_EVENT_SHUTDOWN_REQUESTED` instead of stopping the engine event
  loop.
- Profile coordination: `Application.cpp:811-830` sets
  `m_should_exit_after_profile_coordination` (`Application.h:107`) and returns
  before Settings/services exist when another process owns the profile;
  `Application.cpp:1578-1592` shows test mode forcing a temporary profile.
  The bridge checks that getter after `Application::create` and returns a clean
  `BACKEND_ERROR` instead of calling `Settings::the()` on a null Settings.
- Bridge callbacks/threading: `Core::EventLoop` keeps process-global signal
  state, so one engine per process lifetime is enforced; shutdown from the
  engine thread is rejected in the C++ bridge before joining. Deferred page
  close callbacks guard their engine pointer with a `weak_ptr` lifetime token
  because Application teardown can pump the deferred queue.

### Viewport scaling, frame recycling, and focus rings (28 Dec 2026)

Ladybird `839165a3e293f736395ac4268ce3c5ea1f489e99`:

- Backing-store over-allocation on resize: `PageBackingStores::Frame`
  (`LibWebView/PageBackingStores.h:29-39`) carries `Gfx::IntSize size` (the
  painted viewport size) alongside `shared_image_buffer`. During
  `ViewImplementation::handle_resize()`, Ladybird's compositor allocates
  backing stores `+256×+256` device pixels larger than the painted rect until
  its 2 s shrink timer fires, so `bitmap.width()/height()` exceeds
  `frame->size` and `bitmap.pitch()` exceeds `frame->size.width() * 4`.
  `BridgeEngine::emit_frame_ready` clamps emitted dimensions to
  `min(frame->size, bitmap.size())` with `stride = bitmap.pitch()` and
  `pixels_len = painted_height * stride <= bitmap.data_size()`, and
  `solene-engine` packs strided rows tightly into pooled buffers.
- `WebContentServer::async_set_window_size`
  (`Services/WebContent/WebContentServerEndpoint.h:12894,15263`) takes
  `Web::DevicePixelSize`, matching `BridgeView`'s device-pixel viewport.

Rune `46d482a99c575cacd11a435662526dd2b35d618f`:

- Frame buffer recycling: `PlaneRecycler::recycle([Vec<u8>; 2])`
  (`rune-media-surface/src/native_surface/types.rs:379-384`),
  `NativeSurface::push_bytes_with_recycler`
  (`rune-media-surface/src/native_surface/mod.rs:339-346`), and
  `NativeSurface::push_strided_bytes_with_recycler` (`types.rs:542-549`) return
  owned `Vec<u8>` plane buffers after upload/replacement/clear/drop so
  `RealEngine` reuses allocations via a bounded pool.
- Focus rings: `Cx::focus_ring(width, offset, color)`
  (`rune-el/src/runtime/cx.rs:340`) overrides the default keyboard focus ring,
  and `El::no_focus_ring()` (`rune-el/src/el/focus/ring.rs:155-160`) suppresses
  focus rings per element while keeping keyboard focus and accessibility.

### Part A foundation notes (28 Dec 2026)

Rune `46d482a99c575cacd11a435662526dd2b35d618f`:

- Secondary windows sharing one app state are supported on Linux through
  `App::shared_window(SharedWindowSpec<S>)` (`crates/rune-host/src/app.rs:598`),
  `Tx::open_shared_window(spec)` (`crates/rune-el/src/el/tx/window.rs:794`), and
  `AppHandle::open_shared_window(spec)` (`crates/rune-host/src/app/handle.rs:339`).
  `SharedWindowSpec::new(key, title, (w, h), view)` lives in
  `crates/rune-host/src/window/spec/shared.rs`; each window has a stable
  `window_key` (`Cx::window_key` / `Tx::window_key`) and shares `S` with the
  primary window. This is enough for several Solene windows from one Rune app
  and one engine.
- Keyboard-only focus rings are built into Rune: `Cx::focus_ring(width, offset,
  color)` (`crates/rune-el/src/runtime/cx.rs:340,428`) sets the default ring and
  shows it only for keyboard focus; `El::no_focus_ring`
  (`crates/rune-el/src/el/focus/ring.rs:155`) suppresses it.
  `Tx::focus_visible()` (`crates/rune-el/src/el/tx/focus.rs:159`) reports the
  current modality; `Cx::keyboard_focus_only` (`cx.rs:618`) keeps pointer
  presses from focusing controls; `El::focus_ring_always` (`ring.rs:132`) opts
  into modality-agnostic rings. Solene sets `cx.focus_ring(2.0, 2.0, accent)`
  and no longer calls `no_focus_ring` on chrome controls, so the outline appears
  after keyboard navigation and not after a mouse click.

Ladybird `2026.52.0` bridge facts for Part A:

- `BridgeView::on_request_paste_confirmation` is
  `Function<void(Function<void(bool)>)>` and `on_cancel_paste_confirmation` is
  `Function<void()>` (`LibWebView/ViewImplementation.h:849-850`). The callback
  is installed per view; the bridge now emits
  `SOLENE_EVENT_CLIPBOARD_READ_REQUESTED` and waits for
  `solene_bridge_answer_clipboard_read()` (API v3). Suppressed/inactive views
  deny immediately; view close/crash cancels pending reads with `false`.
- A single `WebView::Application` can own many `ViewImplementation` views;
  `ViewImplementation::for_each_view` (`ViewImplementation.h:165`) and
  `Application::active_web_view()` exist, but `Application.h` has no
  create-window/register-window hook. Window identity is a host concept;
  LibWebView's extension window reporting uses opaque `u64 window_id` values
  (`ExtensionTabs::window_id_of`, `WindowReport` in `LibWebView/ExtensionTabs.h`).
  Design: `WindowId` is allocated in `solene-core`; each UI window has its own
  `BrowserState`; view IDs stay global; `WindowId::get()` is passed to the
  bridge for extension tab/window reports and (later) window-scoped extension
  sidebars.
- Rune multi-window check result: yes for the UI (shared state secondary
  windows) and yes for LibWebView (multiple views per Application). One engine
  process stays the rule; private windows are separate `WindowState`s whose
  views use `CreateViewOptions.private = true`, so LibWebView keeps a separate
  private browsing session.

### Part B notes: phase 3 features (28 Dec 2026)

Ladybird `839165a3e293f736395ac4268ce3c5ea1f489e99`:

- History: `WebView::HistoryStore` (`LibWebView/HistoryStore.h:58,66-67,85-86`)
  is created from a `Database::Database` (`LibDatabase/Database.h:129-130`,
  `HistoryStore::migrate_schema(CheckOnly/Apply)`). The Hub pattern
  (`UI/Qt/Application.cpp:1478-1521`) opens `<data>/History`, checks both
  migrations before applying, and falls back to a transient store on failure.
  `BridgeView::did_visit_page` / `did_change_visited_page_title`
  (`ViewImplementation.h:926-927`) call the store unless `is_private()`
  (`ViewImplementation.h:168`). `list_entries(query, offset, limit)` and
  `remove_entry_for_url(url, RemoveHistoryEntryEngagements::Yes)` back
  `HistoryList`/`HistoryRemove`. `Profile::paths().data` and
  `Profile::is_temporary()` (`LibWebView/Profile.h:54-56`) select persistent vs
  memory-backed storage; temporary/test profiles use an in-memory database so
  tests leave nothing on disk.
- Downloads: `FileDownloader` (`LibWebView/FileDownloader.h:52-190`) owns
  downloads; `Application::the().file_downloader()`, observer registration
  `add_observer(Badge<FileDownloaderObserver>, ...)`, `downloads()`, and the
  state transitions `cancel_download`, `pause_download`, `resume_download`,
  `retry_download`, `remove_inactive_download` (`:98-116`). The path prompt is
  the virtual `Application::ask_user_for_download_path` returning
  `Core::Promise<ByteString>`; the bridge application forwards it to the engine
  and resolves/rejects with `ECANCELED`.
- Permissions/auth/file picker: `ViewImplementation` callbacks
  `on_request_permission`, `on_cancel_permission_prompts`,
  `on_request_authentication`, `on_cancel_authentication`,
  `on_request_file_picker` are installed in `view.cpp`; `PermissionPromptRequest`
  fields (`ViewImplementation.h:111-141`) include `name`, `top_level_origin`,
  `is_file`, `show_os_hint`, `kind`, `devices`. Authentication answers go through
  `ViewImplementation::authentication_closed(request_id, Optional<Credentials>)`;
  file picker answers use `WebView::create_selected_file` and
  `file_picker_closed(Vector<SelectedFile>)`.
- Find/zoom/context: `ViewImplementation::find_in_page(Utf16String,
  CaseSensitivity)`, `find_next`, `find_previous`, `find_end`, `zoom_in`,
  `zoom_out`, `reset_zoom`, `zoom_level`; `on_find_in_page` callback reports
  current/total matches. Context menu is the protected virtual
  `did_request_context_menu(ContextMenuRequest)` with `widget_position`,
  `link_navigation`, `navigation`, `image_can_be_copied`, `image_mime_type`,
  `media`, `selected_text`; actions call `copy_context_menu_image`,
  `do_context_menu_media_action(...)`, `select_all`. Zoom changes persist in
  LibWebView `Settings` per host.
- Search/autocomplete: LibWebView `SearchEngine` / `SearchEngineSettings`
  (`WebView::builtin_search_engines()`, `Application::settings()`), and
  `HistoryStore::autocomplete_entries(query, limit)`. Remote search suggestions
  are fetched only when the host enabled `suggestions` through
  `ConfigureSearch`; default is off. The request goes through
  `Application::request_server_client(IsPrivate::No)` and the configured
  engine's suggestion URL; local history/bookmark suggestions never make a
  network request.
- GPU presentation facts: `Gfx::DrmRenderNode` (`LibGfx/DrmRenderNode.h`) is
  `major:minor`; `platform_presentation_*` virtuals are on
  `WebView::Application` (`Application.h:283-287`). `HelperProcess.cpp:609-626`
  passes `--gpu-device` / `--presentation-render-node` / `--drm-format-modifiers`
  to the compositor. `Services/Compositor/BackingStoreFactory.cpp:65-90`
  uses the preferred-device identity (Vulkan `deviceUUID` + `driverUUID`) to
  choose the same GPU and otherwise falls back to linear layouts.
  `Gfx::create_vulkan_context()` (`LibGfx/VulkanContext.h:51`) exposes the
  identity without copying Ladybird internals; BridgeApplication probes it once
  in normal mode so the compositor selects the same discrete GPU. The bridge
  also forwards Rune's `import_target().render_node` and `import_formats()`
  modifiers. `NativeSurface::push_dmabuf` / `GpuFrame::on_release`
  (`rune-media-surface/src/native_surface/linux.rs:345-360`,
  `gpu_frame.rs:430-470`) replace `Dmabuf::on_read` and guarantee one release
  callback on retirement, drop, clear, or import error; failures surface via
  `NativeSurface::last_error()` (`native_surface/mod.rs:282`), which Solene
  polls to switch the affected view to CPU frames.
- Rune `native_surface::linux::import_target/render_node/import_formats` and
  `device_uuid()` live in `rune-media-surface/src/native_surface/linux.rs:390-441`;
  `DmabufBuffer::from_planes` validates plane layout/modifiers (`:85-125`).
  Rune `GpuFrame::from_dmabuf` + `NativeSurface::push_gpu_frame` are at
  `gpu_frame.rs:283`, `gpu_frame/import.rs:207`; `on_release` also fires on
  skipped/superseded frames, so Ladybird backing stores are only released after
  the host acknowledges the frame.

### Phase 3 bridge/UI integration notes (28 Dec 2026)

- `WebView::Application::default_path_for_downloaded_file` is virtual
  (`Application.h:497`) and `path_for_downloaded_file` bypasses
  `ask_user_for_download_path` whenever `browser_options().headless_mode` is
  set (`Application.cpp:4107-4124`). The bridge overrides
  `default_path_for_downloaded_file` in smoke test mode to keep downloads in
  `/tmp/solene-bridge-smoke-<pid>-downloads` and removes that directory at
  shutdown; normal mode keeps the user Downloads directory and exercises the
  path prompt through `ask_user_for_download_path`.
- History DB shares its schema with FaviconStore: `HistoryStore::create(Database&)`
  prepares statements joining a `Favicons` table (`HistoryStore.cpp:272-404`), so
  the bridge must run `FaviconStore::migrate_schema` (both CheckOnly preflight
  and Apply) before `HistoryStore::migrate_schema`; omitting it produces
  `SQL logic error` when opening the History store. Temporary profiles use
  `HistoryStore::create()` transient storage (memory only).
- Rune runs a fast exit by default on normal quit (`fast_exit`,
  `rune-host/src/quit/process.rs`), which skips destructors and code after
  `App::run()`. `rune::orderly_exit()` (`rune/src/lib.rs:796-801`) opts into
  returning from `run()`; Solene calls it for `--private` so the ephemeral data
  directory and engine profile cleanup after `run()` execute. This was verified
  live: before adding it, `/tmp/solene-private-*` directories remained after a
  clean quit; afterward none remained.
- Rune frame-profile JSON (`RUNE_FRAME_LOG`) fields used for Phase 3
  measurements: `t` (ns monotonic), `inputs`, `wakes`, `build`, `paint`,
  `upload`, `encode`, `submit`, `present`, `total`, `cpu` (and `_cpu` variants).
  With `--features real,rune/frame-profile`, 30 wheel events produced exactly
  30 logged scroll frames; GPU run rows 7..36 and CPU run rows 271..300 were
  selected by the uniform 30-frame scroll sequence.
- Headless Rune (`--snap`/`--settle`) uses the mock engine and supports
  `--scene`; new scenes in `state/scenes.rs` populate internal pages/prompts/
  downloads/diagnostics directly without touching the network or home dir.

### Part C notes: phase 4 WebExtensions (28 Dec 2026)

Ladybird `839165a3e293f736395ac4268ce3c5ea1f489e99`, SDK headers under
`~/.cache/solene/engine/<pin>/include/LibWebView/`:

- Initialization/ownership: `Application::initialize_extensions(ProfileOwnership)`
  (`Application.h:692`, `Application.cpp:936-1004`) creates the
  `ExtensionRegistry` at `<profile data>/Extensions/ExtensionUUIDs.json`,
  reserves `browser_shortcuts()`, applies
  `settings().config_variable_as_bool(ConfigVariableID::AllowUnsignedExtensions)`
  (`Settings.h:190`), calls `prepare_installed_for_start()`, then loads each
  installed extension before any tab opens. The `AllowUnsignedExtensions`
  observer (`Application.cpp:219-223`) calls
  `allow_unsigned_extensions_setting_changed()` (`Application.cpp:1458-1472`),
  which updates the registry and unloads newly blocked unsigned extensions.
  Solene sets that setting through `Application::settings().set_config_variable`
  so the observer path runs.
- Registry API (`ExtensionRegistry.h:119-239`): `installed()` returns
  `InstalledExtension` records (`:96-114`: id/name/version/enabled/loaded/
  load_error/can_review/blocked/private flags), `extensions()` returns loaded
  `Extension` objects (`:243`), `installed_permissions(id)` returns
  `ExtensionPermissionGroup` (`:29-32,220`), `set_installed_enabled` (`:221`),
  `remove_installed` (`:222`), `set_installed_private_browsing_allowed` (`:226`),
  `set_pinned_to_toolbar` (`:160`), `is_pinned_to_toolbar` (`:159`),
  `begin_install(source, is_reapproval)` (`:203`), `answer_install` (`:204`),
  `set_allow_unsigned` (`:196`), `reserve_browser_shortcuts` (`:138`),
  `shortcuts()` / `command_target(shortcut)` (`:139-149`). Pin state and
  installed metadata live in the engine; Solene mirrors them in the UI state
  JSON instead of storing duplicates.
- Application hooks (`Application.h:290-305`, overridden by
  `BridgeApplication` in `bridge/src/engine.cpp`):
  `create_extension_popup(owner_view, extension_id)` (`:291`),
  `create_extension_sidebar(owner, window_id, extension_id)` (`:290`),
  `extensions_did_change()` (`:294`),
  `show_extension_install_prompt(ExtensionInstallPrompt const&)` (`:297`),
  `show_extension_permission_prompt(ExtensionPermissionPrompt const&)` (`:300`),
  `close_extension_permission_prompt(u64)` (`:302`),
  `show_extension_notice(title,text)` (`:304`) and `browser_shortcuts()` (`:293`).
  Prompt structs are `ExtensionRegistry.h:34-74` (`ExtensionInstallPrompt` has
  request_id/is_update/title/version_line/intro/groups/kept_intro/kept_groups/
  notice/is_signed/is_reapproval/replaces_folder_copy;
  `ExtensionPermissionPrompt` has request_id/title/intro/groups).
- Install/update flow: `Application::begin_extension_install` calls
  `ExtensionRegistry::begin_install` and on error passes only
  `ExtensionError::message` to `show_extension_notice`, while the useful detail
  (for example the unsupported background service worker line) is only in
  `ExtensionError::detail` and logged with `warnln`
  (`Application.cpp:1213-1232`). The bridge therefore calls
  `registry.begin_install()` itself in `handle_extension_install` and shows
  `message + detail` in its notice so refused MV3 service-worker extensions
  have a clear message. `Application::answer_extension_install`
  (`Application.cpp:1350-1395`) runs the unload/load/notice state machine and
  is still used for accepting/declining.
- Actions/popups/sidebars: `ExtensionActions::click(tab, id)` opens a popup or
  fires onClicked, `toggle_sidebar` toggles a sidebar/side-panel,
  `open_options_page` opens the options page, `dispatch_command(view, shortcut)`
  runs an extension command (`ExtensionActions.h:32-43`;
  `ExtensionActions.cpp:414-455,215-216`). `ExtensionPopup`
  (`ExtensionPopup.h:30-82`) is abstract: a host subclass implements `view()`,
  `did_resize(Gfx::IntSize)` and `did_become_ready_to_show()`. The default
  `Application::create_extension_popup` uses `HeadlessWebView`
  (`ExtensionPopup.cpp:209-267`); Solene instead returns a
  `BridgeExtensionPopup` wrapping a real `BridgeView` (with
  `m_is_extension_popup=true`, `set_owner_view(owner)`,
  `ViewImplementation.h:986,1562`) so popup frames and input flow through the
  normal C ABI view path. `ExtensionPopup::attach_to_view()` installs its
  callbacks (`ExtensionPopup.cpp:44-100`); `Application::open_extension_popup`
  stores the object per owner view and calls `load(url)`
  (`ExtensionPopup.cpp:279-300`). `close_extension_popup(owner_view_id)` removes
  it; our destructor removes the auxiliary view.
  `ExtensionSidebar` (`ExtensionSidebar.h:17-50`) is abstract with `view()` and
  private `set_view_visible(bool)`; `attach()` installs page callbacks and
  `Application::open_extension_sidebar` calls `attach()`, `set_visible(true)`
  and `show(url)` (`ExtensionSidebar.cpp:150-205`). Because Solene reports
  `ui_places_tabs_in_windows() == true`, the browser must call
  `Application::extension_sidebar_opened(view_id)` when it presents the panel
  (`ExtensionSidebar.cpp:203-208`); the bridge schedules that after creation
  and emits a state change.
- Toolbar action state: `Extension::toolbar_state(tab_id, sidebar)` returns
  `ExtensionActionState` (`Extension.h:135-154,428`) with title, badge text and
  RGBA colors, enabled, opens_sidebar, popup_url_path/popup_is_set, icon serial
  and RGBA. `Extension::has_browser_action()` / `opens_sidebar_on_click()` /
  `options_url()` / `has_sidebar()` (`Extension.h:404-419`). The bridge
  serializes these fields and the decoded icon is not sent (UI shows the
  title/badge; icon decoding is an honest limitation).
  `Extension::may_load_resource...` and `ExtensionMenus` exist in the SDK but
  extension context menus are not wired in this phase.
- Tabs/windows model: Solene overrides `Application::ui_places_tabs_in_windows()`
  (`Application.h:470`) to true, so each tab is not its own window. The UI
  reports `WebView::WindowReport` values (`ExtensionTabs.h:33-60`) through
  `ExtensionTabs::window_did_report()` (`ExtensionTabs.h:130`), and the bridge
  installs `ExtensionTabs::set_ui_window_request_handler`
  (`ExtensionTabs.h:134`) to forward `WindowRequest` (`ExtensionTabs.h:64-103`;
  kinds MoveTabs/ActivateTab/SetTabPinned/OpenWindow/ChangeWindow/RemoveWindow)
  to the Rust UI; the UI answers with `window_request_done(request_id, error,
  window_key)` (`ExtensionTabs.cpp:721-737`). Window reports use Solene bridge
  view ids over the C ABI; the bridge translates them to
  `ViewImplementation::view_id()` values, because extension tab ids are the
  engine view ids, not the bridge ids. `WindowReport` privacy validation is in
  `ExtensionTabs.cpp:514-548`.
- Private history: `Profile::is_temporary()` is only true for temporary test
  profiles, so the bridge now passes an explicit
  `SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE` option bit for `--private` runs
  (`solene_bridge.h:103-110`, `BridgeEngine::m_private_profile`); history and
  favicons use `HistoryStore::create()` transient storage in that mode
  (`bridge/src/history.cpp:25-31`).

### Part D notes: phase 5 customization (28 Dec 2026)

- Config path and file format: `solene_core::default_config_path()` resolves
  `$XDG_CONFIG_HOME/solene/solene.toml` or `~/.config/solene/solene.toml`
  (`config.rs:251-268`); tests pass an explicit `ConfigStore` path. `Config`
  fields are `layout` (tabs vertical/horizontal, sidebar_side left/right,
  sidebar_width 160-360, collapsed, frameless, page_card), `toolbar` (left,
  right, address_bar centered/fill, address_shows host/full), `appearance`
  (mode system/light/dark, theme, density compact/normal/roomy, accent),
  `search` (default engine, bangs, suggestions off by default) and `keys`
  (`BTreeMap<chord, action>`). `ConfigStore::save_config` writes atomically via
  `storage::write_atomic` and updates last contents/mtime/error; it refuses to
  overwrite an on-disk file that no longer parses, preserving it and returning
  a line-numbered `ConfigError`.
- Comment-preserving edits (`solene-core/src/settings_edit.rs`): line-based
  updater rewrites only known keys in place, keeps full-line/trailing comments,
  unknown keys/sections and ordering, handles multi-line arrays, appends
  missing known keys/sections and only adds/removes `[keys]` bindings. The
  Settings page saves the same `solene.toml` on every change through this
  function so manual edits and Settings edits share one source of truth.
- Theme files: `ConfigStore::themes_dir()` is `<config dir>/themes`; single
  TOML files are parsed by `solene_core::parse_theme_file` as data only:
  optional `base = "neutral" | "dark"`, top-level booleans
  (`dark`, `square`, `uppercase_mono`, `grid_lines`), optional `spacing` scale
  0.8..=1.4, `[colors]` matching `ThemeTokens` fields as `#rrggbb`/`#rrggbbaa`,
  `[radii]` `radius_window/card/tab/address/button`, and `[fonts]` `sans`/`mono`.
  Unknown fields are rejected with a line-numbered error. `State::tokens()`
  resolves built-ins + configured accent first, then overlays the theme file
  over the base tokens; a bad file records `State.theme_error` with file/line
  and keeps the last good tokens/fallback. File mtime changes are re-read on the
  config poll; Settings has a themes refresh action.
- Built-in accents: `sunset` (default), `ocean`, `forest`, `amethyst`, `mono`
  applied to neutral light/dark; all accent/accent_text pairs
  keep >= 4.5 contrast (unit-tested). `ThemeTokens` owns `String` name/fonts
  and `spacing` (default 1.0) while preserving existing built-in colors,
  radii and fonts exactly. `widgets::sp` scales layout paddings/gaps/row
  heights by `spacing`; `ui_font`/`input_font` select `Family::Named` via
  `Family::try_intern` for custom sans/mono names; `view()` applies
  `radius_for(t, t.radius_window)` to the window shell.
- Settings UI (`solene://settings`, `state/settings.rs`, `view/settings.rs`):
  full scrollable Rune page with sections Appearance (mode, built-in/custom
  themes + refresh, density, accent swatches), Layout (presets Classic vs Wide
  horizontal/right sidebar/Wavestorm, tabs, sidebar side/width, switches),
  Toolbar (left/right reorder/add/remove, address bar layout/shows), Search
  (engine chooser, bangs, suggestions privacy note), Shortcuts (shared
  `solene_core::actions::ACTIONS` list, effective bindings from config+defaults,
  chord validation, conflict prompt with Replace/Cancel, per-action and all
  reset), and About (paths, engine info, reload). `effective_binding_map` /
  `effective_bindings` keep keyboard dispatch and the editor using the same
  rules (config overrides defaults; explicit empty disables an action).
  Preset keys for automation: `settings-preset-classic`,
  `settings-preset-wide`.
- Keyboard dispatch: `action_for_key` reads `config.keys` then the shared
  default chords; extension chords are dispatched after browser actions for
  browser shortcuts reserved via `ExtensionReserveShortcuts`. The command
  palette uses the same action list (`palette.open` default `ctrl+shift+p`);
  Rune `text_input` supplies filtering/IME and `.on_input_key` handles
  Up/Down/Enter/Escape, while the global `on_app_key` guard keeps modal state
  first. Overlays use Rune `.modal_tx(false, ...)` plus a hit-blocking scrim;
  `El::anchored(key, Side::Bottom, Align::End, 6.0)` anchors menus/popups.
  Horizontal tab strips use `row().scroll_x()` for overflow.
- `State::desired_color_scheme()` follows a theme file that pins `dark`, else
  `appearance.mode`.
- `solene_core::update_theme_text` writes theme files line by line and keeps
  comments. A file with inline tables or dotted keys is written anew.

### Default extensions notes (29 Dec 2026)

- `https://addons.mozilla.org/api/v5/addons/addon/<slug>/` gives `guid`,
  `current_version.version` and `.file.{url,hash,size}`. The engine checks
  Mozilla's signature itself, `ExtensionInstallPrompt::is_signed`
  (`ExtensionRegistry.h:49`). For an update `groups` holds only what is new (`:41`).
- `Application::open_blank_new_tab` is what `tabs.create` and `windows.create`
  need from a UI. Without it they fail with "The tab could not be opened".
- The engine closes an extension popup when the page of its owner view starts a
  load, so an empty view must have finished loading before the click.
- `privacy.services.passwordSavingEnabled` needs patch 0007
  (`browser_settings.rs`, `CONTROLLABLE`). The engine keeps no such value between
  starts; Solene keeps the id and sends `RestorePasswordManager`.
- uBlock Origin `js/vapi-scripting.js` reads `self.wrappedJSObject` and inserts
  inline scripts, on the first load of a site. Patch 0006 gives it both. Later
  loads use `contentScripts.register` with `world: "MAIN"`.
- Bitwarden opens `bitwarden.com/browser-start` when it is installed. Solene
  drops tabs that an extension opens in the 15 seconds after it added one itself.

### Extension stores notes (30 Dec 2026)

- Chrome Web Store: `https://clients2.google.com/service/update2/crx?response=updatecheck&prodversion=…&acceptformat=crx3&x=id%3D<ID>%26uc`
  answers XML; its `<updatecheck>` has `codebase`, `hash_sha256`, `size` and
  `version`. The packages are on `clients2.googleusercontent.com/crx/`.
- `addons.mozilla.org/api/v5/addons/addon/<slug or guid>/` works with both. `type`
  is `extension` or, for example, `statictheme`.
- Patch 0008 gives a package of the Chrome Web Store the ID
  `<32 letters>@chromewebstore`, after it checked the proof of the store in the
  CRX3 header (`Rust/src/web_extensions/crx.rs`). `importScripts` works with literal
  names only (`worker_imports.rs`).
- The scheme stays `moz-extension` inside the engine, because uBlock Origin and
  Bitwarden look for it. `solene-services/src/extension_url.rs` swaps the name for
  everything people see and type.
- When a link turns out to be a file, the tab keeps the address of the file for a
  moment after `DownloadChanged` `Added`.
- The pages of the Chrome Web Store call `history.back()` or `forward()` when they
  get the focus. During a load that cancels it. See `focus_waits` in `state/mod.rs`.
- `consent.google.com` waits for a POST to `play.google.com/log?format=…`.
  EasyPrivacy blocks it with `/log?format=`, and the page then refuses every answer.
  The content blocker runs before `webRequest` (`LibFetch/Fetch/Fetching/Fetching.cpp`,
  `content_blocker_response`), so Solene's rule with `redirect=nooptext` answers it
  before uBlock Origin sees it. Patch 0010 allows that for POST.

### Release notes (1 Jan 2027)

- `rune::single_instance` (`rune-shell/src/open_url/instance.rs:76`) claims a socket or named
  pipe; a later process hands over its arguments and gets `false`. They arrive in
  `App::on_open_args` (`rune-host/src/app/hooks.rs:545`), which then has to raise the window
  itself. `rune::release_instance` (`:173`) lets go of the name before the process ends.
- Rune without a Vulkan driver draws with the CPU, and then a native surface stays blank.
  `cx.gpu_adapter_info()` is `None` in that case, and Solene shows pages as plain pictures.
- On Windows `Core::System` has no `unlink`; `FileSystem::remove` works on both.
