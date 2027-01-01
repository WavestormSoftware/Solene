// History autocomplete and opt-in search suggestions.
#include "bridge_internal.h"

#include <AK/JsonObject.h>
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
    auto engines = WebView::Application::settings().search_engines();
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

String host_subtitle(String const& url)
{
    auto parsed = URL::Parser::basic_parse(url.bytes_as_string_view());
    if (parsed.has_value()) {
        auto host = parsed->serialized_host();
        if (!host.is_empty())
            return String::from_utf8_with_replacement_character(host);
    }
    return "History"_string;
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

void BridgeEngine::handle(commands::ConfigureSearch const& command)
{
    auto requested = command.engine.bytes_as_string_view().trim_whitespace();
    auto selected = select_search_engine(requested);

    // Never send remote search suggestions in private windows.
    m_search_suggestions_enabled = command.suggestions && !m_private_profile;
    m_search_engine_name = selected.has_value() ? selected->name : String {};
    if (!m_search_suggestions_enabled && m_suggestions_request) {
        m_suggestions_request_id = 0;
        m_suggestions_request->stop();
        m_suggestions_request = nullptr;
    }
    JsonObject search_engine;
    search_engine.set("engine"sv, selected.has_value() ? JsonValue { m_search_engine_name } : JsonValue {});
    search_engine.set("suggestions"sv, m_search_suggestions_enabled);
    JsonObject changes;
    changes.set("searchEngine"sv, move(search_engine));
    WebView::Application::settings().apply_changes(changes.serialized());
    reply_ok(command);
}

void BridgeEngine::handle(commands::AutocompleteQuery const& command)
{
    size_t limit = command.limit == 0 ? 8 : std::min<size_t>(command.limit, 20);
    StringView trimmed_query = command.query.bytes_as_string_view().trim_whitespace();

    events::AutocompleteResults results { .request_id = command.request_id };
    if (auto* store = history_store()) {
        auto history_entries = trimmed_query.is_empty()
            ? store->list_entries(StringView {}, 0, limit)
            : store->autocomplete_entries(command.query, limit);
        for (auto const& entry : history_entries) {
            auto title = entry.title.value_or({});
            results.entries.append({
                .url = entry.url,
                .title = title.is_empty() ? entry.url : title,
                .subtitle = host_subtitle(entry.url),
                .source = protocol::AutocompleteSource::History,
            });
        }
    }

    reply_ok(command);
    emit(results);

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

    auto client_or_error = WebView::Application::request_server_client();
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

    std::weak_ptr<char> lifetime = m_lifetime_token;
    auto request_id = command.request_id;
    request->set_buffered_request_finished_callback(
        [this, request_id, limit, engine = move(search_engine), lifetime](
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

            events::AutocompleteResults results { .request_id = request_id };
            for (auto& text : suggestion_texts) {
                auto url = engine.format_search_query_for_navigation(text);
                results.entries.append({
                    .url = move(url),
                    .title = move(text),
                    .subtitle = engine.name,
                    .source = protocol::AutocompleteSource::Search,
                });
            }
            emit(results);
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
