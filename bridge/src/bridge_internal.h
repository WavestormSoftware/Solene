#pragma once

#include "protocol.h"
#include "solene_bridge.h"

#include <AK/ByteString.h>
#include <AK/Function.h>
#include <AK/Optional.h>
#include <AK/RefPtr.h>
#include <AK/String.h>
#include <AK/StringView.h>
#include <AK/Utf16String.h>
#include <AK/Vector.h>
#include <LibCore/AnonymousBuffer.h>
#include <LibCore/EventLoop.h>
#include <LibGfx/Bitmap.h>
#include <LibCore/Promise.h>
#include <LibCore/Timer.h>
#include <LibDatabase/Database.h>
#include <LibGfx/DrmRenderNode.h>
#include <LibGfx/SharedImageBuffer.h>
#include <LibRequests/Request.h>
#include <LibURL/URL.h>
#include <LibWebCommon/Clipboard/SystemClipboard.h>
#include <LibWebCommon/HTML/FileFilter.h>
#include <LibWebCommon/PixelUnits.h>
#include <LibWebView/Application.h>
#include <LibWebView/AutocompleteService.h>
#include <LibWebView/CanonicalTraversable.h>
#include <LibWebView/Extension.h>
#include <LibWebView/ExtensionPopup.h>
#include <LibWebView/ExtensionRegistry.h>
#include <LibWebView/ExtensionSidebar.h>
#include <LibWebView/ExtensionToolbarIcons.h>
#include <LibWebView/ExtensionTabs.h>
#include <LibWebView/FileDownloader.h>
#include <LibWebView/HistoryStore.h>
#include <LibWebView/NotificationBackend.h>
#include <LibWebView/PictureInPictureManager.h>
#include <LibWebView/PictureInPictureWindow.h>
#include <LibWebView/SearchEngine.h>
#include <LibWebView/ViewImplementation.h>

// Set when the engine carries the patches in engine/patches. A command that needs one is refused without them.
#if __has_include(<LibWebView/HostHooks.h>)
#    define SOLENE_ENGINE_PATCHED 1
#    include <LibWebView/HostHooks.h>
#    include <LibWebView/PrintOptions.h>
#    include <LibWebView/SessionHistorySerialization.h>
#else
#    define SOLENE_ENGINE_PATCHED 0
#endif

#include <atomic>
#include <cmath>
#include <condition_variable>
#include <cstring>
#include <cstdint>
#include <deque>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace solene {

namespace commands = protocol::commands;
namespace events = protocol::events;

// Text from the engine, made valid UTF-8 for the host.
inline Vector<u8> to_vector(ReadonlyBytes bytes)
{
    Vector<u8> copy;
    copy.append(bytes.data(), bytes.size());
    return copy;
}

inline String to_text(StringView text)
{
    return String::from_utf8_with_replacement_character(text, String::WithBOMHandling::No);
}

inline String to_text(ByteString const& text)
{
    return to_text(text.view());
}

Web::UIEvents::KeyModifier to_web(protocol::KeyModifiers);

// The view a command is for, 0 when it names none.
template<typename Command>
u64 view_id_of(Command const& command)
{
    if constexpr (requires { command.view_id.value_or(0); })
        return command.view_id.value_or(0);
    else if constexpr (requires { command.view_id; })
        return command.view_id;
    else
        return 0;
}

// Gives a frame back without a reply; the host could not use it.
struct SilentFrameRelease {
    u64 view_id { 0 };
    u64 frame_id { 0 };
};

struct Shutdown { };

using QueuedCommand = Variant<protocol::Command, SilentFrameRelease, Shutdown>;

enum class Failure {
    InvalidView,
    InvalidRequest,
    Unsupported,
    Backend,
};

// What a frame event carries beside its message, borrowed until the callback returns.
struct Attachment {
    ReadonlySpan<int> fds {};
    ReadonlyBytes pixels {};
};

struct PendingDialog {
    u64 view_id { 0 };
    protocol::DialogKind kind {};
};

struct PendingClipboardRead {
    u64 view_id { 0 };
    Function<void(bool)> answer;
};

struct QueuedDialog {
    u64 dialog_id { 0 };
    protocol::DialogKind kind {};
    String message;
    String default_text;
};

