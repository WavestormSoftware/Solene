// History store and history commands.

#include "bridge_internal.h"

#include <AK/Error.h>
#include <LibDatabase/Database.h>
#include <LibURL/Parser.h>
#include <algorithm>
#include <LibWebView/FaviconStore.h>
#include <LibWebView/Profile.h>

namespace solene {

static std::string to_std_string(ByteString const& value)
{
    return std::string { value.characters(), value.length() };
}

static std::string to_std_string(String const& value)
{
    auto bytes = value.to_byte_string();
    return to_std_string(bytes);
}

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

void BridgeEngine::handle_history_list(Command const& command)
{
    emit_reply(command.request_id, SOLENE_STATUS_OK);

    if (!m_history_store) {
        solene_event event {};
        event.type = SOLENE_EVENT_HISTORY_LIST;
        event.u.history_list.request_id = command.request_id;
        event.u.history_list.entry_count = 0;
        event.u.history_list.reserved = 0;
        event.u.history_list.entries = nullptr;
        emit(event);
        return;
    }

    auto query = StringView { command.text.data(), command.text.size() };
    auto offset = static_cast<size_t>(command.offset);
    auto limit = command.limit == 0 ? 100uz : std::min<size_t>(command.limit, 1000);
    auto entries = m_history_store->list_entries(query, offset, limit);

    std::vector<std::string> urls;
    std::vector<std::string> titles;
    urls.reserve(entries.size());
    titles.reserve(entries.size());
    std::vector<solene_history_entry> out;
    out.reserve(entries.size());

    for (auto const& entry : entries) {
        urls.push_back(to_std_string(entry.url));
        if (entry.title.has_value())
            titles.push_back(to_std_string(*entry.title));
        else
            titles.emplace_back();
    }

    for (size_t i = 0; i < entries.size(); ++i) {
        auto const& entry = entries[i];
        solene_history_entry item {};
        item.url.data = urls[i].data();
        item.url.len = urls[i].size();
        item.title.data = titles[i].data();
        item.title.len = titles[i].size();
        item.visit_count = entry.visit_count;
        item.last_visited_unix = entry.last_visited_time.seconds_since_epoch();
        out.push_back(item);
    }

    solene_event event {};
    event.type = SOLENE_EVENT_HISTORY_LIST;
    event.u.history_list.request_id = command.request_id;
    event.u.history_list.entry_count = static_cast<uint32_t>(out.size());
    event.u.history_list.reserved = 0;
    event.u.history_list.entries = out.empty() ? nullptr : out.data();
    emit(event);
}

void BridgeEngine::handle_history_remove(Command const& command)
{
    if (command.text.empty()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "empty history url"sv);
        return;
    }
    auto parsed = URL::Parser::basic_parse(StringView { command.text.data(), command.text.size() });
    if (!parsed.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid history url"sv);
        return;
    }
    if (m_history_store)
        m_history_store->remove_entry_for_url(*parsed, WebView::RemoveHistoryEntryEngagements::Yes);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

}
