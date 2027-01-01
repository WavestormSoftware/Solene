# LibWebView capabilities at Ladybird 839165a3e293f736395ac4268ce3c5ea1f489e99

> Read at 2026.52.0. The engine is at `2026.53.1` (`bfaa25584bf46c235452176ab9225e4927d68e03`) now, so line numbers have moved.
> What changed since is at the end.

Method: read headers and sources in a sparse checkout of that commit and checked symbols with `nm -DC --defined-only liblagom-webview.so` from the prebuilt SDK.
Nothing was compiled or run, so no behavior here is measured. "Exported" means the symbol is defined in the .so.

Abbreviations: VI = `Libraries/LibWebView/ViewImplementation`, App = `Libraries/LibWebView/Application`, Settings.h etc. are in `Libraries/LibWebView`, LWC = `Libraries/LibWebCommon`. Bridge paths are in `bridge/src`.
Work sizes: small = one or two calls or callbacks; medium = a flow with state or several events; large = a new subsystem.

General facts
- `Badge<T>` parameters block some public methods. Protected members (VI.h from 954) are reachable from `BridgeView`.
- Ladybird's session file, bookmarks, PiP window and default-browser code live in `UI/Qt` or `Services/Hub`, not in the .so.
- The bridge turns off crash reports, background networking and filter-list updates (engine.cpp:839-847).

## Page features that are silently missing today (not asked, but relevant)
The bridge does not set these callbacks, so the page feature has no UI:
- `<select>` dropdown: `on_request_select_dropdown` VI.h:872-873, answer `select_dropdown_closed` :638
- color picker :841 (answer :635), date picker :842 (answer :636)
- form validation message :871, pointer lock notice :840
- passkey prompts :855-868, wake lock :884, drag, spell checker
- `before_unload` is auto-accepted (view.cpp:145-147); external URLs are always denied (view.cpp:154-156)

## 1. Session history
- Go by delta `traverse_the_history_by_delta` VI.h:369; go to a step `traverse_the_history_to_step(i32)` :370. Exported.
- List: `session_history_traversal_items(int direction)` :371, VI.cpp:1397-1420. Gives {step, url}, nearest first, for back (-1) or forward (+1). No titles. Join with `HistoryStore::entry_for_url` (HistoryStore.h:75) or titles cached by Solene.
- Snapshot `session_history_snapshot()` :373, restore `restore_session_history_from_snapshot()` :374 (VI.cpp:5370-5388). Exported. Struct SessionHistory.h:97-102; `validate_snapshot_is_restorable` :104.
- Restore order as in UI/Qt/Tab.cpp:651-669: create view, `restore_state_of_discarded_tab` (VI.h:379; sessionStorage and mute, VI.cpp:5392-5456), restore snapshot, else navigate. The current entry is loaded again.
- Entry fields: LWC/HTML/SessionHistoryEntryDescriptor.h:84-96.
- Scroll: viewport only (same file :71-74, FIXME says so). Form data: no field; VI.cpp:793 says nothing brings typed text back.
- Change events: `set_reports_session_history(true)` VI.h:384 + virtual `did_change_session_history` :923 (VI.cpp:5516-5538).
- Disk: no serializer in LibWebView. Ladybird's is `UI/Qt/SessionHistorySnapshotStorage.{h,cpp}`, not in the .so; it does not store POST resources (cpp:306). Solene has to write its own, or store URL + scroll only.
- bfcache: none. No setting or API found, and CanonicalNavigable.cpp:2070 says "The displaced document is gone, and its child navigables with it". So back and forward load the page again; how fast was not measured.
- Hidden view alive while a native page shows: yes. `set_system_visibility_state` VI.h:263; wired as `solene_bridge_set_view_visible` (basics.cpp:171-191).
- Bridge today: go_back, go_forward, HISTORY_CHANGED with can_back/can_forward.
- Work: list and go-to-step small; duplicate / reopen closed tab in memory medium; across restarts large.

