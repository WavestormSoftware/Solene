// The engine's content blocker. The host downloads the lists and hands them over.

#include "bridge_internal.h"

#include <AK/JsonArray.h>
#include <AK/JsonObject.h>

namespace solene {

namespace {

#if SOLENE_ENGINE_PATCHED
u64 blocked_total(WebView::ContentBlockingSnapshot const& snapshot)
{
    return snapshot.blocked_request_count;
}

u32 blocked_count(WebView::BlockedResource const& resource)
{
    return static_cast<u32>(min<u64>(resource.count, NumericLimits<u32>::max()));
}
#else
// The stock engine lists what it blocked but does not count how often.
u64 blocked_total(WebView::ContentBlockingSnapshot const& snapshot)
{
    return snapshot.blocked_resources.size();
}

u32 blocked_count(WebView::BlockedResource const&)
{
    return 1;
}
#endif

// The settings take the lists from files as a whole. They skip an ID that is not theirs, so this names every list.
void set_list_enabled(String const& id, bool enabled)
{
    auto& settings = WebView::Application::settings();
    auto list = settings.content_blocker_list(id);
    if (!list.has_value() || list->enabled == enabled)
        return;

    JsonObject built_in;
    built_in.set(id, enabled);
    JsonArray local;
    for (auto const& other : settings.content_blocker_lists()) {
        if (other.url.has_value())
            continue;
        JsonObject entry;
        entry.set("identifier"sv, other.identifier);
        entry.set("name"sv, other.name);
        entry.set("enabled"sv, other.identifier == id ? enabled : other.enabled);
        local.must_append(move(entry));
    }
    JsonObject blockers;
    blockers.set("builtInLists"sv, move(built_in));
    blockers.set("localLists"sv, move(local));
    JsonObject changes;
    changes.set("contentBlockers"sv, move(blockers));
    settings.apply_changes(changes.serialized());
}

}

void BridgeView::install_content_blocking_callbacks()
{
    on_content_blocking_change = [this](WebView::ContentBlockingSnapshot const& snapshot) {
        if (!should_emit())
            return;
        events::PageBlockedChanged event { .view_id = m_bridge_id, .total = blocked_total(snapshot) };
        for (auto const& resource : snapshot.blocked_resources) {
            event.hosts.append({
                .host = resource.host,
                .kind = resource.kind,
                .count = blocked_count(resource),
            });
        }
        m_engine.emit(event);
    };
}

void BridgeView::detach_content_blocking_callbacks()
{
    on_content_blocking_change = nullptr;
}

void BridgeEngine::initialize_content_blocking()
{
#if SOLENE_ENGINE_PATCHED
    WebView::Application::the().on_requests_blocked = [this](u64 count, WebView::IsPrivate is_private) {
        emit(events::RequestsBlocked { .count = count, .private_ = is_private == WebView::IsPrivate::Yes });
    };
#endif
}

void BridgeEngine::shutdown_content_blocking()
{
#if SOLENE_ENGINE_PATCHED
    WebView::Application::the().on_requests_blocked = nullptr;
#endif
}

void BridgeEngine::handle(commands::SetBlockList const& command)
{
    auto const& list = command.list;
    auto& settings = WebView::Application::settings();
    if (!list.bytes.is_empty()) {
#if SOLENE_ENGINE_PATCHED
        auto stored = WebView::Application::the().set_content_blocker_list(list.id, list.name, list.bytes.span(), list.enabled);
        if (stored.is_error()) {
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", stored.error())));
            return;
        }
#else
        reply_needs_patched_engine(command);
        return;
#endif
    } else if (!settings.content_blocker_list(list.id).has_value()) {
        reply_error(command, Failure::InvalidRequest, "unknown list, and no contents for it"sv);
        return;
    }
    set_list_enabled(list.id, list.enabled);
    reply_ok(command);
}

void BridgeEngine::handle(commands::RemoveBlockList const& command)
{
#if SOLENE_ENGINE_PATCHED
    if (WebView::Application::the().remove_content_blocker_list(command.id))
        reply_ok(command);
    else
        reply_error(command, Failure::InvalidRequest, "unknown or built-in list"sv);
#else
    reply_needs_patched_engine(command);
#endif
}

void BridgeEngine::handle(commands::SetBlockRules const& command)
{
    auto& settings = WebView::Application::settings();
    if (settings.custom_content_blocker_filters() != command.rules) {
        JsonObject blockers;
        blockers.set("customFilters"sv, command.rules);
        JsonObject changes;
        changes.set("contentBlockers"sv, move(blockers));
        settings.apply_changes(changes.serialized());
    }
    reply_ok(command);
}

void BridgeEngine::handle(commands::SetBlockingForSite const& command)
{
    auto result = WebView::Application::settings().set_content_blocker_enabled_for_site(command.site, command.enabled);
    if (result.is_error())
        reply_error(command, Failure::InvalidRequest, MUST(String::formatted("{}", result.error())));
    else
        reply_ok(command);
}

}
