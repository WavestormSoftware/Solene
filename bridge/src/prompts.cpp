// Prompt/confirmation hooks shared by clipboard, permissions, downloads and extensions.
#include "bridge_internal.h"

namespace solene {

void BridgeEngine::emit_clipboard_read_requested(solene_clipboard_read_id read_id, solene_view_id view_id)
{
    solene_event event {};
    event.type = SOLENE_EVENT_CLIPBOARD_READ_REQUESTED;
    event.u.clipboard_read_requested.read_id = read_id;
    event.u.clipboard_read_requested.view_id = view_id;
    emit(event);
}

void BridgeEngine::request_clipboard_read(solene_view_id view_id, Function<void(bool)> answer)
{
    // A detached/closing view or a host without an event callback can never
    // answer: deny immediately instead of leaving a pending callback behind.
    if (!m_callback || !m_views.contains(view_id)) {
        if (answer)
            answer(false);
        return;
    }
    auto read_id = m_next_clipboard_read_id++;
    m_pending_clipboard_reads.emplace(read_id, PendingClipboardRead { view_id, std::move(answer) });
    emit_clipboard_read_requested(read_id, view_id);
}

void BridgeEngine::cancel_clipboard_reads_for_view(solene_view_id view_id)
{
    // Loop until no entry remains: a callback that re-enters while the view is
    // still alive must not leave a fresh pending read behind.
    for (int pass = 0; pass < 8; ++pass) {
        Vector<Function<void(bool)>> answers;
        for (auto it = m_pending_clipboard_reads.begin(); it != m_pending_clipboard_reads.end();) {
            if (it->second.view_id == view_id) {
                answers.append(std::move(it->second.answer));
                it = m_pending_clipboard_reads.erase(it);
            } else {
                ++it;
            }
        }
        if (answers.is_empty())
            return;
        for (auto& answer : answers) {
            if (answer)
                answer(false);
        }
    }
    // Defensive final sweep: drop any callbacks that still re-entered.
    for (auto it = m_pending_clipboard_reads.begin(); it != m_pending_clipboard_reads.end();) {
        if (it->second.view_id == view_id)
            it = m_pending_clipboard_reads.erase(it);
        else
            ++it;
    }
}

void BridgeEngine::handle_answer_clipboard_read(Command const& command)
{
    auto it = m_pending_clipboard_reads.find(command.clipboard_read_id);
    if (it == m_pending_clipboard_reads.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "unknown clipboard read"sv);
        return;
    }
    auto pending = std::move(it->second);
    m_pending_clipboard_reads.erase(it);
    bool accept = command.flag != 0;
    emit_reply(command.request_id, SOLENE_STATUS_OK, pending.view_id);
    if (pending.answer)
        pending.answer(accept);
}

}
