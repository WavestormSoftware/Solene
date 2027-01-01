// The pages bridge-smoke loads, on a server of its own.
#pragma once

#include <arpa/inet.h>
#include <netinet/in.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

#include <algorithm>
#include <atomic>
#include <cerrno>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cstring>
#include <map>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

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
        std::chrono::milliseconds timeout = std::chrono::milliseconds(30000))
    {
        return wait_for_activity(path, timeout, [count](Activity const& activity) {
            return activity.requests >= count;
        });
    }

    bool wait_for_response_started_count(std::string const& path, size_t count,
        std::chrono::milliseconds timeout = std::chrono::milliseconds(30000))
    {
        return wait_for_activity(path, timeout, [count](Activity const& activity) {
            return activity.responses_started >= count;
        });
    }

    bool wait_for_response_complete_count(std::string const& path, size_t count,
        std::chrono::milliseconds timeout = std::chrono::milliseconds(30000))
    {
        return wait_for_activity(path, timeout, [count](Activity const& activity) {
            return activity.responses_completed >= count;
        });
    }

    bool wait_for_chunk_count(std::string const& path, size_t count,
        std::chrono::milliseconds timeout = std::chrono::milliseconds(30000))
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
            std::this_thread::sleep_for(std::chrono::milliseconds(50));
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
                "try { var y = new XMLHttpRequest(); y.open('GET', '/popup-dialog-after-alert', false); y.send(); } catch (e) {}"
                "</script></body>");
            return;
        }
        if (path == "/popup-dialog-before-alert" || path == "/popup-dialog-after-alert") {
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
                "<!DOCTYPE html><title>Popup Self Close Opener</title><script>"
                "const w = window.open('/popup-self-close.html');"
                "const timer = setInterval(() => {"
                "  if (w && w.closed) {"
                "    clearInterval(timer);"
                "    try { var x = new XMLHttpRequest(); x.open('GET', '/popup-self-close-observed', false); x.send(); } catch (e) {}"
                "  }"
                "}, 20);"
                "</script>");
            return;
        }
        if (path == "/popup-self-close-observed") {
            (void)send_html(path, client_fd, "ok");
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
        if (path == "/history.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>History</title><script>"
                "onload = () => setTimeout(() => {"
                "history.pushState({}, '', location.href);"
                "location.hash = 'end';"
                "document.title = 'entries:' + history.length;"
                "}, 0);"
                "</script>");
            return;
        }
        if (path == "/animate.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Animate</title>"
                "<style>html,body{margin:0;height:100%}body{background:#123}</style><script>"
                "let n = 0;"
                "const tick = () => {"
                "  n++;"
                "  document.body.style.background = n % 2 ? '#123' : '#321';"
                "  requestAnimationFrame(tick);"
                "};"
                "requestAnimationFrame(tick);"
                "</script>");
            return;
        }
        if (path == "/mouse-events.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Mouse Events</title>"
                "<style>html,body{margin:0;padding:0}#target{position:fixed;left:0;top:0;width:200px;height:100px;background:#ddd}</style>"
                "<div id=\"target\"></div><script>"
                "const log = [];"
                "const pre = [];"
                "window.__mouseLog = log;"
                "for (const name of ['mousemove','mouseover','pointermove','pointerover']) {"
                "  window.addEventListener(name, () => { pre.push(name); if (log.length === 0) document.title = 'pre:' + pre.join(','); }, true);"
                "}"
                "for (const name of ['mouseout','mouseleave','pointerout','pointerleave','pointercancel']) {"
                "  window.addEventListener(name, () => { log.push(name); document.title = 'events:' + log.join(','); }, true);"
                "}"
                "</script>");
            return;
        }
        if (path == "/screen.html") {
            (void)send_html(path, client_fd,
                "<!DOCTYPE html><title>Screen</title><script>"
                "document.title = 'screen:' + screen.width + 'x' + screen.height;"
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
                "field.addEventListener('input', (e) => { if (e.isComposing) document.title = 'composing:' + field.value; });"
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
