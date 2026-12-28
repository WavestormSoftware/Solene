#include "bridge_internal.h"

#include <AK/ByteString.h>
#include <AK/LexicalPath.h>
#include <AK/StringBuilder.h>
#include <AK/Vector.h>
#include <LibCore/Directory.h>
#include <LibCore/ThreadEventQueue.h>
#include <LibGfx/SystemTheme.h>
#include <LibGfx/VulkanContext.h>
#include <LibMain/Main.h>
#include <LibURL/Parser.h>
#include <LibWebView/Process.h>
#include <LibWebView/ProcessManager.h>
#include <LibWebView/Utilities.h>

#include <algorithm>
#include <array>
#include <atomic>
#include <cerrno>
#include <chrono>
#include <cmath>
#include <csignal>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <dirent.h>
#include <cstring>
#include <fcntl.h>
#include <functional>
#include <sys/wait.h>
#include <thread>
#include <unistd.h>
#include <vector>

#ifndef SOLENE_BRIDGE_DEFAULT_SDK_DIR
#    error "SOLENE_BRIDGE_DEFAULT_SDK_DIR must be defined by the build"
#endif

// Keep the C ABI struct layouts in step with the Rust definitions and tests in
// crates/solene-engine/src/real.rs. These offsets are for x86-64 Linux.
#if defined(__x86_64__) && defined(__linux__)
static_assert(sizeof(solene_str) == 16);
static_assert(offsetof(solene_str, data) == 0);
static_assert(offsetof(solene_str, len) == 8);
static_assert(sizeof(solene_reply_event) == 48);
static_assert(offsetof(solene_reply_event, request_id) == 0);
static_assert(offsetof(solene_reply_event, view_id) == 8);
static_assert(offsetof(solene_reply_event, created_view_id) == 16);
static_assert(offsetof(solene_reply_event, status) == 24);
static_assert(offsetof(solene_reply_event, reserved) == 28);
static_assert(offsetof(solene_reply_event, message) == 32);
static_assert(sizeof(solene_view_url_event) == 24);
static_assert(offsetof(solene_view_url_event, view_id) == 0);
static_assert(offsetof(solene_view_url_event, url) == 8);
static_assert(sizeof(solene_view_title_event) == 24);
static_assert(offsetof(solene_view_title_event, view_id) == 0);
static_assert(offsetof(solene_view_title_event, title) == 8);
static_assert(sizeof(solene_history_changed_event) == 16);
static_assert(offsetof(solene_history_changed_event, view_id) == 0);
static_assert(offsetof(solene_history_changed_event, can_go_back) == 8);
static_assert(offsetof(solene_history_changed_event, can_go_forward) == 12);
static_assert(sizeof(solene_load_progress_event) == 16);
static_assert(offsetof(solene_load_progress_event, view_id) == 0);
static_assert(offsetof(solene_load_progress_event, progress) == 8);
static_assert(sizeof(solene_load_failed_event) == 40);
static_assert(offsetof(solene_load_failed_event, view_id) == 0);
static_assert(offsetof(solene_load_failed_event, url) == 8);
static_assert(offsetof(solene_load_failed_event, message) == 24);
static_assert(sizeof(solene_cpu_frame) == 32);
static_assert(offsetof(solene_cpu_frame, width) == 0);
static_assert(offsetof(solene_cpu_frame, height) == 4);
static_assert(offsetof(solene_cpu_frame, stride) == 8);
static_assert(offsetof(solene_cpu_frame, pixel_format) == 12);
static_assert(offsetof(solene_cpu_frame, pixels) == 16);
static_assert(offsetof(solene_cpu_frame, pixels_len) == 24);
static_assert(sizeof(solene_dmabuf_plane) == 12);
static_assert(offsetof(solene_dmabuf_plane, object_index) == 0);
static_assert(offsetof(solene_dmabuf_plane, offset) == 4);
static_assert(offsetof(solene_dmabuf_plane, pitch) == 8);
static_assert(sizeof(solene_dmabuf_frame) == 56);
static_assert(offsetof(solene_dmabuf_frame, width) == 0);
static_assert(offsetof(solene_dmabuf_frame, height) == 4);
static_assert(offsetof(solene_dmabuf_frame, drm_format) == 8);
static_assert(offsetof(solene_dmabuf_frame, object_count) == 12);
static_assert(offsetof(solene_dmabuf_frame, modifier) == 16);
static_assert(offsetof(solene_dmabuf_frame, object_fds) == 24);
static_assert(offsetof(solene_dmabuf_frame, planes) == 32);
static_assert(offsetof(solene_dmabuf_frame, plane_count) == 40);
static_assert(offsetof(solene_dmabuf_frame, reserved) == 44);
static_assert(offsetof(solene_dmabuf_frame, painted_width) == 48);
static_assert(offsetof(solene_dmabuf_frame, painted_height) == 52);
static_assert(sizeof(solene_frame_ready_event) == 80);
static_assert(offsetof(solene_frame_ready_event, view_id) == 0);
static_assert(offsetof(solene_frame_ready_event, frame_id) == 8);
static_assert(offsetof(solene_frame_ready_event, frame_kind) == 16);
static_assert(offsetof(solene_frame_ready_event, reserved) == 20);
static_assert(offsetof(solene_frame_ready_event, frame) == 24);
static_assert(sizeof(solene_crashed_event) == 24);
static_assert(offsetof(solene_crashed_event, view_id) == 0);
static_assert(offsetof(solene_crashed_event, reason) == 8);
static_assert(sizeof(solene_view_closed_event) == 8);
static_assert(offsetof(solene_view_closed_event, view_id) == 0);
static_assert(sizeof(solene_popup_requested_event) == 40);
static_assert(offsetof(solene_popup_requested_event, popup_id) == 0);
static_assert(offsetof(solene_popup_requested_event, opener) == 8);
static_assert(offsetof(solene_popup_requested_event, url) == 16);
static_assert(offsetof(solene_popup_requested_event, activate) == 32);
static_assert(offsetof(solene_popup_requested_event, is_popup) == 36);
static_assert(sizeof(solene_cursor_changed_event) == 16);
static_assert(offsetof(solene_cursor_changed_event, view_id) == 0);
static_assert(offsetof(solene_cursor_changed_event, cursor) == 8);
static_assert(offsetof(solene_cursor_changed_event, reserved) == 12);
static_assert(sizeof(solene_input_method_state_event) == 88);
static_assert(offsetof(solene_input_method_state_event, view_id) == 0);
static_assert(offsetof(solene_input_method_state_event, enabled) == 8);
static_assert(offsetof(solene_input_method_state_event, sensitive) == 12);
static_assert(offsetof(solene_input_method_state_event, cursor_position) == 16);
static_assert(offsetof(solene_input_method_state_event, anchor_position) == 20);
static_assert(offsetof(solene_input_method_state_event, text_before_cursor) == 24);
static_assert(offsetof(solene_input_method_state_event, text_after_cursor) == 40);
static_assert(offsetof(solene_input_method_state_event, has_caret_rect) == 56);
static_assert(offsetof(solene_input_method_state_event, caret_x) == 60);
static_assert(offsetof(solene_input_method_state_event, caret_y) == 64);
static_assert(offsetof(solene_input_method_state_event, caret_width) == 68);
static_assert(offsetof(solene_input_method_state_event, caret_height) == 72);
static_assert(offsetof(solene_input_method_state_event, input_mode) == 76);
static_assert(offsetof(solene_input_method_state_event, reserved) == 80);
static_assert(sizeof(solene_clipboard_changed_event) == 24);
static_assert(offsetof(solene_clipboard_changed_event, view_id) == 0);
static_assert(offsetof(solene_clipboard_changed_event, text) == 8);
static_assert(sizeof(solene_dialog_requested_event) == 56);
static_assert(offsetof(solene_dialog_requested_event, dialog_id) == 0);
static_assert(offsetof(solene_dialog_requested_event, view_id) == 8);
static_assert(offsetof(solene_dialog_requested_event, type) == 16);
static_assert(offsetof(solene_dialog_requested_event, reserved) == 20);
static_assert(offsetof(solene_dialog_requested_event, message) == 24);
static_assert(offsetof(solene_dialog_requested_event, default_text) == 40);
static_assert(sizeof(solene_mouse_event) == 64);
static_assert(offsetof(solene_mouse_event, view_id) == 0);
static_assert(offsetof(solene_mouse_event, type) == 8);
static_assert(offsetof(solene_mouse_event, button) == 12);
static_assert(offsetof(solene_mouse_event, buttons) == 16);
static_assert(offsetof(solene_mouse_event, modifiers) == 20);
static_assert(offsetof(solene_mouse_event, click_count) == 24);
static_assert(offsetof(solene_mouse_event, x) == 28);
static_assert(offsetof(solene_mouse_event, y) == 32);
static_assert(offsetof(solene_mouse_event, wheel_delta_x) == 36);
static_assert(offsetof(solene_mouse_event, wheel_delta_y) == 40);
static_assert(offsetof(solene_mouse_event, wheel_precision) == 44);
static_assert(offsetof(solene_mouse_event, scroll_phase) == 48);
static_assert(offsetof(solene_mouse_event, pointer_type) == 52);
static_assert(offsetof(solene_mouse_event, reserved) == 56);
static_assert(sizeof(solene_key_event) == 48);
static_assert(offsetof(solene_key_event, view_id) == 0);
static_assert(offsetof(solene_key_event, type) == 8);
static_assert(offsetof(solene_key_event, modifiers) == 12);
static_assert(offsetof(solene_key_event, key_code) == 16);
static_assert(offsetof(solene_key_event, physical_key) == 20);
static_assert(offsetof(solene_key_event, unmodified_key) == 24);
static_assert(offsetof(solene_key_event, code_point) == 28);
static_assert(offsetof(solene_key_event, repeat) == 32);
static_assert(offsetof(solene_key_event, should_insert_text) == 36);
static_assert(offsetof(solene_key_event, reserved) == 40);
static_assert(sizeof(solene_text_input_event) == 40);
static_assert(offsetof(solene_text_input_event, view_id) == 0);
static_assert(offsetof(solene_text_input_event, type) == 8);
static_assert(offsetof(solene_text_input_event, replacement_start) == 12);
static_assert(offsetof(solene_text_input_event, replacement_length) == 16);
static_assert(offsetof(solene_text_input_event, reserved) == 20);
static_assert(offsetof(solene_text_input_event, text) == 24);
static_assert(sizeof(solene_clipboard_read_requested_event) == 16);
static_assert(offsetof(solene_clipboard_read_requested_event, read_id) == 0);
static_assert(offsetof(solene_clipboard_read_requested_event, view_id) == 8);
static_assert(sizeof(solene_find_in_page_event) == 24);
static_assert(offsetof(solene_find_in_page_event, view_id) == 0);
static_assert(offsetof(solene_find_in_page_event, current_match) == 8);
static_assert(offsetof(solene_find_in_page_event, has_total) == 12);
static_assert(offsetof(solene_find_in_page_event, total_matches) == 16);
static_assert(offsetof(solene_find_in_page_event, reserved) == 20);
static_assert(sizeof(solene_zoom_changed_event) == 16);
static_assert(offsetof(solene_zoom_changed_event, view_id) == 0);
static_assert(offsetof(solene_zoom_changed_event, zoom) == 8);
static_assert(sizeof(solene_context_menu_requested_event) == 112);
static_assert(offsetof(solene_context_menu_requested_event, view_id) == 0);
static_assert(offsetof(solene_context_menu_requested_event, link_url) == 32);
static_assert(offsetof(solene_context_menu_requested_event, page_url) == 48);
static_assert(offsetof(solene_context_menu_requested_event, selected_text) == 64);
static_assert(offsetof(solene_context_menu_requested_event, image_mime_type) == 80);
static_assert(offsetof(solene_context_menu_requested_event, extension_menus_json) == 96);
static_assert(sizeof(solene_permission_requested_event) == 48);
static_assert(offsetof(solene_permission_requested_event, permission_id) == 0);
static_assert(offsetof(solene_permission_requested_event, view_id) == 8);
static_assert(offsetof(solene_permission_requested_event, permission) == 16);
static_assert(offsetof(solene_permission_requested_event, kind) == 20);
static_assert(offsetof(solene_permission_requested_event, is_file) == 24);
static_assert(offsetof(solene_permission_requested_event, show_os_hint) == 28);
static_assert(offsetof(solene_permission_requested_event, origin) == 32);
static_assert(sizeof(solene_permission_cancelled_event) == 16);
static_assert(sizeof(solene_auth_requested_event) == 40);
static_assert(offsetof(solene_auth_requested_event, auth_id) == 0);
static_assert(offsetof(solene_auth_requested_event, view_id) == 8);
static_assert(offsetof(solene_auth_requested_event, navigates_top_level) == 16);
static_assert(offsetof(solene_auth_requested_event, url) == 24);
static_assert(sizeof(solene_auth_cancelled_event) == 16);
static_assert(sizeof(solene_file_picker_requested_event) == 40);
static_assert(offsetof(solene_file_picker_requested_event, picker_id) == 0);
static_assert(offsetof(solene_file_picker_requested_event, view_id) == 8);
static_assert(offsetof(solene_file_picker_requested_event, allow_multiple) == 16);
static_assert(offsetof(solene_file_picker_requested_event, accepted_types) == 24);
static_assert(sizeof(solene_download_path_requested_event) == 24);
static_assert(offsetof(solene_download_path_requested_event, path_id) == 0);
static_assert(offsetof(solene_download_path_requested_event, suggested_path) == 8);
static_assert(sizeof(solene_download_event) == 96);
static_assert(offsetof(solene_download_event, download_id) == 0);
static_assert(offsetof(solene_download_event, change) == 8);
static_assert(offsetof(solene_download_event, status) == 12);
static_assert(offsetof(solene_download_event, is_private) == 16);
static_assert(offsetof(solene_download_event, can_resume) == 20);
static_assert(offsetof(solene_download_event, can_retry) == 24);
static_assert(offsetof(solene_download_event, waiting_to_retry) == 28);
static_assert(offsetof(solene_download_event, downloaded_size) == 32);
static_assert(offsetof(solene_download_event, total_size) == 40);
static_assert(offsetof(solene_download_event, url) == 48);
static_assert(offsetof(solene_download_event, destination) == 64);
static_assert(offsetof(solene_download_event, error) == 80);
static_assert(sizeof(solene_history_entry) == 48);
static_assert(offsetof(solene_history_entry, url) == 0);
static_assert(offsetof(solene_history_entry, title) == 16);
static_assert(offsetof(solene_history_entry, visit_count) == 32);
static_assert(offsetof(solene_history_entry, last_visited_unix) == 40);
static_assert(sizeof(solene_history_list_event) == 24);
static_assert(offsetof(solene_history_list_event, request_id) == 0);
static_assert(offsetof(solene_history_list_event, entry_count) == 8);
static_assert(offsetof(solene_history_list_event, entries) == 16);
static_assert(sizeof(solene_autocomplete_entry) == 56);
static_assert(offsetof(solene_autocomplete_entry, url) == 0);
static_assert(offsetof(solene_autocomplete_entry, title) == 16);
static_assert(offsetof(solene_autocomplete_entry, subtitle) == 32);
static_assert(offsetof(solene_autocomplete_entry, source) == 48);
static_assert(sizeof(solene_autocomplete_results_event) == 24);
static_assert(offsetof(solene_autocomplete_results_event, request_id) == 0);
static_assert(offsetof(solene_autocomplete_results_event, entry_count) == 8);
static_assert(offsetof(solene_autocomplete_results_event, entries) == 16);
static_assert(sizeof(solene_extensions_changed_event) == 8);
static_assert(sizeof(solene_extensions_state_event) == 24);
static_assert(offsetof(solene_extensions_state_event, request_id) == 0);
static_assert(offsetof(solene_extensions_state_event, json) == 8);
static_assert(sizeof(solene_extension_prompt_event) == 24);
static_assert(offsetof(solene_extension_prompt_event, prompt_id) == 0);
static_assert(offsetof(solene_extension_prompt_event, json) == 8);
static_assert(sizeof(solene_extension_permission_closed_event) == 16);
static_assert(sizeof(solene_extension_notice_event) == 32);
static_assert(sizeof(solene_extension_window_request_event) == 24);
static_assert(offsetof(solene_extension_window_request_event, request_id) == 0);
static_assert(offsetof(solene_extension_window_request_event, json) == 8);
static_assert(sizeof(solene_event) == 120);
static_assert(offsetof(solene_event, type) == 0);
static_assert(offsetof(solene_event, u) == 8);
static_assert(sizeof(solene_bridge_options) == 72);
static_assert(offsetof(solene_bridge_options, api_version) == 0);
static_assert(offsetof(solene_bridge_options, flags) == 4);
static_assert(offsetof(solene_bridge_options, sdk_directory) == 8);
static_assert(offsetof(solene_bridge_options, profile_directory) == 24);
static_assert(offsetof(solene_bridge_options, mode) == 40);
static_assert(offsetof(solene_bridge_options, reserved) == 44);
static_assert(offsetof(solene_bridge_options, presentation_gpu_enabled) == 48);
static_assert(offsetof(solene_bridge_options, presentation_render_node_major) == 52);
static_assert(offsetof(solene_bridge_options, presentation_render_node_minor) == 56);
static_assert(offsetof(solene_bridge_options, presentation_modifier_count) == 60);
static_assert(offsetof(solene_bridge_options, presentation_modifiers) == 64);
#endif

