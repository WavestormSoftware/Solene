#include "bridge_internal.h"

#include <AK/ByteString.h>
#include <AK/LexicalPath.h>
#include <AK/Vector.h>
#include <LibCore/Directory.h>
#include <LibCore/ThreadEventQueue.h>
#include <LibGfx/SystemTheme.h>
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
static_assert(sizeof(solene_dmabuf_frame) == 48);
static_assert(offsetof(solene_dmabuf_frame, width) == 0);
static_assert(offsetof(solene_dmabuf_frame, height) == 4);
static_assert(offsetof(solene_dmabuf_frame, drm_format) == 8);
static_assert(offsetof(solene_dmabuf_frame, object_count) == 12);
static_assert(offsetof(solene_dmabuf_frame, modifier) == 16);
static_assert(offsetof(solene_dmabuf_frame, object_fds) == 24);
static_assert(offsetof(solene_dmabuf_frame, planes) == 32);
static_assert(offsetof(solene_dmabuf_frame, plane_count) == 40);
static_assert(offsetof(solene_dmabuf_frame, reserved) == 44);
static_assert(sizeof(solene_frame_ready_event) == 72);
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
static_assert(sizeof(solene_event) == 96);
static_assert(offsetof(solene_event, type) == 0);
static_assert(offsetof(solene_event, u) == 8);
static_assert(sizeof(solene_bridge_options) == 48);
static_assert(offsetof(solene_bridge_options, api_version) == 0);
static_assert(offsetof(solene_bridge_options, flags) == 4);
static_assert(offsetof(solene_bridge_options, sdk_directory) == 8);
static_assert(offsetof(solene_bridge_options, profile_directory) == 24);
static_assert(offsetof(solene_bridge_options, mode) == 40);
static_assert(offsetof(solene_bridge_options, reserved) == 44);
#endif

namespace solene {

namespace {

class BridgeApplication final : public WebView::Application {
    WEB_VIEW_APPLICATION(BridgeApplication)

public:
    BridgeApplication(Optional<ByteString> ladybird_binary_path, bool smoke_test, std::function<void()> on_signal)
        : WebView::Application(std::move(ladybird_binary_path))
        , m_smoke_test(smoke_test)
        , m_on_signal(std::move(on_signal))
    {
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
};

bool copy_string(solene_str value, std::string& out)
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

Optional<Web::DevicePixelSize> device_viewport_size(uint32_t width, uint32_t height, float scale)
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

std::atomic<bool> s_engine_exists { false };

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
            } });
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
                    destroy_all_views(true);
                    helper_pids = collect_helper_pids();
                    if (m_wake_notifier) {
                        m_wake_notifier->on_activation = nullptr;
                        m_wake_notifier->close();
                        m_wake_notifier = nullptr;
                    }
                }
            }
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

void BridgeEngine::process_commands()
{
    bool stopped = false;
    while (!stopped) {
        std::deque<Command> batch;
        {
            std::lock_guard lock(m_mutex);
            batch.swap(m_commands);
        }
        if (batch.empty())
            break;
        for (size_t i = 0; i < batch.size(); ++i) {
            auto const& command = batch[i];
            if (command.kind == CommandKind::Resize) {
                // Coalesce consecutive valid Resize commands for the same view in one batch
                // so fast window/sidebar drags do not queue stale intermediate compositor resizes.
                bool superseded = false;
                for (size_t j = i + 1; j < batch.size(); ++j) {
                    auto const& later = batch[j];
                    if (later.kind == CommandKind::Shutdown)
                        break;
                    if (later.view_id != command.view_id)
                        continue;
                    if (later.kind == CommandKind::Resize) {
                        if (device_viewport_size(later.viewport_width, later.viewport_height, later.scale).has_value())
                            superseded = true;
                        break;
                    }
                    // An order-sensitive command for this view sits between the two resizes.
                    break;
                }
                if (superseded) {
                    if (!m_views.contains(command.view_id)) {
                        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
                    } else if (!device_viewport_size(command.viewport_width, command.viewport_height, command.scale).has_value()) {
                        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid viewport"sv);
                    } else {
                        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
                    }
                    continue;
                }
            }
            handle_command(command);
            if (command.kind == CommandKind::Shutdown) {
                stopped = true;
                break;
            }
        }
    }
}

