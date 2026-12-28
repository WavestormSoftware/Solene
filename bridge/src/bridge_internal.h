#pragma once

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
#include <LibCore/Notifier.h>
#include <LibGfx/Bitmap.h>
#include <LibCore/Promise.h>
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
#include <LibWebView/SearchEngine.h>
#include <LibWebView/ViewImplementation.h>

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

inline solene_str to_c_str(StringView view)
{
    if (view.is_empty())
        return { nullptr, 0 };
    return { view.characters_without_null_termination(), view.length() };
}

// Parse well-formed UTF-8 (rejecting malformed bytes and WTF-8 lone surrogates).
inline Optional<Utf16String> utf8_to_utf16(StringView view)
{
    if (view.is_empty())
        return Utf16String {};
    return Utf16String::from_well_formed_utf8(view);
}

inline bool contains_nul(solene_str value)
{
    if (!value.data || value.len == 0)
        return false;
    return std::memchr(value.data, '\0', value.len) != nullptr;
}

inline bool is_well_formed_utf8(solene_str value)
{
    if (value.len == 0)
        return true;
    if (!value.data)
        return false;
    return utf8_to_utf16(StringView { value.data, value.len }).has_value();
}

inline constexpr uint32_t valid_modifier_mask = SOLENE_MOD_ALT | SOLENE_MOD_CTRL | SOLENE_MOD_SHIFT | SOLENE_MOD_SUPER | SOLENE_MOD_KEYPAD;

inline bool modifiers_are_valid(uint32_t modifiers)
{
    return (modifiers & ~valid_modifier_mask) == 0;
}

struct PendingDialog {
    solene_view_id view_id { 0 };
    int32_t type { 0 };
};

struct PendingClipboardRead {
    solene_view_id view_id { 0 };
    Function<void(bool)> answer;
};

struct QueuedDialog {
    solene_dialog_id dialog_id { 0 };
    int32_t type { 0 };
    ByteString message;
    ByteString default_text;
};

enum class CommandKind {
    CreateView,
    CloseView,
    Navigate,
    Reload,
    Stop,
    GoBack,
    GoForward,
    Resize,
    ReleaseFrame,
    ReleaseFrameSilent,
    AnswerPopup,
    SendMouseEvent,
    SendKeyEvent,
    SendTextInput,
    SetFocus,
    SetVisible,
    SetClipboardText,
    CopySelection,
    CutSelection,
    PasteFromClipboard,
    AnswerDialog,
    AnswerClipboardRead,
    FindInPage,
    FindNext,
    FindPrevious,
    FindEnd,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ContextMenuAction,
    ExtensionContextMenuClick,
    DownloadUrl,
    AnswerPermission,
    AnswerAuthentication,
    AnswerFilePicker,
    AnswerDownloadPath,
    DownloadAction,
    SyncDownloads,
    HistoryList,
    HistoryRemove,
    ConfigureSearch,
    AutocompleteQuery,
    ConfigurePresentationGpu,
    SetViewCpuFrames,
    ExtensionsList,
    ExtensionInstall,
    AnswerExtensionInstall,
    AnswerExtensionPermission,
    ExtensionSetEnabled,
    ExtensionRemove,
    ExtensionSetPrivateAllowed,
    ExtensionSetPinned,
    ExtensionSetAllowUnsigned,
    ExtensionClickAction,
    ExtensionOpenOptions,
    ExtensionToggleSidebar,
    ExtensionDispatchShortcut,
    ExtensionReserveShortcuts,
    ExtensionClosePopup,
    ExtensionWindowReport,
    ExtensionWindowRequestDone,
    Shutdown,
};

