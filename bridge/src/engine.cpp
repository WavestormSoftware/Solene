#include "application.h"
#include "fetch.h"
#include "helper_processes.h"

#include <LibCore/ThreadEventQueue.h>
#include <LibGfx/SystemTheme.h>
#include <LibMain/Main.h>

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

BridgeEngine::~BridgeEngine() = default;

bool BridgeEngine::start()
{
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
        wake_engine_thread();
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
    wake_engine_thread();
    return SOLENE_STATUS_OK;
}

// Called with m_mutex held. The command is in the queue before this, and process_commands() empties the whole queue,
// so a wake for a command that is already done finds nothing to do.
void BridgeEngine::wake_engine_thread()
{
    if (m_wake_target)
        m_wake_target->deferred_invoke([this] { process_commands(); });
}

void BridgeEngine::run()
{
    prepare_process();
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
                // Solene scrolls by middle click and puts tabs to sleep itself.
                settings.apply_changes(R"json({
                    "crashReportSending": "never",
                    "backgroundNetworking": {
                        "enabled": false,
                        "features": { "contentBlockerSubscriptionUpdates": false, "updateChecks": false }
                    },
                    "browsingBehavior": { "enableAutoscroll": false },
                    "tabs": { "discardHiddenTabsAfterMinutes": 0 }
                })json"sv);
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

                    {
                        std::lock_guard lock(m_mutex);
                        m_wake_target = Core::EventLoop::current_weak();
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
                    std::lock_guard lock(m_mutex);
                    m_wake_target = nullptr;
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
