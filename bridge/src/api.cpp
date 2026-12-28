#include "bridge_internal.h"

extern "C" {

uint32_t solene_bridge_api_version(void)
{
    return SOLENE_BRIDGE_API_VERSION;
}

char const* solene_bridge_version(void)
{
    return "solene-bridge 0.6.0";
}

solene_status solene_bridge_create(solene_bridge_options const* options, solene_event_callback callback, void* user_data, solene_bridge** out_bridge)
{
    if (!options || !out_bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    *out_bridge = nullptr;
    if (options->api_version != SOLENE_BRIDGE_API_VERSION
        || (options->flags & ~static_cast<uint32_t>(SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE)) != 0)
        return SOLENE_STATUS_BACKEND_ERROR;
    if (options->sdk_directory.len > 0 && !options->sdk_directory.data)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->profile_directory.len > 0 && !options->profile_directory.data)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (solene::contains_nul(options->sdk_directory) || solene::contains_nul(options->profile_directory))
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->reserved != 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->presentation_modifier_count > 0 && !options->presentation_modifiers)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->mode != SOLENE_BRIDGE_MODE_NORMAL && options->mode != SOLENE_BRIDGE_MODE_SMOKE_TEST)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->mode == SOLENE_BRIDGE_MODE_NORMAL) {
        if (options->profile_directory.len == 0)
            return SOLENE_STATUS_INVALID_REQUEST;
        if (options->profile_directory.data[0] != '/')
            return SOLENE_STATUS_INVALID_REQUEST;
        if (!solene::is_well_formed_utf8(options->profile_directory))
            return SOLENE_STATUS_INVALID_REQUEST;
    }

    bool expected = false;
    if (!solene::s_engine_exists.compare_exchange_strong(expected, true))
        return SOLENE_STATUS_BACKEND_ERROR;

    auto engine = std::make_unique<solene::BridgeEngine>(*options, callback, user_data);
    if (!engine->start()) {
        engine.reset();
        // LibWebView/LibCore process-global state may already have been
        // touched by the failed start, so keep the one-engine restriction for
        // the rest of this process's lifetime.
        return SOLENE_STATUS_BACKEND_ERROR;
    }
    *out_bridge = reinterpret_cast<solene_bridge*>(engine.release());
    return SOLENE_STATUS_OK;
}

solene_status solene_bridge_shutdown(solene_bridge* bridge)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    return reinterpret_cast<solene::BridgeEngine*>(bridge)->shutdown();
}

void solene_bridge_destroy(solene_bridge* bridge)
{
    if (!bridge)
        return;
    auto* engine = reinterpret_cast<solene::BridgeEngine*>(bridge);
    (void)engine->shutdown();
    delete engine;
    // LibCore's process-global event loop/signal state cannot be restarted safely;
    // keep the one-engine-per-process restriction for the lifetime of the process.
}

static solene_status enqueue_for(solene_bridge* bridge, solene::Command command)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    return reinterpret_cast<solene::BridgeEngine*>(bridge)->enqueue(std::move(command));
}

