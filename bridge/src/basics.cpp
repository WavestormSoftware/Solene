// Everyday basics: clipboard, visibility and page dialogs.

#include "bridge_internal.h"

namespace solene {

// The host names the site of the tab. A frame of another site says itself who it is.
String BridgeView::dialog_message(URL::Origin const& origin, Utf16String const& message) const
{
    auto text = message.to_well_formed_utf8();
    if (origin.is_same_origin(url().origin()))
        return text;
    return MUST(String::formatted("{} says:\n{}", origin.is_opaque() ? "This document"_string : origin.serialize(), text));
}

void BridgeView::request_alert(URL::Origin const& origin, Utf16String const& message)
{
    if (m_detached)
        return;
    auto message_utf8 = dialog_message(origin, message);
    auto dialog_id = m_engine.allocate_dialog_id();
    if (m_suppressed) {
        m_suppressed_dialogs.append(QueuedDialog { dialog_id, protocol::DialogKind::Alert, message_utf8, {} });
        return;
    }
    m_engine.track_dialog(dialog_id, m_bridge_id, protocol::DialogKind::Alert);
    m_engine.emit(events::DialogRequested { .dialog_id = dialog_id, .view_id = m_bridge_id, .kind = protocol::DialogKind::Alert, .message = message_utf8 });
}

void BridgeView::request_confirm(URL::Origin const& origin, Utf16String const& message)
{
    if (m_detached)
        return;
    auto message_utf8 = dialog_message(origin, message);
    auto dialog_id = m_engine.allocate_dialog_id();
    if (m_suppressed) {
        m_suppressed_dialogs.append(QueuedDialog { dialog_id, protocol::DialogKind::Confirm, message_utf8, {} });
        return;
    }
    m_engine.track_dialog(dialog_id, m_bridge_id, protocol::DialogKind::Confirm);
    m_engine.emit(events::DialogRequested { .dialog_id = dialog_id, .view_id = m_bridge_id, .kind = protocol::DialogKind::Confirm, .message = message_utf8 });
}

void BridgeView::request_prompt(URL::Origin const& origin, Utf16String const& message, Utf16String const& default_text)
{
    if (m_detached)
        return;
    auto message_utf8 = dialog_message(origin, message);
    auto default_utf8 = default_text.to_well_formed_utf8();
    auto dialog_id = m_engine.allocate_dialog_id();
    if (m_suppressed) {
        m_suppressed_dialogs.append(QueuedDialog { dialog_id, protocol::DialogKind::Prompt, message_utf8, default_utf8 });
        return;
    }
    m_engine.track_dialog(dialog_id, m_bridge_id, protocol::DialogKind::Prompt);
    m_engine.emit(events::DialogRequested { .dialog_id = dialog_id, .view_id = m_bridge_id, .kind = protocol::DialogKind::Prompt, .message = message_utf8, .default_text = default_utf8 });
}

void BridgeView::request_set_prompt_text(Utf16String const&)
{
    // Only WebDriver changes an open prompt's text (via did_request_set_prompt_text).
    // The protocol has no event for updating a prompt in place, so ignore it safely.
}

void BridgeView::request_before_unload(Function<void(bool)> answer)
{
    // Nobody sees this view, so nobody can answer.
    if (!should_emit()) {
        answer(true);
        return;
    }
    m_before_unload_answer = move(answer);
    auto dialog_id = m_engine.allocate_dialog_id();
    m_engine.track_dialog(dialog_id, m_bridge_id, protocol::DialogKind::BeforeUnload);
    m_engine.emit(events::DialogRequested {
        .dialog_id = dialog_id,
        .view_id = m_bridge_id,
        .kind = protocol::DialogKind::BeforeUnload,
        .message = "Changes you made may not be saved."_string,
    });
}

void BridgeView::answer_before_unload(bool leave)
{
    if (auto answer = std::exchange(m_before_unload_answer, nullptr))
        answer(leave);
}

// The engine has closed the dialog itself, so the host only has to take it down.
void BridgeView::dialog_withdrawn()
{
    m_before_unload_answer = nullptr;
    m_suppressed_dialogs.clear();
    m_engine.remove_pending_dialogs_for_view(m_bridge_id);
    if (should_emit())
        m_engine.emit(events::DialogWithdrawn { .view_id = m_bridge_id });
}

void BridgeView::detach_basics()
{
    m_engine.remove_pending_dialogs_for_view(m_bridge_id);
}

Web::Clipboard::SystemClipboardItem BridgeView::clipboard_item() const
{
    Web::Clipboard::SystemClipboardItem item;
    item.system_clipboard_representations.empend("text/plain"_string, m_engine.clipboard_text().to_byte_string());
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
    // UTF-8 before the host sees them.
    auto text = String::from_utf8_with_replacement_character(chosen->view());

    if (!should_emit()) {
        // A suppressed popup has not been exposed to the host yet; queue its
        // latest clipboard write and replay it only if the host accepts.
        if (m_suppressed)
            m_suppressed_clipboard_text = move(text);
        return;
    }

    // Keep the application-wide clipboard in step for code paths that read it directly.
    WebView::ViewImplementation::insert_clipboard_item(move(item));
    m_engine.set_clipboard_text(text);
    m_engine.emit(events::ClipboardChanged { .view_id = m_bridge_id, .text = move(text) });
}

u64 BridgeEngine::allocate_dialog_id()
{
    return m_next_dialog_id++;
}

void BridgeEngine::track_dialog(u64 dialog_id, u64 view_id, protocol::DialogKind kind)
{
    m_pending_dialogs.emplace(dialog_id, PendingDialog { view_id, kind });
}

void BridgeEngine::remove_pending_dialogs_for_view(u64 view_id)
{
    for (auto it = m_pending_dialogs.begin(); it != m_pending_dialogs.end();) {
        if (it->second.view_id == view_id)
            it = m_pending_dialogs.erase(it);
        else
            ++it;
    }
}

void BridgeEngine::handle(commands::SetVisible const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto visible = command.visible;
    bool was_visible = view->is_visible();
    view->set_visible_state(visible);
    view->set_system_visibility_state(visible ? Web::HTML::VisibilityState::Visible : Web::HTML::VisibilityState::Hidden);
    view->set_current_tab_of_window(visible);
    view->set_accepts_input(visible);
    if (!visible)
        view->set_has_system_focus(false);
    reply_ok(command);
    // When a hidden tab becomes visible again (for example after loading in the background),
    // immediately surface its latest displayed backing store without forcing a resize.
    if (visible && !was_visible && view->should_emit())
        view->emit_current_frame();
}

void BridgeEngine::set_clipboard_text(String text)
{
    m_clipboard_text = move(text);
    // Keep Application::m_clipboard in step with the host-supplied clipboard so
    // page reads and paste-confirmation origin checks see the same text.
    if (WebView::Application::is_initialized())
        WebView::Application::the().set_clipboard_text(m_clipboard_text, WebView::Application::ClipboardType::Text);
}

void BridgeEngine::handle(commands::SetClipboardText const& command)
{
    set_clipboard_text(command.text);
    reply_ok(command);
}

void BridgeEngine::handle(commands::CopySelection const& command)
{
    auto* view = input_view_for(command);
    if (!view)
        return;
    view->copy_selection();
    reply_ok(command);
}

void BridgeEngine::handle(commands::CutSelection const& command)
{
    auto* view = input_view_for(command);
    if (!view)
        return;
    view->cut_selection();
    reply_ok(command);
}

void BridgeEngine::handle(commands::PasteFromClipboard const& command)
{
    auto* view = input_view_for(command);
    if (!view)
        return;
    view->paste_from_clipboard(Web::Clipboard::PasteMode::AllMimeTypes);
    reply_ok(command);
}

void BridgeEngine::handle(commands::AnswerDialog const& command)
{
    auto pending = m_pending_dialogs.find(command.dialog_id);
    if (pending == m_pending_dialogs.end()) {
        reply_error(command, Failure::InvalidRequest, "unknown dialog"sv);
        return;
    }
    auto info = pending->second;
    auto view_iterator = m_views.find(info.view_id);
    if (view_iterator == m_views.end()) {
        m_pending_dialogs.erase(pending);
        reply_error(command, Failure::InvalidRequest, "unknown view"sv, info.view_id);
        return;
    }
    auto* view = view_iterator->second.get();
    if (view->is_suppressed()) {
        m_pending_dialogs.erase(pending);
        reply_error(command, Failure::InvalidRequest, "dialog is suppressed"sv, info.view_id);
        return;
    }
    m_pending_dialogs.erase(pending);

    switch (info.kind) {
    case protocol::DialogKind::Alert:
        view->alert_closed();
        break;
    case protocol::DialogKind::Confirm:
        view->confirm_closed(command.accept);
        break;
    case protocol::DialogKind::Prompt:
        if (command.accept)
            view->prompt_closed(Utf16String::from_utf8(command.text.value_or({})));
        else
            view->prompt_closed({});
        break;
    case protocol::DialogKind::BeforeUnload:
        view->answer_before_unload(command.accept);
        break;
    }
    reply_ok(command, info.view_id);
}

}
