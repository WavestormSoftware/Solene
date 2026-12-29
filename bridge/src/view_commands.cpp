#include "bridge_internal.h"
#include <LibURL/Parser.h>

namespace solene {

void BridgeEngine::process_commands()
{
    bool stopped = false;
    while (!stopped) {
        std::deque<Command> batch;
        {
            std::lock_guard lock(m_mutex);
            batch.swap(m_commands);
        }
        if (batch.empty())
            break;
        for (size_t i = 0; i < batch.size(); ++i) {
            auto const& command = batch[i];
            if (command.kind == CommandKind::Resize) {
                // Coalesce consecutive valid Resize commands for the same view in one batch
                // so fast window/sidebar drags do not queue stale intermediate compositor resizes.
                bool superseded = false;
                for (size_t j = i + 1; j < batch.size(); ++j) {
                    auto const& later = batch[j];
                    if (later.kind == CommandKind::Shutdown)
                        break;
                    if (later.view_id != command.view_id)
                        continue;
                    if (later.kind == CommandKind::Resize) {
                        if (device_viewport_size(later.viewport_width, later.viewport_height, later.scale).has_value())
                            superseded = true;
                        break;
                    }
                    // An order-sensitive command for this view sits between the two resizes.
                    break;
                }
                if (superseded) {
                    if (!m_views.contains(command.view_id)) {
                        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
                    } else if (!device_viewport_size(command.viewport_width, command.viewport_height, command.scale).has_value()) {
                        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid viewport"sv);
                    } else {
                        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
                    }
                    continue;
                }
            }
            handle_command(command);
            if (command.kind == CommandKind::Shutdown) {
                stopped = true;
                break;
            }
        }
    }
}

void BridgeEngine::handle_command(Command const& command)
{
    switch (command.kind) {
    case CommandKind::CreateView:
        handle_create_view(command);
        break;
    case CommandKind::CloseView:
        handle_close_view(command);
        break;
    case CommandKind::Navigate:
        handle_navigate(command);
        break;
    case CommandKind::Reload: {
        auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
        if (!view) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
            break;
        }
        view->reload_from_host();
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        break;
    }
    case CommandKind::Stop: {
        auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
        if (!view) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
            break;
        }
        view->stop_loading_from_host();
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        break;
    }
    case CommandKind::GoBack: {
        auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
        if (!view) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
            break;
        }
        if (view->can_navigate_back())
            view->traverse_the_history_by_delta(-1);
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        break;
    }
    case CommandKind::GoForward: {
        auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
        if (!view) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
            break;
        }
        if (view->can_navigate_forward())
            view->traverse_the_history_by_delta(1);
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        break;
    }
    case CommandKind::Resize:
        handle_resize(command);
        break;
    case CommandKind::ReleaseFrame:
        handle_release_frame(command, true);
        break;
    case CommandKind::ReleaseFrameSilent:
        handle_release_frame(command, false);
        break;
    case CommandKind::AnswerPopup:
        handle_answer_popup(command);
        break;
    case CommandKind::SendMouseEvent:
        handle_mouse_event(command);
        break;
    case CommandKind::SendKeyEvent:
        handle_key_event(command);
        break;
    case CommandKind::SendTextInput:
        handle_text_input(command);
        break;
    case CommandKind::SetFocus:
        handle_set_focus(command);
        break;
    case CommandKind::SetVisible:
        handle_set_visible(command);
        break;
    case CommandKind::SetClipboardText:
        handle_set_clipboard_text(command);
        break;
    case CommandKind::CopySelection:
        handle_copy_selection(command);
        break;
    case CommandKind::CutSelection:
        handle_cut_selection(command);
        break;
    case CommandKind::PasteFromClipboard:
        handle_paste_from_clipboard(command);
        break;
    case CommandKind::AnswerDialog:
        handle_answer_dialog(command);
        break;
    case CommandKind::AnswerClipboardRead:
        handle_answer_clipboard_read(command);
        break;
    case CommandKind::FindInPage:
        handle_find_in_page(command);
        break;
    case CommandKind::FindNext:
        handle_find_next(command);
        break;
    case CommandKind::FindPrevious:
        handle_find_previous(command);
        break;
    case CommandKind::FindEnd:
        handle_find_end(command);
        break;
    case CommandKind::ZoomIn:
        handle_zoom_in(command);
        break;
    case CommandKind::ZoomOut:
        handle_zoom_out(command);
        break;
    case CommandKind::ZoomReset:
        handle_zoom_reset(command);
        break;
    case CommandKind::ContextMenuAction:
        handle_context_menu_action(command);
        break;
    case CommandKind::ExtensionContextMenuClick:
        handle_extension_context_menu_click(command);
        break;
    case CommandKind::DownloadUrl:
        handle_download_url(command);
        break;
    case CommandKind::AnswerPermission:
        handle_answer_permission(command);
        break;
    case CommandKind::AnswerAuthentication:
        handle_answer_authentication(command);
        break;
    case CommandKind::AnswerFilePicker:
        handle_answer_file_picker(command);
        break;
    case CommandKind::AnswerDownloadPath:
        handle_answer_download_path(command);
        break;
    case CommandKind::DownloadAction:
        handle_download_action(command);
        break;
    case CommandKind::SyncDownloads:
        handle_sync_downloads(command);
        break;
    case CommandKind::HistoryList:
        handle_history_list(command);
        break;
    case CommandKind::HistoryRemove:
        handle_history_remove(command);
        break;
    case CommandKind::ConfigureSearch:
        handle_configure_search(command);
        break;
    case CommandKind::AutocompleteQuery:
        handle_autocomplete_query(command);
        break;
    case CommandKind::ConfigurePresentationGpu:
        handle_configure_presentation_gpu(command);
        break;
    case CommandKind::SetViewCpuFrames:
        handle_set_view_cpu_frames(command);
        break;
    case CommandKind::ExtensionsList:
        handle_extensions_list(command);
        break;
    case CommandKind::ExtensionInstall:
        handle_extension_install(command);
        break;
    case CommandKind::AnswerExtensionInstall:
        handle_answer_extension_install(command);
        break;
    case CommandKind::AnswerExtensionPermission:
        handle_answer_extension_permission(command);
        break;
    case CommandKind::ExtensionSetEnabled:
        handle_extension_set_enabled(command);
        break;
    case CommandKind::ExtensionRemove:
        handle_extension_remove(command);
        break;
    case CommandKind::ExtensionSetPrivateAllowed:
        handle_extension_set_private_allowed(command);
        break;
    case CommandKind::ExtensionSetPinned:
        handle_extension_set_pinned(command);
        break;
    case CommandKind::ExtensionSetAllowUnsigned:
        handle_extension_set_allow_unsigned(command);
        break;
    case CommandKind::ExtensionClickAction:
        handle_extension_click_action(command);
        break;
    case CommandKind::ExtensionOpenOptions:
        handle_extension_open_options(command);
        break;
    case CommandKind::ExtensionToggleSidebar:
        handle_extension_toggle_sidebar(command);
        break;
    case CommandKind::ExtensionDispatchShortcut:
        handle_extension_dispatch_shortcut(command);
        break;
    case CommandKind::ExtensionReserveShortcuts:
        handle_extension_reserve_shortcuts(command);
        break;
    case CommandKind::ExtensionClosePopup:
        handle_extension_close_popup(command);
        break;
    case CommandKind::ExtensionWindowReport:
        handle_extension_window_report(command);
        break;
    case CommandKind::ExtensionWindowRequestDone:
        handle_extension_window_request_done(command);
        break;
    case CommandKind::Shutdown:
        m_tearing_down = true;
        shutdown_extensions();
        destroy_all_views(true);
        if (m_event_loop)
            m_event_loop->quit(0);
        break;
    }
}

