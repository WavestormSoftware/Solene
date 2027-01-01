// Checks the commands and events around a page: what it shows, what it asks for, sites, data and downloads.
// What needs the patched engine must say so on a stock one, and work on a patched one.
#include "feature_host.h"

#include <filesystem>
#include <fstream>
#include <iterator>

namespace solene::feature_test {

std::string read_file(std::string const& path)
{
    std::ifstream file(path, std::ios::binary);
    return { std::istreambuf_iterator<char>(file), {} };
}

namespace {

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

// Each frame is of another site than the page, so it has a process of its own.
char const* const PICKERS_PAGE = R"html(<!doctype html><title>Pickers</title>
<style>body{margin:0} iframe{position:fixed;left:0;width:300px;height:100px;border:0}</style>
<iframe id=first style="top:0"></iframe><iframe id=second style="top:200px"></iframe>
<script>let loaded = 0;
for (const frame of document.querySelectorAll('iframe')) {
  frame.onload = () => { if (++loaded == 2) document.title = 'ready'; };
  frame.src = 'http://localhost:' + location.port + '/asks-file';
}
onmessage = event => event.data == 'open' ? first.remove() : document.title = event.data;</script>)html";

char const* const FILE_PAGE = R"html(<!doctype html><style>body{margin:0} input{width:300px;height:100px}</style>
<input type=file onchange="parent.postMessage('files:' + files.length, '*')">
<script>onclick = () => setTimeout(() => parent.postMessage('open', '*'), 300)</script>)html";

// An answer for a page that is gone must not hand the files to the next page that asks.
void check_withdrawn_pickers(Host& host, Server& server)
{
    auto view = host.open(server.url("/pickers"));
    host.title(view, "ready");
    host.click(view, 50, 50);
    auto picker = host.expect<events::FilePickerRequested>("the file picker").value;
    host.expect<events::FilePickerWithdrawn>("the end of the file picker", [&](auto const& event) { return event.view_id == view; });
    Vector<String> paths;
    paths.append("/etc/hostname"_string);
    host.run_invalid("files for a page that is gone", commands::AnswerFilePicker { .picker_id = picker.picker_id, .paths = paths });
    host.run_ok("close", commands::CloseView { .view_id = view });
}

char const* const DATA_PAGE = R"html(<!doctype html><title>Data</title><script>
document.title = 'had:' + document.cookie + ':' + localStorage.getItem('k');
document.cookie = 'a=1; path=/; max-age=9999'; localStorage.setItem('k', 'v');</script>)html";

char const* const NOTIFY_PAGE = R"html(<!doctype html><title>Notify</title><script>
const n = new Notification('Hello', { body: 'there' });
n.onshow = () => document.title = 'shown'; n.onclick = () => document.title = 'clicked';
n.onclose = () => document.title += '+closed';</script>)html";