solene_status solene_bridge_create_view(solene_bridge* bridge, solene_request_id request_id, solene_str url,
    uint32_t viewport_width, uint32_t viewport_height, float scale, int32_t is_private, solene_view_id opener)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::CreateView;
    command.request_id = request_id;
    command.viewport_width = viewport_width;
    command.viewport_height = viewport_height;
    command.scale = scale;
    command.flag = is_private != 0 ? 1 : 0;
    command.opener = opener;
    if (!solene::copy_string(url, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_close_view(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::CloseView;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_navigate(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_str url)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::Navigate;
    command.request_id = request_id;
    command.view_id = view_id;
    if (!solene::copy_string(url, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_reload(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::Reload;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_stop(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::Stop;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_go_back(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::GoBack;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_go_forward(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::GoForward;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_resize(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id,
    uint32_t viewport_width, uint32_t viewport_height, float scale)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::Resize;
    command.request_id = request_id;
    command.view_id = view_id;
    command.viewport_width = viewport_width;
    command.viewport_height = viewport_height;
    command.scale = scale;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_release_frame(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_frame_id frame_id)
{
    if (!bridge || frame_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ReleaseFrame;
    command.request_id = request_id;
    command.view_id = view_id;
    command.frame_id = frame_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_release_frame_silent(solene_bridge* bridge, solene_view_id view_id, solene_frame_id frame_id)
{
    if (!bridge || frame_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ReleaseFrameSilent;
    command.view_id = view_id;
    command.frame_id = frame_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_popup(solene_bridge* bridge, solene_request_id request_id, solene_popup_id popup_id, int32_t accept)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerPopup;
    command.request_id = request_id;
    command.popup_id = popup_id;
    command.flag = accept != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

// Input events.
solene_status solene_bridge_send_mouse_event(solene_bridge* bridge, solene_request_id request_id, solene_mouse_event const* event)
{
    if (!bridge || !event)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (event->reserved != 0 || !solene::modifiers_are_valid(event->modifiers))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SendMouseEvent;
    command.request_id = request_id;
    command.view_id = event->view_id;
    command.mouse_type = event->type;
    command.mouse_button = event->button;
    command.buttons = event->buttons;
    command.modifiers = event->modifiers;
    command.click_count = event->click_count;
    command.x = event->x;
    command.y = event->y;
    command.wheel_delta_x = event->wheel_delta_x;
    command.wheel_delta_y = event->wheel_delta_y;
    command.wheel_precision = event->wheel_precision;
    command.scroll_phase = event->scroll_phase;
    command.pointer_type = event->pointer_type;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_send_key_event(solene_bridge* bridge, solene_request_id request_id, solene_key_event const* event)
{
    if (!bridge || !event)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (event->reserved != 0 || !solene::modifiers_are_valid(event->modifiers))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SendKeyEvent;
    command.request_id = request_id;
    command.view_id = event->view_id;
    command.key_type = event->type;
    command.modifiers = event->modifiers;
    command.key_code = event->key_code;
    command.physical_key = event->physical_key;
    command.unmodified_key = event->unmodified_key;
    command.code_point = event->code_point;
    command.repeat = event->repeat;
    command.should_insert_text = event->should_insert_text;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_send_text_input(solene_bridge* bridge, solene_request_id request_id, solene_text_input_event const* event)
{
    if (!bridge || !event || event->reserved != 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SendTextInput;
    command.request_id = request_id;
    command.view_id = event->view_id;
    command.text_input_type = event->type;
    command.replacement_start = event->replacement_start;
    command.replacement_length = event->replacement_length;
    if (!solene::copy_string(event->text, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_set_view_focus(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, int32_t focused)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SetFocus;
    command.request_id = request_id;
    command.view_id = view_id;
    command.flag = focused != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_set_view_visible(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, int32_t visible)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SetVisible;
    command.request_id = request_id;
    command.view_id = view_id;
    command.flag = visible != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_set_clipboard_text(solene_bridge* bridge, solene_request_id request_id, solene_str text)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (!solene::is_well_formed_utf8(text))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SetClipboardText;
    command.request_id = request_id;
    if (!solene::copy_string(text, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_copy_selection(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::CopySelection;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_cut_selection(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::CutSelection;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_paste_from_clipboard(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::PasteFromClipboard;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_dialog(solene_bridge* bridge, solene_request_id request_id, solene_dialog_id dialog_id, int32_t accept, solene_str text)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerDialog;
    command.request_id = request_id;
    command.dialog_id = dialog_id;
    command.flag = accept != 0 ? 1 : 0;
    if (!solene::copy_string(text, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}
solene_status solene_bridge_answer_clipboard_read(solene_bridge* bridge, solene_request_id request_id, solene_clipboard_read_id read_id, int32_t accept)
{
    if (!bridge || read_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerClipboardRead;
    command.request_id = request_id;
    command.clipboard_read_id = read_id;
    command.flag = accept != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_find_in_page(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_str query)
{
    if (!bridge || !solene::is_well_formed_utf8(query) || solene::contains_nul(query))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::FindInPage;
    command.request_id = request_id;
    command.view_id = view_id;
    if (!solene::copy_string(query, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_find_next_match(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::FindNext;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_find_previous_match(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::FindPrevious;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_find_end(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::FindEnd;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_zoom_in(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ZoomIn;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_zoom_out(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ZoomOut;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_zoom_reset(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ZoomReset;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_context_menu_action(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, int32_t action)
{
    if (!bridge || action < SOLENE_CONTEXT_ACTION_COPY_IMAGE || action > SOLENE_CONTEXT_ACTION_SELECT_ALL)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ContextMenuAction;
    command.request_id = request_id;
    command.view_id = view_id;
    command.flag = action;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_extension_context_menu_click(solene_bridge* bridge, solene_request_id request_id,
    solene_view_id view_id, uint64_t item_id, uint32_t modifiers)
{
    if (!bridge || view_id == 0 || item_id == 0 || !solene::modifiers_are_valid(modifiers))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ExtensionContextMenuClick;
    command.request_id = request_id;
    command.view_id = view_id;
    command.menu_item_id = item_id;
    command.modifiers = modifiers;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_download_url(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_str url, int32_t prompt_for_path)
{
    if (!bridge || !solene::is_well_formed_utf8(url) || solene::contains_nul(url))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::DownloadUrl;
    command.request_id = request_id;
    command.view_id = view_id;
    command.flag = prompt_for_path != 0 ? 1 : 0;
    if (!solene::copy_string(url, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_permission(solene_bridge* bridge, solene_request_id request_id, solene_permission_id permission_id, int32_t outcome)
{
    if (!bridge || permission_id == 0 || outcome < SOLENE_PERMISSION_OUTCOME_ALLOW_ALWAYS || outcome > SOLENE_PERMISSION_OUTCOME_CANCELLED)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerPermission;
    command.request_id = request_id;
    command.permission_id = permission_id;
    command.flag = outcome;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_authentication(solene_bridge* bridge, solene_request_id request_id, solene_auth_id auth_id, int32_t accept, solene_str username, solene_str password)
{
    if (!bridge || auth_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (!solene::is_well_formed_utf8(username) || solene::contains_nul(username)
        || !solene::is_well_formed_utf8(password) || solene::contains_nul(password))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerAuthentication;
    command.request_id = request_id;
    command.auth_id = auth_id;
    command.flag = accept != 0 ? 1 : 0;
    if (!solene::copy_string(username, command.text) || !solene::copy_string(password, command.text2))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_file_picker(solene_bridge* bridge, solene_request_id request_id, solene_file_picker_id picker_id, solene_str const* paths, uint32_t path_count)
{
    if (!bridge || picker_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (path_count > 4096)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (path_count > 0 && !paths)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerFilePicker;
    command.request_id = request_id;
    command.file_picker_id = picker_id;
    command.paths.reserve(path_count);
    for (uint32_t i = 0; i < path_count; ++i) {
        if (!solene::is_well_formed_utf8(paths[i]) || solene::contains_nul(paths[i]))
            return SOLENE_STATUS_INVALID_REQUEST;
        std::string path;
        if (!solene::copy_string(paths[i], path) || path.empty() || path[0] != '/')
            return SOLENE_STATUS_INVALID_REQUEST;
        command.paths.push_back(std::move(path));
    }
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_download_path(solene_bridge* bridge, solene_request_id request_id, solene_download_path_id path_id, int32_t accept, solene_str path)
{
    if (!bridge || path_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerDownloadPath;
    command.request_id = request_id;
    command.download_path_id = path_id;
    command.flag = accept != 0 ? 1 : 0;
    if (command.flag != 0) {
        if (!solene::is_well_formed_utf8(path) || solene::contains_nul(path))
            return SOLENE_STATUS_INVALID_REQUEST;
        if (!solene::copy_string(path, command.text) || command.text.empty() || command.text[0] != '/')
            return SOLENE_STATUS_INVALID_REQUEST;
    }
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_download_action(solene_bridge* bridge, solene_request_id request_id, uint64_t download_id, int32_t action)
{
    if (!bridge || download_id == 0 || action < SOLENE_DOWNLOAD_ACTION_CANCEL || action > SOLENE_DOWNLOAD_ACTION_REMOVE)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::DownloadAction;
    command.request_id = request_id;
    command.download_id = download_id;
    command.flag = action;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_sync_downloads(solene_bridge* bridge, solene_request_id request_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SyncDownloads;
    command.request_id = request_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_history_list(solene_bridge* bridge, solene_request_id request_id, solene_str query, uint32_t offset, uint32_t limit)
{
    if (!bridge || !solene::is_well_formed_utf8(query) || solene::contains_nul(query) || limit > 1000)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::HistoryList;
    command.request_id = request_id;
    command.offset = offset;
    command.limit = limit;
    if (!solene::copy_string(query, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_history_remove(solene_bridge* bridge, solene_request_id request_id, solene_str url)
{
    if (!bridge || !solene::is_well_formed_utf8(url) || solene::contains_nul(url))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::HistoryRemove;
    command.request_id = request_id;
    if (!solene::copy_string(url, command.text) || command.text.empty())
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_configure_search(solene_bridge* bridge, solene_request_id request_id, solene_str engine_name, int32_t suggestions_enabled)
{
    if (!bridge || !solene::is_well_formed_utf8(engine_name) || solene::contains_nul(engine_name))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ConfigureSearch;
    command.request_id = request_id;
    command.flag = suggestions_enabled != 0 ? 1 : 0;
    if (!solene::copy_string(engine_name, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_autocomplete_query(solene_bridge* bridge, solene_request_id request_id, solene_str query, uint32_t limit)
{
    if (!bridge || !solene::is_well_formed_utf8(query) || solene::contains_nul(query) || limit > 100)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AutocompleteQuery;
    command.request_id = request_id;
    command.limit = limit;
    if (!solene::copy_string(query, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_configure_presentation_gpu(solene_bridge* bridge, solene_request_id request_id, uint32_t render_node_major, uint32_t render_node_minor, uint64_t const* modifiers, uint32_t modifier_count, int32_t enable)
{
    if (!bridge || modifier_count > 1024 || (modifier_count > 0 && !modifiers))
        return SOLENE_STATUS_INVALID_REQUEST;
    if (enable != 0 && modifier_count == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ConfigurePresentationGpu;
    command.request_id = request_id;
    command.render_node_major = render_node_major;
    command.render_node_minor = render_node_minor;
    command.flag = enable != 0 ? 1 : 0;
    if (modifier_count > 0)
        command.presentation_modifiers.assign(modifiers, modifiers + modifier_count);
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_set_view_cpu_frames(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, int32_t use_cpu)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::SetViewCpuFrames;
    command.request_id = request_id;
    command.view_id = view_id;
    command.flag = use_cpu != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

static solene_status enqueue_extension_string_command(solene_bridge* bridge, solene::CommandKind kind,
    solene_request_id request_id, solene_str value, int32_t flag = 0, solene_view_id view_id = 0)
{
    if (!bridge || !solene::is_well_formed_utf8(value) || solene::contains_nul(value))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = kind;
    command.request_id = request_id;
    command.view_id = view_id;
    command.flag = flag;
    if (!solene::copy_string(value, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_extensions_list(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ExtensionsList;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_extension_install(solene_bridge* bridge, solene_request_id request_id, solene_str path)
{
    if (!bridge || !solene::is_well_formed_utf8(path) || solene::contains_nul(path))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ExtensionInstall;
    command.request_id = request_id;
    if (!solene::copy_string(path, command.text) || command.text.empty() || command.text[0] != '/')
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_extension_install(solene_bridge* bridge, solene_request_id request_id, uint64_t prompt_id, int32_t accept)
{
    if (!bridge || prompt_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerExtensionInstall;
    command.request_id = request_id;
    command.prompt_id = prompt_id;
    command.flag = accept != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_answer_extension_permission(solene_bridge* bridge, solene_request_id request_id, uint64_t prompt_id, int32_t accept)
{
    if (!bridge || prompt_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::AnswerExtensionPermission;
    command.request_id = request_id;
    command.prompt_id = prompt_id;
    command.flag = accept != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_extension_set_enabled(solene_bridge* bridge, solene_request_id request_id, solene_str extension_id, int32_t enabled)
{
    if (extension_id.len == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionSetEnabled, request_id, extension_id, enabled != 0 ? 1 : 0);
}

solene_status solene_bridge_extension_remove(solene_bridge* bridge, solene_request_id request_id, solene_str extension_id)
{
    if (extension_id.len == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionRemove, request_id, extension_id);
}

solene_status solene_bridge_extension_set_private_allowed(solene_bridge* bridge, solene_request_id request_id, solene_str extension_id, int32_t allowed)
{
    if (extension_id.len == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionSetPrivateAllowed, request_id, extension_id, allowed != 0 ? 1 : 0);
}

solene_status solene_bridge_extension_set_pinned(solene_bridge* bridge, solene_request_id request_id, solene_str extension_id, int32_t pinned)
{
    if (extension_id.len == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionSetPinned, request_id, extension_id, pinned != 0 ? 1 : 0);
}

solene_status solene_bridge_extension_set_allow_unsigned(solene_bridge* bridge, solene_request_id request_id, int32_t enabled)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ExtensionSetAllowUnsigned;
    command.request_id = request_id;
    command.flag = enabled != 0 ? 1 : 0;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_extension_click_action(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_str extension_id)
{
    if (extension_id.len == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionClickAction, request_id, extension_id, 0, view_id);
}

solene_status solene_bridge_extension_open_options(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_str extension_id)
{
    if (extension_id.len == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionOpenOptions, request_id, extension_id, 0, view_id);
}

solene_status solene_bridge_extension_toggle_sidebar(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_str extension_id)
{
    if (extension_id.len == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionToggleSidebar, request_id, extension_id, 0, view_id);
}

solene_status solene_bridge_extension_dispatch_shortcut(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id, solene_str shortcut)
{
    if (shortcut.len == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionDispatchShortcut, request_id, shortcut, 0, view_id);
}

solene_status solene_bridge_extension_reserve_shortcuts(solene_bridge* bridge, solene_request_id request_id, solene_str shortcuts_json)
{
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionReserveShortcuts, request_id, shortcuts_json);
}

solene_status solene_bridge_extension_close_popup(solene_bridge* bridge, solene_request_id request_id, solene_view_id view_id)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ExtensionClosePopup;
    command.request_id = request_id;
    command.view_id = view_id;
    return enqueue_for(bridge, std::move(command));
}

solene_status solene_bridge_extension_window_report(solene_bridge* bridge, solene_request_id request_id, solene_str report_json)
{
    return enqueue_extension_string_command(bridge, solene::CommandKind::ExtensionWindowReport, request_id, report_json);
}

solene_status solene_bridge_extension_window_request_done(solene_bridge* bridge, solene_request_id request_id,
    uint64_t window_request_id, solene_str error, uint64_t window_key, int32_t has_window_key)
{
    if (!bridge || !solene::is_well_formed_utf8(error) || solene::contains_nul(error))
        return SOLENE_STATUS_INVALID_REQUEST;
    solene::Command command;
    command.kind = solene::CommandKind::ExtensionWindowRequestDone;
    command.request_id = request_id;
    command.window_request_id = window_request_id;
    command.window_key = window_key;
    command.has_window_key = has_window_key != 0 ? 1 : 0;
    if (!solene::copy_string(error, command.text))
        return SOLENE_STATUS_INVALID_REQUEST;
    return enqueue_for(bridge, std::move(command));
}

}
