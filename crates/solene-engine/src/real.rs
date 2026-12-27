//! Real LibWebView bridge engine implementation.
//!
//! This module talks to `libsolene_bridge.so` through the pure C ABI in
//! `bridge/include/solene_bridge.h`. All `unsafe` in the crate lives here:
//! the FFI declarations, the event callback, and the handle lifetime.

use crate::{
    CpuFrame, Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, EngineReply,
    FrameData, PixelFormat, WakeCallback,
};
use solene_core::{FrameId, RequestId, ViewId};
use std::collections::VecDeque;
use std::ffi::{c_char, c_void};
use std::path::PathBuf;
use std::ptr;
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

const SOLENE_FRAME_KIND_CPU: i32 = 1;
const SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED: i32 = 1;
const SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED: i32 = 2;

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
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoleneViewClosedEvent {
    view_id: u64,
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
}

#[repr(C)]
struct SoleneEvent {
    event_type: i32,
    data: SoleneEventData,
}

type SoleneEventCallback = Option<unsafe extern "C" fn(*mut c_void, *const SoleneEvent)>;

// SAFETY: These declarations mirror bridge/include/solene_bridge.h (API v1) exactly in names,
// calling convention, and types. Every call site in this module upholds the header's pointer,
// lifetime, and handle-ownership rules, and no panic may cross the C ABI boundary.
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
    fn solene_bridge_answer_popup(
        bridge: *mut SoleneBridge,
        request_id: u64,
        popup_id: u64,
        accept: i32,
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

struct CallbackState {
    events: Mutex<VecDeque<EngineEvent>>,
    wake: Mutex<Option<Arc<dyn Fn() + Send + Sync + 'static>>>,
}

fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn copy_solene_str(value: SoleneStr) -> String {
    if value.data.is_null() || value.len == 0 {
        return String::new();
    }
    if value.len > isize::MAX as usize {
        return String::new();
    }
    // SAFETY: The bridge promises that `data` points to `len` initialized
    // UTF-8 bytes that remain valid for the duration of the callback.
    let bytes = unsafe { std::slice::from_raw_parts(value.data.cast::<u8>(), value.len) };
    String::from_utf8_lossy(bytes).into_owned()
}

fn format_from_c(value: i32) -> Option<PixelFormat> {
    match value {
        SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED => Some(PixelFormat::Bgra8888Premultiplied),
        SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED => Some(PixelFormat::Rgba8888Premultiplied),
        _ => None,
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

fn convert_event(event: &SoleneEvent) -> Option<EngineEvent> {
    match event.event_type {
        SOLENE_EVENT_REPLY => {
            // SAFETY: For SOLENE_EVENT_REPLY the C union holds `reply`, and
            // every field of the payload is a plain Copy value.
            let payload = unsafe { event.data.reply };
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
            let payload = unsafe { event.data.load_started };
            Some(EngineEvent::LoadStarted {
                view_id: ViewId::new(payload.view_id),
                url: copy_solene_str(payload.url),
            })
        }
        SOLENE_EVENT_URL_CHANGED => {
            // SAFETY: The union holds `url_changed` for this event type.
            let payload = unsafe { event.data.url_changed };
            Some(EngineEvent::UrlChanged {
                view_id: ViewId::new(payload.view_id),
                url: copy_solene_str(payload.url),
            })
        }
        SOLENE_EVENT_TITLE_CHANGED => {
            // SAFETY: The union holds `title_changed` for this event type.
            let payload = unsafe { event.data.title_changed };
            Some(EngineEvent::TitleChanged {
                view_id: ViewId::new(payload.view_id),
                title: copy_solene_str(payload.title),
            })
        }
        SOLENE_EVENT_HISTORY_CHANGED => {
            // SAFETY: The union holds `history_changed` for this event type.
            let payload = unsafe { event.data.history_changed };
            Some(EngineEvent::HistoryChanged {
                view_id: ViewId::new(payload.view_id),
                can_go_back: payload.can_go_back != 0,
                can_go_forward: payload.can_go_forward != 0,
            })
        }
        SOLENE_EVENT_LOAD_PROGRESS => {
            // SAFETY: The union holds `load_progress` for this event type.
            let payload = unsafe { event.data.load_progress };
            Some(EngineEvent::LoadProgress {
                view_id: ViewId::new(payload.view_id),
                progress: payload.progress,
            })
        }
        SOLENE_EVENT_LOAD_FINISHED => {
            // SAFETY: The union holds `load_finished` for this event type.
            let payload = unsafe { event.data.load_finished };
            Some(EngineEvent::LoadFinished {
                view_id: ViewId::new(payload.view_id),
                url: copy_solene_str(payload.url),
            })
        }
        SOLENE_EVENT_LOAD_FAILED => {
            // SAFETY: The union holds `load_failed` for this event type.
            let payload = unsafe { event.data.load_failed };
            Some(EngineEvent::LoadFailed {
                view_id: ViewId::new(payload.view_id),
                url: copy_solene_str(payload.url),
                message: copy_solene_str(payload.message),
            })
        }
        SOLENE_EVENT_FRAME_READY => {
            // SAFETY: The union holds `frame_ready` for this event type.
            let payload = unsafe { event.data.frame_ready };
            if payload.frame_kind != SOLENE_FRAME_KIND_CPU {
                // Dma-buf frames are declared in the header for a later
                // version; API version 1 only emits CPU frames.
                return None;
            }
            // SAFETY: The union holds `frame.cpu` when frame_kind is CPU.
            let cpu = unsafe { payload.frame.cpu };
            let format = format_from_c(cpu.pixel_format)?;
            if cpu.width == 0 || cpu.height == 0 {
                return None;
            }
            let minimum_stride = cpu.width.checked_mul(4)?;
            if cpu.stride < minimum_stride {
                return None;
            }
            let expected_len = (cpu.stride as usize).checked_mul(cpu.height as usize)?;
            if cpu.pixels_len < expected_len || expected_len > isize::MAX as usize {
                return None;
            }
            if cpu.pixels.is_null() {
                return None;
            }
            // SAFETY: The bridge promises pixels points to pixels_len bytes
            // valid for the duration of this callback, and the geometry checks
            // above ensure stride * height fits in the buffer.
            let pixels = unsafe { std::slice::from_raw_parts(cpu.pixels, expected_len) }.to_vec();
            Some(EngineEvent::FrameReady {
                view_id: ViewId::new(payload.view_id),
                frame_id: FrameId::new(payload.frame_id),
                frame: FrameData::Cpu(CpuFrame {
                    width: cpu.width,
                    height: cpu.height,
                    stride: cpu.stride,
                    format,
                    pixels,
                }),
            })
        }
        SOLENE_EVENT_CRASHED => {
            // SAFETY: The union holds `crashed` for this event type.
            let payload = unsafe { event.data.crashed };
            Some(EngineEvent::Crashed {
                view_id: ViewId::new(payload.view_id),
                reason: copy_solene_str(payload.reason),
            })
        }
        SOLENE_EVENT_POPUP_REQUESTED => {
            // SAFETY: The union holds `popup_requested` for this event type.
            let payload = unsafe { event.data.popup_requested };
            Some(EngineEvent::PopupRequested {
                popup_id: RequestId::new(payload.popup_id),
                opener: (payload.opener != 0).then(|| ViewId::new(payload.opener)),
                url: copy_solene_str(payload.url),
            })
        }
        SOLENE_EVENT_VIEW_CLOSED => {
            // SAFETY: The union holds `view_closed` for this event type.
            let payload = unsafe { event.data.view_closed };
            Some(EngineEvent::ViewClosed {
                view_id: ViewId::new(payload.view_id),
            })
        }
        _ => None,
    }
}

// SAFETY: Called by the C bridge only with a non-null `user_data` pointing to the live
// CallbackState for this engine and a valid event pointer for the duration of the call.
unsafe extern "C" fn bridge_event_callback(user_data: *mut c_void, event: *const SoleneEvent) {
    if user_data.is_null() || event.is_null() {
        return;
    }
    // SAFETY: `user_data` is the pointer passed from RealEngine::with_options,
    // which keeps the Arc alive until after solene_bridge_destroy returns and
    // the bridge guarantees no callback runs after that.
    let state = unsafe { &*user_data.cast::<CallbackState>() };
    // SAFETY: The bridge passes a valid event pointer for the callback call.
    let event = unsafe { &*event };
    let Some(converted) = convert_event(event) else {
        return;
    };
    let wake = {
        let mut events = lock_or_recover(&state.events);
        events.push_back(converted);
        lock_or_recover(&state.wake).clone()
    };
    if let Some(wake) = wake {
        wake();
    }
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
    state: Arc<CallbackState>,
}

// SAFETY: The bridge handle is internally synchronized with its own mutex and
// engine thread; `send`, `poll_event` and `set_wake_callback` may be called
// from any thread. The handle is freed only in Drop, which has exclusive
// access, and CallbackState is protected by Mutex.
unsafe impl Send for RealEngine {}

// SAFETY: Same as Send; shared references only invoke thread-safe bridge
// calls and mutex-protected state.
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
        });
        let user_data = Arc::as_ptr(&state) as *mut c_void;
        let mut handle: *mut SoleneBridge = ptr::null_mut();
        // SAFETY: `options_c` holds pointers to `sdk_directory` and
        // `profile_directory` which outlive this call, and the bridge copies
        // the bytes before returning. `state` stays alive in the returned
        // RealEngine until after solene_bridge_destroy. `handle` and the
        // callback types match the C header.
        let status = unsafe {
            solene_bridge_create(
                &options_c,
                Some(bridge_event_callback),
                user_data,
                &mut handle,
            )
        };
        if status != SOLENE_STATUS_OK || handle.is_null() {
            let error = if status == SOLENE_STATUS_OK {
                EngineError::Backend("bridge returned a null handle".to_string())
            } else {
                error_from_status(status, 0, 0, "bridge failed to start".to_string())
            };
            return Err(error);
        }
        Ok(Self { handle, state })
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
                // SAFETY: `self.handle` is valid until Drop; `url_c` borrows
                // `url` for the call and the bridge copies its bytes before
                // returning; the remaining arguments are plain values.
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
                // SAFETY: The handle is valid until Drop and all arguments are
                // plain values.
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
                // SAFETY: The handle is valid until Drop; `url_c` borrows
                // `url` for the call and the bridge copies it before returning.
                let status = unsafe {
                    solene_bridge_navigate(self.handle, request_id.get(), view_id.get(), url_c)
                };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::Reload {
                request_id,
                view_id,
            } => {
                // SAFETY: The handle is valid until Drop and arguments are plain values.
                let status =
                    unsafe { solene_bridge_reload(self.handle, request_id.get(), view_id.get()) };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::Stop {
                request_id,
                view_id,
            } => {
                // SAFETY: The handle is valid until Drop and arguments are plain values.
                let status =
                    unsafe { solene_bridge_stop(self.handle, request_id.get(), view_id.get()) };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::GoBack {
                request_id,
                view_id,
            } => {
                // SAFETY: The handle is valid until Drop and arguments are plain values.
                let status =
                    unsafe { solene_bridge_go_back(self.handle, request_id.get(), view_id.get()) };
                check_sync(status, view_id.get(), request_id.get())
            }
            EngineCommand::GoForward {
                request_id,
                view_id,
            } => {
                // SAFETY: The handle is valid until Drop and arguments are plain values.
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
                // SAFETY: The handle is valid until Drop and arguments are plain values.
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
                // SAFETY: The handle is valid until Drop and arguments are plain values.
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
                // SAFETY: The handle is valid until Drop and arguments are plain values.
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
        }
    }

    fn poll_event(&self) -> Option<EngineEvent> {
        lock_or_recover(&self.state.events).pop_front()
    }

    fn set_wake_callback(&self, callback: Option<WakeCallback>) {
        let callback: Option<Arc<dyn Fn() + Send + Sync + 'static>> = callback.map(Arc::from);
        *lock_or_recover(&self.state.wake) = callback;
    }

    fn shutdown(&self) -> Result<(), EngineError> {
        // SAFETY: The handle is valid until Drop; solene_bridge_shutdown joins
        // the engine thread and may be called repeatedly.
        let status = unsafe { solene_bridge_shutdown(self.handle) };
        check_sync(status, 0, 0)
    }
}

impl Drop for RealEngine {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: The handle is owned by self and not used after this
            // call. solene_bridge_destroy shuts down and joins the engine
            // thread, and guarantees no callback runs after it returns, so
            // `self.state` can be dropped safely afterwards.
            unsafe { solene_bridge_destroy(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn c_abi_layout_matches_solene_bridge_h() {
        // Layouts checked against bridge/include/solene_bridge.h on x86-64 Linux.
        assert_eq!(size_of::<SoleneStr>(), 16);
        assert_eq!(size_of::<SoleneReplyEvent>(), 48);
        assert_eq!(offset_of!(SoleneReplyEvent, view_id), 8);
        assert_eq!(offset_of!(SoleneReplyEvent, created_view_id), 16);
        assert_eq!(offset_of!(SoleneReplyEvent, status), 24);
        assert_eq!(offset_of!(SoleneReplyEvent, message), 32);
        assert_eq!(size_of::<SoleneCpuFrame>(), 32);
        assert_eq!(size_of::<SoleneDmabufFrame>(), 48);
        assert_eq!(size_of::<SoleneFrameReadyEvent>(), 72);
        assert_eq!(size_of::<SoleneEvent>(), 80);
        assert_eq!(offset_of!(SoleneEvent, data), 8);
        assert_eq!(size_of::<SoleneBridgeOptions>(), 48);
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

        assert!(convert_event(&frame_event(valid_format, 4, 4, 16, 64, pixels)).is_some());
        assert!(convert_event(&frame_event(valid_format, 0, 4, 16, 64, pixels)).is_none());
        assert!(convert_event(&frame_event(valid_format, 4, 0, 16, 64, pixels)).is_none());
        assert!(convert_event(&frame_event(valid_format, 4, 4, 12, 64, pixels)).is_none());
        assert!(convert_event(&frame_event(valid_format, 4, 4, 16, 63, pixels)).is_none());
        assert!(convert_event(&frame_event(valid_format, u32::MAX, 1, 16, 64, pixels)).is_none());
        assert!(convert_event(&frame_event(valid_format, 4, 4, u32::MAX, 64, pixels)).is_none());
        assert!(convert_event(&frame_event(99, 4, 4, 16, 64, pixels)).is_none());
        assert!(
            convert_event(&frame_event(valid_format, 4, 4, 16, 64, std::ptr::null())).is_none()
        );
    }
}