void BridgeEngine::handle_create_view(Command const& command)
{
    Optional<URL::URL> parsed_url;
    if (!command.text.empty()) {
        parsed_url = URL::Parser::basic_parse(StringView { command.text.data(), command.text.size() });
        if (!parsed_url.has_value()) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid URL"sv);
            return;
        }
    }

    auto device_size = device_viewport_size(command.viewport_width, command.viewport_height, command.scale);
    if (!device_size.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid viewport"sv);
        return;
    }

    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, *device_size, static_cast<double>(command.scale),
        command.flag != 0 ? WebView::IsPrivate::Yes : WebView::IsPrivate::No, m_theme, true, command.opener);
    if (parsed_url.has_value())
        view->set_pending_initial_url(*parsed_url);
    else
        view->set_waiting_for_initial_about_blank(true);

    auto init_result = view->initialize(Web::HTML::VisibilityState::Visible);
    if (init_result.is_error()) {
        warnln("solene-bridge: failed to create view: {}", init_result.error());
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "failed to create view"sv);
        return;
    }

    m_views.emplace(id, std::move(view));
    emit_reply(command.request_id, SOLENE_STATUS_OK, 0, id);
    m_views.at(id)->begin_event_reporting();
}

void BridgeEngine::handle_close_view(Command const& command)
{
    if (!destroy_view(command.view_id, false)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    emit_view_closed(command.view_id);
}

void BridgeEngine::handle_navigate(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto parsed = URL::Parser::basic_parse(StringView { command.text.data(), command.text.size() });
    if (!parsed.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid URL"sv);
        return;
    }
    view->navigate_to(*parsed);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_resize(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto device_size = device_viewport_size(command.viewport_width, command.viewport_height, command.scale);
    if (!device_size.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid viewport"sv);
        return;
    }
    view->resize(*device_size, static_cast<double>(command.scale));
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}


void BridgeEngine::handle_answer_popup(Command const& command)
{
    auto popup = m_pending_popups.find(command.popup_id);
    if (popup == m_pending_popups.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "unknown popup"sv);
        return;
    }
    auto view_id = popup->second;
    m_pending_popups.erase(popup);

    if (command.flag == 0) {
        // Rejecting a pending popup drops its suppressed view and tracked state; no events were emitted for the
        // unexposed view ID.
        destroy_view(view_id, false);
        emit_reply(command.request_id, SOLENE_STATUS_OK);
        return;
    }

    auto view = m_views.find(view_id);
    if (view == m_views.end()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "popup view is gone"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, 0, view_id);
    view->second->activate_after_popup_accept();
}

bool BridgeEngine::destroy_view(solene_view_id view_id, bool notify_closed, bool prepare_close)
{
    auto it = m_views.find(view_id);
    if (it == m_views.end())
        return false;

    // Extension popup/sidebar views are owned by the WebView Application via the
    // ExtensionPopup/ExtensionSidebar objects. Route destruction through those
    // owners first so no object keeps a dangling BridgeView reference.
    if (view_id != 0 && (m_extension_popups.contains(view_id) || m_extension_sidebars.contains(view_id))) {
        bool is_popup = m_extension_popups.contains(view_id);
        u64 internal_view_id = it->second ? it->second->view_id() : 0;
        solene_view_id owner_bridge_id = 0;
        u64 popup_owner_internal_id = 0;
        if (is_popup) {
            auto popup_it = m_extension_popups.find(view_id);
            if (popup_it != m_extension_popups.end()) {
                owner_bridge_id = popup_it->second.owner_bridge_view_id;
                if (popup_it->second.popup)
                    popup_owner_internal_id = popup_it->second.popup->owner_view_id();
            }
        }
        auto previous_aux = m_destroying_aux_view;
        m_destroying_aux_view = view_id;
        if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry()) {
            auto& app = WebView::Application::the();
            if (is_popup) {
                auto* owner = find_bridge_view(owner_bridge_id);
                auto owner_internal_id = owner ? owner->view_id() : popup_owner_internal_id;
                if (owner_internal_id != 0)
                    app.close_extension_popup(owner_internal_id);
            } else if (internal_view_id != 0) {
                app.close_extension_sidebar_view(internal_view_id);
            }
        }
        m_destroying_aux_view = previous_aux;
        // If Application did not own the object (for example during partial
        // startup), drop stale bookkeeping before destroying the view.
        if (auto popup_it = m_extension_popups.find(view_id); popup_it != m_extension_popups.end()) {
            m_popup_by_owner.erase(popup_it->second.owner_bridge_view_id);
            m_extension_popups.erase(popup_it);
        }
        m_extension_sidebars.erase(view_id);
    } else if (view_id != 0) {
        // An owner tab is closing: close any extension popup or sidebar tied
        // to it first so auxiliary views never outlive their owner.
        if (auto owner_popup = m_popup_by_owner.find(view_id); owner_popup != m_popup_by_owner.end()) {
            auto popup_view_id = owner_popup->second;
            destroy_view(popup_view_id, false, false);
        }
        Vector<solene_view_id> owned_sidebars;
        for (auto const& [sidebar_view_id, record] : m_extension_sidebars) {
            if (record.owner_bridge_view_id == view_id)
                owned_sidebars.append(sidebar_view_id);
        }
        for (auto sidebar_view_id : owned_sidebars)
            destroy_view(sidebar_view_id, false, false);
    }

    // Re-lookup after any re-entrant callbacks into m_views.
    it = m_views.find(view_id);
    if (it == m_views.end())
        return false;

    auto view = std::move(it->second);
    m_views.erase(it);
    m_outstanding_frames.erase(view_id);
    for (auto popup = m_pending_popups.begin(); popup != m_pending_popups.end();) {
        if (popup->second == view_id)
            popup = m_pending_popups.erase(popup);
        else
            ++popup;
    }
    for (auto dialog = m_pending_dialogs.begin(); dialog != m_pending_dialogs.end();) {
        if (dialog->second.view_id == view_id)
            dialog = m_pending_dialogs.erase(dialog);
        else
            ++dialog;
    }

    // Mark the view detached and remove every callback before resolving pending
    // reads, so an answer callback cannot register a fresh read on this view.
    view->detach_handlers();
    cancel_clipboard_reads_for_view(view_id);
    remove_pending_prompts_for_view(view_id);
    m_bitmap_frame_refs.erase(view_id);
    m_deferred_bitmap_releases.erase(view_id);
    for (auto it = m_frame_info.begin(); it != m_frame_info.end();) {
        if (it->second.view_id == view_id)
            it = m_frame_info.erase(it);
        else
            ++it;
    }
    if (prepare_close && view->has_traversable()) {
        if (view->needs_beforeunload_check()) {
            auto close = view->prepare_for_close_without_prompting();
            close();
        } else {
            view->prepare_for_immediate_close();
        }
    }
    view.reset();

    if (notify_closed)
        emit_view_closed(view_id);
    return true;
}

}