struct Command {
    CommandKind kind { CommandKind::Shutdown };
    solene_request_id request_id { 0 };
    solene_view_id view_id { 0 };
    solene_frame_id frame_id { 0 };
    solene_popup_id popup_id { 0 };
    solene_dialog_id dialog_id { 0 };
    solene_clipboard_read_id clipboard_read_id { 0 };
    solene_permission_id permission_id { 0 };
    solene_auth_id auth_id { 0 };
    solene_file_picker_id file_picker_id { 0 };
    solene_download_path_id download_path_id { 0 };
    uint64_t download_id { 0 };
    uint64_t prompt_id { 0 };
    uint64_t window_request_id { 0 };
    uint64_t window_key { 0 };
    uint64_t menu_item_id { 0 };
    int32_t has_window_key { 0 };
    uint32_t offset { 0 };
    uint32_t limit { 0 };
    uint32_t render_node_major { 0 };
    uint32_t render_node_minor { 0 };
    std::vector<uint64_t> presentation_modifiers;
    solene_view_id opener { 0 };
    std::string text;
    std::string text2;
    std::vector<std::string> paths;
    uint32_t viewport_width { 0 };
    uint32_t viewport_height { 0 };
    float scale { 1.0f };
    int32_t flag { 0 };
    // Input event fields (plain data copied from the C ABI structs).
    int32_t mouse_type { 0 };
    int32_t mouse_button { 0 };
    int32_t click_count { 0 };
    int32_t wheel_precision { 0 };
    int32_t scroll_phase { 0 };
    int32_t pointer_type { 0 };
    uint32_t buttons { 0 };
    uint32_t modifiers { 0 };
    float x { 0.0f };
    float y { 0.0f };
    float wheel_delta_x { 0.0f };
    float wheel_delta_y { 0.0f };
    int32_t key_type { 0 };
    int32_t repeat { 0 };
    int32_t should_insert_text { 0 };
    uint32_t key_code { 0 };
    uint32_t physical_key { 0 };
    uint32_t unmodified_key { 0 };
    uint32_t code_point { 0 };
    int32_t text_input_type { 0 };
    int32_t replacement_start { 0 };
    int32_t replacement_length { 0 };
};

class BridgeEngine;

class BridgeView final : public WebView::ViewImplementation {
public:
    BridgeView(BridgeEngine& engine, solene_view_id view_id, Web::DevicePixelSize viewport_size,
        double device_pixel_ratio, WebView::IsPrivate is_private, Core::AnonymousBuffer theme,
        bool suppressed, solene_view_id opener);
    virtual ~BridgeView() override;

    ErrorOr<void> initialize(Web::HTML::VisibilityState, Optional<WebView::CanonicalTraversable&> = {});
    void set_pending_initial_url(Optional<URL::URL> url);
    void set_waiting_for_initial_about_blank(bool waiting) { m_waiting_for_initial_about_blank = waiting; }
    void begin_event_reporting();
    void navigate_to(URL::URL const& url);
    void reload_from_host();
    void stop_loading_from_host();
    void resize(Web::DevicePixelSize viewport_size, double device_pixel_ratio);
    void activate_after_popup_accept();
    void detach_handlers();
    void emit_current_frame();
    void release_backing_store_now(i32 bitmap_id);
    void mark_as_extension_popup(WebView::ViewImplementation& owner_view);
    void mark_as_extension_sidebar(u64 window_id);
    void request_repaint_from_host();

    // Input hooks implemented in input.cpp.
    void install_input_callbacks();
    void detach_input_callbacks();

    // Phase 3 feature callbacks implemented in the feature files.
    void did_request_context_menu(WebView::ContextMenuRequest request) override;
    void did_visit_page(URL::URL const& url, Optional<String> const& title, WebView::HistoryVisitTransition transition) override;
    void did_change_visited_page_title(URL::URL const& url, String const& title) override;

    // Everyday-basics hooks implemented in basics.cpp.
    void request_alert(Utf16String const& message);
    void request_confirm(Utf16String const& message);
    void request_prompt(Utf16String const& message, Utf16String const& default_text);
    void request_set_prompt_text(Utf16String const& text);
    void detach_basics();

    solene_view_id bridge_id() const { return m_bridge_id; }
    solene_view_id opener_id() const { return m_opener; }
    Web::DevicePixelSize device_viewport_size() const { return m_viewport_size; }
    double device_scale() const { return m_device_pixel_ratio; }
    bool is_suppressed() const { return m_suppressed; }
    bool is_visible() const { return m_visible; }
    void set_visible_state(bool visible) { m_visible = visible; }
    bool should_emit() const;

private:
    void install_callbacks();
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
    virtual Web::Clipboard::SystemClipboardItem clipboard_item() const override;
    virtual void read_clipboard_item(Function<void(Web::Clipboard::SystemClipboardItem)>) const override;
    virtual void insert_clipboard_item(Web::Clipboard::SystemClipboardItem) override;