class BridgeEngine;
class HostFetch;

class BridgeView final : public WebView::ViewImplementation {
public:
    BridgeView(BridgeEngine& engine, u64 view_id, Web::DevicePixelSize viewport_size,
        double device_pixel_ratio, WebView::IsPrivate is_private, Core::AnonymousBuffer theme,
        bool suppressed, u64 opener);
    virtual ~BridgeView() override;

    ErrorOr<void> initialize(Web::HTML::VisibilityState, Optional<WebView::CanonicalTraversable&> = {});
    void set_pending_initial_url(Optional<URL::URL> url);
    void set_waiting_for_initial_about_blank(bool waiting) { m_waiting_for_initial_about_blank = waiting; }
    void begin_event_reporting();
    void navigate_to(URL::URL const& url);
    void reload_from_host(WebView::BypassCache = WebView::BypassCache::No);
    void stop_loading_from_host();
    void traverse(i32 delta);
    void resize(Web::DevicePixelSize viewport_size, double device_pixel_ratio);
    void activate_after_popup_accept();
    void detach_handlers();
    void emit_current_frame();
    void release_backing_store_now(i32 bitmap_id);
    void forget_frames_of_another_page();
    void mark_as_extension_popup(WebView::ViewImplementation& owner_view);
    void mark_as_extension_sidebar(u64 window_id);
    void mark_as_video_window(WebView::ViewImplementation& owner_view);
    // Closed for the host, while its page still has to end.
    void retire() { m_suppressed = m_retired = true; }
    bool is_retired() const { return m_retired; }
    void request_repaint_from_host();

    // Input hooks implemented in input.cpp.
    void install_input_callbacks();
    void detach_input_callbacks();

    // Phase 3 feature callbacks implemented in the feature files.
    void did_request_context_menu(WebView::ContextMenuRequest request) override;
    void did_visit_page(URL::URL const& url, Optional<String> const& title, WebView::HistoryVisitTransition transition) override;
    void did_change_visited_page_title(URL::URL const& url, String const& title) override;

    // Everyday-basics hooks implemented in basics.cpp.
    void request_alert(URL::Origin const& origin, Utf16String const& message);
    void request_confirm(URL::Origin const& origin, Utf16String const& message);
    void request_prompt(URL::Origin const& origin, Utf16String const& message, Utf16String const& default_text);
    void request_set_prompt_text(Utf16String const& text);
    void request_before_unload(Function<void(bool)> answer);
    void answer_before_unload(bool leave);
    void detach_basics();
    void dialog_withdrawn();

    // Implemented in page_features.cpp, pickers.cpp and media.cpp.
    void set_pending_state(Vector<u8> state) { m_pending_state = move(state); }
    void report_indicators();
    bool save_from_context_menu(URL::URL const&, bool prompt_for_path);
    bool answer_select(Optional<u32> item_id);
    bool answer_color(Optional<Color> color, bool done);
    bool answer_date(Optional<Utf16String> value);
    void report_logins(bool enabled);
    void replay_page_features();
    void reset_page_features();

    u64 bridge_id() const { return m_bridge_id; }
    u64 opener_id() const { return m_opener; }
    Web::DevicePixelSize device_viewport_size() const { return m_viewport_size; }
    double device_scale() const { return m_device_pixel_ratio; }
    bool is_suppressed() const { return m_suppressed; }
    bool is_visible() const { return m_visible; }
    void set_visible_state(bool visible) { m_visible = visible; }
    bool should_emit() const;

private:
    void install_callbacks();
    void install_page_feature_callbacks();
    void detach_page_feature_callbacks();
    void install_picker_callbacks();
    void detach_picker_callbacks();
    void install_media_callbacks();
    void detach_media_callbacks();
    void install_content_blocking_callbacks();
    void detach_content_blocking_callbacks();
    void install_login_callbacks();
    void detach_login_callbacks();
    bool restore_pending_state();
    void report_load_failure();
    bool is_blocked_by_filters() const;
    void finish_load_failure(u64 failure, Optional<String> reason);
    void report_theme_color(Optional<u32> color);
    void report_fullscreen(bool fullscreen);
    void report_picker_closed();
    void forget_pickers();
    String dialog_message(URL::Origin const& origin, Utf16String const& message) const;
    void detach_navigation_listener();
    void handle_navigation_load_start(URL::URL const& url);
    void handle_navigation_load_finish(URL::URL const& url);
    void check_history_state();