## 2. Security state
- Issuer, validity dates, TLS version or cipher of the current page: not available. No such field in LibWebView, LibRequests, LibDevTools or the RequestServer IPC files; the only certificate messages are `rejected_certificate` (RequestServerControlClient.ipc:63) and `trust_certificate` (RequestServerControl.ipc:48).
- Mixed content state: not available. Only the spec-internal LWC/MixedContent/ProhibitsMixedSecurityContexts.h was found.
- Can be shown: scheme (https or not); failed load with an SSL reason (LibRequests/NetworkError.h:21-27, texts :54-67); `CertificateError` flags (LibRequests/CertificateError.h:16-33); "you trusted this bad certificate" from `trusted_certificates` (BrowsingSession.h:66-86, with host, port, fingerprint).
- Warning page: `certificate_warning()` VI.h:330-340, shown at `about:certificate` (VI.cpp:1160-1201), only if config variables OfferToTrustSelfSignedCertificates / OfferToTrustInvalidCertificates are on (Settings.h:191-192).
- Hard limit: `answer_certificate_warning` needs `Badge<CertificateUI>` (VI.h:341). Possible own route, untested: `RequestServerManager::trust_certificate(session, exception)` (RequestServerManager.h:139, exported) then reload; `rejected_certificate()` :135 (kept 30 s, cpp:340).
- No certificate error callback. Detect from the URL or load failure.
- Work: honest "secure connection / not secure / trusted exception" label small; native warning medium.

## 3. Site permissions
- Names: only Camera, Geolocation, Microphone, Notifications (LWC/Permissions/Permissions.h:20-25). Decisions Allow, AllowOnce, Block (PermissionManager.h:30-34).
- `PermissionManager` (exported): `decision` :75, `set_decision` :82 (empty = ask), `reset_origin` :83, `set_global_default` :91, `site_decisions(name)` :97, observer :50-54. Get it via `default_session().permission_manager` (App.h:348, BrowsingSession.h:62). Saved to disk for the ordinary session.
- Per view: `site_permission_rows` VI.h:182, `set_site_permission` :184, `reset_site_permissions` :185.
- Global ask/block: Settings.h:396-397.
- Autoplay: global and per site, Settings.h:390-394; allow all, block audio (default), block all (LWC/HTML/AutoplayPolicy.h:16-20).
- Popups: only a global switch (App.h:555). Per site: Solene decides in the new-view event it already gets.
- Sound: no per-site store. Solene stores it and mutes the tab (item 8).
- Clipboard: no stored decision, only a question per paste (VI.h:849, wired).
- Notifications: a granted permission shows nothing today. `create_notification_backend` (App.h:309) defaults to a no-op (App.cpp:4152-4155) and the bridge does not override it. `NotificationBackendFreedesktop` with a default constructor is exported; UI/Qt/Application.cpp:2436 returns exactly that. Small.
- Geolocation: handled by VI's own default callbacks (VI.cpp:4415-4515) and a portal provider; asks only if `Core::GeolocationProvider::is_available()` (App.cpp:4442-4448).
- Bridge today: prompt and answer only. Work: small.

