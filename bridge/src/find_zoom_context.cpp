// Find in page, zoom and context menu actions. Owned by the find/zoom/menu builder.
#include "bridge_internal.h"

#include <AK/JsonArray.h>
#include <AK/JsonObject.h>
#include <LibWebCommon/UIEvents/KeyCode.h>
#include <LibWebView/ExtensionMenus.h>

#include <AK/StringUtils.h>

#include <limits>

namespace solene {

void BridgeEngine::emit_find_in_page_result(solene_view_id view_id, size_t current_match_index, Optional<size_t> const& total_match_count)
{
    auto to_u32 = [](size_t value) -> uint32_t {
        if (value > std::numeric_limits<uint32_t>::max())
            return std::numeric_limits<uint32_t>::max();
        return static_cast<uint32_t>(value);
    };

    solene_event event {};
    event.type = SOLENE_EVENT_FIND_IN_PAGE;
    event.u.find_in_page.view_id = view_id;
    event.u.find_in_page.current_match = to_u32(current_match_index);
    event.u.find_in_page.has_total = total_match_count.has_value() ? 1 : 0;
    event.u.find_in_page.total_matches = total_match_count.has_value() ? to_u32(*total_match_count) : 0;
    event.u.find_in_page.reserved = 0;
    emit(event);
}

void BridgeEngine::handle_find_in_page(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto query = utf8_to_utf16(StringView { command.text.data(), command.text.size() });
    if (!query.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid find query"sv);
        return;
    }
    view->find_in_page(query.value(), CaseSensitivity::CaseInsensitive);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_find_next(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->find_in_page_next_match();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_find_previous(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->find_in_page_previous_match();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_find_end(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->find_in_page_end();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_zoom_in(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->zoom_in();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    solene_event event {};
    event.type = SOLENE_EVENT_ZOOM_CHANGED;
    event.u.zoom_changed.view_id = command.view_id;
    event.u.zoom_changed.zoom = view->zoom_level();
    emit(event);
}

void BridgeEngine::handle_zoom_out(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->zoom_out();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    solene_event event {};
    event.type = SOLENE_EVENT_ZOOM_CHANGED;
    event.u.zoom_changed.view_id = command.view_id;
    event.u.zoom_changed.zoom = view->zoom_level();
    emit(event);
}

void BridgeEngine::handle_zoom_reset(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->reset_zoom();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    solene_event event {};
    event.type = SOLENE_EVENT_ZOOM_CHANGED;
    event.u.zoom_changed.view_id = command.view_id;
    event.u.zoom_changed.zoom = view->zoom_level();
    emit(event);
}

void BridgeEngine::handle_context_menu_action(Command const& command)
{
    if (command.flag < SOLENE_CONTEXT_ACTION_COPY_IMAGE || command.flag > SOLENE_CONTEXT_ACTION_SELECT_ALL) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid context menu action"sv);
        return;
    }
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    switch (command.flag) {
    case SOLENE_CONTEXT_ACTION_COPY_IMAGE:
        view->copy_context_menu_image();
        break;
    case SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_PLAY:
        view->do_context_menu_media_action(WebView::ContextMenuMediaAction::TogglePlay);
        break;
    case SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_MUTE:
        view->do_context_menu_media_action(WebView::ContextMenuMediaAction::ToggleMute);
        break;
    case SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_CONTROLS:
        view->do_context_menu_media_action(WebView::ContextMenuMediaAction::ToggleControls);
        break;
    case SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_LOOP:
        view->do_context_menu_media_action(WebView::ContextMenuMediaAction::ToggleLoop);
        break;
    case SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_STATISTICS:
        view->do_context_menu_media_action(WebView::ContextMenuMediaAction::ToggleStatistics);
        break;
    case SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_PICTURE_IN_PICTURE:
        view->do_context_menu_media_action(WebView::ContextMenuMediaAction::TogglePictureInPicture);
        break;
    case SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_FULLSCREEN:
        view->do_context_menu_media_action(WebView::ContextMenuMediaAction::ToggleFullscreen);
        break;
    case SOLENE_CONTEXT_ACTION_SELECT_ALL:
        view->select_all();
        break;
    default:
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid context menu action"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_extension_context_menu_click(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (!modifiers_are_valid(command.modifiers) || command.menu_item_id == 0) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid extension menu click"sv);
        return;
    }
    uint32_t key_modifiers = 0;
    if (command.modifiers & SOLENE_MOD_ALT)
        key_modifiers |= static_cast<uint32_t>(Web::UIEvents::Mod_Alt);
    if (command.modifiers & SOLENE_MOD_CTRL)
        key_modifiers |= static_cast<uint32_t>(Web::UIEvents::Mod_Ctrl);
    if (command.modifiers & SOLENE_MOD_SHIFT)
        key_modifiers |= static_cast<uint32_t>(Web::UIEvents::Mod_Shift);
    if (command.modifiers & SOLENE_MOD_SUPER)
        key_modifiers |= static_cast<uint32_t>(Web::UIEvents::Mod_Super);
    if (command.modifiers & SOLENE_MOD_KEYPAD)
        key_modifiers |= static_cast<uint32_t>(Web::UIEvents::Mod_Keypad);
    WebView::ExtensionMenus::click(*view, command.menu_item_id, key_modifiers);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::emit_context_menu_requested(solene_view_id view_id, WebView::ContextMenuRequest const& request)
{
    ByteString link_url;
    if (request.link_navigation.has_value())
        link_url = request.link_navigation->url.serialize().to_byte_string();

    ByteString page_url;
    if (request.navigation.has_value())
        page_url = request.navigation->url.serialize().to_byte_string();
    else if (request.media.has_value() && request.media->media_url.has_value())
        page_url = request.media->media_url->serialize().to_byte_string();

    ByteString selected_text;
    if (request.selected_text.has_value())
        selected_text = request.selected_text->to_byte_string();

    ByteString image_mime_type;
    if (request.image_mime_type.has_value())
        image_mime_type = request.image_mime_type->to_byte_string();

    ByteString extension_menus_json;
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
        extension_menus_json = JsonValue { move(menus_array) }.serialized().to_byte_string();
    }

    solene_event event {};
    event.type = SOLENE_EVENT_CONTEXT_MENU_REQUESTED;
    auto& payload = event.u.context_menu_requested;
    payload.view_id = view_id;
    payload.kind = static_cast<int32_t>(request.kind);
    payload.is_editable = request.is_editable ? 1 : 0;
    payload.x = request.widget_position.x();
    payload.y = request.widget_position.y();
    payload.image_can_be_copied = request.image_can_be_copied ? 1 : 0;
    payload.has_media = request.media.has_value() ? 1 : 0;
    payload.link_url = to_c_str(link_url.view());
    payload.page_url = to_c_str(page_url.view());
    payload.selected_text = to_c_str(selected_text.view());
    payload.image_mime_type = to_c_str(image_mime_type.view());
    payload.extension_menus_json = to_c_str(extension_menus_json.view());
    emit(event);
}

void BridgeView::did_request_context_menu(WebView::ContextMenuRequest request)
{
    if (should_emit())
        m_engine.emit_context_menu_requested(m_bridge_id, request);
}

} // namespace solene
