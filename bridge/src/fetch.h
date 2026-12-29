#pragma once

#include "bridge_internal.h"

#include <LibHTTP/HeaderList.h>

namespace solene {

// One download from its first address to its last. The engine holds it until it is done.
class HostFetch final : public RefCounted<HostFetch> {
public:
    HostFetch(BridgeEngine& engine, commands::Fetch const& command, URL::URL url)
        : m_engine(engine)
        , m_request_id(command.request_id)
        , m_max_bytes(command.max_bytes)
        , m_url(move(url))
    {
    }

    ~HostFetch() { cancel(); }

    void start();
    void cancel();

private:
    void request();
    void did_receive_headers(HTTP::HeaderList const& headers, u32 status);
    void did_receive(ReadonlyBytes data);
    void fail(StringView error);
    void finish(StringView error);

    BridgeEngine& m_engine;
    u64 m_request_id { 0 };
    size_t m_max_bytes { 0 };
    URL::URL m_url;
    RefPtr<Requests::Request> m_request;
    RefPtr<Core::Timer> m_deadline;
    Vector<u8> m_body;
    u32 m_status { 0 };
    u32 m_redirects { 0 };
    bool m_redirecting { false };
    bool m_done { false };
};

}