namespace solene {

namespace {

class BridgeApplication final : public WebView::Application {
    WEB_VIEW_APPLICATION(BridgeApplication)

public:
    BridgeApplication(Optional<ByteString> ladybird_binary_path, bool smoke_test, std::function<void()> on_signal, BridgeEngine* engine)
        : WebView::Application(std::move(ladybird_binary_path))
        , m_smoke_test(smoke_test)
        , m_on_signal(std::move(on_signal))
        , m_engine(engine)
    {
    }

    void detach_engine() { m_engine = nullptr; }

    virtual NonnullRefPtr<Core::Promise<ByteString>> ask_user_for_download_path(ByteString const& file) const override
    {
        if (m_engine)
            return m_engine->ask_user_for_download_path(file);
        return WebView::Application::ask_user_for_download_path(file);
    }

    virtual ErrorOr<LexicalPath> default_path_for_downloaded_file(ByteString const& file) const override
    {
        if (!m_smoke_test)
            return WebView::Application::default_path_for_downloaded_file(file);
        // Smoke tests run with headless_mode set, which bypasses the path
        // prompt and saves into the default downloads directory. Keep those
        // files inside a temporary directory instead of the user's Downloads.
        auto directory = ByteString::formatted("/tmp/solene-bridge-smoke-{}-downloads", getpid());
        auto created = Core::Directory::create(directory, Core::Directory::CreateDirectories::Yes);
        if (created.is_error())
            return created.release_error();
        StringBuilder name;
        for (size_t i = 0; i < file.length(); ++i) {
            char ch = file.characters()[i];
            name.append(ch == '/' || ch == '\\' || ch == 0 ? '_' : ch);
        }
        if (name.is_empty())
            name.append("download"sv);
        return LexicalPath::join(directory, name.to_byte_string());
    }