// Ten seconds of a quiet sound in 8 bits. The engine offers no controls for less than five.
std::string tone()
{
    auto number = [](uint32_t value, int bytes) {
        std::string out;
        for (int i = 0; i < bytes; ++i)
            out.push_back(static_cast<char>(value >> (8 * i)));
        return out;
    };
    std::string samples(80000, '\x80');
    for (size_t i = 0; i < samples.size(); i += 20)
        std::fill_n(samples.begin() + static_cast<ptrdiff_t>(i), 10, '\x84');
    return "RIFF" + number(36 + 80000, 4) + "WAVEfmt " + number(16, 4) + number(1, 2) + number(1, 2) + number(8000, 4) + number(8000, 4)
        + number(1, 2) + number(8, 2) + "data" + number(80000, 4) + samples;
}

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

    host.run_ok("a permission", commands::SetSitePermission { .view_id = view, .origin = text(server.url("")), .permission = protocol::PermissionKind::Notifications, .setting = protocol::PermissionSetting::Allow });
    host.run_invalid("a permission for nothing", commands::SetSitePermission { .view_id = view, .origin = "nothing"_string });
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

    auto target = std::filesystem::temp_directory_path() / ("solene-bridge-fetch-" + std::to_string(getpid()));
    std::filesystem::remove(target);
    auto fetch_file = [&](std::string const& path, u32 max_bytes) {
        auto request = host.run_ok("fetch to a file", commands::FetchFile { .url = text(server.url(path)), .max_bytes = max_bytes, .path = text(target.string()) });
        return host.expect<events::Fetched>(path, [&](auto const& event) { return event.request_id == request; });
    };
    auto too_large = fetch_file("/file", 9);
    check(!too_large.error.is_empty() && !std::filesystem::exists(target), "a file that is too large was kept");
    check(fetch_file("/missing", 100).status == 404 && !std::filesystem::exists(target), "an error page was kept as the file");
    auto saved = fetch_file("/redirect", 100);
    check(saved.status == 200 && saved.error.is_empty() && saved.bytes.is_empty() && std::filesystem::file_size(target) == 10, "wrong file");
    check(!fetch_file("/file", 100).error.is_empty() && std::filesystem::file_size(target) == 10, "a file that was there was replaced");
    std::filesystem::remove(target);
    host.run_invalid("a relative path", commands::FetchFile { .url = text(server.url("/file")), .max_bytes = 100, .path = "file"_string });

    auto request = host.run_ok("processes", commands::GetProcesses {});
    auto processes = host.expect<events::Processes>("the processes", [&](auto const& event) { return event.request_id == request; }).processes;
    u32 page_process = 0;
    for (auto const& process : processes) {
        if (process.views.contains_slow(view) && process.kind == "WebContent"sv)
            page_process = process.pid;
        check((process.kind == "Browser"sv) == (process.pid == static_cast<u32>(::getpid())), "the browser itself has the wrong kind");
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

// The test engine opens no other apps, has no database and makes up positions, so these need a normal one.
void check_with_a_profile(Host& host, Server& server)
{
    auto view = host.open(server.url("/links"));
    for (auto link : { std::pair { 20.0f, "mailto:someone@example.com" }, std::pair { 70.0f, "solene-test:hello" } }) {
        host.click(view, 20, link.first);
        host.expect<events::ExternalLinkRequested>(link.second, [&](auto const& event) { return event.view_id == view && to_std(event.url) == link.second; });
    }

    host.go(view, server.url("/prints"));
    host.expect<events::PrintRequested>("the page that prints itself", [&](auto const& event) { return event.view_id == view; });

    // A name that no file system takes ends the download, not the browser.
    host.run_ok("saving", commands::DownloadUrl { .view_id = view, .url = text(server.url("/prints")), .prompt_for_path = true });
    auto path = host.expect<events::DownloadPathRequested>("the question where to save").path_id;
    host.run_ok("a name that is too long", commands::AnswerDownloadPath { .path_id = path, .path = text("/tmp/" + std::string(300, 'a')) });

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

    host.run_ok("the location", commands::SetSitePermission { .view_id = view, .origin = text(server.url("")), .permission = protocol::PermissionKind::Geolocation, .setting = protocol::PermissionSetting::Allow });
    host.go(view, server.url("/where"));
    host.expect<events::LocationRequested>("the question for a position");
    host.run_invalid("a place off the map", commands::SetLocation { .location = protocol::Location { .latitude = 91 } });
    host.mark();
    host.run_ok("a position", commands::SetLocation { .location = protocol::Location { .latitude = 52.5, .longitude = 4.25, .accuracy = 100 } });
    host.title(view, "at 52.5 4.25");
    host.expect<events::LocationRequested>("the question of the watch");
    host.run_ok("no position", commands::SetLocation { .location = protocol::LocationError::Unavailable });
    host.title(view, "error 2");
}

}
}

