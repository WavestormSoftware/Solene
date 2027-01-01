// Downloads: FileDownloader observer, path prompt and actions.
#include "bridge_internal.h"

#include <AK/Error.h>
#include <AK/LexicalPath.h>
#include <AK/StringView.h>
#include <LibCore/Promise.h>
#include <LibCore/StandardPaths.h>
#include <LibCore/System.h>
#include <LibURL/Parser.h>
#include <LibWebView/Application.h>
#include <LibWebView/FileDownloader.h>

#include <cerrno>
#include <string>
#include <LibFileSystem/FileSystem.h>
#include <filesystem>
#include <utility>
#include <vector>

namespace solene {

namespace {

protocol::DownloadStatus status_of(WebView::FileDownloader::Download const& download)
{
    switch (download.status) {
    case WebView::FileDownloader::DownloadStatus::InProgress:
        return protocol::DownloadStatus::InProgress;
    case WebView::FileDownloader::DownloadStatus::Paused:
        return protocol::DownloadStatus::Paused;
    case WebView::FileDownloader::DownloadStatus::Completed:
        return protocol::DownloadStatus::Completed;
    case WebView::FileDownloader::DownloadStatus::Canceled:
        return protocol::DownloadStatus::Canceled;
    case WebView::FileDownloader::DownloadStatus::Failed:
        return protocol::DownloadStatus::Failed;
    }
    return protocol::DownloadStatus::Failed;
}

}

ByteString smoke_test_download_directory()
{
    return LexicalPath::join(Core::StandardPaths::tempfile_directory(), ByteString::formatted("solene-bridge-smoke-{}-downloads", Core::System::getpid())).string();
}

BridgeDownloadObserver::BridgeDownloadObserver(BridgeEngine& engine)
    : m_engine(engine)
{
}

BridgeDownloadObserver::~BridgeDownloadObserver() = default;

void BridgeDownloadObserver::download_added(WebView::FileDownloader::Download const& download)
{
    m_engine.notify_download(protocol::DownloadChange::Added, download);
}

void BridgeDownloadObserver::download_updated(WebView::FileDownloader::Download const& download)
{
    m_engine.notify_download(protocol::DownloadChange::Updated, download);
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
            std::filesystem::path(smoke_test_download_directory().characters()),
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

    emit(events::DownloadPathRequested { .path_id = path_id, .suggested_path = to_text(file) });
    return promise;
}

void BridgeEngine::handle(commands::DownloadUrl const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto parsed = URL::Parser::basic_parse(command.url.bytes_as_string_view());
    if (!parsed.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid URL"sv);
        return;
    }
    if (!view->save_from_context_menu(*parsed, command.prompt_for_path)) {
        // URLs with an opaque path, such as data: URLs, do not contain a usable filename.
        auto name = parsed->has_an_opaque_path() ? ByteString {} : parsed->basename();
        auto& application = WebView::Application::the();
        NonnullRefPtr<WebView::BrowsingSession> session = view->session();
        if (!session->may_start_download()) {
            reply_error(command, Failure::Backend, "the private session ended"sv);
            return;
        }
        if (command.prompt_for_path) {
            application.path_for_downloaded_file(name)->when_resolved([weak_session = session->make_weak_ptr(), url = *parsed](LexicalPath const& path) {
                // A private session can end while the user chooses, and takes its cookies with it.
                auto session = weak_session.strong_ref();
                if (!session || !session->may_start_download())
                    return;
                // Who chose the name of a file that is there was asked whether to replace it.
                auto replace = FileSystem::exists(path.string())
                    ? WebView::FileDownloader::MayReplaceDestination::Yes
                    : WebView::FileDownloader::MayReplaceDestination::No;
                WebView::Application::the().file_downloader().download_file(*session, url, path, replace);
            });
        } else if (auto path = application.default_path_for_downloaded_file(name); path.is_error()) {
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", path.error())));
            return;
        } else {
            application.file_downloader().download_file(*session, *parsed, path.release_value());
        }
    }
    reply_ok(command);
}

void BridgeEngine::handle(commands::AnswerDownloadPath const& command)
{
    auto pending = m_pending_download_paths.find(command.path_id);
    if (pending == m_pending_download_paths.end()) {
        reply_error(command, Failure::InvalidRequest, "unknown download path"sv);
        return;
    }
    auto promise = std::move(pending->second);
    m_pending_download_paths.erase(pending);
    reply_ok(command);

    if (command.path.has_value())
        promise->resolve(command.path->to_byte_string());
    else
        promise->reject(Error::from_errno(ECANCELED));
}

void BridgeEngine::handle(commands::DownloadAction const& command)
{
    if (!WebView::Application::is_initialized()) {
        reply_error(command, Failure::Backend, "downloads unavailable"sv);
        return;
    }
    auto& downloader = WebView::Application::the().file_downloader();
    if (!downloader.download(command.download_id).has_value()) {
        reply_error(command, Failure::InvalidRequest, "unknown download"sv);
        return;
    }
    switch (command.action) {
    case protocol::DownloadAction::Cancel:
        downloader.cancel_download(command.download_id);
        break;
    case protocol::DownloadAction::Pause:
        downloader.pause_download(command.download_id);
        break;
    case protocol::DownloadAction::Resume:
        downloader.resume_download(command.download_id);
        break;
    case protocol::DownloadAction::Retry:
        downloader.retry_download(command.download_id);
        break;
    case protocol::DownloadAction::Remove:
        downloader.remove_inactive_download(command.download_id);
        break;
    }
    reply_ok(command);
}

void BridgeEngine::handle(commands::SyncDownloads const& command)
{
    if (!WebView::Application::is_initialized()) {
        reply_error(command, Failure::Backend, "downloads unavailable"sv);
        return;
    }
    auto downloads = WebView::Application::the().file_downloader().downloads();
    reply_ok(command);
    for (auto const& download : downloads)
        notify_download(protocol::DownloadChange::Updated, download);
}

void BridgeEngine::notify_download(protocol::DownloadChange change, WebView::FileDownloader::Download const& download)
{
    if (m_tearing_down)
        return;
    Optional<u64> total_size;
    if (download.total_size.value_or(0) != 0)
        total_size = *download.total_size;
    Optional<String> error;
    if (download.error.has_value() && !download.error->is_empty())
        error = *download.error;
    emit(events::DownloadChanged {
        .change = change,
        .download = {
            .id = download.id,
            .url = download.url.serialize(),
            .destination = to_text(download.destination.string()),
            .status = status_of(download),
            .is_private = download.is_private == WebView::IsPrivate::Yes,
            .downloaded_size = download.downloaded_size,
            .total_size = total_size,
            .can_resume = download.can_resume,
            .can_retry = download.can_retry,
            .waiting_to_retry = download.is_waiting_to_retry,
            .error = move(error),
        },
    });
}

void BridgeEngine::notify_download_removed(u64 id, WebView::IsPrivate is_private)
{
    if (m_tearing_down)
        return;
    emit(events::DownloadChanged {
        .change = protocol::DownloadChange::Removed,
        .download = { .id = id, .is_private = is_private == WebView::IsPrivate::Yes },
    });
}

}
