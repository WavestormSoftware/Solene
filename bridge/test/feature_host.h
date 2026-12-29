// What the checks of bridge-features share: a web server, a dead port and the host of an engine.
#pragma once

#include "client.h"

#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <set>
#include <unistd.h>

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <csignal>
#include <functional>
#include <iostream>
#include <map>
#include <mutex>
#include <optional>
#include <thread>
#include <vector>

#if __has_include(<LibWebView/HostHooks.h>)
inline constexpr bool PATCHED = true;
#else
inline constexpr bool PATCHED = false;
#endif

namespace solene::feature_test {

using namespace std::chrono_literals;
using namespace solene::client;
using solene::protocol::EngineError;
using solene::protocol::EngineReply;
namespace protocol = solene::protocol;

[[noreturn]] inline void fail(std::string const& message)
{
    std::cerr << "FAIL: " << message << std::endl;
    // The engine thread still runs, so skip the destructors.
    ::_exit(1);
}

inline void check(bool ok, std::string const& message)
{
    if (!ok)
        fail(message);
}

// Answers every request from a table and keeps the header lines it got.
class Server {
public:
    struct Response {
        std::string status { "200 OK" };
        std::string headers;
        std::string body;
    };

    explicit Server(std::map<std::string, Response> pages)
        : m_pages(std::move(pages))
    {
        m_socket = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
        sockaddr_in address {};
        address.sin_family = AF_INET;
        address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        socklen_t length = sizeof(address);
        check(::bind(m_socket, reinterpret_cast<sockaddr*>(&address), length) == 0 && ::listen(m_socket, 32) == 0
                && ::getsockname(m_socket, reinterpret_cast<sockaddr*>(&address), &length) == 0,
            "the test server did not start");
        m_port = ntohs(address.sin_port);
        std::thread([this] {
            for (;;) {
                int client = ::accept(m_socket, nullptr, nullptr);
                if (client >= 0)
                    std::thread([this, client] { serve(client); }).detach();
            }
        }).detach();
    }

    std::string url(std::string const& path) const { return "http://127.0.0.1:" + std::to_string(m_port) + path; }

    std::vector<std::string> requests(std::string const& path)
    {
        std::lock_guard lock(m_mutex);
        return m_requests[path];
    }

private:
    void serve(int client)
    {
        std::string request;
        char buffer[4096];
        while (request.find("\r\n\r\n") == std::string::npos) {
            auto count = ::read(client, buffer, sizeof(buffer));
            if (count <= 0) {
                ::close(client);
                return;
            }
            request.append(buffer, static_cast<size_t>(count));
        }
        auto start = request.find(' ') + 1;
        auto path = request.substr(start, request.find(' ', start) - start);
        Response response { .status = "404 Not Found", .headers = {}, .body = "nothing here" };
        {
            std::lock_guard lock(m_mutex);
            m_requests[path].push_back(request);
            if (auto page = m_pages.find(path); page != m_pages.end())
                response = page->second;
        }
        auto type = response.headers.find("Content-Type") == std::string::npos ? "Content-Type: text/html\r\n" : "";
        auto text = "HTTP/1.1 " + response.status + "\r\nConnection: close\r\n" + type + response.headers
            + "Content-Length: " + std::to_string(response.body.size()) + "\r\n\r\n" + response.body;
        for (size_t sent = 0; sent < text.size();) {
            auto count = ::write(client, text.data() + sent, text.size() - sent);
            if (count <= 0)
                break;
            sent += static_cast<size_t>(count);
        }
        ::close(client);
    }

    std::map<std::string, Response> m_pages;
    std::map<std::string, std::vector<std::string>> m_requests;
    std::mutex m_mutex;
    int m_socket { -1 };
    uint16_t m_port { 0 };
};

class Host {
public:
    // With a profile folder this is a normal browser, without one a test engine that keeps nothing.
    explicit Host(std::string const& profile)
    {
        solene_bridge_options options {};
        options.api_version = SOLENE_BRIDGE_API_VERSION;
        options.protocol_hash = solene_bridge_protocol_hash();
        options.mode = profile.empty() ? SOLENE_BRIDGE_MODE_SMOKE_TEST : SOLENE_BRIDGE_MODE_NORMAL;
        options.profile_directory = { profile.data(), profile.size() };
        check(solene_bridge_create(&options, &Host::on_event, this, &m_bridge) == SOLENE_STATUS_OK, "the bridge did not start");
    }