    virtual void extensions_did_change() override
    {
        if (m_engine)
            m_engine->extensions_did_change(0);
    }

    virtual void show_extension_install_prompt(WebView::ExtensionInstallPrompt const& prompt) override
    {
        if (m_engine)
            m_engine->handle_show_extension_install_prompt(prompt);
        else
            WebView::Application::show_extension_install_prompt(prompt);
    }

    virtual void show_extension_permission_prompt(WebView::ExtensionPermissionPrompt const& prompt) override
    {
        if (m_engine)
            m_engine->handle_show_extension_permission_prompt(prompt);
        else
            WebView::Application::show_extension_permission_prompt(prompt);
    }

    virtual void close_extension_permission_prompt(u64 request_id) override
    {
        if (m_engine)
            m_engine->handle_close_extension_permission_prompt(request_id);
    }

    virtual void show_extension_notice(String const& title, String const& text) override
    {
        if (m_engine)
            m_engine->handle_show_extension_notice(title, text);
        else
            WebView::Application::show_extension_notice(title, text);
    }

    virtual OwnPtr<WebView::ExtensionPopup> create_extension_popup(WebView::ViewImplementation& owner_view, String extension_id) override
    {
        if (m_engine)
            return m_engine->create_extension_popup(owner_view, move(extension_id));
        return WebView::Application::create_extension_popup(owner_view, move(extension_id));
    }

