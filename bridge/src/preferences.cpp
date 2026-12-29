// The settings that live in the engine, and the proxy.

#include "bridge_internal.h"

#include <LibURL/Parser.h>
#include <LibWebView/Settings.h>
#if SOLENE_ENGINE_PATCHED
#    include <LibWebView/ProxySettings.h>
#endif

namespace solene {

namespace {

// Empty when the server has no usable name.
Optional<WebView::DNSSettings> dns_settings_of(protocol::Preferences const& preferences)
{
    if (preferences.dns_mode == protocol::DnsMode::System)
        return WebView::DNSSettings { WebView::SystemDNS {} };

    bool over_https = preferences.dns_mode == protocol::DnsMode::OverHttps;
    auto text = preferences.dns_server.bytes_as_string_view();
    auto url = URL::Parser::basic_parse(over_https ? String::from_utf8_without_validation(text.bytes()) : MUST(String::formatted("tls://{}", text)));
    if (!url.has_value() || !url->host().has_value() || (over_https && url->scheme() != "https"sv))
        return {};
    auto host = url->serialized_host().to_byte_string();
    if (host.is_empty())
        return {};
    if (over_https) {
        return WebView::DNSSettings { WebView::DNSOverHTTPS {
            .server_address = move(host),
            .port = url->port().value_or(443),
            .path = url->serialize_path().to_byte_string(),
            .validate_dnssec_locally = false,
        } };
    }
    return WebView::DNSSettings { WebView::DNSOverTLS {
        .server_address = move(host),
        .port = url->port().value_or(853),
        .validate_dnssec_locally = false,
    } };
}

Web::HTML::AutoplayPolicy to_web(protocol::AutoplayMode mode)
{
    switch (mode) {
    case protocol::AutoplayMode::Allow:
        return Web::HTML::AutoplayPolicy::AllowAudioAndVideo;
    case protocol::AutoplayMode::BlockAudio:
        return Web::HTML::AutoplayPolicy::BlockAudio;
    case protocol::AutoplayMode::BlockAll:
        return Web::HTML::AutoplayPolicy::BlockAudioAndVideo;
    }
    VERIFY_NOT_REACHED();
}

WebView::ThemePreference to_web(protocol::PageScheme scheme)
{
    switch (scheme) {
    case protocol::PageScheme::Auto:
        return WebView::ThemePreference::System;
    case protocol::PageScheme::Light:
        return WebView::ThemePreference::Light;
    case protocol::PageScheme::Dark:
        return WebView::ThemePreference::Dark;
    }
    VERIFY_NOT_REACHED();
}

#if SOLENE_ENGINE_PATCHED
// Errors never repeat the address: it could hold a password.
ErrorOr<WebView::ProxySettings> proxy_settings_of(protocol::ProxyOptions const& options)
{
    using Mode = WebView::ProxySettings::Mode;
    using Type = HTTP::Proxy::Type;
    WebView::ProxySettings settings;
    for (auto const& host : options.bypass)
        settings.bypass.append(host.to_byte_string());
    if (options.mode != protocol::ProxyMode::Manual) {
        settings.mode = options.mode == protocol::ProxyMode::None ? Mode::Direct : Mode::System;
        return settings;
    }

    auto url = URL::Parser::basic_parse(options.url);
    if (!url.has_value() || !url->host().has_value())
        return Error::from_string_literal("the proxy address is not valid");
    if (!url->username().is_empty() || !url->password().is_empty())
        return Error::from_string_literal("the proxy login does not belong in the address");
    settings.mode = Mode::Manual;
    settings.host = url->serialized_host().to_byte_string();
    settings.username = options.username.to_byte_string();
    settings.password = options.password.to_byte_string();
    if (url->scheme() == "http"sv) {
        settings.type = Type::HTTP;
        settings.port = url->port().value_or(80);
    } else if (url->scheme() == "https"sv) {
        settings.type = Type::HTTPS;
        settings.port = url->port().value_or(443);
    } else if (url->scheme().is_one_of("socks5"sv, "socks5h"sv)) {
        // The proxy looks up the names, so that no name server sees them.
        settings.type = Type::SOCKS5Hostname;
        settings.port = url->port().value_or(1080);
    } else {
        return Error::from_string_literal("the proxy must be http, https or socks5");
    }
    return settings;
}
#endif

}

void BridgeEngine::handle(commands::SetPreferences const& command)
{
    auto const& preferences = command.preferences;
    auto dns = dns_settings_of(preferences);
    if (!dns.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid name server"sv);
        return;
    }
    if (!std::isfinite(preferences.default_zoom) || preferences.default_zoom < 0.3 || preferences.default_zoom > 5.0) {
        reply_error(command, Failure::InvalidRequest, "the default zoom goes from 0.3 to 5"sv);
        return;
    }

    auto& application = WebView::Application::the();
    auto& settings = WebView::Application::settings();
    if (!preferences.languages.is_empty() && settings.languages() != preferences.languages)
        settings.set_languages(preferences.languages);

    auto appearance = settings.appearance();
    appearance.website_color_scheme = to_web(preferences.page_scheme);
    settings.set_appearance(move(appearance));

    auto content = settings.content_settings();
    content.default_zoom_level_factor = preferences.default_zoom;
    settings.set_content_settings(move(content));

    auto behavior = settings.browsing_behavior();
    behavior.enable_autoscroll = preferences.autoscroll;
    settings.set_browsing_behavior(behavior);

    settings.set_autoplay_policy(to_web(preferences.autoplay));
    settings.set_global_privacy_control(preferences.global_privacy_control ? WebView::GlobalPrivacyControl::Yes : WebView::GlobalPrivacyControl::No);
    settings.set_dns_settings(*dns);
    settings.set_content_blocker_enabled(preferences.content_blocking);

    application.set_preferred_motion(preferences.reduced_motion ? Web::CSS::PreferredMotion::Reduce : Web::CSS::PreferredMotion::Auto);
    application.set_blocks_pop_ups(preferences.block_popups);
    application.set_scripting_enabled(preferences.javascript);

    m_report_logins = preferences.report_logins;
    for (auto const& [id, view] : m_views)
        view->report_logins(m_report_logins);
    reply_ok(command);
}

void BridgeEngine::handle(commands::SetProxy const& command)
{
    if (command.proxy.mode == protocol::ProxyMode::Script) {
        reply_error(command, Failure::Unsupported, "the engine does not run proxy scripts"sv);
        return;
    }
#if SOLENE_ENGINE_PATCHED
    auto applied = [&] -> ErrorOr<void> {
        auto settings = TRY(proxy_settings_of(command.proxy));
        TRY(WebView::Application::the().set_proxy_settings(WebView::IsPrivate::No, settings));
        return WebView::Application::the().set_proxy_settings(WebView::IsPrivate::Yes, settings);
    }();
    if (applied.is_error())
        reply_error(command, Failure::InvalidRequest, MUST(String::formatted("{}", applied.error())));
    else
        reply_ok(command);
#else
    // Until a proxy was set the engine follows the environment, which is all "system" means here.
    if (command.proxy.mode == protocol::ProxyMode::System)
        reply_ok(command);
    else
        reply_needs_patched_engine(command);
#endif
}

}