    BridgeEngine& m_engine;
    solene_view_id m_bridge_id;
    solene_view_id m_opener { 0 };
    Web::DevicePixelSize m_viewport_size;
    Core::AnonymousBuffer m_theme;
    bool m_suppressed { false };
    bool m_detached { false };
    bool m_visible { true };
    bool m_waiting_for_initial_about_blank { false };
    bool m_initial_load_started { false };
    bool m_suppress_bootstrap_frames { false };
    bool m_history_initialized { false };
    bool m_can_go_back { false };
    bool m_can_go_forward { false };

    // Updated regardless of whether events are currently emitted, so an accepted popup can replay its state.
    struct TrackedState {
        bool load_started { false };
        bool load_in_progress { false };
        bool loaded { false };
        bool load_failed { false };
        bool crashed { false };
        float progress { 0.0f };
        ByteString started_url;
        ByteString final_url;
        ByteString failure_message;
        ByteString crash_reason;
        ByteString url;
        ByteString title;
        bool history_valid { false };
        bool can_go_back { false };
        bool can_go_forward { false };
    };
    TrackedState m_tracked;

    Optional<URL::URL> m_pending_initial_url;
    u64 m_navigation_listener_id { 0 };
    bool m_has_navigation_listener { false };
    Vector<QueuedDialog> m_suppressed_dialogs;
    Optional<Gfx::Cursor> m_last_cursor;
    Optional<WebView::ViewImplementation::InputMethodState> m_last_input_method_state;
    bool m_has_input_method_state { false };
    Optional<std::string> m_suppressed_clipboard_text;
};

struct PendingPermissionPrompt {
    solene_view_id view_id { 0 };
    WebView::PermissionPromptRequest request;
    WebView::PermissionPromptCallback callback;
};

struct PendingAuthentication {
    solene_view_id view_id { 0 };
    WebView::ViewImplementation::AuthenticationRequestId request_id { 0 };
};

struct GpuFrameInfo {
    solene_view_id view_id { 0 };
    Optional<i32> bitmap_id;
};