    virtual OwnPtr<WebView::ExtensionSidebar> create_extension_sidebar(WebView::ViewImplementation& owner, u64 window_id, String extension_id) override
    {
        if (m_engine)
            return m_engine->create_extension_sidebar(owner, window_id, move(extension_id));
        return WebView::Application::create_extension_sidebar(owner, window_id, move(extension_id));
    }

    virtual Vector<String> browser_shortcuts() const override
    {
        if (m_engine)
            return m_engine->browser_shortcuts();
        return {};
    }

    virtual bool ui_places_tabs_in_windows() const override
    {
        return true;
    }

    virtual Optional<Gfx::GpuDeviceIdentity> platform_presentation_gpu_device() const override
    {
        if (m_smoke_test)
            return {};
        if (!m_probed_presentation_gpu) {
            m_probed_presentation_gpu = true;
            // Pick the same default discrete GPU the UI process presents on so the
            // compositor allocates dma-buf backing stores that Rune can import.
            auto context_or_error = Gfx::create_vulkan_context();
            if (!context_or_error.is_error()) {
                auto context = context_or_error.release_value();
                m_presentation_gpu_identity = context.device_identity;
            }
        }
        return m_presentation_gpu_identity;
    }

    virtual Optional<Gfx::DrmRenderNode> platform_presentation_render_node() const override
    {
        if (m_engine)
            return m_engine->presentation_render_node();
        return {};
    }

    virtual Vector<u64> platform_presentation_drm_format_modifiers() const override
    {
        if (m_engine)
            return m_engine->presentation_drm_format_modifiers();
        return {};
    }

private:
    // LibWebView registers process-wide SIGINT/SIGTERM handlers on the engine
    // thread. A library host must not silently tear down only the engine while
    // its UI thread keeps running, so forward the signal request to the host
    // and leave the engine alive until the host shuts it down.
    virtual void quit_for_signal() override
    {
        if (m_on_signal)
            m_on_signal();
    }

    mutable bool m_probed_presentation_gpu { false };
    mutable Optional<Gfx::GpuDeviceIdentity> m_presentation_gpu_identity;

