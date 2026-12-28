//! Real LibWebView bridge engine implementation.
//!
//! This module talks to `libsolene_bridge.so` through the pure C ABI in
//! `bridge/include/solene_bridge.h`. All `unsafe` in the crate lives here:
//! the FFI declarations, the event callback, and the handle lifetime.

use crate::{
    BufferRecycler, CpuFrame, CursorShape, DialogKind, Engine, EngineCapabilities, EngineCommand,
    EngineError, EngineEvent, EngineReply, FrameData, InputMethodState, InputMode, MouseButton,
    MouseEventType, PixelFormat, PointerType, ScrollGesturePhase, TextInputEvent, WakeCallback,
    WheelPrecision,
};
use solene_core::{FrameId, RequestId, ViewId};
use std::collections::VecDeque;
use std::ffi::{c_char, c_void};
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

const BRIDGE_API_VERSION: u32 = 2;

const SOLENE_STATUS_OK: i32 = 0;
const SOLENE_STATUS_NOT_RUNNING: i32 = 1;
const SOLENE_STATUS_CLOSED: i32 = 2;
const SOLENE_STATUS_INVALID_VIEW: i32 = 3;
const SOLENE_STATUS_INVALID_REQUEST: i32 = 4;
const SOLENE_STATUS_UNSUPPORTED: i32 = 5;
const SOLENE_STATUS_BACKEND_ERROR: i32 = 6;

const SOLENE_EVENT_REPLY: i32 = 1;
const SOLENE_EVENT_LOAD_STARTED: i32 = 2;
const SOLENE_EVENT_URL_CHANGED: i32 = 3;
const SOLENE_EVENT_TITLE_CHANGED: i32 = 4;
const SOLENE_EVENT_HISTORY_CHANGED: i32 = 5;
const SOLENE_EVENT_LOAD_PROGRESS: i32 = 6;
const SOLENE_EVENT_LOAD_FINISHED: i32 = 7;
const SOLENE_EVENT_LOAD_FAILED: i32 = 8;
const SOLENE_EVENT_FRAME_READY: i32 = 9;
const SOLENE_EVENT_CRASHED: i32 = 10;
const SOLENE_EVENT_POPUP_REQUESTED: i32 = 11;
const SOLENE_EVENT_VIEW_CLOSED: i32 = 12;
const SOLENE_EVENT_CURSOR_CHANGED: i32 = 13;
const SOLENE_EVENT_INPUT_METHOD_STATE: i32 = 14;
const SOLENE_EVENT_CLIPBOARD_CHANGED: i32 = 15;
const SOLENE_EVENT_DIALOG_REQUESTED: i32 = 16;
const SOLENE_EVENT_SHUTDOWN_REQUESTED: i32 = 17;

const SOLENE_FRAME_KIND_CPU: i32 = 1;
const SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED: i32 = 1;
const SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED: i32 = 2;
const SOLENE_PIXEL_FORMAT_BGRX8888: i32 = 3;
const SOLENE_PIXEL_FORMAT_RGBX8888: i32 = 4;

