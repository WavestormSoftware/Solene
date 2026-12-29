// Checks the commands and events around a page: what it shows, what it asks for, sites, data and downloads.
// What needs the patched engine must say so on a stock one, and work on a patched one.
#include "client.h"

#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <csignal>
#include <filesystem>
#include <fstream>
#include <functional>
#include <iostream>
#include <iterator>
#include <map>
#include <mutex>
#include <optional>
#include <thread>
#include <vector>

#if __has_include(<LibWebView/HostHooks.h>)
constexpr bool PATCHED = true;
#else
constexpr bool PATCHED = false;
#endif

namespace {

using namespace std::chrono_literals;
using namespace solene::client;
using solene::protocol::EngineError;
using solene::protocol::EngineReply;
namespace protocol = solene::protocol;

[[noreturn]] void fail(std::string const& message)
{
    std::cerr << "FAIL: " << message << std::endl;
    // The engine thread still runs, so skip the destructors.
    ::_exit(1);
}

void check(bool ok, std::string const& message)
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

    static void on_event(void* user_data, uint8_t const* message, size_t length, int const*, size_t, void const*, size_t)
    {
        auto& self = *static_cast<Host*>(user_data);
        auto decoded = protocol::decode_event({ message, length });
        check(!decoded.is_error(), "an event does not decode");
        auto event = decoded.release_value();
        if (auto const* frame = event.get_pointer<events::FrameReady>()) {
            solene_bridge_release_frame(self.m_bridge, frame->view_id, frame->frame_id);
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

// A page that does not load says why.
void check_failures(Host& host, Server& server)
{
    auto view = host.open(server.url("/other"));
    DeadPort closed { false };
    DeadPort no_tls { true };
    for (auto const& [url, reason] : std::vector<std::pair<std::string, std::string>> {
             { "http://127.0.0.1:1/", "Request was blocked" },
             { "http://" + closed.address(), "Unable to connect" },
             { "http://nobody.invalid/", "Unable to resolve host" },
             { "https://" + no_tls.address(), "SSL handshake failed" },
             { server.url("/broken"), "HTTP error: 500 Broken" },
         }) {
        host.mark();
        host.run_ok("navigate", commands::Navigate { .view_id = view, .url = text(url) });
        auto message = to_std(host.expect<events::LoadFailed>("the failure of " + url).message);
        check(message == reason, url + " failed with: " + message);
        check(host.count<events::LoadFailed>() == 1, "a failure was reported twice");
    }
    host.run_ok("rules", commands::SetBlockRules { .rules = "/broken$document\n"_string });
    host.mark();
    host.run_ok("navigate", commands::Navigate { .view_id = view, .url = text(server.url("/broken")) });
    auto message = to_std(host.expect<events::LoadFailed>("the blocked page").message);
    check(message == "Blocked by the content blocker", "a blocked page failed with: " + message);
    host.run_ok("no rules", commands::SetBlockRules {});
    host.go(view, server.url("/other"));
    host.run_ok("close", commands::CloseView { .view_id = view });
}

char const* const FEATURES_PAGE = R"html(<!doctype html><title>Features</title>
<link rel="icon" href="/icon.svg"><meta name="theme-color" content="#336699">
<style>body{margin:0} body>*{position:fixed;left:0;width:200px;height:40px;margin:0;box-sizing:border-box}</style>
<a href="/other" title="A tip" style="top:0;display:block">link</a>
<select style="top:50px" onchange="document.title='select:'+value"><option value=a>One<option value=b disabled>Two
<optgroup label=More><option value=c>Three</optgroup></select>
<input type=color value="#102030" style="top:100px" oninput="document.title='color:'+value">
<button style="top:150px" onclick="day.showPicker()">day</button>
<input id=day type=date value="2026-01-02" min="2026-01-01" style="top:300px" onchange="document.title='date:'+value">
<button style="top:200px" onclick="document.documentElement.requestFullscreen()">full</button>
<button style="top:250px" onclick="onbeforeunload=e=>e.preventDefault(); document.title='guarded'">guard</button>
<script>document.onfullscreenchange=()=>document.title='fullscreen:'+!!document.fullscreenElement</script>)html";

char const* const DATA_PAGE = R"html(<!doctype html><title>Data</title><script>
document.title = 'had:' + document.cookie + ':' + localStorage.getItem('k');
document.cookie = 'a=1; path=/; max-age=9999'; localStorage.setItem('k', 'v');</script>)html";

char const* const NOTIFY_PAGE = R"html(<!doctype html><title>Notify</title><script>
const n = new Notification('Hello', { body: 'there' });
n.onshow = () => document.title = 'shown'; n.onclick = () => document.title = 'clicked';
n.onclose = () => document.title += '+closed';</script>)html";

