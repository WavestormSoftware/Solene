// Downloads: FileDownloader observer, path prompt and actions. Owned by the downloads builder.
#include "bridge_internal.h"

#include <AK/Error.h>
#include <AK/LexicalPath.h>
#include <AK/StringView.h>
#include <LibCore/Promise.h>
#include <LibURL/Parser.h>
#include <LibWebView/Application.h>
#include <LibWebView/FileDownloader.h>

#include <cerrno>
#include <string>
#include <filesystem>
#include <utility>
#include <unistd.h>
#include <vector>

namespace solene {

namespace {

int32_t download_status_code(WebView::FileDownloader::DownloadStatus status)
{
    switch (status) {
    case WebView::FileDownloader::DownloadStatus::InProgress:
        return SOLENE_DOWNLOAD_STATUS_IN_PROGRESS;
    case WebView::FileDownloader::DownloadStatus::Paused:
        return SOLENE_DOWNLOAD_STATUS_PAUSED;
    case WebView::FileDownloader::DownloadStatus::Completed:
        return SOLENE_DOWNLOAD_STATUS_COMPLETED;
    case WebView::FileDownloader::DownloadStatus::Canceled:
        return SOLENE_DOWNLOAD_STATUS_CANCELED;
    case WebView::FileDownloader::DownloadStatus::Failed:
        return SOLENE_DOWNLOAD_STATUS_FAILED;
    }
    return SOLENE_DOWNLOAD_STATUS_FAILED;
}

struct DownloadEventStrings {
    ByteString url;
    ByteString destination;
    ByteString error;
};

void fill_download_event(solene_event& event, WebView::FileDownloader::Download const& download, int32_t change,
    DownloadEventStrings& strings)
{
    strings.url = download.url.serialize().to_byte_string();
    strings.destination = download.destination.string();
    if (download.error.has_value())
        strings.error = download.error->to_byte_string();
    else
        strings.error = ByteString {};

    auto& payload = event.u.download_changed;
    payload.download_id = download.id;
    payload.change = change;
    payload.status = download_status_code(download.status);
    payload.is_private = download.is_private == WebView::IsPrivate::Yes ? 1 : 0;
    payload.can_resume = download.can_resume ? 1 : 0;
    payload.can_retry = download.can_retry ? 1 : 0;
    payload.waiting_to_retry = download.is_waiting_to_retry ? 1 : 0;
    payload.downloaded_size = download.downloaded_size;
    payload.total_size = download.total_size.value_or(0);
    payload.url = to_c_str(strings.url.view());
    payload.destination = to_c_str(strings.destination.view());
    payload.error = to_c_str(strings.error.view());
}

bool valid_utf8_without_nul(std::string const& value)
{
    solene_str text { value.data(), value.size() };
    return is_well_formed_utf8(text) && !contains_nul(text);
}

}

BridgeDownloadObserver::BridgeDownloadObserver(BridgeEngine& engine)
    : m_engine(engine)
{
}

BridgeDownloadObserver::~BridgeDownloadObserver() = default;

void BridgeDownloadObserver::download_added(WebView::FileDownloader::Download const& download)
{
    m_engine.notify_download_added(download);
}

void BridgeDownloadObserver::download_updated(WebView::FileDownloader::Download const& download)
{
    m_engine.notify_download_updated(download);
}

void BridgeDownloadObserver::download_removed(u64 id, WebView::IsPrivate is_private)
{
    m_engine.notify_download_removed(id, is_private);
}

Badge<WebView::FileDownloaderObserver> BridgeDownloadObserver::badge()
{
    return Badge<WebView::FileDownloaderObserver>(Badge<BridgeDownloadObserver> {});
}

void BridgeEngine::initialize_downloads()
{
    if (m_download_observer || !WebView::Application::is_initialized())
        return;
    auto& downloader = WebView::Application::the().file_downloader();
    m_download_observer = std::make_unique<BridgeDownloadObserver>(*this);
    downloader.add_observer(m_download_observer->badge(), *m_download_observer);
}

void BridgeEngine::shutdown_downloads()
{
    if (m_mode == SOLENE_BRIDGE_MODE_SMOKE_TEST) {
        std::error_code ignored;
        std::filesystem::remove_all(
            std::filesystem::path("/tmp") / ("solene-bridge-smoke-" + std::to_string(getpid()) + "-downloads"),
            ignored);
    }
    if (m_download_observer) {
        if (WebView::Application::is_initialized())
            WebView::Application::the().file_downloader().remove_observer(m_download_observer->badge(), *m_download_observer);
        m_download_observer.reset();
    }

    std::vector<NonnullRefPtr<Core::Promise<ByteString>>> pending;
    pending.reserve(m_pending_download_paths.size());
    for (auto& entry : m_pending_download_paths)
        pending.push_back(entry.second);
    m_pending_download_paths.clear();
    for (auto& promise : pending)
        promise->reject(Error::from_errno(ECANCELED));
}

NonnullRefPtr<Core::Promise<ByteString>> BridgeEngine::ask_user_for_download_path(ByteString const& file)
{
    auto promise = Core::Promise<ByteString>::construct();
    if (!m_callback || m_tearing_down) {
        promise->reject(Error::from_errno(ECANCELED));
        return promise;
    }
    auto path_id = m_next_download_path_id++;
    if (path_id == 0)
        path_id = m_next_download_path_id++;
    m_pending_download_paths.emplace(path_id, promise);

    solene_event event {};
    event.type = SOLENE_EVENT_DOWNLOAD_PATH_REQUESTED;
    event.u.download_path_requested.path_id = path_id;
    event.u.download_path_requested.suggested_path = to_c_str(file.view());
    emit(event);
    return promise;
}

void BridgeEngine::handle_download_url(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto parsed = URL::Parser::basic_parse(StringView { command.text.data(), command.text.size() });
    if (!parsed.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid URL"sv);
        return;
    }
    auto prompt_for_path = command.flag != 0
        ? WebView::ViewImplementation::PromptForPath::Yes
        : WebView::ViewImplementation::PromptForPath::No;
    view->download_url(*parsed, prompt_for_path);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_answer_download_path(Command const& command)
{
    if (command.flag != 0) {
        if (command.text.empty() || command.text[0] != '/' || !valid_utf8_without_nul(command.text)) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid download path"sv);
            return;
        }
    }
    auto pending = m_pending_download_paths.find(command.download_path_id);
    if (pending == m_pending_download_paths.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "unknown download path"sv);
        return;
    }
    auto promise = std::move(pending->second);
    m_pending_download_paths.erase(pending);
    emit_reply(command.request_id, SOLENE_STATUS_OK);