    virtual void create_platform_options(WebView::BrowserOptions& browser_options, WebView::RequestServerOptions&, WebView::WebContentOptions& web_content_options) override
    {
        // The host has no popup blocker: requests become SOLENE_EVENT_POPUP_REQUESTED.
        browser_options.allow_popups = WebView::AllowPopups::Yes;
        // Full Linux sandbox for every helper (bubblewrap is not used by LibWebView; helpers install
        // no_new_privs + Landlock + seccomp). Keep it explicit so a future default cannot weaken it.
        browser_options.disable_sandbox = WebView::DisableSandbox::No;
        if (m_smoke_test) {
            // Headless smoke tests only: test mode forces CPU painting, temporary profile and test helpers.
            browser_options.headless_mode = WebView::HeadlessMode::Test;
            browser_options.disable_sql_database = WebView::DisableSQLDatabase::Yes;
            browser_options.disable_zygote = WebView::DisableZygote::Yes;
            web_content_options.is_test_mode = WebView::IsTestMode::Yes;
        } else {
            // Normal application host: persistent profile passed with --profile-path, SQL cookies/database on,
            // normal painting/GPU feature decisions, and the WebContent zygote on.
            browser_options.disable_sql_database = WebView::DisableSQLDatabase::No;
            browser_options.disable_zygote = WebView::DisableZygote::No;
            web_content_options.is_test_mode = WebView::IsTestMode::No;
        }
    }

    virtual Core::EventLoop& create_platform_event_loop() override
    {
        return Core::EventLoop::current();
    }

