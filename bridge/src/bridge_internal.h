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
#include <LibGfx/SharedImageBuffer.h>
#include <LibURL/URL.h>
#include <LibWebCommon/PixelUnits.h>
#include <LibWebView/Application.h>
#include <LibWebView/CanonicalTraversable.h>
#include <LibWebView/ViewImplementation.h>

#include <condition_variable>
#include <cstdint>
#include <deque>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <unordered_map>

namespace solene {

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
    AnswerPopup,
    Shutdown,
};

struct Command {
    CommandKind kind { CommandKind::Shutdown };
    solene_request_id request_id { 0 };
    solene_view_id view_id { 0 };
    solene_frame_id frame_id { 0 };
    solene_popup_id popup_id { 0 };
    solene_view_id opener { 0 };
    std::string text;
    uint32_t viewport_width { 0 };
    uint32_t viewport_height { 0 };
    float scale { 1.0f };
    int32_t flag { 0 };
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

    solene_view_id bridge_id() const { return m_bridge_id; }
    solene_view_id opener_id() const { return m_opener; }
    Web::DevicePixelSize device_viewport_size() const { return m_viewport_size; }
    double device_scale() const { return m_device_pixel_ratio; }

private:
    void install_callbacks();
    void detach_navigation_listener();
    void handle_navigation_load_start(URL::URL const& url);
    void handle_navigation_load_finish(URL::URL const& url);
    bool should_emit() const;
    void check_history_state();
    void emit_current_frame();

    // ^WebView::ViewImplementation
    virtual Web::DevicePixelSize viewport_size() const override { return m_viewport_size; }
    virtual Gfx::IntPoint to_content_position(Gfx::IntPoint widget_position) const override { return widget_position; }
    virtual Gfx::IntPoint to_widget_position(Gfx::IntPoint content_position) const override { return content_position; }
    virtual Core::AnonymousBuffer system_theme() override { return m_theme; }
    virtual Optional<ScreenRects> screen_rects() const override;
    virtual void did_accept_presented_backing_store(i32 bitmap_id, Gfx::IntRect damage_rect) override;
    virtual void release_backing_store(i32 bitmap_id) override;
    virtual void did_change_state() override;

    BridgeEngine& m_engine;
    solene_view_id m_bridge_id;
    solene_view_id m_opener { 0 };
    Web::DevicePixelSize m_viewport_size;
    Core::AnonymousBuffer m_theme;
    bool m_suppressed { false };
    bool m_detached { false };
    bool m_waiting_for_initial_about_blank { false };
    bool m_initial_load_started { false };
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
    void emit_frame_ready(solene_view_id view_id, Gfx::Bitmap const& bitmap);
    void emit_crashed(solene_view_id view_id, StringView reason);
    void emit_popup_requested(solene_popup_id popup_id, solene_view_id opener, StringView url);
    void emit_view_closed(solene_view_id view_id);

    String create_popup_view(BridgeView& opener, WebView::CanonicalTraversable& traversable);
    void request_view_close_from_page(solene_view_id view_id);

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
    void handle_release_frame(Command const& command);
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
    std::unordered_map<solene_view_id, std::deque<solene_frame_id>> m_outstanding_frames;
    solene_view_id m_next_view_id { 1 };
    solene_popup_id m_next_popup_id { 1 };
    solene_frame_id m_next_frame_id { 1 };
};

}