struct PendingFilePicker {
    solene_view_id view_id { 0 };
    bool allow_multiple { false };
};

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
    solene_status enqueue(Command command);

    void emit_reply(solene_request_id request_id, solene_status status, solene_view_id view_id = 0,
        solene_view_id created_view_id = 0, StringView message = {});
    void emit_load_started(solene_view_id view_id, StringView url);
    void emit_url_changed(solene_view_id view_id, StringView url);
    void emit_title_changed(solene_view_id view_id, StringView title);
    void emit_history_changed(solene_view_id view_id, bool can_go_back, bool can_go_forward);
    void emit_load_progress(solene_view_id view_id, float progress);
    void emit_load_finished(solene_view_id view_id, StringView url);
    void emit_load_failed(solene_view_id view_id, StringView url, StringView message);
    void emit_frame_ready(solene_view_id view_id, Gfx::Bitmap const& bitmap, Gfx::IntSize frame_size);
    void emit_crashed(solene_view_id view_id, StringView reason);
    void emit_popup_requested(solene_popup_id popup_id, solene_view_id opener, StringView url,
        bool activate, bool is_popup);
    void emit_view_closed(solene_view_id view_id);
    void emit_shutdown_requested();

    // Implemented in input.cpp.
    void emit_cursor_changed(solene_view_id view_id, Gfx::Cursor const& cursor);
    void emit_input_method_state(solene_view_id view_id, WebView::ViewImplementation::InputMethodState const& state,
        double device_pixel_ratio);
    void handle_mouse_event(Command const& command);
    void handle_key_event(Command const& command);
    void handle_text_input(Command const& command);
    void handle_set_focus(Command const& command);

    // Implemented in basics.cpp.
    void emit_clipboard_changed(solene_view_id view_id, StringView text);
    void emit_clipboard_read_requested(solene_clipboard_read_id read_id, solene_view_id view_id);
    void request_clipboard_read(solene_view_id view_id, Function<void(bool)> answer);
    void cancel_clipboard_reads_for_view(solene_view_id view_id);
    void handle_answer_clipboard_read(Command const& command);
    void emit_dialog_requested(solene_dialog_id dialog_id, solene_view_id view_id, int32_t dialog_type,
        StringView message, StringView default_text);
    solene_dialog_id allocate_dialog_id();
    solene_dialog_id register_dialog(solene_view_id view_id, int32_t dialog_type);
    void track_dialog(solene_dialog_id dialog_id, solene_view_id view_id, int32_t dialog_type);
    void remove_pending_dialogs_for_view(solene_view_id view_id);
    void handle_set_visible(Command const& command);
    void handle_set_clipboard_text(Command const& command);
    void handle_copy_selection(Command const& command);
    void handle_cut_selection(Command const& command);
    void handle_paste_from_clipboard(Command const& command);
    void handle_answer_dialog(Command const& command);
    std::string const& clipboard_text() const { return m_clipboard_text; }
    void set_clipboard_text(std::string text);

    // History and autocomplete (history.cpp / autocomplete.cpp).
    void initialize_history();
    void shutdown_history();
    void record_history_visit(URL::URL const& url, Optional<String> const& title, WebView::HistoryVisitTransition transition);
    void record_history_title(URL::URL const& url, String const& title);
    void handle_history_list(Command const& command);
    void handle_history_remove(Command const& command);
    void handle_configure_search(Command const& command);
    void handle_autocomplete_query(Command const& command);
    void shutdown_autocomplete();
    WebView::HistoryStore* history_store() { return m_history_store.ptr(); }

    // Downloads, permissions, HTTP login and file pickers (downloads.cpp / permissions_auth_files.cpp).
    NonnullRefPtr<Core::Promise<ByteString>> ask_user_for_download_path(ByteString const& file);
    void initialize_downloads();
    void shutdown_downloads();
    void handle_download_url(Command const& command);
    void handle_answer_download_path(Command const& command);
    void handle_download_action(Command const& command);
    void handle_sync_downloads(Command const& command);
    void notify_download_added(WebView::FileDownloader::Download const& download);
    void notify_download_updated(WebView::FileDownloader::Download const& download);
    void notify_download_removed(u64 id, WebView::IsPrivate is_private);
    void handle_request_permission(solene_view_id view_id, WebView::PermissionPromptRequest const& request, WebView::PermissionPromptCallback callback);
    void handle_cancel_permission_prompts(solene_view_id view_id, ReadonlySpan<WebView::PermissionPromptRequest> requests);
    void handle_answer_permission(Command const& command);
    void handle_request_authentication(solene_view_id view_id, WebView::ViewImplementation::AuthenticationRequestId request_id, URL::URL const& url, WebView::ViewImplementation::NavigatesTopLevelTraversable navigates_top_level);
    void handle_cancel_authentication(solene_view_id view_id, WebView::ViewImplementation::AuthenticationRequestId request_id);
    void handle_answer_authentication(Command const& command);
    void handle_request_file_picker(solene_view_id view_id, Web::HTML::FileFilter const& filters, Web::HTML::AllowMultipleFiles allow_multiple);
    void handle_answer_file_picker(Command const& command);
    void remove_pending_prompts_for_view(solene_view_id view_id);

    // Find, zoom, context menus (find_zoom_context.cpp).
    void emit_find_in_page_result(solene_view_id view_id, size_t current_match_index, Optional<size_t> const& total_match_count);
    void handle_find_in_page(Command const& command);
    void handle_find_next(Command const& command);
    void handle_find_previous(Command const& command);
    void handle_find_end(Command const& command);
    void handle_zoom_in(Command const& command);
    void handle_zoom_out(Command const& command);
    void handle_zoom_reset(Command const& command);
    void handle_context_menu_action(Command const& command);
    void handle_extension_context_menu_click(Command const& command);
    void emit_context_menu_requested(solene_view_id view_id, WebView::ContextMenuRequest const& request);
    // WebExtensions (extensions.cpp).
    void initialize_extensions();
    void shutdown_extensions();
    void extensions_did_change(uint32_t change = 0);
    void handle_extensions_list(Command const& command);
    void handle_extension_install(Command const& command);
    void handle_answer_extension_install(Command const& command);
    void handle_answer_extension_permission(Command const& command);
    void handle_extension_set_enabled(Command const& command);
    void handle_extension_remove(Command const& command);
    void handle_extension_set_private_allowed(Command const& command);
    void handle_extension_set_pinned(Command const& command);
    void handle_extension_set_allow_unsigned(Command const& command);
    void handle_extension_click_action(Command const& command);
    void handle_extension_open_options(Command const& command);
    void handle_extension_toggle_sidebar(Command const& command);
    void handle_extension_dispatch_shortcut(Command const& command);
    void handle_extension_reserve_shortcuts(Command const& command);
    void handle_extension_close_popup(Command const& command);
    void handle_extension_window_report(Command const& command);
    void handle_extension_window_request_done(Command const& command);
    void handle_show_extension_install_prompt(WebView::ExtensionInstallPrompt const& prompt);
    void handle_show_extension_permission_prompt(WebView::ExtensionPermissionPrompt const& prompt);
    void handle_close_extension_permission_prompt(u64 request_id);
    void handle_show_extension_notice(String const& title, String const& text);
    OwnPtr<WebView::ExtensionPopup> create_extension_popup(WebView::ViewImplementation& owner_view, String extension_id);
    OwnPtr<WebView::ExtensionSidebar> create_extension_sidebar(WebView::ViewImplementation& owner, u64 window_id, String extension_id);
    Vector<String> browser_shortcuts() const;
    void handle_extension_window_request_from_engine(WebView::WindowRequest const& request);
    void extension_popup_closed(solene_view_id view_id);
    void extension_popup_changed(solene_view_id view_id);
    void extension_popup_shown(solene_view_id view_id);
    void extension_sidebar_closed(solene_view_id view_id);
    void extension_sidebar_changed(solene_view_id view_id);
    BridgeView* find_bridge_view(solene_view_id view_id);
    BridgeView* find_bridge_view_by_impl(WebView::ViewImplementation const& view);
    BridgeView* find_bridge_view_for_internal(u64 internal_id);
    // GPU presentation and dma-buf frames (frames.cpp).
    bool gpu_frames_enabled() const { return m_gpu_enabled; }
    Optional<Gfx::DrmRenderNode> presentation_render_node() const;
    Vector<u64> presentation_drm_format_modifiers() const;
    void handle_configure_presentation_gpu(Command const& command);
    void handle_set_view_cpu_frames(Command const& command);
    void emit_frame_ready_dmabuf(solene_view_id view_id, Gfx::LinuxDmaBufHandle const& dmabuf, Gfx::IntSize frame_size, Optional<i32> bitmap_id);
    void defer_or_release_backing_store(BridgeView& view, i32 bitmap_id);
    void clear_view_frame_accounting(solene_view_id view_id);

    String create_popup_view(BridgeView& opener, WebView::CanonicalTraversable& traversable,
        bool activate_tab, bool is_popup);
    void request_view_close_from_page(solene_view_id view_id);
    std::weak_ptr<char> lifetime_token() const { return m_lifetime_token; }