    // ^WebView::ViewImplementation
    virtual Web::DevicePixelSize viewport_size() const override { return m_viewport_size; }
    virtual Gfx::IntPoint to_content_position(Gfx::IntPoint widget_position) const override { return widget_position; }
    virtual Gfx::IntPoint to_widget_position(Gfx::IntPoint content_position) const override { return content_position; }
    virtual Core::AnonymousBuffer system_theme() override { return m_theme; }
    virtual Optional<ScreenRects> screen_rects() const override;
    virtual void did_accept_presented_backing_store(i32 bitmap_id, Gfx::IntRect damage_rect) override;
    virtual void release_backing_store(i32 bitmap_id) override;
    virtual void did_change_state() override;
    virtual void did_change_session_history(WebView::SessionHistorySnapshot const&, URL::URL const&) override;
    virtual Web::Clipboard::SystemClipboardItem clipboard_item() const override;
    virtual void read_clipboard_item(Function<void(Web::Clipboard::SystemClipboardItem)>) const override;
    virtual void insert_clipboard_item(Web::Clipboard::SystemClipboardItem) override;

    BridgeEngine& m_engine;
    u64 m_bridge_id;
    u64 m_opener { 0 };
    Web::DevicePixelSize m_viewport_size;
    Core::AnonymousBuffer m_theme;
    bool m_suppressed { false };
    bool m_retired { false };
    bool m_detached { false };
    bool m_visible { true };
    bool m_waiting_for_initial_about_blank { false };
    bool m_initial_load_started { false };
    bool m_suppress_bootstrap_frames { false };

    struct HistoryState {
        size_t position { 0 };
        size_t length { 0 };
        bool operator==(HistoryState const&) const = default;
    };
    Optional<HistoryState> m_reported_history;

    // Updated regardless of whether events are currently emitted, so an accepted popup can replay its state.
    struct TrackedState {
        bool load_started { false };
        bool load_in_progress { false };
        bool loaded { false };
        bool load_failed { false };
        bool crashed { false };
        float progress { 0.0f };
        String started_url;
        String final_url;
        String failure_message;
        String crash_reason;
        String url;
        String title;
    };
    TrackedState m_tracked;

    // The same for what the page shows beside its content.
    struct PageFeatures {
        Vector<u8> favicon_png;
        Optional<u32> theme_color;
        protocol::Indicators indicators;
    };
    PageFeatures m_features;
    u64 m_failure_id { 0 };
    bool m_failure_is_pending { false };
    RefPtr<Core::Timer> m_failure_deadline;
    Function<void(bool)> m_before_unload_answer;
    // What the last context menu was about.
    struct ContextMenu {
        u64 id { 0 };
        Optional<URL::URL> link;
        Optional<URL::URL> resource;
    };
    ContextMenu m_context_menu;
    bool m_select_open { false };
    Optional<Web::CompositorContextId> m_frames_context;
    Optional<u64> m_color_picker;
    bool m_date_picker_open { false };

    Optional<URL::URL> m_pending_initial_url;
    Optional<Vector<u8>> m_pending_state;
    u64 m_navigation_listener_id { 0 };
    bool m_has_navigation_listener { false };
    Vector<QueuedDialog> m_suppressed_dialogs;
    Optional<Gfx::Cursor> m_last_cursor;
    Optional<WebView::ViewImplementation::InputMethodState> m_last_input_method_state;
    bool m_has_input_method_state { false };
    Optional<String> m_suppressed_clipboard_text;
};

struct PendingPermissionPrompt {
    u64 view_id { 0 };
    WebView::PermissionPromptRequest request;
    WebView::PermissionPromptCallback callback;
};

struct PendingAuthentication {
    u64 view_id { 0 };
    WebView::ViewImplementation::AuthenticationRequestId request_id { 0 };
};

struct GpuFrameInfo {
    u64 view_id { 0 };
    Optional<i32> bitmap_id;
};

struct PendingFilePicker {
    u64 view_id { 0 };
    bool allow_multiple { false };
};