void check_page_features(Host& host, Server& server)
{
    auto url = server.url("/features");
    auto view = host.open(url);
    auto icon = host.expect<events::FaviconChanged>("the favicon", [](auto const& event) { return !event.png.is_empty(); });
    check(icon.png.size() > 8 && icon.png[1] == 'P' && icon.png[2] == 'N' && icon.png[3] == 'G', "the favicon is not a PNG");
    host.expect<events::ThemeColorChanged>("the theme color", [](auto const& event) { return event.color == 0x336699u; });

    host.move(view, 20, 10);
    host.expect<events::LinkHovered>("a link under the pointer", [&](auto const& event) { return event.url.has_value() && to_std(*event.url) == server.url("/other"); });
    host.expect<events::TooltipChanged>("the tooltip", [](auto const& event) { return event.text.has_value() && *event.text == "A tip"sv; });
    host.move(view, 400, 400);
    host.expect<events::LinkHovered>("no link under the pointer", [](auto const& event) { return !event.url.has_value(); });

    host.run_invalid("an answer without a select", commands::AnswerSelect { .view_id = view, .id = 1 });
    host.click(view, 20, 70);
    auto select = host.expect<events::SelectRequested>("the select").value;
    check(select.items.size() == 3 && select.items[0].selected && select.items[1].disabled && select.items[2].group == "More"sv, "wrong select items");
    check(select.x == 0 && select.y == 90 && select.min_width == 200, "wrong select position");
    host.run_ok("select answer", commands::AnswerSelect { .view_id = view, .id = select.items[2].id });
    host.title(view, "select:c");

    host.click(view, 20, 120);
    check(host.expect<events::ColorRequested>("the color picker").color == 0x102030, "wrong first color");
    host.run_invalid("a color out of range", commands::AnswerColor { .view_id = view, .color = 0x1000000, .done = true });
    host.run_ok("color preview", commands::AnswerColor { .view_id = view, .color = 0x112233, .done = false });
    host.title(view, "color:#112233");
    host.run_ok("color answer", commands::AnswerColor { .view_id = view, .color = 0x445566, .done = true });
    host.title(view, "color:#445566");
    host.run_invalid("an answer to a closed color picker", commands::AnswerColor { .view_id = view, .color = 1, .done = true });

    host.click(view, 20, 170);
    auto date = host.expect<events::DateRequested>("the date picker").value;
    check(date.kind == protocol::DateInputKind::Date && date.value == "2026-01-02"sv && date.min == "2026-01-01"sv, "wrong date request");
    host.run_ok("date answer", commands::AnswerDate { .view_id = view, .value = "2026-03-04"_string });
    host.title(view, "date:2026-03-04");

    host.click(view, 20, 220);
    host.expect<events::FullscreenChanged>("fullscreen", [](auto const& event) { return event.fullscreen; });
    host.title(view, "fullscreen:true");
    host.run_ok("leaving fullscreen", commands::ExitFullscreen { .view_id = view });
    host.expect<events::FullscreenChanged>("the end of fullscreen", [](auto const& event) { return !event.fullscreen; });

    host.run_ok("zoom", commands::SetZoom { .view_id = view, .zoom = 1.5 });
    host.expect<events::ZoomChanged>("the zoom", [](auto const& event) { return event.zoom == 1.5; });
    host.run_invalid("a zoom of nothing", commands::SetZoom { .view_id = view, .zoom = 0 });
    host.run_ok("zoom back", commands::SetZoom { .view_id = view, .zoom = 1 });
    host.run_ok("mute", commands::SetMuted { .view_id = view, .muted = true });
    host.expect<events::IndicatorsChanged>("muted", [](auto const& event) { return event.indicators.muted; });
    host.run_invalid("media without media", commands::MediaCommand { .view_id = view, .action = protocol::MediaCommand::Play });
    host.run_patched("volume", commands::SetVolume { .view_id = view, .volume = 0.5 });
    host.run_invalid("a volume of two", commands::SetVolume { .view_id = view, .volume = 2 });

    auto before = server.requests("/features").size();
    host.mark();
    host.run_ok("hard reload", commands::HardReload { .view_id = view });
    host.loaded(view, url);
    check(server.requests("/features").size() == before + 1, "a hard reload did not ask the server");

    // The page asks before it goes. Only a page the user touched may.
    host.click(view, 20, 270);
    host.title(view, "guarded");
    host.mark();
    host.run_ok("navigate away", commands::Navigate { .view_id = view, .url = text(server.url("/other")) });
    auto question = [&] { return host.expect<events::DialogRequested>("the question before leaving", [](auto const& event) { return event.kind == protocol::DialogKind::BeforeUnload; }).dialog_id; };
    host.run_ok("stay", commands::AnswerDialog { .dialog_id = question(), .accept = false });
    host.mark();
    host.run_ok("navigate away again", commands::Navigate { .view_id = view, .url = text(server.url("/other")) });
    host.run_ok("leave", commands::AnswerDialog { .dialog_id = question(), .accept = true });
    host.loaded(view, server.url("/other"));
    host.expect<events::ThemeColorChanged>("no theme color any more", [](auto const& event) { return !event.color.has_value(); });

    auto request = host.run_ok("view history", commands::GetViewHistory { .view_id = view });
    auto history = host.expect<events::ViewHistory>("the history", [&](auto const& event) { return event.request_id == request; });
    check(history.entries.size() == 2 && history.position == 1 && to_std(history.entries[0].url) == url && history.entries[1].title == "Other"sv, "wrong history");
    host.run_ok("close", commands::CloseView { .view_id = view });
}

