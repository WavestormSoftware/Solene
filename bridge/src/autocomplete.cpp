// History autocomplete and opt-in search suggestions. Owned by the search builder.
#include "bridge_internal.h"

#include <AK/JsonValue.h>
#include <AK/StringUtils.h>
#include <LibCore/EventLoop.h>
#include <LibHTTP/Cookie/Cookie.h>
#include <LibRequests/RequestClient.h>
#include <LibURL/Parser.h>
#include <LibWebView/Settings.h>

#include <algorithm>

namespace solene {

namespace {

Optional<WebView::SearchEngine> select_search_engine(StringView requested)
{
    auto engines = WebView::builtin_search_engines();
    auto matches = [&](WebView::SearchEngine const& engine) {
        auto name = engine.name.bytes_as_string_view();
        if (name.equals_ignoring_ascii_case(requested))
            return true;
        if (requested.equals_ignoring_ascii_case("brave"sv) && name.equals_ignoring_ascii_case("brave search"sv))
            return true;
        if (requested.equals_ignoring_ascii_case("ddg"sv) && name.equals_ignoring_ascii_case("duckduckgo"sv))
            return true;
        return false;
    };
    for (auto const& engine : engines) {
        if (matches(engine))
            return engine;
    }
    for (auto const& engine : engines) {
        if (engine.name.equals_ignoring_ascii_case("duckduckgo"sv))
            return engine;
    }
    if (!engines.is_empty())
        return engines[0];
    return {};
}

ByteString host_subtitle(String const& url)
{
    auto parsed = URL::Parser::basic_parse(url.bytes_as_string_view());
    if (parsed.has_value()) {
        auto host = parsed->serialized_host();
        if (!host.is_empty())
            return ByteString { host };
    }
    return ByteString { "History"sv };
}

bool looks_like_url_or_private_input(StringView trimmed)
{
    if (trimmed.is_empty())
        return true;
    char first = trimmed[0];
    if (first == '!' || first == '/' || trimmed.starts_with("~/"sv))
        return true;
    if (trimmed.contains("://"sv) || trimmed.contains('@'))
        return true;
    if (trimmed.starts_with("about:"sv, CaseSensitivity::CaseInsensitive)
        || trimmed.starts_with("solene:"sv, CaseSensitivity::CaseInsensitive)
        || trimmed.starts_with("file:"sv, CaseSensitivity::CaseInsensitive)
        || trimmed.starts_with("data:"sv, CaseSensitivity::CaseInsensitive)
        || trimmed.starts_with("javascript:"sv, CaseSensitivity::CaseInsensitive)
        || trimmed.starts_with("mailto:"sv, CaseSensitivity::CaseInsensitive)) {
        return true;
    }
    bool has_space = trimmed.contains(' ') || trimmed.contains('\t');
    if (!has_space) {
        if (trimmed.equals_ignoring_ascii_case("localhost"sv)
            || trimmed.contains('.')
            || trimmed.contains(':')
            || trimmed.contains('/')) {
            return true;
        }
    }
    return false;
}

} // namespace

void BridgeEngine::handle_configure_search(Command const& command)
{
    auto requested = StringView { command.text.data(), command.text.size() }.trim_whitespace();
    auto selected = select_search_engine(requested);

    WebView::SearchEngineSettings settings;
    // Never send remote search suggestions in private windows.
    settings.suggestions = (command.flag != 0) && !m_private_profile;
    if (selected.has_value()) {
        m_search_engine_name = selected->name;
        settings.engine = selected;
    } else {
        m_search_engine_name = String {};
    }
    m_search_suggestions_enabled = settings.suggestions;
    if (!m_search_suggestions_enabled && m_suggestions_request) {
        m_suggestions_request_id = 0;
        m_suggestions_request->stop();
        m_suggestions_request = nullptr;
    }
    WebView::Application::settings().set_search_engine_settings(move(settings));
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_autocomplete_query(Command const& command)
{
    size_t limit = command.limit == 0 ? 8 : std::min<size_t>(command.limit, 20);
    StringView query_view { command.text.data(), command.text.size() };
    StringView trimmed_query = query_view.trim_whitespace();

    auto emit_entries = [this](solene_request_id request_id, Vector<ByteString> const& urls,
                            Vector<ByteString> const& titles, Vector<ByteString> const& subtitles,
                            Vector<int32_t> const& sources) {
        Vector<solene_autocomplete_entry> entries;
        entries.ensure_capacity(urls.size());
        for (size_t i = 0; i < urls.size(); ++i) {
            solene_autocomplete_entry entry {};
            entry.url = to_c_str(urls[i].view());
            entry.title = to_c_str(titles[i].view());
            entry.subtitle = to_c_str(subtitles[i].view());
            entry.source = sources[i];
            entry.reserved = 0;
            entries.append(entry);
        }

        solene_event event {};
        event.type = SOLENE_EVENT_AUTOCOMPLETE_RESULTS;
        event.u.autocomplete_results.request_id = request_id;
        event.u.autocomplete_results.entry_count = static_cast<uint32_t>(entries.size());
        event.u.autocomplete_results.reserved = 0;
        event.u.autocomplete_results.entries = entries.is_empty() ? nullptr : entries.data();
        emit(event);
    };

    Vector<ByteString> urls;
    Vector<ByteString> titles;
    Vector<ByteString> subtitles;
    Vector<int32_t> sources;

    Vector<WebView::HistoryEntry> history_entries;
    if (auto* store = history_store()) {
        if (trimmed_query.is_empty())
            history_entries = store->list_entries(StringView {}, 0, limit);
        else
            history_entries = store->autocomplete_entries(query_view, limit);
    }
    urls.ensure_capacity(history_entries.size());
    titles.ensure_capacity(history_entries.size());
    subtitles.ensure_capacity(history_entries.size());
    sources.ensure_capacity(history_entries.size());
    for (auto const& entry : history_entries) {
        ByteString url = entry.url.to_byte_string();
        ByteString title = entry.title.has_value() ? entry.title.value().to_byte_string() : ByteString {};
        if (title.is_empty())
            title = url;
        urls.append(move(url));
        titles.append(move(title));
        subtitles.append(host_subtitle(entry.url));
        sources.append(SOLENE_AUTOCOMPLETE_SOURCE_HISTORY);
    }

    emit_reply(command.request_id, SOLENE_STATUS_OK);
    emit_entries(command.request_id, urls, titles, subtitles, sources);

    // Cancel any older remote suggestions request before possibly starting a
    // new one. The callback below ignores stale request IDs.
    if (m_suggestions_request) {
        m_suggestions_request_id = 0;
        m_suggestions_request->stop();
        m_suggestions_request = nullptr;
    }

    if (!m_search_suggestions_enabled || m_private_profile || trimmed_query.is_empty())
        return;
    if (looks_like_url_or_private_input(trimmed_query))
        return;

    auto const& search_settings = WebView::Application::settings().search_engine_settings();
    if (!search_settings.engine.has_value())
        return;
    WebView::SearchEngine search_engine = *search_settings.engine;
    auto suggestions_url = search_engine.suggestions_url_for_query(trimmed_query);
    if (!suggestions_url.has_value())
        return;

    auto client_or_error = WebView::Application::request_server_client(WebView::IsPrivate::No);
    if (client_or_error.is_error())
        return;
    auto client = client_or_error.release_value();

    HTTP::Cookie::SameSiteContext same_site_context {
        .status = HTTP::Cookie::SameSiteStatus::CrossSite,
        .is_top_level_navigation = false,
        .is_safe_method = true,
    };
    auto request = client->start_request(ByteString { "GET"sv }, *suggestions_url, same_site_context);
    if (!request)
        return;

    ByteString engine_name = search_engine.name.to_byte_string();
    std::weak_ptr<char> lifetime = m_lifetime_token;
    auto request_id = command.request_id;
    request->set_buffered_request_finished_callback(
        [this, request_id, limit, engine = move(search_engine), engine_name = move(engine_name), lifetime, emit_entries](
            u64,
            Requests::RequestTimingInfo const&,
            Optional<Requests::NetworkError> const& network_error,
            NonnullRefPtr<HTTP::HeaderList>,
            Optional<u32> response_code,
            Optional<String> const&,
            Requests::CacheState,
            Core::ImmutableBytes payload) {
            // The engine may have been torn down while the request callback was queued.
            if (!lifetime.lock() || m_tearing_down)
                return;
            if (request_id != m_suggestions_request_id)
                return;
            m_suggestions_request_id = 0;
            auto* completed_request = m_suggestions_request.ptr();
            Core::deferred_invoke([this, lifetime, completed_request] {
                if (!lifetime.lock())
                    return;
                if (m_suggestions_request.ptr() == completed_request)
                    m_suggestions_request = nullptr;
            });

            if (network_error.has_value() || !response_code.has_value() || *response_code != 200 || payload.is_empty())
                return;

            auto bytes = payload.bytes();
            if (bytes.is_empty())
                return;
            auto json_or_error = JsonValue::from_string(StringView { reinterpret_cast<char const*>(bytes.data()), bytes.size() });
            if (json_or_error.is_error())
                return;
            auto json = json_or_error.release_value();

            Vector<String> suggestion_texts;
            suggestion_texts.ensure_capacity(limit);
            auto collect = [&](JsonArray const& array) {
                for (auto const& value : array.values()) {
                    if (!value.is_string())
                        continue;
                    auto const& text = value.as_string();
                    if (text.is_empty())
                        continue;
                    suggestion_texts.append(text);
                    if (suggestion_texts.size() >= limit)
                        break;
                }
            };

            if (json.is_array()) {
                auto const& array = json.as_array();
                if (array.size() >= 2 && array[1].is_array())
                    collect(array[1].as_array());
                else
                    collect(array);
            } else if (json.is_object()) {
                auto const& object = json.as_object();
                if (auto suggestions = object.get_array("suggestions"sv); suggestions.has_value())
                    collect(*suggestions);
                else if (auto suggestions = object.get_array("ac"sv); suggestions.has_value())
                    collect(*suggestions);
            }
            if (suggestion_texts.is_empty())
                return;

            Vector<ByteString> urls;
            Vector<ByteString> titles;
            Vector<ByteString> subtitles;
            Vector<int32_t> sources;
            urls.ensure_capacity(suggestion_texts.size());
            titles.ensure_capacity(suggestion_texts.size());
            subtitles.ensure_capacity(suggestion_texts.size());
            sources.ensure_capacity(suggestion_texts.size());
            for (auto const& text : suggestion_texts) {
                auto navigation_url = engine.format_search_query_for_navigation(text.bytes_as_string_view()).to_byte_string();
                urls.append(move(navigation_url));
                titles.append(text.to_byte_string());
                subtitles.append(engine_name);
                sources.append(SOLENE_AUTOCOMPLETE_SOURCE_SEARCH);
            }
            emit_entries(request_id, urls, titles, subtitles, sources);
        });

    m_suggestions_request = request;
    m_suggestions_request_id = command.request_id;
}

void BridgeEngine::shutdown_autocomplete()
{
    m_suggestions_request_id = 0;
    if (m_suggestions_request) {
        m_suggestions_request->stop();
        m_suggestions_request = nullptr;
    }
    m_autocomplete_service = nullptr;
    m_search_engine_name = String {};
    m_search_suggestions_enabled = false;
}

} // namespace solene
