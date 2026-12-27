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
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <sys/wait.h>
#include <thread>
#include <unistd.h>
#include <vector>

#ifndef SOLENE_BRIDGE_DEFAULT_SDK_DIR
#    error "SOLENE_BRIDGE_DEFAULT_SDK_DIR must be defined by the build"
#endif

namespace solene {

namespace {

class BridgeApplication final : public WebView::Application {
    WEB_VIEW_APPLICATION(BridgeApplication)

public:
    explicit BridgeApplication(Optional<ByteString> ladybird_binary_path)
        : WebView::Application(std::move(ladybird_binary_path))
    {
    }

private:
    virtual void create_platform_options(WebView::BrowserOptions& browser_options, WebView::RequestServerOptions&, WebView::WebContentOptions& web_content_options) override
    {
        // Headless host for this phase. is_test_mode forces CPU painting and a temporary profile.
        // should_coordinate_browser_process() stays at its default (true); this callback does not set
        // the parsed command-line headless mode, so Application still coordinates on the temporary profile.
        browser_options.headless_mode = WebView::HeadlessMode::Test;
        browser_options.disable_sql_database = WebView::DisableSQLDatabase::Yes;
        // The host has no popup blocker: requests become SOLENE_EVENT_POPUP_REQUESTED.
        browser_options.allow_popups = WebView::AllowPopups::Yes;
        // A zygote started by one view would outlive Application teardown because LibWebView keeps it
        // in static storage; this headless host spawns each renderer directly.
        browser_options.disable_zygote = WebView::DisableZygote::Yes;
        web_content_options.is_test_mode = WebView::IsTestMode::Yes;
    }

    virtual Core::EventLoop& create_platform_event_loop() override
    {
        return Core::EventLoop::current();
    }
};

solene_str to_c_str(StringView view)
{
    if (view.is_empty())
        return { nullptr, 0 };
    return { view.characters_without_null_termination(), view.length() };
}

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

class ScopedXdgEnvironment {
public:
    ScopedXdgEnvironment()
    {
        char const* names[] { "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME" };
        for (size_t i = 0; i < m_saved.size(); ++i) {
            m_saved[i].name = names[i];
            if (char const* value = ::getenv(names[i])) {
                m_saved[i].was_set = true;
                m_saved[i].value = value;
            }
        }
    }

    ~ScopedXdgEnvironment()
    {
        if (!m_applied)
            return;
        for (auto const& saved : m_saved) {
            if (saved.was_set)
                (void)::setenv(saved.name, saved.value.c_str(), 1);
            else
                (void)::unsetenv(saved.name);
        }
    }

    ScopedXdgEnvironment(ScopedXdgEnvironment const&) = delete;
    ScopedXdgEnvironment& operator=(ScopedXdgEnvironment const&) = delete;

