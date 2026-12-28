//! Translation of engine commands into bridge C ABI calls.
#![allow(dead_code)]
use super::ffi::*;
use crate::{EngineCommand, EngineError, TextInputEvent};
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
    }
}