## 4. Cookies and storage
- CookieJar.h (exported): `get_all_cookies` :83, `delete_cookie` :81, `delete_all_cookies(url)` :88 (only cookies that match that URL, CookieJar.cpp:667-673), `expire_cookies_accessed_since` :89, `estimate_storage_size_accessed_since` :90, change callback :93.
- Per site list: filter `get_all_cookies` by registrable domain in the bridge.
- Per origin storage: StorageJar.h `storage_keys_in_range` :92, `usage` :95, `clear_storage_key` :90; IndexedDBRegistry.h:50,52; FileSystemStore.h:56-57; ServiceWorkerRegistry.h:138; `RequestServerManager::clear_cache_of_site` (cpp:613-635).
- Ready recipe that clears all of these for one origin: App.cpp:1544-1572 (that function is private; copy the call order).
- Global with a time bound (exported): `estimate_browsing_data_size_accessed_since(since)` App.h:532, `clear_browsing_data({since, delete_cached_files, delete_history, delete_download_history, delete_site_data})` App.h:534-546, App.cpp:4190-4293.
- Limits:
  - only a start time, no end time
  - `delete_site_data` is one switch for cookies, storage, HSTS, HTTP auth, IndexedDB and service workers. "Cookies only" needs `expire_cookies_accessed_since`
  - `delete_history` does not touch Solene's HistoryStore; it calls virtual `did_clear_history_since` (App.h:625). Solene must call `remove_entries_accessed_since` (HistoryStore.h:89) itself
  - sizes are per origin; cookie bytes per site must be computed
- Bridge today: history removal by URL only. Work: clear with range small; per-site list and delete medium.

## 5. Content blocking
- Per page: `on_content_blocking_change` VI.h:785, `content_blocking_snapshot()` :595 -> {site, state, blocked_resources[{host, kind}]} (ContentBlocking.h:16-38).
- Limits: unique host+kind pairs, at most 100, reset per page (VI.cpp:3520-3545). No hit count and no full URLs. The UI must say "trackers from N hosts", not "N requests".
- Switches: Settings.h:419 (default off, :276), per site :423, lists :425-429, own filters :430-431. Built-in list URLs: Settings.cpp:869 onward.
- List files are not in the SDK. Either turn on `set_filter_list_updates_enabled` and background networking (App.cpp:4669-4684), or download them in Rust and call `import_local_content_blocker_list(name, contents)` App.h:344 (64 MiB max, App.cpp:1916). `update_content_blocker_lists` needs a Badge (App.h:342).
- Work: toggle and event small; list management medium.

## 6. Extensions acting on a site
- `ExtensionRegistry::installed()` ExtensionRegistry.h:209, `Extension::has_host_permission(url)` Extension.h:547, action state per tab (title, badge, enabled, popup) Extension.h:137-154.
- This says "may access this site". No event says that a content script ran, and no per-site off switch was found.
- Bridge today: extension JSON per view (extensions.cpp:471-657) without a site-access flag. Work: small.

## 7. Downloads and file pickers
- FileDownloader.h: `download_file(private, url, path, may_replace)` :104 (no prompt), cancel/pause/resume/retry :120-123, remove :126, prune :127, remove since :128, observer :201-208. `Download` :62-81 has speed, time remaining and created time.
- Downloads started by a page always ask for a path (`ask_user_for_download_path`, App.cpp:4105-4125). "No prompt" means Solene answers DOWNLOAD_PATH_REQUESTED at once with the suggested path. No engine change needed.
- Limit: only resumable downloads are stored on disk (DownloadStore.h:65). Solene must keep the finished list.
- Bridge today: observer events, path request, all actions, file picker. Missing: speed, time remaining, created time, clear all. Work: small.

## 8. Audio
- `on_tab_indicator_change(indicator, visible)` VI.h:869: PlayingAudio, UsingLocation, UsingMicrophone, UsingCamera (TabIndicators.h:21-26; indicators linger 3 s, :34). `is_playing_audio()` :672.
- Mute: `set_page_mute_state` :667, `toggle_page_mute_state` :666, `page_mute_state` :665. Per tab. No volume control found.
- Media keys: `MediaSessionCoordinator` (App.h:396) has `now_playing_state`, `state_for_view`, `handle_action_for_view` and accepts a platform backend; no Linux backend exists. A media card in Solene is medium, MPRIS medium.
- Bridge today: none. Work for audio icon and mute: small.