    void apply(std::string const& directory)
    {
        m_applied = true;
        for (auto const& saved : m_saved) {
            if (::setenv(saved.name, directory.c_str(), 1) != 0) {
                warnln("solene-bridge: failed to set {}: {}", StringView { saved.name, strlen(saved.name) }, strerror(errno));
            }
        }
    }

private:
    struct Saved {
        char const* name { nullptr };
        bool was_set { false };
        std::string value;
    };
    std::array<Saved, 3> m_saved;
    bool m_applied { false };
};

std::atomic<bool> s_engine_exists { false };

std::vector<pid_t> collect_helper_pids()
{
    std::vector<pid_t> pids;
    if (!WebView::Application::is_initialized())
        return pids;
    WebView::Application::process_manager().for_each_process([&](WebView::Process& process) {
        switch (process.type()) {
        case WebView::ProcessType::Browser:
        case WebView::ProcessType::UI:
            break;
        default:
            pids.push_back(process.pid());
            break;
        }
    });
    return pids;
}

void wait_for_helper_exit(std::vector<pid_t>& pids, std::chrono::milliseconds timeout)
{
    auto deadline = std::chrono::steady_clock::now() + timeout;
    while (!pids.empty()) {
        for (size_t i = 0; i < pids.size();) {
            int status = 0;
            pid_t result = ::waitpid(pids[i], &status, WNOHANG);
            if (result == pids[i] || (result < 0 && errno == ECHILD)) {
                pids.erase(pids.begin() + static_cast<ptrdiff_t>(i));
            } else {
                ++i;
            }
        }
        if (pids.empty() || std::chrono::steady_clock::now() >= deadline)
            break;
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
}

void reap_helper_processes(std::vector<pid_t> pids)
{
    if (pids.empty())
        return;

    // LibWebView closes each helper's connection when the Application is destroyed, and the helpers exit
    // on their own. The engine loop is no longer running, so reap them here rather than leave zombies.
    wait_for_helper_exit(pids, std::chrono::milliseconds(2000));
    for (auto pid : pids)
        (void)::kill(pid, SIGTERM);
    wait_for_helper_exit(pids, std::chrono::milliseconds(500));
    for (auto pid : pids) {
        (void)::kill(pid, SIGKILL);
        int status = 0;
        while (::waitpid(pid, &status, 0) < 0 && errno == EINTR) { }
    }
}

}

BridgeEngine::BridgeEngine(solene_bridge_options const& options, solene_event_callback callback, void* user_data)
    : m_callback(callback)
    , m_user_data(user_data)
{
    if (options.sdk_directory.data && options.sdk_directory.len > 0)
        m_sdk_directory.assign(options.sdk_directory.data, options.sdk_directory.len);
    if (options.user_data_directory.data && options.user_data_directory.len > 0)
        m_user_data_directory.assign(options.user_data_directory.data, options.user_data_directory.len);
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
    ScopedXdgEnvironment xdg_environment;
    if (!m_user_data_directory.empty()) {
        ByteString user_data_directory { m_user_data_directory.c_str(), m_user_data_directory.size() };
        if (auto result = Core::Directory::create(user_data_directory, Core::Directory::CreateDirectories::Yes); result.is_error()) {
            warnln("solene-bridge: failed to create user data directory '{}': {}", user_data_directory, result.error());
        } else {
            xdg_environment.apply(m_user_data_directory);
        }
    }

    Core::EventLoop event_loop;
    m_event_loop = &event_loop;

    bool initialized = false;
    std::vector<pid_t> helper_pids;
    {
        Vector<StringView> argument_strings;
        argument_strings.append("solene-bridge"sv);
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

        auto app_or_error = BridgeApplication::create(app_arguments, Optional<ByteString> { app_directory });
        if (app_or_error.is_error()) {
            warnln("solene-bridge: failed to initialize LibWebView: {}", app_or_error.error());
        } else {
            OwnPtr<WebView::Application> application = app_or_error.release_value();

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

    // The Application is gone and its helper connections are closed; make sure no helper is left.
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
        for (auto const& command : batch) {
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
        handle_release_frame(command);
        break;
    case CommandKind::AnswerPopup:
        handle_answer_popup(command);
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

void BridgeEngine::handle_release_frame(Command const& command)
{
    if (!m_views.contains(command.view_id)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto frames = m_outstanding_frames.find(command.view_id);
    if (frames != m_outstanding_frames.end()) {
        auto it = std::find(frames->second.begin(), frames->second.end(), command.frame_id);
        if (it != frames->second.end()) {
            frames->second.erase(it);
            emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
            return;
        }
    }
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
        // Rejecting a pending popup drops its suppressed view and tracked state; no events were emitted for it.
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
    for (auto view_id : view_ids)
        destroy_view(view_id, notify);
    m_pending_popups.clear();
}

String BridgeEngine::create_popup_view(BridgeView& opener, WebView::CanonicalTraversable& traversable)
{
    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, opener.device_viewport_size(), opener.device_scale(),
        opener.is_private(), m_theme, true, opener.bridge_id());
    view->set_waiting_for_initial_about_blank(false);

    auto init_result = view->initialize(Web::HTML::VisibilityState::Visible, traversable);
    if (init_result.is_error()) {
        warnln("solene-bridge: failed to create popup view: {}", init_result.error());
        return {};
    }

    auto* view_pointer = view.get();
    auto url_bytes = traversable.active_document_url().serialize().to_byte_string();
    m_views.emplace(id, std::move(view));

    auto popup_id = m_next_popup_id++;
    m_pending_popups.emplace(popup_id, id);
    emit_popup_requested(popup_id, opener.bridge_id(), url_bytes.view());

    return view_pointer->handle();
}

void BridgeEngine::request_view_close_from_page(solene_view_id view_id)
{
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

void BridgeEngine::emit_frame_ready(solene_view_id view_id, Gfx::Bitmap const& bitmap)
{
    int32_t pixel_format = 0;
    switch (bitmap.format()) {
    case Gfx::BitmapFormat::BGRA8888:
    case Gfx::BitmapFormat::BGRx8888:
        pixel_format = SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED;
        break;
    case Gfx::BitmapFormat::RGBA8888:
    case Gfx::BitmapFormat::RGBx8888:
        pixel_format = SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED;
        break;
    default:
        return;
    }

    if (bitmap.width() <= 0 || bitmap.height() <= 0)
        return;
    auto const* pixels = bitmap.scanline_u8(0);
    if (!pixels)
        return;
    size_t pixels_len = bitmap.data_size();

    auto frame_id = m_next_frame_id++;
    auto& outstanding = m_outstanding_frames[view_id];
    outstanding.push_back(frame_id);
    static constexpr size_t maximum_outstanding_frames = 256;
    if (outstanding.size() > maximum_outstanding_frames)
        outstanding.pop_front();

    solene_event event {};
    event.type = SOLENE_EVENT_FRAME_READY;
    event.u.frame_ready.view_id = view_id;
    event.u.frame_ready.frame_id = frame_id;
    event.u.frame_ready.frame_kind = SOLENE_FRAME_KIND_CPU;
    event.u.frame_ready.reserved = 0;
    event.u.frame_ready.frame.cpu.width = static_cast<uint32_t>(bitmap.width());
    event.u.frame_ready.frame.cpu.height = static_cast<uint32_t>(bitmap.height());
    event.u.frame_ready.frame.cpu.stride = static_cast<uint32_t>(bitmap.pitch());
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

void BridgeEngine::emit_popup_requested(solene_popup_id popup_id, solene_view_id opener, StringView url)
{
    solene_event event {};
    event.type = SOLENE_EVENT_POPUP_REQUESTED;
    event.u.popup_requested.popup_id = popup_id;
    event.u.popup_requested.opener = opener;
    event.u.popup_requested.url = to_c_str(url);
    emit(event);
}

void BridgeEngine::emit_view_closed(solene_view_id view_id)
{
    solene_event event {};
    event.type = SOLENE_EVENT_VIEW_CLOSED;
    event.u.view_closed.view_id = view_id;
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
    return "solene-bridge 0.1.0";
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
    if (options->user_data_directory.len > 0 && !options->user_data_directory.data)
        return SOLENE_STATUS_INVALID_REQUEST;

    bool expected = false;
    if (!solene::s_engine_exists.compare_exchange_strong(expected, true))
        return SOLENE_STATUS_BACKEND_ERROR;

    auto engine = std::make_unique<solene::BridgeEngine>(*options, callback, user_data);
    if (!engine->start()) {
        engine.reset();
        solene::s_engine_exists.store(false);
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
    solene::s_engine_exists.store(false);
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
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ReleaseFrame;
    command.request_id = request_id;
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

}