// Smoke tests keep their downloads out of the real download folder.
ByteString smoke_test_download_directory();

class BridgeDownloadObserver final : public WebView::FileDownloaderObserver {
public:
    explicit BridgeDownloadObserver(BridgeEngine& engine);
    virtual ~BridgeDownloadObserver() override;
    void download_added(WebView::FileDownloader::Download const& download) override;
    void download_updated(WebView::FileDownloader::Download const& download) override;
    void download_removed(u64 id, WebView::IsPrivate is_private) override;
    Badge<WebView::FileDownloaderObserver> badge();

private:
    BridgeEngine& m_engine;
};

class BridgeEngine {
public:
    BridgeEngine(solene_bridge_options const& options, solene_event_callback callback, void* user_data);
    ~BridgeEngine();

    bool start();
    solene_status shutdown();
    solene_status enqueue(QueuedCommand command);

#define DECLARE_HANDLER(name) void handle(commands::name const&);
    SOLENE_FOR_EACH_COMMAND(DECLARE_HANDLER)
#undef DECLARE_HANDLER

    // The view a command is for. Without one these reply with an error and return null.
    template<typename Command>
    BridgeView* view_for(Command const& command)
    {
        auto* view = find_bridge_view(command.view_id);
        if (view && view->is_retired())
            view = nullptr;
        if (!view)
            reply_error(command, Failure::InvalidView, "unknown view"sv);
        return view;
    }

    template<typename Command>
    BridgeView* input_view_for(Command const& command)
    {
        auto* view = view_for(command);
        if (!view || view->accepts_input()) {
            m_last_used_view = command.view_id;
            return view;
        }
        reply_error(command, Failure::InvalidRequest, "view is hidden"sv);
        return nullptr;
    }