    bool m_smoke_test { false };
    std::function<void()> m_on_signal;
    BridgeEngine* m_engine { nullptr };
};






struct ProcEntry {
    pid_t pid { 0 };
    pid_t ppid { 0 };
    char state { 0 };
    uint64_t start_time { 0 };
    bool is_ladybird { false };
};

struct HelperProcess {
    pid_t pid { 0 };
    uint64_t start_time { 0 };
};

bool read_proc_entry(pid_t pid, ProcEntry& entry)
{
    auto stat_path = ByteString::formatted("/proc/{}/stat", pid);
    int fd = ::open(stat_path.characters(), O_RDONLY | O_CLOEXEC);
    if (fd < 0)
        return false;
    char buffer[512];
    ssize_t length = ::read(fd, buffer, sizeof(buffer) - 1);
    ::close(fd);
    if (length <= 0)
        return false;
    buffer[length] = '\0';
    char* open_paren = ::strchr(buffer, '(');
    char* close_paren = ::strrchr(buffer, ')');
    if (!open_paren || !close_paren || close_paren <= open_paren)
        return false;
    StringView comm { open_paren + 1, static_cast<size_t>(close_paren - open_paren - 1) };
    char state = 0;
    pid_t ppid = 0;
    unsigned long long start_time = 0;
    if (::sscanf(close_paren + 1,
            " %c %d %*d %*d %*d %*d %*u %*u %*u %*u %*u %*u %*u %*d %*d %*d %*d %*d %*d %llu",
            &state, &ppid, &start_time)
        != 3)
        return false;
    entry = ProcEntry { pid, ppid, state, static_cast<uint64_t>(start_time), comm.starts_with("ladybird-"sv) };
    return true;
}

bool process_running(HelperProcess const& helper)
{
    ProcEntry entry;
    if (!read_proc_entry(helper.pid, entry))
        return false;
    return entry.start_time == helper.start_time && entry.state != 'Z';
}

std::vector<HelperProcess> collect_helper_pids()
{
    std::vector<HelperProcess> helpers;
    if (!WebView::Application::is_initialized())
        return helpers;
    WebView::Application::process_manager().for_each_process([&](WebView::Process& process) {
        switch (process.type()) {
        case WebView::ProcessType::Browser:
        case WebView::ProcessType::UI:
            break;
        default: {
            ProcEntry entry;
            if (read_proc_entry(process.pid(), entry) && entry.start_time != 0)
                helpers.push_back(HelperProcess { process.pid(), entry.start_time });
            break;
        }
        }
    });
    return helpers;
}

// The LibWebView zygote lives in a function-local static and is not tracked by the ProcessManager, so its
// socket stays open until this process exits. After the Application is destroyed, find every remaining
// ladybird-* descendant (including the zygote and any renderer it forked) and reap them with a short
// bounded wait rather than hanging the UI thread.
std::vector<HelperProcess> collect_ladybird_descendants()
{
    std::vector<ProcEntry> entries;
    std::vector<HelperProcess> result;
    DIR* directory = ::opendir("/proc");
    if (!directory)
        return result;
    auto self = ::getpid();
    while (auto* entry = ::readdir(directory)) {
        char* end = nullptr;
        long pid_value = ::strtol(entry->d_name, &end, 10);
        if (!end || *end != '\0' || pid_value <= 0)
            continue;
        ProcEntry parsed;
        if (!read_proc_entry(static_cast<pid_t>(pid_value), parsed))
            continue;
        entries.push_back(parsed);
    }
    ::closedir(directory);

    // Collect descendants of this process (the browser is a child subreaper for zygote copies).
    std::vector<pid_t> frontier { self };
    while (!frontier.empty()) {
        auto parent = frontier.back();
        frontier.pop_back();
        for (auto const& entry : entries) {
            if (entry.ppid != parent)
                continue;
            if (entry.is_ladybird)
                result.push_back(HelperProcess { entry.pid, entry.start_time });
            frontier.push_back(entry.pid);
        }
    }
    return result;
}
void append_unique_helpers(std::vector<HelperProcess>& destination, std::vector<HelperProcess> const& source)
{
    for (auto helper : source) {
        if (std::find_if(destination.begin(), destination.end(), [&](HelperProcess const& existing) {
                return existing.pid == helper.pid && existing.start_time == helper.start_time;
            })
            == destination.end())
            destination.push_back(helper);
    }
}

void poll_helper_exits(std::vector<HelperProcess>& helpers, std::chrono::steady_clock::time_point deadline)
{
    while (!helpers.empty()) {
        for (size_t i = 0; i < helpers.size();) {
            auto helper = helpers[i];
            int status = 0;
            pid_t result = ::waitpid(helper.pid, &status, WNOHANG);
            if (result == helper.pid) {
                helpers.erase(helpers.begin() + static_cast<ptrdiff_t>(i));
            } else if (result < 0 && errno == ECHILD) {
                // Not our direct child: gone once /proc no longer shows the same process running.
                if (!process_running(helper))
                    helpers.erase(helpers.begin() + static_cast<ptrdiff_t>(i));
                else
                    ++i;
            } else if (result == 0) {
                // If the same process just exited between waitpid and this check it
                // is now a zombie; keep it in the list so the next waitpid reaps it.
                ProcEntry current;
                if (!read_proc_entry(helper.pid, current) || current.start_time != helper.start_time)
                    helpers.erase(helpers.begin() + static_cast<ptrdiff_t>(i));
                else
                    ++i;
            } else if (result < 0 && errno == EINTR) {
                ++i;
            } else {
                if (!process_running(helper))
                    helpers.erase(helpers.begin() + static_cast<ptrdiff_t>(i));
                else
                    ++i;
            }
        }
        if (helpers.empty() || std::chrono::steady_clock::now() >= deadline)
            break;
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
}

void reap_helper_processes(std::vector<HelperProcess> helpers)
{
    if (helpers.empty())
        return;

    // Helpers normally exit as soon as the Application's IPC connections close. The zygote has no such
    // close path (its socket is in a function-local static), so give everyone a short grace period and
    // then terminate what remains. Every wait is non-blocking and bounded by one overall deadline; a
    // process stuck in an uninterruptible sleep cannot hang the UI thread. Start times guard against
    // signalling a recycled PID.
    auto started = std::chrono::steady_clock::now();
    poll_helper_exits(helpers, started + std::chrono::milliseconds(120));
    for (auto const& helper : helpers) {
        if (process_running(helper))
            (void)::kill(helper.pid, SIGTERM);
    }
    poll_helper_exits(helpers, started + std::chrono::milliseconds(350));
    for (auto const& helper : helpers) {
        if (process_running(helper))
            (void)::kill(helper.pid, SIGKILL);
    }
    poll_helper_exits(helpers, started + std::chrono::milliseconds(500));
    // Best effort final reap without blocking; read_proc_entry still detects running survivors.
    for (auto const& helper : helpers)
        (void)::waitpid(helper.pid, nullptr, WNOHANG);
}
}

BridgeEngine::BridgeEngine(solene_bridge_options const& options, solene_event_callback callback, void* user_data)
    : m_callback(callback)
    , m_user_data(user_data)
{
    if (options.sdk_directory.data && options.sdk_directory.len > 0)
        m_sdk_directory.assign(options.sdk_directory.data, options.sdk_directory.len);
    if (options.profile_directory.data && options.profile_directory.len > 0)
        m_profile_directory.assign(options.profile_directory.data, options.profile_directory.len);
    m_mode = options.mode;
    m_private_profile = (options.flags & SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE) != 0;
    m_has_render_node = options.presentation_render_node_major != 0
        || options.presentation_render_node_minor != 0;
    m_render_node = {
        options.presentation_render_node_major,
        options.presentation_render_node_minor,
    };
    if (options.presentation_modifiers && options.presentation_modifier_count > 0) {
        m_presentation_modifiers.ensure_capacity(options.presentation_modifier_count);
        for (uint32_t i = 0; i < options.presentation_modifier_count; ++i)
            m_presentation_modifiers.append(options.presentation_modifiers[i]);
    }
    m_gpu_enabled = options.presentation_gpu_enabled != 0 && !m_presentation_modifiers.is_empty();
}

BridgeEngine::~BridgeEngine()
{
    if (m_wake_read_fd >= 0)
        ::close(m_wake_read_fd);
    if (m_wake_write_fd >= 0)
        ::close(m_wake_write_fd);
}

bool BridgeEngine::start()
{
    int fds[2] { -1, -1 };
    if (::pipe2(fds, O_CLOEXEC | O_NONBLOCK) < 0) {
        warnln("solene-bridge: failed to create wake pipe: {}", strerror(errno));
        return false;
    }
    m_wake_read_fd = fds[0];
    m_wake_write_fd = fds[1];

    {
        std::lock_guard lock(m_mutex);
        m_state = State::Starting;
    }

    m_thread = std::thread([this] { run(); });

    std::unique_lock lock(m_mutex);
    m_condition.wait(lock, [this] { return m_state == State::Running || m_state == State::Closed; });
    bool started = m_state == State::Running;
    lock.unlock();

    if (!started) {
        join_thread();
        return false;
    }
    return true;
}

solene_status BridgeEngine::shutdown()
{
    if (m_thread.joinable() && std::this_thread::get_id() == m_thread.get_id())
        return SOLENE_STATUS_INVALID_REQUEST;
    {
        std::unique_lock lock(m_mutex);
        if (m_state == State::Closed) {
            lock.unlock();
            join_thread();
            return SOLENE_STATUS_OK;
        }
        if (m_state == State::Closing) {
            m_condition.wait(lock, [this] { return m_state == State::Closed; });
            lock.unlock();
            join_thread();
            return SOLENE_STATUS_OK;
        }
        if (m_state != State::Running)
            return SOLENE_STATUS_NOT_RUNNING;

        m_state = State::Closing;
        Command command;
        command.kind = CommandKind::Shutdown;
        m_commands.push_back(std::move(command));
        write_wake_byte();
        m_condition.wait(lock, [this] { return m_state == State::Closed; });
    }
    join_thread();
    return SOLENE_STATUS_OK;
}

void BridgeEngine::join_thread()
{
    std::lock_guard lock(m_join_mutex);
    if (m_thread.joinable())
        m_thread.join();
}

solene_status BridgeEngine::enqueue(Command command)
{
    std::lock_guard lock(m_mutex);
    if (m_state == State::Closed || m_state == State::Closing)
        return SOLENE_STATUS_CLOSED;
    if (m_state != State::Running)
        return SOLENE_STATUS_NOT_RUNNING;
    m_commands.push_back(std::move(command));
    write_wake_byte();
    return SOLENE_STATUS_OK;
}

void BridgeEngine::write_wake_byte()
{
    if (m_wake_write_fd < 0)
        return;
    char byte = 1;
    for (;;) {
        ssize_t result = ::write(m_wake_write_fd, &byte, sizeof(byte));
        if (result >= 0)
            return;
        if (errno == EINTR)
            continue;
        // EAGAIN/EWOULDBLOCK means the pipe already has a wake pending.
        return;
    }
}

void BridgeEngine::drain_wake_pipe()
{
    if (m_wake_read_fd < 0)
        return;
    char buffer[64];
    for (;;) {
        ssize_t bytes_read = ::read(m_wake_read_fd, buffer, sizeof(buffer));
        if (bytes_read > 0)
            continue;
        if (bytes_read < 0 && errno == EINTR)
            continue;
        break;
    }
}

void BridgeEngine::run()
{
    Core::EventLoop event_loop;
    m_event_loop = &event_loop;

    bool initialized = false;
    std::vector<HelperProcess> helper_pids;
    bool smoke_test = m_mode == SOLENE_BRIDGE_MODE_SMOKE_TEST;
    {
        Vector<ByteString> argument_backing;
        argument_backing.append(ByteString { "solene-bridge"sv });
        if (!smoke_test)
            argument_backing.append(ByteString::formatted("--profile-path={}", m_profile_directory.c_str()));
        Vector<StringView> argument_strings;
        for (auto const& argument : argument_backing)
            argument_strings.append(argument.view());
        Main::Arguments app_arguments {
            .argc = 0,
            .argv = nullptr,
            .strings = argument_strings.span(),
        };

        ByteString app_directory;
        if (!m_sdk_directory.empty()) {
            app_directory = ByteString { m_sdk_directory.c_str(), m_sdk_directory.size() };
        } else {
            app_directory = LexicalPath::join(ByteString { SOLENE_BRIDGE_DEFAULT_SDK_DIR }, "bin"sv).string();
        }

        auto app_or_error = BridgeApplication::create(app_arguments, Optional<ByteString> { app_directory }, smoke_test,
            std::function<void()> { [this] {
                emit_shutdown_requested();
            } }, this);
        if (app_or_error.is_error()) {
            warnln("solene-bridge: failed to initialize LibWebView: {}", app_or_error.error());
        } else {
            OwnPtr<WebView::Application> application = app_or_error.release_value();

            if (application->should_exit_after_profile_coordination()) {
                // Another browser process owns this profile; LibWebView returned
                // successfully without creating Settings or launching services.
                warnln("solene-bridge: profile is already in use by another browser process");
            } else {
                // Telemetry stays off for both modes: no crash uploads/saving, no background networking, no update
                // checks. Site issue reports have no host hook and are never triggered. The SDK is built with
                // LADYBIRD_ENABLE_UPDATE_CHECK=OFF, and these settings remain off if that changes.
                auto& settings = WebView::Application::settings();
                settings.set_crash_report_sending(WebView::CrashReportSending::NeverSend);
                settings.set_background_networking_enabled(false);
                settings.set_filter_list_updates_enabled(false);
#if defined(LADYBIRD_HAS_UPDATE_CHECK)
                settings.set_update_checks_enabled(false);
#endif
                if (auto result = settings.complete_first_run(); result.is_error())
                    warnln("solene-bridge: could not complete first-run settings: {}", result.error());

                auto theme_path = LexicalPath::join(WebView::s_ladybird_resource_root, "themes"sv, "Default.ini"sv);
                auto theme_or_error = Gfx::load_system_theme(theme_path.string());
                if (theme_or_error.is_error()) {
                    warnln("solene-bridge: failed to load theme '{}': {}", theme_path.string(), theme_or_error.error());
                } else {
                    m_theme = theme_or_error.release_value();
                    WebView::Application::the().set_browser_system_theme(m_theme);
                    initialize_history();
                    initialize_downloads();
                    initialize_extensions();

                    m_wake_notifier = Core::Notifier::construct(m_wake_read_fd, Core::Notifier::Type::Read);
                    m_wake_notifier->on_activation = [this] {
                        drain_wake_pipe();
                        process_commands();
                    };

                    {
                        std::lock_guard lock(m_mutex);
                        m_init_status = SOLENE_STATUS_OK;
                        m_state = State::Running;
                    }
                    m_condition.notify_all();
                    initialized = true;

                    event_loop.exec();

                    m_tearing_down = true;
                    shutdown_extensions();
                    destroy_all_views(true);
                    shutdown_downloads();
                    shutdown_history();
                    shutdown_autocomplete();
                    helper_pids = collect_helper_pids();
                    if (m_wake_notifier) {
                        m_wake_notifier->on_activation = nullptr;
                        m_wake_notifier->close();
                        m_wake_notifier = nullptr;
                    }
                }
            }
            static_cast<BridgeApplication&>(*application).detach_engine();
        }
    }

    // The Application is gone and its helper connections are closed; make sure no helper or the
    // LibWebView zygote (kept in a static after Application teardown) is left behind.
    append_unique_helpers(helper_pids, collect_ladybird_descendants());
    reap_helper_processes(std::move(helper_pids));
    Core::ThreadEventQueue::destroy_current();
    m_event_loop = nullptr;

    {
        std::lock_guard lock(m_mutex);
        if (!initialized)
            m_init_status = SOLENE_STATUS_BACKEND_ERROR;
        m_state = State::Closed;
    }
    m_condition.notify_all();
}
void BridgeEngine::destroy_all_views(bool notify)
{
    Vector<solene_view_id> view_ids;
    view_ids.ensure_capacity(m_views.size());
    for (auto const& entry : m_views)
        view_ids.append(entry.first);
    for (auto view_id : view_ids) {
        auto view = m_views.find(view_id);
        bool notify_closed = notify && view != m_views.end() && !view->second->is_suppressed();
        destroy_view(view_id, notify_closed);
    }
    m_pending_popups.clear();
    m_pending_dialogs.clear();
}

String BridgeEngine::create_popup_view(BridgeView& opener, WebView::CanonicalTraversable& traversable,
    bool activate_tab, bool is_popup)
{
    // A nested popup from a still-suppressed popup cannot be shown before its
    // parent is accepted; drop it so no unexposed view or event can leak.
    if (opener.is_suppressed())
        return {};

    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, opener.device_viewport_size(), opener.device_scale(),
        opener.is_private(), m_theme, true, opener.bridge_id());
    view->set_waiting_for_initial_about_blank(false);

