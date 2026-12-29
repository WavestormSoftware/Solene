#include "application.h"
#include "fetch.h"
#include "helper_processes.h"

#include <LibCore/ThreadEventQueue.h>
#include <LibGfx/SystemTheme.h>
#include <LibMain/Main.h>

#include <cerrno>
#include <cstring>
#include <fcntl.h>

#ifndef SOLENE_BRIDGE_DEFAULT_SDK_DIR
#    error "SOLENE_BRIDGE_DEFAULT_SDK_DIR must be defined by the build"
#endif

namespace solene {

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
    Vector<u64> modifiers;
    modifiers.append(options.presentation_modifiers, options.presentation_modifier_count);
    configure_gpu(options.presentation_gpu_enabled != 0,
        { options.presentation_render_node_major, options.presentation_render_node_minor }, move(modifiers));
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
        m_commands.push_back(Shutdown {});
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

solene_status BridgeEngine::enqueue(QueuedCommand command)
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

        // The engine looks for a source of positions while it starts, to know whether sites can ask for one.
        initialize_location();
        auto app_or_error = BridgeApplication::create(app_arguments, Optional<ByteString> { app_directory }, smoke_test,
            std::function<void()> { [this] {
                emit(events::ShutdownRequested {});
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
                // Solene scrolls by middle click itself.
                auto browsing_behavior = settings.browsing_behavior();
                browsing_behavior.enable_autoscroll = false;
                settings.set_browsing_behavior(browsing_behavior);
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
                    initialize_media();
                    initialize_content_blocking();

                    m_wake_notifier = Core::Notifier::construct(m_wake_read_fd, Core::Notifier::Type::Read);
                    m_wake_notifier->on_activation = [this] {
                        drain_wake_pipe();
                        process_commands();
                    };

                    {
                        std::lock_guard lock(m_mutex);
                        m_state = State::Running;
                    }
                    m_condition.notify_all();

                    event_loop.exec();

                    m_tearing_down = true;
                    shutdown_extensions();
                    destroy_all_views(true);
                    shutdown_media();
                    shutdown_content_blocking();
                    shutdown_fetches();
                    shutdown_downloads();
                    shutdown_history();
                    shutdown_autocomplete();
                    helper_pids = collect_helper_processes();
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

    shutdown_location();

    // The Application is gone and its helper connections are closed; make sure no helper or the
    // LibWebView zygote (kept in a static after Application teardown) is left behind.
    reap_helper_processes(std::move(helper_pids));
    Core::ThreadEventQueue::destroy_current();
    m_event_loop = nullptr;

    {
        std::lock_guard lock(m_mutex);
        m_state = State::Closed;
    }
    m_condition.notify_all();
}

BridgeView* BridgeEngine::find_bridge_view(u64 view_id)
{
    auto it = m_views.find(view_id);
    return it == m_views.end() ? nullptr : it->second.get();
}

void BridgeEngine::send_reply(u64 request_id, u64 view_id, Variant<protocol::EngineReply, protocol::EngineError> reply, StringView message)
{
    Optional<u64> view;
    if (view_id != 0)
        view = view_id;
    emit(events::Reply { .request_id = request_id, .view_id = view, .message = to_text(message), .reply = move(reply) });
}

void BridgeEngine::send_error(u64 request_id, u64 view_id, Failure failure, StringView message)
{
    using protocol::EngineError;
    EngineError error;
    switch (failure) {
    case Failure::InvalidView:
        error.value = EngineError::InvalidView { view_id };
        break;
    case Failure::InvalidRequest:
        error.value = EngineError::InvalidRequest { request_id };
        break;
    case Failure::Unsupported:
        error.value = EngineError::Unsupported { to_text(message) };
        break;
    case Failure::Backend:
        error.value = EngineError::Backend { to_text(message) };
        break;
    }
    send_reply(request_id, view_id, move(error), message);
}

u64 BridgeEngine::expect_answer(u64 request_id, u64 view_id, AK::Duration limit)
{
    auto answer_id = m_next_answer_id++;
    // The timer is part of the entry it removes, so the handler copies what it needs first.
    auto deadline = Core::Timer::create_single_shot(limit, [this, answer_id, request_id, view_id] {
        Core::deferred_invoke([this, answer_id, request_id, view_id, lifetime = lifetime_token()] {
            auto alive = lifetime.lock();
            if (alive && m_expected_answers.erase(answer_id) != 0)
                send_error(request_id, view_id, Failure::Backend, "no answer in time"sv);
        });
    });
    deadline->start();
    m_expected_answers.emplace(answer_id, ExpectedAnswer { request_id, view_id, move(deadline) });
    return answer_id;
}

// Without a view this fails all of them.
void BridgeEngine::fail_expected_answers(Optional<u64> view_id)
{
    Vector<ExpectedAnswer> failed;
    for (auto it = m_expected_answers.begin(); it != m_expected_answers.end();) {
        if (view_id.has_value() && it->second.view_id != *view_id) {
            ++it;
            continue;
        }
        failed.append(std::move(it->second));
        it = m_expected_answers.erase(it);
    }
    for (auto const& answer : failed)
        send_error(answer.request_id, answer.view_id, Failure::Backend, view_id.has_value() ? "the view closed"sv : "the engine stopped"sv);
}

void BridgeEngine::deliver(Attachment const& attachment)
{
    m_callback(m_user_data, m_message.data(), m_message.size(), attachment.fds.data(), attachment.fds.size(),
        attachment.pixels.data(), attachment.pixels.size());
    // Keep the buffer for the next event, unless one large text blew it up.
    if (m_message.capacity() > 1 * MiB)
        m_message.clear();
}

}
