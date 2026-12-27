#ifndef _GNU_SOURCE
#    define _GNU_SOURCE
#endif
#include "solene_bridge.h"

#include <AK/ByteBuffer.h>
#include <AK/NonnullRefPtr.h>
#include <LibGfx/Bitmap.h>
#include <LibGfx/Color.h>
#include <LibGfx/ImageFormats/PNGWriter.h>
#include <LibGfx/Size.h>

#include <arpa/inet.h>
#include <dirent.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <signal.h>
#include <sys/socket.h>
#include <unistd.h>

#include <algorithm>
#include <atomic>
#include <cerrno>
#include <chrono>
#include <cstdlib>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <iostream>
#include <map>
#include <mutex>
#include <optional>
#include <set>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

namespace {

using namespace std::chrono_literals;

struct ReplyInfo {
    solene_status status { SOLENE_STATUS_BACKEND_ERROR };
    solene_view_id view_id { 0 };
    solene_view_id created_view_id { 0 };
    std::string message;
};

struct FrameCopy {
    solene_frame_id frame_id { 0 };
    uint32_t width { 0 };
    uint32_t height { 0 };
    uint32_t stride { 0 };
    int32_t format { 0 };
    std::vector<uint8_t> pixels;
};

struct ViewState {
    solene_view_id id { 0 };
    bool closed { false };
    bool loading { false };
    bool loaded { false };
    bool load_failed { false };
    bool started { false };
    bool crashed { false };
    bool history_seen { false };
    bool can_go_back { false };
    bool can_go_forward { false };
    std::string started_url;
    std::string current_url;
    std::string finished_url;
    std::string title;
    std::string failure;
    std::string crash_reason;
    size_t progress_events { 0 };
    size_t frame_count { 0 };
    size_t frame_count_at_load_finish { 0 };
    FrameCopy latest_frame;
};

struct PopupRequest {
    solene_popup_id popup_id { 0 };
    solene_view_id opener { 0 };
    std::string url;
};

struct TestState {
    std::mutex mutex;
    std::condition_variable condition;
    std::map<solene_request_id, ReplyInfo> replies;
    std::map<solene_view_id, ViewState> views;
    std::vector<PopupRequest> popups;
    std::vector<std::string> titles;
    std::vector<std::string> finished_urls;
};

std::string copy_str(solene_str value)
{
    if (!value.data || value.len == 0)
        return {};
    return std::string(value.data, value.len);
}

void event_callback(void* user_data, solene_event const* event)
{
    auto& state = *static_cast<TestState*>(user_data);
    {
        std::lock_guard lock(state.mutex);
        switch (event->type) {
        case SOLENE_EVENT_REPLY: {
            auto const& reply = event->u.reply;
            ReplyInfo info;
            info.status = reply.status;
            info.view_id = reply.view_id;
            info.created_view_id = reply.created_view_id;
            info.message = copy_str(reply.message);
            state.replies[reply.request_id] = std::move(info);
            if (reply.created_view_id != 0) {
                auto& view = state.views[reply.created_view_id];
                view.id = reply.created_view_id;
            }
            break;
        }
        case SOLENE_EVENT_LOAD_STARTED: {
            auto const& payload = event->u.load_started;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.started = true;
            view.loading = true;
            view.started_url = copy_str(payload.url);
            view.current_url = view.started_url;
            break;
        }
        case SOLENE_EVENT_URL_CHANGED: {
            auto const& payload = event->u.url_changed;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.current_url = copy_str(payload.url);
            break;
        }
        case SOLENE_EVENT_TITLE_CHANGED: {
            auto const& payload = event->u.title_changed;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.title = copy_str(payload.title);
            state.titles.push_back(view.title);
            break;
        }
        case SOLENE_EVENT_HISTORY_CHANGED: {
            auto const& payload = event->u.history_changed;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.history_seen = true;
            view.can_go_back = payload.can_go_back != 0;
            view.can_go_forward = payload.can_go_forward != 0;
            break;
        }
        case SOLENE_EVENT_LOAD_PROGRESS: {
            auto const& payload = event->u.load_progress;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            ++view.progress_events;
            break;
        }
        case SOLENE_EVENT_LOAD_FINISHED: {
            auto const& payload = event->u.load_finished;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.loading = false;
            view.loaded = true;
            view.finished_url = copy_str(payload.url);
            view.frame_count_at_load_finish = view.frame_count;
            state.finished_urls.push_back(view.finished_url);
            break;
        }
        case SOLENE_EVENT_LOAD_FAILED: {
            auto const& payload = event->u.load_failed;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.loading = false;
            view.load_failed = true;
            view.finished_url = copy_str(payload.url);
            view.failure = copy_str(payload.message);
            break;
        }
        case SOLENE_EVENT_FRAME_READY: {
            auto const& payload = event->u.frame_ready;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            ++view.frame_count;
            if (payload.frame_kind != SOLENE_FRAME_KIND_CPU)
                break;
            auto const& cpu = payload.frame.cpu;
            FrameCopy frame;
            frame.frame_id = payload.frame_id;
            frame.width = cpu.width;
            frame.height = cpu.height;
            frame.stride = cpu.stride;
            frame.format = cpu.pixel_format;
            if (cpu.pixels && cpu.pixels_len > 0)
                frame.pixels.assign(cpu.pixels, cpu.pixels + cpu.pixels_len);
            view.latest_frame = std::move(frame);
            break;
        }
        case SOLENE_EVENT_CRASHED: {
            auto const& payload = event->u.crashed;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.crashed = true;
            view.crash_reason = copy_str(payload.reason);
            break;
        }
        case SOLENE_EVENT_POPUP_REQUESTED: {
            auto const& payload = event->u.popup_requested;
            state.popups.push_back({ payload.popup_id, payload.opener, copy_str(payload.url) });
            break;
        }
        case SOLENE_EVENT_VIEW_CLOSED: {
            auto const& payload = event->u.view_closed;
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.closed = true;
            view.loading = false;
            break;
        }
        default:
            break;
        }
    }
    state.condition.notify_all();
}

solene_request_id next_request_id()
{
    static solene_request_id next = 1;
    return next++;
}

bool fail(std::string const& message)
{
    std::cerr << "FAIL: " << message << '\n';
    return false;
}

bool wait_reply(TestState& state, solene_request_id request_id, ReplyInfo& reply, std::chrono::milliseconds timeout = 30000ms)
{
    std::unique_lock lock(state.mutex);
    bool found = state.condition.wait_for(lock, timeout, [&] {
        return state.replies.contains(request_id);
    });
    if (!found)
        return false;
    reply = state.replies[request_id];
    return true;
}

template<typename Predicate>
bool wait_view(TestState& state, solene_view_id view_id, Predicate predicate, std::chrono::milliseconds timeout)
{
    std::unique_lock lock(state.mutex);
    return state.condition.wait_for(lock, timeout, [&] {
        auto it = state.views.find(view_id);
        return it != state.views.end() && predicate(it->second);
    });
}

bool wait_popup_count(TestState& state, size_t count, std::chrono::milliseconds timeout)
{
    std::unique_lock lock(state.mutex);
    return state.condition.wait_for(lock, timeout, [&] {
        return state.popups.size() >= count;
    });
}

size_t popup_count(TestState& state)
{
    std::lock_guard lock(state.mutex);
    return state.popups.size();
}

std::optional<PopupRequest> popup_at(TestState& state, size_t index)
{
    std::lock_guard lock(state.mutex);
    if (index >= state.popups.size())
        return {};
    return state.popups[index];
}

std::string describe_view(TestState& state, solene_view_id view_id)
{
    std::lock_guard lock(state.mutex);
    auto it = state.views.find(view_id);
    if (it == state.views.end())
        return "view " + std::to_string(view_id) + ": no events";
    auto const& view = it->second;
    std::string text = "view " + std::to_string(view_id) + ":";
    text += " started=" + std::to_string(view.started);
    text += " loaded=" + std::to_string(view.loaded);
    text += " load_failed=" + std::to_string(view.load_failed);
    text += " closed=" + std::to_string(view.closed);
    text += " crashed=" + std::to_string(view.crashed);
    text += " frames=" + std::to_string(view.frame_count);
    text += " loading=" + std::to_string(view.loading);
    if (!view.started_url.empty())
        text += " started_url=" + view.started_url;
    if (!view.current_url.empty())
        text += " current_url=" + view.current_url;
    if (!view.finished_url.empty())
        text += " finished_url=" + view.finished_url;
    if (!view.title.empty())
        text += " title=" + view.title;
    if (!view.failure.empty())
        text += " failure=" + view.failure;
    if (view.latest_frame.width != 0)
        text += " frame=" + std::to_string(view.latest_frame.width) + "x" + std::to_string(view.latest_frame.height);
    return text;
}

std::string reply_text(ReplyInfo const& reply)
{
    std::string text = "status=" + std::to_string(reply.status);
    text += " view_id=" + std::to_string(reply.view_id);
    text += " created_view_id=" + std::to_string(reply.created_view_id);
    if (!reply.message.empty())
        text += " message=" + reply.message;
    return text;
}

bool expect_reply(TestState& state, solene_request_id request_id, solene_status expected_status,
    solene_view_id expected_view_id, ReplyInfo& reply, std::string const& label)
{
    if (!wait_reply(state, request_id, reply)) {
        fail(label + ": timed out waiting for reply " + std::to_string(request_id));
        return false;
    }
    if (reply.status != expected_status) {
        fail(label + ": expected " + std::to_string(expected_status) + ", got " + reply_text(reply));
        return false;
    }
    if (expected_view_id != 0 && reply.view_id != expected_view_id) {
        fail(label + ": expected view " + std::to_string(expected_view_id) + ", got " + reply_text(reply));
        return false;
    }
    return true;
}

bool state_contains(TestState& state, std::vector<std::string> TestState::*field, std::string const& needle)
{
    std::lock_guard lock(state.mutex);
    for (auto const& value : state.*field) {
        if (value.find(needle) != std::string::npos)
            return true;
    }
    return false;
}

bool save_frame_png(FrameCopy const& frame, std::string const& path, std::string& error)
{
    if (frame.width == 0 || frame.height == 0) {
        error = "empty frame";
        return false;
    }
    if (frame.stride < frame.width * 4) {
        error = "stride smaller than row bytes";
        return false;
    }
    if (frame.pixels.size() < static_cast<size_t>(frame.stride) * frame.height) {
        error = "frame pixel buffer too small";
        return false;
    }
    if (frame.format != SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED && frame.format != SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED) {
        error = "unsupported pixel format " + std::to_string(frame.format);
        return false;
    }

    auto format = frame.format == SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED
        ? Gfx::BitmapFormat::BGRA8888
        : Gfx::BitmapFormat::RGBA8888;
    auto bitmap_or_error = Gfx::Bitmap::create(format, Gfx::AlphaType::Premultiplied, Gfx::IntSize { static_cast<int>(frame.width), static_cast<int>(frame.height) });
    if (bitmap_or_error.is_error()) {
        error = "failed to allocate bitmap";
        return false;
    }
    auto bitmap = bitmap_or_error.release_value();

    size_t row_bytes = static_cast<size_t>(frame.width) * 4;
    for (uint32_t y = 0; y < frame.height; ++y) {
        std::memcpy(bitmap->scanline_u8(static_cast<int>(y)),
            frame.pixels.data() + static_cast<size_t>(y) * frame.stride, row_bytes);
    }

    // Reject an all-one-color frame: the page should have painted something after loading.
    std::set<uint32_t> distinct;
    for (uint32_t y = 0; y < frame.height && distinct.size() < 2; y += 8) {
        for (uint32_t x = 0; x < frame.width && distinct.size() < 2; x += 8) {
            auto const* row = frame.pixels.data() + static_cast<size_t>(y) * frame.stride;
            uint32_t pixel = 0;
            std::memcpy(&pixel, row + static_cast<size_t>(x) * 4, sizeof(pixel));
            distinct.insert(pixel);
        }
    }
    if (distinct.size() < 2) {
        error = "frame has a single flat color";
        return false;
    }

    auto encoded_or_error = Gfx::PNGWriter::encode(*bitmap);
    if (encoded_or_error.is_error()) {
        error = "PNGWriter::encode failed";
        return false;
    }
    auto encoded = encoded_or_error.release_value();
    if (encoded.size() < 33) {
        error = "encoded PNG is too small";
        return false;
    }
    static constexpr uint8_t png_magic[8] { 0x89, 'P', 'N', 'G', 0x0d, 0x0a, 0x1a, 0x0a };
    if (std::memcmp(encoded.data(), png_magic, sizeof(png_magic)) != 0) {
        error = "encoded data is not a PNG";
        return false;
    }
    auto read_u32_be = [](uint8_t const* bytes) {
        return (static_cast<uint32_t>(bytes[0]) << 24) | (static_cast<uint32_t>(bytes[1]) << 16)
            | (static_cast<uint32_t>(bytes[2]) << 8) | static_cast<uint32_t>(bytes[3]);
    };
    uint32_t png_width = read_u32_be(encoded.data() + 16);
    uint32_t png_height = read_u32_be(encoded.data() + 20);
    if (png_width != frame.width || png_height != frame.height) {
        error = "PNG dimensions do not match frame";
        return false;
    }

    std::ofstream file { path, std::ios::binary | std::ios::trunc };
    if (!file) {
        error = "failed to open output file";
        return false;
    }
    file.write(reinterpret_cast<char const*>(encoded.data()), static_cast<std::streamsize>(encoded.size()));
    if (!file) {
        error = "failed to write output file";
        return false;
    }
    return true;
}

class LocalHttpServer {
public:
    LocalHttpServer()
    {
        m_listen_fd = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (m_listen_fd < 0)
            return;
        int enable = 1;
        ::setsockopt(m_listen_fd, SOL_SOCKET, SO_REUSEADDR, &enable, sizeof(enable));
        sockaddr_in address {};
        address.sin_family = AF_INET;
        address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        address.sin_port = 0;
        if (::bind(m_listen_fd, reinterpret_cast<sockaddr const*>(&address), sizeof(address)) < 0) {
            ::close(m_listen_fd);
            m_listen_fd = -1;
            return;
        }
        socklen_t length = sizeof(address);
        if (::getsockname(m_listen_fd, reinterpret_cast<sockaddr*>(&address), &length) < 0) {
            ::close(m_listen_fd);
            m_listen_fd = -1;
            return;
        }
        m_port = ntohs(address.sin_port);
        if (::listen(m_listen_fd, 16) < 0) {
            ::close(m_listen_fd);
            m_listen_fd = -1;
            return;
        }
        m_accept_thread = std::thread([this] { accept_loop(); });
    }

