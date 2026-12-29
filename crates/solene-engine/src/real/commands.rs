//! Translation of engine commands into bridge C ABI calls.
use super::ffi::*;
use crate::{
    ContextMenuAction, DownloadAction, EngineCommand, EngineError, PermissionOutcome,
    TextInputEvent,
};
use solene_core::ViewId;
use std::ffi::c_char;

pub(super) fn send_command(
    handle: *mut SoleneBridge,
    command: EngineCommand,
) -> Result<(), EngineError> {
    match command {
        EngineCommand::CreateView {
            request_id,
            options,
        } => {
            let url = options.url.as_str();
            let url_c = SoleneStr {
                data: url.as_ptr().cast::<c_char>(),
                len: url.len(),
            };
            // SAFETY: `handle` is a live handle owned by self; Drop
            // requires exclusive access and no call outlives the borrow.
            // The FFI enqueues commands under an internal mutex. `url_c`
            // borrows `url` for this call and the bridge copies its bytes
            // before returning; the remaining arguments are plain values.
            let status = unsafe {
                solene_bridge_create_view(
                    handle,
                    request_id.get(),
                    url_c,
                    options.viewport.width,
                    options.viewport.height,
                    options.viewport.scale,
                    i32::from(options.private),
                    options.opener.map(ViewId::get).unwrap_or(0),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::CloseView {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live and exclusively owned until Drop;
            // the bridge serializes calls internally, and all arguments are
            // plain Copy values with no pointer preconditions.
            let status =
                unsafe { solene_bridge_close_view(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::Navigate {
            request_id,
            view_id,
            url,
        } => {
            let url_c = SoleneStr {
                data: url.as_ptr().cast::<c_char>(),
                len: url.len(),
            };
            // SAFETY: handle is live until Drop and no other thread
            // destroys it while &self is borrowed. `url_c` points into
            // `url`, which is alive for this call, and the bridge copies it
            // before returning.
            let status =
                unsafe { solene_bridge_navigate(handle, request_id.get(), view_id.get(), url_c) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::Reload {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live and exclusively owned until Drop;
            // the bridge accepts concurrent commands under its own mutex,
            // and all arguments are plain Copy values.
            let status = unsafe { solene_bridge_reload(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::Stop {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live and exclusively owned until Drop;
            // the bridge accepts concurrent commands under its own mutex,
            // and all arguments are plain Copy values.
            let status = unsafe { solene_bridge_stop(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::GoBack {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live and exclusively owned until Drop;
            // the bridge accepts concurrent commands under its own mutex,
            // and all arguments are plain Copy values.
            let status = unsafe { solene_bridge_go_back(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::Traverse { .. } => {
            Err(EngineError::Unsupported("history traversal".to_string()))
        }
        EngineCommand::GoForward {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live and exclusively owned until Drop;
            // the bridge accepts concurrent commands under its own mutex,
            // and all arguments are plain Copy values.
            let status =
                unsafe { solene_bridge_go_forward(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::Resize {
            request_id,
            view_id,
            viewport,
        } => {
            // SAFETY: handle is live and exclusively owned until Drop;
            // the bridge accepts concurrent commands under its own mutex,
            // and all arguments are plain Copy values.
            let status = unsafe {
                solene_bridge_resize(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    viewport.width,
                    viewport.height,
                    viewport.scale,
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ReleaseFrame {
            request_id,
            view_id,
            frame_id,
        } => {
            // SAFETY: handle is live and exclusively owned until Drop;
            // the bridge accepts concurrent commands under its own mutex,
            // and all arguments are plain Copy values.
            let status = unsafe {
                solene_bridge_release_frame(handle, request_id.get(), view_id.get(), frame_id.get())
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::AnswerPopup {
            request_id,
            popup_id,
            accept,
        } => {
            // SAFETY: handle is live and exclusively owned until Drop;
            // the bridge accepts concurrent commands under its own mutex,
            // and all arguments are plain Copy values.
            let status = unsafe {
                solene_bridge_answer_popup(
                    handle,
                    request_id.get(),
                    popup_id.get(),
                    i32::from(accept),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::MouseInput {
            request_id,
            view_id,
            event,
        } => {
            let event_c = SoleneMouseEvent {
                view_id: view_id.get(),
                event_type: mouse_event_type_from_rust(event.event_type),
                button: mouse_button_to_c(event.button),
                buttons: event.buttons.bits(),
                modifiers: event.modifiers.bits(),
                click_count: event.click_count,
                x: event.x,
                y: event.y,
                wheel_delta_x: event.wheel_delta_x,
                wheel_delta_y: event.wheel_delta_y,
                wheel_precision: wheel_precision_to_c(event.wheel_precision),
                scroll_phase: scroll_phase_to_c(event.scroll_phase),
                pointer_type: pointer_type_to_c(event.pointer_type),
                reserved: 0,
            };
            // SAFETY: The handle is valid until Drop and `event_c` is a
            // plain-old-data struct valid for this call.
            let status =
                unsafe { solene_bridge_send_mouse_event(handle, request_id.get(), &event_c) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::KeyInput {
            request_id,
            view_id,
            event,
        } => {
            let event_c = SoleneKeyEvent {
                view_id: view_id.get(),
                event_type: match event.event_type {
                    crate::KeyEventType::Down => 1,
                    crate::KeyEventType::Up => 2,
                },
                modifiers: event.modifiers.bits(),
                key_code: event.key_code,
                physical_key: event.physical_key,
                unmodified_key: event.unmodified_key,
                code_point: event.code_point,
                repeat: i32::from(event.repeat),
                should_insert_text: i32::from(event.should_insert_text),
                reserved: 0,
            };
            // SAFETY: The handle is valid until Drop and `event_c` is a
            // plain-old-data struct valid for this call.
            let status =
                unsafe { solene_bridge_send_key_event(handle, request_id.get(), &event_c) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::TextInput {
            request_id,
            view_id,
            event,
        } => {
            let (event_type, text, replacement_start, replacement_length) = match event {
                TextInputEvent::SetMarked(text) => (1, text, 0, 0),
                TextInputEvent::Commit {
                    text,
                    replacement_start,
                    replacement_length,
                } => (2, text, replacement_start, replacement_length),
                TextInputEvent::Unmark => (3, String::new(), 0, 0),
            };
            let event_c = SoleneTextInputEvent {
                view_id: view_id.get(),
                event_type,
                replacement_start,
                replacement_length,
                reserved: 0,
                text: solene_str_from_str((!text.is_empty()).then_some(text.as_str())),
            };
            // SAFETY: `handle` is live until Drop and the bridge
            // serializes calls. `event_c` is a plain-old-data struct valid
            // for this call; `event_c.text` borrows `text`, which outlives
            // the call, and the bridge copies the bytes before returning.
            let status =
                unsafe { solene_bridge_send_text_input(handle, request_id.get(), &event_c) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::SetFocus {
            request_id,
            view_id,
            focused,
        } => {
            // SAFETY: handle is live until Drop and the bridge
            // serializes calls internally; view_id and focused are plain
            // Copy values with no pointer preconditions.
            let status = unsafe {
                solene_bridge_set_view_focus(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    i32::from(focused),
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::SetVisible {
            request_id,
            view_id,
            visible,
        } => {
            // SAFETY: handle is live until Drop and the bridge
            // serializes calls internally; view_id and visible are plain
            // Copy values with no pointer preconditions.
            let status = unsafe {
                solene_bridge_set_view_visible(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    i32::from(visible),
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::SetClipboardText { request_id, text } => {
            let text_c = solene_str_from_str((!text.is_empty()).then_some(text.as_str()));
            // SAFETY: handle is live until Drop and the bridge
            // serializes calls. `text_c` borrows `text` for this call and
            // the bridge copies the bytes before returning; text_c's data
            // pointer/len obey the solene_str contract.
            let status =
                unsafe { solene_bridge_set_clipboard_text(handle, request_id.get(), text_c) };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::CopySelection {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop and the bridge
            // serializes calls internally; view_id is a plain Copy value.
            let status =
                unsafe { solene_bridge_copy_selection(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::CutSelection {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop and the bridge
            // serializes calls internally; view_id is a plain Copy value.
            let status =
                unsafe { solene_bridge_cut_selection(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::PasteFromClipboard {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop and the bridge
            // serializes calls internally; view_id is a plain Copy value.
            let status = unsafe {
                solene_bridge_paste_from_clipboard(handle, request_id.get(), view_id.get())
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::AnswerClipboardRead {
            request_id,
            read_id,
            accept,
        } => {
            // SAFETY: handle is live until Drop; IDs and accept are plain values.
            let status = unsafe {
                solene_bridge_answer_clipboard_read(
                    handle,
                    request_id.get(),
                    read_id.get(),
                    i32::from(accept),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::AnswerDialog {
            request_id,
            dialog_id,
            accept,
            text,
        } => {
            let text_str = text.as_deref().unwrap_or("");
            let text_c = solene_str_from_str((!text_str.is_empty()).then_some(text_str));
            // SAFETY: handle is live until Drop and the bridge
            // serializes calls. `text_c` borrows `text_str`/`text` for this
            // call and the bridge copies any UTF-8 bytes before returning;
            // request/dialog IDs and accept are plain Copy values.
            let status = unsafe {
                solene_bridge_answer_dialog(
                    handle,
                    request_id.get(),
                    dialog_id.get(),
                    i32::from(accept),
                    text_c,
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::FindInPage {
            request_id,
            view_id,
            query,
        } => {
            let query_c = solene_str_from_str(Some(query.as_str()));
            // SAFETY: handle is live until Drop; query_c borrows query for this call.
            let status = unsafe {
                solene_bridge_find_in_page(handle, request_id.get(), view_id.get(), query_c)
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::FindNext {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop; IDs are plain values.
            let status =
                unsafe { solene_bridge_find_next_match(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::FindPrevious {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop; IDs are plain values.
            let status = unsafe {
                solene_bridge_find_previous_match(handle, request_id.get(), view_id.get())
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::FindEnd {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop; IDs are plain values.
            let status = unsafe { solene_bridge_find_end(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ZoomIn {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop; IDs are plain values.
            let status = unsafe { solene_bridge_zoom_in(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ZoomOut {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop; IDs are plain values.
            let status = unsafe { solene_bridge_zoom_out(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ZoomReset {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop; IDs are plain values.
            let status =
                unsafe { solene_bridge_zoom_reset(handle, request_id.get(), view_id.get()) };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ContextMenuAction {
            request_id,
            view_id,
            action,
        } => {
            let action_code = match action {
                ContextMenuAction::CopyImage => 1,
                ContextMenuAction::MediaTogglePlay => 2,
                ContextMenuAction::MediaToggleMute => 3,
                ContextMenuAction::MediaToggleControls => 4,
                ContextMenuAction::MediaToggleLoop => 5,
                ContextMenuAction::MediaToggleStatistics => 6,
                ContextMenuAction::MediaTogglePictureInPicture => 7,
                ContextMenuAction::MediaToggleFullscreen => 8,
                ContextMenuAction::SelectAll => 9,
            };
            // SAFETY: handle is live until Drop; IDs and action are plain values.
            let status = unsafe {
                solene_bridge_context_menu_action(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    action_code,
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ExtensionContextMenuClick {
            request_id,
            view_id,
            item_id,
            modifiers,
        } => {
            // SAFETY: handle is live until Drop; IDs and modifiers are plain values.
            let status = unsafe {
                solene_bridge_extension_context_menu_click(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    item_id,
                    modifiers,
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::DownloadUrl {
            request_id,
            view_id,
            url,
            prompt_for_path,
        } => {
            let url_c = solene_str_from_str(Some(url.as_str()));
            // SAFETY: handle is live until Drop; url_c borrows url for this call.
            let status = unsafe {
                solene_bridge_download_url(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    url_c,
                    i32::from(prompt_for_path),
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::AnswerPermission {
            request_id,
            permission_id,
            outcome,
        } => {
            let outcome_code = match outcome {
                PermissionOutcome::AllowAlways => 0,
                PermissionOutcome::AllowOnce => 1,
                PermissionOutcome::Block => 2,
                PermissionOutcome::Dismissed => 3,
                PermissionOutcome::Ignored => 4,
                PermissionOutcome::Cancelled => 5,
            };
            // SAFETY: handle is live until Drop; IDs and outcome are plain values.
            let status = unsafe {
                solene_bridge_answer_permission(
                    handle,
                    request_id.get(),
                    permission_id.get(),
                    outcome_code,
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::AnswerAuthentication {
            request_id,
            auth_id,
            accept,
            username,
            password,
        } => {
            let user_c = solene_str_from_str((!username.is_empty()).then_some(username.as_str()));
            let pass_c = solene_str_from_str((!password.is_empty()).then_some(password.as_str()));
            // SAFETY: handle is live until Drop; strings outlive the call.
            let status = unsafe {
                solene_bridge_answer_authentication(
                    handle,
                    request_id.get(),
                    auth_id.get(),
                    i32::from(accept),
                    user_c,
                    pass_c,
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::AnswerFilePicker {
            request_id,
            picker_id,
            paths,
        } => {
            let path_strings: Vec<SoleneStr> = paths
                .iter()
                .map(|path| solene_str_from_str(Some(path.as_str())))
                .collect();
            let ptr = if path_strings.is_empty() {
                std::ptr::null()
            } else {
                path_strings.as_ptr()
            };
            // SAFETY: handle is live until Drop; path_strings borrows paths for this call.
            let status = unsafe {
                solene_bridge_answer_file_picker(
                    handle,
                    request_id.get(),
                    picker_id.get(),
                    ptr,
                    path_strings.len() as u32,
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::AnswerDownloadPath {
            request_id,
            path_id,
            path,
        } => {
            let (accept, path_c) = match &path {
                Some(path) => (true, solene_str_from_str(Some(path.as_str()))),
                None => (false, solene_str_from_str(None)),
            };
            // SAFETY: handle is live until Drop; path_c borrows path for this call.
            let status = unsafe {
                solene_bridge_answer_download_path(
                    handle,
                    request_id.get(),
                    path_id.get(),
                    i32::from(accept),
                    path_c,
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::DownloadAction {
            request_id,
            download_id,
            action,
        } => {
            let action_code = match action {
                DownloadAction::Cancel => 1,
                DownloadAction::Pause => 2,
                DownloadAction::Resume => 3,
                DownloadAction::Retry => 4,
                DownloadAction::Remove => 5,
            };
            // SAFETY: handle is live until Drop; IDs and action are plain values.
            let status = unsafe {
                solene_bridge_download_action(handle, request_id.get(), download_id, action_code)
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::SyncDownloads { request_id } => {
            // SAFETY: handle is live until Drop; request ID is a plain value.
            let status = unsafe { solene_bridge_sync_downloads(handle, request_id.get()) };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::HistoryList {
            request_id,
            query,
            offset,
            limit,
        } => {
            let query_c = solene_str_from_str(Some(query.as_str()));
            // SAFETY: handle is live until Drop; query_c borrows query for this call.
            let status = unsafe {
                solene_bridge_history_list(handle, request_id.get(), query_c, offset, limit)
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::HistoryRemove { request_id, url } => {
            let url_c = solene_str_from_str(Some(url.as_str()));
            // SAFETY: handle is live until Drop; url_c borrows url for this call.
            let status = unsafe { solene_bridge_history_remove(handle, request_id.get(), url_c) };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ConfigureSearch {
            request_id,
            engine,
            suggestions,
        } => {
            let engine_c = solene_str_from_str(Some(engine.as_str()));
            // SAFETY: handle is live until Drop; engine_c borrows engine for this call.
            let status = unsafe {
                solene_bridge_configure_search(
                    handle,
                    request_id.get(),
                    engine_c,
                    i32::from(suggestions),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::AutocompleteQuery {
            request_id,
            query,
            limit,
        } => {
            let query_c = solene_str_from_str(Some(query.as_str()));
            // SAFETY: handle is live until Drop; query_c borrows query for this call.
            let status = unsafe {
                solene_bridge_autocomplete_query(handle, request_id.get(), query_c, limit)
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ConfigurePresentationGpu {
            request_id,
            render_node,
            modifiers,
            enable,
        } => {
            let (major, minor) = render_node.unwrap_or((0, 0));
            let ptr = if modifiers.is_empty() {
                std::ptr::null()
            } else {
                modifiers.as_ptr()
            };
            // SAFETY: handle is live until Drop; modifiers stays alive for this call.
            let status = unsafe {
                solene_bridge_configure_presentation_gpu(
                    handle,
                    request_id.get(),
                    major,
                    minor,
                    ptr,
                    modifiers.len() as u32,
                    i32::from(enable),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::SetViewCpuFrames {
            request_id,
            view_id,
            use_cpu,
        } => {
            // SAFETY: handle is live until Drop; IDs and flag are plain values.
            let status = unsafe {
                solene_bridge_set_view_cpu_frames(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    i32::from(use_cpu),
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ExtensionsList {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop; IDs are plain values.
            let status = unsafe {
                solene_bridge_extensions_list(
                    handle,
                    request_id.get(),
                    view_id.map_or(0, ViewId::get),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionInstall { request_id, path } => {
            let path_c = solene_str_from_str(Some(path.as_str()));
            // SAFETY: handle is live until Drop; path_c borrows path for this call.
            let status =
                unsafe { solene_bridge_extension_install(handle, request_id.get(), path_c) };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::AnswerExtensionInstall {
            request_id,
            prompt_id,
            accept,
        } => {
            // SAFETY: handle is live until Drop; values are plain.
            let status = unsafe {
                solene_bridge_answer_extension_install(
                    handle,
                    request_id.get(),
                    prompt_id,
                    i32::from(accept),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::AnswerExtensionPermission {
            request_id,
            prompt_id,
            accept,
        } => {
            // SAFETY: handle is live until Drop; values are plain.
            let status = unsafe {
                solene_bridge_answer_extension_permission(
                    handle,
                    request_id.get(),
                    prompt_id,
                    i32::from(accept),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionSetEnabled {
            request_id,
            extension_id,
            enabled,
        } => {
            let id_c = solene_str_from_str(Some(extension_id.as_str()));
            // SAFETY: handle is live until Drop; id_c borrows extension_id.
            let status = unsafe {
                solene_bridge_extension_set_enabled(
                    handle,
                    request_id.get(),
                    id_c,
                    i32::from(enabled),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionRemove {
            request_id,
            extension_id,
        } => {
            let id_c = solene_str_from_str(Some(extension_id.as_str()));
            // SAFETY: handle is live until Drop; id_c borrows extension_id.
            let status = unsafe { solene_bridge_extension_remove(handle, request_id.get(), id_c) };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionSetPrivateAllowed {
            request_id,
            extension_id,
            allowed,
        } => {
            let id_c = solene_str_from_str(Some(extension_id.as_str()));
            // SAFETY: handle is live until Drop; id_c borrows extension_id.
            let status = unsafe {
                solene_bridge_extension_set_private_allowed(
                    handle,
                    request_id.get(),
                    id_c,
                    i32::from(allowed),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionSetPinned {
            request_id,
            extension_id,
            pinned,
        } => {
            let id_c = solene_str_from_str(Some(extension_id.as_str()));
            // SAFETY: handle is live until Drop; id_c borrows extension_id.
            let status = unsafe {
                solene_bridge_extension_set_pinned(
                    handle,
                    request_id.get(),
                    id_c,
                    i32::from(pinned),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionSetAllowUnsigned {
            request_id,
            enabled,
        } => {
            // SAFETY: handle is live until Drop; values are plain.
            let status = unsafe {
                solene_bridge_extension_set_allow_unsigned(
                    handle,
                    request_id.get(),
                    i32::from(enabled),
                )
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionClickAction {
            request_id,
            view_id,
            extension_id,
        } => {
            let id_c = solene_str_from_str(Some(extension_id.as_str()));
            // SAFETY: handle is live until Drop; id_c borrows extension_id.
            let status = unsafe {
                solene_bridge_extension_click_action(handle, request_id.get(), view_id.get(), id_c)
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ExtensionOpenOptions {
            request_id,
            view_id,
            extension_id,
        } => {
            let id_c = solene_str_from_str(Some(extension_id.as_str()));
            // SAFETY: handle is live until Drop; id_c borrows extension_id.
            let status = unsafe {
                solene_bridge_extension_open_options(handle, request_id.get(), view_id.get(), id_c)
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ExtensionToggleSidebar {
            request_id,
            view_id,
            extension_id,
        } => {
            let id_c = solene_str_from_str(Some(extension_id.as_str()));
            // SAFETY: handle is live until Drop; id_c borrows extension_id.
            let status = unsafe {
                solene_bridge_extension_toggle_sidebar(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    id_c,
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ExtensionDispatchShortcut {
            request_id,
            view_id,
            shortcut,
        } => {
            let shortcut_c = solene_str_from_str(Some(shortcut.as_str()));
            // SAFETY: handle is live until Drop; shortcut_c borrows shortcut.
            let status = unsafe {
                solene_bridge_extension_dispatch_shortcut(
                    handle,
                    request_id.get(),
                    view_id.get(),
                    shortcut_c,
                )
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ExtensionReserveShortcuts {
            request_id,
            shortcuts_json,
        } => {
            let json_c = solene_str_from_str(Some(shortcuts_json.as_str()));
            // SAFETY: handle is live until Drop; json_c borrows shortcuts_json.
            let status = unsafe {
                solene_bridge_extension_reserve_shortcuts(handle, request_id.get(), json_c)
            };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionClosePopup {
            request_id,
            view_id,
        } => {
            // SAFETY: handle is live until Drop; values are plain.
            let status = unsafe {
                solene_bridge_extension_close_popup(handle, request_id.get(), view_id.get())
            };
            check_sync(status, view_id.get(), request_id.get())
        }
        EngineCommand::ExtensionWindowReport { request_id, json } => {
            let json_c = solene_str_from_str(Some(json.as_str()));
            // SAFETY: handle is live until Drop; json_c borrows json.
            let status =
                unsafe { solene_bridge_extension_window_report(handle, request_id.get(), json_c) };
            check_sync(status, 0, request_id.get())
        }
        EngineCommand::ExtensionWindowRequestDone {
            request_id,
            window_request_id,
            error,
            window_key,
            has_window_key,
        } => {
            let error_c = solene_str_from_str(Some(error.as_str()));
            // SAFETY: handle is live until Drop; error_c borrows error.
            let status = unsafe {
                solene_bridge_extension_window_request_done(
                    handle,
                    request_id.get(),
                    window_request_id,
                    error_c,
                    window_key,
                    i32::from(has_window_key),
                )
            };
            check_sync(status, 0, request_id.get())
        }
    }
}
