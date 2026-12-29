//! Bridge event decoding, callback containment and CPU frame buffer pooling.
use super::ffi::*;
use crate::{
    AuthenticationRequest, AutocompleteEntry, AutocompleteSource, ContextMenuKind,
    ContextMenuRequested, CpuFrame, DownloadChange, DownloadEntry, DownloadStatus, EngineEvent,
    EngineReply, FilePickerRequest, FrameData, HistoryEntry, InputMethodState, PermissionKind,
    PermissionPromptKind, PermissionRequest,
};
use crate::{DmaBufFrame, DmaBufPlane};
use solene_core::{AuthId, DownloadPathId, FilePickerId, FrameId, PermissionId, RequestId, ViewId};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::os::fd::{BorrowedFd, OwnedFd};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) const MAX_POOLED_BUFFERS: usize = 4;
// Covers up to 4K 32-bit HiDPI frames (~33 MiB) without retaining unbounded memory
// after an outlier resize.
pub(super) const MAX_POOLED_BUFFER_BYTES: usize = 40 * 1024 * 1024;

#[derive(Default)]
pub(super) struct CpuBufferPool {
    pub(super) buffers: Mutex<Vec<Vec<u8>>>,
}

impl CpuBufferPool {
    pub(super) fn take(&self, min_len: usize) -> Vec<u8> {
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

    pub(super) fn recycle(&self, mut buffer: Vec<u8>) {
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

pub(super) struct CallbackState {
    pub(super) events: Mutex<VecDeque<EngineEvent>>,
    pub(super) wake: Mutex<Option<Arc<dyn Fn() + Send + Sync + 'static>>>,
    /// Raw `SoleneBridge` pointer stored after creation so the callback can
    /// release rejected frames through the bridge command queue.
    pub(super) handle: AtomicUsize,
    /// Thread id that invokes bridge callbacks; Drop defers destruction when
    /// it runs on this thread.
    pub(super) engine_thread: Mutex<Option<std::thread::ThreadId>>,
    /// Reusable CPU pixel buffers returned by the UI once Rune finishes reading them.
    pub(super) buffer_pool: Arc<CpuBufferPool>,
}

pub(super) fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Decode one bridge event.
///
/// # Safety
/// `event` must point to a valid bridge-populated `SoleneEvent`; its
/// `event_type` must match the active union member, and any string pointer in
/// that payload must point to initialized bytes valid for this call.
pub(super) unsafe fn convert_event(
    event: &SoleneEvent,
    pool: &CpuBufferPool,
) -> Option<EngineEvent> {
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
                    position: 0,
                    length: 0,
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
                if payload.frame_kind == SOLENE_FRAME_KIND_DMABUF {
                    // SAFETY: The union holds `frame.dmabuf` for a dma-buf frame.
                    let dmabuf = payload.frame.dmabuf;
                    if dmabuf.width == 0
                        || dmabuf.height == 0
                        || dmabuf.painted_width == 0
                        || dmabuf.painted_height == 0
                        || dmabuf.painted_width > dmabuf.width
                        || dmabuf.painted_height > dmabuf.height
                        || dmabuf.object_count == 0
                        || dmabuf.object_count > 4
                        || dmabuf.plane_count == 0
                        || dmabuf.plane_count > 4
                    {
                        return None;
                    }
                    if dmabuf.object_fds.is_null() || dmabuf.planes.is_null() {
                        return None;
                    }
                    // SAFETY: The bridge promises valid arrays for the callback.
                    let raw_fds =
                        std::slice::from_raw_parts(dmabuf.object_fds, dmabuf.object_count as usize);
                    let mut objects: Vec<OwnedFd> = Vec::with_capacity(raw_fds.len());
                    for &fd in raw_fds {
                        if fd < 0 {
                            return None;
                        }
                        // SAFETY: The bridge guarantees the fd is open for the
                        // duration of this callback; try_clone_to_owned dups it.
                        let borrowed = BorrowedFd::borrow_raw(fd);
                        objects.push(borrowed.try_clone_to_owned().ok()?);
                    }
                    // SAFETY: The bridge promises plane_count valid planes.
                    let raw_planes =
                        std::slice::from_raw_parts(dmabuf.planes, dmabuf.plane_count as usize);
                    let mut planes = Vec::with_capacity(raw_planes.len());
                    for plane in raw_planes {
                        if plane.object_index >= dmabuf.object_count {
                            return None;
                        }
                        planes.push(DmaBufPlane {
                            object_index: plane.object_index,
                            offset: plane.offset,
                            pitch: plane.pitch,
                        });
                    }
                    return Some(EngineEvent::FrameReady {
                        view_id: ViewId::new(payload.view_id),
                        frame_id: FrameId::new(payload.frame_id),
                        frame: FrameData::DmaBuf(DmaBufFrame {
                            width: dmabuf.width,
                            height: dmabuf.height,
                            painted_width: dmabuf.painted_width,
                            painted_height: dmabuf.painted_height,
                            drm_format: dmabuf.drm_format,
                            modifier: dmabuf.modifier,
                            objects,
                            planes,
                        }),
                    });
                }
                if payload.frame_kind != SOLENE_FRAME_KIND_CPU {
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
            SOLENE_EVENT_CLIPBOARD_READ_REQUESTED => {
                // SAFETY: The union holds `clipboard_read_requested` for this event type.
                let payload = event.data.clipboard_read_requested;
                Some(EngineEvent::ClipboardReadRequested {
                    read_id: solene_core::ClipboardReadId::new(payload.read_id),
                    view_id: ViewId::new(payload.view_id),
                })
            }
            SOLENE_EVENT_FIND_IN_PAGE => {
                let payload = event.data.find_in_page;
                Some(EngineEvent::FindInPageResult {
                    view_id: ViewId::new(payload.view_id),
                    current_match: payload.current_match,
                    total_matches: (payload.has_total != 0).then_some(payload.total_matches),
                })
            }
            SOLENE_EVENT_ZOOM_CHANGED => {
                let payload = event.data.zoom_changed;
                Some(EngineEvent::ZoomChanged {
                    view_id: ViewId::new(payload.view_id),
                    zoom: payload.zoom,
                })
            }
            SOLENE_EVENT_CONTEXT_MENU_REQUESTED => {
                let payload = event.data.context_menu_requested;
                let kind = match payload.kind {
                    0 => ContextMenuKind::Page,
                    1 => ContextMenuKind::Link,
                    2 => ContextMenuKind::Image,
                    3 => ContextMenuKind::Media,
                    _ => return None,
                };
                let opt = |value: SoleneStr| {
                    let text = copy_solene_str(value);
                    (!text.is_empty()).then_some(text)
                };
                Some(EngineEvent::ContextMenuRequested(ContextMenuRequested {
                    view_id: ViewId::new(payload.view_id),
                    kind,
                    x: payload.x,
                    y: payload.y,
                    is_editable: payload.is_editable != 0,
                    link_url: opt(payload.link_url),
                    page_url: opt(payload.page_url),
                    selected_text: opt(payload.selected_text),
                    image_can_be_copied: payload.image_can_be_copied != 0,
                    image_mime_type: opt(payload.image_mime_type),
                    has_media: payload.has_media != 0,
                    extension_menus_json: opt(payload.extension_menus_json),
                }))
            }
            SOLENE_EVENT_PERMISSION_REQUESTED => {
                let payload = event.data.permission_requested;
                let permission = match payload.permission {
                    0 => PermissionKind::Camera,
                    1 => PermissionKind::Geolocation,
                    2 => PermissionKind::Microphone,
                    3 => PermissionKind::Notifications,
                    _ => return None,
                };
                let kind = match payload.kind {
                    0 => PermissionPromptKind::Question,
                    1 => PermissionPromptKind::SystemDeniedNotice,
                    _ => return None,
                };
                Some(EngineEvent::PermissionRequested(PermissionRequest {
                    permission_id: PermissionId::new(payload.permission_id),
                    view_id: ViewId::new(payload.view_id),
                    permission,
                    kind,
                    is_file: payload.is_file != 0,
                    show_os_hint: payload.show_os_hint != 0,
                    origin: copy_solene_str(payload.origin),
                }))
            }
            SOLENE_EVENT_PERMISSION_CANCELLED => {
                let payload = event.data.permission_cancelled;
                Some(EngineEvent::PermissionCancelled {
                    permission_id: PermissionId::new(payload.permission_id),
                    view_id: ViewId::new(payload.view_id),
                })
            }
            SOLENE_EVENT_AUTH_REQUESTED => {
                let payload = event.data.auth_requested;
                Some(EngineEvent::AuthenticationRequested(
                    AuthenticationRequest {
                        auth_id: AuthId::new(payload.auth_id),
                        view_id: ViewId::new(payload.view_id),
                        url: copy_solene_str(payload.url),
                        navigates_top_level: payload.navigates_top_level != 0,
                    },
                ))
            }
            SOLENE_EVENT_AUTH_CANCELLED => {
                let payload = event.data.auth_cancelled;
                Some(EngineEvent::AuthenticationCancelled {
                    auth_id: AuthId::new(payload.auth_id),
                    view_id: ViewId::new(payload.view_id),
                })
            }
            SOLENE_EVENT_FILE_PICKER_REQUESTED => {
                let payload = event.data.file_picker_requested;
                Some(EngineEvent::FilePickerRequested(FilePickerRequest {
                    picker_id: FilePickerId::new(payload.picker_id),
                    view_id: ViewId::new(payload.view_id),
                    allow_multiple: payload.allow_multiple != 0,
                    accepted_types: copy_solene_str(payload.accepted_types),
                }))
            }
            SOLENE_EVENT_DOWNLOAD_PATH_REQUESTED => {
                let payload = event.data.download_path_requested;
                Some(EngineEvent::DownloadPathRequested {
                    path_id: DownloadPathId::new(payload.path_id),
                    suggested_path: copy_solene_str(payload.suggested_path),
                })
            }
            SOLENE_EVENT_DOWNLOAD_CHANGED => {
                let payload = event.data.download_changed;
                let change = match payload.change {
                    1 => DownloadChange::Added,
                    2 => DownloadChange::Updated,
                    3 => DownloadChange::Removed,
                    _ => return None,
                };
                let status = match payload.status {
                    0 => DownloadStatus::InProgress,
                    1 => DownloadStatus::Paused,
                    2 => DownloadStatus::Completed,
                    3 => DownloadStatus::Canceled,
                    4 => DownloadStatus::Failed,
                    _ => return None,
                };
                let error = copy_solene_str(payload.error);
                Some(EngineEvent::DownloadChanged {
                    change,
                    download: DownloadEntry {
                        id: payload.download_id,
                        url: copy_solene_str(payload.url),
                        destination: copy_solene_str(payload.destination),
                        status,
                        is_private: payload.is_private != 0,
                        downloaded_size: payload.downloaded_size,
                        total_size: (payload.total_size != 0).then_some(payload.total_size),
                        can_resume: payload.can_resume != 0,
                        can_retry: payload.can_retry != 0,
                        waiting_to_retry: payload.waiting_to_retry != 0,
                        error: (!error.is_empty()).then_some(error),
                    },
                })
            }
            SOLENE_EVENT_HISTORY_LIST => {
                let payload = event.data.history_list;
                if payload.entry_count > 10_000 {
                    return None;
                }
                if payload.entry_count > 0 && payload.entries.is_null() {
                    return None;
                }
                let raw = if payload.entry_count == 0 {
                    &[][..]
                } else {
                    // SAFETY: Bridge promises entry_count valid entries for this callback.
                    std::slice::from_raw_parts(payload.entries, payload.entry_count as usize)
                };
                let entries = raw
                    .iter()
                    .map(|entry| HistoryEntry {
                        url: copy_solene_str(entry.url),
                        title: copy_solene_str(entry.title),
                        visit_count: entry.visit_count,
                        last_visited_unix: entry.last_visited_unix,
                    })
                    .collect();
                Some(EngineEvent::HistoryListResult {
                    request_id: RequestId::new(payload.request_id),
                    entries,
                })
            }
            SOLENE_EVENT_AUTOCOMPLETE_RESULTS => {
                let payload = event.data.autocomplete_results;
                if payload.entry_count > 10_000 {
                    return None;
                }
                if payload.entry_count > 0 && payload.entries.is_null() {
                    return None;
                }
                let raw = if payload.entry_count == 0 {
                    &[][..]
                } else {
                    // SAFETY: Bridge promises entry_count valid entries for this callback.
                    std::slice::from_raw_parts(payload.entries, payload.entry_count as usize)
                };
                let entries = raw
                    .iter()
                    .map(|entry| AutocompleteEntry {
                        url: copy_solene_str(entry.url),
                        title: copy_solene_str(entry.title),
                        subtitle: copy_solene_str(entry.subtitle),
                        source: if entry.source == 1 {
                            AutocompleteSource::Search
                        } else {
                            AutocompleteSource::History
                        },
                    })
                    .collect();
                Some(EngineEvent::AutocompleteResults {
                    request_id: RequestId::new(payload.request_id),
                    entries,
                })
            }
            SOLENE_EVENT_SHUTDOWN_REQUESTED => Some(EngineEvent::ShutdownRequested),
            SOLENE_EVENT_EXTENSIONS_CHANGED => {
                // SAFETY: The union holds `extensions_changed` for this event type.
                let payload = event.data.extensions_changed;
                Some(EngineEvent::ExtensionsChanged {
                    change: payload.change,
                })
            }
            SOLENE_EVENT_EXTENSIONS_STATE => {
                // SAFETY: The union holds `extensions_state` for this event type.
                let payload = event.data.extensions_state;
                Some(EngineEvent::ExtensionsState {
                    request_id: RequestId::new(payload.request_id),
                    json: copy_solene_str(payload.json),
                })
            }
            SOLENE_EVENT_EXTENSION_INSTALL_PROMPT => {
                // SAFETY: The union holds `extension_install_prompt` for this event type.
                let payload = event.data.extension_install_prompt;
                Some(EngineEvent::ExtensionInstallPrompt {
                    prompt_id: payload.prompt_id,
                    json: copy_solene_str(payload.json),
                })
            }
            SOLENE_EVENT_EXTENSION_PERMISSION_PROMPT => {
                // SAFETY: The union holds `extension_permission_prompt` for this event type.
                let payload = event.data.extension_permission_prompt;
                Some(EngineEvent::ExtensionPermissionPrompt {
                    prompt_id: payload.prompt_id,
                    json: copy_solene_str(payload.json),
                })
            }
            SOLENE_EVENT_EXTENSION_PERMISSION_CLOSED => {
                // SAFETY: The union holds `extension_permission_closed` for this event type.
                let payload = event.data.extension_permission_closed;
                Some(EngineEvent::ExtensionPermissionClosed {
                    prompt_id: payload.prompt_id,
                })
            }
            SOLENE_EVENT_EXTENSION_NOTICE => {
                // SAFETY: The union holds `extension_notice` for this event type.
                let payload = event.data.extension_notice;
                Some(EngineEvent::ExtensionNotice {
                    title: copy_solene_str(payload.title),
                    text: copy_solene_str(payload.text),
                })
            }
            SOLENE_EVENT_EXTENSION_WINDOW_REQUEST => {
                // SAFETY: The union holds `extension_window_request` for this event type.
                let payload = event.data.extension_window_request;
                Some(EngineEvent::ExtensionWindowRequest {
                    request_id: payload.request_id,
                    json: copy_solene_str(payload.json),
                })
            }
            _ => None,
        }
    }
}

/// Extract `(view_id, frame_id)` from a rejected frame-ready event so the
/// callback can acknowledge it through `ReleaseFrame`.
///
/// # Safety
/// `event` must point to a valid bridge-populated `SoleneEvent`.
pub(super) unsafe fn rejected_frame_info(event: &SoleneEvent) -> Option<(u64, u64)> {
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
pub(super) unsafe extern "C" fn bridge_event_callback(
    user_data: *mut c_void,
    event: *const SoleneEvent,
) {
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