    ~LocalHttpServer()
    {
        stop();
    }

    bool is_running() const { return m_listen_fd >= 0; }
    uint16_t port() const { return m_port; }
    std::string url(std::string const& path) const { return "http://127.0.0.1:" + std::to_string(m_port) + path; }

    void stop()
    {
        m_stop.store(true);
        if (m_accept_thread.joinable())
            m_accept_thread.join();
        {
            std::lock_guard lock(m_client_mutex);
            for (int fd : m_client_fds)
                ::shutdown(fd, SHUT_RDWR);
        }
        for (auto& worker : m_workers)
            worker.join();
        m_workers.clear();
        if (m_listen_fd >= 0) {
            ::close(m_listen_fd);
            m_listen_fd = -1;
        }
    }

private:
    void accept_loop()
    {
        while (!m_stop.load()) {
            pollfd descriptor { m_listen_fd, POLLIN, 0 };
            int result = ::poll(&descriptor, 1, 50);
            if (result <= 0)
                continue;
            int client_fd = ::accept4(m_listen_fd, nullptr, nullptr, SOCK_CLOEXEC);
            if (client_fd < 0)
                continue;
            {
                std::lock_guard lock(m_client_mutex);
                m_client_fds.push_back(client_fd);
            }
            m_workers.emplace_back([this, client_fd] {
                handle_client(client_fd);
                {
                    std::lock_guard lock(m_client_mutex);
                    m_client_fds.erase(std::remove(m_client_fds.begin(), m_client_fds.end(), client_fd), m_client_fds.end());
                }
                ::close(client_fd);
            });
        }
    }

