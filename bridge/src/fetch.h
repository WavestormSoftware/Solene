#pragma once

#include "bridge_internal.h"

#include <LibCore/File.h>
#include <LibHTTP/HeaderList.h>

namespace solene {

// One download from its first address to its last. The engine holds it until it is done.
class HostFetch final : public RefCounted<HostFetch> {
public:
    // Without a path the answer brings the bytes.
    HostFetch(BridgeEngine& engine, u64 request_id, u32 max_bytes, URL::URL url, Optional<ByteString> path = {})
        : m_engine(engine)
        , m_request_id(request_id)
        , m_max_bytes(max_bytes)
        , m_url(move(url))
        , m_path(move(path))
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
    Optional<ByteString> m_path;
    OwnPtr<Core::File> m_file;
    Vector<u8> m_body;
    size_t m_received { 0 };
    u32 m_status { 0 };
    u32 m_redirects { 0 };
    bool m_redirecting { false };
    bool m_done { false };
};

}
