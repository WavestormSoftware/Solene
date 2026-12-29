// Downloads for the browser itself, such as filter lists. No cookies and nothing kept in the cache.

#include "fetch.h"

#include <LibURL/Parser.h>
#include <LibWebCommon/Loader/UserAgent.h>

namespace solene {

namespace {

constexpr auto FETCH_LIMIT = AK::Duration::from_seconds(120);
constexpr u32 MAX_REDIRECTS = 10;

bool is_redirect(u32 status)
{
    return status == 301 || status == 302 || status == 303 || status == 307 || status == 308;
}

}

void HostFetch::start()
{
    m_deadline = Core::Timer::create_single_shot(FETCH_LIMIT, [this] { fail("the server took too long"sv); });
    m_deadline->start();
    request();
}

void HostFetch::cancel()
{
    m_done = true;
    if (m_deadline)
        m_deadline->stop();
    if (auto request = move(m_request))
        request->stop();
}

void HostFetch::request()
{
    auto client = WebView::Application::request_server_client();
    if (client.is_error()) {
        fail("the network process does not run"sv);
        return;
    }
    auto headers = HTTP::HeaderList::create();
    headers->set({ "User-Agent"sv, Web::default_user_agent });
    m_status = 0;
    m_body.clear();
    m_request = client.value()->start_request("GET"sv, m_url, {}, *headers, {}, HTTP::CacheMode::NoStore,
        HTTP::Cookie::IncludeCredentials::No);
    if (!m_request) {
        fail("the request could not start"sv);
        return;
    }
    // Every callback comes from the request this object owns and stops, so `this` outlives them.
    m_request->set_unbuffered_request_callbacks(
        [this](NonnullRefPtr<HTTP::HeaderList> headers, Optional<u32> status, Optional<String> const&, Requests::CacheState) {
            if (!m_done)
                did_receive_headers(*headers, status.value_or(0));
        },
        [this](Requests::ResponseData data) { did_receive(data.bytes()); },
        [this](Core::ImmutableBytes data) { did_receive(data.bytes()); },
        [this](u64, Requests::RequestTimingInfo const&, Optional<Requests::NetworkError> error) {
            if (m_done || m_redirecting)
                return;
            if (error.has_value())
                fail(Requests::network_error_to_string(*error));
            else
                finish({});
        });
}

void HostFetch::did_receive_headers(HTTP::HeaderList const& headers, u32 status)
{
    m_status = status;
    auto location = headers.get("Location"sv);
    if (!is_redirect(status) || !location.has_value())
        return;
    auto target = URL::Parser::basic_parse(*location, m_url);
    bool is_allowed = target.has_value() && (target->scheme() == "https"sv || (target->scheme() == "http"sv && m_url.scheme() == "http"sv));
    if (!is_allowed || ++m_redirects > MAX_REDIRECTS) {
        fail("the server sent a redirect that is not followed"sv);
        return;
    }
    m_url = target.release_value();
    m_redirecting = true;
    // The request must not be replaced while it runs its own callback.
    Core::deferred_invoke([self = NonnullRefPtr { *this }] {
        if (self->m_done)
            return;
        if (auto request = move(self->m_request))
            request->stop();
        self->m_redirecting = false;
        self->request();
    });
}

void HostFetch::did_receive(ReadonlyBytes data)
{
    if (m_done || m_redirecting)
        return;
    if (data.size() > m_max_bytes - m_body.size()) {
        fail("the file is larger than allowed"sv);
        return;
    }
    m_body.append(data.data(), data.size());
}

void HostFetch::fail(StringView error)
{
    m_body.clear();
    finish(error);
}

void HostFetch::finish(StringView error)
{
    if (exchange(m_done, true))
        return;
    Core::deferred_invoke([self = NonnullRefPtr { *this }, lifetime = m_engine.lifetime_token(), error = to_text(error)]() mutable {
        auto alive = lifetime.lock();
        if (!alive)
            return;
        self->cancel();
        if (self->m_engine.forget_fetch(self->m_request_id))
            self->m_engine.emit(events::Fetched { .request_id = self->m_request_id, .status = self->m_status, .bytes = move(self->m_body), .error = move(error) });
    });
}

bool BridgeEngine::forget_fetch(u64 request_id)
{
    return m_fetches.erase(request_id) != 0;
}

void BridgeEngine::shutdown_fetches()
{
    for (auto const& [request_id, fetch] : m_fetches)
        fetch->cancel();
    m_fetches.clear();
}

void BridgeEngine::handle(commands::Fetch const& command)
{
    auto url = URL::Parser::basic_parse(command.url);
    if (!url.has_value() || !url->scheme().is_one_of("http"sv, "https"sv)) {
        reply_error(command, Failure::InvalidRequest, "only http and https addresses can be fetched"sv);
        return;
    }
    auto fetch = make_ref_counted<HostFetch>(*this, command, url.release_value());
    m_fetches.emplace(command.request_id, fetch);
    reply_ok(command);
    fetch->start();
}

}