    static bool send_all(int fd, std::string const& data)
    {
        size_t sent = 0;
        while (sent < data.size()) {
            ssize_t result = ::send(fd, data.data() + sent, data.size() - sent, MSG_NOSIGNAL);
            if (result > 0) {
                sent += static_cast<size_t>(result);
                continue;
            }
            if (result < 0 && errno == EINTR)
                continue;
            return false;
        }
        return true;
    }

    bool send_html(int client_fd, std::string const& html)
    {
        std::string response = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: "
            + std::to_string(html.size()) + "\r\nConnection: close\r\n\r\n" + html;
        return send_all(client_fd, response);
    }

    bool serve_chunked(int client_fd, std::string const& first_chunk, std::string const& repeating_chunk)
    {
        if (!send_all(client_fd, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"))
            return false;
        bool first = true;
        while (!m_stop.load()) {
            std::string const& chunk = first ? first_chunk : repeating_chunk;
            first = false;
            char header[32];
            int header_length = std::snprintf(header, sizeof(header), "%zx\r\n", chunk.size());
            if (!send_all(client_fd, std::string(header, static_cast<size_t>(header_length))))
                return false;
            if (!send_all(client_fd, chunk))
                return false;
            if (!send_all(client_fd, "\r\n"))
                return false;
            std::this_thread::sleep_for(50ms);
        }
        return false;
    }

    void handle_client(int client_fd)
    {
        std::string request;
        char buffer[1024];
        while (request.find("\r\n\r\n") == std::string::npos && !m_stop.load()) {
            ssize_t bytes_read = ::recv(client_fd, buffer, sizeof(buffer), 0);
            if (bytes_read > 0) {
                request.append(buffer, static_cast<size_t>(bytes_read));
                continue;
            }
            if (bytes_read < 0 && errno == EINTR)
                continue;
            return;
        }

        std::string path;
        if (auto line_end = request.find("\r\n"); line_end != std::string::npos) {
            std::string line = request.substr(0, line_end);
            auto first_space = line.find(' ');
            if (first_space != std::string::npos) {
                auto second_space = line.find(' ', first_space + 1);
                if (second_space != std::string::npos)
                    path = line.substr(first_space + 1, second_space - first_space - 1);
            }
        }
        if (auto query = path.find('?'); query != std::string::npos)
            path.resize(query);

        if (path == "/fail") {
            // Close without a response so the navigation produces the SDK error page.
            return;
        }
        if (path == "/slow") {
            (void)serve_chunked(client_fd, "<title>Slow Page</title><p>still loading</p>\n", "<p>more</p>\n");
            return;
        }
        if (path == "/popup-slow") {
            (void)serve_chunked(client_fd, "<title>Popup Slow</title><p>still loading</p>\n", "<p>more</p>\n");
            return;
        }
        if (path == "/popup-page.html") {
            (void)send_html(client_fd, "<!DOCTYPE html><title>Popup Page</title><p>popup content</p>");
            return;
        }
        if (path == "/opener-loaded.html") {
            (void)send_html(client_fd, "<!DOCTYPE html><title>Popup Opener Loaded</title><script>window.open('/popup-page.html');</script>");
            return;
        }
        if (path == "/opener-slow.html") {
            (void)send_html(client_fd, "<!DOCTYPE html><title>Popup Opener Slow</title><script>window.open('/popup-slow');</script>");
            return;
        }

        (void)send_html(client_fd, "<!DOCTYPE html><title>Not Found</title><p>not found</p>");
    }

    int m_listen_fd { -1 };
    uint16_t m_port { 0 };
    std::atomic<bool> m_stop { false };
    std::thread m_accept_thread;
    std::mutex m_client_mutex;
    std::vector<int> m_client_fds;
    std::vector<std::thread> m_workers;
};

struct PageSpec {
    char const* url;
    char const* png_name;
    char const* expected_host;
    uint32_t width;
    uint32_t height;
};

bool create_view_and_wait(solene_bridge* bridge, TestState& state, std::string const& url,
    uint32_t width, uint32_t height, solene_view_id& out_view_id)
{
    auto request_id = next_request_id();
    solene_str url_str { url.data(), url.size() };
    auto status = solene_bridge_create_view(bridge, request_id, url_str, width, height, 1.0f, 0, 0);
    if (status != SOLENE_STATUS_OK)
        return fail("create view for " + url + ": command returned " + std::to_string(status));
    ReplyInfo reply;
    if (!expect_reply(state, request_id, SOLENE_STATUS_OK, 0, reply, "create view for " + url))
        return false;
    if (reply.created_view_id == 0)
        return fail("create view for " + url + ": missing view id");
    out_view_id = reply.created_view_id;
    std::cout << "created view " << out_view_id << " for " << url << '\n';
    return true;
}

bool close_view_and_wait(solene_bridge* bridge, TestState& state, solene_view_id view_id, std::string const& label)
{
    auto request_id = next_request_id();
    auto status = solene_bridge_close_view(bridge, request_id, view_id);
    if (status != SOLENE_STATUS_OK)
        return fail(label + ": command returned " + std::to_string(status));
    ReplyInfo reply;
    if (!expect_reply(state, request_id, SOLENE_STATUS_OK, view_id, reply, label))
        return false;
    if (!wait_view(state, view_id, [](ViewState const& view) { return view.closed; }, 10s))
        return fail(label + ": no ViewClosed event: " + describe_view(state, view_id));
    return true;
}

bool run_tests(solene_bridge* bridge, TestState& state, std::string const& output_dir)
{
    // Unknown view, unknown popup and unknown frame failures are delivered as error replies.
    {
        auto request_id = next_request_id();
        auto status = solene_bridge_close_view(bridge, request_id, 999999);
        if (status != SOLENE_STATUS_OK)
            return fail("close unknown view: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_VIEW, 999999, reply, "close unknown view"))
            return false;
    }
    {
        auto request_id = next_request_id();
        auto status = solene_bridge_answer_popup(bridge, request_id, 999999, 1);
        if (status != SOLENE_STATUS_OK)
            return fail("answer unknown popup: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_REQUEST, 0, reply, "answer unknown popup"))
            return false;
    }
    {
        auto request_id = next_request_id();
        auto status = solene_bridge_release_frame(bridge, request_id, 999999, 1234);
        if (status != SOLENE_STATUS_OK)
            return fail("release frame for unknown view: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_VIEW, 999999, reply, "release frame for unknown view"))
            return false;
    }

    constexpr PageSpec pages[] {
        { "https://example.com", "example-com.png", "example.com", 800, 600 },
        { "https://wikipedia.org", "wikipedia-org.png", "wikipedia.org", 1024, 768 },
        { "https://github.com", "github-com.png", "github.com", 1200, 800 },
    };

    std::vector<solene_view_id> page_views;
    for (auto const& page : pages) {
        solene_view_id view_id = 0;
        if (!create_view_and_wait(bridge, state, page.url, page.width, page.height, view_id))
            return false;
        page_views.push_back(view_id);
    }

    for (size_t i = 0; i < page_views.size(); ++i) {
        auto view_id = page_views[i];
        if (!wait_view(state, view_id, [](ViewState const& view) {
            return view.loaded || view.load_failed || view.crashed || view.closed;
        }, 90s)) {
            return fail("timed out loading " + std::string(pages[i].url) + ": " + describe_view(state, view_id));
        }
        {
            bool view_failed = false;
            {
                std::lock_guard lock(state.mutex);
                auto const& view = state.views.at(view_id);
                view_failed = view.load_failed || view.crashed || view.closed;
            }
            if (view_failed)
                return fail("failed loading " + std::string(pages[i].url) + ": " + describe_view(state, view_id));
        }
        if (!wait_view(state, view_id, [](ViewState const& view) {
            return view.frame_count > 0;
        }, 60s)) {
            return fail("timed out waiting for CPU frame for " + std::string(pages[i].url) + ": " + describe_view(state, view_id));
        }
        // Prefer a frame painted after the load finished, but accept the latest one if no further paint comes.
        (void)wait_view(state, view_id, [](ViewState const& view) {
            return view.frame_count > view.frame_count_at_load_finish;
        }, 3s);
    }

    for (size_t i = 0; i < page_views.size(); ++i) {
        auto view_id = page_views[i];
        FrameCopy frame;
        std::string actual_url;
        std::string final_title;
        {
            bool view_failed = false;
            {
                std::lock_guard lock(state.mutex);
                auto const& view = state.views.at(view_id);
                view_failed = view.load_failed || view.crashed || view.closed;
                frame = view.latest_frame;
                actual_url = view.finished_url;
                final_title = view.title;
            }
            if (view_failed)
                return fail("view failed before saving PNG: " + describe_view(state, view_id));
        }
        std::cout << "loaded " << pages[i].url << " -> " << actual_url;
        if (!final_title.empty())
            std::cout << " (title: " << final_title << ')';
        std::cout << '\n';
        if (actual_url.empty())
            return fail("no LoadFinished URL for " + std::string(pages[i].url));
        if (actual_url.find(pages[i].expected_host) == std::string::npos)
            return fail("unexpected final URL for " + std::string(pages[i].url) + ": " + actual_url);
        if (frame.width != pages[i].width || frame.height != pages[i].height)
            return fail("unexpected frame size for " + std::string(pages[i].url) + ": "
                + std::to_string(frame.width) + "x" + std::to_string(frame.height));

        auto path = output_dir + "/" + pages[i].png_name;
        std::string error;
        if (!save_frame_png(frame, path, error))
            return fail("save PNG for " + std::string(pages[i].url) + ": " + error);
        std::cout << "saved " << path << " (" << frame.width << "x" << frame.height << ")\n";
    }

    // ReleaseFrame for a known frame succeeds, repeating it or using an unknown frame fails.
    {
        FrameCopy frame;
        {
            std::lock_guard lock(state.mutex);
            frame = state.views.at(page_views[0]).latest_frame;
        }
        auto request_id = next_request_id();
        auto status = solene_bridge_release_frame(bridge, request_id, page_views[0], frame.frame_id);
        if (status != SOLENE_STATUS_OK)
            return fail("release frame: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, page_views[0], reply, "release frame"))
            return false;

        request_id = next_request_id();
        status = solene_bridge_release_frame(bridge, request_id, page_views[0], frame.frame_id);
        if (status != SOLENE_STATUS_OK)
            return fail("release same frame twice: command returned " + std::to_string(status));
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_REQUEST, page_views[0], reply, "release same frame twice"))
            return false;
    }

    // Resize the Wikipedia view and wait for a frame at the new size.
    {
        auto view_id = page_views[1];
        size_t old_frame_count = 0;
        {
            std::lock_guard lock(state.mutex);
            old_frame_count = state.views.at(view_id).frame_count;
        }
        auto request_id = next_request_id();
        auto status = solene_bridge_resize(bridge, request_id, view_id, 900, 700, 1.0f);
        if (status != SOLENE_STATUS_OK)
            return fail("resize view: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, view_id, reply, "resize view"))
            return false;

        if (!wait_view(state, view_id, [old_frame_count](ViewState const& view) {
            return view.frame_count > old_frame_count
                && view.latest_frame.width == 900 && view.latest_frame.height == 700;
        }, 30s)) {
            return fail("timed out waiting for resized frame: " + describe_view(state, view_id));
        }

        FrameCopy frame;
        {
            std::lock_guard lock(state.mutex);
            frame = state.views.at(view_id).latest_frame;
        }
        auto path = output_dir + "/wikipedia-org-resized.png";
        std::string error;
        if (!save_frame_png(frame, path, error))
            return fail("save resized PNG: " + error);
        std::cout << "saved " << path << " (" << frame.width << "x" << frame.height << ")\n";

        request_id = next_request_id();
        status = solene_bridge_release_frame(bridge, request_id, view_id, frame.frame_id);
        if (status != SOLENE_STATUS_OK)
            return fail("release resized frame: command returned " + std::to_string(status));
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, view_id, reply, "release resized frame"))
            return false;

        request_id = next_request_id();
        status = solene_bridge_release_frame(bridge, request_id, view_id, 0xdeadbeef);
        if (status != SOLENE_STATUS_OK)
            return fail("release unknown frame: command returned " + std::to_string(status));
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_REQUEST, view_id, reply, "release unknown frame"))
            return false;
    }

    LocalHttpServer server;
    if (!server.is_running())
        return fail("failed to start local HTTP server");

    // Close a view while it is still loading a slow page.
    {
        auto slow_url = server.url("/slow");
        auto request_id = next_request_id();
        solene_str url_str { slow_url.data(), slow_url.size() };
        auto status = solene_bridge_create_view(bridge, request_id, url_str, 800, 600, 1.0f, 0, 0);
        if (status != SOLENE_STATUS_OK)
            return fail("create slow view: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, 0, reply, "create slow view"))
            return false;
        auto slow_view_id = reply.created_view_id;

        if (!wait_view(state, slow_view_id, [&slow_url](ViewState const& view) {
            return view.started || view.current_url == slow_url;
        }, 20s)) {
            return fail("timed out starting slow page: " + describe_view(state, slow_view_id));
        }
        std::this_thread::sleep_for(250ms);
        {
            bool loaded_early = false;
            {
                std::lock_guard lock(state.mutex);
                loaded_early = state.views.at(slow_view_id).loaded;
            }
            if (loaded_early)
                return fail("slow page finished loading before close: " + describe_view(state, slow_view_id));
        }

        if (!close_view_and_wait(bridge, state, slow_view_id, "close loading view"))
            return false;
        std::cout << "closed view " << slow_view_id << " while loading " << slow_url << '\n';

        // The engine must still be responsive: resize the first view and wait for its reply.
        request_id = next_request_id();
        status = solene_bridge_resize(bridge, request_id, page_views[0], 820, 620, 1.0f);
        if (status != SOLENE_STATUS_OK)
            return fail("resize after close: command returned " + std::to_string(status));
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, page_views[0], reply, "resize after close"))
            return false;
    }