void BridgeEngine::handle_command(Command const& command)
{
    switch (command.kind) {
    case CommandKind::CreateView:
        handle_create_view(command);
        break;
    case CommandKind::CloseView:
        handle_close_view(command);
        break;
    case CommandKind::Navigate:
        handle_navigate(command);
        break;
    case CommandKind::Reload: {
        auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
        if (!view) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
            break;
        }
        view->reload_from_host();
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        break;
    }
    case CommandKind::Stop: {
        auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
        if (!view) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
            break;
        }
        view->stop_loading_from_host();
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        break;
    }
    case CommandKind::GoBack: {
        auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
        if (!view) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
            break;
        }
        if (view->can_navigate_back())
            view->traverse_the_history_by_delta(-1);
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        break;
    }
    case CommandKind::GoForward: {
        auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
        if (!view) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
            break;
        }
        if (view->can_navigate_forward())
            view->traverse_the_history_by_delta(1);
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        break;
    }
    case CommandKind::Resize:
        handle_resize(command);
        break;
    case CommandKind::ReleaseFrame:
        handle_release_frame(command, true);
        break;
    case CommandKind::ReleaseFrameSilent:
        handle_release_frame(command, false);
        break;
    case CommandKind::AnswerPopup:
        handle_answer_popup(command);
        break;
    case CommandKind::SendMouseEvent:
        handle_mouse_event(command);
        break;
    case CommandKind::SendKeyEvent:
        handle_key_event(command);
        break;
    case CommandKind::SendTextInput:
        handle_text_input(command);
        break;
    case CommandKind::SetFocus:
        handle_set_focus(command);
        break;
    case CommandKind::SetVisible:
        handle_set_visible(command);
        break;
    case CommandKind::SetClipboardText:
        handle_set_clipboard_text(command);
        break;
    case CommandKind::CopySelection:
        handle_copy_selection(command);
        break;
    case CommandKind::CutSelection:
        handle_cut_selection(command);
        break;
    case CommandKind::PasteFromClipboard:
        handle_paste_from_clipboard(command);
        break;
    case CommandKind::AnswerDialog:
        handle_answer_dialog(command);
        break;
    case CommandKind::Shutdown:
        destroy_all_views(true);
        if (m_event_loop)
            m_event_loop->quit(0);
        break;
    }
}

void BridgeEngine::handle_create_view(Command const& command)
{
    Optional<URL::URL> parsed_url;
    if (!command.text.empty()) {
        parsed_url = URL::Parser::basic_parse(StringView { command.text.data(), command.text.size() });
        if (!parsed_url.has_value()) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid URL"sv);
            return;
        }
    }

    auto device_size = device_viewport_size(command.viewport_width, command.viewport_height, command.scale);
    if (!device_size.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid viewport"sv);
        return;
    }

    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, *device_size, static_cast<double>(command.scale),
        command.flag != 0 ? WebView::IsPrivate::Yes : WebView::IsPrivate::No, m_theme, true, command.opener);
    if (parsed_url.has_value())
        view->set_pending_initial_url(*parsed_url);
    else
        view->set_waiting_for_initial_about_blank(true);

    auto init_result = view->initialize(Web::HTML::VisibilityState::Visible);
    if (init_result.is_error()) {
        warnln("solene-bridge: failed to create view: {}", init_result.error());
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "failed to create view"sv);
        return;
    }

    m_views.emplace(id, std::move(view));
    emit_reply(command.request_id, SOLENE_STATUS_OK, 0, id);
    m_views.at(id)->begin_event_reporting();
}

