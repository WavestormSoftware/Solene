// Everyday basics: clipboard, visibility and page dialogs.
// Implemented by the everyday-basics builder.

#include "bridge_internal.h"

namespace solene {

void BridgeView::request_alert(Utf16String const&)
{
    alert_closed();
}

void BridgeView::request_confirm(Utf16String const&)
{
    confirm_closed(false);
}

void BridgeView::request_prompt(Utf16String const&, Utf16String const&)
{
    prompt_closed({});
}

void BridgeView::request_set_prompt_text(Utf16String const&)
{
}

void BridgeView::detach_basics()
{
    m_pending_dialog_id = 0;
}

Web::Clipboard::SystemClipboardItem BridgeView::clipboard_item() const
{
    return {};
}

void BridgeView::read_clipboard_item(Function<void(Web::Clipboard::SystemClipboardItem)> on_read) const
{
    on_read(clipboard_item());
}

void BridgeView::insert_clipboard_item(Web::Clipboard::SystemClipboardItem)
{
}

void BridgeEngine::emit_clipboard_changed(solene_view_id view_id, StringView text)
{
    solene_event event {};
    event.type = SOLENE_EVENT_CLIPBOARD_CHANGED;
    event.u.clipboard_changed.view_id = view_id;
    event.u.clipboard_changed.text = to_c_str(text);
    emit(event);
}

void BridgeEngine::emit_dialog_requested(solene_dialog_id dialog_id, solene_view_id view_id, int32_t dialog_type,
    StringView message, StringView default_text)
{
    solene_event event {};
    event.type = SOLENE_EVENT_DIALOG_REQUESTED;
    event.u.dialog_requested.dialog_id = dialog_id;
    event.u.dialog_requested.view_id = view_id;
    event.u.dialog_requested.type = dialog_type;
    event.u.dialog_requested.message = to_c_str(message);
    event.u.dialog_requested.default_text = to_c_str(default_text);
    emit(event);
}

void BridgeEngine::handle_set_visible(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto visible = command.flag != 0;
    view->set_system_visibility_state(visible ? Web::HTML::VisibilityState::Visible : Web::HTML::VisibilityState::Hidden);
    view->set_current_tab_of_window(visible);
    view->set_accepts_input(visible);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_set_clipboard_text(Command const& command)
{
    set_clipboard_text(command.text);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_copy_selection(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->copy_selection();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_cut_selection(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->cut_selection();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_paste_from_clipboard(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    view->paste_from_clipboard(Web::Clipboard::PasteMode::AllMimeTypes);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_answer_dialog(Command const& command)
{
    (void)command;
}

}
