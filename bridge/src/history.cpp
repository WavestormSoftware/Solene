// History store and history commands.

#include "bridge_internal.h"

#include <AK/Error.h>
#include <LibDatabase/Database.h>
#include <LibURL/Parser.h>
#include <algorithm>
#include <LibWebView/FaviconStore.h>
#include <LibWebView/Profile.h>

namespace solene {

void BridgeEngine::initialize_history()
{
    if (m_history_initialized)
        return;
    m_history_initialized = true;

    auto const& profile = WebView::Application::the().profile();
    if (m_private_profile || profile.is_temporary() || profile.paths().data.is_empty()) {
        // Temporary profiles (headless smoke runs) and private runs keep
        // history in memory only so nothing reaches disk.
        m_history_store = WebView::HistoryStore::create();
        return;
    }

    auto created = [&]() -> ErrorOr<void> {
        Database::Database::Options options;
        auto database = TRY(Database::Database::create(profile.paths().data, "History"sv, options));

        auto favicons_check = TRY(WebView::FaviconStore::migrate_schema(*database, Database::MigrationMode::CheckOnly));
        auto history_check = TRY(WebView::HistoryStore::migrate_schema(*database, Database::MigrationMode::CheckOnly));
        if (favicons_check != Database::MigrationOutcome::Success || history_check != Database::MigrationOutcome::Success)
            return Error::from_string_literal("History database was created by a newer browser version");
        if (TRY(WebView::FaviconStore::migrate_schema(*database)) != Database::MigrationOutcome::Success)
            return Error::from_string_literal("Could not migrate the favicon database");
        if (TRY(WebView::HistoryStore::migrate_schema(*database)) != Database::MigrationOutcome::Success)
            return Error::from_string_literal("Could not migrate the History database");

        m_history_store = TRY(WebView::HistoryStore::create(*database));
        m_history_database = database;
        return {};
    }();

    if (created.is_error()) {
        warnln("solene-bridge: history will not be persisted this session: {}", created.error());
        m_history_database = nullptr;
        m_history_store = WebView::HistoryStore::create();
    }
}

void BridgeEngine::shutdown_history()
{
    m_history_store = nullptr;
    m_history_database = nullptr;
    m_history_initialized = false;
}

void BridgeEngine::record_history_visit(URL::URL const& url, Optional<String> const& title, WebView::HistoryVisitTransition transition)
{
    if (!m_history_store)
        return;
    m_history_store->record_visit(url, title, UnixDateTime::now(), transition);
}

void BridgeEngine::record_history_title(URL::URL const& url, String const& title)
{
    if (!m_history_store)
        return;
    m_history_store->update_title(url, title);
}

void BridgeView::did_visit_page(URL::URL const& url, Optional<String> const& title, WebView::HistoryVisitTransition transition)
{
    if (is_private() == WebView::IsPrivate::Yes)
        return;
    auto scheme = url.scheme();
    if (scheme == "solene"sv || scheme == "about"sv || scheme == "data"sv)
        return;
    m_engine.record_history_visit(url, title, transition);
}

void BridgeView::did_change_visited_page_title(URL::URL const& url, String const& title)
{
    if (is_private() == WebView::IsPrivate::Yes)
        return;
    auto scheme = url.scheme();
    if (scheme == "solene"sv || scheme == "about"sv || scheme == "data"sv)
        return;
    m_engine.record_history_title(url, title);
}

void BridgeEngine::handle(commands::HistoryList const& command)
{
    events::HistoryListResult result { .request_id = command.request_id };
    if (m_history_store) {
        auto limit = command.limit == 0 ? 100uz : command.limit;
        for (auto const& entry : m_history_store->list_entries(command.query, command.offset, limit)) {
            result.entries.append({
                .url = entry.url,
                .title = entry.title.value_or({}),
                .visit_count = static_cast<i64>(entry.visit_count),
                .last_visited_unix = entry.last_visited_time.seconds_since_epoch(),
            });
        }
    }
    reply_ok(command);
    emit(result);
}

void BridgeEngine::handle(commands::HistoryRemove const& command)
{
    auto parsed = URL::Parser::basic_parse(command.url.bytes_as_string_view());
    if (!parsed.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid history url"sv);
        return;
    }
    if (m_history_store)
        m_history_store->remove_entry_for_url(*parsed, WebView::RemoveHistoryEntryEngagements::Yes);
    reply_ok(command);
}

}
