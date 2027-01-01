// What Solene does for the extensions it comes with, tried with a small one of its own: installing without a question,
// tabs that an extension opens, taking over the passwords, and reaching the page of a content script.
#include "feature_host.h"

#include <filesystem>
#include <fstream>
#include <utility>
#include <vector>

namespace solene::feature_test {

namespace {

constexpr auto EXTENSION_ID = "solene-test@example.org";

constexpr auto MANIFEST = R"({
  "manifest_version": 2, "name": "Solene test", "version": "1",
  "browser_specific_settings": { "gecko": { "id": "solene-test@example.org" } },
  "permissions": ["privacy", "tabs", "<all_urls>"],
  "options_ui": { "page": "options.html", "open_in_tab": true },
  "background": { "scripts": ["background.js"] },
  "content_scripts": [{ "matches": ["<all_urls>"], "js": ["content.js"], "run_at": "document_end" }]
})";

constexpr auto BACKGROUND = R"(
browser.runtime.onMessage.addListener(async message => {
    if (message === "take") return browser.privacy.services.passwordSavingEnabled.set({ value: false });
    if (message === "give") return browser.privacy.services.passwordSavingEnabled.clear({});
    if (message === "open") await browser.tabs.create({ url: "about:blank" });
});
)";

// The page sees what an inline script of it does, although its policy allows none, and this script sees the page.
constexpr auto CONTENT = R"(
const inPage = source => {
  const script = document.createElement("script");
  script.textContent = source;
  document.documentElement.append(script);
  script.remove();
};
inPage("window.fromExtension = 'ran'");
// The page gets an object of this world only to hold, never to look into.
window.wrappedJSObject.put = { secret: 1 };
inPage("try { window.read = put.secret } catch { window.read = 'denied' }");
const { wrappedJSObject: page } = window;
document.title = [window.fromPage, page.fromPage, page.fromExtension, typeof page.pageFunction, page.read].join();
// The background page can still be starting.
const tell = message => browser.runtime.sendMessage(message).catch(() => setTimeout(tell, 100, message));
addEventListener("mousedown", event => tell(["take", "give", "open"][Math.floor(event.clientY / 100)]), true);
)";

// As the Chrome Web Store has them: the background is a worker that loads the rest of itself.
constexpr auto WORKER_ID = "solene-worker@example.org";

constexpr auto WORKER_MANIFEST = R"({
  "manifest_version": 3, "name": "Solene worker", "version": "1",
  "browser_specific_settings": { "gecko": { "id": "solene-worker@example.org" } },
  "action": { "default_title": "nothing yet" },
  "background": { "service_worker": "worker.js" }
})";

constexpr auto WORKER = R"(
importScripts("part.js");
const seen = [];
self.addEventListener("install", () => { seen.push("install"); self.skipWaiting(); });
self.addEventListener("activate", event => { seen.push("activate"); event.waitUntil(self.clients.claim()); });
chrome.runtime.onInstalled.addListener(({ reason }) => {
    setInterval(() => chrome.action.setTitle({ title: [word, reason, ...seen].join(" ") }), 200);
});
)";

using Files = std::vector<std::pair<std::string_view, std::string_view>>;

uint32_t crc32(std::string_view data)
{
    uint32_t crc = ~0u;
    for (unsigned char byte : data) {
        crc ^= byte;
        for (int bit = 0; bit < 8; ++bit)
            crc = (crc >> 1) ^ (crc & 1 ? 0xedb88320u : 0u);
    }
    return ~crc;
}

// A zip file that compresses nothing.
void write_package(std::string const& path, Files const& files)
{
    auto number = [](std::string& out, uint32_t value, int bytes) {
        for (int i = 0; i < bytes; ++i)
            out.push_back(static_cast<char>(value >> (8 * i)));
    };
    std::string body;
    std::string directory;
    for (auto const& [name, data] : files) {
        auto offset = static_cast<uint32_t>(body.size());
        std::string facts;
        for (uint32_t value : { 20u, 0u, 0u, 0u, 0x21u })
            number(facts, value, 2);
        for (uint32_t value : { crc32(data), static_cast<uint32_t>(data.size()), static_cast<uint32_t>(data.size()) })
            number(facts, value, 4);
        number(facts, static_cast<uint32_t>(name.size()), 2);
        number(facts, 0, 2);
        body.append("PK\x03\x04").append(facts).append(name).append(data);
        directory.append("PK\x01\x02");
        number(directory, 20, 2);
        directory.append(facts);
        number(directory, 0, 2);
        number(directory, 0, 2);
        number(directory, 0, 2);
        number(directory, 0, 4);
        number(directory, offset, 4);
        directory.append(name);
    }
    auto start = static_cast<uint32_t>(body.size());
    auto size = static_cast<uint32_t>(directory.size());
    body.append(directory).append("PK\x05\x06");
    number(body, 0, 4);
    number(body, files.size(), 2);
    number(body, files.size(), 2);
    number(body, size, 4);
    number(body, start, 4);
    number(body, 0, 2);
    std::ofstream(path, std::ios::binary) << body;
}

