// What is known about a site and what it stored here.

#include "bridge_internal.h"
#include "wire.h"

#include <AK/QuickSort.h>
#include <LibURL/Parser.h>
#include <LibURL/PublicSuffixData.h>
#include <LibWebCommon/StorageAPI/StorageKey.h>
#include <LibWebView/BrowsingSession.h>
#include <LibWebView/CookieJar.h>
#include <LibWebView/FileSystemStore.h>
#include <LibWebView/IndexedDBRegistry.h>
#include <LibWebView/IndexedDBStore.h>
#include <LibWebView/PermissionManager.h>
#include <LibWebView/RequestServerManager.h>
#include <LibWebView/ServiceWorkerRegistry.h>
#include <LibWebView/StorageJar.h>

namespace solene {

namespace {

using WebView::BrowsingSession;

constexpr auto CLEAR_LIMIT = AK::Duration::from_seconds(60);

// The registrable domain, or the host itself for an address or a name without one, such as localhost.
String site_of_host(StringView host)
{
    if (host.starts_with('.'))
        host = host.substring_view(1);
    auto site = URL::PublicSuffixData::find_matching_registrable_domain(host, URL::PublicSuffixData::IncludeStarRule::Yes);
    return site.has_value() ? site.release_value() : to_text(host);
}

Optional<URL::URL> web_origin_of(StringView storage_key)
{
    auto url = URL::Parser::basic_parse(storage_key);
    if (!url.has_value() || !url->scheme().is_one_of("http"sv, "https"sv))
        return {};
    return url;
}

// Every origin that stored something on disk. Private sessions are not listed.
HashTable<String> stored_origins(BrowsingSession& session)
{
    auto const first = String {};
    auto const end = String::from_code_point(0x10ffff);
    HashTable<String> origins;
    auto add = [&](Vector<String> const& keys) {
        for (auto const& key : keys)
            origins.set(key);
    };
    add(session.storage_jar->storage_keys_in_range(first, end));
    if (session.indexed_db_store)
        add(session.indexed_db_store->storage_keys_in_range(first, end));
    if (session.file_system_store)
        add(session.file_system_store->storage_keys_in_range(first, end));
    return origins;
}

u64 stored_bytes(BrowsingSession& session, String const& storage_key)
{
    auto bytes = session.storage_jar->usage(storage_key) + WebView::IndexedDBRegistry::the().usage(session, storage_key);
    if (session.file_system_store)
        bytes += session.file_system_store->usage(storage_key);
    return bytes;
}

RefPtr<BrowsingSession> session_of(BridgeView const& view)
{
    if (view.is_private() == WebView::IsPrivate::Yes)
        return WebView::Application::private_session_if_open();
    return WebView::Application::default_session();
}

void clear_site(BrowsingSession& session, String const& site)
{
    for (auto& cookie : session.cookie_jar->get_all_cookies()) {
        if (site_of_host(cookie.domain) != site)
            continue;
        cookie.expiry_time = UnixDateTime::earliest();
        session.cookie_jar->update_cookie(move(cookie));
    }

    auto origins = stored_origins(session);
    // What only lives in memory or belongs to a service worker is in no list; these two are where sites live.
    origins.set(MUST(String::formatted("https://{}", site)));
    origins.set(MUST(String::formatted("https://www.{}", site)));
    WebView::ViewImplementation::for_each_view([&](WebView::ViewImplementation& view) {
        if (view.has_traversable())
            origins.set(view.url().origin().serialize());
        return IterationDecision::Continue;
    });
    for (auto const& key : origins) {
        auto url = web_origin_of(key);
        if (!url.has_value() || site_of_host(url->serialized_host()) != site)
            continue;
        session.storage_jar->clear_storage_key(Web::StorageAPI::StorageEndpointType::LocalStorage, key);
        if (session.file_system_store)
            session.file_system_store->clear_storage_key(key);
        WebView::IndexedDBRegistry::the().clear_site_data_of(session, key);
        session.service_worker_registry->clear_site_data_of(Web::StorageAPI::obtain_a_storage_key_for_non_storage_purposes(url->origin()));
        WebView::ViewImplementation::for_each_view([&](WebView::ViewImplementation& view) {
            if (view.has_traversable())
                view.traversable().session_storage().clear_storage_key(Web::StorageAPI::StorageEndpointType::SessionStorage, key);
            return IterationDecision::Continue;
        });
    }
}

Web::Permissions::PermissionName to_web(protocol::PermissionKind kind)
{
    using Name = Web::Permissions::PermissionName;
    switch (kind) {
    case protocol::PermissionKind::Camera:
        return Name::Camera;
    case protocol::PermissionKind::Geolocation:
        return Name::Geolocation;
    case protocol::PermissionKind::Microphone:
        return Name::Microphone;
    case protocol::PermissionKind::Notifications:
        return Name::Notifications;
    }
    VERIFY_NOT_REACHED();
}

protocol::PermissionKind to_protocol(Web::Permissions::PermissionName name)
{
    using Name = Web::Permissions::PermissionName;
    switch (name) {
    case Name::Camera:
        return protocol::PermissionKind::Camera;
    case Name::Geolocation:
        return protocol::PermissionKind::Geolocation;
    case Name::Microphone:
        return protocol::PermissionKind::Microphone;
    case Name::Notifications:
        return protocol::PermissionKind::Notifications;
    }
    VERIFY_NOT_REACHED();
}

protocol::PermissionSetting to_protocol(Optional<WebView::PermissionDecision> decision)
{
    if (!decision.has_value())
        return protocol::PermissionSetting::Ask;
    return *decision == WebView::PermissionDecision::Block ? protocol::PermissionSetting::Block : protocol::PermissionSetting::Allow;
}

#if SOLENE_ENGINE_PATCHED
// `a1b2c3` as `A1:B2:C3`, the way certificates are compared.
String hex_pairs(StringView digits)
{
    StringBuilder builder;
    for (size_t i = 0; i < digits.length(); ++i) {
        if (i != 0 && i % 2 == 0)
            builder.append(':');
        builder.append(to_ascii_uppercase(digits[i]));
    }
    return MUST(builder.to_string());
}
#endif

protocol::ConnectionInfo connection_of(BridgeView const& view)
{
    using State = protocol::ConnectionState;
    protocol::ConnectionInfo connection;
    auto const& url = view.url();
    if (url.scheme() == "http"sv)
        connection.state = State::NotSecure;
    else if (url.scheme() == "https"sv)
        connection.state = State::Unknown;
    else
        connection.state = State::Internal;
#if SOLENE_ENGINE_PATCHED
    connection.proxied = WebView::Application::proxy_configuration(view.is_private()).proxy_for(url).has_value();
    auto info = view.connection_info();
    if (!info.has_value())
        return connection;
    connection.http_version = to_text(info->http_version);
    if (!info->is_https) {
        connection.state = State::NotSecure;
        return connection;
    }
    // A page from the cache alone has no certificate to show, so it gets no lock either.
    if (!info->tls.has_value())
        return connection;
    auto const& tls = *info->tls;
    connection.state = tls.may_rely_on_certificate_exception ? State::BadCertificate : State::Secure;
    if (tls.may_rely_on_certificate_exception)
        connection.problem = "The certificate was accepted by hand."_string;
    connection.protocol = MUST(tls.protocol_version.replace("TLSv"sv, "TLS "sv, ReplaceMode::FirstOnly));
    connection.cipher = tls.cipher;
    connection.subject = tls.subject_common_name.is_empty() ? tls.subject_organization : tls.subject_common_name;
    connection.issuer = tls.issuer_organization.is_empty() ? tls.issuer_common_name : tls.issuer_organization;
    connection.valid_from_unix = tls.not_before.seconds_since_epoch();
    connection.valid_until_unix = tls.not_after.seconds_since_epoch();
    connection.fingerprint = hex_pairs(tls.sha256_fingerprint);
#endif
    return connection;
}

}

void BridgeEngine::handle(commands::GetSiteInfo const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    protocol::SiteInfo info { .connection = connection_of(*view) };
    for (auto const& row : view->site_permission_rows())
        info.permissions.append({ .permission = to_protocol(row.name), .setting = to_protocol(row.decision) });
    auto url = web_origin_of(view->url().serialize());
    if (auto session = session_of(*view); session && url.has_value()) {
        auto site = site_of_host(url->serialized_host());
        for (auto const& cookie : session->cookie_jar->get_all_cookies()) {
            if (site_of_host(cookie.domain) == site)
                ++info.cookies;
        }
        info.stored_bytes = stored_bytes(*session, url->origin().serialize());
    }
    reply_ok(command);
    emit(events::SiteInfoResult { .request_id = command.request_id, .view_id = command.view_id, .info = move(info) });
}

void BridgeEngine::handle(commands::SetSitePermission const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto url = web_origin_of(command.origin);
    if (!url.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid origin"sv);
        return;
    }
    Optional<WebView::PermissionDecision> decision;
    if (command.setting == protocol::PermissionSetting::Allow)
        decision = WebView::PermissionDecision::Allow;
    else if (command.setting == protocol::PermissionSetting::Block)
        decision = WebView::PermissionDecision::Block;
    view->set_site_permission(url->origin(), to_web(command.permission), decision);
    reply_ok(command);
}

void BridgeEngine::handle(commands::ListSiteData const& command)
{
    auto& session = WebView::Application::default_session();
    HashMap<String, protocol::SiteData> sites;
    auto entry_for = [&](String const& site) -> protocol::SiteData& {
        return sites.ensure(site, [&] { return protocol::SiteData { .site = site }; });
    };
    for (auto const& cookie : session.cookie_jar->get_all_cookies())
        ++entry_for(site_of_host(cookie.domain)).cookies;
    for (auto const& origin : stored_origins(session)) {
        if (auto url = web_origin_of(origin); url.has_value())
            entry_for(site_of_host(url->serialized_host())).stored_bytes += stored_bytes(session, origin);
    }
    events::SiteDataResult result { .request_id = command.request_id };
    for (auto& [site, data] : sites)
        result.sites.append(move(data));
    quick_sort(result.sites, [](auto const& a, auto const& b) { return a.site < b.site; });
    // The host refuses longer lists.
    if (result.sites.size() > wire::max_list_length)
        result.sites.shrink(wire::max_list_length);
    reply_ok(command);
    emit(result);
}

void BridgeEngine::handle(commands::ClearSite const& command)
{
    auto host = URL::Parser::parse_host(command.site);
    if (!host.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid site"sv);
        return;
    }
    auto site = site_of_host(host->serialize());
    clear_site(WebView::Application::default_session(), site);
    if (auto session = WebView::Application::private_session_if_open())
        clear_site(*session, site);
    for (auto scheme : { "https"sv, "http"sv }) {
        auto url = URL::Parser::basic_parse(MUST(String::formatted("{}://{}", scheme, site)));
        if (!url.has_value())
            continue;
        if (auto cache_site = URL::Site::serialize_for_partitioning(url->origin()); cache_site.has_value())
            WebView::Application::request_server_manager().clear_cache_of_site(*cache_site);
    }
    reply_ok(command);
}

void BridgeEngine::handle(commands::ClearData const& command)
{
    using Options = WebView::Application::ClearBrowsingDataOptions;
    auto const& what = command.options;
    auto choice = [](bool yes) { return yes ? Options::Delete::Yes : Options::Delete::No; };
    auto since = what.since_unix > 0 ? UnixDateTime::from_seconds_since_epoch(what.since_unix) : UnixDateTime::earliest();
    // The bridge keeps its own history; the engine only removes what crash reports hold of it.
    if (what.history && m_history_store)
        m_history_store->remove_entries_accessed_since(since);
    auto promise = WebView::Application::the().clear_browsing_data({
        .since = since,
        .delete_cached_files = choice(what.cache),
        .delete_history = choice(what.history),
        .delete_download_history = choice(what.downloads),
        .delete_site_data = choice(what.cookies_and_storage),
    });
    auto done = when_answered(command, CLEAR_LIMIT, [this, command](bool succeeded) {
        if (succeeded)
            reply_ok(command);
        else
            reply_error(command, Failure::Backend, "some data could not be cleared"sv);
    });
    promise->when_resolved([done](auto&) mutable { done(true); });
    promise->when_rejected([done](auto&) mutable { done(false); });
}

}
