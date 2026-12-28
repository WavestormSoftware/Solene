//! C ABI types, constants and small conversion helpers for the bridge.
#![allow(dead_code)]
use crate::{
    CursorShape, DialogKind, EngineError, InputMode, MouseButton, MouseEventType, PixelFormat,
    PointerType, ScrollGesturePhase, WheelPrecision,
};
use solene_core::{RequestId, ViewId};
use std::ffi::{c_char, c_void};
use std::ptr;

pub(super) const BRIDGE_API_VERSION: u32 = 8;

pub(super) const SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE: u32 = 1;

pub(super) const SOLENE_STATUS_OK: i32 = 0;
pub(super) const SOLENE_STATUS_NOT_RUNNING: i32 = 1;
pub(super) const SOLENE_STATUS_CLOSED: i32 = 2;
pub(super) const SOLENE_STATUS_INVALID_VIEW: i32 = 3;
pub(super) const SOLENE_STATUS_INVALID_REQUEST: i32 = 4;
pub(super) const SOLENE_STATUS_UNSUPPORTED: i32 = 5;
pub(super) const SOLENE_STATUS_BACKEND_ERROR: i32 = 6;

pub(super) const SOLENE_EVENT_REPLY: i32 = 1;
pub(super) const SOLENE_EVENT_LOAD_STARTED: i32 = 2;
pub(super) const SOLENE_EVENT_URL_CHANGED: i32 = 3;
pub(super) const SOLENE_EVENT_TITLE_CHANGED: i32 = 4;
pub(super) const SOLENE_EVENT_HISTORY_CHANGED: i32 = 5;
pub(super) const SOLENE_EVENT_LOAD_PROGRESS: i32 = 6;
pub(super) const SOLENE_EVENT_LOAD_FINISHED: i32 = 7;
pub(super) const SOLENE_EVENT_LOAD_FAILED: i32 = 8;
pub(super) const SOLENE_EVENT_FRAME_READY: i32 = 9;
pub(super) const SOLENE_EVENT_CRASHED: i32 = 10;
pub(super) const SOLENE_EVENT_POPUP_REQUESTED: i32 = 11;
pub(super) const SOLENE_EVENT_VIEW_CLOSED: i32 = 12;
pub(super) const SOLENE_EVENT_CURSOR_CHANGED: i32 = 13;
pub(super) const SOLENE_EVENT_INPUT_METHOD_STATE: i32 = 14;
pub(super) const SOLENE_EVENT_CLIPBOARD_CHANGED: i32 = 15;
pub(super) const SOLENE_EVENT_DIALOG_REQUESTED: i32 = 16;
pub(super) const SOLENE_EVENT_SHUTDOWN_REQUESTED: i32 = 17;
pub(super) const SOLENE_EVENT_CLIPBOARD_READ_REQUESTED: i32 = 18;
pub(super) const SOLENE_EVENT_FIND_IN_PAGE: i32 = 19;
pub(super) const SOLENE_EVENT_ZOOM_CHANGED: i32 = 20;
pub(super) const SOLENE_EVENT_CONTEXT_MENU_REQUESTED: i32 = 21;
pub(super) const SOLENE_EVENT_PERMISSION_REQUESTED: i32 = 22;
pub(super) const SOLENE_EVENT_PERMISSION_CANCELLED: i32 = 23;
pub(super) const SOLENE_EVENT_AUTH_REQUESTED: i32 = 24;
pub(super) const SOLENE_EVENT_AUTH_CANCELLED: i32 = 25;
pub(super) const SOLENE_EVENT_FILE_PICKER_REQUESTED: i32 = 26;
pub(super) const SOLENE_EVENT_DOWNLOAD_PATH_REQUESTED: i32 = 27;
pub(super) const SOLENE_EVENT_DOWNLOAD_CHANGED: i32 = 28;
pub(super) const SOLENE_EVENT_HISTORY_LIST: i32 = 29;
pub(super) const SOLENE_EVENT_AUTOCOMPLETE_RESULTS: i32 = 30;
pub(super) const SOLENE_EVENT_EXTENSIONS_CHANGED: i32 = 31;
pub(super) const SOLENE_EVENT_EXTENSIONS_STATE: i32 = 32;
pub(super) const SOLENE_EVENT_EXTENSION_INSTALL_PROMPT: i32 = 33;
pub(super) const SOLENE_EVENT_EXTENSION_PERMISSION_PROMPT: i32 = 34;
pub(super) const SOLENE_EVENT_EXTENSION_PERMISSION_CLOSED: i32 = 35;
pub(super) const SOLENE_EVENT_EXTENSION_NOTICE: i32 = 36;
pub(super) const SOLENE_EVENT_EXTENSION_WINDOW_REQUEST: i32 = 37;

