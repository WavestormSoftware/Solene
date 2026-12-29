// The position of this computer. The host asks the desktop for it; pages only get here after the user said yes.

#include "bridge_internal.h"

#include <LibCore/GeolocationProvider.h>
#include <LibCore/Timer.h>

namespace solene {

namespace {

// Time between two answers for a page that follows the position.
constexpr auto WATCH_INTERVAL = AK::Duration::from_seconds(30);
constexpr auto ANSWER_LIMIT = AK::Duration::from_seconds(60);

// The engine makes one and keeps it until the process ends, so it may outlive the bridge. It lives on the engine thread.
class HostLocation final : public Core::GeolocationProvider {
    AK_ALLOC_WITH_KMALLOC;

public:
    static HostLocation*& current()
    {
        static HostLocation* s_current = nullptr;
        return s_current;
    }

    HostLocation(BridgeEngine& engine, std::weak_ptr<char> lifetime)
        : m_engine(engine)
        , m_lifetime(std::move(lifetime))
        , m_next(Core::Timer::create_single_shot(WATCH_INTERVAL, [this] { ask(); }))
        , m_deadline(Core::Timer::create_single_shot(ANSWER_LIMIT, [this] { answer(protocol::LocationError::Timeout); }))
    {
        current() = this;
    }

    virtual ~HostLocation() override
    {
        if (current() == this)
            current() = nullptr;
    }

    virtual ErrorOr<RequestId, Core::GeolocationError> request_current_position(SuccessCallback on_success, ErrorCallback on_error) override
    {
        auto id = ++m_last_id;
        m_requests.set(id, { move(on_success), move(on_error) });
        ask();
        return id;
    }

    virtual void cancel_current_position_request(RequestId id) override { m_requests.remove(id); }

    virtual ErrorOr<WatchId, Core::GeolocationError> start_watching_position(SuccessCallback on_success, ErrorCallback on_error) override
    {
        auto id = ++m_last_id;
        m_watchers.set(id, { move(on_success), move(on_error) });
        ask();
        return id;
    }

    virtual void stop_watching_position(WatchId id) override
    {
        m_watchers.remove(id);
        if (m_told == id)
            m_told = {};
        if (m_watchers.is_empty())
            m_next->stop();
    }

    void answer(Variant<protocol::Location, protocol::LocationError> const& answer)
    {
        if (!m_waiting)
            return;
        m_waiting = false;
        m_deadline->stop();

        // The callbacks can ask again or stop watching.
        auto requests = move(m_requests);
        for (auto& request : requests)
            tell(request.value, answer);
        for (auto id : m_watchers.keys()) {
            auto watcher = m_watchers.take(id);
            if (!watcher.has_value())
                continue;
            m_told = id;
            tell(*watcher, answer);
            // Gone when it stopped itself just now.
            if (m_told == id)
                m_watchers.set(id, watcher.release_value());
        }
        m_told = {};
        if (!m_watchers.is_empty() && !m_waiting)
            m_next->restart();
    }

private:
    struct Asker {
        SuccessCallback on_success;
        ErrorCallback on_error;
    };

    void ask()
    {
        if (m_waiting)
            return;
        auto alive = m_lifetime.lock();
        if (!alive)
            return;
        m_waiting = true;
        m_next->stop();
        m_deadline->restart();
        m_engine.emit(events::LocationRequested {});
    }

    static void tell(Asker& asker, Variant<protocol::Location, protocol::LocationError> const& answer)
    {
        answer.visit(
            [&](protocol::Location const& location) {
                asker.on_success({
                    .latitude = location.latitude,
                    .longitude = location.longitude,
                    .accuracy = location.accuracy,
                    .altitude = location.altitude,
                    .altitude_accuracy = {},
                    .heading = {},
                    .speed = {},
                });
            },
            [&](protocol::LocationError error) {
                using enum Core::GeolocationError::Type;
                switch (error) {
                case protocol::LocationError::Denied:
                    return asker.on_error({ PermissionDenied, "The desktop does not share the position"_string });
                case protocol::LocationError::Unavailable:
                    return asker.on_error({ PositionUnavailable, "The position is not known"_string });
                case protocol::LocationError::Timeout:
                    return asker.on_error({ Timeout, "The position took too long"_string });
                }
            });
    }

    BridgeEngine& m_engine;
    std::weak_ptr<char> m_lifetime;
    NonnullRefPtr<Core::Timer> m_next;
    NonnullRefPtr<Core::Timer> m_deadline;
    HashMap<u64, Asker> m_requests;
    HashMap<u64, Asker> m_watchers;
    Optional<u64> m_told;
    u64 m_last_id { 0 };
    bool m_waiting { false };
};

}

// The engine takes plain functions, so they find the bridge here. Engine thread only.
static BridgeEngine* s_location_host = nullptr;

void BridgeEngine::initialize_location()
{
    s_location_host = this;
    Core::GeolocationProvider::set_provider_functions(
        []() -> ErrorOr<NonnullOwnPtr<Core::GeolocationProvider>> {
            if (!s_location_host)
                return Error::from_string_literal("the host is gone");
            return make<HostLocation>(*s_location_host, s_location_host->lifetime_token());
        },
        [] { return s_location_host != nullptr; });
}

void BridgeEngine::shutdown_location()
{
    if (s_location_host == this)
        s_location_host = nullptr;
}

void BridgeEngine::handle(commands::SetLocation const& command)
{
    if (auto const* location = command.location.get_pointer<protocol::Location>()) {
        auto fits = [](double value, double limit) { return value >= -limit && value <= limit; };
        if (!fits(location->latitude, 90) || !fits(location->longitude, 180) || !(location->accuracy >= 0)) {
            reply_error(command, Failure::InvalidRequest, "no place on earth"sv);
            return;
        }
    }
    reply_ok(command);
    if (auto* provider = HostLocation::current())
        provider->answer(command.location);
}

}