std::string state_of(Host& host)
{
    auto request = host.run_ok("the extensions", commands::ExtensionsList {});
    return to_std(host.expect<events::ExtensionsState>("the extensions", [&](auto const& event) { return event.request_id == request; }).json);
}

// The engine needs a moment for each of these.
void wait_for_state(Host& host, std::string const& what, std::string const& part)
{
    for (int attempt = 0; state_of(host).find(part) == std::string::npos; ++attempt) {
        check(attempt < 100, "the state never said: " + what);
        std::this_thread::sleep_for(100ms);
    }
}

}

void check_extensions(Host& host, Server& server, std::string const& directory)
{
    auto path = directory + "/test.xpi";
    write_package(path, { { "manifest.json", MANIFEST }, { "background.js", BACKGROUND }, { "content.js", CONTENT }, { "options.html", "<!doctype html><title>Options</title>" } });
    host.mark();
    check(host.run(commands::ExtensionInstall { .path = text(path), .unattended = true }).has_value(), "an unsigned extension was added without a question");
    check(host.count<events::ExtensionInstallPrompt>() == 0, "it still asked");
    check(state_of(host).find(EXTENSION_ID) == std::string::npos, "it is there anyway");

    host.run_ok("unsigned extensions", commands::ExtensionSetAllowUnsigned { .enabled = true });
    host.run_ok("the install", commands::ExtensionInstall { .path = text(path), .unattended = false });
    auto prompt = host.expect<events::ExtensionInstallPrompt>("the question");
    host.run_ok("yes", commands::AnswerExtensionInstall { .prompt_id = prompt.prompt_id, .accept = true });
    wait_for_state(host, "it runs", "\"loaded\":true");

    auto view = host.open(server.url("/policy"));
    if (!PATCHED) {
        host.run_ok("close", commands::CloseView { .view_id = view });
        return;
    }
    // Its own world has no `fromPage`.
    host.title(view, ",page,ran,function,denied");

    host.click(view, 20, 20);
    wait_for_state(host, "it has the passwords", "\"password_saving\":false");
    check(state_of(host).find("\"password_manager\":\"" + std::string(EXTENSION_ID)) != std::string::npos, "nobody has the passwords");
    host.run_ok("off", commands::ExtensionSetEnabled { .extension_id = text(EXTENSION_ID), .enabled = false });
    wait_for_state(host, "Solene has the passwords while it is off", "\"password_saving\":true");
    host.run_ok("on", commands::ExtensionSetEnabled { .extension_id = text(EXTENSION_ID), .enabled = true });
    wait_for_state(host, "it has them again", "\"password_saving\":false");

    host.go(view, server.url("/policy"));
    host.click(view, 20, 120);
    wait_for_state(host, "it gave them back", "\"password_saving\":true");
    host.run_ok("the choice of an earlier start", commands::RestorePasswordManager { .extension_id = text(EXTENSION_ID) });
    wait_for_state(host, "it has them from the start", "\"password_saving\":false");

    // Only the tabs of a window that the engine knows have extensions, and those wait for the first window.
    host.run_ok("the window", commands::ExtensionWindowReport { .json = text("{\"window_key\":1,\"focused\":true,\"current_index\":0,\"view_ids\":[" + std::to_string(view) + "],\"bounds\":{\"width\":800,\"height\":600}}") });
    host.mark();
    host.click(view, 20, 220);
    auto popup = host.expect<events::PopupRequested>("the tab it opens");
    check(popup.trusted && !popup.is_popup, "the tab counts as one of the page");
    host.run_ok("no", commands::AnswerPopup { .popup_id = popup.popup_id, .accept = false });

    host.mark();
    host.run_ok("the options", commands::ExtensionOpenOptions { .view_id = view, .extension_id = text(EXTENSION_ID) });
    popup = host.expect<events::PopupRequested>("the options page");
    host.run_ok("no", commands::AnswerPopup { .popup_id = popup.popup_id, .accept = false });

    host.run_ok("removing it", commands::ExtensionRemove { .extension_id = text(EXTENSION_ID) });
    wait_for_state(host, "it is gone", "\"extensions\":[]");

    write_package(path, { { "manifest.json", WORKER_MANIFEST }, { "worker.js", WORKER }, { "part.js", "const word = 'loaded';" } });
    host.mark();
    host.run_ok("the install of a worker", commands::ExtensionInstall { .path = text(path), .unattended = false });
    prompt = host.expect<events::ExtensionInstallPrompt>("the question about the worker");
    host.run_ok("yes", commands::AnswerExtensionInstall { .prompt_id = prompt.prompt_id, .accept = true });
    wait_for_state(host, "the worker runs", "loaded install install activate");
    host.run_ok("removing the worker", commands::ExtensionRemove { .extension_id = text(WORKER_ID) });
    wait_for_state(host, "the worker is gone", "\"extensions\":[]");
    host.run_ok("close", commands::CloseView { .view_id = view });
}

}