    // A failed navigation reports LoadFailed with the SDK error page message.
    {
        auto fail_url = server.url("/fail");
        solene_view_id fail_view_id = 0;
        if (!create_view_and_wait(bridge, state, fail_url, 800, 600, fail_view_id))
            return false;
        if (!wait_view(state, fail_view_id, [](ViewState const& view) {
            return view.load_failed || view.loaded || view.crashed || view.closed;
        }, 30s)) {
            return fail("timed out waiting for LoadFailed: " + describe_view(state, fail_view_id));
        }
        {
            std::string failure;
            bool load_failed = false;
            bool crashed = false;
            {
                std::lock_guard lock(state.mutex);
                auto const& view = state.views.at(fail_view_id);
                load_failed = view.load_failed;
                crashed = view.crashed;
                failure = view.failure;
            }
            if (!load_failed || failure.empty() || crashed)
                return fail("unreachable URL did not report LoadFailed: " + describe_view(state, fail_view_id));
        }
        if (!close_view_and_wait(bridge, state, fail_view_id, "close failed page view"))
            return false;
    }

    // Rejecting a popup drops it without exposing events for the suppressed view.
    {
        size_t before = popup_count(state);
        solene_view_id opener_id = 0;
        if (!create_view_and_wait(bridge, state, server.url("/opener-loaded.html"), 800, 600, opener_id))
            return false;
        if (!wait_popup_count(state, before + 1, 15s))
            return fail("timed out waiting for popup request (reject test): " + describe_view(state, opener_id));
        auto popup = popup_at(state, before);
        if (!popup.has_value())
            return fail("missing popup request (reject test)");
        if (popup->opener != opener_id)
            return fail("popup opener mismatch: expected " + std::to_string(opener_id) + ", got " + std::to_string(popup->opener));

        auto request_id = next_request_id();
        auto status = solene_bridge_answer_popup(bridge, request_id, popup->popup_id, 0);
        if (status != SOLENE_STATUS_OK)
            return fail("reject popup: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, 0, reply, "reject popup"))
            return false;
        if (reply.created_view_id != 0)
            return fail("reject popup unexpectedly created a view");

        // The pending popup is gone.
        request_id = next_request_id();
        status = solene_bridge_answer_popup(bridge, request_id, popup->popup_id, 1);
        if (status != SOLENE_STATUS_OK)
            return fail("answer rejected popup: command returned " + std::to_string(status));
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_REQUEST, 0, reply, "answer rejected popup"))
            return false;

