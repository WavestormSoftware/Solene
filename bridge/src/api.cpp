#include "bridge_internal.h"

extern "C" {

uint32_t solene_bridge_api_version(void)
{
    return SOLENE_BRIDGE_API_VERSION;
}

char const* solene_bridge_version(void)
{
    return "solene-bridge 0.2.0";
}

solene_status solene_bridge_create(solene_bridge_options const* options, solene_event_callback callback, void* user_data, solene_bridge** out_bridge)
{
    if (!options || !out_bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    *out_bridge = nullptr;
    if (options->api_version != SOLENE_BRIDGE_API_VERSION || options->flags != 0)
        return SOLENE_STATUS_BACKEND_ERROR;
    if (options->sdk_directory.len > 0 && !options->sdk_directory.data)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->profile_directory.len > 0 && !options->profile_directory.data)
        return SOLENE_STATUS_INVALID_REQUEST;
    if (solene::contains_nul(options->sdk_directory) || solene::contains_nul(options->profile_directory))
        return SOLENE_STATUS_INVALID_REQUEST;
    if (options->reserved != 0)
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

}