    void stop()
    {
        check(solene_bridge_shutdown(m_bridge) == SOLENE_STATUS_OK, "shutdown failed");
        solene_bridge_destroy(m_bridge);
    }

    template<typename Command>
    u64 post(Command command)
    {
        auto request_id = m_next_request++;
        check(send(m_bridge, request_id, std::move(command)) == SOLENE_STATUS_OK, "a command was refused");
        return request_id;
    }

    // The first event of this kind since the last mark() that fits. Fails when none comes.
    template<typename Event>
    Event expect(std::string const& what, std::function<bool(Event const&)> fits = [](auto const&) { return true; })
    {
        std::unique_lock lock(m_mutex);
        std::optional<Event> found;
        auto done = m_condition.wait_for(lock, 20s, [&] {
            for (auto i = m_mark; i < m_events.size(); ++i) {
                if (auto const* event = m_events[i].template get_pointer<Event>(); event && fits(*event)) {
                    found = *event;
                    return true;
                }
            }
            return false;
        });
        if (!done)
            fail("no event: " + what);
        return *found;
    }

    template<typename Event>
    size_t count()
    {
        std::lock_guard lock(m_mutex);
        size_t count = 0;
        for (auto i = m_mark; i < m_events.size(); ++i)
            count += m_events[i].template has<Event>();
        return count;
    }

    // Forgets the events up to here.
    void mark()
    {
        std::lock_guard lock(m_mutex);
        m_mark = m_events.size();
    }

    // Empty when the command worked, else the error.
    template<typename Command>
    std::optional<EngineError> run(Command command, u64* request_id = nullptr)
    {
        auto id = post(std::move(command));
        if (request_id)
            *request_id = id;
        auto reply = expect<events::Reply>("a reply", [&](auto const& reply) { return reply.request_id == id; });
        if (auto const* error = reply.reply.template get_pointer<EngineError>())
            return *error;
        return {};
    }

    template<typename Command>
    u64 run_ok(std::string const& what, Command command)
    {
        u64 request_id = 0;
        check(!run(std::move(command), &request_id).has_value(), what + " failed");
        return request_id;
    }

    template<typename Command>
    void run_invalid(std::string const& what, Command command)
    {
        auto error = run(std::move(command));
        check(error.has_value() && error->value.template has<EngineError::InvalidRequest>(), what + " was not refused as invalid");
    }

    // Whether it worked; on a stock engine it must be refused as unsupported.
    template<typename Command>
    bool run_patched(std::string const& what, Command command, u64* request_id = nullptr)
    {
        auto error = run(std::move(command), request_id);
        if (PATCHED) {
            check(!error.has_value(), what + " failed");
            return true;
        }
        check(error.has_value() && error->value.template has<EngineError::Unsupported>(), what + " did not say that it is unsupported");
        return false;
    }

    u64 open(std::string const& url)
    {
        auto id = post(commands::CreateView { .options = { .url = text(url), .viewport = { 800, 600, 1.0f } } });
        auto reply = expect<events::Reply>("a new view", [&](auto const& reply) { return reply.request_id == id; });
        check(reply.reply.template has<EngineReply>(), "no view for " + url);
        auto view_id = reply.reply.template get<EngineReply>().value.template get<EngineReply::ViewCreated>().view_id;
        loaded(view_id, url);
        run_ok("focus", commands::SetFocus { .view_id = view_id, .focused = true });
        return view_id;
    }

    void go(u64 view_id, std::string const& url)
    {
        mark();
        run_ok("navigate", commands::Navigate { .view_id = view_id, .url = text(url) });
        loaded(view_id, url);
    }