std::string read_file(std::string const& path)
{
    std::ifstream file(path, std::ios::binary);
    return { std::istreambuf_iterator<char>(file), {} };
}

void check_page_contents(Host& host, Server& server, std::string const& directory)
{
    auto view = host.open(server.url("/other"));
    u64 request = 0;
    auto is_ours = [&](auto const& event) { return event.request_id == request; };

    if (host.run_patched("screenshot", commands::Screenshot { .view_id = view }, &request)) {
        auto shot = host.expect<events::ScreenshotReady>("the screenshot", is_ours);
        check(shot.width == 800 && shot.height == 600 && shot.png.size() > 8 && shot.png[1] == 'P', "wrong screenshot");
    }
    if (host.run_patched("area screenshot", commands::Screenshot { .view_id = view, .rect = Array<f32, 4> { 10, 10, 50, 40 } }, &request)) {
        auto shot = host.expect<events::ScreenshotReady>("the area", is_ours);
        check(shot.width == 50 && shot.height == 40, "wrong area");
    }
    if (host.run_patched("page source", commands::GetPageSource { .view_id = view }, &request))
        check(host.expect<events::PageSource>("the source", is_ours).source.contains("<title>Other"sv), "wrong source");
    if (host.run_patched("script", commands::RunScript { .view_id = view, .source = "1 + 1"_string }, &request))
        check(host.expect<events::ScriptResult>("the result", is_ours).json == "2"_string, "wrong result");

    protocol::PrintOptions print { .path = text(directory + "/page.pdf"), .paper_width = 210, .paper_height = 297, .scale = 1 };
    if (host.run_patched("print", commands::PrintToPdf { .view_id = view, .options = print }))
        check(read_file(directory + "/page.pdf").starts_with("%PDF-"), "no PDF was written");
    print.path = "page.pdf"_string;
    host.run_invalid("a relative PDF path", commands::PrintToPdf { .view_id = view, .options = print });
    print.path = text(directory + "/pages.pdf");
    print.pages = "1-2"_string;
    auto refused = host.run(commands::PrintToPdf { .view_id = view, .options = print });
    check(refused.has_value() && refused->value.has<EngineError::Unsupported>(), "page ranges were silently ignored");

    host.go(view, server.url("/features"));
    if (host.run_patched("snapshot", commands::SnapshotView { .view_id = view }, &request)) {
        auto snapshot = host.expect<events::ViewSnapshot>("the snapshot", is_ours);
        check(!snapshot.state.is_empty(), "empty snapshot");
        host.mark();
        host.post(commands::CreateView { .options = { .url = text(server.url("/data")), .viewport = { 800, 600, 1.0f }, .state = snapshot.state } });
        host.expect<events::HistoryChanged>("the restored history", [](auto const& event) { return event.length == 2 && event.position == 1; });
        host.expect<events::LoadFinished>("the restored page", [&](auto const& event) { return to_std(event.url) == server.url("/features"); });
    }
    // Bytes that are no snapshot must not keep a view from opening its address.
    host.mark();
    host.post(commands::CreateView { .options = { .url = text(server.url("/other")), .viewport = { 800, 600, 1.0f }, .state = Vector<u8> { 1, 2, 3 } } });
    host.expect<events::LoadFinished>("the page of a broken snapshot", [&](auto const& event) { return to_std(event.url) == server.url("/other"); });
    host.run_ok("close", commands::CloseView { .view_id = view });
}