private:
    enum class State {
        Starting,
        Running,
        Closing,
        Closed,
    };

    void run();
    void drain_wake_pipe();
    void process_commands();
    void handle_command(Command const& command);
    void handle_create_view(Command const& command);
    void handle_close_view(Command const& command);
    void handle_navigate(Command const& command);
    void handle_resize(Command const& command);
    void handle_release_frame(Command const& command, bool send_reply);
    void handle_answer_popup(Command const& command);
    void destroy_all_views(bool notify);
    bool destroy_view(solene_view_id view_id, bool notify_closed, bool prepare_close = true);
    void write_wake_byte();
    void join_thread();
    void emit(solene_event const& event);

    solene_event_callback m_callback { nullptr };
    void* m_user_data { nullptr };
    std::string m_sdk_directory;
    std::string m_profile_directory;
    int32_t m_mode { SOLENE_BRIDGE_MODE_NORMAL };
    bool m_private_profile { false };
    // Held by deferred page-close callbacks; expires no later than this engine.
    std::shared_ptr<char> m_lifetime_token { std::make_shared<char>(0) };
    bool m_tearing_down { false };

    std::mutex m_mutex;
    std::condition_variable m_condition;
    std::deque<Command> m_commands;
    State m_state { State::Starting };
    solene_status m_init_status { SOLENE_STATUS_BACKEND_ERROR };

    std::mutex m_join_mutex;
    std::thread m_thread;

    int m_wake_read_fd { -1 };
    int m_wake_write_fd { -1 };

    // Only touched on the engine thread.
    Core::EventLoop* m_event_loop { nullptr };
    Core::AnonymousBuffer m_theme;
    RefPtr<Core::Notifier> m_wake_notifier;
    std::unordered_map<solene_view_id, std::unique_ptr<BridgeView>> m_views;
    std::unordered_map<solene_popup_id, solene_view_id> m_pending_popups;
    std::unordered_map<solene_view_id, std::unordered_set<solene_frame_id>> m_outstanding_frames;
    std::unordered_map<solene_dialog_id, PendingDialog> m_pending_dialogs;
    std::unordered_map<solene_clipboard_read_id, PendingClipboardRead> m_pending_clipboard_reads;
    std::string m_clipboard_text;
    solene_view_id m_next_view_id { 1 };
    solene_popup_id m_next_popup_id { 1 };
    solene_frame_id m_next_frame_id { 1 };
    solene_dialog_id m_next_dialog_id { 1 };
    solene_clipboard_read_id m_next_clipboard_read_id { 1 };

    // History and search suggestions.
    RefPtr<Database::Database> m_history_database;
    OwnPtr<WebView::HistoryStore> m_history_store;
    bool m_history_initialized { false };
    OwnPtr<WebView::AutocompleteService> m_autocomplete_service;
    bool m_search_suggestions_enabled { false };
    String m_search_engine_name;
    RefPtr<Requests::Request> m_suggestions_request;
    solene_request_id m_suggestions_request_id { 0 };

    // Downloads.
    std::unordered_map<solene_download_path_id, NonnullRefPtr<Core::Promise<ByteString>>> m_pending_download_paths;
    solene_download_path_id m_next_download_path_id { 1 };
    std::unique_ptr<BridgeDownloadObserver> m_download_observer;

    // Permission, authentication and file picker prompts.
    std::unordered_map<solene_permission_id, PendingPermissionPrompt> m_pending_permissions;
    solene_permission_id m_next_permission_id { 1 };
    std::unordered_map<solene_auth_id, PendingAuthentication> m_pending_auths;
    solene_auth_id m_next_auth_id { 1 };
    std::unordered_map<solene_file_picker_id, PendingFilePicker> m_pending_file_pickers;
    solene_file_picker_id m_next_file_picker_id { 1 };

    // GPU presentation and deferred backing store releases.
    bool m_gpu_enabled { false };
    bool m_has_render_node { false };
    Gfx::DrmRenderNode m_render_node;
    Vector<u64> m_presentation_modifiers;
    std::unordered_map<solene_frame_id, GpuFrameInfo> m_frame_info;
    std::unordered_map<solene_view_id, std::unordered_map<i32, int>> m_bitmap_frame_refs;
    std::unordered_map<solene_view_id, std::unordered_set<i32>> m_deferred_bitmap_releases;

    // WebExtensions.
    solene_view_id m_destroying_aux_view { 0 };
    struct ExtensionPopupRecord {
        solene_view_id view_id { 0 };
        solene_view_id owner_bridge_view_id { 0 };
        WebView::ExtensionPopup* popup { nullptr };
        bool shown { false };
    };
    struct ExtensionSidebarRecord {
        solene_view_id view_id { 0 };
        solene_view_id owner_bridge_view_id { 0 };
        u64 window_id { 0 };
        WebView::ExtensionSidebar* sidebar { nullptr };
    };
    std::unordered_map<solene_view_id, ExtensionPopupRecord> m_extension_popups;
    std::unordered_map<solene_view_id, solene_view_id> m_popup_by_owner;
    std::unordered_map<solene_view_id, ExtensionSidebarRecord> m_extension_sidebars;
    Vector<String> m_reserved_browser_shortcuts;
    OwnPtr<WebView::ExtensionToolbarIcons> m_extension_toolbar_icons;
    bool m_extensions_initialized { false };
};


inline std::atomic<bool> s_engine_exists { false };

inline bool copy_string(solene_str value, std::string& out)
{
    if (value.len == 0) {
        out.clear();
        return true;
    }
    if (!value.data)
        return false;
    out.assign(value.data, value.len);
    return true;
}

inline Optional<Web::DevicePixelSize> device_viewport_size(uint32_t width, uint32_t height, float scale)
{
    if (width == 0 || height == 0 || !std::isfinite(scale) || scale <= 0.0f)
        return {};
    double scaled_width = static_cast<double>(width) * static_cast<double>(scale);
    double scaled_height = static_cast<double>(height) * static_cast<double>(scale);
    if (!(scaled_width > 0.0) || !(scaled_height > 0.0) || scaled_width > 65536.0 || scaled_height > 65536.0)
        return {};
    int device_width = static_cast<int>(std::lround(scaled_width));
    int device_height = static_cast<int>(std::lround(scaled_height));
    if (device_width <= 0 || device_height <= 0)
        return {};
    return Web::DevicePixelSize { device_width, device_height };
}
}