#[repr(C)]
struct SoleneBridge {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneStr {
    data: *const c_char,
    len: usize,
}

const SOLENE_BRIDGE_MODE_NORMAL: i32 = 0;
const SOLENE_BRIDGE_MODE_SMOKE_TEST: i32 = 1;

#[repr(C)]
struct SoleneBridgeOptions {
    api_version: u32,
    flags: u32,
    sdk_directory: SoleneStr,
    profile_directory: SoleneStr,
    mode: i32,
    reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneReplyEvent {
    request_id: u64,
    view_id: u64,
    created_view_id: u64,
    status: i32,
    reserved: i32,
    message: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneViewUrlEvent {
    view_id: u64,
    url: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneViewTitleEvent {
    view_id: u64,
    title: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneHistoryChangedEvent {
    view_id: u64,
    can_go_back: i32,
    can_go_forward: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneLoadProgressEvent {
    view_id: u64,
    progress: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneLoadFailedEvent {
    view_id: u64,
    url: SoleneStr,
    message: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneCpuFrame {
    width: u32,
    height: u32,
    stride: u32,
    pixel_format: i32,
    pixels: *const u8,
    pixels_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneDmabufPlane {
    object_index: u32,
    offset: u32,
    pitch: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneDmabufFrame {
    width: u32,
    height: u32,
    drm_format: u32,
    object_count: u32,
    modifier: u64,
    object_fds: *const i32,
    planes: *const SoleneDmabufPlane,
    plane_count: u32,
    reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
union SoleneFrameData {
    cpu: SoleneCpuFrame,
    dmabuf: SoleneDmabufFrame,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneFrameReadyEvent {
    view_id: u64,
    frame_id: u64,
    frame_kind: i32,
    reserved: i32,
    frame: SoleneFrameData,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneCrashedEvent {
    view_id: u64,
    reason: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SolenePopupRequestedEvent {
    popup_id: u64,
    opener: u64,
    url: SoleneStr,
    activate: i32,
    is_popup: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneViewClosedEvent {
    view_id: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneCursorChangedEvent {
    view_id: u64,
    cursor: i32,
    reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneInputMethodStateEvent {
    view_id: u64,
    enabled: i32,
    sensitive: i32,
    cursor_position: i32,
    anchor_position: i32,
    text_before_cursor: SoleneStr,
    text_after_cursor: SoleneStr,
    has_caret_rect: i32,
    caret_x: f32,
    caret_y: f32,
    caret_width: f32,
    caret_height: f32,
    input_mode: i32,
    reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneClipboardChangedEvent {
    view_id: u64,
    text: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneDialogRequestedEvent {
    dialog_id: u64,
    view_id: u64,
    dialog_type: i32,
    reserved: i32,
    message: SoleneStr,
    default_text: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneMouseEvent {
    view_id: u64,
    event_type: i32,
    button: i32,
    buttons: u32,
    modifiers: u32,
    click_count: i32,
    x: f32,
    y: f32,
    wheel_delta_x: f32,
    wheel_delta_y: f32,
    wheel_precision: i32,
    scroll_phase: i32,
    pointer_type: i32,
    reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneKeyEvent {
    view_id: u64,
    event_type: i32,
    modifiers: u32,
    key_code: u32,
    physical_key: u32,
    unmodified_key: u32,
    code_point: u32,
    repeat: i32,
    should_insert_text: i32,
    reserved: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneTextInputEvent {
    view_id: u64,
    event_type: i32,
    replacement_start: i32,
    replacement_length: i32,
    reserved: i32,
    text: SoleneStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
union SoleneEventData {
    reply: SoleneReplyEvent,
    load_started: SoleneViewUrlEvent,
    url_changed: SoleneViewUrlEvent,
    title_changed: SoleneViewTitleEvent,
    history_changed: SoleneHistoryChangedEvent,
    load_progress: SoleneLoadProgressEvent,
    load_finished: SoleneViewUrlEvent,
    load_failed: SoleneLoadFailedEvent,
    frame_ready: SoleneFrameReadyEvent,
    crashed: SoleneCrashedEvent,
    popup_requested: SolenePopupRequestedEvent,
    view_closed: SoleneViewClosedEvent,
    cursor_changed: SoleneCursorChangedEvent,
    input_method_state: SoleneInputMethodStateEvent,
    clipboard_changed: SoleneClipboardChangedEvent,
    dialog_requested: SoleneDialogRequestedEvent,
}

#[repr(C)]
struct SoleneEvent {
    event_type: i32,
    data: SoleneEventData,
}

type SoleneEventCallback = Option<unsafe extern "C" fn(*mut c_void, *const SoleneEvent)>;

// SAFETY: These declarations mirror bridge/include/solene_bridge.h (API v2) exactly in names,
// calling convention, and types. Every call site in this module upholds the header's pointer,
// lifetime, and handle-ownership rules. `bridge_event_callback` catches unwinding panics so
// no panic crosses the C ABI boundary.
unsafe extern "C" {
    fn solene_bridge_api_version() -> u32;
    fn solene_bridge_version() -> *const c_char;
    fn solene_bridge_create(
        options: *const SoleneBridgeOptions,
        callback: SoleneEventCallback,
        user_data: *mut c_void,
        out_bridge: *mut *mut SoleneBridge,
    ) -> i32;
    fn solene_bridge_destroy(bridge: *mut SoleneBridge);
    fn solene_bridge_shutdown(bridge: *mut SoleneBridge) -> i32;
    fn solene_bridge_create_view(
        bridge: *mut SoleneBridge,
        request_id: u64,
        url: SoleneStr,
        viewport_width: u32,
        viewport_height: u32,
        scale: f32,
        is_private: i32,
        opener: u64,
    ) -> i32;
    fn solene_bridge_close_view(bridge: *mut SoleneBridge, request_id: u64, view_id: u64) -> i32;
    fn solene_bridge_navigate(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        url: SoleneStr,
    ) -> i32;
    fn solene_bridge_reload(bridge: *mut SoleneBridge, request_id: u64, view_id: u64) -> i32;
    fn solene_bridge_stop(bridge: *mut SoleneBridge, request_id: u64, view_id: u64) -> i32;
    fn solene_bridge_go_back(bridge: *mut SoleneBridge, request_id: u64, view_id: u64) -> i32;
    fn solene_bridge_go_forward(bridge: *mut SoleneBridge, request_id: u64, view_id: u64) -> i32;
    fn solene_bridge_resize(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        viewport_width: u32,
        viewport_height: u32,
        scale: f32,
    ) -> i32;
    fn solene_bridge_release_frame(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        frame_id: u64,
    ) -> i32;
    fn solene_bridge_release_frame_silent(
        bridge: *mut SoleneBridge,
        view_id: u64,
        frame_id: u64,
    ) -> i32;
    fn solene_bridge_answer_popup(
        bridge: *mut SoleneBridge,
        request_id: u64,
        popup_id: u64,
        accept: i32,
    ) -> i32;
    fn solene_bridge_send_mouse_event(
        bridge: *mut SoleneBridge,
        request_id: u64,
        event: *const SoleneMouseEvent,
    ) -> i32;
    fn solene_bridge_send_key_event(
        bridge: *mut SoleneBridge,
        request_id: u64,
        event: *const SoleneKeyEvent,
    ) -> i32;
    fn solene_bridge_send_text_input(
        bridge: *mut SoleneBridge,
        request_id: u64,
        event: *const SoleneTextInputEvent,
    ) -> i32;
    fn solene_bridge_set_view_focus(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        focused: i32,
    ) -> i32;
    fn solene_bridge_set_view_visible(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
        visible: i32,
    ) -> i32;
    fn solene_bridge_set_clipboard_text(
        bridge: *mut SoleneBridge,
        request_id: u64,
        text: SoleneStr,
    ) -> i32;
    fn solene_bridge_copy_selection(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    fn solene_bridge_cut_selection(bridge: *mut SoleneBridge, request_id: u64, view_id: u64)
    -> i32;
    fn solene_bridge_paste_from_clipboard(
        bridge: *mut SoleneBridge,
        request_id: u64,
        view_id: u64,
    ) -> i32;
    fn solene_bridge_answer_dialog(
        bridge: *mut SoleneBridge,
        request_id: u64,
        dialog_id: u64,
        accept: i32,
        text: SoleneStr,
    ) -> i32;
}

/// Host mode for [`RealEngine`]. The app uses [`RealEngineMode::Normal`];
/// smoke tests use [`RealEngineMode::SmokeTest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RealEngineMode {
    /// Normal app host: persistent profile, SQL database, helper sandboxes and
    /// normal painting/zygote.
    #[default]
    Normal,
    /// Headless test host for smoke tests: `HeadlessMode::Test`,
    /// `IsTestMode::Yes`, CPU-only painting and a temporary profile.
    SmokeTest,
}

/// Options for [`RealEngine::with_options`]. Empty `sdk_directory` uses the
/// bridge's compiled-in SDK directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealEngineOptions {
    /// Directory passed to `WebView::Application` (normally `<sdk>/bin` or
    /// `<sdk>/libexec`). `None` uses the SDK built into the bridge.
    pub sdk_directory: Option<PathBuf>,
    /// Absolute persistent profile root. Required in [`RealEngineMode::Normal`]
    /// and ignored in [`RealEngineMode::SmokeTest`].
    pub profile_directory: Option<PathBuf>,
    /// Host mode.
    pub mode: RealEngineMode,
}

impl Default for RealEngineOptions {
    fn default() -> Self {
        Self {
            sdk_directory: None,
            profile_directory: None,
            mode: RealEngineMode::Normal,
        }
    }
}

const MAX_POOLED_BUFFERS: usize = 4;
// Covers up to 4K 32-bit HiDPI frames (~33 MiB) without retaining unbounded memory
// after an outlier resize.
const MAX_POOLED_BUFFER_BYTES: usize = 40 * 1024 * 1024;

#[derive(Default)]
struct CpuBufferPool {
    buffers: Mutex<Vec<Vec<u8>>>,
}

impl CpuBufferPool {
    fn take(&self, min_len: usize) -> Vec<u8> {
        let mut pool = lock_or_recover(&self.buffers);
        if let Some((index, _)) = pool
            .iter()
            .enumerate()
            .filter(|(_, buf)| buf.capacity() >= min_len)
            .min_by_key(|(_, buf)| buf.capacity())
        {
            let mut buf = pool.swap_remove(index);
            buf.clear();
            return buf;
        }
        if let Some(mut buf) = pool.pop() {
            buf.clear();
            buf.reserve(min_len);
            return buf;
        }
        Vec::with_capacity(min_len)
    }

    fn recycle(&self, mut buffer: Vec<u8>) {
        let cap = buffer.capacity();
        if cap == 0 || cap > MAX_POOLED_BUFFER_BYTES {
            return;
        }
        buffer.clear();
        let mut pool = lock_or_recover(&self.buffers);
        if pool.len() < MAX_POOLED_BUFFERS {
            pool.push(buffer);
        }
    }
}

struct CallbackState {
    events: Mutex<VecDeque<EngineEvent>>,
    wake: Mutex<Option<Arc<dyn Fn() + Send + Sync + 'static>>>,
    /// Raw `SoleneBridge` pointer stored after creation so the callback can
    /// release rejected frames through the bridge command queue.
    handle: AtomicUsize,
    /// Thread id that invokes bridge callbacks; Drop defers destruction when
    /// it runs on this thread.
    engine_thread: Mutex<Option<std::thread::ThreadId>>,
    /// Reusable CPU pixel buffers returned by the UI once Rune finishes reading them.
    buffer_pool: Arc<CpuBufferPool>,
}

fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Copy a bridge string.
///
/// # Safety
/// `value.data` must be null with `value.len == 0`, or point to `value.len`
/// initialized bytes valid for reads for the duration of this call.
unsafe fn copy_solene_str(value: SoleneStr) -> String {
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

fn format_from_c(value: i32) -> Option<PixelFormat> {
    match value {
        SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED => Some(PixelFormat::Bgra8888Premultiplied),
        SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED => Some(PixelFormat::Rgba8888Premultiplied),
        SOLENE_PIXEL_FORMAT_BGRX8888 => Some(PixelFormat::Bgrx8888),
        SOLENE_PIXEL_FORMAT_RGBX8888 => Some(PixelFormat::Rgbx8888),
        _ => None,
    }
}

fn cursor_from_c(value: i32) -> CursorShape {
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

fn input_mode_from_c(value: i32) -> InputMode {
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

fn dialog_kind_from_c(value: i32) -> Option<DialogKind> {
    match value {
        1 => Some(DialogKind::Alert),
        2 => Some(DialogKind::Confirm),
        3 => Some(DialogKind::Prompt),
        _ => None,
    }
}

fn mouse_event_type_from_rust(value: MouseEventType) -> i32 {
    match value {
        MouseEventType::Move => 1,
        MouseEventType::Down => 2,
        MouseEventType::Up => 3,
        MouseEventType::Leave => 4,
        MouseEventType::Cancel => 5,
        MouseEventType::Wheel => 6,
    }
}

fn mouse_button_to_c(value: MouseButton) -> i32 {
    match value {
        MouseButton::None => 0,
        MouseButton::Primary => 1,
        MouseButton::Middle => 2,
        MouseButton::Secondary => 4,
        MouseButton::Backward => 8,
        MouseButton::Forward => 16,
    }
}

fn wheel_precision_to_c(value: WheelPrecision) -> i32 {
    match value {
        WheelPrecision::Discrete => 0,
        WheelPrecision::Precise => 1,
    }
}

fn scroll_phase_to_c(value: ScrollGesturePhase) -> i32 {
    match value {
        ScrollGesturePhase::None => 0,
        ScrollGesturePhase::Ongoing => 1,
        ScrollGesturePhase::Momentum => 2,
        ScrollGesturePhase::Ended => 3,
    }
}

fn pointer_type_to_c(value: PointerType) -> i32 {
    match value {
        PointerType::Mouse => 0,
        PointerType::Pen => 1,
        PointerType::Touch => 2,
    }
}

fn error_from_status(status: i32, view_id: u64, request_id: u64, message: String) -> EngineError {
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

/// Decode one bridge event.
///
/// # Safety
/// `event` must point to a valid bridge-populated `SoleneEvent`; its
/// `event_type` must match the active union member, and any string pointer in
/// that payload must point to initialized bytes valid for this call.
unsafe fn convert_event(event: &SoleneEvent, pool: &CpuBufferPool) -> Option<EngineEvent> {
    unsafe {
        match event.event_type {
            SOLENE_EVENT_REPLY => {
                // SAFETY: For SOLENE_EVENT_REPLY the C union holds `reply`, and
                // every field of the payload is a plain Copy value.
                let payload = event.data.reply;
                let message = copy_solene_str(payload.message);
                let reply = if payload.status == SOLENE_STATUS_OK {
                    if payload.created_view_id != 0 {
                        Ok(EngineReply::ViewCreated {
                            view_id: ViewId::new(payload.created_view_id),
                        })
                    } else {
                        Ok(EngineReply::Empty)
                    }
                } else {
                    Err(error_from_status(
                        payload.status,
                        payload.view_id,
                        payload.request_id,
                        message,
                    ))
                };
                Some(EngineEvent::Reply {
                    request_id: RequestId::new(payload.request_id),
                    reply,
                })
            }
            SOLENE_EVENT_LOAD_STARTED => {
                // SAFETY: The union holds `load_started` for this event type.
                let payload = event.data.load_started;
                Some(EngineEvent::LoadStarted {
                    view_id: ViewId::new(payload.view_id),
                    url: copy_solene_str(payload.url),
                })
            }
            SOLENE_EVENT_URL_CHANGED => {
                // SAFETY: The union holds `url_changed` for this event type.
                let payload = event.data.url_changed;
                Some(EngineEvent::UrlChanged {
                    view_id: ViewId::new(payload.view_id),
                    url: copy_solene_str(payload.url),
                })
            }
            SOLENE_EVENT_TITLE_CHANGED => {
                // SAFETY: The union holds `title_changed` for this event type.
                let payload = event.data.title_changed;
                Some(EngineEvent::TitleChanged {
                    view_id: ViewId::new(payload.view_id),
                    title: copy_solene_str(payload.title),
                })
            }
            SOLENE_EVENT_HISTORY_CHANGED => {
                // SAFETY: The union holds `history_changed` for this event type.
                let payload = event.data.history_changed;
                Some(EngineEvent::HistoryChanged {
                    view_id: ViewId::new(payload.view_id),
                    can_go_back: payload.can_go_back != 0,
                    can_go_forward: payload.can_go_forward != 0,
                })
            }
            SOLENE_EVENT_LOAD_PROGRESS => {
                // SAFETY: The union holds `load_progress` for this event type.
                let payload = event.data.load_progress;
                Some(EngineEvent::LoadProgress {
                    view_id: ViewId::new(payload.view_id),
                    progress: payload.progress,
                })
            }
            SOLENE_EVENT_LOAD_FINISHED => {
                // SAFETY: The union holds `load_finished` for this event type.
                let payload = event.data.load_finished;
                Some(EngineEvent::LoadFinished {
                    view_id: ViewId::new(payload.view_id),
                    url: copy_solene_str(payload.url),
                })
            }
            SOLENE_EVENT_LOAD_FAILED => {
                // SAFETY: The union holds `load_failed` for this event type.
                let payload = event.data.load_failed;
                Some(EngineEvent::LoadFailed {
                    view_id: ViewId::new(payload.view_id),
                    url: copy_solene_str(payload.url),
                    message: copy_solene_str(payload.message),
                })
            }
            SOLENE_EVENT_FRAME_READY => {
                // SAFETY: The union holds `frame_ready` for this event type.
                let payload = event.data.frame_ready;
                if payload.frame_kind != SOLENE_FRAME_KIND_CPU {
                    // Dma-buf frames are declared in the header for a later
                    // version; API version 2 only emits CPU frames.
                    return None;
                }
                // SAFETY: The union holds `frame.cpu` when frame_kind is CPU.
                let cpu = payload.frame.cpu;
                let format = format_from_c(cpu.pixel_format)?;
                if cpu.width == 0 || cpu.height == 0 {
                    return None;
                }
                let row_bytes = (cpu.width as usize).checked_mul(4)?;
                let stride = cpu.stride as usize;
                if stride < row_bytes {
                    return None;
                }
                let expected_len = stride.checked_mul(cpu.height as usize)?;
                if cpu.pixels_len < expected_len || expected_len > isize::MAX as usize {
                    return None;
                }
                if cpu.pixels.is_null() {
                    return None;
                }
                let tight_len = row_bytes.checked_mul(cpu.height as usize)?;
                // SAFETY: The bridge promises pixels points to pixels_len bytes
                // valid for the duration of this callback, and the geometry checks
                // above ensure stride * height fits in the buffer.
                let src = std::slice::from_raw_parts(cpu.pixels, expected_len);
                let mut pixels = pool.take(tight_len);
                if stride == row_bytes {
                    pixels.extend_from_slice(src);
                } else {
                    // Backing stores over-allocated during resize have trailing
                    // padding on each row; pack tightly while copying so Rune
                    // gets a contiguous buffer and skips row-padding uploads.
                    for row in 0..cpu.height as usize {
                        let start = row * stride;
                        pixels.extend_from_slice(&src[start..start + row_bytes]);
                    }
                }
                Some(EngineEvent::FrameReady {
                    view_id: ViewId::new(payload.view_id),
                    frame_id: FrameId::new(payload.frame_id),
                    frame: FrameData::Cpu(CpuFrame {
                        width: cpu.width,
                        height: cpu.height,
                        stride: u32::try_from(row_bytes).ok()?,
                        format,
                        pixels,
                    }),
                })
            }
            SOLENE_EVENT_CRASHED => {
                // SAFETY: The union holds `crashed` for this event type.
                let payload = event.data.crashed;
                Some(EngineEvent::Crashed {
                    view_id: ViewId::new(payload.view_id),
                    reason: copy_solene_str(payload.reason),
                })
            }
            SOLENE_EVENT_POPUP_REQUESTED => {
                // SAFETY: The union holds `popup_requested` for this event type.
                let payload = event.data.popup_requested;
                Some(EngineEvent::PopupRequested {
                    popup_id: RequestId::new(payload.popup_id),
                    opener: (payload.opener != 0).then(|| ViewId::new(payload.opener)),
                    url: copy_solene_str(payload.url),
                    activate: payload.activate != 0,
                    is_popup: payload.is_popup != 0,
                })
            }
            SOLENE_EVENT_VIEW_CLOSED => {
                // SAFETY: The union holds `view_closed` for this event type.
                let payload = event.data.view_closed;
                Some(EngineEvent::ViewClosed {
                    view_id: ViewId::new(payload.view_id),
                })
            }
            SOLENE_EVENT_CURSOR_CHANGED => {
                // SAFETY: The union holds `cursor_changed` for this event type.
                let payload = event.data.cursor_changed;
                Some(EngineEvent::CursorChanged {
                    view_id: ViewId::new(payload.view_id),
                    cursor: cursor_from_c(payload.cursor),
                })
            }
            SOLENE_EVENT_INPUT_METHOD_STATE => {
                // SAFETY: The union holds `input_method_state` for this event type.
                let payload = event.data.input_method_state;
                let caret_rect = (payload.has_caret_rect != 0).then_some((
                    payload.caret_x,
                    payload.caret_y,
                    payload.caret_width,
                    payload.caret_height,
                ));
                Some(EngineEvent::InputMethodStateChanged {
                    view_id: ViewId::new(payload.view_id),
                    state: InputMethodState {
                        enabled: payload.enabled != 0,
                        sensitive: payload.sensitive != 0,
                        cursor_position: payload.cursor_position,
                        anchor_position: payload.anchor_position,
                        // The C ABI still carries the surrounding text for other hosts,
                        // but Solene's UI only uses enabled/caret state, so skip the copies.
                        caret_rect,
                        input_mode: input_mode_from_c(payload.input_mode),
                    },
                })
            }
            SOLENE_EVENT_CLIPBOARD_CHANGED => {
                // SAFETY: The union holds `clipboard_changed` for this event type.
                let payload = event.data.clipboard_changed;
                Some(EngineEvent::ClipboardChanged {
                    view_id: ViewId::new(payload.view_id),
                    text: copy_solene_str(payload.text),
                })
            }
            SOLENE_EVENT_DIALOG_REQUESTED => {
                // SAFETY: The union holds `dialog_requested` for this event type.
                let payload = event.data.dialog_requested;
                let kind = dialog_kind_from_c(payload.dialog_type)?;
                Some(EngineEvent::DialogRequested {
                    dialog_id: RequestId::new(payload.dialog_id),
                    view_id: ViewId::new(payload.view_id),
                    kind,
                    message: copy_solene_str(payload.message),
                    default_text: copy_solene_str(payload.default_text),
                })
            }
            SOLENE_EVENT_SHUTDOWN_REQUESTED => Some(EngineEvent::ShutdownRequested),
            _ => None,
        }
    }
}

/// Extract `(view_id, frame_id)` from a rejected frame-ready event so the
/// callback can acknowledge it through `ReleaseFrame`.
///
/// # Safety
/// `event` must point to a valid bridge-populated `SoleneEvent`.
unsafe fn rejected_frame_info(event: &SoleneEvent) -> Option<(u64, u64)> {
    if event.event_type != SOLENE_EVENT_FRAME_READY {
        return None;
    }
    // SAFETY: The event type selected the `frame_ready` union member.
    let payload = unsafe { event.data.frame_ready };
    if payload.view_id == 0 || payload.frame_id == 0 {
        return None;
    }
    Some((payload.view_id, payload.frame_id))
}

// Called by the C bridge on the engine thread with a live CallbackState
// pointer and a valid event for the duration of the call. Every panic is
// contained here so unwinding never crosses the C ABI.
unsafe extern "C" fn bridge_event_callback(user_data: *mut c_void, event: *const SoleneEvent) {
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
        if user_data.is_null() || event.is_null() {
            return;
        }
        // SAFETY: `with_options` keeps one strong `Arc<CallbackState>` alive for
        // the C side until after solene_bridge_destroy returns, and the bridge
        // guarantees no callback runs after that.
        let state = unsafe { &*user_data.cast::<CallbackState>() };
        *lock_or_recover(&state.engine_thread) = Some(std::thread::current().id());
        // SAFETY: The bridge passes a valid event pointer for this callback.
        let event = unsafe { &*event };
        let Some(converted) = (unsafe { convert_event(event, &state.buffer_pool) }) else {
            if let Some((view_id, frame_id)) = unsafe { rejected_frame_info(event) } {
                let handle = state.handle.load(Ordering::Acquire) as *mut SoleneBridge;
                if !handle.is_null() {
                    // SAFETY: The handle is live for the callback; this only
                    // enqueues a silent ReleaseFrame command from the engine
                    // thread and never emits a host-visible Reply.
                    unsafe {
                        solene_bridge_release_frame_silent(handle, view_id, frame_id);
                    }
                }
            }
            return;
        };
        let wake = {
            let mut events = lock_or_recover(&state.events);
            events.push_back(converted);
            lock_or_recover(&state.wake).clone()
        };
        if let Some(wake) = wake {
            // A safe caller's wake callback may panic; contain it at the FFI
            // boundary and keep delivering/processing bridge events.
            let _ = std::panic::catch_unwind(AssertUnwindSafe(|| wake()));
        }
    }));
}

fn check_sync(status: i32, view_id: u64, request_id: u64) -> Result<(), EngineError> {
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

fn solene_str_from_str(value: Option<&str>) -> SoleneStr {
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

/// Safe wrapper around the C bridge engine. Create one per process.
pub struct RealEngine {
    handle: *mut SoleneBridge,
    /// Strong reference backing the raw `user_data` passed to the bridge; one
    /// reference is owned by the C side and released only after destroy returns.
    callback_state: *const CallbackState,
    state: Arc<CallbackState>,
}

// SAFETY: The bridge handle is internally synchronized with its own mutex and
// engine thread; all commands and polling may be called from any thread. The
// handle is destroyed only in Drop, which requires exclusive access, and if
// Drop runs on the engine thread it hands destruction to a helper thread
// instead of self-joining. CallbackState uses Atomic/Mutex fields.
unsafe impl Send for RealEngine {}

// SAFETY: Shared references only invoke thread-safe bridge calls and
// mutex-protected state; teardown requires &mut self exclusively. A wake
// callback running on the engine thread can call `shutdown` (which returns an
// error on that thread) or drop the last `Arc<RealEngine>`; Drop detects the
// engine thread and defers destruction so it never joins itself.
unsafe impl Sync for RealEngine {}

impl RealEngine {
    pub fn new() -> Result<Self, EngineError> {
        Self::with_options(RealEngineOptions::default())
    }

    pub fn with_options(options: RealEngineOptions) -> Result<Self, EngineError> {
        // SAFETY: The version functions take no pointers and have no
        // preconditions.
        let api_version = unsafe { solene_bridge_api_version() };
        if api_version != BRIDGE_API_VERSION {
            return Err(EngineError::Unsupported(format!(
                "bridge API version mismatch: library {api_version}, wrapper {BRIDGE_API_VERSION}"
            )));
        }
        // SAFETY: solene_bridge_version returns a static NUL-terminated string.
        let version = unsafe { solene_bridge_version() };
        if version.is_null() {
            return Err(EngineError::Backend(
                "bridge returned no version string".to_string(),
            ));
        }

        let sdk_directory = options
            .sdk_directory
            .as_ref()
            .map(|path| {
                path.to_str().map(str::to_owned).ok_or_else(|| {
                    EngineError::Backend("bridge SDK path is not valid UTF-8".to_string())
                })
            })
            .transpose()?;
        let profile_directory = options
            .profile_directory
            .as_ref()
            .map(|path| {
                path.to_str().map(str::to_owned).ok_or_else(|| {
                    EngineError::Backend("bridge profile path is not valid UTF-8".to_string())
                })
            })
            .transpose()?;
        let mode = match options.mode {
            RealEngineMode::Normal => SOLENE_BRIDGE_MODE_NORMAL,
            RealEngineMode::SmokeTest => SOLENE_BRIDGE_MODE_SMOKE_TEST,
        };

        let options_c = SoleneBridgeOptions {
            api_version: BRIDGE_API_VERSION,
            flags: 0,
            sdk_directory: solene_str_from_str(sdk_directory.as_deref()),
            profile_directory: solene_str_from_str(profile_directory.as_deref()),
            mode,
            reserved: 0,
        };

        let state = Arc::new(CallbackState {
            events: Mutex::new(VecDeque::new()),
            wake: Mutex::new(None),
            handle: AtomicUsize::new(0),
            engine_thread: Mutex::new(None),
            buffer_pool: Arc::new(CpuBufferPool::default()),
        });
        // Reserve one strong reference for the C side's `user_data`; Drop (or
        // its deferred helper thread) releases it only after destroy returns.
        let callback_state = Arc::into_raw(Arc::clone(&state));
        let user_data = callback_state as *mut c_void;
        let mut handle: *mut SoleneBridge = ptr::null_mut();
        // SAFETY: `options_c` holds pointers to `sdk_directory` and
        // `profile_directory` which outlive this call, and the bridge copies
        // both as required by the header. `user_data` owns a strong Arc
        // reference for the whole bridge lifetime; callback/handle types match.
        let status = unsafe {
            solene_bridge_create(
                &options_c,
                Some(bridge_event_callback),
                user_data,
                &mut handle,
            )
        };
        if status != SOLENE_STATUS_OK || handle.is_null() {
            // SAFETY: create failed before returning a handle, so the reserved
            // reference is reclaimed exactly once.
            unsafe { drop(Arc::from_raw(callback_state)) };
            let error = if status == SOLENE_STATUS_OK {
                EngineError::Backend("bridge returned a null handle".to_string())
            } else {
                error_from_status(status, 0, 0, "bridge failed to start".to_string())
            };
            return Err(error);
        }
        state.handle.store(handle as usize, Ordering::Release);
        Ok(Self {
            handle,
            callback_state,
            state,
        })
    }
}

impl Engine for RealEngine {
    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            cpu_frames: true,
            dmabuf_frames: false,
            popups: true,
            crash_events: true,
        }
    }

    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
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
                // SAFETY: `self.handle` is a live handle owned by self; Drop
                // requires exclusive access and no call outlives the borrow.
                // The FFI enqueues commands under an internal mutex. `url_c`
                // borrows `url` for this call and the bridge copies its bytes
                // before returning; the remaining arguments are plain values.
                let status = unsafe {
                    solene_bridge_create_view(
                        self.handle,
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
                // SAFETY: self.handle is live and exclusively owned until Drop;
                // the bridge serializes calls internally, and all arguments are
                // plain Copy values with no pointer preconditions.
                let status = unsafe {
                    solene_bridge_close_view(self.handle, request_id.get(), view_id.get())
                };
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
                // SAFETY: self.handle is live until Drop and no other thread
                // destroys it while &self is borrowed. `url_c` points into
                // `url`, which is alive for this call, and the bridge copies it
                // before returning.
                let status = unsafe {
                    solene_bridge_navigate(self.handle, request_id.get(), view_id.get(), url_c)
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::Reload {
                request_id,
                view_id,
            } => {
                // SAFETY: self.handle is live and exclusively owned until Drop;
                // the bridge accepts concurrent commands under its own mutex,
                // and all arguments are plain Copy values.
                let status =
                    unsafe { solene_bridge_reload(self.handle, request_id.get(), view_id.get()) };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::Stop {
                request_id,
                view_id,
            } => {
                // SAFETY: self.handle is live and exclusively owned until Drop;
                // the bridge accepts concurrent commands under its own mutex,
                // and all arguments are plain Copy values.
                let status =
                    unsafe { solene_bridge_stop(self.handle, request_id.get(), view_id.get()) };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::GoBack {
                request_id,
                view_id,
            } => {
                // SAFETY: self.handle is live and exclusively owned until Drop;
                // the bridge accepts concurrent commands under its own mutex,
                // and all arguments are plain Copy values.
                let status =
                    unsafe { solene_bridge_go_back(self.handle, request_id.get(), view_id.get()) };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::GoForward {
                request_id,
                view_id,
            } => {
                // SAFETY: self.handle is live and exclusively owned until Drop;
                // the bridge accepts concurrent commands under its own mutex,
                // and all arguments are plain Copy values.
                let status = unsafe {
                    solene_bridge_go_forward(self.handle, request_id.get(), view_id.get())
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::Resize {
                request_id,
                view_id,
                viewport,
            } => {
                // SAFETY: self.handle is live and exclusively owned until Drop;
                // the bridge accepts concurrent commands under its own mutex,
                // and all arguments are plain Copy values.
                let status = unsafe {
                    solene_bridge_resize(
                        self.handle,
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
                // SAFETY: self.handle is live and exclusively owned until Drop;
                // the bridge accepts concurrent commands under its own mutex,
                // and all arguments are plain Copy values.
                let status = unsafe {
                    solene_bridge_release_frame(
                        self.handle,
                        request_id.get(),
                        view_id.get(),
                        frame_id.get(),
                    )
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::AnswerPopup {
                request_id,
                popup_id,
                accept,
            } => {
                // SAFETY: self.handle is live and exclusively owned until Drop;
                // the bridge accepts concurrent commands under its own mutex,
                // and all arguments are plain Copy values.
                let status = unsafe {
                    solene_bridge_answer_popup(
                        self.handle,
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
                let status = unsafe {
                    solene_bridge_send_mouse_event(self.handle, request_id.get(), &event_c)
                };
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
                let status = unsafe {
                    solene_bridge_send_key_event(self.handle, request_id.get(), &event_c)
                };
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
                // SAFETY: `self.handle` is live until Drop and the bridge
                // serializes calls. `event_c` is a plain-old-data struct valid
                // for this call; `event_c.text` borrows `text`, which outlives
                // the call, and the bridge copies the bytes before returning.
                let status = unsafe {
                    solene_bridge_send_text_input(self.handle, request_id.get(), &event_c)
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::SetFocus {
                request_id,
                view_id,
                focused,
            } => {
                // SAFETY: self.handle is live until Drop and the bridge
                // serializes calls internally; view_id and focused are plain
                // Copy values with no pointer preconditions.
                let status = unsafe {
                    solene_bridge_set_view_focus(
                        self.handle,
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
                // SAFETY: self.handle is live until Drop and the bridge
                // serializes calls internally; view_id and visible are plain
                // Copy values with no pointer preconditions.
                let status = unsafe {
                    solene_bridge_set_view_visible(
                        self.handle,
                        request_id.get(),
                        view_id.get(),
                        i32::from(visible),
                    )
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::SetClipboardText { request_id, text } => {
                let text_c = solene_str_from_str((!text.is_empty()).then_some(text.as_str()));
                // SAFETY: self.handle is live until Drop and the bridge
                // serializes calls. `text_c` borrows `text` for this call and
                // the bridge copies the bytes before returning; text_c's data
                // pointer/len obey the solene_str contract.
                let status = unsafe {
                    solene_bridge_set_clipboard_text(self.handle, request_id.get(), text_c)
                };
                check_sync(status, 0, request_id.get())
            }
            EngineCommand::CopySelection {
                request_id,
                view_id,
            } => {
                // SAFETY: self.handle is live until Drop and the bridge
                // serializes calls internally; view_id is a plain Copy value.
                let status = unsafe {
                    solene_bridge_copy_selection(self.handle, request_id.get(), view_id.get())
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::CutSelection {
                request_id,
                view_id,
            } => {
                // SAFETY: self.handle is live until Drop and the bridge
                // serializes calls internally; view_id is a plain Copy value.
                let status = unsafe {
                    solene_bridge_cut_selection(self.handle, request_id.get(), view_id.get())
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::PasteFromClipboard {
                request_id,
                view_id,
            } => {
                // SAFETY: self.handle is live until Drop and the bridge
                // serializes calls internally; view_id is a plain Copy value.
                let status = unsafe {
                    solene_bridge_paste_from_clipboard(self.handle, request_id.get(), view_id.get())
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::AnswerDialog {
                request_id,
                dialog_id,
                accept,
                text,
            } => {
                let text_str = text.as_deref().unwrap_or("");
                let text_c = solene_str_from_str((!text_str.is_empty()).then_some(text_str));
                // SAFETY: self.handle is live until Drop and the bridge
                // serializes calls. `text_c` borrows `text_str`/`text` for this
                // call and the bridge copies any UTF-8 bytes before returning;
                // request/dialog IDs and accept are plain Copy values.
                let status = unsafe {
                    solene_bridge_answer_dialog(
                        self.handle,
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

    fn poll_event(&self) -> Option<EngineEvent> {
        lock_or_recover(&self.state.events).pop_front()
    }

    fn drain_events(&self, max: usize) -> Vec<EngineEvent> {
        let mut queue = lock_or_recover(&self.state.events);
        let count = queue.len().min(max);
        queue.drain(..count).collect()
    }

    fn set_wake_callback(&self, callback: Option<WakeCallback>) {
        let callback: Option<Arc<dyn Fn() + Send + Sync + 'static>> = callback.map(Arc::from);
        *lock_or_recover(&self.state.wake) = callback;
    }

    fn cpu_buffer_recycler(&self) -> Option<BufferRecycler> {
        let pool = Arc::clone(&self.state.buffer_pool);
        Some(Arc::new(move |buffer| pool.recycle(buffer)))
    }

    fn shutdown(&self) -> Result<(), EngineError> {
        // SAFETY: self.handle is live until Drop and the C API allows
        // concurrent/repeated calls; the bridge synchronizes them internally.
        // If called from a wake callback on the engine thread the bridge
        // rejects it instead of self-joining.
        let status = unsafe { solene_bridge_shutdown(self.handle) };
        check_sync(status, 0, 0)
    }
}

impl Drop for RealEngine {
    fn drop(&mut self) {
        if self.handle.is_null() {
            return;
        }
        let handle = self.handle;
        let callback_state = self.callback_state;
        self.handle = ptr::null_mut();

        let on_engine_thread = lock_or_recover(&self.state.engine_thread)
            .as_ref()
            .is_some_and(|thread| *thread == std::thread::current().id());
        if on_engine_thread {
            // A wake callback on the engine thread dropped the last handle.
            // Destroying synchronously would join the current thread; hand it
            // to a helper thread, which waits while this callback returns and
            // the engine processes the shutdown command.
            let handle_usize = handle as usize;
            let callback_state_usize = callback_state as usize;
            let spawned = std::thread::Builder::new()
                .name("solene-bridge-destroy".to_string())
                .spawn(move || {
                    // SAFETY: These raw values are uniquely owned by this
                    // cleanup thread now: the handle was removed from RealEngine
                    // and the reserved Arc reference is released once after the
                    // bridge guarantees no callback can run.
                    unsafe {
                        solene_bridge_destroy(handle_usize as *mut SoleneBridge);
                        drop(Arc::from_raw(callback_state_usize as *const CallbackState));
                    }
                });
            if spawned.is_err() {
                // No safe synchronous alternative exists on the engine thread;
                // leaking the handle/state preserves memory safety.
                eprintln!("solene: failed to schedule deferred bridge destruction");
            }
        } else {
            // SAFETY: Handle and reserved callback reference are uniquely
            // owned by this drop. solene_bridge_destroy shuts down and joins
            // the engine thread and guarantees no callback runs afterwards;
            // the C side's strong reference is then released exactly once.
            unsafe {
                solene_bridge_destroy(handle);
                drop(Arc::from_raw(callback_state));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn c_abi_layout_matches_solene_bridge_h() {
        // Layouts checked against bridge/include/solene_bridge.h and engine.cpp on x86-64 Linux.
        assert_eq!(size_of::<SoleneStr>(), 16);
        assert_eq!(offset_of!(SoleneStr, data), 0);
        assert_eq!(offset_of!(SoleneStr, len), 8);

        assert_eq!(size_of::<SoleneReplyEvent>(), 48);
        assert_eq!(offset_of!(SoleneReplyEvent, request_id), 0);
        assert_eq!(offset_of!(SoleneReplyEvent, view_id), 8);
        assert_eq!(offset_of!(SoleneReplyEvent, created_view_id), 16);
        assert_eq!(offset_of!(SoleneReplyEvent, status), 24);
        assert_eq!(offset_of!(SoleneReplyEvent, reserved), 28);
        assert_eq!(offset_of!(SoleneReplyEvent, message), 32);

        assert_eq!(size_of::<SoleneViewUrlEvent>(), 24);
        assert_eq!(offset_of!(SoleneViewUrlEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneViewUrlEvent, url), 8);
        assert_eq!(size_of::<SoleneViewTitleEvent>(), 24);
        assert_eq!(offset_of!(SoleneViewTitleEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneViewTitleEvent, title), 8);
        assert_eq!(size_of::<SoleneHistoryChangedEvent>(), 16);
        assert_eq!(offset_of!(SoleneHistoryChangedEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneHistoryChangedEvent, can_go_back), 8);
        assert_eq!(offset_of!(SoleneHistoryChangedEvent, can_go_forward), 12);
        assert_eq!(size_of::<SoleneLoadProgressEvent>(), 16);
        assert_eq!(offset_of!(SoleneLoadProgressEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneLoadProgressEvent, progress), 8);
        assert_eq!(size_of::<SoleneLoadFailedEvent>(), 40);
        assert_eq!(offset_of!(SoleneLoadFailedEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneLoadFailedEvent, url), 8);
        assert_eq!(offset_of!(SoleneLoadFailedEvent, message), 24);

        assert_eq!(size_of::<SoleneCpuFrame>(), 32);
        assert_eq!(offset_of!(SoleneCpuFrame, width), 0);
        assert_eq!(offset_of!(SoleneCpuFrame, height), 4);
        assert_eq!(offset_of!(SoleneCpuFrame, stride), 8);
        assert_eq!(offset_of!(SoleneCpuFrame, pixel_format), 12);
        assert_eq!(offset_of!(SoleneCpuFrame, pixels), 16);
        assert_eq!(offset_of!(SoleneCpuFrame, pixels_len), 24);

        assert_eq!(size_of::<SoleneDmabufPlane>(), 12);
        assert_eq!(offset_of!(SoleneDmabufPlane, object_index), 0);
        assert_eq!(offset_of!(SoleneDmabufPlane, offset), 4);
        assert_eq!(offset_of!(SoleneDmabufPlane, pitch), 8);
        assert_eq!(size_of::<SoleneDmabufFrame>(), 48);
        assert_eq!(offset_of!(SoleneDmabufFrame, width), 0);
        assert_eq!(offset_of!(SoleneDmabufFrame, height), 4);
        assert_eq!(offset_of!(SoleneDmabufFrame, drm_format), 8);
        assert_eq!(offset_of!(SoleneDmabufFrame, object_count), 12);
        assert_eq!(offset_of!(SoleneDmabufFrame, modifier), 16);
        assert_eq!(offset_of!(SoleneDmabufFrame, object_fds), 24);
        assert_eq!(offset_of!(SoleneDmabufFrame, planes), 32);
        assert_eq!(offset_of!(SoleneDmabufFrame, plane_count), 40);
        assert_eq!(offset_of!(SoleneDmabufFrame, reserved), 44);

        assert_eq!(size_of::<SoleneFrameReadyEvent>(), 72);
        assert_eq!(offset_of!(SoleneFrameReadyEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneFrameReadyEvent, frame_id), 8);
        assert_eq!(offset_of!(SoleneFrameReadyEvent, frame_kind), 16);
        assert_eq!(offset_of!(SoleneFrameReadyEvent, reserved), 20);
        assert_eq!(offset_of!(SoleneFrameReadyEvent, frame), 24);

        assert_eq!(size_of::<SoleneCrashedEvent>(), 24);
        assert_eq!(offset_of!(SoleneCrashedEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneCrashedEvent, reason), 8);
        assert_eq!(size_of::<SoleneViewClosedEvent>(), 8);
        assert_eq!(offset_of!(SoleneViewClosedEvent, view_id), 0);
        assert_eq!(size_of::<SolenePopupRequestedEvent>(), 40);
        assert_eq!(offset_of!(SolenePopupRequestedEvent, popup_id), 0);
        assert_eq!(offset_of!(SolenePopupRequestedEvent, opener), 8);
        assert_eq!(offset_of!(SolenePopupRequestedEvent, url), 16);
        assert_eq!(offset_of!(SolenePopupRequestedEvent, activate), 32);
        assert_eq!(offset_of!(SolenePopupRequestedEvent, is_popup), 36);

        assert_eq!(size_of::<SoleneCursorChangedEvent>(), 16);
        assert_eq!(offset_of!(SoleneCursorChangedEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneCursorChangedEvent, cursor), 8);
        assert_eq!(offset_of!(SoleneCursorChangedEvent, reserved), 12);

        assert_eq!(size_of::<SoleneInputMethodStateEvent>(), 88);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, enabled), 8);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, sensitive), 12);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, cursor_position), 16);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, anchor_position), 20);
        assert_eq!(
            offset_of!(SoleneInputMethodStateEvent, text_before_cursor),
            24
        );
        assert_eq!(
            offset_of!(SoleneInputMethodStateEvent, text_after_cursor),
            40
        );
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, has_caret_rect), 56);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, caret_x), 60);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, caret_y), 64);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, caret_width), 68);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, caret_height), 72);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, input_mode), 76);
        assert_eq!(offset_of!(SoleneInputMethodStateEvent, reserved), 80);

        assert_eq!(size_of::<SoleneClipboardChangedEvent>(), 24);
        assert_eq!(offset_of!(SoleneClipboardChangedEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneClipboardChangedEvent, text), 8);

        assert_eq!(size_of::<SoleneDialogRequestedEvent>(), 56);
        assert_eq!(offset_of!(SoleneDialogRequestedEvent, dialog_id), 0);
        assert_eq!(offset_of!(SoleneDialogRequestedEvent, view_id), 8);
        assert_eq!(offset_of!(SoleneDialogRequestedEvent, dialog_type), 16);
        assert_eq!(offset_of!(SoleneDialogRequestedEvent, reserved), 20);
        assert_eq!(offset_of!(SoleneDialogRequestedEvent, message), 24);
        assert_eq!(offset_of!(SoleneDialogRequestedEvent, default_text), 40);

        assert_eq!(size_of::<SoleneMouseEvent>(), 64);
        assert_eq!(offset_of!(SoleneMouseEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneMouseEvent, event_type), 8);
        assert_eq!(offset_of!(SoleneMouseEvent, button), 12);
        assert_eq!(offset_of!(SoleneMouseEvent, buttons), 16);
        assert_eq!(offset_of!(SoleneMouseEvent, modifiers), 20);
        assert_eq!(offset_of!(SoleneMouseEvent, click_count), 24);
        assert_eq!(offset_of!(SoleneMouseEvent, x), 28);
        assert_eq!(offset_of!(SoleneMouseEvent, y), 32);
        assert_eq!(offset_of!(SoleneMouseEvent, wheel_delta_x), 36);
        assert_eq!(offset_of!(SoleneMouseEvent, wheel_delta_y), 40);
        assert_eq!(offset_of!(SoleneMouseEvent, wheel_precision), 44);
        assert_eq!(offset_of!(SoleneMouseEvent, scroll_phase), 48);
        assert_eq!(offset_of!(SoleneMouseEvent, pointer_type), 52);
        assert_eq!(offset_of!(SoleneMouseEvent, reserved), 56);

        assert_eq!(size_of::<SoleneKeyEvent>(), 48);
        assert_eq!(offset_of!(SoleneKeyEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneKeyEvent, event_type), 8);
        assert_eq!(offset_of!(SoleneKeyEvent, modifiers), 12);
        assert_eq!(offset_of!(SoleneKeyEvent, key_code), 16);
        assert_eq!(offset_of!(SoleneKeyEvent, physical_key), 20);
        assert_eq!(offset_of!(SoleneKeyEvent, unmodified_key), 24);
        assert_eq!(offset_of!(SoleneKeyEvent, code_point), 28);
        assert_eq!(offset_of!(SoleneKeyEvent, repeat), 32);
        assert_eq!(offset_of!(SoleneKeyEvent, should_insert_text), 36);
        assert_eq!(offset_of!(SoleneKeyEvent, reserved), 40);

        assert_eq!(size_of::<SoleneTextInputEvent>(), 40);
        assert_eq!(offset_of!(SoleneTextInputEvent, view_id), 0);
        assert_eq!(offset_of!(SoleneTextInputEvent, event_type), 8);
        assert_eq!(offset_of!(SoleneTextInputEvent, replacement_start), 12);
        assert_eq!(offset_of!(SoleneTextInputEvent, replacement_length), 16);
        assert_eq!(offset_of!(SoleneTextInputEvent, reserved), 20);
        assert_eq!(offset_of!(SoleneTextInputEvent, text), 24);

        assert_eq!(size_of::<SoleneEvent>(), 96);
        assert_eq!(offset_of!(SoleneEvent, event_type), 0);
        assert_eq!(offset_of!(SoleneEvent, data), 8);

        assert_eq!(size_of::<SoleneBridgeOptions>(), 48);
        assert_eq!(offset_of!(SoleneBridgeOptions, api_version), 0);
        assert_eq!(offset_of!(SoleneBridgeOptions, flags), 4);
        assert_eq!(offset_of!(SoleneBridgeOptions, sdk_directory), 8);
        assert_eq!(offset_of!(SoleneBridgeOptions, profile_directory), 24);
        assert_eq!(offset_of!(SoleneBridgeOptions, mode), 40);
        assert_eq!(offset_of!(SoleneBridgeOptions, reserved), 44);
    }

    fn frame_event(
        pixel_format: i32,
        width: u32,
        height: u32,
        stride: u32,
        pixels_len: usize,
        pixels: *const u8,
    ) -> SoleneEvent {
        SoleneEvent {
            event_type: SOLENE_EVENT_FRAME_READY,
            data: SoleneEventData {
                frame_ready: SoleneFrameReadyEvent {
                    view_id: 1,
                    frame_id: 1,
                    frame_kind: SOLENE_FRAME_KIND_CPU,
                    reserved: 0,
                    frame: SoleneFrameData {
                        cpu: SoleneCpuFrame {
                            width,
                            height,
                            stride,
                            pixel_format,
                            pixels,
                            pixels_len,
                        },
                    },
                },
            },
        }
    }

    #[test]
    fn invalid_cpu_frame_geometry_is_rejected() {
        let buffer = [0u8; 64];
        let pixels = buffer.as_ptr();
        let valid_format = SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED;
        let pool = CpuBufferPool::default();
        let convert = |event| {
            // SAFETY: `event` is a valid test event whose pointers reference
            // `buffer` and whose event_type selects the initialized union arm.
            unsafe { convert_event(&event, &pool) }
        };

        assert!(convert(frame_event(valid_format, 4, 4, 16, 64, pixels)).is_some());
        assert!(convert(frame_event(valid_format, 0, 4, 16, 64, pixels)).is_none());
        assert!(convert(frame_event(valid_format, 4, 0, 16, 64, pixels)).is_none());
        assert!(convert(frame_event(valid_format, 4, 4, 12, 64, pixels)).is_none());
        assert!(convert(frame_event(valid_format, 4, 4, 16, 63, pixels)).is_none());
        assert!(convert(frame_event(valid_format, u32::MAX, 1, 16, 64, pixels)).is_none());
        assert!(convert(frame_event(valid_format, 4, 4, u32::MAX, 64, pixels)).is_none());
        assert!(convert(frame_event(99, 4, 4, 16, 64, pixels)).is_none());
        assert!(convert(frame_event(valid_format, 4, 4, 16, 64, std::ptr::null())).is_none());
        assert!(
            convert(frame_event(
                SOLENE_PIXEL_FORMAT_BGRX8888,
                4,
                4,
                16,
                64,
                pixels
            ))
            .is_some()
        );
        assert!(
            convert(frame_event(
                SOLENE_PIXEL_FORMAT_RGBX8888,
                4,
                4,
                16,
                64,
                pixels
            ))
            .is_some()
        );
    }

    #[test]
    fn rejected_frames_report_ids_for_acknowledgement() {
        let buffer = [0u8; 64];
        let mut event = frame_event(99, 4, 4, 16, 64, buffer.as_ptr());
        event.data.frame_ready.view_id = 7;
        event.data.frame_ready.frame_id = 42;

        let pool = CpuBufferPool::default();
        // SAFETY: The test event selects the initialized frame_ready union arm
        // and its pixel pointer references `buffer` for the duration of the test.
        assert!(unsafe { convert_event(&event, &pool) }.is_none());
        // SAFETY: Same initialized event as above.
        assert_eq!(unsafe { rejected_frame_info(&event) }, Some((7, 42)));

        event.data.frame_ready.view_id = 0;
        // SAFETY: Same initialized event as above.
        assert_eq!(unsafe { rejected_frame_info(&event) }, None);

        // SAFETY: All-zero SoleneEvent bytes form a valid ShutdownRequested
        // event; its payload is unused for that event type.
        let mut shutdown = unsafe { std::mem::zeroed::<SoleneEvent>() };
        shutdown.event_type = SOLENE_EVENT_SHUTDOWN_REQUESTED;
        // SAFETY: ShutdownRequested has no payload pointers.
        assert_eq!(unsafe { rejected_frame_info(&shutdown) }, None);
        // SAFETY: ShutdownRequested has no payload pointers.
        assert!(matches!(
            unsafe { convert_event(&shutdown, &pool) },
            Some(EngineEvent::ShutdownRequested)
        ));
    }

    #[test]
    fn callback_contains_wake_panics_and_still_delivers_events() {
        let state = Arc::new(CallbackState {
            events: Mutex::new(VecDeque::new()),
            wake: Mutex::new(None),
            handle: AtomicUsize::new(0),
            engine_thread: Mutex::new(None),
            buffer_pool: Arc::new(CpuBufferPool::default()),
        });
        let wake_state = Arc::clone(&state);
        *lock_or_recover(&state.wake) = Some(Arc::new(move || {
            let _ = &wake_state;
            panic!("wake callback panicked");
        }));

        // SAFETY: All-zero SoleneEvent bytes form a valid ShutdownRequested
        // event; user_data points at the live CallbackState above.
        let mut event = unsafe { std::mem::zeroed::<SoleneEvent>() };
        event.event_type = SOLENE_EVENT_SHUTDOWN_REQUESTED;
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| unsafe {
            bridge_event_callback(Arc::as_ptr(&state) as *mut c_void, &event);
        }));
        assert!(result.is_ok());
        let mut events = lock_or_recover(&state.events);
        assert!(matches!(
            events.pop_front(),
            Some(EngineEvent::ShutdownRequested)
        ));
        assert!(events.is_empty());
        assert_eq!(
            *lock_or_recover(&state.engine_thread),
            Some(std::thread::current().id())
        );
    }

    #[test]
    fn cpu_buffer_pool_reuses_and_bounds_buffers() {
        let pool = CpuBufferPool::default();
        let mut first = pool.take(1024);
        assert!(first.capacity() >= 1024);
        first.resize(1024, 0xAB);
        let original_ptr = first.as_ptr();
        pool.recycle(first);

        let reused = pool.take(512);
        assert_eq!(reused.len(), 0);
        assert_eq!(
            reused.as_ptr(),
            original_ptr,
            "expected pooled allocation reuse"
        );

        // Cap pool size and ignore oversized buffers.
        for _ in 0..(MAX_POOLED_BUFFERS + 3) {
            pool.recycle(Vec::with_capacity(256));
        }
        assert_eq!(lock_or_recover(&pool.buffers).len(), MAX_POOLED_BUFFERS);
        pool.recycle(Vec::with_capacity(MAX_POOLED_BUFFER_BYTES + 4096));
        assert_eq!(lock_or_recover(&pool.buffers).len(), MAX_POOLED_BUFFERS);
    }

    #[test]
    fn strided_cpu_frames_pack_tightly_into_pooled_buffer() {
        // Simulate an over-allocated backing store: width=4 (16 bytes/row),
        // height=3, stride=24 (8 trailing padding bytes per row).
        let mut raw = [0xDEu8; 24 * 3];
        for row in 0..3usize {
            for col in 0..16usize {
                raw[row * 24 + col] = (row as u8 * 16) + col as u8;
            }
        }
        let event = frame_event(
            SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED,
            4,
            3,
            24,
            raw.len(),
            raw.as_ptr(),
        );
        let pool = CpuBufferPool::default();
        let mut prealloc = Vec::with_capacity(64);
        let prealloc_ptr = prealloc.as_ptr();
        prealloc.push(1);
        pool.recycle(prealloc);

        // SAFETY: `event` selects the initialized `frame_ready` union arm and
        // its `pixels` pointer references `raw` for the duration of the call.
        let converted = unsafe { convert_event(&event, &pool) }.expect("valid strided frame");
        let EngineEvent::FrameReady {
            frame: FrameData::Cpu(cpu),
            ..
        } = converted
        else {
            panic!("expected Cpu frame");
        };
        assert_eq!(cpu.width, 4);
        assert_eq!(cpu.height, 3);
        assert_eq!(cpu.stride, 16);
        assert_eq!(cpu.pixels.len(), 48);
        assert_eq!(cpu.pixels.as_ptr(), prealloc_ptr);
        for row in 0..3usize {
            for col in 0..16usize {
                assert_eq!(cpu.pixels[row * 16 + col], (row as u8 * 16) + col as u8);
            }
        }
    }
}