    auto init_result = view->initialize(Web::HTML::VisibilityState::Visible, traversable);
    if (init_result.is_error()) {
        warnln("solene-bridge: failed to create popup view: {}", init_result.error());
        return {};
    }

    auto view_handle = view->handle();
    auto opener_id = opener.bridge_id();
    auto url_bytes = traversable.active_document_url().serialize().to_byte_string();
    m_views.emplace(id, std::move(view));

    auto popup_id = m_next_popup_id++;
    m_pending_popups.emplace(popup_id, id);
    emit_popup_requested(popup_id, opener_id, url_bytes.view(), activate_tab, is_popup);

    return view_handle;
}

void BridgeEngine::request_view_close_from_page(solene_view_id view_id)
{
    if (m_tearing_down)
        return;
    auto view = m_views.find(view_id);
    if (view == m_views.end())
        return;
    if (view->second->is_suppressed()) {
        // A popup that closes itself before the host answers never becomes an exposed view.
        for (auto popup = m_pending_popups.begin(); popup != m_pending_popups.end();) {
            if (popup->second == view_id)
                popup = m_pending_popups.erase(popup);
            else
                ++popup;
        }
        destroy_view(view_id, false, false);
        return;
    }
    // The page has already closed itself; do not ask it to prepare for a close again.
    destroy_view(view_id, true, false);
}
void BridgeEngine::emit(solene_event const& event)
{
    if (!m_callback)
        return;
    m_callback(m_user_data, &event);
}

void BridgeEngine::emit_reply(solene_request_id request_id, solene_status status, solene_view_id view_id,
    solene_view_id created_view_id, StringView message)
{
    solene_event event {};
    event.type = SOLENE_EVENT_REPLY;
    event.u.reply.request_id = request_id;
    event.u.reply.view_id = view_id;
    event.u.reply.created_view_id = created_view_id;
    event.u.reply.status = status;
    event.u.reply.reserved = 0;
    event.u.reply.message = to_c_str(message);
    emit(event);
}

void BridgeEngine::emit_load_started(solene_view_id view_id, StringView url)
{
    solene_event event {};
    event.type = SOLENE_EVENT_LOAD_STARTED;
    event.u.load_started.view_id = view_id;
    event.u.load_started.url = to_c_str(url);
    emit(event);
}

void BridgeEngine::emit_url_changed(solene_view_id view_id, StringView url)
{
    solene_event event {};
    event.type = SOLENE_EVENT_URL_CHANGED;
    event.u.url_changed.view_id = view_id;
    event.u.url_changed.url = to_c_str(url);
    emit(event);
}

void BridgeEngine::emit_title_changed(solene_view_id view_id, StringView title)
{
    solene_event event {};
    event.type = SOLENE_EVENT_TITLE_CHANGED;
    event.u.title_changed.view_id = view_id;
    event.u.title_changed.title = to_c_str(title);
    emit(event);
}

void BridgeEngine::emit_history_changed(solene_view_id view_id, bool can_go_back, bool can_go_forward)
{
    solene_event event {};
    event.type = SOLENE_EVENT_HISTORY_CHANGED;
    event.u.history_changed.view_id = view_id;
    event.u.history_changed.can_go_back = can_go_back ? 1 : 0;
    event.u.history_changed.can_go_forward = can_go_forward ? 1 : 0;
    emit(event);
}

void BridgeEngine::emit_load_progress(solene_view_id view_id, float progress)
{
    solene_event event {};
    event.type = SOLENE_EVENT_LOAD_PROGRESS;
    event.u.load_progress.view_id = view_id;
    event.u.load_progress.progress = progress;
    emit(event);
}

void BridgeEngine::emit_load_finished(solene_view_id view_id, StringView url)
{
    solene_event event {};
    event.type = SOLENE_EVENT_LOAD_FINISHED;
    event.u.load_finished.view_id = view_id;
    event.u.load_finished.url = to_c_str(url);
    emit(event);
}

void BridgeEngine::emit_load_failed(solene_view_id view_id, StringView url, StringView message)
{
    solene_event event {};
    event.type = SOLENE_EVENT_LOAD_FAILED;
    event.u.load_failed.view_id = view_id;
    event.u.load_failed.url = to_c_str(url);
    event.u.load_failed.message = to_c_str(message);
    emit(event);
}
void BridgeEngine::emit_crashed(solene_view_id view_id, StringView reason)
{
    solene_event event {};
    event.type = SOLENE_EVENT_CRASHED;
    event.u.crashed.view_id = view_id;
    event.u.crashed.reason = to_c_str(reason);
    emit(event);
}

void BridgeEngine::emit_popup_requested(solene_popup_id popup_id, solene_view_id opener, StringView url,
    bool activate, bool is_popup)
{
    solene_event event {};
    event.type = SOLENE_EVENT_POPUP_REQUESTED;
    event.u.popup_requested.popup_id = popup_id;
    event.u.popup_requested.opener = opener;
    event.u.popup_requested.url = to_c_str(url);
    event.u.popup_requested.activate = activate ? 1 : 0;
    event.u.popup_requested.is_popup = is_popup ? 1 : 0;
    emit(event);
}

void BridgeEngine::emit_view_closed(solene_view_id view_id)
{
    solene_event event {};
    event.type = SOLENE_EVENT_VIEW_CLOSED;
    event.u.view_closed.view_id = view_id;
    emit(event);
}

void BridgeEngine::emit_shutdown_requested()
{
    solene_event event {};
    event.type = SOLENE_EVENT_SHUTDOWN_REQUESTED;
    emit(event);
}

}