    if (command.flag != 0)
        promise->resolve(ByteString { command.text.data(), command.text.size() });
    else
        promise->reject(Error::from_errno(ECANCELED));
}

void BridgeEngine::handle_download_action(Command const& command)
{
    if (!WebView::Application::is_initialized()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "downloads unavailable"sv);
        return;
    }
    auto& downloader = WebView::Application::the().file_downloader();
    if (!downloader.download(command.download_id).has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "unknown download"sv);
        return;
    }
    switch (command.flag) {
    case SOLENE_DOWNLOAD_ACTION_CANCEL:
        downloader.cancel_download(command.download_id);
        break;
    case SOLENE_DOWNLOAD_ACTION_PAUSE:
        downloader.pause_download(command.download_id);
        break;
    case SOLENE_DOWNLOAD_ACTION_RESUME:
        downloader.resume_download(command.download_id);
        break;
    case SOLENE_DOWNLOAD_ACTION_RETRY:
        downloader.retry_download(command.download_id);
        break;
    case SOLENE_DOWNLOAD_ACTION_REMOVE:
        downloader.remove_inactive_download(command.download_id);
        break;
    default:
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid download action"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_sync_downloads(Command const& command)
{
    if (!WebView::Application::is_initialized()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "downloads unavailable"sv);
        return;
    }
    auto downloads = WebView::Application::the().file_downloader().downloads();
    emit_reply(command.request_id, SOLENE_STATUS_OK);
    for (auto const& download : downloads)
        notify_download_updated(download);
}

void BridgeEngine::notify_download_added(WebView::FileDownloader::Download const& download)
{
    if (m_tearing_down)
        return;
    solene_event event {};
    event.type = SOLENE_EVENT_DOWNLOAD_CHANGED;
    DownloadEventStrings strings;
    fill_download_event(event, download, SOLENE_DOWNLOAD_CHANGE_ADDED, strings);
    emit(event);
}

void BridgeEngine::notify_download_updated(WebView::FileDownloader::Download const& download)
{
    if (m_tearing_down)
        return;
    solene_event event {};
    event.type = SOLENE_EVENT_DOWNLOAD_CHANGED;
    DownloadEventStrings strings;
    fill_download_event(event, download, SOLENE_DOWNLOAD_CHANGE_UPDATED, strings);
    emit(event);
}

void BridgeEngine::notify_download_removed(u64 id, WebView::IsPrivate is_private)
{
    if (m_tearing_down)
        return;
    solene_event event {};
    event.type = SOLENE_EVENT_DOWNLOAD_CHANGED;
    event.u.download_changed.download_id = id;
    event.u.download_changed.change = SOLENE_DOWNLOAD_CHANGE_REMOVED;
    event.u.download_changed.status = SOLENE_DOWNLOAD_STATUS_IN_PROGRESS;
    event.u.download_changed.is_private = is_private == WebView::IsPrivate::Yes ? 1 : 0;
    emit(event);
}

}