void check_sites(Host& host, Server& server)
{
    auto view = host.open(server.url("/data"));
    host.title(view, "had::null");
    host.go(view, server.url("/data"));
    host.title(view, "had:a=1:v");

    auto request = host.run_ok("site info", commands::GetSiteInfo { .view_id = view });
    auto info = host.expect<events::SiteInfoResult>("the site info", [&](auto const& event) { return event.request_id == request; }).info;
    check(info.connection.state == protocol::ConnectionState::NotSecure && info.cookies == 1 && info.stored_bytes > 0, "wrong site info");
    request = host.run_ok("site list", commands::ListSiteData {});
    auto sites = host.expect<events::SiteDataResult>("the sites", [&](auto const& event) { return event.request_id == request; }).sites;
    check(sites.size() == 1 && sites[0].site == "127.0.0.1"sv && sites[0].cookies == 1, "wrong site list");

    host.run_ok("forgetting another site", commands::ClearSite { .site = "example.com"_string });
    host.go(view, server.url("/data"));
    host.title(view, "had:a=1:v");
    host.run_ok("forgetting the site", commands::ClearSite { .site = "127.0.0.1"_string });
    host.go(view, server.url("/data"));
    host.title(view, "had::null");
    host.run_ok("clearing everything", commands::ClearData { .options = { .cookies_and_storage = true, .cache = true, .history = true, .downloads = true } });
    host.go(view, server.url("/data"));
    host.title(view, "had::null");

    host.run_ok("a permission", commands::SetSitePermission { .origin = text(server.url("")), .permission = protocol::PermissionKind::Notifications, .setting = protocol::PermissionSetting::Allow });
    host.run_invalid("a permission for nothing", commands::SetSitePermission { .origin = "nothing"_string });
    host.go(view, server.url("/notify"));
    auto shown = host.expect<events::NotificationShown>("the notification").value;
    check(shown.title == "Hello"sv && shown.body == "there"sv && shown.view_id == view, "wrong notification");
    host.title(view, "shown");
    host.run_ok("a click on it", commands::ClickNotification { .notification_id = shown.notification_id });
    host.title(view, "clicked");
    host.title(view, "clicked+closed");
    host.run_ok("close", commands::CloseView { .view_id = view });
}