pub(super) const SOLENE_FRAME_KIND_CPU: i32 = 1;
pub(super) const SOLENE_FRAME_KIND_DMABUF: i32 = 2;
pub(super) const SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED: i32 = 1;
pub(super) const SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED: i32 = 2;
pub(super) const SOLENE_PIXEL_FORMAT_BGRX8888: i32 = 3;
pub(super) const SOLENE_PIXEL_FORMAT_RGBX8888: i32 = 4;

#[repr(C)]
pub(super) struct SoleneBridge {
    pub(super) _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneStr {
    pub(super) data: *const c_char,
    pub(super) len: usize,
}

pub(super) const SOLENE_BRIDGE_MODE_NORMAL: i32 = 0;
pub(super) const SOLENE_BRIDGE_MODE_SMOKE_TEST: i32 = 1;

#[repr(C)]
pub(super) struct SoleneBridgeOptions {
    pub(super) api_version: u32,
    pub(super) flags: u32,
    pub(super) sdk_directory: SoleneStr,
    pub(super) profile_directory: SoleneStr,
    pub(super) mode: i32,
    pub(super) reserved: i32,
    pub(super) presentation_gpu_enabled: u32,
    pub(super) presentation_render_node_major: u32,
    pub(super) presentation_render_node_minor: u32,
    pub(super) presentation_modifier_count: u32,
    pub(super) presentation_modifiers: *const u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneReplyEvent {
    pub(super) request_id: u64,
    pub(super) view_id: u64,
    pub(super) created_view_id: u64,
    pub(super) status: i32,
    pub(super) reserved: i32,
    pub(super) message: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneViewUrlEvent {
    pub(super) view_id: u64,
    pub(super) url: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneViewTitleEvent {
    pub(super) view_id: u64,
    pub(super) title: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneHistoryChangedEvent {
    pub(super) view_id: u64,
    pub(super) can_go_back: i32,
    pub(super) can_go_forward: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneLoadProgressEvent {
    pub(super) view_id: u64,
    pub(super) progress: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneLoadFailedEvent {
    pub(super) view_id: u64,
    pub(super) url: SoleneStr,
    pub(super) message: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneCpuFrame {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) stride: u32,
    pub(super) pixel_format: i32,
    pub(super) pixels: *const u8,
    pub(super) pixels_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneDmabufPlane {
    pub(super) object_index: u32,
    pub(super) offset: u32,
    pub(super) pitch: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneDmabufFrame {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) drm_format: u32,
    pub(super) object_count: u32,
    pub(super) modifier: u64,
    pub(super) object_fds: *const i32,
    pub(super) planes: *const SoleneDmabufPlane,
    pub(super) plane_count: u32,
    pub(super) reserved: u32,
    pub(super) painted_width: u32,
    pub(super) painted_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) union SoleneFrameData {
    pub(super) cpu: SoleneCpuFrame,
    pub(super) dmabuf: SoleneDmabufFrame,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneFrameReadyEvent {
    pub(super) view_id: u64,
    pub(super) frame_id: u64,
    pub(super) frame_kind: i32,
    pub(super) reserved: i32,
    pub(super) frame: SoleneFrameData,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneCrashedEvent {
    pub(super) view_id: u64,
    pub(super) reason: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SolenePopupRequestedEvent {
    pub(super) popup_id: u64,
    pub(super) opener: u64,
    pub(super) url: SoleneStr,
    pub(super) activate: i32,
    pub(super) is_popup: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneViewClosedEvent {
    pub(super) view_id: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneCursorChangedEvent {
    pub(super) view_id: u64,
    pub(super) cursor: i32,
    pub(super) reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneInputMethodStateEvent {
    pub(super) view_id: u64,
    pub(super) enabled: i32,
    pub(super) sensitive: i32,
    pub(super) cursor_position: i32,
    pub(super) anchor_position: i32,
    pub(super) text_before_cursor: SoleneStr,
    pub(super) text_after_cursor: SoleneStr,
    pub(super) has_caret_rect: i32,
    pub(super) caret_x: f32,
    pub(super) caret_y: f32,
    pub(super) caret_width: f32,
    pub(super) caret_height: f32,
    pub(super) input_mode: i32,
    pub(super) reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneClipboardChangedEvent {
    pub(super) view_id: u64,
    pub(super) text: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneClipboardReadRequestedEvent {
    pub(super) read_id: u64,
    pub(super) view_id: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneDialogRequestedEvent {
    pub(super) dialog_id: u64,
    pub(super) view_id: u64,
    pub(super) dialog_type: i32,
    pub(super) reserved: i32,
    pub(super) message: SoleneStr,
    pub(super) default_text: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneMouseEvent {
    pub(super) view_id: u64,
    pub(super) event_type: i32,
    pub(super) button: i32,
    pub(super) buttons: u32,
    pub(super) modifiers: u32,
    pub(super) click_count: i32,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) wheel_delta_x: f32,
    pub(super) wheel_delta_y: f32,
    pub(super) wheel_precision: i32,
    pub(super) scroll_phase: i32,
    pub(super) pointer_type: i32,
    pub(super) reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneKeyEvent {
    pub(super) view_id: u64,
    pub(super) event_type: i32,
    pub(super) modifiers: u32,
    pub(super) key_code: u32,
    pub(super) physical_key: u32,
    pub(super) unmodified_key: u32,
    pub(super) code_point: u32,
    pub(super) repeat: i32,
    pub(super) should_insert_text: i32,
    pub(super) reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneTextInputEvent {
    pub(super) view_id: u64,
    pub(super) event_type: i32,
    pub(super) replacement_start: i32,
    pub(super) replacement_length: i32,
    pub(super) reserved: i32,
    pub(super) text: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneFindInPageEvent {
    pub(super) view_id: u64,
    pub(super) current_match: u32,
    pub(super) has_total: i32,
    pub(super) total_matches: u32,
    pub(super) reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneZoomChangedEvent {
    pub(super) view_id: u64,
    pub(super) zoom: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneContextMenuRequestedEvent {
    pub(super) view_id: u64,
    pub(super) kind: i32,
    pub(super) is_editable: i32,
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) image_can_be_copied: i32,
    pub(super) has_media: i32,
    pub(super) link_url: SoleneStr,
    pub(super) page_url: SoleneStr,
    pub(super) selected_text: SoleneStr,
    pub(super) image_mime_type: SoleneStr,
    pub(super) extension_menus_json: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SolenePermissionRequestedEvent {
    pub(super) permission_id: u64,
    pub(super) view_id: u64,
    pub(super) permission: i32,
    pub(super) kind: i32,
    pub(super) is_file: i32,
    pub(super) show_os_hint: i32,
    pub(super) origin: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SolenePermissionCancelledEvent {
    pub(super) permission_id: u64,
    pub(super) view_id: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneAuthRequestedEvent {
    pub(super) auth_id: u64,
    pub(super) view_id: u64,
    pub(super) navigates_top_level: i32,
    pub(super) reserved: i32,
    pub(super) url: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneAuthCancelledEvent {
    pub(super) auth_id: u64,
    pub(super) view_id: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneFilePickerRequestedEvent {
    pub(super) picker_id: u64,
    pub(super) view_id: u64,
    pub(super) allow_multiple: i32,
    pub(super) reserved: i32,
    pub(super) accepted_types: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneDownloadPathRequestedEvent {
    pub(super) path_id: u64,
    pub(super) suggested_path: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneDownloadEvent {
    pub(super) download_id: u64,
    pub(super) change: i32,
    pub(super) status: i32,
    pub(super) is_private: i32,
    pub(super) can_resume: i32,
    pub(super) can_retry: i32,
    pub(super) waiting_to_retry: i32,
    pub(super) downloaded_size: u64,
    pub(super) total_size: u64,
    pub(super) url: SoleneStr,
    pub(super) destination: SoleneStr,
    pub(super) error: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneHistoryEntry {
    pub(super) url: SoleneStr,
    pub(super) title: SoleneStr,
    pub(super) visit_count: i64,
    pub(super) last_visited_unix: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneHistoryListEvent {
    pub(super) request_id: u64,
    pub(super) entry_count: u32,
    pub(super) reserved: u32,
    pub(super) entries: *const SoleneHistoryEntry,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneAutocompleteEntry {
    pub(super) url: SoleneStr,
    pub(super) title: SoleneStr,
    pub(super) subtitle: SoleneStr,
    pub(super) source: i32,
    pub(super) reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneAutocompleteResultsEvent {
    pub(super) request_id: u64,
    pub(super) entry_count: u32,
    pub(super) reserved: u32,
    pub(super) entries: *const SoleneAutocompleteEntry,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneExtensionsChangedEvent {
    pub(super) change: u32,
    pub(super) reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneExtensionsStateEvent {
    pub(super) request_id: u64,
    pub(super) json: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneExtensionPromptEvent {
    pub(super) prompt_id: u64,
    pub(super) json: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneExtensionPermissionClosedEvent {
    pub(super) prompt_id: u64,
    pub(super) reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneExtensionNoticeEvent {
    pub(super) title: SoleneStr,
    pub(super) text: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneExtensionWindowRequestEvent {
    pub(super) request_id: u64,
    pub(super) json: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) union SoleneEventData {
    pub(super) reply: SoleneReplyEvent,
    pub(super) load_started: SoleneViewUrlEvent,
    pub(super) url_changed: SoleneViewUrlEvent,
    pub(super) title_changed: SoleneViewTitleEvent,
    pub(super) history_changed: SoleneHistoryChangedEvent,
    pub(super) load_progress: SoleneLoadProgressEvent,
    pub(super) load_finished: SoleneViewUrlEvent,
    pub(super) load_failed: SoleneLoadFailedEvent,
    pub(super) frame_ready: SoleneFrameReadyEvent,
    pub(super) crashed: SoleneCrashedEvent,
    pub(super) popup_requested: SolenePopupRequestedEvent,
    pub(super) view_closed: SoleneViewClosedEvent,
    pub(super) cursor_changed: SoleneCursorChangedEvent,
    pub(super) input_method_state: SoleneInputMethodStateEvent,
    pub(super) clipboard_changed: SoleneClipboardChangedEvent,
    pub(super) dialog_requested: SoleneDialogRequestedEvent,
    pub(super) clipboard_read_requested: SoleneClipboardReadRequestedEvent,
    pub(super) find_in_page: SoleneFindInPageEvent,
    pub(super) zoom_changed: SoleneZoomChangedEvent,
    pub(super) context_menu_requested: SoleneContextMenuRequestedEvent,
    pub(super) permission_requested: SolenePermissionRequestedEvent,
    pub(super) permission_cancelled: SolenePermissionCancelledEvent,
    pub(super) auth_requested: SoleneAuthRequestedEvent,
    pub(super) auth_cancelled: SoleneAuthCancelledEvent,
    pub(super) file_picker_requested: SoleneFilePickerRequestedEvent,
    pub(super) download_path_requested: SoleneDownloadPathRequestedEvent,
    pub(super) download_changed: SoleneDownloadEvent,
    pub(super) history_list: SoleneHistoryListEvent,
    pub(super) autocomplete_results: SoleneAutocompleteResultsEvent,
    pub(super) extensions_changed: SoleneExtensionsChangedEvent,
    pub(super) extensions_state: SoleneExtensionsStateEvent,
    pub(super) extension_install_prompt: SoleneExtensionPromptEvent,
    pub(super) extension_permission_prompt: SoleneExtensionPromptEvent,
    pub(super) extension_permission_closed: SoleneExtensionPermissionClosedEvent,
    pub(super) extension_notice: SoleneExtensionNoticeEvent,
    pub(super) extension_window_request: SoleneExtensionWindowRequestEvent,
}

#[repr(C)]
pub(super) struct SoleneEvent {
    pub(super) event_type: i32,
    pub(super) data: SoleneEventData,
}

pub(super) type SoleneEventCallback = Option<unsafe extern "C" fn(*mut c_void, *const SoleneEvent)>;

// SAFETY: These declarations mirror bridge/include/solene_bridge.h (API v5) exactly in names,
// calling convention, and types. Every call site in this module upholds the header's pointer,
// lifetime, and handle-ownership rules. `bridge_event_callback` catches unwinding panics so
// no panic crosses the C ABI boundary.
unsafe extern "C" {
    pub(super) fn solene_bridge_api_version() -> u32;
    pub(super) fn solene_bridge_version() -> *const c_char;
    pub(super) fn solene_bridge_create(
        options: *const SoleneBridgeOptions,
        callback: SoleneEventCallback,
        user_data: *mut c_void,
        out_bridge: *mut *mut SoleneBridge,
    ) -> i32;
    pub(super) fn solene_bridge_destroy(bridge: *mut SoleneBridge);
    pub(super) fn solene_bridge_shutdown(bridge: *mut SoleneBridge) -> i32;
    pub(super) fn solene_bridge_create_view(
        bridge: *mut SoleneBridge,
        request_id: u64,
        url: SoleneStr,
        viewport_width: u32,
        viewport_height: u32,
        scale: f32,
        is_private: i32,
        opener: u64,
    ) -> i32;
    pub(super) fn solene_bridge_close_view(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_navigate(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        url: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_reload(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_stop(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_go_back(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_go_forward(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_resize(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        viewport_width: u32,
        viewport_height: u32,
        scale: f32,
    ) -> i32;
    pub(super) fn solene_bridge_release_frame(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        frame_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_release_frame_silent(
        bridge: *mut SoleneBridge,
        view_id: u64,
        frame_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_answer_popup(
        bridge: *mut SoleneBridge,
        request_id: u64,
        popup_id: u64,
        accept: i32,
    ) -> i32;
    pub(super) fn solene_bridge_send_mouse_event(
        bridge: *mut SoleneBridge,
        request_id: u64,
        event: *const SoleneMouseEvent,
    ) -> i32;
    pub(super) fn solene_bridge_send_key_event(
        bridge: *mut SoleneBridge,
        request_id: u64,
        event: *const SoleneKeyEvent,
    ) -> i32;
    pub(super) fn solene_bridge_send_text_input(
        bridge: *mut SoleneBridge,
        request_id: u64,
        event: *const SoleneTextInputEvent,
    ) -> i32;
    pub(super) fn solene_bridge_set_view_focus(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        focused: i32,
    ) -> i32;
    pub(super) fn solene_bridge_set_view_visible(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        visible: i32,
    ) -> i32;
    pub(super) fn solene_bridge_set_clipboard_text(
        bridge: *mut SoleneBridge,
        request_id: u64,
        text: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_copy_selection(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_cut_selection(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_paste_from_clipboard(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_answer_dialog(
        bridge: *mut SoleneBridge,
        request_id: u64,
        dialog_id: u64,
        accept: i32,
        text: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_answer_clipboard_read(
        bridge: *mut SoleneBridge,
        request_id: u64,
        read_id: u64,
        accept: i32,
    ) -> i32;
    pub(super) fn solene_bridge_find_in_page(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        query: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_find_next_match(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_find_previous_match(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_find_end(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_zoom_in(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_zoom_out(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_zoom_reset(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_context_menu_action(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        action: i32,
    ) -> i32;
    pub(super) fn solene_bridge_extension_context_menu_click(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        item_id: u64,
        modifiers: u32,
    ) -> i32;
    pub(super) fn solene_bridge_download_url(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        url: SoleneStr,
        prompt_for_path: i32,
    ) -> i32;
    pub(super) fn solene_bridge_answer_permission(
        bridge: *mut SoleneBridge,
        request_id: u64,
        permission_id: u64,
        outcome: i32,
    ) -> i32;
    pub(super) fn solene_bridge_answer_authentication(
        bridge: *mut SoleneBridge,
        request_id: u64,
        auth_id: u64,
        accept: i32,
        username: SoleneStr,
        password: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_answer_file_picker(
        bridge: *mut SoleneBridge,
        request_id: u64,
        picker_id: u64,
        paths: *const SoleneStr,
        path_count: u32,
    ) -> i32;
    pub(super) fn solene_bridge_answer_download_path(
        bridge: *mut SoleneBridge,
        request_id: u64,
        path_id: u64,
        accept: i32,
        path: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_download_action(
        bridge: *mut SoleneBridge,
        request_id: u64,
        download_id: u64,
        action: i32,
    ) -> i32;
    pub(super) fn solene_bridge_sync_downloads(bridge: *mut SoleneBridge, request_id: u64) -> i32;
    pub(super) fn solene_bridge_history_list(
        bridge: *mut SoleneBridge,
        request_id: u64,
        query: SoleneStr,
        offset: u32,
        limit: u32,
    ) -> i32;
    pub(super) fn solene_bridge_history_remove(
        bridge: *mut SoleneBridge,
        request_id: u64,
        url: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_configure_search(
        bridge: *mut SoleneBridge,
        request_id: u64,
        engine_name: SoleneStr,
        suggestions_enabled: i32,
    ) -> i32;
    pub(super) fn solene_bridge_autocomplete_query(
        bridge: *mut SoleneBridge,
        request_id: u64,
        query: SoleneStr,
        limit: u32,
    ) -> i32;
    pub(super) fn solene_bridge_configure_presentation_gpu(
        bridge: *mut SoleneBridge,
        request_id: u64,
        render_node_major: u32,
        render_node_minor: u32,
        modifiers: *const u64,
        modifier_count: u32,
        enable: i32,
    ) -> i32;
    pub(super) fn solene_bridge_set_view_cpu_frames(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        use_cpu: i32,
    ) -> i32;

    pub(super) fn solene_bridge_extensions_list(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_extension_install(
        bridge: *mut SoleneBridge,
        request_id: u64,
        path: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_answer_extension_install(
        bridge: *mut SoleneBridge,
        request_id: u64,
        prompt_id: u64,
        accept: i32,
    ) -> i32;
    pub(super) fn solene_bridge_answer_extension_permission(
        bridge: *mut SoleneBridge,
        request_id: u64,
        prompt_id: u64,
        accept: i32,
    ) -> i32;
    pub(super) fn solene_bridge_extension_set_enabled(
        bridge: *mut SoleneBridge,
        request_id: u64,
        extension_id: SoleneStr,
        enabled: i32,
    ) -> i32;
    pub(super) fn solene_bridge_extension_remove(
        bridge: *mut SoleneBridge,
        request_id: u64,
        extension_id: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_extension_set_private_allowed(
        bridge: *mut SoleneBridge,
        request_id: u64,
        extension_id: SoleneStr,
        allowed: i32,
    ) -> i32;
    pub(super) fn solene_bridge_extension_set_pinned(
        bridge: *mut SoleneBridge,
        request_id: u64,
        extension_id: SoleneStr,
        pinned: i32,
    ) -> i32;
    pub(super) fn solene_bridge_extension_set_allow_unsigned(
        bridge: *mut SoleneBridge,
        request_id: u64,
        enabled: i32,
    ) -> i32;
    pub(super) fn solene_bridge_extension_click_action(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        extension_id: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_extension_open_options(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        extension_id: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_extension_toggle_sidebar(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        extension_id: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_extension_dispatch_shortcut(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        shortcut: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_extension_reserve_shortcuts(
        bridge: *mut SoleneBridge,
        request_id: u64,
        shortcuts_json: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_extension_close_popup(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_extension_window_report(
        bridge: *mut SoleneBridge,
        request_id: u64,
        report_json: SoleneStr,
    ) -> i32;
    pub(super) fn solene_bridge_extension_window_request_done(
        bridge: *mut SoleneBridge,
        request_id: u64,
        window_request_id: u64,
        error: SoleneStr,
        window_key: u64,
        has_window_key: i32,
    ) -> i32;
}

/// Copy a bridge string.
///
/// # Safety
/// `value.data` must be null with `value.len == 0`, or point to `value.len`
/// initialized bytes valid for reads for the duration of this call.
pub(super) unsafe fn copy_solene_str(value: SoleneStr) -> String {
    if value.data.is_null() || value.len == 0 {
        return String::new();
    }
    if value.len > isize::MAX as usize {
        return String::new();
    }
    // SAFETY: The caller guarantees `data` points to `len` initialized bytes
    // valid for the duration of this call.
    let bytes = unsafe { std::slice::from_raw_parts(value.data.cast::<u8>(), value.len) };
    String::from_utf8_lossy(bytes).into_owned()
}

pub(super) fn format_from_c(value: i32) -> Option<PixelFormat> {
    match value {
        SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED => Some(PixelFormat::Bgra8888Premultiplied),
        SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED => Some(PixelFormat::Rgba8888Premultiplied),
        SOLENE_PIXEL_FORMAT_BGRX8888 => Some(PixelFormat::Bgrx8888),
        SOLENE_PIXEL_FORMAT_RGBX8888 => Some(PixelFormat::Rgbx8888),
        _ => None,
    }
}

pub(super) fn cursor_from_c(value: i32) -> CursorShape {
    match value {
        0 => CursorShape::None,
        1 => CursorShape::Hidden,
        2 => CursorShape::Arrow,
        3 => CursorShape::Crosshair,
        4 => CursorShape::IBeam,
        5 => CursorShape::ResizeHorizontal,
        6 => CursorShape::ResizeVertical,
        7 => CursorShape::ResizeDiagonalTlbr,
        8 => CursorShape::ResizeDiagonalBltr,
        9 => CursorShape::ResizeColumn,
        10 => CursorShape::ResizeRow,
        11 => CursorShape::Hand,
        12 => CursorShape::Help,
        13 => CursorShape::OpenHand,
        14 => CursorShape::Drag,
        15 => CursorShape::DragCopy,
        16 => CursorShape::DragLink,
        17 => CursorShape::Move,
        18 => CursorShape::Wait,
        19 => CursorShape::Progress,
        20 => CursorShape::Disallowed,
        21 => CursorShape::Eyedropper,
        22 => CursorShape::ZoomIn,
        23 => CursorShape::ZoomOut,
        _ => CursorShape::Arrow,
    }
}

pub(super) fn input_mode_from_c(value: i32) -> InputMode {
    match value {
        0 => InputMode::None,
        2 => InputMode::Telephone,
        3 => InputMode::Url,
        4 => InputMode::Email,
        5 => InputMode::Numeric,
        6 => InputMode::Decimal,
        7 => InputMode::Search,
        _ => InputMode::Text,
    }
}

pub(super) fn dialog_kind_from_c(value: i32) -> Option<DialogKind> {
    match value {
        1 => Some(DialogKind::Alert),
        2 => Some(DialogKind::Confirm),
        3 => Some(DialogKind::Prompt),
        _ => None,
    }
}

pub(super) fn mouse_event_type_from_rust(value: MouseEventType) -> i32 {
    match value {
        MouseEventType::Move => 1,
        MouseEventType::Down => 2,
        MouseEventType::Up => 3,
        MouseEventType::Leave => 4,
        MouseEventType::Cancel => 5,
        MouseEventType::Wheel => 6,
    }
}

pub(super) fn mouse_button_to_c(value: MouseButton) -> i32 {
    match value {
        MouseButton::None => 0,
        MouseButton::Primary => 1,
        MouseButton::Middle => 2,
        MouseButton::Secondary => 4,
        MouseButton::Backward => 8,
        MouseButton::Forward => 16,
    }
}

pub(super) fn wheel_precision_to_c(value: WheelPrecision) -> i32 {
    match value {
        WheelPrecision::Discrete => 0,
        WheelPrecision::Precise => 1,
    }
}

pub(super) fn scroll_phase_to_c(value: ScrollGesturePhase) -> i32 {
    match value {
        ScrollGesturePhase::None => 0,
        ScrollGesturePhase::Ongoing => 1,
        ScrollGesturePhase::Momentum => 2,
        ScrollGesturePhase::Ended => 3,
    }
}

pub(super) fn pointer_type_to_c(value: PointerType) -> i32 {
    match value {
        PointerType::Mouse => 0,
        PointerType::Pen => 1,
        PointerType::Touch => 2,
    }
}

pub(super) fn error_from_status(
    status: i32,
    view_id: u64,
    request_id: u64,
    message: String,
) -> EngineError {
    match status {
        SOLENE_STATUS_NOT_RUNNING => EngineError::NotRunning,
        SOLENE_STATUS_CLOSED => EngineError::Closed,
        SOLENE_STATUS_INVALID_VIEW => EngineError::InvalidView(ViewId::new(view_id)),
        SOLENE_STATUS_INVALID_REQUEST => EngineError::InvalidRequest(RequestId::new(request_id)),
        SOLENE_STATUS_UNSUPPORTED => {
            if message.is_empty() {
                EngineError::Unsupported("bridge command is unsupported".to_string())
            } else {
                EngineError::Unsupported(message)
            }
        }
        SOLENE_STATUS_BACKEND_ERROR => {
            if message.is_empty() {
                EngineError::Backend("bridge command failed".to_string())
            } else {
                EngineError::Backend(message)
            }
        }
        other => EngineError::Backend(format!("bridge returned unknown status {other}")),
    }
}

/// Convert the status of a synchronous bridge call into an [`EngineError`].
pub(super) fn check_sync(status: i32, view_id: u64, request_id: u64) -> Result<(), EngineError> {
    if status == SOLENE_STATUS_OK {
        Ok(())
    } else {
        Err(error_from_status(
            status,
            view_id,
            request_id,
            String::new(),
        ))
    }
}

pub(super) fn solene_str_from_str(value: Option<&str>) -> SoleneStr {
    match value {
        Some(value) if !value.is_empty() => SoleneStr {
            data: value.as_ptr().cast::<c_char>(),
            len: value.len(),
        },
        _ => SoleneStr {
            data: ptr::null(),
            len: 0,
        },
    }
}