## 9. Page features
| Feature | API | Work | Limit |
|---|---|---|---|
| Fullscreen | `on_fullscreen_window` / `on_exit_fullscreen_window` VI.h:835-836, `set_is_fullscreen` :610, `deny_fullscreen_window` :602, `exit_fullscreen` :601 | small | |
| Picture-in-picture | `supports_picture_in_picture` App.h:253 and `create_picture_in_picture_window` :289 must be overridden; PictureInPictureWindow.h:19-56; model HeadlessWebView.cpp:18-55 | large | needs a second OS window and view |
| Print, save as PDF | not available: no print message in the page client or IPC files searched; only `window.print()` LibWeb/HTML/Window.h:149 | - | alternative: full page PNG |
| Screenshot visible / full | `take_screenshot` VI.h:731 | small | PNG; saves via the download path question (VI.cpp:6196-6271); one at a time |
| Screenshot of a node | `take_dom_node_screenshot` :734 | medium | needs a DOM node id |
| Screenshot of an area | no API; crop the visible frame, `save_screenshot(bitmap)` :733 | small | visible part only |
| Thumbnail | `take_frame_snapshot` :314 | small | scaled frame |
| View source | `get_source()` :520; the result goes to a new tab from virtual `open_blank_new_tab` (WebContentPage.cpp:5141-5153, App.h:478) | medium | default returns nothing, so today the source is dropped; override must return a view at once |
| DevTools | `toggle_devtools_enabled` App.h:570 starts a server on port 6000 (Options.h:77); `launch_devtools_client` :571 | small | needs an external client. No built-in inspector UI; own one is large |
| Run JavaScript | `run_javascript` VI.h:599 (no result); `js_console_input` :600 + `on_received_js_console_result` :822 (result, DebuggerValue LWC/WebView/Debugger.h:52-63) | medium | no request id, so one at a time; runs in the page's own world; shared with DevTools |
| Page text | `request_internal_page_info(Text)` :737, `selected_text` :504 | small | one at a time |
| Reader mode | not available; Solene must supply an extraction script | medium | see Run JavaScript |
| Autoscroll | built in, on by default (LWC/WebView/BrowsingBehavior.h:15, Settings.h:378-379) | none / small for a switch | |
| Hard reload | `reload(BypassCache::Yes)` VI.h:353 | small | bridge calls plain reload (view.cpp:255-263) |
| Hovered link | `on_link_hover` / `on_link_unhover` :770-771 | small | |
| Tooltip | `on_enter_tooltip_area` :783 and the leave callback :784 | small | |
| Find | current and total wired (:881) | - | case sensitivity exists (:515), bridge fixes it to insensitive (find_zoom_context.cpp:45) |
| Zoom | in/out/reset wired; `set_zoom` :388 | small | per host zoom saved in Settings.h:362-371 |
| Favicon | `on_favicon_change(bitmap, url)` :780; `HistoryStore::update_favicon` :73, `favicon_for_origin` :78 | small | |
| Theme color | `on_theme_color_change` :882, background :883 | small | |
| Color scheme | `Settings::set_appearance` Settings.h:346, per view `set_preferred_color_scheme` VI.h:467; force dark per host Settings.h:352-361 | small | |
| Contrast, motion | App.h:549-550 | small | |
| Translation | needs a `Translator` (Translator.h:24); none found for Linux | large | |

## 10. Tab sleeping and memory
- Built in: `TabDiscarder` (created at App.cpp:2930) does nothing until `supports_discarding()` returns true (VI.h:920, default false). Also override `did_request_discard()` :921 and call `set_reports_session_history(true)`.
- Flow: `request_discard` VI.h:292 -> `did_request_discard` -> `keep_state_for_discarding` :378 -> `session_history_snapshot` -> close view -> on select create view and restore (item 1). Example: UI/Qt/BrowserWindow.cpp:1536-1545.
- Blockers (audio, typed text, etc.): DiscardBlockers.h:15-37. Default after 120 minutes hidden, 0 = never (Settings.h:130).
- Limits: waking reloads the page. Memory comes back only when the process ends, and tabs of one origin share a process by default (Settings.h:131).
- Process list: `process_manager()` App.h:369, `update_all_process_statistics` ProcessManager.h:62, `for_each_process_statistics` :42, `resource_usage(pid)` :70; fields pid, memory, CPU (LibCore/Platform/ProcessInfo.h:17-38), type, title, site (Process.h:54-62); `web_content_pid()` VI.h:211.
- Limit: memory is per process, not per tab. Per tab stats `on_performance_stats` VI.h:759 only with ShowTabPerformanceMonitor on; its fields were not studied.
- Bridge today: none. Work: sleeping medium; task manager small.