using namespace solene::feature_test;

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
        { "/prints", { .body = "<!doctype html><script>onload = () => print()</script>" } },
        { "/pickers", { .body = PICKERS_PAGE } },
        { "/asks-file", { .body = FILE_PAGE } },
        { "/other", Response { .body = "<!doctype html><title>Other</title><p>text" } },
        { "/data", Response { .body = DATA_PAGE } },
        { "/notify", Response { .body = NOTIFY_PAGE } },
        { "/blocking", Response { .body = "<!doctype html><title>B</title><script>result='blocked'</script><script src=/ad.js></script>"
                                         "<script>document.title=(matchMedia('(prefers-color-scheme: dark)').matches?'dark:':'light:')+result</script>" } },
        { "/ad.js", { .headers = "Content-Type: text/javascript\r\nCache-Control: no-store\r\n", .body = "result='script ran'" } },
        { "http://proxied.example/other", Response { .body = "<!doctype html><title>Through the proxy</title>" } },
        { "/media", Response { .body = "<!doctype html><title>Media</title><audio id=a src=/tone.wav loop></audio><button style='position:fixed;inset:0' onclick=\"a.play();"
                                      "navigator.mediaSession.metadata=new MediaMetadata({title:'Song',artist:'Band'});navigator.mediaSession.setActionHandler('nexttrack',()=>document.title='next')\">play</button>"
                                      "<script>a.onvolumechange=()=>document.title='volume:'+a.volume; a.onpause=()=>document.title='paused'</script>" } },
        { "/video", Response { .body = "<!doctype html><title>Video</title><button style='position:fixed;inset:0' onclick=\"v.requestPictureInPicture().catch(e=>document.title='refused '+e)\">pop out</button>"
                                      "<video id=v muted loop onloadeddata=\"v.play().then(()=>document.title='ready')\""
                                      " src='data:video/webm;base64,GkXfo59ChoEBQveBAULygQRC84EIQoKEd2VibUKHgQJChYECGFOAZwEAAAAAAAJ4EU2bdLpNu4tTq4QVSalmU6yBoU27i1OrhBZUrmtTrIHYTbuMU6uEElTDZ1OsggE0TbuMU6uEHFO7a1OsggJi7A"
                                      "EAAAAAAABZAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAVSalmsirXsYMPQkBNgI1M"
                                      "YXZmNjMuMTYuMTAwV0GNTGF2ZjYzLjE2LjEwMESJiECPQAAAAAAAFlSua9euAQAAAAAAAE7XgQFzxYiEH2uaHVK6IJyBACK1nIN1bmSIgQCGhVZfVlA4g4EBI+ODhAvrwgDgkLCBQLqBJJqBAlWwhF"
                                      "W5gQFV7oEA7AEAAAAAAAACAAASVMNn/HNzoGPAgGfImkWjh0VOQ09ERVJEh41MYXZmNjMuMTYuMTAwc3PWY8CLY8WIhB9rmh1SuiBnyKFFo4dFTkNPREVSRIeUTGF2YzYzLjI0LjEwMCBsaWJ2cHhn"
                                      "yKFFo4hEVVJBVElPTkSHkzAwOjAwOjAxLjAwMDAwMDAwMAAfQ7Z1QKfngQCjwoEAAICQAwCdASpAACQAAEcIhYWIhYSIAgICdaoD+AP6Agc7eeLPMx5eAP79bvP/45k3MMT/jm3/8WE8DijI//FRAK"
                                      "OWgQDIANEBAAEQEAAYABhYL/QACIwAAKOWgQGQANEBAAEQEAAYABhYL/QACIwAAKOWgQJYANEBAAEQEAAYABhYL/QACIwAAKOWgQMgANEBAAEQEAAYABhYL/QACIwAABxTu2uRu4+zgQC3iveBAfGC"
                                      "AbXwgQM='></video>"
                                      "<script>v.addEventListener('enterpictureinpicture',()=>document.title='out');v.addEventListener('leavepictureinpicture',()=>setTimeout(()=>document.title='back '+v.paused,100))</script>" } },
        { "/tone.wav", { .headers = "Content-Type: audio/wav\r\n", .body = tone() } },
        { "/colors", Response { .body = "<!doctype html><title>Colors</title><style>body{margin:0;background:#00f}div{height:300px;background:#f00}</style><div></div>" } },
        { "/icon.svg", { .headers = "Content-Type: image/svg+xml\r\n", .body = "<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><rect width='16' height='16' fill='red'/></svg>" } },
        { "/where", Response { .body = "<!doctype html><title>Where</title><script>navigator.geolocation.getCurrentPosition(p => { document.title = `at ${p.coords.latitude} ${p.coords.longitude}`;"
                                      " navigator.geolocation.watchPosition(() => {}, e => document.title = 'error ' + e.code) })</script>" } },
        { "/login", Response { .body = "<!doctype html><title>Login</title><style>input{position:fixed;left:0;width:200px;height:40px;box-sizing:border-box}</style>"
                                      "<form action=/other><input name=u style='top:0' autocomplete=username><input name=p type=password style='top:50px'><input type=submit style='top:100px'></form>"
                                      "<script>oninput=()=>document.title=document.forms[0].u.value+':'+document.forms[0].p.value</script>" } },
        { "/links", Response { .body = "<!doctype html><title>Links</title><style>a{position:fixed;left:0;width:200px;height:40px}</style>"
                                      "<a style='top:0' href='mailto:someone@example.com'>mail</a><a style='top:50px' href='solene-test:hello'>app</a>" } },
        { "/store", Response { .body = "<!doctype html><script>localStorage.setItem('k', 'v'.repeat(1000)); document.title = 'stored'</script>" } },
        { "/policy", { .headers = "Content-Security-Policy: script-src 'nonce-n'\r\n", .body = "<!doctype html><title>Policy</title><script nonce=n>window.fromPage = 'page'; window.pageFunction = () => {}</script>" } },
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
        run("extensions", [&] { check_extensions(host, server, directory.string()); });
    } else {
        run("failures", [&] { check_failures(host, server); });
        run("page features", [&] { check_page_features(host, server); });
        run("withdrawn pickers", [&] { check_withdrawn_pickers(host, server); });
        run("page contents", [&] { check_page_contents(host, server, directory.string()); });
        run("sites", [&] { check_sites(host, server); });
        run("preferences and blocking", [&] { check_preferences_and_blocking(host, server); });
        run("logins", [&] { check_logins(host, server); });
        if (PATCHED)
            run("the patched engine", [&] { check_patched_engine(host, server, directory.string()); });
        run("downloads and processes", [&] { check_downloads_and_processes(host, server); });
    }
    host.stop();
    std::filesystem::remove_all(directory);
    std::cout << "bridge feature test passed (" << (PATCHED ? "patched" : "stock") << " engine)" << std::endl;
    return 0;
}
