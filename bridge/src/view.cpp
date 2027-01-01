#include "bridge_internal.h"

#include <LibCore/EventLoop.h>

namespace solene {

BridgeView::BridgeView(BridgeEngine& engine, u64 view_id, Web::DevicePixelSize viewport_size,
    double device_pixel_ratio, WebView::IsPrivate is_private, Core::AnonymousBuffer theme,
    bool suppressed, u64 opener)
    : ViewImplementation(is_private)
    , m_engine(engine)
    , m_bridge_id(view_id)
    , m_opener(opener)
    , m_viewport_size(viewport_size)
    , m_theme(std::move(theme))
    , m_suppressed(suppressed)
{
    m_device_pixel_ratio = device_pixel_ratio;
    m_window_size = viewport_size.to_type<int>();
    set_current_tab_of_window(true);
    install_callbacks();
}

BridgeView::~BridgeView()
{
    detach_handlers();
}

ErrorOr<void> BridgeView::initialize(Web::HTML::VisibilityState visibility_state, Optional<WebView::CanonicalTraversable&> traversable)
{
    m_visible = (visibility_state == Web::HTML::VisibilityState::Visible);
    // Without this, pushState() to the same URL would not tell the host about the new entry.
    set_reports_session_history(true);
    TRY(initialize_tab(visibility_state, traversable));
    // GPU frames are enabled only after the host supplies matching Rune GPU
    // information; otherwise CPU frames are the safe default.
    report_logins(m_engine.reports_logins());
    set_presents_from_cpu_memory(!m_engine.gpu_frames_enabled());
    return {};
}

void BridgeView::install_callbacks()
{
    WebView::ViewImplementation::NavigationListener listener;
    listener.on_load_start = [this](URL::URL const& url) {
        handle_navigation_load_start(url);
    };
    listener.on_load_finish = [this](URL::URL const& url) {
        handle_navigation_load_finish(url);
    };
    m_navigation_listener_id = add_navigation_listener(std::move(listener));
    m_has_navigation_listener = true;

    on_title_change = [this](Utf16String const& title) {
        if (m_waiting_for_initial_about_blank && !m_initial_load_started)
            return;
        auto utf8 = title.to_well_formed_utf8();
        m_tracked.title = utf8;
        if (!should_emit())
            return;
        m_engine.emit(events::TitleChanged { .view_id = m_bridge_id, .title = utf8 });
    };

    on_url_change = [this](URL::URL const& url) {
        if (m_waiting_for_initial_about_blank && url == URL::about_blank())
            return;
        auto serialized = url.serialize();
        m_tracked.url = serialized;
        if (!should_emit())
            return;
        m_engine.emit(events::UrlChanged { .view_id = m_bridge_id, .url = serialized });
    };

    on_top_level_navigation_commit = [this]() {
        if (!m_tracked.load_in_progress)
            return;
        m_suppress_bootstrap_frames = false;
        report_theme_color({});
        forget_pickers();
        m_tracked.progress = 0.5f;
        if (!should_emit())
            return;
        m_engine.emit(events::LoadProgress { .view_id = m_bridge_id, .progress = 0.5f });
    };

    on_web_content_crashed = [this](WebContentCrashReason reason) {
        auto description = "web content process crashed"_string;
        switch (reason) {
        case WebContentCrashReason::ProcessCrash:
            description = "web content process crashed"_string;
            break;
        case WebContentCrashReason::RejectedIPC:
            description = "web content process was rejected for invalid IPC"_string;
            break;
        case WebContentCrashReason::ExceededMemoryLimit:
            description = "web content process exceeded its memory limit"_string;
            break;
        }
        m_tracked.crashed = true;
        m_failure_is_pending = false;
        m_tracked.load_in_progress = false;
        m_tracked.crash_reason = description;
        // Any dialog pending in this renderer can never be answered; drop it
        // before the host prunes its own copy on the crash event.
        m_engine.remove_pending_dialogs_for_view(m_bridge_id);
        m_engine.cancel_clipboard_reads_for_view(m_bridge_id);
        m_engine.remove_pending_prompts_for_view(m_bridge_id);
        m_engine.clear_view_frame_accounting(m_bridge_id);
        m_suppressed_dialogs.clear();
        m_suppressed_clipboard_text.clear();
        m_last_cursor.clear();
        m_last_input_method_state.clear();
        m_has_input_method_state = false;
        reset_page_features();
        if (!should_emit())
            return;
        m_engine.emit(events::Crashed { .view_id = m_bridge_id, .reason = description });
    };

    on_close = [this]() {
        if (m_detached)
            return;
        auto* engine = &m_engine;
        auto id = m_bridge_id;
        auto lifetime = m_engine.lifetime_token();
        Core::deferred_invoke([engine, id, lifetime] {
            // Application teardown can pump the deferred queue after this engine or
            // its views are gone; keep the strong token alive across the call.
            auto token = lifetime.lock();
            if (!token)
                return;
            engine->request_view_close_from_page(id);
        });
    };

    on_new_web_view = [this](Web::HTML::ActivateTab activate_tab, Web::HTML::WebViewHints hints, WebView::CanonicalTraversable& traversable) -> String {
        return m_engine.create_popup_view(*this, traversable, activate_tab == Web::HTML::ActivateTab::Yes, hints.popup);
    };

    // Extensions show a tab with these.
    on_activate_tab = [this] {
        if (should_emit())
            m_engine.emit(events::TabActivationRequested { .view_id = m_bridge_id });
    };
    on_activate_tab_and_window = [this] {
        if (on_activate_tab)
            on_activate_tab();
    };

    on_request_alert = [this](URL::Origin const& origin, Utf16String const& message) {
        request_alert(origin, message);
    };
    on_request_confirm = [this](URL::Origin const& origin, Utf16String const& message) {
        request_confirm(origin, message);
    };
    on_request_prompt = [this](URL::Origin const& origin, Utf16String const& message, Utf16String const& default_text) {
        request_prompt(origin, message, default_text);
    };
    on_request_set_prompt_text = [this](Utf16String const& text) {
        request_set_prompt_text(text);
    };
    on_request_before_unload = [this](String const&, Function<void(bool)> on_complete) {
        request_before_unload(move(on_complete));
    };
    on_withdraw_dialog = [this] {
        dialog_withdrawn();
    };
    on_request_authentication = [this](AuthenticationRequestId request_id, URL::URL const& url, NavigatesTopLevelTraversable navigates_top_level) {
        m_engine.handle_request_authentication(m_bridge_id, request_id, url, navigates_top_level);
    };
    on_cancel_authentication_request = [this](AuthenticationRequestId request_id) {
        m_engine.handle_cancel_authentication(m_bridge_id, request_id);
    };
    on_request_permission = [this](WebView::PermissionPromptRequest const& request, WebView::PermissionPromptCallback on_outcome) {
        m_engine.handle_request_permission(m_bridge_id, request, std::move(on_outcome));
    };
    on_cancel_permission_prompts = [this] {
        m_engine.handle_cancel_permission_prompts(m_bridge_id);
    };
    on_request_file_picker = [this](Web::HTML::FileFilter const& filters, Web::HTML::AllowMultipleFiles allow_multiple) {
        m_engine.handle_request_file_picker(m_bridge_id, filters, allow_multiple);
    };
    on_withdraw_file_picker = [this] {
        m_engine.withdraw_file_pickers(m_bridge_id);
    };
    on_find_in_page = [this](size_t current_match_index, Optional<size_t> const& total_match_count) {
        if (should_emit())
            m_engine.emit_find_in_page_result(m_bridge_id, current_match_index, total_match_count);
    };
    // Every page clipboard read waits for an explicit host answer. Suppressed
    // popups and detached views are denied immediately.
    on_request_paste_confirmation = [this](Function<void(bool)> on_answer) {
        if (!should_emit()) {
            on_answer(false);
            return;
        }
        m_engine.request_clipboard_read(m_bridge_id, std::move(on_answer));
    };
    on_cancel_paste_confirmation = [this]() {
        m_engine.cancel_clipboard_reads_for_view(m_bridge_id);
    };

    install_input_callbacks();
    install_page_feature_callbacks();
    install_picker_callbacks();
    install_media_callbacks();
    install_content_blocking_callbacks();
    install_login_callbacks();
}

void BridgeView::detach_navigation_listener()
{
    if (!m_has_navigation_listener)
        return;
    remove_navigation_listener(m_navigation_listener_id);
    m_has_navigation_listener = false;
}

void BridgeView::detach_handlers()
{
    m_detached = true;
    detach_navigation_listener();
    detach_input_callbacks();
    detach_basics();
    detach_page_feature_callbacks();
    detach_picker_callbacks();
    detach_media_callbacks();
    detach_content_blocking_callbacks();
    detach_login_callbacks();

    on_ready_to_paint = nullptr;
    on_close = nullptr;
    on_title_change = nullptr;
    on_url_change = nullptr;
    on_load_start = nullptr;
    on_load_finish = nullptr;
    on_loading_state_change = nullptr;
    on_top_level_navigation_commit = nullptr;
    on_web_content_crashed = nullptr;
    on_new_web_view = nullptr;
    on_activate_tab = nullptr;
    on_activate_tab_and_window = nullptr;
    on_request_alert = nullptr;
    on_request_confirm = nullptr;
    on_request_prompt = nullptr;
    on_request_set_prompt_text = nullptr;
    on_request_before_unload = nullptr;
    on_withdraw_dialog = nullptr;
    on_request_authentication = nullptr;
    on_cancel_authentication_request = nullptr;
    on_request_permission = nullptr;
    on_cancel_permission_prompts = nullptr;
    on_request_file_picker = nullptr;
    on_withdraw_file_picker = nullptr;
    on_find_in_page = nullptr;
    on_request_paste_confirmation = nullptr;
    on_cancel_paste_confirmation = nullptr;
    on_resize_window = nullptr;
}

void BridgeView::set_pending_initial_url(Optional<URL::URL> url)
{
    m_suppress_bootstrap_frames = url.has_value() && !(*url == URL::about_blank());
    m_pending_initial_url = std::move(url);
    m_waiting_for_initial_about_blank = true;
}

void BridgeView::begin_event_reporting()
{
    m_suppressed = false;
}

void BridgeView::navigate_to(URL::URL const& url)
{
    if (m_waiting_for_initial_about_blank) {
        m_pending_initial_url = url;
        m_pending_state.clear();
        return;
    }
    load_from_browser_ui(url);
}

void BridgeView::request_repaint_from_host()
{
    // Re-send viewport metadata so the page lays out and paints again, which
    // gives a static page a fresh CPU frame after a GPU -> CPU fallback.
    handle_resize();
}

void BridgeView::reload_from_host(WebView::BypassCache bypass_cache)
{
    if (m_waiting_for_initial_about_blank) {
        // The requested initial navigation (if any) has not started yet; keep it pending until
        // about:blank finishes.
        return;
    }
    reload(bypass_cache);
}

void BridgeView::stop_loading_from_host()
{
    if (m_waiting_for_initial_about_blank) {
        // Do not navigate to the pending URL once the initial about:blank load finishes.
        m_pending_initial_url.clear();
        m_pending_state.clear();
        return;
    }
    stop_loading();
}

bool BridgeView::should_emit() const
{
    return !m_detached && !m_suppressed;
}

void BridgeView::handle_navigation_load_start(URL::URL const& url)
{
    if (m_waiting_for_initial_about_blank) {
        if (url == URL::about_blank())
            return;
        m_waiting_for_initial_about_blank = false;
    }

    auto serialized = url.serialize();
    m_initial_load_started = true;
    m_failure_is_pending = false;
    m_tracked.load_started = true;
    m_tracked.load_in_progress = true;
    m_tracked.loaded = false;
    m_tracked.load_failed = false;
    m_tracked.crashed = false;
    m_tracked.progress = 0.0f;
    m_tracked.started_url = serialized;
    m_tracked.final_url = String {};
    m_tracked.failure_message = String {};
    m_tracked.crash_reason = String {};
    m_tracked.url = serialized;

    if (should_emit()) {
        m_engine.emit(events::LoadStarted { .view_id = m_bridge_id, .url = serialized });
        m_engine.emit(events::LoadProgress { .view_id = m_bridge_id, .progress = 0.0f });
    }
    check_history_state();
}

void BridgeView::handle_navigation_load_finish(URL::URL const& url)
{
    if (m_waiting_for_initial_about_blank && url == URL::about_blank()) {
        m_waiting_for_initial_about_blank = false;
        if (restore_pending_state())
            return;
        if (m_pending_initial_url.has_value()) {
            auto target = m_pending_initial_url.release_value();
            m_pending_initial_url.clear();
            if (!(target == URL::about_blank())) {
                // The initial about:blank load of a new view must finish before navigating, or the navigation
                // is dropped.
                load_from_browser_ui(target);
                return;
            }
        }

        auto serialized = url.serialize();
        m_initial_load_started = true;
        m_suppress_bootstrap_frames = false;
        m_tracked.load_started = true;
        m_tracked.load_in_progress = false;
        m_tracked.loaded = true;
        m_tracked.load_failed = false;
        m_tracked.crashed = false;
        m_tracked.progress = 1.0f;
        m_tracked.started_url = serialized;
        m_tracked.final_url = serialized;
        m_tracked.url = serialized;
        m_tracked.failure_message = String {};
        m_tracked.crash_reason = String {};

        if (should_emit()) {
            m_engine.emit(events::LoadStarted { .view_id = m_bridge_id, .url = serialized });
            m_engine.emit(events::LoadProgress { .view_id = m_bridge_id, .progress = 0.0f });
            m_engine.emit(events::LoadProgress { .view_id = m_bridge_id, .progress = 1.0f });
            m_engine.emit(events::LoadFinished { .view_id = m_bridge_id, .url = serialized });
        }
        check_history_state();
        return;
    }

    if (m_waiting_for_initial_about_blank)
        m_waiting_for_initial_about_blank = false;

    auto serialized = url.serialize();
    m_initial_load_started = true;
    m_suppress_bootstrap_frames = false;
    m_tracked.load_in_progress = false;
    m_tracked.progress = 1.0f;
    m_tracked.final_url = serialized;
    m_tracked.url = serialized;

    bool is_error_page = has_traversable() && traversable().active_document().creation_url() == URL::about_error();
    if (is_error_page) {
        auto message = title().to_well_formed_utf8();
        if (message.is_empty())
            message = "page failed to load"_string;
        m_tracked.loaded = false;
        m_tracked.load_failed = true;
        m_tracked.failure_message = message;
        if (should_emit())
            m_engine.emit(events::LoadProgress { .view_id = m_bridge_id, .progress = 1.0f });
        report_load_failure();
    } else {
        m_tracked.loaded = true;
        m_tracked.load_failed = false;
        m_tracked.failure_message = String {};
        if (should_emit()) {
            m_engine.emit(events::LoadProgress { .view_id = m_bridge_id, .progress = 1.0f });
            m_engine.emit(events::LoadFinished { .view_id = m_bridge_id, .url = serialized });
        }
    }
    check_history_state();
}

void BridgeView::check_history_state()
{
    if (!has_traversable() || !should_emit())
        return;
    HistoryState state {
        .position = traversable().effective_current_session_history_step_index(),
        .length = traversable().session_history().used_step_count(),
    };
    if (m_reported_history == state)
        return;
    m_reported_history = state;
    m_engine.emit(events::HistoryChanged {
        .view_id = m_bridge_id,
        .can_go_back = state.position > 0,
        .can_go_forward = state.position + 1 < state.length,
        .position = static_cast<u32>(state.position),
        .length = static_cast<u32>(state.length),
    });
}

void BridgeView::did_change_session_history(WebView::SessionHistorySnapshot const&, URL::URL const&)
{
    check_history_state();
}

// Leaves the view where it is when `delta` points past either end of the history.
void BridgeView::traverse(i32 delta)
{
    auto position = static_cast<i64>(traversable().effective_current_session_history_step_index());
    auto length = static_cast<i64>(traversable().session_history().used_step_count());
    auto target = position + delta;
    if (delta != 0 && target >= 0 && target < length)
        traverse_the_history_by_delta(delta);
}

void BridgeView::did_change_state()
{
    check_history_state();
}

Optional<BridgeView::ScreenRects> BridgeView::screen_rects() const
{
    // The protocol carries no monitor geometry; expose the view's device viewport
    // instead of a hardcoded desktop size so pages see the actual surface size.
    auto width = m_viewport_size.width().value();
    auto height = m_viewport_size.height().value();
    if (width <= 0)
        width = 1;
    if (height <= 0)
        height = 1;
    Web::DevicePixelRect screen_rect { 0, 0, width, height };
    return ScreenRects { .rects = { screen_rect }, .available_rects = { screen_rect }, .main_screen_index = 0 };
}

void BridgeView::resize(Web::DevicePixelSize viewport_size, double device_pixel_ratio)
{
    if (m_viewport_size == viewport_size && m_device_pixel_ratio == device_pixel_ratio)
        return;
    m_viewport_size = viewport_size;
    m_device_pixel_ratio = device_pixel_ratio;
    m_window_size = viewport_size.to_type<int>();
    set_window_size(viewport_size.to_type<int>());
    handle_resize();
}

void BridgeView::activate_after_popup_accept()
{
    if (!m_suppressed)
        return;
    m_suppressed = false;

    String current_url = m_tracked.url;
    if (current_url.is_empty() && has_traversable())
        current_url = url().serialize();

    if (m_tracked.load_started) {
        auto started_url = m_tracked.started_url.is_empty() ? current_url : m_tracked.started_url;
        if (!started_url.is_empty())
            m_engine.emit(events::LoadStarted { .view_id = m_bridge_id, .url = started_url });
        m_engine.emit(events::LoadProgress { .view_id = m_bridge_id, .progress = m_tracked.progress });
    }

    if (!current_url.is_empty())
        m_engine.emit(events::UrlChanged { .view_id = m_bridge_id, .url = current_url });
    if (!m_tracked.title.is_empty())
        m_engine.emit(events::TitleChanged { .view_id = m_bridge_id, .title = m_tracked.title });

    if (m_tracked.crashed) {
        m_engine.emit(events::Crashed { .view_id = m_bridge_id, .reason = m_tracked.crash_reason });
    } else if (m_tracked.load_failed && !m_failure_is_pending) {
        auto final_url = m_tracked.final_url.is_empty() ? current_url : m_tracked.final_url;
        m_engine.emit(events::LoadFailed { .view_id = m_bridge_id, .url = final_url, .message = m_tracked.failure_message });
    } else if (m_tracked.loaded) {
        auto final_url = m_tracked.final_url.is_empty() ? current_url : m_tracked.final_url;
        m_engine.emit(events::LoadFinished { .view_id = m_bridge_id, .url = final_url });
    }

    m_reported_history.clear();
    check_history_state();
    emit_current_frame();

    if (m_last_cursor.has_value())
        m_engine.emit_cursor_changed(m_bridge_id, *m_last_cursor);
    if (m_has_input_method_state && m_last_input_method_state.has_value())
        m_engine.emit_input_method_state(m_bridge_id, *m_last_input_method_state, m_device_pixel_ratio);

    replay_page_features();

    auto queued_dialogs = std::move(m_suppressed_dialogs);
    m_suppressed_dialogs.clear();
    for (auto const& dialog : queued_dialogs) {
        m_engine.track_dialog(dialog.dialog_id, m_bridge_id, dialog.kind);
        m_engine.emit(events::DialogRequested {
            .dialog_id = dialog.dialog_id,
            .view_id = m_bridge_id,
            .kind = dialog.kind,
            .message = dialog.message,
            .default_text = dialog.default_text,
        });
    }

    if (m_suppressed_clipboard_text.has_value()) {
        auto text = m_suppressed_clipboard_text.release_value();
        m_engine.set_clipboard_text(text);
        m_engine.emit(events::ClipboardChanged { .view_id = m_bridge_id, .text = move(text) });
    }
}

}
