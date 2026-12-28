// Everyday basics: clipboard, visibility and page dialogs.
// Implemented by the everyday-basics builder.

#include "bridge_internal.h"

namespace solene {


void BridgeView::request_alert(Utf16String const& message)
{
    if (m_detached)
        return;
    auto message_utf8 = message.to_well_formed_utf8().to_byte_string();
    auto dialog_id = m_engine.allocate_dialog_id();
    if (m_suppressed) {
        m_suppressed_dialogs.append(QueuedDialog { dialog_id, SOLENE_DIALOG_ALERT, message_utf8, {} });
        return;
    }
    m_engine.track_dialog(dialog_id, m_bridge_id, SOLENE_DIALOG_ALERT);
    m_engine.emit_dialog_requested(dialog_id, m_bridge_id, SOLENE_DIALOG_ALERT, message_utf8.view(), {});
}

void BridgeView::request_confirm(Utf16String const& message)
{
    if (m_detached)
        return;
    auto message_utf8 = message.to_well_formed_utf8().to_byte_string();
    auto dialog_id = m_engine.allocate_dialog_id();
    if (m_suppressed) {
        m_suppressed_dialogs.append(QueuedDialog { dialog_id, SOLENE_DIALOG_CONFIRM, message_utf8, {} });
        return;
    }
    m_engine.track_dialog(dialog_id, m_bridge_id, SOLENE_DIALOG_CONFIRM);
    m_engine.emit_dialog_requested(dialog_id, m_bridge_id, SOLENE_DIALOG_CONFIRM, message_utf8.view(), {});
}

void BridgeView::request_prompt(Utf16String const& message, Utf16String const& default_text)
{
    if (m_detached)
        return;
    auto message_utf8 = message.to_well_formed_utf8().to_byte_string();
    auto default_utf8 = default_text.to_well_formed_utf8().to_byte_string();
    auto dialog_id = m_engine.allocate_dialog_id();
    if (m_suppressed) {
        m_suppressed_dialogs.append(QueuedDialog { dialog_id, SOLENE_DIALOG_PROMPT, message_utf8, default_utf8 });
        return;
    }
    m_engine.track_dialog(dialog_id, m_bridge_id, SOLENE_DIALOG_PROMPT);
    m_engine.emit_dialog_requested(dialog_id, m_bridge_id, SOLENE_DIALOG_PROMPT, message_utf8.view(),
        default_utf8.view());
}

void BridgeView::request_set_prompt_text(Utf16String const&)
{
    // Only WebDriver changes an open prompt's text (via did_request_set_prompt_text).
    // The C ABI v2 has no event for updating a prompt in place, so ignore it safely.
}

void BridgeView::detach_basics()
{
    m_engine.remove_pending_dialogs_for_view(m_bridge_id);
}

Web::Clipboard::SystemClipboardItem BridgeView::clipboard_item() const
{
    Web::Clipboard::SystemClipboardItem item;
    auto const& text = m_engine.clipboard_text();
    item.system_clipboard_representations.empend(
        "text/plain"_string,
        ByteString { text.data(), text.size() });
    return item;
}

void BridgeView::read_clipboard_item(Function<void(Web::Clipboard::SystemClipboardItem)> on_read) const
{
    on_read(clipboard_item());
}

void BridgeView::insert_clipboard_item(Web::Clipboard::SystemClipboardItem item)
{
    if (m_detached)
        return;

    Optional<ByteString> plain_text;
    Optional<ByteString> fallback_text;
    for (auto const& representation : item.system_clipboard_representations) {
        auto const* data = representation.data.get_pointer<ByteString>();
        if (!data)
            continue;
        if (representation.name == "text/plain"sv) {
            plain_text = *data;
            break;
        }
        if (!fallback_text.has_value() && representation.name.bytes_as_string_view().starts_with("text/"sv))
            fallback_text = *data;
    }

    auto chosen = plain_text.has_value() ? plain_text : fallback_text;
    if (!chosen.has_value())
        return;

    // Clipboard payloads are raw bytes on the page side; convert to well-formed
    // UTF-8 before exposing them through the C ABI string contract.
    auto well_formed = String::from_utf8_with_replacement_character(StringView { chosen->characters(), chosen->length() });
    auto utf8 = well_formed.to_byte_string();
    std::string text { utf8.characters(), utf8.length() };

    if (!should_emit()) {
        // A suppressed popup has not been exposed to the host yet; queue its
        // latest clipboard write and replay it only if the host accepts.
        if (m_suppressed)
            m_suppressed_clipboard_text = std::move(text);
        return;
    }

    // Keep the application-wide clipboard in step for code paths that read it directly.
    WebView::ViewImplementation::insert_clipboard_item(move(item));
    m_engine.set_clipboard_text(text);
    m_engine.emit_clipboard_changed(m_bridge_id, StringView { text.data(), text.size() });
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

solene_dialog_id BridgeEngine::allocate_dialog_id()
{
    return m_next_dialog_id++;
}

solene_dialog_id BridgeEngine::register_dialog(solene_view_id view_id, int32_t dialog_type)
{
    auto dialog_id = allocate_dialog_id();
    track_dialog(dialog_id, view_id, dialog_type);
    return dialog_id;
}

void BridgeEngine::track_dialog(solene_dialog_id dialog_id, solene_view_id view_id, int32_t dialog_type)
{
    m_pending_dialogs.emplace(dialog_id, PendingDialog { view_id, dialog_type });
}

void BridgeEngine::remove_pending_dialogs_for_view(solene_view_id view_id)
{
    for (auto it = m_pending_dialogs.begin(); it != m_pending_dialogs.end();) {
        if (it->second.view_id == view_id)
            it = m_pending_dialogs.erase(it);
        else
            ++it;
    }
}

void BridgeEngine::handle_set_visible(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto visible = command.flag != 0;
    bool was_visible = view->is_visible();
    view->set_visible_state(visible);
    view->set_system_visibility_state(visible ? Web::HTML::VisibilityState::Visible : Web::HTML::VisibilityState::Hidden);
    view->set_current_tab_of_window(visible);
    view->set_accepts_input(visible);
    if (!visible)
        view->set_has_system_focus(false);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    // When a hidden tab becomes visible again (for example after loading in the background),
    // immediately surface its latest displayed backing store without forcing a resize.
    if (visible && !was_visible && view->should_emit())
        view->emit_current_frame();
}

void BridgeEngine::set_clipboard_text(std::string text)
{
    m_clipboard_text = std::move(text);
    if (!WebView::Application::is_initialized())
        return;
    // Keep Application::m_clipboard in step with the host-supplied clipboard so
    // page reads and paste-confirmation origin checks see the same text.
    StringView view { m_clipboard_text.data(), m_clipboard_text.size() };
    auto app_text = String::from_utf8_without_validation(view.bytes());
    WebView::Application::the().set_clipboard_text(move(app_text), WebView::Application::ClipboardType::Text);
}

void BridgeEngine::handle_set_clipboard_text(Command const& command)
{
    if (!is_well_formed_utf8({ command.text.data(), command.text.size() })) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid UTF-8 clipboard text"sv);
        return;
    }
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
    if (!view->accepts_input()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "view is hidden"sv);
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
    if (!view->accepts_input()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "view is hidden"sv);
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
    if (!view->accepts_input()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "view is hidden"sv);
        return;
    }
    view->paste_from_clipboard(Web::Clipboard::PasteMode::AllMimeTypes);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_answer_dialog(Command const& command)
{
    auto pending = m_pending_dialogs.find(command.dialog_id);
    if (pending == m_pending_dialogs.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "unknown dialog"sv);
        return;
    }
    auto info = pending->second;
    auto view_iterator = m_views.find(info.view_id);
    if (view_iterator == m_views.end()) {
        m_pending_dialogs.erase(pending);
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, info.view_id, 0, "unknown view"sv);
        return;
    }
    auto* view = view_iterator->second.get();
    if (view->is_suppressed()) {
        m_pending_dialogs.erase(pending);
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, info.view_id, 0, "dialog is suppressed"sv);
        return;
    }
    Optional<Utf16String> prompt_text;
    if (info.type == SOLENE_DIALOG_PROMPT && command.flag != 0) {
        auto parsed = utf8_to_utf16(StringView { command.text.data(), command.text.size() });
        if (!parsed.has_value()) {
            // Keep the pending dialog so the host can retry with valid UTF-8.
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, info.view_id, 0, "invalid UTF-8 text"sv);
            return;
        }
        prompt_text = parsed.release_value();
    }
    m_pending_dialogs.erase(pending);

    switch (info.type) {
    case SOLENE_DIALOG_ALERT:
        view->alert_closed();
        break;
    case SOLENE_DIALOG_CONFIRM:
        view->confirm_closed(command.flag != 0);
        break;
    case SOLENE_DIALOG_PROMPT:
        if (command.flag != 0)
            view->prompt_closed(prompt_text.release_value());
        else
            view->prompt_closed({});
        break;
    default:
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, info.view_id, 0, "unknown dialog"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, info.view_id);
}

}