    template<typename Command>
    bool require_extensions(Command const& command)
    {
        if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry())
            return true;
        reply_error(command, Failure::Backend, "extensions unavailable"sv);
        return false;
    }

    template<typename Command>
    void reply_needs_patched_engine(Command const& command)
    {
        reply_error(command, Failure::Unsupported, "this engine build does not carry the patch for it"sv);
    }

    // Wraps the callback of a command whose answer comes later. It runs at most once, and not when the time limit
    // passed or the view closed: the command got its error reply then. Safe to call after the engine is gone.
    template<typename Command, typename Callback>
    auto when_answered(Command const& command, AK::Duration limit, Callback callback)
    {
        auto answer_id = expect_answer(command.request_id, view_id_of(command), limit);
        return [this, answer_id, callback = std::move(callback), lifetime = lifetime_token()]<typename... Results>(Results&&... results) mutable {
            auto alive = lifetime.lock();
            if (alive && m_expected_answers.erase(answer_id) != 0)
                callback(std::forward<Results>(results)...);
        };
    }

    // Every handler replies exactly once, before the events its command causes.
    template<typename Command>
    void reply_ok(Command const& command, u64 view_id)
    {
        send_reply(command.request_id, view_id, protocol::EngineReply { protocol::EngineReply::Empty {} }, {});
    }

    template<typename Command>
    void reply_ok(Command const& command)
    {
        reply_ok(command, view_id_of(command));
    }

    template<typename Command>
    void reply_created(Command const& command, u64 view_id)
    {
        send_reply(command.request_id, 0, protocol::EngineReply { protocol::EngineReply::ViewCreated { view_id } }, {});
    }

    template<typename Command>
    void reply_error(Command const& command, Failure failure, StringView message, u64 view_id)
    {
        send_error(command.request_id, view_id, failure, message);
    }

    template<typename Command>
    void reply_error(Command const& command, Failure failure, StringView message)
    {
        reply_error(command, failure, message, view_id_of(command));
    }

    template<typename Event>
    void emit(Event const& event, Attachment const& attachment = {})
    {
        if (!m_callback)
            return;
        m_message.clear_with_capacity();
        protocol::encode(m_message, event);
        deliver(attachment);
    }

    void emit_frame_ready(u64 view_id, Gfx::Bitmap const& bitmap, Gfx::IntSize frame_size);

    // Implemented in input.cpp.
    void emit_cursor_changed(u64 view_id, Gfx::Cursor const& cursor);
    void emit_input_method_state(u64 view_id, WebView::ViewImplementation::InputMethodState const& state,
        double device_pixel_ratio);

    // Implemented in basics.cpp.
    void request_clipboard_read(u64 view_id, Function<void(bool)> answer);
    void cancel_clipboard_reads_for_view(u64 view_id);
    u64 allocate_dialog_id();
    void track_dialog(u64 dialog_id, u64 view_id, protocol::DialogKind kind);
    void remove_pending_dialogs_for_view(u64 view_id);
    String const& clipboard_text() const { return m_clipboard_text; }
    void set_clipboard_text(String text);

    // History and autocomplete (history.cpp / autocomplete.cpp).
    void initialize_history();
    void shutdown_history();
    void record_history_visit(URL::URL const& url, Optional<String> const& title, WebView::HistoryVisitTransition transition);
    void record_history_title(URL::URL const& url, String const& title);
    void shutdown_autocomplete();
    WebView::HistoryStore* history_store() { return m_history_store.ptr(); }

    // Downloads, permissions, HTTP login and file pickers (downloads.cpp / permissions_auth_files.cpp).
    NonnullRefPtr<Core::Promise<ByteString>> ask_user_for_download_path(ByteString const& file);
    void initialize_downloads();
    void shutdown_downloads();
    void notify_download(protocol::DownloadChange change, WebView::FileDownloader::Download const& download);
    void notify_download_removed(u64 id, WebView::IsPrivate is_private);
    void handle_request_permission(u64 view_id, WebView::PermissionPromptRequest const& request, WebView::PermissionPromptCallback callback);
    void handle_cancel_permission_prompts(u64 view_id);
    void handle_request_authentication(u64 view_id, WebView::ViewImplementation::AuthenticationRequestId request_id, URL::URL const& url, WebView::ViewImplementation::NavigatesTopLevelTraversable navigates_top_level);
    void handle_cancel_authentication(u64 view_id, WebView::ViewImplementation::AuthenticationRequestId request_id);
    void withdraw_file_pickers(u64 view_id);
    void handle_request_file_picker(u64 view_id, Web::HTML::FileFilter const& filters, Web::HTML::AllowMultipleFiles allow_multiple);
    void remove_pending_prompts_for_view(u64 view_id);

    // Pickers, media and other apps (pickers.cpp / media.cpp).
    void report_external_link(URL::URL const& url);
    void initialize_media();
    void shutdown_media();
    void report_media(u64 internal_view_id);
    void initialize_location();
    void shutdown_location();
    void initialize_content_blocking();
    void shutdown_content_blocking();
    NonnullOwnPtr<WebView::NotificationBackend> create_notification_backend();
    Optional<u64> view_id_for_page(Web::PageId page_id) const;
    bool reports_logins() const { return m_report_logins; }

    // Downloads for the browser itself (fetch.cpp).
    bool forget_fetch(u64 request_id);
    template<typename Command>
    void start_fetch(Command const&, Optional<ByteString> path);
    void shutdown_fetches();

    // Find, zoom, context menus (find_zoom_context.cpp).
    void emit_find_in_page_result(u64 view_id, size_t current_match_index, Optional<size_t> const& total_match_count);
    void emit_context_menu_requested(u64 view_id, WebView::ContextMenuRequest const& request);
    // WebExtensions (extensions.cpp).
    void initialize_extensions();
    void shutdown_extensions();
    void extensions_did_change(uint32_t change = 0);
    void handle_show_extension_install_prompt(WebView::ExtensionInstallPrompt const& prompt);
    void handle_show_extension_permission_prompt(WebView::ExtensionPermissionPrompt const& prompt);
    void handle_close_extension_permission_prompt(u64 request_id);
    void handle_show_extension_notice(String const& title, String const& text);
    OwnPtr<WebView::PictureInPictureWindow> create_video_window(WebView::WebContentPage&, WebView::CanonicalTraversable&, Gfx::IntSize video_size);
    void video_window_hidden(u64 view_id);
    void video_window_destroyed(u64 view_id);
    void video_window_resized(u64 view_id);
    void close_video_window(u64 view_id, bool keep_playing);
    OwnPtr<WebView::ExtensionPopup> create_extension_popup(WebView::ViewImplementation& owner_view, String extension_id);
    OwnPtr<WebView::ExtensionSidebar> create_extension_sidebar(WebView::ViewImplementation& owner, u64 window_id, String extension_id);
    Vector<String> browser_shortcuts() const;
    void handle_extension_window_request_from_engine(WebView::WindowRequest const& request, WebView::ExtensionTabs::WindowRequestCallback answer);
    void fail_extension_window_requests();
    void report_tab_successor(u64 tab_id, Optional<u64> successor_id);
    void extension_popup_closed(u64 view_id);
    void extension_popup_changed(u64 view_id);
    void extension_popup_shown(u64 view_id);
    void extension_sidebar_closed(u64 view_id);
    void extension_sidebar_changed(u64 view_id);
    BridgeView* find_bridge_view(u64 view_id);
    BridgeView* find_bridge_view_by_impl(WebView::ViewImplementation const& view);
    BridgeView* find_bridge_view_for_internal(u64 internal_id);
    // GPU presentation and dma-buf frames (frames.cpp).
    bool gpu_frames_enabled() const { return m_gpu_enabled; }
    Optional<Gfx::DrmRenderNode> presentation_render_node() const;
    Vector<u64> presentation_drm_format_modifiers() const;