## 11. Windows
- Views are not bound to a window. The bridge reports windows and tabs with `ExtensionTabs::window_did_report` (ExtensionTabs.h:130) and receives requests (:134); both wired. Moving a tab to another window = new report + resize + visibility.
- Several windows must share one engine: one engine per process, one process per profile.
- Geometry: `set_window_position` VI.h:261, `set_window_size` :262, `update_screen_rects` :409. The bridge reports the viewport as the only screen (view.cpp:411-423), so `window.screenX/Y` are not real. Page requests to move, resize, maximize, minimize, restore: :830-834, not wired.
- Work: small.

## 12. Settings that can be surfaced (Settings.h, setters exported)
- languages :338, appearance :346, content settings and default zoom :349, tab settings (sleep time, processes) :374-375, browsing behavior (autoscroll, primary paste) :378-379, search engines :381-388, autoplay :390-394, permissions :397, Global Privacy Control :402, background networking :407, content blocker :419-431, DNS :433-442 (system, TLS, UDP, HTTPS; Options.h:56-75), config variables :177-201 and :444-447 (disk cache size, connections per download, ...).
- Not in Settings, runtime only: user agent App.h:551, compatibility mode :552, scripting :554, pop-up blocking :555.
- Proxy: only at launch (Options.h:146, :221). Do Not Track: not found (only an extension setting name).
- Changes: `SettingsObserver` Settings.h:218-240.
- Bridge today: search engine, unsigned extensions, telemetry off. Work: small with one generic get/set.

## 13. Passwords, default browser, import
- Password manager and form autofill: not available. `AuthenticationStore` keeps HTTP logins in memory for the session only.
- Passkeys: exist (VI.h:855-868), not wired. Medium.
- Default browser: only an abstract class and a no-op default (DefaultBrowser.h:35-62, App.cpp:3952-3955). The Linux code is UI/Qt/DefaultBrowserLinux.cpp, not in the .so. Solene can do this in Rust.
- Import: not available. Bookmarks are not in LibWebView at all (UI/Qt/BookmarksPage.cpp:53,107).

## Not verified
- All runtime behavior, including the `trust_certificate` + reload route, speed of back/forward, and how much memory sleeping frees.
- Whether the IPC encoding of history entries can be reused for saving to disk.

## Since 2026.53.1
- `wrappedJSObject`, `cloneInto` and `exportFunction` work as in Firefox
  (`LibWeb/Bindings/Rust/src/web_extensions/page_access.rs`). Our own small version is gone.
  A page that gets a raw object of an extension can only hold it ("Permission denied").
- Background pages wait for `ExtensionTabs::ui_did_start()` (`ExtensionTabs.cpp:2081`). The bridge
  calls it once every restored window was reported (`is_starting` in the report).
- `on_withdraw_dialog` and `on_withdraw_file_picker` (VI.h:880, :883): the page that asked is gone.
  The bridge has to forget its question, or the answer reaches the next page that asks.
- Screen sharing goes through the picker of the desktop (`DisplayCaptureManager.cpp:400`).
- Not used: `on_update_select_dropdown` (an open select keeps its old items),
  `on_refresh_extension_menu`, `tabs.keepSpareWebContentProcess` (off, costs memory).