void check_preferences_and_blocking(Host& host, Server& server)
{
    protocol::Preferences preferences {
        .languages = { "nl"_string },
        .page_scheme = protocol::PageScheme::Dark,
        .autoplay = protocol::AutoplayMode::BlockAll,
        .global_privacy_control = true,
        .javascript = true,
        .default_zoom = 1.0,
        .content_blocking = true,
    };
    host.run_ok("preferences", commands::SetPreferences { .preferences = preferences });
    auto view = host.open(server.url("/blocking"));
    host.title(view, "dark:script ran");
    auto headers = server.requests("/blocking").back();
    check(headers.find("Accept-Language: nl") != std::string::npos, "the language was not sent: " + headers);
    check(headers.find("Sec-GPC: 1") != std::string::npos, "the privacy signal was not sent: " + headers);

    host.run_ok("own rules", commands::SetBlockRules { .rules = "/ad.js\n"_string });
    host.go(view, server.url("/blocking"));
    host.title(view, "dark:blocked");
    auto blocked = host.expect<events::PageBlockedChanged>("what was blocked", [](auto const& event) { return event.total > 0; });
    check(blocked.hosts.size() == 1 && blocked.hosts[0].host.starts_with_bytes("127.0.0.1"sv), "wrong blocked hosts");
    host.run_ok("no blocking here", commands::SetBlockingForSite { .site = "127.0.0.1"_string, .enabled = false });
    host.go(view, server.url("/blocking"));
    host.title(view, "dark:script ran");
    host.run_ok("blocking here", commands::SetBlockingForSite { .site = "127.0.0.1"_string, .enabled = true });
    host.run_ok("no own rules", commands::SetBlockRules {});

    std::string_view rule = "/ad.js\n";
    protocol::BlockList list { .id = "test-list"_string, .name = "Test"_string, .enabled = true };
    host.run_invalid("a list without contents", commands::SetBlockList { .list = list });
    list.bytes.append(reinterpret_cast<u8 const*>(rule.data()), rule.size());
    if (host.run_patched("a list", commands::SetBlockList { .list = list })) {
        host.go(view, server.url("/blocking"));
        host.title(view, "dark:blocked");
        host.expect<events::RequestsBlocked>("the count", [](auto const& event) { return event.count > 0 && !event.private_; });
    }
    host.run_patched("removing the list", commands::RemoveBlockList { .id = list.id });

    preferences.dns_mode = protocol::DnsMode::OverHttps;
    preferences.dns_server = "http://plain.example/"_string;
    host.run_invalid("a name server without encryption", commands::SetPreferences { .preferences = preferences });

    host.run_ok("the system proxy", commands::SetProxy { .proxy = { .mode = protocol::ProxyMode::System } });
    auto script = host.run(commands::SetProxy { .proxy = { .mode = protocol::ProxyMode::Script, .url = "http://127.0.0.1/pac"_string } });
    check(script.has_value() && script->value.has<EngineError::Unsupported>(), "a proxy script was accepted");
    protocol::ProxyOptions proxy { .mode = protocol::ProxyMode::Manual, .url = text(server.url("")), .username = "u"_string, .password = "hunter2"_string };
    host.run_patched("a proxy", commands::SetProxy { .proxy = proxy });
    host.run_ok("the system proxy again", commands::SetProxy { .proxy = { .mode = protocol::ProxyMode::System } });
    host.run_ok("close", commands::CloseView { .view_id = view });
}