#ifdef USE_VULKAN_DMABUF_IMAGES
    void emit_frame_ready_dmabuf(u64 view_id, Gfx::LinuxDmaBufHandle const& dmabuf, Gfx::IntSize frame_size, Optional<i32> bitmap_id);
#endif
    void defer_or_release_backing_store(BridgeView& view, i32 bitmap_id);
    void clear_view_frame_accounting(u64 view_id);

    Optional<WebView::ViewImplementation&> open_blank_new_tab(bool activate, WebView::ViewImplementation const* source, bool may_be_private);
    String create_popup_view(BridgeView& opener, WebView::CanonicalTraversable& traversable,
        bool activate_tab, bool is_popup);
    void request_view_close_from_page(u64 view_id);
    std::weak_ptr<char> lifetime_token() const { return m_lifetime_token; }

private:
    enum class State {
        Starting,
        Running,
        Closing,
        Closed,
    };

    void run();
    void process_commands();
    static bool is_superseded_resize(std::deque<QueuedCommand> const& batch, size_t index);
    void apply_resize(commands::Resize const& command, bool is_latest);
    bool release_frame(u64 view_id, u64 frame_id);
    void configure_gpu(bool enable, Array<u32, 2> render_node, Vector<u64> modifiers);
    u64 expect_answer(u64 request_id, u64 view_id, AK::Duration limit);
    void fail_expected_answers(Optional<u64> view_id);
    void send_reply(u64 request_id, u64 view_id, Variant<protocol::EngineReply, protocol::EngineError> reply, StringView message);
    void send_error(u64 request_id, u64 view_id, Failure failure, StringView message);
    void deliver(Attachment const& attachment);
    void destroy_all_views(bool notify);
    bool destroy_view(u64 view_id, bool notify_closed, bool prepare_close = true);
    void wake_engine_thread();
    void join_thread();

    solene_event_callback m_callback { nullptr };
    void* m_user_data { nullptr };
    // The encoded event, reused for every one. Engine thread only.
    Vector<u8> m_message;
    std::string m_sdk_directory;
    std::string m_profile_directory;
    int32_t m_mode { SOLENE_BRIDGE_MODE_NORMAL };
    bool m_private_profile { false };
    // Held by deferred page-close callbacks; expires no later than this engine.
    std::shared_ptr<char> m_lifetime_token { std::make_shared<char>(0) };
    bool m_tearing_down { false };

    std::mutex m_mutex;
    std::condition_variable m_condition;
    std::deque<QueuedCommand> m_commands;
    State m_state { State::Starting };
    // Set while the engine thread takes commands.
    RefPtr<Core::WeakEventLoopReference> m_wake_target;

    std::mutex m_join_mutex;
    std::thread m_thread;

    // Only touched on the engine thread.
    Core::EventLoop* m_event_loop { nullptr };
    Core::AnonymousBuffer m_theme;
    std::unordered_map<u64, std::unique_ptr<BridgeView>> m_views;
    std::unordered_map<u64, u64> m_pending_popups;
    std::unordered_map<u64, std::unordered_set<u64>> m_outstanding_frames;
    std::unordered_map<u64, PendingDialog> m_pending_dialogs;
    std::unordered_map<u64, PendingClipboardRead> m_pending_clipboard_reads;
    String m_clipboard_text;
    u64 m_next_view_id { 1 };
    // Where the user typed, clicked or navigated last.
    u64 m_last_used_view { 0 };
    u64 m_next_popup_id { 1 };
    // The view of the tab in the focused window, or 0 for a page of its own.
    u64 m_current_tab { 0 };
    u64 m_next_frame_id { 1 };
    u64 m_next_dialog_id { 1 };
    u64 m_next_clipboard_read_id { 1 };

    // Commands that wait for a page or the network.
    struct ExpectedAnswer {
        u64 request_id { 0 };
        u64 view_id { 0 };
        NonnullRefPtr<Core::Timer> deadline;
    };
    std::unordered_map<u64, ExpectedAnswer> m_expected_answers;
    u64 m_next_answer_id { 1 };
    // What extensions asked the host's windows for, until the host answers.
    std::unordered_map<u64, WebView::ExtensionTabs::WindowRequestCallback> m_window_requests;
    u64 m_next_window_request_id { 1 };
    bool m_reported_windows { false };
    std::unordered_map<u64, NonnullRefPtr<HostFetch>> m_fetches;
    bool m_report_logins { false };

    // History and search suggestions.
    RefPtr<Database::Database> m_history_database;
    OwnPtr<WebView::HistoryStore> m_history_store;
    bool m_history_initialized { false };
    OwnPtr<WebView::AutocompleteService> m_autocomplete_service;
    bool m_search_suggestions_enabled { false };
    String m_search_engine_name;
    RefPtr<Requests::Request> m_suggestions_request;
    u64 m_suggestions_request_id { 0 };

    // Downloads.
    std::unordered_map<u64, NonnullRefPtr<Core::Promise<ByteString>>> m_pending_download_paths;
    u64 m_next_download_path_id { 1 };
    std::unique_ptr<BridgeDownloadObserver> m_download_observer;

    // Permission, authentication and file picker prompts.
    std::unordered_map<u64, PendingPermissionPrompt> m_pending_permissions;
    u64 m_next_permission_id { 1 };
    std::unordered_map<u64, PendingAuthentication> m_pending_auths;
    u64 m_next_auth_id { 1 };
    std::unordered_map<u64, PendingFilePicker> m_pending_file_pickers;
    u64 m_next_file_picker_id { 1 };

    // GPU presentation and deferred backing store releases.
    bool m_gpu_enabled { false };
    bool m_has_render_node { false };
    Gfx::DrmRenderNode m_render_node;
    Vector<u64> m_presentation_modifiers;
    std::unordered_map<u64, GpuFrameInfo> m_frame_info;
    std::unordered_map<u64, std::unordered_map<i32, int>> m_bitmap_frame_refs;
    std::unordered_map<u64, std::unordered_set<i32>> m_deferred_bitmap_releases;

    // Windows of videos by view. The engine owns them, and each owns its view.
    std::unordered_map<u64, WebView::PictureInPictureWindow*> m_video_windows;

    // WebExtensions.
    u64 m_destroying_aux_view { 0 };
    struct ExtensionPopupRecord {
        u64 view_id { 0 };
        u64 owner_bridge_view_id { 0 };
        WebView::ExtensionPopup* popup { nullptr };
        bool shown { false };
    };
    struct ExtensionSidebarRecord {
        u64 view_id { 0 };
        u64 owner_bridge_view_id { 0 };
        u64 window_id { 0 };
        WebView::ExtensionSidebar* sidebar { nullptr };
    };
    std::unordered_map<u64, ExtensionPopupRecord> m_extension_popups;
    std::unordered_map<u64, u64> m_popup_by_owner;
    std::unordered_map<u64, ExtensionSidebarRecord> m_extension_sidebars;
    Vector<String> m_reserved_browser_shortcuts;
    OwnPtr<WebView::ExtensionToolbarIcons> m_extension_toolbar_icons;
    bool m_extensions_initialized { false };
};

}