void BridgeEngine::handle_close_view(Command const& command)
{
    if (!destroy_view(command.view_id, false)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    emit_view_closed(command.view_id);
}

void BridgeEngine::handle_navigate(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto parsed = URL::Parser::basic_parse(StringView { command.text.data(), command.text.size() });
    if (!parsed.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid URL"sv);
        return;
    }
    view->navigate_to(*parsed);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_resize(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto device_size = device_viewport_size(command.viewport_width, command.viewport_height, command.scale);
    if (!device_size.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid viewport"sv);
        return;
    }
    view->resize(*device_size, static_cast<double>(command.scale));
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_release_frame(Command const& command, bool send_reply)
{
    if (!m_views.contains(command.view_id)) {
        if (send_reply)
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto frames = m_outstanding_frames.find(command.view_id);
    if (frames != m_outstanding_frames.end() && frames->second.erase(command.frame_id) > 0) {
        if (send_reply)
            emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        return;
    }
    if (send_reply)
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "unknown frame"sv);
}

void BridgeEngine::handle_answer_popup(Command const& command)
{
    auto popup = m_pending_popups.find(command.popup_id);
    if (popup == m_pending_popups.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "unknown popup"sv);
        return;
    }
    auto view_id = popup->second;
    m_pending_popups.erase(popup);

    if (command.flag == 0) {
        // Rejecting a pending popup drops its suppressed view and tracked state; no events were emitted for the
        // unexposed view ID.
        destroy_view(view_id, false);
        emit_reply(command.request_id, SOLENE_STATUS_OK);
        return;
    }

    auto view = m_views.find(view_id);
    if (view == m_views.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "popup view is gone"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, 0, view_id);
    view->second->activate_after_popup_accept();
}

bool BridgeEngine::destroy_view(solene_view_id view_id, bool notify_closed, bool prepare_close)
{
    auto it = m_views.find(view_id);
    if (it == m_views.end())
        return false;

    auto view = std::move(it->second);
    m_views.erase(it);
    m_outstanding_frames.erase(view_id);
    for (auto popup = m_pending_popups.begin(); popup != m_pending_popups.end();) {
        if (popup->second == view_id)
            popup = m_pending_popups.erase(popup);
        else
            ++popup;
    }
    for (auto dialog = m_pending_dialogs.begin(); dialog != m_pending_dialogs.end();) {
        if (dialog->second.view_id == view_id)
            dialog = m_pending_dialogs.erase(dialog);
        else
            ++dialog;
    }

    view->detach_handlers();
    if (prepare_close && view->has_traversable()) {
        if (view->needs_beforeunload_check()) {
            auto close = view->prepare_for_close_without_prompting();
            close();
        } else {
            view->prepare_for_immediate_close();
        }
    }
    view.reset();

    if (notify_closed)
        emit_view_closed(view_id);
    return true;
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

void BridgeEngine::emit_frame_ready(solene_view_id view_id, Gfx::Bitmap const& bitmap, Gfx::IntSize frame_size)
{
    if (!m_callback)
        return;
    int32_t pixel_format = 0;
    switch (bitmap.format()) {
    case Gfx::BitmapFormat::BGRA8888:
        pixel_format = SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED;
        break;
    case Gfx::BitmapFormat::BGRx8888:
        pixel_format = SOLENE_PIXEL_FORMAT_BGRX8888;
        break;
    case Gfx::BitmapFormat::RGBA8888:
        pixel_format = SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED;
        break;
    case Gfx::BitmapFormat::RGBx8888:
        pixel_format = SOLENE_PIXEL_FORMAT_RGBX8888;
        break;
    default:
        return;
    }

    if (bitmap.width() <= 0 || bitmap.height() <= 0)
        return;
    int painted_width = frame_size.width() > 0 ? std::min(frame_size.width(), bitmap.width()) : bitmap.width();
    int painted_height = frame_size.height() > 0 ? std::min(frame_size.height(), bitmap.height()) : bitmap.height();
    if (painted_width <= 0 || painted_height <= 0)
        return;

    auto const* pixels = bitmap.scanline_u8(0);
    if (!pixels)
        return;
    size_t stride = bitmap.pitch();
    size_t row_bytes = static_cast<size_t>(painted_width) * 4;
    if (stride < row_bytes)
        return;
    size_t pixels_len = static_cast<size_t>(painted_height) * stride;
    if (pixels_len > bitmap.data_size())
        return;

    auto frame_id = m_next_frame_id++;
    m_outstanding_frames[view_id].insert(frame_id);

    solene_event event {};
    event.type = SOLENE_EVENT_FRAME_READY;
    event.u.frame_ready.view_id = view_id;
    event.u.frame_ready.frame_id = frame_id;
    event.u.frame_ready.frame_kind = SOLENE_FRAME_KIND_CPU;
    event.u.frame_ready.reserved = 0;
    event.u.frame_ready.frame.cpu.width = static_cast<uint32_t>(painted_width);
    event.u.frame_ready.frame.cpu.height = static_cast<uint32_t>(painted_height);
    event.u.frame_ready.frame.cpu.stride = static_cast<uint32_t>(stride);
    event.u.frame_ready.frame.cpu.pixel_format = pixel_format;
    event.u.frame_ready.frame.cpu.pixels = pixels;
    event.u.frame_ready.frame.cpu.pixels_len = pixels_len;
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

extern "C" {

uint32_t solene_bridge_api_version(void)
{
    return SOLENE_BRIDGE_API_VERSION;
}

char const* solene_bridge_version(void)
{
    return "solene-bridge 0.2.0";
}

solene_status solene_bridge_create(solene_bridge_options const* options, solene_event_callback callback, void* user_data, solene_bridge** out_bridge)
{
    if (!options || !out_bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    *out_bridge = nullptr;
    if (options->api_version != SOLENE_BRIDGE_API_VERSION || options->flags != 0)
        return SOLENE_STATUS_BACKEND_ERROR;
    if (options->sdk_directory.len > 0 && !options->sdk_directory.data)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->profile_directory.len > 0 && !options->profile_directory.data)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (solene::contains_nul(options->sdk_directory) || solene::contains_nul(options->profile_directory))
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->reserved != 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->mode != SOLENE_BRIDGE_MODE_NORMAL && options->mode != SOLENE_BRIDGE_MODE_SMOKE_TEST)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->mode == SOLENE_BRIDGE_MODE_NORMAL) {
        if (options->profile_directory.len == 0)
            return SOLENE_STATUS_INVALID_REQUEST;
        if (options->profile_directory.data[0] != '/')
            return SOLENE_STATUS_INVALID_REQUEST;
        if (!solene::is_well_formed_utf8(options->profile_directory))
            return SOLENE_STATUS_INVALID_REQUEST;
    }

    bool expected = false;
    if (!solene::s_engine_exists.compare_exchange_strong(expected, true))
        return SOLENE_STATUS_BACKEND_ERROR;

    auto engine = std::make_unique<solene::BridgeEngine>(*options, callback, user_data);
    if (!engine->start()) {
        engine.reset();
        // LibWebView/LibCore process-global state may already have been
        // touched by the failed start, so keep the one-engine restriction for
        // the rest of this process's lifetime.
        return SOLENE_STATUS_BACKEND_ERROR;
    }
    *out_bridge = reinterpret_cast<solene_bridge*>(engine.release());
    return SOLENE_STATUS_OK;
}

solene_status solene_bridge_shutdown(solene_bridge* bridge)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    return reinterpret_cast<solene::BridgeEngine*>(bridge)->shutdown();
}

void solene_bridge_destroy(solene_bridge* bridge)
{
    if (!bridge)
        return;
    auto* engine = reinterpret_cast<solene::BridgeEngine*>(bridge);
    (void)engine->shutdown();
    delete engine;
    // LibCore's process-global event loop/signal state cannot be restarted safely;
    // keep the one-engine-per-process restriction for the lifetime of the process.
}

static solene_status enqueue_for(solene_bridge* bridge, solene::Command command)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    return reinterpret_cast<solene::BridgeEngine*>(bridge)->enqueue(std::move(command));
}

solene_status solene_bridge_create_view(solene_bridge* bridge, solene_request_id request_id, solene_str url,
    uint32_t viewport_width, uint32_t viewport_height, float scale, int32_t is_private, solene_view_id opener)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::CreateView;
    command.request_id = request_id;
    command.viewport_width = viewport_width;
    command.viewport_height = viewport_height;
    command.scale = scale;
    command.flag = is_private != 0 ? 1 : 0;
    command.opener = opener;
    if (!solene::copy_string(url, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_close_view(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::CloseView;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_navigate(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_str url)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::Navigate;
    command.request_id = request_id;
    command.view_id = view_id;
    if (!solene::copy_string(url, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_reload(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::Reload;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_stop(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::Stop;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_go_back(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::GoBack;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_go_forward(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::GoForward;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_resize(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id,
    uint32_t viewport_width, uint32_t viewport_height, float scale)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::Resize;
    command.request_id = request_id;
    command.view_id = view_id;
    command.viewport_width = viewport_width;
    command.viewport_height = viewport_height;
    command.scale = scale;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_release_frame(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_frame_id frame_id)
{
    if (!bridge || frame_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ReleaseFrame;
    command.request_id = request_id;
    command.view_id = view_id;
    command.frame_id = frame_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_release_frame_silent(solene_bridge* bridge, solene_view_id view_id, solene_frame_id frame_id)
{
    if (!bridge || frame_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ReleaseFrameSilent;
    command.view_id = view_id;
    command.frame_id = frame_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_popup(solene_bridge* bridge, solene_request_id request_id, solene_popup_id popup_id, int32_t accept)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerPopup;
    command.request_id = request_id;
    command.popup_id = popup_id;
    command.flag = accept != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

// Input events.
solene_status solene_bridge_send_mouse_event(solene_bridge* bridge, solene_request_id request_id, solene_mouse_event const* event)
{
    if (!bridge || !event)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (event->reserved != 0 || !solene::modifiers_are_valid(event->modifiers))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SendMouseEvent;
    command.request_id = request_id;
    command.view_id = event->view_id;
    command.mouse_type = event->type;
    command.mouse_button = event->button;
    command.buttons = event->buttons;
    command.modifiers = event->modifiers;
    command.click_count = event->click_count;
    command.x = event->x;
    command.y = event->y;
    command.wheel_delta_x = event->wheel_delta_x;
    command.wheel_delta_y = event->wheel_delta_y;
    command.wheel_precision = event->wheel_precision;
    command.scroll_phase = event->scroll_phase;
    command.pointer_type = event->pointer_type;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_send_key_event(solene_bridge* bridge, solene_request_id request_id, solene_key_event const* event)
{
    if (!bridge || !event)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (event->reserved != 0 || !solene::modifiers_are_valid(event->modifiers))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SendKeyEvent;
    command.request_id = request_id;
    command.view_id = event->view_id;
    command.key_type = event->type;
    command.modifiers = event->modifiers;
    command.key_code = event->key_code;
    command.physical_key = event->physical_key;
    command.unmodified_key = event->unmodified_key;
    command.code_point = event->code_point;
    command.repeat = event->repeat;
    command.should_insert_text = event->should_insert_text;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_send_text_input(solene_bridge* bridge, solene_request_id request_id, solene_text_input_event const* event)
{
    if (!bridge || !event || event->reserved != 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SendTextInput;
    command.request_id = request_id;
    command.view_id = event->view_id;
    command.text_input_type = event->type;
    command.replacement_start = event->replacement_start;
    command.replacement_length = event->replacement_length;
    if (!solene::copy_string(event->text, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_set_view_focus(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, int32_t focused)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SetFocus;
    command.request_id = request_id;
    command.view_id = view_id;
    command.flag = focused != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_set_view_visible(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, int32_t visible)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SetVisible;
    command.request_id = request_id;
    command.view_id = view_id;
    command.flag = visible != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_set_clipboard_text(solene_bridge* bridge, solene_request_id request_id, solene_str text)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (!solene::is_well_formed_utf8(text))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SetClipboardText;
    command.request_id = request_id;
    if (!solene::copy_string(text, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_copy_selection(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::CopySelection;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_cut_selection(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::CutSelection;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_paste_from_clipboard(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::PasteFromClipboard;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_dialog(solene_bridge* bridge, solene_request_id request_id, solene_dialog_id dialog_id, int32_t accept, solene_str text)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerDialog;
    command.request_id = request_id;
    command.dialog_id = dialog_id;
    command.flag = accept != 0 ? 1 : 0;
    if (!solene::copy_string(text, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}
}