void check_logins(Host& host, Server& server)
{
    auto view = host.open(server.url("/login"));
    if (PATCHED) {
        host.run_ok("reporting logins", commands::SetPreferences { .preferences = { .javascript = true, .default_zoom = 1.0, .report_logins = true } });
        host.click(view, 20, 70);
        auto field = host.expect<events::LoginFieldFocused>("the login field").value;
        check(field.is_password && field.by_user && field.y == 50 && field.height == 40, "wrong login field");
        host.run_invalid("filling for another site", commands::FillLogin { .view_id = view, .document = field.document, .origin = "https://example.com"_string, .username = "me"_string, .password = "secret"_string });
        host.run_ok("filling", commands::FillLogin { .view_id = view, .document = field.document, .origin = field.origin, .username = "me"_string, .password = "secret"_string });
        host.title(view, "me:secret");
    } else {
        host.run_patched("filling", commands::FillLogin { .view_id = view, .document = "1-1"_string, .origin = text(server.url("")) });
    }
    host.run_ok("close", commands::CloseView { .view_id = view });
}

void check_downloads_and_processes(Host& host, Server& server)
{
    auto fetch = [&](std::string const& path, u32 max_bytes) {
        auto request = host.run_ok("fetch", commands::Fetch { .url = text(server.url(path)), .max_bytes = max_bytes });
        return host.expect<events::Fetched>(path, [&](auto const& event) { return event.request_id == request; });
    };
    auto view = host.open(server.url("/data"));
    auto file = fetch("/redirect", 100);
    check(file.status == 200 && file.error.is_empty() && file.bytes.size() == 10 && file.bytes[0] == '0', "wrong download: " + to_std(file.error));
    check(server.requests("/file").back().find("ookie:") == std::string::npos, "a download for the browser sent cookies");
    check(fetch("/file", 10).bytes.size() == 10, "a file of just the limit was refused");
    auto large = fetch("/file", 9);
    check(large.bytes.is_empty() && !large.error.is_empty(), "the size limit was not kept");
    check(fetch("/missing", 100).status == 404, "wrong status");
    auto loop = fetch("/loop", 100);
    check(!loop.error.is_empty() && server.requests("/loop").size() < 20, "a redirect loop did not end");
    host.run_invalid("a local file", commands::Fetch { .url = "file:///etc/hostname"_string, .max_bytes = 100 });

    auto request = host.run_ok("processes", commands::GetProcesses {});
    auto processes = host.expect<events::Processes>("the processes", [&](auto const& event) { return event.request_id == request; }).processes;
    u32 page_process = 0;
    for (auto const& process : processes) {
        if (process.views.contains_slow(view))
            page_process = process.pid;
    }
    check(processes.size() >= 3 && page_process != 0, "the process of the page is not listed");
    host.run_invalid("ending the browser", commands::EndProcess { .pid = static_cast<u32>(::getpid()) });
    host.run_invalid("ending a stranger", commands::EndProcess { .pid = 1 });
    host.run_ok("ending the page", commands::EndProcess { .pid = page_process });
    host.expect<events::Crashed>("the crash", [&](auto const& event) { return event.view_id == view; });

    for (bool enabled : { true, false }) {
        request = host.run_ok("developer tools", commands::SetDevTools { .enabled = enabled });
        auto tools = host.expect<events::DevTools>("their state", [&](auto const& event) { return event.request_id == request; });
        check(tools.enabled == enabled && (!enabled || tools.port != 0), "wrong developer tools state");
    }
}

// The test engine opens no other apps and has no database, so these need a normal one.
void check_with_a_profile(Host& host, Server& server)
{
    auto view = host.open(server.url("/links"));
    for (auto link : { std::pair { 20.0f, "mailto:someone@example.com" }, std::pair { 70.0f, "solene-test:hello" } }) {
        host.click(view, 20, link.first);
        host.expect<events::ExternalLinkRequested>(link.second, [&](auto const& event) { return event.view_id == view && to_std(event.url) == link.second; });
    }

    host.go(view, server.url("/store"));
    host.title(view, "stored");
    // The engine writes to its database a moment later.
    for (int attempt = 0;; ++attempt) {
        auto request = host.run_ok("site list", commands::ListSiteData {});
        auto sites = host.expect<events::SiteDataResult>("the sites", [&](auto const& event) { return event.request_id == request; }).sites;
        if (sites.size() == 1 && sites[0].site == "127.0.0.1"sv && sites[0].stored_bytes >= 1000)
            break;
        check(attempt < 100, "the stored data is not listed");
        std::this_thread::sleep_for(100ms);
    }
    host.run_ok("forgetting the site", commands::ClearSite { .site = "127.0.0.1"_string });
    auto request = host.run_ok("site list", commands::ListSiteData {});
    check(host.expect<events::SiteDataResult>("no sites", [&](auto const& event) { return event.request_id == request; }).sites.is_empty(), "the site was not forgotten");
}

}

