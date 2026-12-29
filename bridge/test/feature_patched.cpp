// Checks what the bridge does with the hooks that engine/patches adds.
#include "feature_host.h"

namespace solene::feature_test {
namespace {

void check_proxy(Host& host, Server& server)
{
    auto view = host.open(server.url("/other"));
    protocol::ProxyOptions proxy { .mode = protocol::ProxyMode::Manual, .url = text(server.url("")), .username = "u"_string, .password = "hunter2"_string, .bypass = { "127.0.0.1"_string } };
    host.run_ok("a proxy", commands::SetProxy { .proxy = proxy });
    host.go(view, "http://proxied.example/other");
    host.title(view, "Through the proxy");
    auto asked = server.requests("http://proxied.example/other");
    check(!asked.empty() && asked.back().find("roxy-Authorization: Basic dTpodW50ZXIy") != std::string::npos, "the proxy did not get the login");
    auto is_proxied = [&] {
        auto request = host.run_ok("site info", commands::GetSiteInfo { .view_id = view });
        return host.expect<events::SiteInfoResult>("the site info", [&](auto const& event) { return event.request_id == request; }).info.connection.proxied;
    };
    check(is_proxied(), "the page does not say that it came through a proxy");

    auto direct = server.requests("/other").size();
    host.go(view, server.url("/other"));
    check(server.requests("/other").size() == direct + 1 && !is_proxied(), "an address on the list went through the proxy");

    DeadPort closed { false };
    proxy.url = text("http://" + closed.address());
    host.run_ok("a proxy that is down", commands::SetProxy { .proxy = proxy });
    host.mark();
    host.run_ok("navigate", commands::Navigate { .view_id = view, .url = "http://proxied.example/other"_string });
    auto message = to_std(host.expect<events::LoadFailed>("the failure").message);
    check(message == "Unable to connect through the proxy", "a dead proxy failed with: " + message);
    proxy.url = "http://someone:secret@127.0.0.1:1/"_string;
    host.run_invalid("a login in the address", commands::SetProxy { .proxy = proxy });
    host.run_ok("no proxy", commands::SetProxy { .proxy = { .mode = protocol::ProxyMode::None } });
    host.go(view, server.url("/other"));
    host.run_ok("the system proxy", commands::SetProxy { .proxy = { .mode = protocol::ProxyMode::System } });
    host.run_ok("close", commands::CloseView { .view_id = view });
}

void check_media(Host& host, Server& server)
{
    auto view = host.open(server.url("/media"));
    host.click(view, 100, 100);
    host.expect<events::MediaChanged>("the song", [](auto const& event) { return event.value.playing && event.value.can_next && event.value.title == "Song"sv && event.value.artist == "Band"sv; });
    host.run_ok("volume", commands::SetVolume { .view_id = view, .volume = 0.25 });
    host.run_ok("next", commands::MediaCommand { .view_id = view, .action = protocol::MediaCommand::Next });
    // The page keeps its own volume: the browser's comes on top.
    host.title(view, "next");
    host.run_ok("pause", commands::MediaCommand { .view_id = view, .action = protocol::MediaCommand::Pause });
    host.title(view, "paused");
    host.expect<events::MediaChanged>("the pause", [](auto const& event) { return !event.value.playing; });
    host.run_ok("close", commands::CloseView { .view_id = view });
}

// The window belongs to the host, the video in it to a page of its own.
void check_video_window(Host& host, Server& server)
{
    auto view = host.open(server.url("/video"));
    auto open = [&](std::string const& before) {
        host.title(view, before);
        host.mark();
        host.click(view, 100, 100);
        auto video = host.expect<events::VideoWindowOpened>("the window of the video", [&](auto const& event) { return event.view_id == view && event.width > event.height && event.height > 0; }).video;
        host.expect_picture(video);
        host.title(view, "out");
        return video;
    };
    auto gone = [&](u64 video) { host.expect<events::ViewClosed>("the window going", [&](auto const& event) { return event.view_id == video; }); };

    auto video = open("ready");
    host.run_ok("back to the tab", commands::CloseVideoWindow { .view_id = video, .keep_playing = true });
    gone(video);
    video = open("back false");
    // Closed as any view is, which stops the video.
    host.run_ok("closing it", commands::CloseView { .view_id = video });
    gone(video);
    video = open("back true");
    host.run_ok("closing the tab", commands::CloseView { .view_id = view });
    gone(video);
}

void check_submitted_login(Host& host, Server& server)
{
    host.run_ok("reporting logins", commands::SetPreferences { .preferences = { .javascript = true, .default_zoom = 1.0, .report_logins = true } });
    host.mark();
    auto view = host.open(server.url("/login"));
    host.click(view, 20, 70);
    auto field = host.expect<events::LoginFieldFocused>("the login field").value;
    host.run_ok("filling", commands::FillLogin { .view_id = view, .document = field.document, .origin = field.origin, .username = "me"_string, .password = "secret"_string });
    host.title(view, "me:secret");
    host.click(view, 20, 120);
    host.expect<events::LoginFieldBlurred>("leaving the field");
    auto login = host.expect<events::LoginSubmitted>("the login").value;
    check(login.view_id == view && login.origin == field.origin && login.username == "me"sv && login.password == "secret"sv, "wrong login");

    auto next_page = [&] { host.expect<events::LoadFinished>("the next page", [&](auto const& event) { return to_std(event.url).starts_with(server.url("/other")); }); };
    next_page();

    // Typed by hand: the password is not the first edit in the document.
    host.go(view, server.url("/login"));
    auto type = [&](float y, String text) {
        host.click(view, 20, y);
        // The click goes through the GPU process and the text does not, so the text could come first.
        host.expect<events::LoginFieldFocused>("the focus");
        host.run_ok("typing", commands::TextInput { .view_id = view, .event = { protocol::TextInputEvent::Commit { .text = std::move(text) } } });
    };
    type(20, "you"_string);
    host.title(view, "you:");
    host.mark();
    type(70, "typed"_string);
    host.title(view, "you:typed");
    host.click(view, 20, 120);
    auto typed = host.expect<events::LoginSubmitted>("the typed login").value;
    check(typed.username == "you"sv && typed.password == "typed"sv, "wrong typed login");
    next_page();

    host.run_ok("no reports", commands::SetPreferences { .preferences = { .javascript = true, .default_zoom = 1.0 } });
    host.go(view, server.url("/login"));
    host.click(view, 20, 70);
    host.click(view, 20, 120);
    next_page();
    check(host.count<events::LoginFieldFocused>() == 0 && host.count<events::LoginSubmitted>() == 0, "logins were reported against the setting");

    auto request = host.run_ok("view history", commands::GetViewHistory { .view_id = view });
    auto history = host.expect<events::ViewHistory>("the history", [&](auto const& event) { return event.request_id == request; });
    // The page renames itself to what is typed, so the first visit ended with another title than the last.
    check(history.entries.size() == 6 && history.entries[0].title == "me:secret"sv && history.entries[4].title == "Login"sv, "an earlier page has no title in the history");
    host.run_ok("close", commands::CloseView { .view_id = view });
}

void check_pictures(Host& host, Server& server, std::string const& directory)
{
    auto view = host.open(server.url("/colors"));
    auto thumbnail = [&](u32 width, u32 height) {
        auto request = host.run_ok("thumbnail", commands::Thumbnail { .view_id = view, .width = width, .height = height });
        return host.expect<events::ThumbnailReady>("the thumbnail", [&](auto const& event) { return event.request_id == request; });
    };
    auto is = [](auto const& picture, size_t row, std::array<u8, 4> color) {
        return std::equal(color.begin(), color.end(), picture.rgba.data() + (row * picture.width + picture.width / 2) * 4);
    };
    auto whole = thumbnail(200, 200);
    check(whole.width == 200 && whole.height == 150 && whole.rgba.size() == 200 * 150 * 4, "wrong thumbnail size");
    check(is(whole, 10, { 255, 0, 0, 255 }) && is(whole, 140, { 0, 0, 255, 255 }), "wrong thumbnail colors");
    auto cut = thumbnail(200, 100);
    check(cut.height == 100 && is(cut, 99, { 0, 0, 255, 255 }) && is(cut, 70, { 255, 0, 0, 255 }), "a low thumbnail is not cut off at the bottom");
    host.run_invalid("a thumbnail of nothing", commands::Thumbnail { .view_id = view, .width = 0, .height = 10 });
    host.run_ok("hiding", commands::SetVisible { .view_id = view, .visible = false });
    host.run_invalid("a thumbnail of a hidden view", commands::Thumbnail { .view_id = view, .width = 200, .height = 200 });
    host.run_ok("showing", commands::SetVisible { .view_id = view, .visible = true });
    thumbnail(200, 200);
    host.run_invalid("a huge thumbnail", commands::Thumbnail { .view_id = view, .width = 100000, .height = 100000 });

    protocol::PrintOptions print { .path = text(directory + "/colors.pdf"), .paper_width = 210, .paper_height = 297, .landscape = true, .scale = 1 };
    host.run_ok("print", commands::PrintToPdf { .view_id = view, .options = print });
    auto pdf = read_file(directory + "/colors.pdf");
    check(pdf.starts_with("%PDF-") && pdf.find("%%EOF") != std::string::npos, "the PDF is not whole");
    auto box = pdf.find("/MediaBox");
    check(box != std::string::npos && pdf.substr(box, 40).find("841.") != std::string::npos, "the paper is not A4 on its side: " + (box == std::string::npos ? "no size" : pdf.substr(box, 40)));
    print.path = "/nowhere/at/all.pdf"_string;
    check(host.run(commands::PrintToPdf { .view_id = view, .options = print }).has_value(), "a folder that is not there was accepted");
    host.run_ok("close", commands::CloseView { .view_id = view });
}

}

void check_patched_engine(Host& host, Server& server, std::string const& directory)
{
    check_proxy(host, server);
    check_media(host, server);
    check_video_window(host, server);
    check_submitted_login(host, server);
    check_pictures(host, server, directory);
}

}