    void loaded(u64 view_id, std::string const& url)
    {
        expect<events::LoadFinished>("load of " + url, [&](auto const& event) { return event.view_id == view_id && to_std(event.url) == url; });
    }

    void title(u64 view_id, std::string const& title)
    {
        expect<events::TitleChanged>("title '" + title + "'", [&](auto const& event) { return event.view_id == view_id && to_std(event.title) == title; });
    }

    void move(u64 view_id, float x, float y) { mouse(view_id, protocol::MouseEventType::Move, x, y, false); }

    void click(u64 view_id, float x, float y)
    {
        move(view_id, x, y);
        mouse(view_id, protocol::MouseEventType::Down, x, y, true);
        mouse(view_id, protocol::MouseEventType::Up, x, y, false);
    }

private:
    void mouse(u64 view_id, protocol::MouseEventType type, float x, float y, bool pressed)
    {
        protocol::MouseInput event { .event_type = type, .x = x, .y = y };
        if (type != protocol::MouseEventType::Move) {
            event.button = protocol::MouseButton::Primary;
            event.click_count = 1;
        }
        if (pressed)
            event.buttons.bits = protocol::MouseButtons::PRIMARY;
        run_ok("mouse input", commands::MouseInput { .view_id = view_id, .event = event });
    }

public:
    // Frames are not kept, only that there was one.
    void expect_picture(u64 view_id)
    {
        std::unique_lock lock(m_mutex);
        check(m_condition.wait_for(lock, std::chrono::seconds(20), [&] { return m_painted.contains(view_id); }), "no picture of a view");
    }

private:
    static void on_event(void* user_data, uint8_t const* message, size_t length, int const*, size_t, void const*, size_t)
    {
        auto& self = *static_cast<Host*>(user_data);
        auto decoded = protocol::decode_event({ message, length });
        check(!decoded.is_error(), "an event does not decode");
        auto event = decoded.release_value();
        if (auto const* frame = event.get_pointer<events::FrameReady>()) {
            solene_bridge_release_frame(self.m_bridge, frame->view_id, frame->frame_id);
            {
                std::lock_guard lock(self.m_mutex);
                self.m_painted.insert(frame->view_id);
            }
            self.m_condition.notify_all();
            return;
        }
        {
            std::lock_guard lock(self.m_mutex);
            self.m_events.push_back(std::move(event));
        }
        self.m_condition.notify_all();
    }

    solene_bridge* m_bridge { nullptr };
    std::atomic<u64> m_next_request { 1 };
    std::mutex m_mutex;
    std::condition_variable m_condition;
    std::vector<protocol::Event> m_events;
    size_t m_mark { 0 };
    std::set<u64> m_painted;
};

// A port that takes connections and says something that is no TLS, or that takes none at all.
class DeadPort {
public:
    explicit DeadPort(bool answers)
        : m_socket(socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0))
    {
        sockaddr_in address {};
        address.sin_family = AF_INET;
        address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        socklen_t size = sizeof(address);
        check(bind(m_socket, reinterpret_cast<sockaddr*>(&address), size) == 0, "no free port");
        check(getsockname(m_socket, reinterpret_cast<sockaddr*>(&address), &size) == 0, "no port number");
        m_address = "127.0.0.1:" + std::to_string(ntohs(address.sin_port)) + "/";
        if (!answers)
            return;
        check(listen(m_socket, 8) == 0, "can't listen");
        m_thread = std::thread([fd = m_socket] {
            for (int client; (client = accept(fd, nullptr, nullptr)) >= 0; close(client))
                (void)!write(client, "no TLS here\n", 12);
        });
    }

    ~DeadPort()
    {
        shutdown(m_socket, SHUT_RDWR);
        if (m_thread.joinable())
            m_thread.join();
        close(m_socket);
    }

    std::string const& address() const { return m_address; }

private:
    int m_socket { -1 };
    std::string m_address;
    std::thread m_thread;
};

std::string read_file(std::string const& path);

// Everything that only a patched engine can do.
void check_patched_engine(Host&, Server&, std::string const& directory);
void check_extensions(Host&, Server&, std::string const& directory);

}
