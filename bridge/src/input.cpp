// Input, focus, visibility, cursor and input-method handling for the bridge.
// Implemented by the bridge input builder.

#include "bridge_internal.h"

namespace solene {

void BridgeView::install_input_callbacks()
{
    on_cursor_change = [this](Gfx::Cursor const& cursor) {
        if (should_emit())
            m_engine.emit_cursor_changed(m_bridge_id, cursor);
    };
    on_input_method_state_change = [this] {
        if (should_emit())
            m_engine.emit_input_method_state(m_bridge_id, input_method_state(), m_device_pixel_ratio);
    };
}

void BridgeView::detach_input_callbacks()
{
    on_cursor_change = nullptr;
    on_input_method_state_change = nullptr;
}

void BridgeEngine::emit_cursor_changed(solene_view_id view_id, Gfx::Cursor const& cursor)
{
    solene_event event {};
    event.type = SOLENE_EVENT_CURSOR_CHANGED;
    event.u.cursor_changed.view_id = view_id;
    event.u.cursor_changed.cursor = 2;
    if (auto const* standard = cursor.get_pointer<Gfx::StandardCursor>())
        event.u.cursor_changed.cursor = static_cast<int32_t>(*standard);
    emit(event);
}

void BridgeEngine::emit_input_method_state(solene_view_id view_id, WebView::ViewImplementation::InputMethodState const& state,
    double)
{
    solene_event event {};
    event.type = SOLENE_EVENT_INPUT_METHOD_STATE;
    event.u.input_method_state.view_id = view_id;
    event.u.input_method_state.enabled = state.is_enabled ? 1 : 0;
    event.u.input_method_state.sensitive = state.is_sensitive ? 1 : 0;
    event.u.input_method_state.cursor_position = state.cursor_position;
    event.u.input_method_state.anchor_position = state.anchor_position;
    event.u.input_method_state.input_mode = static_cast<int32_t>(state.input_mode);
    emit(event);
}

void BridgeEngine::handle_mouse_event(Command const& command)
{
    if (!m_views.contains(command.view_id)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_key_event(Command const& command)
{
    if (!m_views.contains(command.view_id)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_text_input(Command const& command)
{
    if (!m_views.contains(command.view_id)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_set_focus(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->set_has_system_focus(command.flag != 0);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

}
