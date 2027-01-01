// Find in page, zoom and context menu actions.
#include "bridge_internal.h"

#include <AK/JsonArray.h>
#include <AK/JsonObject.h>
#include <LibWebCommon/UIEvents/KeyCode.h>
#include <LibWebView/ExtensionMenus.h>

#include <AK/StringUtils.h>

#include <limits>

namespace solene {

namespace {

protocol::ContextMenuKind kind_of(WebView::ContextMenuKind kind)
{
    switch (kind) {
    case WebView::ContextMenuKind::Page:
        return protocol::ContextMenuKind::Page;
    case WebView::ContextMenuKind::Link:
        return protocol::ContextMenuKind::Link;
    case WebView::ContextMenuKind::Image:
        return protocol::ContextMenuKind::Image;
    case WebView::ContextMenuKind::Media:
        return protocol::ContextMenuKind::Media;
    }
    return protocol::ContextMenuKind::Page;
}

}

void BridgeEngine::emit_find_in_page_result(u64 view_id, size_t current_match_index, Optional<size_t> const& total_match_count)
{
    auto to_u32 = [](size_t value) -> uint32_t {
        if (value > std::numeric_limits<uint32_t>::max())
            return std::numeric_limits<uint32_t>::max();
        return static_cast<uint32_t>(value);
    };

    Optional<u32> total;
    if (total_match_count.has_value())
        total = to_u32(*total_match_count);
    emit(events::FindInPageResult { .view_id = view_id, .current_match = to_u32(current_match_index), .total_matches = total });
}

void BridgeEngine::handle(commands::FindInPage const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    view->find_in_page(Utf16String::from_utf8(command.query), CaseSensitivity::CaseInsensitive);
    reply_ok(command);
}

void BridgeEngine::handle(commands::FindNext const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    view->find_in_page_next_match();
    reply_ok(command);
}

void BridgeEngine::handle(commands::FindPrevious const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    view->find_in_page_previous_match();
    reply_ok(command);
}

void BridgeEngine::handle(commands::FindEnd const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    view->find_in_page_end();
    reply_ok(command);
}

void BridgeEngine::handle(commands::ZoomIn const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    view->zoom_in();
    reply_ok(command);
    emit(events::ZoomChanged { .view_id = command.view_id, .zoom = view->zoom_level() });
}

void BridgeEngine::handle(commands::ZoomOut const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    view->zoom_out();
    reply_ok(command);
    emit(events::ZoomChanged { .view_id = command.view_id, .zoom = view->zoom_level() });
}

void BridgeEngine::handle(commands::ZoomReset const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    view->reset_zoom();
    reply_ok(command);
    emit(events::ZoomChanged { .view_id = command.view_id, .zoom = view->zoom_level() });
}

void BridgeEngine::handle(commands::ContextMenuAction const& command)
{
    using protocol::ContextMenuAction;
    using WebView::ContextMenuMediaAction;
    auto* view = view_for(command);
    if (!view)
        return;
    switch (command.action) {
    case ContextMenuAction::CopyImage:
        view->copy_context_menu_image();
        break;
    case ContextMenuAction::MediaTogglePlay:
        view->do_context_menu_media_action(ContextMenuMediaAction::TogglePlay);
        break;
    case ContextMenuAction::MediaToggleMute:
        view->do_context_menu_media_action(ContextMenuMediaAction::ToggleMute);
        break;
    case ContextMenuAction::MediaToggleControls:
        view->do_context_menu_media_action(ContextMenuMediaAction::ToggleControls);
        break;
    case ContextMenuAction::MediaToggleLoop:
        view->do_context_menu_media_action(ContextMenuMediaAction::ToggleLoop);
        break;
    case ContextMenuAction::MediaToggleStatistics:
        view->do_context_menu_media_action(ContextMenuMediaAction::ToggleStatistics);
        break;
    case ContextMenuAction::MediaTogglePictureInPicture:
        view->do_context_menu_media_action(ContextMenuMediaAction::TogglePictureInPicture);
        break;
    case ContextMenuAction::MediaToggleFullscreen:
        view->do_context_menu_media_action(ContextMenuMediaAction::ToggleFullscreen);
        break;
    case ContextMenuAction::SelectAll:
        view->select_all();
        break;
    }
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionContextMenuClick const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto modifiers = to_web(protocol::KeyModifiers { static_cast<u8>(command.modifiers) });
    WebView::ExtensionMenus::click(*view, command.item_id, modifiers);
    reply_ok(command);
}

void BridgeEngine::emit_context_menu_requested(u64 view_id, WebView::ContextMenuRequest const& request)
{
    Optional<String> link_url;
    if (request.link_url.has_value())
        link_url = request.link_url->serialize();

    Optional<String> page_url;
    if (request.resource_url.has_value())
        page_url = request.resource_url->serialize();
    else if (request.media.has_value() && request.media->media_url.has_value())
        page_url = request.media->media_url->serialize();

    Optional<String> extension_menus_json;
    if (!request.extension_menus.is_empty()) {
        JsonArray menus_array;
        for (auto const& menu : request.extension_menus) {
            JsonObject menu_obj;
            menu_obj.set("extension_id"sv, menu.extension_id);
            menu_obj.set("extension_name"sv, menu.extension_name);
            JsonArray items_array;
            for (auto const& item : menu.items) {
                JsonObject item_obj;
                item_obj.set("id"sv, item.id);
                item_obj.set("parent_id"sv, item.parent_id.has_value() ? JsonValue { *item.parent_id } : JsonValue {});
                item_obj.set("type"sv, item.type);
                item_obj.set("title"sv, item.title);
                item_obj.set("enabled"sv, item.enabled);
                item_obj.set("checked"sv, item.checked);
                items_array.must_append(move(item_obj));
            }
            menu_obj.set("items"sv, move(items_array));
            menus_array.must_append(move(menu_obj));
        }
        extension_menus_json = JsonValue { move(menus_array) }.serialized();
    }

    // The host treats "no such thing here" and an empty text alike.
    auto unless_empty = [](Optional<String> text) -> Optional<String> {
        if (text.has_value() && text->is_empty())
            return {};
        return text;
    };
    emit(events::ContextMenuRequested { {
        .view_id = view_id,
        .kind = kind_of(request.kind),
        .x = request.widget_position.x(),
        .y = request.widget_position.y(),
        .is_editable = request.is_editable,
        .link_url = unless_empty(move(link_url)),
        .page_url = unless_empty(move(page_url)),
        .selected_text = unless_empty(request.selected_text),
        .image_can_be_copied = request.image_can_be_copied,
        .has_media = request.media.has_value(),
        .extension_menus_json = move(extension_menus_json),
    } });
}

void BridgeView::did_request_context_menu(WebView::ContextMenuRequest request)
{
    if (!should_emit())
        return;
    m_engine.emit_context_menu_requested(m_bridge_id, request);
    m_context_menu = { request.id, move(request.link_url), move(request.resource_url) };
}

// The page that showed the link or picture asks for it, as if it was clicked, so it goes with its cookies and referrer.
bool BridgeView::save_from_context_menu(URL::URL const& url, bool prompt_for_path)
{
    using WebView::ContextMenuNavigationAction;
    using WebView::ContextMenuNavigationTarget;
    auto menu = exchange(m_context_menu, {});
    Optional<ContextMenuNavigationTarget> target;
    if (menu.link == url)
        target = ContextMenuNavigationTarget::Link;
    else if (menu.resource == url)
        target = ContextMenuNavigationTarget::Resource;
    if (!target.has_value())
        return false;
    do_context_menu_navigation_action(menu.id, *target, prompt_for_path ? ContextMenuNavigationAction::SaveAs : ContextMenuNavigationAction::Download);
    return true;
}

} // namespace solene