int main(int argc, char** argv)
{
    std::string profile = argc == 3 && std::string_view(argv[1]) == "--profile" ? argv[2] : "";
    check(argc == 1 || !profile.empty(), "usage: bridge-features [--profile <new folder>]");
    ::signal(SIGPIPE, SIG_IGN);
    auto directory = std::filesystem::temp_directory_path() / ("solene-feature-smoke-" + std::to_string(::getpid()));
    std::filesystem::create_directories(directory);

    using Response = Server::Response;
    // Lives until the end: its threads never stop.
    static Server server { {
        { "/features", { .headers = "Cache-Control: max-age=600\r\n", .body = FEATURES_PAGE } },
        { "/other", Response { .body = "<!doctype html><title>Other</title><p>text" } },
        { "/data", Response { .body = DATA_PAGE } },
        { "/notify", Response { .body = NOTIFY_PAGE } },
        { "/blocking", Response { .body = "<!doctype html><title>B</title><script>result='blocked'</script><script src=/ad.js></script>"
                                         "<script>document.title=(matchMedia('(prefers-color-scheme: dark)').matches?'dark:':'light:')+result</script>" } },
        { "/ad.js", { .headers = "Content-Type: text/javascript\r\nCache-Control: no-store\r\n", .body = "result='script ran'" } },
        { "/icon.svg", { .headers = "Content-Type: image/svg+xml\r\n", .body = "<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><rect width='16' height='16' fill='red'/></svg>" } },
        { "/login", Response { .body = "<!doctype html><title>Login</title><style>input{position:fixed;left:0;width:200px;height:40px;box-sizing:border-box}</style>"
                                      "<form><input name=u style='top:0' autocomplete=username><input name=p type=password style='top:50px'></form>"
                                      "<script>oninput=()=>document.title=document.forms[0].u.value+':'+document.forms[0].p.value</script>" } },
        { "/links", Response { .body = "<!doctype html><title>Links</title><style>a{position:fixed;left:0;width:200px;height:40px}</style>"
                                      "<a style='top:0' href='mailto:someone@example.com'>mail</a><a style='top:50px' href='solene-test:hello'>app</a>" } },
        { "/store", Response { .body = "<!doctype html><script>localStorage.setItem('k', 'v'.repeat(1000)); document.title = 'stored'</script>" } },
        { "/broken", { .status = "500 Broken" } },
        { "/file", { .headers = "Content-Type: text/plain\r\n", .body = "0123456789" } },
        { "/redirect", { .status = "302 Found", .headers = "Location: /file\r\n" } },
        { "/loop", { .status = "302 Found", .headers = "Location: /loop\r\n" } },
    } };

    Host host { profile };
    auto run = [&](char const* name, auto&& checks) {
        host.mark();
        checks();
        std::cout << name << " ok" << std::endl;
    };
    if (!profile.empty()) {
        run("a normal profile", [&] { check_with_a_profile(host, server); });
    } else {
        run("failures", [&] { check_failures(host, server); });
        run("page features", [&] { check_page_features(host, server); });
        run("page contents", [&] { check_page_contents(host, server, directory.string()); });
        run("sites", [&] { check_sites(host, server); });
        run("preferences and blocking", [&] { check_preferences_and_blocking(host, server); });
        run("logins", [&] { check_logins(host, server); });
        run("downloads and processes", [&] { check_downloads_and_processes(host, server); });
    }
    host.stop();
    std::filesystem::remove_all(directory);
    std::cout << "bridge feature test passed (" << (PATCHED ? "patched" : "stock") << " engine)" << std::endl;
    return 0;
}
