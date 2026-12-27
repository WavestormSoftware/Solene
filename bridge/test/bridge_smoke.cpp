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
#include <limits>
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

struct InputMethodStateInfo {
    bool enabled { false };
    bool sensitive { false };
    int32_t cursor_position { 0 };
    int32_t anchor_position { 0 };
    std::string text_before_cursor;
    std::string text_after_cursor;
    bool has_caret_rect { false };
    float caret_x { 0.0f };
    float caret_y { 0.0f };
    float caret_width { 0.0f };
    float caret_height { 0.0f };
    int32_t input_mode { SOLENE_INPUT_MODE_TEXT };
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
    bool cursor_seen { false };
    int32_t cursor { SOLENE_CURSOR_ARROW };
    size_t input_method_state_count { 0 };
    InputMethodStateInfo input_method_state;
    FrameCopy latest_frame;
};

struct PopupRequest {
    solene_popup_id popup_id { 0 };
    solene_view_id opener { 0 };
    std::string url;
};

struct DialogRequest {
    solene_dialog_id dialog_id { 0 };
    solene_view_id view_id { 0 };
    int32_t type { 0 };
    std::string message;
    std::string default_text;
};

struct ClipboardChangeEvent {
    solene_view_id view_id { 0 };
    std::string text;
};

struct TestState {
    std::mutex mutex;
    std::condition_variable condition;
    std::map<solene_request_id, ReplyInfo> replies;
    std::map<solene_view_id, ViewState> views;
    std::vector<PopupRequest> popups;
    std::vector<DialogRequest> dialogs;
    std::vector<ClipboardChangeEvent> clipboard_events;
    std::set<solene_view_id> exposed_views;
    size_t unexpected_view_events { 0 };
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
        auto note_view = [&](solene_view_id view_id) {
            if (!state.exposed_views.contains(view_id))
                ++state.unexpected_view_events;
        };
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
                state.exposed_views.insert(reply.created_view_id);
                auto& view = state.views[reply.created_view_id];
                view.id = reply.created_view_id;
            }
            break;
        }
        case SOLENE_EVENT_LOAD_STARTED: {
            auto const& payload = event->u.load_started;
            note_view(payload.view_id);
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
            note_view(payload.view_id);
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.current_url = copy_str(payload.url);
            break;
        }
        case SOLENE_EVENT_TITLE_CHANGED: {
            auto const& payload = event->u.title_changed;
            note_view(payload.view_id);
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.title = copy_str(payload.title);
            state.titles.push_back(view.title);
            break;
        }
        case SOLENE_EVENT_HISTORY_CHANGED: {
            auto const& payload = event->u.history_changed;
            note_view(payload.view_id);
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.history_seen = true;
            view.can_go_back = payload.can_go_back != 0;
            view.can_go_forward = payload.can_go_forward != 0;
            break;
        }
        case SOLENE_EVENT_LOAD_PROGRESS: {
            auto const& payload = event->u.load_progress;
            note_view(payload.view_id);
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            ++view.progress_events;
            break;
        }
        case SOLENE_EVENT_LOAD_FINISHED: {
            auto const& payload = event->u.load_finished;
            note_view(payload.view_id);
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
            note_view(payload.view_id);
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
            note_view(payload.view_id);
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
            note_view(payload.view_id);
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.crashed = true;
            view.crash_reason = copy_str(payload.reason);
            break;
        }
        case SOLENE_EVENT_POPUP_REQUESTED: {
            auto const& payload = event->u.popup_requested;
            if (payload.opener != 0)
                note_view(payload.opener);
            state.popups.push_back({ payload.popup_id, payload.opener, copy_str(payload.url) });
            break;
        }
        case SOLENE_EVENT_VIEW_CLOSED: {
            auto const& payload = event->u.view_closed;
            note_view(payload.view_id);
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.closed = true;
            view.loading = false;
            break;
        }
        case SOLENE_EVENT_CURSOR_CHANGED: {
            auto const& payload = event->u.cursor_changed;
            note_view(payload.view_id);
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            view.cursor_seen = true;
            view.cursor = payload.cursor;
            break;
        }
        case SOLENE_EVENT_DIALOG_REQUESTED: {
            auto const& payload = event->u.dialog_requested;
            note_view(payload.view_id);
            state.dialogs.push_back({
                payload.dialog_id,
                payload.view_id,
                payload.type,
                copy_str(payload.message),
                copy_str(payload.default_text),
            });
            break;
        }
        case SOLENE_EVENT_CLIPBOARD_CHANGED: {
            auto const& payload = event->u.clipboard_changed;
            note_view(payload.view_id);
            state.clipboard_events.push_back({ payload.view_id, copy_str(payload.text) });
            break;
        }
        case SOLENE_EVENT_INPUT_METHOD_STATE: {
            auto const& payload = event->u.input_method_state;
            note_view(payload.view_id);
            auto& view = state.views[payload.view_id];
            view.id = payload.view_id;
            ++view.input_method_state_count;
            auto& ime = view.input_method_state;
            ime.enabled = payload.enabled != 0;
            ime.sensitive = payload.sensitive != 0;
            ime.cursor_position = payload.cursor_position;
            ime.anchor_position = payload.anchor_position;
            ime.text_before_cursor = copy_str(payload.text_before_cursor);
            ime.text_after_cursor = copy_str(payload.text_after_cursor);
            ime.has_caret_rect = payload.has_caret_rect != 0;
            ime.caret_x = payload.caret_x;
            ime.caret_y = payload.caret_y;
            ime.caret_width = payload.caret_width;
            ime.caret_height = payload.caret_height;
            ime.input_mode = payload.input_mode;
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

bool wait_dialog_count(TestState& state, size_t count, std::chrono::milliseconds timeout = 30000ms)
{
    std::unique_lock lock(state.mutex);
    return state.condition.wait_for(lock, timeout, [&] {
        return state.dialogs.size() >= count;
    });
}

size_t dialog_count(TestState& state)
{
    std::lock_guard lock(state.mutex);
    return state.dialogs.size();
}

std::optional<DialogRequest> dialog_at(TestState& state, size_t index)
{
    std::lock_guard lock(state.mutex);
    if (index >= state.dialogs.size())
        return {};
    return state.dialogs[index];
}

bool wait_clipboard_event_count(TestState& state, size_t count, std::chrono::milliseconds timeout = 30000ms)
{
    std::unique_lock lock(state.mutex);
    return state.condition.wait_for(lock, timeout, [&] {
        return state.clipboard_events.size() >= count;
    });
}

size_t clipboard_event_count(TestState& state)
{
    std::lock_guard lock(state.mutex);
    return state.clipboard_events.size();
}

std::optional<ClipboardChangeEvent> clipboard_event_at(TestState& state, size_t index)
{
    std::lock_guard lock(state.mutex);
    if (index >= state.clipboard_events.size())
        return {};
    return state.clipboard_events[index];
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
    if (view.cursor_seen)
        text += " cursor=" + std::to_string(view.cursor);
    if (view.input_method_state_count != 0) {
        auto const& ime = view.input_method_state;
        text += " ime=" + std::to_string(view.input_method_state_count);
        text += " enabled=" + std::to_string(ime.enabled);
        text += " mode=" + std::to_string(ime.input_mode);
        text += " cursor_pos=" + std::to_string(ime.cursor_position);
        text += " before=" + ime.text_before_cursor;
        text += " after=" + ime.text_after_cursor;
    }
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

    size_t request_count(std::string const& path) const
    {
        std::lock_guard lock(m_activity_mutex);
        auto it = m_activity.find(path);
        return it == m_activity.end() ? 0 : it->second.requests;
    }

    size_t response_started_count(std::string const& path) const
    {
        std::lock_guard lock(m_activity_mutex);
        auto it = m_activity.find(path);
        return it == m_activity.end() ? 0 : it->second.responses_started;
    }

    size_t response_complete_count(std::string const& path) const
    {
        std::lock_guard lock(m_activity_mutex);
        auto it = m_activity.find(path);
        return it == m_activity.end() ? 0 : it->second.responses_completed;
    }

    size_t chunk_count(std::string const& path) const
    {
        std::lock_guard lock(m_activity_mutex);
        auto it = m_activity.find(path);
        return it == m_activity.end() ? 0 : it->second.chunks_sent;
    }

    bool wait_for_request_count(std::string const& path, size_t count,
        std::chrono::milliseconds timeout = 30000ms)
    {
        return wait_for_activity(path, timeout, [count](Activity const& activity) {
            return activity.requests >= count;
        });
    }

    bool wait_for_response_started_count(std::string const& path, size_t count,
        std::chrono::milliseconds timeout = 30000ms)
    {
        return wait_for_activity(path, timeout, [count](Activity const& activity) {
            return activity.responses_started >= count;
        });
    }

    bool wait_for_response_complete_count(std::string const& path, size_t count,
        std::chrono::milliseconds timeout = 30000ms)
    {
        return wait_for_activity(path, timeout, [count](Activity const& activity) {
            return activity.responses_completed >= count;
        });
    }

    bool wait_for_chunk_count(std::string const& path, size_t count,
        std::chrono::milliseconds timeout = 30000ms)
    {
        return wait_for_activity(path, timeout, [count](Activity const& activity) {
            return activity.chunks_sent >= count;
        });
    }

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
    struct Activity {
        size_t requests { 0 };
        size_t responses_started { 0 };
        size_t responses_completed { 0 };
        size_t chunks_sent { 0 };
    };

    template<typename Predicate>
    bool wait_for_activity(std::string const& path, std::chrono::milliseconds timeout, Predicate predicate)
    {
        std::unique_lock lock(m_activity_mutex);
        return m_activity_condition.wait_for(lock, timeout, [&] {
            auto it = m_activity.find(path);
            return it != m_activity.end() && predicate(it->second);
        });
    }

    void record_request(std::string const& path)
    {
        {
            std::lock_guard lock(m_activity_mutex);
            ++m_activity[path].requests;
        }
        m_activity_condition.notify_all();
    }

    void record_response_started(std::string const& path)
    {
        {
            std::lock_guard lock(m_activity_mutex);
            ++m_activity[path].responses_started;
        }
        m_activity_condition.notify_all();
    }

    void record_response_completed(std::string const& path)
    {
        {
            std::lock_guard lock(m_activity_mutex);
            ++m_activity[path].responses_completed;
        }
        m_activity_condition.notify_all();
    }

    void record_chunk_sent(std::string const& path)
    {
        {
            std::lock_guard lock(m_activity_mutex);
            ++m_activity[path].chunks_sent;
        }
        m_activity_condition.notify_all();
    }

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

    bool send_html(std::string const& path, int client_fd, std::string const& html)
    {
        std::string response = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: "
            + std::to_string(html.size()) + "\r\nConnection: close\r\n\r\n" + html;
        if (!send_all(client_fd, response))
            return false;
        record_response_started(path);
        record_response_completed(path);
        return true;
    }

    bool serve_chunked(std::string const& path, int client_fd, std::string const& first_chunk, std::string const& repeating_chunk)
    {
        if (!send_all(client_fd, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"))
            return false;
        record_response_started(path);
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
            record_chunk_sent(path);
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

        record_request(path);

        if (path == "/fail") {
            // Close without a response so the navigation produces the SDK error page.
            return;
        }
        if (path == "/slow") {
            (void)serve_chunked(path, client_fd, "<title>Slow Page</title><p>still loading</p>\n", "<p>more</p>\n");
            return;
        }
        if (path == "/popup-copy-failed") {
            (void)send_html(path, client_fd, "ok");
            return;
        }
        if (path == "/popup-dialog.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Popup Dialog</title><body><script>"
                "var copied = false;"
                "try {"
                "  if (window.internals) internals.dispatchUserActivatedEvent(document.body, new Event('mousedown'));"
                "  var ta = document.createElement('textarea');"
                "  ta.value = 'hidden popup clipboard';"
                "  document.body.appendChild(ta);"
                "  ta.focus(); ta.select();"
                "  copied = document.execCommand('copy');"
                "  document.body.removeChild(ta);"
                "} catch (e) {}"
                "var x = new XMLHttpRequest();"
                "x.open('GET', copied ? '/popup-dialog-before-alert' : '/popup-copy-failed', false);"
                "x.send();"
                "alert('hidden popup alert');"
                "</script></body>");
            return;
        }
        if (path == "/popup-dialog-before-alert") {
            (void)send_html(path, client_fd, "ok");
            return;
        }
        if (path == "/popup-queued.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Queued Popup</title><body><input id=\"field\" autofocus><script>"
                "var copied = false;"
                "try {"
                "  if (window.internals) internals.dispatchUserActivatedEvent(document.body, new Event('mousedown'));"
                "  var ta = document.createElement('textarea');"
                "  ta.value = 'queued popup clipboard';"
                "  document.body.appendChild(ta);"
                "  ta.focus(); ta.select();"
                "  copied = document.execCommand('copy');"
                "  document.body.removeChild(ta);"
                "} catch (e) {}"
                "document.getElementById('field').focus();"
                "var x = new XMLHttpRequest();"
                "x.open('GET', copied ? '/popup-queued-ready' : '/popup-copy-failed', false);"
                "x.send();"
                "document.getElementById('field').focus();"
                "alert('queued popup alert');"
                "</script></body>");
            return;
        }
        if (path == "/popup-queued-ready") {
            (void)send_html(path, client_fd, "ok");
            return;
        }
        if (path == "/popup-queued-opener.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Queued Popup Opener</title><script>window.open('/popup-queued.html');</script>");
            return;
        }
        if (path == "/popup-nested-outer.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Nested Outer</title><script>"
                "window.open('/popup-dialog.html');"
                "var x = new XMLHttpRequest();"
                "x.open('GET', '/popup-nested-after', false); x.send();"
                "</script>");
            return;
        }
        if (path == "/popup-nested-opener.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Nested Opener</title><script>window.open('/popup-nested-outer.html');</script>");
            return;
        }
        if (path == "/popup-nested-after") {
            (void)send_html(path, client_fd, "ok");
            return;
        }
        if (path == "/popup-dialog-opener.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Popup Dialog Opener</title><script>window.open('/popup-dialog.html');</script>");
            return;
        }
        if (path == "/popup-self-close.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Popup Self Close</title><script>"
                "window.close();"
                "try { var x = new XMLHttpRequest();"
                "x.open('GET', '/popup-self-close-ping', false); x.send(); } catch (e) {}"
                "</script>");
            return;
        }
        if (path == "/popup-self-close-ping") {
            (void)send_html(path, client_fd, "ok");
            return;
        }
        if (path == "/popup-self-close-opener.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Popup Self Close Opener</title><script>window.open('/popup-self-close.html');</script>");
            return;
        }
        if (path == "/dialog-alert-only.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Alert Only</title><script>alert('pending close alert');</script>");
            return;
        }
        if (path == "/tab.html") {
            (void)send_html(path, client_fd, "<!DOCTYPE html><title>Tab Page</title><p>tab</p>");
            return;
        }
        if (path == "/wtf8.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>WTF-8 Probe</title><script>document.title = '\\uD800';</script>");
            return;
        }
        if (path == "/popup-slow") {
            (void)serve_chunked(path, client_fd, "<title>Popup Slow</title><p>still loading</p>\n", "<p>more</p>\n");
            return;
        }
        if (path == "/popup-page-loaded") {
            (void)send_html(path, client_fd, "ok");
            return;
        }
        if (path == "/popup-page.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Popup Page</title><p>popup content</p>"
                "<script>"
                "window.addEventListener('load', () => {"
                "  fetch('/popup-page-loaded').then(() => {"
                "    if (window.opener) window.opener.document.title = 'Popup Finished';"
                "  });"
                "});"
                "</script>");
            return;
        }
        if (path == "/opener-loaded.html") {
            (void)send_html(path, client_fd, "<!DOCTYPE html><title>Popup Opener Loaded</title><script>window.open('/popup-page.html');</script>");
            return;
        }
        if (path == "/opener-slow.html") {
            (void)send_html(path, client_fd, "<!DOCTYPE html><title>Popup Opener Slow</title><script>window.open('/popup-slow');</script>");
            return;
        }
        if (path == "/clipboard.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Clipboard Page</title>"
                "<style>html,body{margin:0;padding:0}#ta{position:fixed;left:0;top:0;width:220px;height:60px;"
                "box-sizing:border-box;border:0;margin:0;padding:2px;font:16px monospace}</style>"
                "<textarea id=\"ta\"></textarea>"
                "<script>"
                "const ta = document.getElementById('ta');"
                "ta.addEventListener('input', () => { ta.select(); document.title = 'value:' + ta.value; });"
                "</script>");
            return;
        }
        if (path == "/dialogs.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Dialogs Page</title><script>"
                "alert('hello alert');"
                "const ok = confirm('are you sure?');"
                "const name = prompt('your name?', 'Ada');"
                "document.title = 'dialogs:' + ok + ':' + (name === null ? 'none' : name);"
                "</script>");
            return;
        }
        if (path == "/dialogs-cancel.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Dialogs Cancel Page</title><script>"
                "const ok = confirm('continue?');"
                "const name = prompt('your name?', 'Ada');"
                "document.title = 'dialogs-cancel:' + ok + ':' + (name === null ? 'none' : name);"
                "</script>");
            return;
        }
        if (path == "/input-page.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Input Page</title>"
                "<style>"
                "html,body{margin:0;padding:0;overflow:hidden}"
                "#link{position:fixed;left:0;top:0;width:120px;height:50px;display:block;cursor:pointer;background:#ddd}"
                "#field{position:fixed;left:0;top:60px;width:200px;height:30px;box-sizing:border-box;border:0;padding:0 2px;margin:0;font:16px monospace}"
                "#scroll{position:fixed;left:0;top:100px;width:200px;height:50px;overflow:auto}"
                "#scroll div{height:1000px}"
                "</style>"
                "<a id=\"link\" href=\"https://example.com/\">link</a>"
                "<input id=\"field\" value=\"ab\" inputmode=\"tel\">"
                "<div id=\"scroll\"><div>scroll</div></div>"
                "<script>"
                "const field = document.getElementById('field');"
                "window.__lastFocus = 'none';"
                "function updateStateTitle() { document.title = 'state:' + window.__lastFocus + ':' + document.visibilityState + ':' + field.value; }"
                "window.addEventListener('focus', () => { window.__lastFocus = 'focus'; updateStateTitle(); });"
                "window.addEventListener('blur', () => { window.__lastFocus = 'blur'; updateStateTitle(); });"
                "document.addEventListener('visibilitychange', updateStateTitle);"
                "window.__lastPointerType = 'mouse';"
                "document.addEventListener('pointerdown', (e) => { window.__lastPointerType = e.pointerType; document.title = 'pointerdown:' + e.pointerType; });"
                "document.addEventListener('pointerup', (e) => { window.__lastPointerType = e.pointerType; document.title = 'pointerup:' + e.pointerType; });"
                "document.addEventListener('mousemove', (e) => { if (window.__lastPointerType === 'mouse') document.title = 'mousemove:' + e.buttons; });"
                "document.addEventListener('mousedown', (e) => { if (window.__lastPointerType === 'mouse') document.title = 'mousedown:' + e.button + ':' + e.buttons; });"
                "document.addEventListener('mouseup', (e) => { if (window.__lastPointerType === 'mouse') document.title = 'mouseup:' + e.button + ':' + e.buttons; });"
                "document.getElementById('scroll').addEventListener('wheel', (e) => {"
                "  document.title = 'wheel:' + Math.round(e.deltaY);"
                "});"
                "</script>");
            return;
        }

        (void)send_html(path, client_fd, "<!DOCTYPE html><title>Not Found</title><p>not found</p>");
    }

    int m_listen_fd { -1 };
    uint16_t m_port { 0 };
    std::atomic<bool> m_stop { false };
    std::thread m_accept_thread;
    std::mutex m_client_mutex;
    std::vector<int> m_client_fds;
    std::vector<std::thread> m_workers;
    mutable std::mutex m_activity_mutex;
    std::condition_variable m_activity_condition;
    std::map<std::string, Activity> m_activity;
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
    auto expect_send_reply = [&](solene_request_id request_id, solene_status sync_status,
                                 solene_status expected_status, solene_view_id view_id,
                                 std::string const& label) {
        if (sync_status != SOLENE_STATUS_OK)
            return fail(label + ": command returned " + std::to_string(sync_status));
        ReplyInfo reply;
        return expect_reply(state, request_id, expected_status, view_id, reply, label);
    };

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

    // Input commands for an unknown view also answer with an async INVALID_VIEW reply.
    {
        solene_view_id missing_view = 777777;

        solene_mouse_event mouse_move {};
        mouse_move.view_id = missing_view;
        mouse_move.type = SOLENE_MOUSE_EVENT_MOVE;
        mouse_move.x = 10.0f;
        mouse_move.y = 10.0f;
        auto request_id = next_request_id();
        auto status = solene_bridge_send_mouse_event(bridge, request_id, &mouse_move);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "mouse move to unknown view"))
            return false;

        solene_mouse_event mouse_down = mouse_move;
        mouse_down.type = SOLENE_MOUSE_EVENT_DOWN;
        mouse_down.button = SOLENE_MOUSE_BUTTON_PRIMARY;
        mouse_down.buttons = SOLENE_MOUSE_BUTTON_PRIMARY;
        mouse_down.click_count = 1;
        request_id = next_request_id();
        status = solene_bridge_send_mouse_event(bridge, request_id, &mouse_down);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "mouse down to unknown view"))
            return false;

        solene_mouse_event mouse_up = mouse_down;
        mouse_up.type = SOLENE_MOUSE_EVENT_UP;
        mouse_up.buttons = 0;
        request_id = next_request_id();
        status = solene_bridge_send_mouse_event(bridge, request_id, &mouse_up);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "mouse up to unknown view"))
            return false;

        solene_mouse_event mouse_wheel = mouse_move;
        mouse_wheel.type = SOLENE_MOUSE_EVENT_WHEEL;
        mouse_wheel.wheel_delta_y = 80.0f;
        mouse_wheel.wheel_precision = SOLENE_WHEEL_DISCRETE;
        request_id = next_request_id();
        status = solene_bridge_send_mouse_event(bridge, request_id, &mouse_wheel);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "mouse wheel to unknown view"))
            return false;

        solene_key_event key_down {};
        key_down.view_id = missing_view;
        key_down.type = SOLENE_KEY_EVENT_DOWN;
        key_down.key_code = 0x43;
        key_down.code_point = 'c';
        key_down.should_insert_text = 1;
        request_id = next_request_id();
        status = solene_bridge_send_key_event(bridge, request_id, &key_down);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "key down to unknown view"))
            return false;

        solene_key_event key_up = key_down;
        key_up.type = SOLENE_KEY_EVENT_UP;
        key_up.should_insert_text = 0;
        request_id = next_request_id();
        status = solene_bridge_send_key_event(bridge, request_id, &key_up);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "key up to unknown view"))
            return false;

        solene_text_input_event set_marked {};
        set_marked.view_id = missing_view;
        set_marked.type = SOLENE_TEXT_INPUT_SET_MARKED;
        set_marked.text = { "a", 1 };
        request_id = next_request_id();
        status = solene_bridge_send_text_input(bridge, request_id, &set_marked);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "set marked text on unknown view"))
            return false;

        solene_text_input_event commit {};
        commit.view_id = missing_view;
        commit.type = SOLENE_TEXT_INPUT_COMMIT;
        commit.text = { "b", 1 };
        request_id = next_request_id();
        status = solene_bridge_send_text_input(bridge, request_id, &commit);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "commit text on unknown view"))
            return false;

        solene_text_input_event unmark {};
        unmark.view_id = missing_view;
        unmark.type = SOLENE_TEXT_INPUT_UNMARK;
        request_id = next_request_id();
        status = solene_bridge_send_text_input(bridge, request_id, &unmark);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "unmark text on unknown view"))
            return false;

        request_id = next_request_id();
        status = solene_bridge_set_view_focus(bridge, request_id, missing_view, 1);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, missing_view, "focus unknown view"))
            return false;

        request_id = next_request_id();
        if (solene_bridge_send_mouse_event(bridge, request_id, nullptr) != SOLENE_STATUS_INVALID_REQUEST)
            return fail("null mouse event pointer was not rejected synchronously");
        request_id = next_request_id();
        if (solene_bridge_send_key_event(bridge, request_id, nullptr) != SOLENE_STATUS_INVALID_REQUEST)
            return fail("null key event pointer was not rejected synchronously");
        request_id = next_request_id();
        if (solene_bridge_send_text_input(bridge, request_id, nullptr) != SOLENE_STATUS_INVALID_REQUEST)
            return fail("null text input pointer was not rejected synchronously");
    }

    constexpr PageSpec pages[] {
        { "https://example.com", "example-com.png", "example.com", 800, 600 },
        { "https://wikipedia.org", "wikipedia-org.png", "wikipedia.org", 1024, 768 },
        { "https://github.com", "github-com.png", "github.com", 1200, 800 },
        { "https://www.youtube.com/", "youtube-com.png", "youtube.com", 1200, 800 },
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
        auto slow_requests_before = server.request_count("/slow");
        auto slow_started_before = server.response_started_count("/slow");
        auto slow_chunks_before = server.chunk_count("/slow");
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
        if (!server.wait_for_request_count("/slow", slow_requests_before + 1, 20s)
            || !server.wait_for_response_started_count("/slow", slow_started_before + 1, 20s)
            || !server.wait_for_chunk_count("/slow", slow_chunks_before + 1, 20s)) {
            return fail("timed out waiting for slow page response to start: " + describe_view(state, slow_view_id));
        }
        {
            bool loaded_early = false;
            bool failed = false;
            bool crashed = false;
            {
                std::lock_guard lock(state.mutex);
                auto const& view = state.views.at(slow_view_id);
                loaded_early = view.loaded;
                failed = view.load_failed;
                crashed = view.crashed;
            }
            if (loaded_early || failed || crashed)
                return fail("slow page finished before close: " + describe_view(state, slow_view_id));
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
        auto popup_page_completions_before = server.response_complete_count("/popup-page.html");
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

        // Let the suppressed popup load and run its load handler before rejecting it. The popup
        // page changes the opener's title after its fetch completes, giving us a real engine event
        // that is ordered after the popup's load.
        if (!server.wait_for_response_complete_count("/popup-page.html", popup_page_completions_before + 1, 15s))
            return fail("timed out waiting for popup page response (reject test): " + describe_view(state, opener_id));
        if (!wait_view(state, opener_id, [](ViewState const& view) {
                return view.title == "Popup Finished";
            }, 15s))
            return fail("timed out waiting for suppressed popup load (reject test): " + describe_view(state, opener_id));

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

        // A later command's reply is ordered after any events the rejected popup could have leaked.
        request_id = next_request_id();
        status = solene_bridge_set_view_focus(bridge, request_id, opener_id, 1);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, opener_id, "popup reject barrier"))
            return false;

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
        auto popup_page_completions_before = server.response_complete_count("/popup-page.html");
        solene_view_id opener_id = 0;
        if (!create_view_and_wait(bridge, state, server.url("/opener-loaded.html"), 800, 600, opener_id))
            return false;
        if (!wait_popup_count(state, before + 1, 15s))
            return fail("timed out waiting for popup request (loaded accept test): " + describe_view(state, opener_id));
        auto popup = popup_at(state, before);
        if (!popup.has_value())
            return fail("missing popup request (loaded accept test)");

        // Let the suppressed popup finish loading before answering: wait for its response to be
        // fully served and for its load handler to report back through the opener's title.
        if (!server.wait_for_response_complete_count("/popup-page.html", popup_page_completions_before + 1, 15s))
            return fail("timed out waiting for popup page response (loaded accept test): " + describe_view(state, opener_id));
        if (!wait_view(state, opener_id, [](ViewState const& view) {
                return view.title == "Popup Finished";
            }, 15s))
            return fail("timed out waiting for suppressed popup load (loaded accept test): " + describe_view(state, opener_id));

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
        auto slow_requests_before = server.request_count("/popup-slow");
        auto slow_started_before = server.response_started_count("/popup-slow");
        auto slow_chunks_before = server.chunk_count("/popup-slow");
        solene_view_id opener_id = 0;
        if (!create_view_and_wait(bridge, state, server.url("/opener-slow.html"), 800, 600, opener_id))
            return false;
        if (!wait_popup_count(state, before + 1, 15s))
            return fail("timed out waiting for popup request (loading accept test): " + describe_view(state, opener_id));
        auto popup = popup_at(state, before);
        if (!popup.has_value())
            return fail("missing popup request (loading accept test)");

        // Wait until the slow popup response has started and its first chunk is on the wire.
        if (!server.wait_for_request_count("/popup-slow", slow_requests_before + 1, 15s)
            || !server.wait_for_response_started_count("/popup-slow", slow_started_before + 1, 15s)
            || !server.wait_for_chunk_count("/popup-slow", slow_chunks_before + 1, 15s)) {
            return fail("timed out waiting for slow popup response to start: " + describe_view(state, opener_id));
        }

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
        // The slow response streams until its view is closed; wait for the server to send another
        // chunk, then verify the view is still loading rather than finished, failed or crashed.
        auto chunks_before_progress = server.chunk_count("/popup-slow");
        if (!server.wait_for_chunk_count("/popup-slow", chunks_before_progress + 1, 15s))
            return fail("slow popup stream stopped progressing: " + describe_view(state, popup_view_id));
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

    // Real-page input: link hover cursor, click focus, key/text/IME, wheel, and pointer types.
    {
        auto input_url = server.url("/input-page.html");
        auto request_id = next_request_id();
        solene_str url_str { input_url.data(), input_url.size() };
        auto status = solene_bridge_create_view(bridge, request_id, url_str, 400, 300, 2.0f, 0, 0);
        if (status != SOLENE_STATUS_OK)
            return fail("create input page view: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, 0, reply, "create input page view"))
            return false;
        auto view_id = reply.created_view_id;
        if (view_id == 0)
            return fail("create input page view: missing view id");
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.loaded || view.load_failed || view.crashed || view.closed;
            }, 30s)) {
            return fail("timed out loading input page: " + describe_view(state, view_id));
        }
        {
            bool failed = false;
            {
                std::lock_guard lock(state.mutex);
                auto const& view = state.views.at(view_id);
                failed = view.load_failed || view.crashed || view.closed;
            }
            if (failed)
                return fail("input page failed to load: " + describe_view(state, view_id));
        }
        if (!wait_view(state, view_id, [](ViewState const& view) { return view.frame_count > 0; }, 30s))
            return fail("timed out waiting for input page frame: " + describe_view(state, view_id));

        // Focus flag maps to the view's system focus and is observable by the page's
        // window blur/focus events.
        request_id = next_request_id();
        status = solene_bridge_set_view_focus(bridge, request_id, view_id, 0);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "clear view focus"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "state:blur:visible:ab";
            }, 15s))
            return fail("page did not observe blur after clearing view focus: " + describe_view(state, view_id));
        request_id = next_request_id();
        status = solene_bridge_set_view_focus(bridge, request_id, view_id, 1);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "set view focus"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "state:focus:visible:ab";
            }, 15s))
            return fail("page did not observe focus after setting view focus: " + describe_view(state, view_id));

        auto send_mouse = [&](solene_mouse_event const& event, std::string const& label) {
            auto command_request_id = next_request_id();
            auto command_status = solene_bridge_send_mouse_event(bridge, command_request_id, &event);
            return expect_send_reply(command_request_id, command_status, SOLENE_STATUS_OK, view_id, label);
        };
        auto send_key = [&](solene_key_event const& event, std::string const& label) {
            auto command_request_id = next_request_id();
            auto command_status = solene_bridge_send_key_event(bridge, command_request_id, &event);
            return expect_send_reply(command_request_id, command_status, SOLENE_STATUS_OK, view_id, label);
        };
        auto send_text = [&](solene_text_input_event const& event, std::string const& label) {
            auto command_request_id = next_request_id();
            auto command_status = solene_bridge_send_text_input(bridge, command_request_id, &event);
            return expect_send_reply(command_request_id, command_status, SOLENE_STATUS_OK, view_id, label);
        };
        auto wait_ime = [&](auto&& predicate, std::string const& label) -> bool {
            if (!wait_view(state, view_id, [&](ViewState const& view) {
                    return view.input_method_state_count > 0 && predicate(view.input_method_state);
                }, 15s))
                return fail("input method state did not reach " + label + ": " + describe_view(state, view_id));
            return true;
        };

        // Moving over the link (CSS 0..120 x 0..50, view scale 2) reports the Hand cursor.
        solene_mouse_event move {};
        move.view_id = view_id;
        move.type = SOLENE_MOUSE_EVENT_MOVE;
        move.x = 20.0f;
        move.y = 20.0f;
        if (!send_mouse(move, "mouse move over link"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.cursor_seen && view.cursor == SOLENE_CURSOR_HAND;
            }, 15s))
            return fail("cursor did not become Hand over link: " + describe_view(state, view_id));

        // Moving over the text input (CSS 0..200 x 60..90) reports IBeam.
        move.x = 120.0f;
        move.y = 75.0f;
        if (!send_mouse(move, "mouse move over input"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.cursor_seen && view.cursor == SOLENE_CURSOR_IBEAM;
            }, 15s))
            return fail("cursor did not become IBeam over input: " + describe_view(state, view_id));

        // Click the input; it takes focus and publishes its text-input state.
        solene_mouse_event down {};
        down.view_id = view_id;
        down.type = SOLENE_MOUSE_EVENT_DOWN;
        down.button = SOLENE_MOUSE_BUTTON_PRIMARY;
        down.buttons = SOLENE_MOUSE_BUTTON_PRIMARY;
        down.click_count = 1;
        down.x = 120.0f;
        down.y = 75.0f;
        if (!send_mouse(down, "mouse down on input"))
            return false;
        solene_mouse_event up = down;
        up.type = SOLENE_MOUSE_EVENT_UP;
        up.buttons = 0;
        if (!send_mouse(up, "mouse up on input"))
            return false;
        if (!wait_ime([](InputMethodStateInfo const& ime) {
                return ime.enabled && !ime.sensitive && ime.input_mode == SOLENE_INPUT_MODE_TELEPHONE
                    && ime.cursor_position == 2 && ime.anchor_position == 2
                    && ime.text_before_cursor == "ab" && ime.text_after_cursor.empty();
            }, "click-focused input"))
            return false;
        {
            InputMethodStateInfo ime;
            {
                std::lock_guard lock(state.mutex);
                ime = state.views.at(view_id).input_method_state;
            }
            if (!ime.has_caret_rect)
                return fail("focused input has no caret rect: " + describe_view(state, view_id));
            if (ime.caret_x < 0.0f || ime.caret_x > 200.0f || ime.caret_y < 55.0f || ime.caret_y > 95.0f
                || ime.caret_width < 0.0f || ime.caret_height <= 0.0f || ime.caret_height > 30.0f) {
                return fail("caret rect is not a logical-pixel input rect: x=" + std::to_string(ime.caret_x)
                    + " y=" + std::to_string(ime.caret_y) + " w=" + std::to_string(ime.caret_width)
                    + " h=" + std::to_string(ime.caret_height));
            }
        }

        // Key down with key_code 0 derives Key_C from code_point 'c' and inserts text.
        solene_key_event key_down {};
        key_down.view_id = view_id;
        key_down.type = SOLENE_KEY_EVENT_DOWN;
        key_down.key_code = 0;
        key_down.physical_key = 0x43;
        key_down.unmodified_key = 0x43;
        key_down.code_point = 'c';
        key_down.should_insert_text = 1;
        if (!send_key(key_down, "key down c"))
            return false;
        solene_key_event key_up = key_down;
        key_up.type = SOLENE_KEY_EVENT_UP;
        key_up.should_insert_text = 0;
        if (!send_key(key_up, "key up c"))
            return false;
        if (!wait_ime([](InputMethodStateInfo const& ime) {
                return ime.enabled && ime.cursor_position == 3 && ime.text_before_cursor == "abc";
            }, "key insertion"))
            return false;

        // Committed IME text inserts and reports fresh state.
        solene_text_input_event commit {};
        commit.view_id = view_id;
        commit.type = SOLENE_TEXT_INPUT_COMMIT;
        commit.text = { "d", 1 };
        if (!send_text(commit, "commit d"))
            return false;
        if (!wait_ime([](InputMethodStateInfo const& ime) {
                return ime.enabled && ime.cursor_position == 4 && ime.text_before_cursor == "abcd";
            }, "committed d"))
            return false;

        // Marked text composes, and a commit replaces it.
        solene_text_input_event marked {};
        marked.view_id = view_id;
        marked.type = SOLENE_TEXT_INPUT_SET_MARKED;
        marked.text = { "e", 1 };
        if (!send_text(marked, "set marked e"))
            return false;
        if (!wait_ime([](InputMethodStateInfo const& ime) {
                return ime.enabled && ime.text_before_cursor == "abcde";
            }, "marked e"))
            return false;

        solene_text_input_event replace_marked {};
        replace_marked.view_id = view_id;
        replace_marked.type = SOLENE_TEXT_INPUT_COMMIT;
        replace_marked.text = { "f", 1 };
        if (!send_text(replace_marked, "commit f over marked text"))
            return false;
        if (!wait_ime([](InputMethodStateInfo const& ime) {
                return ime.enabled && ime.text_before_cursor == "abcdf";
            }, "replacement commit f"))
            return false;

        // Unmark pushes fresh state even with no composition in progress.
        size_t ime_count_before = 0;
        {
            std::lock_guard lock(state.mutex);
            ime_count_before = state.views.at(view_id).input_method_state_count;
        }
        solene_text_input_event unmark {};
        unmark.view_id = view_id;
        unmark.type = SOLENE_TEXT_INPUT_UNMARK;
        if (!send_text(unmark, "unmark"))
            return false;
        if (!wait_view(state, view_id, [ime_count_before](ViewState const& view) {
                return view.input_method_state_count > ime_count_before;
            }, 15s))
            return fail("unmark did not push input method state: " + describe_view(state, view_id));

        // Empty text input is accepted.
        solene_text_input_event empty_marked {};
        empty_marked.view_id = view_id;
        empty_marked.type = SOLENE_TEXT_INPUT_SET_MARKED;
        if (!send_text(empty_marked, "set empty marked text"))
            return false;
        solene_text_input_event empty_commit {};
        empty_commit.view_id = view_id;
        empty_commit.type = SOLENE_TEXT_INPUT_COMMIT;
        if (!send_text(empty_commit, "commit empty text"))
            return false;

        // Hiding the view drops system focus and input. A hidden view ignores focus and text input
        // commands; after it is shown again it stays blurred, its text-input value is unchanged and
        // focus can then be restored explicitly.
        request_id = next_request_id();
        status = solene_bridge_set_view_visible(bridge, request_id, view_id, 0);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "hide view"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "state:blur:hidden:abcdf";
            }, 15s))
            return fail("hidden view did not blur/update visibility: " + describe_view(state, view_id));

        solene_text_input_event hidden_commit {};
        hidden_commit.view_id = view_id;
        hidden_commit.type = SOLENE_TEXT_INPUT_COMMIT;
        hidden_commit.text = { "z", 1 };
        if (!send_text(hidden_commit, "commit text to hidden view"))
            return false;
        solene_text_input_event hidden_marked {};
        hidden_marked.view_id = view_id;
        hidden_marked.type = SOLENE_TEXT_INPUT_SET_MARKED;
        hidden_marked.text = { "q", 1 };
        if (!send_text(hidden_marked, "set marked text on hidden view"))
            return false;
        request_id = next_request_id();
        status = solene_bridge_set_view_focus(bridge, request_id, view_id, 1);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "focus hidden view"))
            return false;

        request_id = next_request_id();
        status = solene_bridge_set_view_visible(bridge, request_id, view_id, 1);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "show view"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "state:blur:visible:abcdf";
            }, 15s))
            return fail("hidden view regained focus or changed text while hidden: " + describe_view(state, view_id));

        request_id = next_request_id();
        status = solene_bridge_set_view_focus(bridge, request_id, view_id, 1);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "focus shown view"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "state:focus:visible:abcdf";
            }, 15s))
            return fail("shown view did not regain focus: " + describe_view(state, view_id));

        // Wheel events deliver deltaY to the page at the event position.
        solene_mouse_event wheel {};
        wheel.view_id = view_id;
        wheel.type = SOLENE_MOUSE_EVENT_WHEEL;
        wheel.x = 20.0f;
        wheel.y = 120.0f;
        wheel.wheel_delta_y = 80.0f;
        wheel.wheel_precision = SOLENE_WHEEL_DISCRETE;
        if (!send_mouse(wheel, "mouse wheel"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "wheel:80";
            }, 15s))
            return fail("wheel event was not delivered: " + describe_view(state, view_id));

        // Leave and cancel are accepted without crashing.
        solene_mouse_event leave = move;
        leave.type = SOLENE_MOUSE_EVENT_LEAVE;
        if (!send_mouse(leave, "mouse leave"))
            return false;
        solene_mouse_event cancel = move;
        cancel.type = SOLENE_MOUSE_EVENT_CANCEL;
        cancel.buttons = SOLENE_MOUSE_BUTTON_PRIMARY;
        if (!send_mouse(cancel, "mouse cancel"))
            return false;

        // Pen and touch pointers reach the page with their pointer types.
        solene_mouse_event pen_down {};
        pen_down.view_id = view_id;
        pen_down.type = SOLENE_MOUSE_EVENT_DOWN;
        pen_down.button = SOLENE_MOUSE_BUTTON_PRIMARY;
        pen_down.buttons = SOLENE_MOUSE_BUTTON_PRIMARY;
        pen_down.pointer_type = SOLENE_POINTER_PEN;
        pen_down.click_count = 1;
        pen_down.x = 10.0f;
        pen_down.y = 200.0f;
        if (!send_mouse(pen_down, "pen down"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "pointerdown:pen";
            }, 15s))
            return fail("pen down did not reach the page: " + describe_view(state, view_id));
        solene_mouse_event pen_up = pen_down;
        pen_up.type = SOLENE_MOUSE_EVENT_UP;
        pen_up.buttons = 0;
        if (!send_mouse(pen_up, "pen up"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "pointerup:pen";
            }, 15s))
            return fail("pen up did not reach the page: " + describe_view(state, view_id));

        solene_mouse_event touch_down = pen_down;
        touch_down.pointer_type = SOLENE_POINTER_TOUCH;
        touch_down.x = 30.0f;
        if (!send_mouse(touch_down, "touch down"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "pointerdown:touch";
            }, 15s))
            return fail("touch down did not reach the page: " + describe_view(state, view_id));
        solene_mouse_event touch_up = touch_down;
        touch_up.type = SOLENE_MOUSE_EVENT_UP;
        touch_up.buttons = 0;
        if (!send_mouse(touch_up, "touch up"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "pointerup:touch";
            }, 15s))
            return fail("touch up did not reach the page: " + describe_view(state, view_id));

        // The C API's MIDDLE and SECONDARY bits differ from LibWeb's: verify the page sees
        // the DOM middle and secondary buttons with the right bit values.
        solene_mouse_event middle_down {};
        middle_down.view_id = view_id;
        middle_down.type = SOLENE_MOUSE_EVENT_DOWN;
        middle_down.button = SOLENE_MOUSE_BUTTON_MIDDLE;
        middle_down.buttons = SOLENE_MOUSE_BUTTON_MIDDLE;
        middle_down.click_count = 1;
        middle_down.x = 10.0f;
        middle_down.y = 250.0f;
        if (!send_mouse(middle_down, "middle mouse down"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "mousedown:1:4";
            }, 15s))
            return fail("middle button mapped incorrectly: " + describe_view(state, view_id));
        solene_mouse_event middle_up = middle_down;
        middle_up.type = SOLENE_MOUSE_EVENT_UP;
        middle_up.buttons = 0;
        if (!send_mouse(middle_up, "middle mouse up"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "mouseup:1:0";
            }, 15s))
            return fail("middle button release mapped incorrectly: " + describe_view(state, view_id));

        // Move events test both swapped button bits without triggering a context menu.
        solene_mouse_event held_move = move;
        held_move.buttons = SOLENE_MOUSE_BUTTON_MIDDLE;
        if (!send_mouse(held_move, "move with middle held"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "mousemove:4";
            }, 15s))
            return fail("middle buttons bit mapped incorrectly: " + describe_view(state, view_id));

        held_move.buttons = SOLENE_MOUSE_BUTTON_SECONDARY;
        if (!send_mouse(held_move, "move with secondary held"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "mousemove:2";
            }, 15s))
            return fail("secondary buttons bit mapped incorrectly: " + describe_view(state, view_id));

        held_move.buttons = SOLENE_MOUSE_BUTTON_MIDDLE | SOLENE_MOUSE_BUTTON_SECONDARY;
        if (!send_mouse(held_move, "move with middle and secondary held"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "mousemove:6";
            }, 15s))
            return fail("combined middle/secondary buttons mask mapped incorrectly: " + describe_view(state, view_id));

        // Invalid event fields are command-level failures.
        auto expect_invalid_mouse = [&](solene_mouse_event const& event, std::string const& label) {
            auto command_request_id = next_request_id();
            auto command_status = solene_bridge_send_mouse_event(bridge, command_request_id, &event);
            return expect_send_reply(command_request_id, command_status, SOLENE_STATUS_INVALID_REQUEST, view_id, label);
        };
        auto expect_invalid_key = [&](solene_key_event const& event, std::string const& label) {
            auto command_request_id = next_request_id();
            auto command_status = solene_bridge_send_key_event(bridge, command_request_id, &event);
            return expect_send_reply(command_request_id, command_status, SOLENE_STATUS_INVALID_REQUEST, view_id, label);
        };
        auto expect_invalid_text = [&](solene_text_input_event const& event, std::string const& label) {
            auto command_request_id = next_request_id();
            auto command_status = solene_bridge_send_text_input(bridge, command_request_id, &event);
            return expect_send_reply(command_request_id, command_status, SOLENE_STATUS_INVALID_REQUEST, view_id, label);
        };

        solene_mouse_event bad_mouse = move;
        bad_mouse.type = 99;
        if (!expect_invalid_mouse(bad_mouse, "invalid mouse event type"))
            return false;

        bad_mouse = move;
        bad_mouse.x = std::numeric_limits<float>::quiet_NaN();
        if (!expect_invalid_mouse(bad_mouse, "nan mouse x"))
            return false;
        bad_mouse = move;
        bad_mouse.y = std::numeric_limits<float>::infinity();
        if (!expect_invalid_mouse(bad_mouse, "infinite mouse y"))
            return false;

        bad_mouse = move;
        bad_mouse.button = 32;
        if (!expect_invalid_mouse(bad_mouse, "invalid mouse button bit"))
            return false;
        bad_mouse = move;
        bad_mouse.type = SOLENE_MOUSE_EVENT_DOWN;
        bad_mouse.button = SOLENE_MOUSE_BUTTON_NONE;
        if (!expect_invalid_mouse(bad_mouse, "mouse press without a button"))
            return false;
        bad_mouse = move;
        bad_mouse.buttons = SOLENE_MOUSE_BUTTON_PRIMARY | 32u;
        if (!expect_invalid_mouse(bad_mouse, "invalid buttons mask"))
            return false;

        bad_mouse = wheel;
        bad_mouse.wheel_precision = 99;
        if (!expect_invalid_mouse(bad_mouse, "invalid wheel precision"))
            return false;
        bad_mouse = wheel;
        bad_mouse.scroll_phase = 99;
        if (!expect_invalid_mouse(bad_mouse, "invalid scroll phase"))
            return false;
        bad_mouse = wheel;
        bad_mouse.pointer_type = 99;
        if (!expect_invalid_mouse(bad_mouse, "invalid pointer type"))
            return false;
        bad_mouse = wheel;
        bad_mouse.wheel_delta_y = std::numeric_limits<float>::quiet_NaN();
        if (!expect_invalid_mouse(bad_mouse, "non-finite wheel delta"))
            return false;

        solene_key_event bad_key = key_down;
        bad_key.type = 99;
        if (!expect_invalid_key(bad_key, "invalid key event type"))
            return false;
        bad_key = key_down;
        bad_key.key_code = 0xFE;
        if (!expect_invalid_key(bad_key, "undefined key code"))
            return false;
        bad_key = key_down;
        bad_key.physical_key = 0xFE;
        if (!expect_invalid_key(bad_key, "undefined physical key"))
            return false;
        bad_key = key_down;
        bad_key.unmodified_key = 0x1FF;
        if (!expect_invalid_key(bad_key, "out-of-range unmodified key"))
            return false;
        bad_key = key_down;
        bad_key.code_point = 0xD800;
        if (!expect_invalid_key(bad_key, "surrogate code point"))
            return false;

        solene_text_input_event bad_text = commit;
        bad_text.type = 99;
        if (!expect_invalid_text(bad_text, "invalid text input type"))
            return false;
        bad_text = commit;
        bad_text.replacement_length = -1;
        if (!expect_invalid_text(bad_text, "negative replacement length"))
            return false;
        bad_text = commit;
        bad_text.text = { "\xFF", 1 };
        if (!expect_invalid_text(bad_text, "invalid UTF-8 text"))
            return false;
        // WTF-8 encoding of a lone surrogate U+D800 (ED A0 80) must also be rejected.
        bad_text = commit;
        bad_text.text = { "\xED\xA0\x80", 3 };
        if (!expect_invalid_text(bad_text, "WTF-8 lone surrogate text"))
            return false;

        if (!close_view_and_wait(bridge, state, view_id, "close input page view"))
            return false;
        std::cout << "input, cursor, IME and wheel checks passed\n";
    }

    // Clipboard round trip: set_clipboard_text is visible to page paste, and page copy
    // publishes SOLENE_EVENT_CLIPBOARD_CHANGED.
    {
        solene_status status;
        solene_request_id request_id;
        auto clipboard_url = server.url("/clipboard.html");
        solene_view_id view_id = 0;
        if (!create_view_and_wait(bridge, state, clipboard_url, 400, 300, view_id))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.loaded || view.load_failed || view.crashed;
            }, 30s))
            return fail("timed out loading clipboard page: " + describe_view(state, view_id));
        {
            bool failed = false;
            {
                std::lock_guard lock(state.mutex);
                auto const& view = state.views.at(view_id);
                failed = view.load_failed || view.crashed;
            }
            if (failed)
                return fail("clipboard page failed to load: " + describe_view(state, view_id));
        }

        request_id = next_request_id();
        status = solene_bridge_set_view_focus(bridge, request_id, view_id, 1);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "focus clipboard page"))
            return false;

        request_id = next_request_id();
        status = solene_bridge_set_clipboard_text(bridge, request_id, { "clipboard text", 14 });
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, 0, "set clipboard text"))
            return false;

        solene_mouse_event down {};
        down.view_id = view_id;
        down.type = SOLENE_MOUSE_EVENT_DOWN;
        down.button = SOLENE_MOUSE_BUTTON_PRIMARY;
        down.buttons = SOLENE_MOUSE_BUTTON_PRIMARY;
        down.click_count = 1;
        down.x = 20.0f;
        down.y = 20.0f;
        request_id = next_request_id();
        status = solene_bridge_send_mouse_event(bridge, request_id, &down);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "mouse down clipboard textarea"))
            return false;
        solene_mouse_event up = down;
        up.type = SOLENE_MOUSE_EVENT_UP;
        up.buttons = 0;
        request_id = next_request_id();
        status = solene_bridge_send_mouse_event(bridge, request_id, &up);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "mouse up clipboard textarea"))
            return false;

        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.input_method_state_count > 0 && view.input_method_state.enabled;
            }, 15s))
            return fail("clipboard textarea did not receive focus: " + describe_view(state, view_id));

        request_id = next_request_id();
        status = solene_bridge_paste_from_clipboard(bridge, request_id, view_id);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "paste clipboard text"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "value:clipboard text";
            }, 15s))
            return fail("page paste did not receive clipboard text: " + describe_view(state, view_id));

        auto clipboard_events_before = clipboard_event_count(state);
        request_id = next_request_id();
        status = solene_bridge_copy_selection(bridge, request_id, view_id);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "copy selected clipboard text"))
            return false;
        if (!wait_clipboard_event_count(state, clipboard_events_before + 1, 15s))
            return fail("copy_selection did not publish ClipboardChanged: " + describe_view(state, view_id));
        auto clipboard_event = clipboard_event_at(state, clipboard_events_before);
        if (!clipboard_event || clipboard_event->view_id != view_id || clipboard_event->text != "clipboard text")
            return fail("ClipboardChanged payload mismatch");

        // Pageless/invalid clipboard operations still produce the documented errors.
        request_id = next_request_id();
        status = solene_bridge_copy_selection(bridge, request_id, 999999);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_VIEW, 999999, "copy unknown view"))
            return false;

        if (!close_view_and_wait(bridge, state, view_id, "close clipboard view"))
            return false;
        std::cout << "clipboard checks passed\n";
    }

    // Page dialogs: alert, confirm, prompt (including invalid UTF-8 rejection and cancel).
    {
        solene_status status;
        solene_request_id request_id;
        size_t dialogs_before = dialog_count(state);
        request_id = next_request_id();
        status = solene_bridge_answer_dialog(bridge, request_id, 999999, 1, { nullptr, 0 });
        if (status != SOLENE_STATUS_OK)
            return fail("answer unknown dialog: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_REQUEST, 0, reply, "answer unknown dialog"))
            return false;

        auto dialog_url = server.url("/dialogs.html");
        solene_view_id view_id = 0;
        if (!create_view_and_wait(bridge, state, dialog_url, 400, 300, view_id))
            return false;
        if (!wait_dialog_count(state, dialogs_before + 1, 30s))
            return fail("timed out waiting for alert dialog: " + describe_view(state, view_id));
        auto alert = dialog_at(state, dialogs_before);
        if (!alert || alert->view_id != view_id || alert->type != SOLENE_DIALOG_ALERT
            || alert->message != "hello alert" || !alert->default_text.empty())
            return fail("alert dialog payload mismatch");
        request_id = next_request_id();
        status = solene_bridge_answer_dialog(bridge, request_id, alert->dialog_id, 0, { nullptr, 0 });
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "answer alert"))
            return false;

        if (!wait_dialog_count(state, dialogs_before + 2, 15s))
            return fail("timed out waiting for confirm dialog: " + describe_view(state, view_id));
        auto confirm = dialog_at(state, dialogs_before + 1);
        if (!confirm || confirm->view_id != view_id || confirm->type != SOLENE_DIALOG_CONFIRM
            || confirm->message != "are you sure?")
            return fail("confirm dialog payload mismatch");
        request_id = next_request_id();
        status = solene_bridge_answer_dialog(bridge, request_id, confirm->dialog_id, 1, { nullptr, 0 });
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "answer confirm"))
            return false;

        if (!wait_dialog_count(state, dialogs_before + 3, 15s))
            return fail("timed out waiting for prompt dialog: " + describe_view(state, view_id));
        auto prompt = dialog_at(state, dialogs_before + 2);
        if (!prompt || prompt->view_id != view_id || prompt->type != SOLENE_DIALOG_PROMPT
            || prompt->message != "your name?" || prompt->default_text != "Ada")
            return fail("prompt dialog payload mismatch");

        request_id = next_request_id();
        status = solene_bridge_answer_dialog(bridge, request_id, prompt->dialog_id, 1, { "\xFF", 1 });
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_INVALID_REQUEST, view_id, "reject invalid prompt UTF-8"))
            return false;
        request_id = next_request_id();
        status = solene_bridge_answer_dialog(bridge, request_id, prompt->dialog_id, 1, { "Grace", 5 });
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, view_id, "answer prompt"))
            return false;
        if (!wait_view(state, view_id, [](ViewState const& view) {
                return view.title == "dialogs:true:Grace";
            }, 15s))
            return fail("accept dialogs did not finish: " + describe_view(state, view_id));
        if (!close_view_and_wait(bridge, state, view_id, "close dialogs view"))
            return false;

        // Cancel confirm and prompt.
        size_t cancel_base = dialog_count(state);
        auto cancel_url = server.url("/dialogs-cancel.html");
        solene_view_id cancel_view_id = 0;
        if (!create_view_and_wait(bridge, state, cancel_url, 400, 300, cancel_view_id))
            return false;
        if (!wait_dialog_count(state, cancel_base + 1, 30s))
            return fail("timed out waiting for cancel confirm dialog: " + describe_view(state, cancel_view_id));
        auto cancel_confirm = dialog_at(state, cancel_base);
        if (!cancel_confirm || cancel_confirm->type != SOLENE_DIALOG_CONFIRM || cancel_confirm->message != "continue?")
            return fail("cancel confirm dialog payload mismatch");
        request_id = next_request_id();
        status = solene_bridge_answer_dialog(bridge, request_id, cancel_confirm->dialog_id, 0, { nullptr, 0 });
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, cancel_view_id, "cancel confirm"))
            return false;
        if (!wait_dialog_count(state, cancel_base + 2, 15s))
            return fail("timed out waiting for cancel prompt dialog: " + describe_view(state, cancel_view_id));
        auto cancel_prompt = dialog_at(state, cancel_base + 1);
        if (!cancel_prompt || cancel_prompt->type != SOLENE_DIALOG_PROMPT || cancel_prompt->message != "your name?")
            return fail("cancel prompt dialog payload mismatch");
        request_id = next_request_id();
        status = solene_bridge_answer_dialog(bridge, request_id, cancel_prompt->dialog_id, 0, { "ignored", 7 });
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, cancel_view_id, "cancel prompt"))
            return false;
        if (!wait_view(state, cancel_view_id, [](ViewState const& view) {
                return view.title == "dialogs-cancel:false:none";
            }, 15s))
            return fail("cancelled dialogs did not finish: " + describe_view(state, cancel_view_id));
        if (!close_view_and_wait(bridge, state, cancel_view_id, "close cancel dialogs view"))
            return false;
        std::cout << "dialog checks passed\n";
    }

    // Suppressed popup dialogs/clipboard/close events must not escape before the host accepts.
    {
        size_t popups_before = popup_count(state);
        size_t dialogs_before = dialog_count(state);
        size_t clipboard_before = clipboard_event_count(state);
        auto alert_requests_before = server.response_complete_count("/popup-dialog-before-alert");
        auto opener_url = server.url("/popup-dialog-opener.html");
        solene_view_id opener_id = 0;
        if (!create_view_and_wait(bridge, state, opener_url, 400, 300, opener_id))
            return false;
        if (!wait_popup_count(state, popups_before + 1, 20s))
            return fail("timed out waiting for suppressed dialog popup request: " + describe_view(state, opener_id));
        auto dialog_popup = popup_at(state, popups_before);
        if (!dialog_popup)
            return fail("missing suppressed dialog popup request");
        if (!server.wait_for_response_complete_count("/popup-dialog-before-alert", alert_requests_before + 1, 15s))
            return fail("popup dialog page did not reach alert (copy or script failed)");
        // The synchronous XHR after the copy proves the script reached the pre-alert point;
        // the short wait lets the renderer enter the alert so the old leak path is exercised.
        std::this_thread::sleep_for(100ms);
        if (dialog_count(state) != dialogs_before)
            return fail("suppressed popup emitted DIALOG_REQUESTED before accept/reject");
        if (clipboard_event_count(state) != clipboard_before)
            return fail("suppressed popup emitted CLIPBOARD_CHANGED before accept/reject");
        auto request_id = next_request_id();
        auto status = solene_bridge_answer_popup(bridge, request_id, dialog_popup->popup_id, 0);
        if (status != SOLENE_STATUS_OK)
            return fail("reject suppressed dialog popup: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, 0, reply, "reject suppressed dialog popup"))
            return false;
        if (!close_view_and_wait(bridge, state, opener_id, "close suppressed dialog opener"))
            return false;
        if (dialog_count(state) != dialogs_before)
            return fail("rejected suppressed popup leaked a dialog event");
        if (clipboard_event_count(state) != clipboard_before)
            return fail("rejected suppressed popup leaked a clipboard event");

        // Accepting a popup with a queued dialog, clipboard write and focused input replays all of them.
        popups_before = popup_count(state);
        dialogs_before = dialog_count(state);
        clipboard_before = clipboard_event_count(state);
        auto queued_ready_before = server.response_complete_count("/popup-queued-ready");
        auto queued_opener_url = server.url("/popup-queued-opener.html");
        solene_view_id queued_opener_id = 0;
        if (!create_view_and_wait(bridge, state, queued_opener_url, 400, 300, queued_opener_id))
            return false;
        if (!wait_popup_count(state, popups_before + 1, 20s))
            return fail("timed out waiting for queued popup request: " + describe_view(state, queued_opener_id));
        auto queued_popup = popup_at(state, popups_before);
        if (!queued_popup)
            return fail("missing queued popup request");
        if (!server.wait_for_response_complete_count("/popup-queued-ready", queued_ready_before + 1, 15s))
            return fail("queued popup did not reach its pre-alert state (copy failed?)");
        if (dialog_count(state) != dialogs_before || clipboard_event_count(state) != clipboard_before
            || state.unexpected_view_events != 0) {
            return fail("suppressed queued popup leaked events before accept");
        }
        request_id = next_request_id();
        status = solene_bridge_answer_popup(bridge, request_id, queued_popup->popup_id, 1);
        if (status != SOLENE_STATUS_OK)
            return fail("accept queued popup: command returned " + std::to_string(status));
        if (!expect_reply(state, request_id, SOLENE_STATUS_OK, 0, reply, "accept queued popup"))
            return false;
        auto accepted_id = reply.created_view_id;
        if (accepted_id == 0)
            return fail("accepted queued popup reply carried no view id");
        if (!wait_dialog_count(state, dialogs_before + 1, 15s))
            return fail("queued popup dialog was not replayed after accept");
        auto replayed_dialog = dialog_at(state, dialogs_before);
        if (!replayed_dialog || replayed_dialog->view_id != accepted_id
            || replayed_dialog->type != SOLENE_DIALOG_ALERT
            || replayed_dialog->message != "queued popup alert") {
            return fail("replayed popup dialog payload mismatch");
        }
        if (!wait_clipboard_event_count(state, clipboard_before + 1, 15s))
            return fail("queued popup clipboard write was not replayed after accept");
        auto replayed_clipboard = clipboard_event_at(state, clipboard_before);
        if (!replayed_clipboard || replayed_clipboard->view_id != accepted_id
            || replayed_clipboard->text != "queued popup clipboard") {
            return fail("replayed popup clipboard payload mismatch");
        }
        if (!wait_view(state, accepted_id, [](ViewState const& view) {
                return view.input_method_state_count > 0 && view.input_method_state.enabled;
            }, 15s))
            return fail("queued popup input-method state was not replayed after accept: " + describe_view(state, accepted_id));
        request_id = next_request_id();
        status = solene_bridge_answer_dialog(bridge, request_id, replayed_dialog->dialog_id, 1, { nullptr, 0 });
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, accepted_id, "answer replayed popup dialog"))
            return false;
        if (!wait_view(state, accepted_id, [](ViewState const& view) {
                return view.loaded || view.load_failed;
            }, 15s))
            return fail("queued popup did not finish loading after alert: " + describe_view(state, accepted_id));
        if (!close_view_and_wait(bridge, state, accepted_id, "close accepted queued popup"))
            return false;
        if (!close_view_and_wait(bridge, state, queued_opener_id, "close queued popup opener"))
            return false;

        // A popup requested while the opener is still suppressed is dropped, not exposed.
        popups_before = popup_count(state);
        auto nested_after_before = server.request_count("/popup-nested-after");
        auto nested_opener_url = server.url("/popup-nested-opener.html");
        solene_view_id nested_opener_id = 0;
        if (!create_view_and_wait(bridge, state, nested_opener_url, 400, 300, nested_opener_id))
            return false;
        if (!wait_popup_count(state, popups_before + 1, 20s))
            return fail("timed out waiting for nested-popup outer request: " + describe_view(state, nested_opener_id));
        if (!server.wait_for_request_count("/popup-nested-after", nested_after_before + 1, 15s))
            return fail("nested popup outer page did not run window.open");
        if (popup_count(state) != popups_before + 1 || state.unexpected_view_events != 0)
            return fail("suppressed popup leaked a nested popup request");
        auto nested_popup = popup_at(state, popups_before);
        if (!nested_popup)
            return fail("missing nested popup request");
        request_id = next_request_id();
        status = solene_bridge_answer_popup(bridge, request_id, nested_popup->popup_id, 0);
        if (!expect_send_reply(request_id, status, SOLENE_STATUS_OK, 0, "reject nested popup outer"))
            return false;
        if (!close_view_and_wait(bridge, state, nested_opener_id, "close nested popup opener"))
            return false;

        // A suppressed popup that closes itself before the host answers is discarded silently.
        popups_before = popup_count(state);
        auto ping_requests_before = server.request_count("/popup-self-close-ping");
        auto self_opener_url = server.url("/popup-self-close-opener.html");
        solene_view_id self_opener_id = 0;
        if (!create_view_and_wait(bridge, state, self_opener_url, 400, 300, self_opener_id))
            return false;
        if (!wait_popup_count(state, popups_before + 1, 20s))
            return fail("timed out waiting for self-closing popup request: " + describe_view(state, self_opener_id));
        auto self_popup = popup_at(state, popups_before);
        if (!self_popup)
            return fail("missing self-closing popup request");
        (void)server.wait_for_request_count("/popup-self-close-ping", ping_requests_before + 1, 2s);
        // Answer might race the deferred close; either an unknown-popup error or dropping it is fine,
        // but no event for the unexposed view ID may ever have reached the host.
        request_id = next_request_id();
        status = solene_bridge_answer_popup(bridge, request_id, self_popup->popup_id, 0);
        if (status != SOLENE_STATUS_OK)
            return fail("answer self-closing popup: command returned " + std::to_string(status));
        if (!wait_reply(state, request_id, reply))
            return fail("answer self-closing popup: timed out waiting for reply");
        if (reply.status != SOLENE_STATUS_OK && reply.status != SOLENE_STATUS_INVALID_REQUEST)
            return fail("answer self-closing popup: unexpected " + reply_text(reply));
        if (!close_view_and_wait(bridge, state, self_opener_id, "close self-close opener"))
            return false;
        std::cout << "suppressed popup event checks passed\n";
    }

    // Pending dialog map cleanup when a view closes or crashes.
    {
        auto alert_url = server.url("/dialog-alert-only.html");
        solene_view_id alert_view = 0;
        size_t dialogs_before = dialog_count(state);
        if (!create_view_and_wait(bridge, state, alert_url, 400, 300, alert_view))
            return false;
        if (!wait_dialog_count(state, dialogs_before + 1, 20s))
            return fail("timed out waiting for alert on closing view: " + describe_view(state, alert_view));
        auto alert = dialog_at(state, dialogs_before);
        if (!alert)
            return fail("missing alert dialog on closing view");
        if (!close_view_and_wait(bridge, state, alert_view, "close view with pending dialog"))
            return false;
        auto request_id = next_request_id();
        auto status = solene_bridge_answer_dialog(bridge, request_id, alert->dialog_id, 1, { nullptr, 0 });
        if (status != SOLENE_STATUS_OK)
            return fail("answer dialog after view close: command returned " + std::to_string(status));
        ReplyInfo reply;
        if (!expect_reply(state, request_id, SOLENE_STATUS_INVALID_REQUEST, 0, reply, "answer dialog after view close"))
            return false;
    }

    // Outgoing title strings must be well-formed UTF-8 even for lone surrogates in page titles.
    {
        auto wtf8_url = server.url("/wtf8.html");
        solene_view_id wtf8_view = 0;
        if (!create_view_and_wait(bridge, state, wtf8_url, 400, 300, wtf8_view))
            return false;
        if (!wait_view(state, wtf8_view, [](ViewState const& view) {
                return view.loaded && view.title == "\xEF\xBF\xBD";
            }, 20s))
            return fail("lone surrogate title was not encoded as well-formed UTF-8: " + describe_view(state, wtf8_view));
        if (!close_view_and_wait(bridge, state, wtf8_view, "close UTF-8 title view"))
            return false;
    }

    // Twenty loaded tabs survive until shutdown and all report ViewClosed.
    {
        std::vector<solene_view_id> tab_views;
        auto tab_url = server.url("/tab.html");
        for (int i = 0; i < 20; ++i) {
            solene_view_id tab_view = 0;
            if (!create_view_and_wait(bridge, state, tab_url, 400, 300, tab_view))
                return false;
            tab_views.push_back(tab_view);
        }
        for (auto tab_view : tab_views) {
            if (!wait_view(state, tab_view, [](ViewState const& view) {
                    return view.loaded || view.load_failed || view.crashed || view.closed;
                }, 30s))
                return fail("timed out loading one of 20 tabs: " + describe_view(state, tab_view));
            bool failed = false;
            {
                std::lock_guard lock(state.mutex);
                auto const& view = state.views.at(tab_view);
                failed = view.load_failed || view.crashed || view.closed;
            }
            if (failed)
                return fail("one of 20 tabs failed before shutdown: " + describe_view(state, tab_view));
        }
        std::cout << "20-tab shutdown set up\n";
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

    // Leave a suppressed popup unanswered across shutdown; it must not emit ViewClosed for an unexposed ID.
    {
        auto popups_before = popup_count(state);
        auto pending_opener_url = server.url("/opener-loaded.html");
        solene_view_id pending_opener_id = 0;
        if (!create_view_and_wait(bridge, state, pending_opener_url, 400, 300, pending_opener_id))
            return false;
        if (!wait_popup_count(state, popups_before + 1, 20s))
            return fail("timed out waiting for shutdown-pending popup request");
    }

    if (state.unexpected_view_events != 0)
        return fail("received events for unexposed view IDs: " + std::to_string(state.unexpected_view_events));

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

    TestState state;
    solene_bridge_options options {};
    options.api_version = SOLENE_BRIDGE_API_VERSION;
    options.mode = SOLENE_BRIDGE_MODE_SMOKE_TEST;

    solene_bridge* bridge = nullptr;
    auto create_status = solene_bridge_create(&options, &event_callback, &state, &bridge);
    if (create_status != SOLENE_STATUS_OK || !bridge) {
        std::cerr << "FAIL: solene_bridge_create returned " << create_status << '\n';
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

        // While this process is still alive, shutdown must have left no helper or zygote children.
        auto descendants = find_descendant_processes();
        if (!descendants.empty()) {
            std::string message = "shutdown left child processes:";
            for (auto const& process : descendants)
                message += " " + std::to_string(process.pid) + "(" + process.comm + ",ppid=" + std::to_string(process.ppid) + ")";
            ok = fail(message);
        }

        // No event for an unexposed view may have arrived during shutdown, including suppressed popups.
        {
            std::lock_guard lock(state.mutex);
            if (state.unexpected_view_events != 0) {
                ok = fail("received events for unexposed view IDs during shutdown: "
                    + std::to_string(state.unexpected_view_events));
            }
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

    std::cout << (ok ? "bridge smoke test passed\n" : "bridge smoke test failed\n");
    return ok ? 0 : 1;
}