        std::this_thread::sleep_for(200ms);
        if (state_contains(state, &TestState::titles, "Popup Page"))
            return fail("rejected popup leaked a TitleChanged event");
        if (state_contains(state, &TestState::finished_urls, "/popup-page.html"))
            return fail("rejected popup leaked a LoadFinished event");
        if (!close_view_and_wait(bridge, state, opener_id, "close popup opener (reject)"))
            return false;
    }

    // Accepting a popup that finished loading replays its current URL/title/load state.
    {
        size_t before = popup_count(state);
        solene_view_id opener_id = 0;
        if (!create_view_and_wait(bridge, state, server.url("/opener-loaded.html"), 800, 600, opener_id))
            return false;
        if (!wait_popup_count(state, before + 1, 15s))
            return fail("timed out waiting for popup request (loaded accept test): " + describe_view(state, opener_id));
        auto popup = popup_at(state, before);
        if (!popup.has_value())
            return fail("missing popup request (loaded accept test)");

        // Let the suppressed popup finish loading before answering.
        std::this_thread::sleep_for(700ms);

        auto request_id = next_request_id();
        auto status = solene_bridge_answer_popup(bridge, request_id, popup->popup_id, 1);
        if (status != SOLENE_STATUS_OK)
            return fail("accept loaded popup: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, 0, reply, "accept loaded popup"))
            return false;
        auto popup_view_id = reply.created_view_id;
        if (popup_view_id == 0)
            return fail("accept loaded popup did not return a created view id");

        if (!wait_view(state, popup_view_id, [](ViewState const& view) {
            return view.loaded
                && view.finished_url.find("/popup-page.html") != std::string::npos
                && view.title == "Popup Page"
                && view.history_seen;
        }, 15s)) {
            return fail("accepted loaded popup did not replay state: " + describe_view(state, popup_view_id));
        }
        if (!close_view_and_wait(bridge, state, popup_view_id, "close loaded popup view"))
            return false;
        if (!close_view_and_wait(bridge, state, opener_id, "close popup opener (loaded accept)"))
            return false;
    }

    // Accepting a popup while it is still loading replays the in-progress state and delivers later events.
    {
        size_t before = popup_count(state);
        solene_view_id opener_id = 0;
        if (!create_view_and_wait(bridge, state, server.url("/opener-slow.html"), 800, 600, opener_id))
            return false;
        if (!wait_popup_count(state, before + 1, 15s))
            return fail("timed out waiting for popup request (loading accept test): " + describe_view(state, opener_id));
        auto popup = popup_at(state, before);
        if (!popup.has_value())
            return fail("missing popup request (loading accept test)");

        auto request_id = next_request_id();
        auto status = solene_bridge_answer_popup(bridge, request_id, popup->popup_id, 1);
        if (status != SOLENE_STATUS_OK)
            return fail("accept loading popup: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, 0, reply, "accept loading popup"))
            return false;
        auto popup_view_id = reply.created_view_id;
        if (popup_view_id == 0)
            return fail("accept loading popup did not return a created view id");

        if (!wait_view(state, popup_view_id, [](ViewState const& view) {
            return view.started_url.find("/popup-slow") != std::string::npos
                || view.current_url.find("/popup-slow") != std::string::npos;
        }, 15s)) {
            return fail("accepted loading popup lost its load start: " + describe_view(state, popup_view_id));
        }
        if (!wait_view(state, popup_view_id, [](ViewState const& view) {
            return view.title == "Popup Slow";
        }, 15s)) {
            return fail("accepted loading popup lost subsequent title event: " + describe_view(state, popup_view_id));
        }
        std::this_thread::sleep_for(300ms);
        {
            bool finished_early = false;
            bool failed = false;
            bool crashed = false;
            {
                std::lock_guard lock(state.mutex);
                auto const& view = state.views.at(popup_view_id);
                finished_early = view.loaded;
                failed = view.load_failed;
                crashed = view.crashed;
            }
            if (finished_early || failed || crashed)
                return fail("slow popup finished before close: " + describe_view(state, popup_view_id));
        }
        if (!close_view_and_wait(bridge, state, popup_view_id, "close loading popup view"))
            return false;
        if (!close_view_and_wait(bridge, state, opener_id, "close popup opener (loading accept)"))
            return false;
        std::cout << "popup accept/reject and LoadFailed checks passed\n";
    }

    // Unknown view on resize is an error reply too.
    {
        auto request_id = next_request_id();
        auto status = solene_bridge_resize(bridge, request_id, 888888, 100, 100, 1.0f);
        if (status != SOLENE_STATUS_OK)
            return fail("resize unknown view: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_VIEW, 888888, reply, "resize unknown view"))
            return false;
    }

    std::cout << "all events and commands succeeded\n";
    return true;
}

struct DescendantProcess {
    pid_t pid { 0 };
    pid_t ppid { 0 };
    std::string comm;
};

std::vector<DescendantProcess> find_descendant_processes()
{
    std::map<pid_t, DescendantProcess> processes;
    DIR* directory = ::opendir("/proc");
    if (!directory)
        return {};
    while (auto* entry = ::readdir(directory)) {
        char* end = nullptr;
        long pid_value = std::strtol(entry->d_name, &end, 10);
        if (!end || *end != '\0' || pid_value <= 0)
            continue;
        auto pid = static_cast<pid_t>(pid_value);
        std::ifstream stat_file { "/proc/" + std::to_string(pid) + "/stat" };
        std::string line;
        if (!std::getline(stat_file, line))
            continue;
        auto open_paren = line.find('(');
        auto close_paren = line.rfind(')');
        if (open_paren == std::string::npos || close_paren == std::string::npos || close_paren <= open_paren)
            continue;
        DescendantProcess process;
        process.pid = pid;
        process.comm = line.substr(open_paren + 1, close_paren - open_paren - 1);
        std::istringstream rest { line.substr(close_paren + 1) };
        char state = 0;
        rest >> state >> process.ppid;
        processes.emplace(pid, std::move(process));
    }
    ::closedir(directory);

    std::set<pid_t> descendants;
    descendants.insert(::getpid());
    bool changed = true;
    while (changed) {
        changed = false;
        for (auto const& [pid, process] : processes) {
            if (!descendants.contains(pid) && descendants.contains(process.ppid)) {
                descendants.insert(pid);
                changed = true;
            }
        }
    }

    std::vector<DescendantProcess> result;
    for (auto pid : descendants) {
        if (pid == ::getpid())
            continue;
        auto const& process = processes.at(pid);
        result.push_back(process);
    }
    return result;
}

struct SavedEnv {
    std::string name;
    bool was_set { false };
    std::string value;
};

std::vector<SavedEnv> save_xdg_environment()
{
    std::vector<SavedEnv> saved;
    for (char const* name : { "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME" }) {
        SavedEnv entry;
        entry.name = name;
        if (char const* value = std::getenv(name)) {
            entry.was_set = true;
            entry.value = value;
        }
        saved.push_back(std::move(entry));
    }
    return saved;
}

bool xdg_environment_matches(std::vector<SavedEnv> const& saved)
{
    for (auto const& entry : saved) {
        char const* current = std::getenv(entry.name.c_str());
        if (entry.was_set) {
            if (!current || entry.value != current)
                return false;
        } else if (current) {
            return false;
        }
    }
    return true;
}

} // namespace

int main(int argc, char** argv)
{
    ::signal(SIGPIPE, SIG_IGN);

    std::string output_dir = SOLENE_BRIDGE_PNG_DIR;
    for (int i = 1; i < argc; ++i) {
        std::string argument = argv[i];
        if (argument == "--output-dir" && i + 1 < argc) {
            output_dir = argv[++i];
        } else if (argument == "--help") {
            std::cout << "usage: bridge-smoke [--output-dir <dir>]\n";
            return 0;
        } else {
            std::cerr << "error: unknown argument " << argument << '\n';
            return 1;
        }
    }

    if (solene_bridge_api_version() != SOLENE_BRIDGE_API_VERSION) {
        std::cerr << "FAIL: bridge API version mismatch: header "
                  << SOLENE_BRIDGE_API_VERSION << ", library "
                  << solene_bridge_api_version() << '\n';
        return 1;
    }
    if (!solene_bridge_version() || solene_bridge_version()[0] == '\0') {
        std::cerr << "FAIL: empty bridge version string\n";
        return 1;
    }
    std::cout << "bridge: " << solene_bridge_version() << " (API " << solene_bridge_api_version() << ")\n";

    std::error_code error_code;
    std::filesystem::create_directories(output_dir, error_code);
    if (error_code) {
        std::cerr << "FAIL: cannot create output directory " << output_dir << ": " << error_code.message() << '\n';
        return 1;
    }

    auto temp_root = std::filesystem::temp_directory_path(error_code);
    if (error_code) {
        error_code.clear();
        temp_root = "/tmp";
    }
    std::string user_data_dir = (temp_root / ("solene-bridge-smoke-" + std::to_string(::getpid()))).string();
    std::filesystem::create_directories(user_data_dir, error_code);
    if (error_code) {
        std::cerr << "FAIL: cannot create temporary user data directory: " << error_code.message() << '\n';
        return 1;
    }

    auto saved_xdg_environment = save_xdg_environment();

    TestState state;
    solene_bridge_options options {};
    options.api_version = SOLENE_BRIDGE_API_VERSION;
    options.user_data_directory = { user_data_dir.data(), user_data_dir.size() };

    solene_bridge* bridge = nullptr;
    auto create_status = solene_bridge_create(&options, &event_callback, &state, &bridge);
    if (create_status != SOLENE_STATUS_OK || !bridge) {
        std::cerr << "FAIL: solene_bridge_create returned " << create_status << '\n';
        std::filesystem::remove_all(user_data_dir, error_code);
        return 1;
    }

    bool ok = true;
    {
        solene_bridge* duplicate = nullptr;
        auto duplicate_status = solene_bridge_create(&options, &event_callback, &state, &duplicate);
        if (duplicate_status != SOLENE_STATUS_BACKEND_ERROR || duplicate != nullptr) {
            ok = fail("duplicate engine with valid options returned " + std::to_string(duplicate_status));
            if (duplicate)
                solene_bridge_destroy(duplicate);
        }
    }

    if (ok)
        ok = run_tests(bridge, state, output_dir);

    if (ok) {
        // The version cannot be mismatched after startup; also check an incompatible options version is rejected.
        solene_bridge_options bad_options = options;
        bad_options.api_version = SOLENE_BRIDGE_API_VERSION + 1;
        solene_bridge* second = nullptr;
        auto bad_status = solene_bridge_create(&bad_options, &event_callback, &state, &second);
        if (bad_status == SOLENE_STATUS_OK || second != nullptr) {
            ok = fail("solene_bridge_create accepted a mismatched API version");
            if (second)
                solene_bridge_destroy(second);
        }
    }

    if (ok) {
        auto shutdown_status = solene_bridge_shutdown(bridge);
        if (shutdown_status != SOLENE_STATUS_OK)
            ok = fail("shutdown returned " + std::to_string(shutdown_status));

        if (!xdg_environment_matches(saved_xdg_environment))
            ok = fail("XDG environment was not restored after shutdown");

        // While this process is still alive, shutdown must have left no helper or zygote children.
        auto descendants = find_descendant_processes();
        if (!descendants.empty()) {
            std::string message = "shutdown left child processes:";
            for (auto const& process : descendants)
                message += " " + std::to_string(process.pid) + "(" + process.comm + ",ppid=" + std::to_string(process.ppid) + ")";
            ok = fail(message);
        }

        // Every remaining view must report ViewClosed before shutdown returns.
        std::vector<solene_view_id> unclosed_views;
        {
            std::lock_guard lock(state.mutex);
            for (auto const& [view_id, view] : state.views) {
                if (view_id != 0 && !view.closed)
                    unclosed_views.push_back(view_id);
            }
        }
        for (auto view_id : unclosed_views)
            ok = fail("view " + std::to_string(view_id) + " was not closed by shutdown");
    }

    // Commands after shutdown fail synchronously with CLOSED.
    if (ok) {
        auto request_id = next_request_id();
        char const* url_text = "https://example.com";
        solene_str url { url_text, std::strlen(url_text) };
        auto status = solene_bridge_create_view(bridge, request_id, url, 800, 600, 1.0f, 0, 0);
        if (status != SOLENE_STATUS_CLOSED)
            ok = fail("command after shutdown returned " + std::to_string(status) + " instead of CLOSED");
    }

    // Shutdown is idempotent.
    if (ok) {
        auto status = solene_bridge_shutdown(bridge);
        if (status != SOLENE_STATUS_OK)
            ok = fail("second shutdown returned " + std::to_string(status));
    }

    solene_bridge_destroy(bridge);
    bridge = nullptr;

    for (int attempt = 0; attempt < 10; ++attempt) {
        std::filesystem::remove_all(user_data_dir, error_code);
        if (!error_code || !std::filesystem::exists(user_data_dir))
            break;
        std::this_thread::sleep_for(20ms);
    }
    if (error_code && std::filesystem::exists(user_data_dir))
        std::cerr << "warning: could not remove temporary user data directory " << user_data_dir << ": " << error_code.message() << '\n';

    std::cout << (ok ? "bridge smoke test passed\n" : "bridge smoke test failed\n");
    return ok ? 0 : 1;
}
