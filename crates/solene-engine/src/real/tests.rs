#![allow(unused_imports)]
use super::events::*;
use super::ffi::*;
use super::*;
use super::*;
use crate::FrameData;
use std::mem::{offset_of, size_of};
use std::panic::AssertUnwindSafe;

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
    assert_eq!(size_of::<SoleneDmabufFrame>(), 56);
    assert_eq!(offset_of!(SoleneDmabufFrame, width), 0);
    assert_eq!(offset_of!(SoleneDmabufFrame, height), 4);
    assert_eq!(offset_of!(SoleneDmabufFrame, drm_format), 8);
    assert_eq!(offset_of!(SoleneDmabufFrame, object_count), 12);
    assert_eq!(offset_of!(SoleneDmabufFrame, modifier), 16);
    assert_eq!(offset_of!(SoleneDmabufFrame, object_fds), 24);
    assert_eq!(offset_of!(SoleneDmabufFrame, planes), 32);
    assert_eq!(offset_of!(SoleneDmabufFrame, plane_count), 40);
    assert_eq!(offset_of!(SoleneDmabufFrame, reserved), 44);
    assert_eq!(offset_of!(SoleneDmabufFrame, painted_width), 48);
    assert_eq!(offset_of!(SoleneDmabufFrame, painted_height), 52);

    assert_eq!(size_of::<SoleneFrameReadyEvent>(), 80);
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

    assert_eq!(size_of::<SoleneClipboardReadRequestedEvent>(), 16);
    assert_eq!(offset_of!(SoleneClipboardReadRequestedEvent, read_id), 0);
    assert_eq!(offset_of!(SoleneClipboardReadRequestedEvent, view_id), 8);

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

    assert_eq!(size_of::<SoleneFindInPageEvent>(), 24);
    assert_eq!(offset_of!(SoleneFindInPageEvent, view_id), 0);
    assert_eq!(offset_of!(SoleneFindInPageEvent, current_match), 8);
    assert_eq!(offset_of!(SoleneFindInPageEvent, has_total), 12);
    assert_eq!(offset_of!(SoleneFindInPageEvent, total_matches), 16);
    assert_eq!(offset_of!(SoleneFindInPageEvent, reserved), 20);
    assert_eq!(size_of::<SoleneZoomChangedEvent>(), 16);
    assert_eq!(offset_of!(SoleneZoomChangedEvent, view_id), 0);
    assert_eq!(offset_of!(SoleneZoomChangedEvent, zoom), 8);
    assert_eq!(size_of::<SoleneContextMenuRequestedEvent>(), 112);
    assert_eq!(offset_of!(SoleneContextMenuRequestedEvent, view_id), 0);
    assert_eq!(offset_of!(SoleneContextMenuRequestedEvent, kind), 8);
    assert_eq!(offset_of!(SoleneContextMenuRequestedEvent, is_editable), 12);
    assert_eq!(offset_of!(SoleneContextMenuRequestedEvent, x), 16);
    assert_eq!(offset_of!(SoleneContextMenuRequestedEvent, y), 20);
    assert_eq!(
        offset_of!(SoleneContextMenuRequestedEvent, image_can_be_copied),
        24
    );
    assert_eq!(offset_of!(SoleneContextMenuRequestedEvent, has_media), 28);
    assert_eq!(offset_of!(SoleneContextMenuRequestedEvent, link_url), 32);
    assert_eq!(offset_of!(SoleneContextMenuRequestedEvent, page_url), 48);
    assert_eq!(
        offset_of!(SoleneContextMenuRequestedEvent, selected_text),
        64
    );
    assert_eq!(
        offset_of!(SoleneContextMenuRequestedEvent, image_mime_type),
        80
    );
    assert_eq!(
        offset_of!(SoleneContextMenuRequestedEvent, extension_menus_json),
        96
    );
    assert_eq!(size_of::<SolenePermissionRequestedEvent>(), 48);
    assert_eq!(offset_of!(SolenePermissionRequestedEvent, permission_id), 0);
    assert_eq!(offset_of!(SolenePermissionRequestedEvent, view_id), 8);
    assert_eq!(offset_of!(SolenePermissionRequestedEvent, permission), 16);
    assert_eq!(offset_of!(SolenePermissionRequestedEvent, kind), 20);
    assert_eq!(offset_of!(SolenePermissionRequestedEvent, is_file), 24);
    assert_eq!(offset_of!(SolenePermissionRequestedEvent, show_os_hint), 28);
    assert_eq!(offset_of!(SolenePermissionRequestedEvent, origin), 32);
    assert_eq!(size_of::<SolenePermissionCancelledEvent>(), 16);
    assert_eq!(offset_of!(SolenePermissionCancelledEvent, permission_id), 0);
    assert_eq!(offset_of!(SolenePermissionCancelledEvent, view_id), 8);
    assert_eq!(size_of::<SoleneAuthRequestedEvent>(), 40);
    assert_eq!(offset_of!(SoleneAuthRequestedEvent, auth_id), 0);
    assert_eq!(offset_of!(SoleneAuthRequestedEvent, view_id), 8);
    assert_eq!(
        offset_of!(SoleneAuthRequestedEvent, navigates_top_level),
        16
    );
    assert_eq!(offset_of!(SoleneAuthRequestedEvent, reserved), 20);
    assert_eq!(offset_of!(SoleneAuthRequestedEvent, url), 24);
    assert_eq!(size_of::<SoleneAuthCancelledEvent>(), 16);
    assert_eq!(offset_of!(SoleneAuthCancelledEvent, auth_id), 0);
    assert_eq!(offset_of!(SoleneAuthCancelledEvent, view_id), 8);
    assert_eq!(size_of::<SoleneFilePickerRequestedEvent>(), 40);
    assert_eq!(offset_of!(SoleneFilePickerRequestedEvent, picker_id), 0);
    assert_eq!(offset_of!(SoleneFilePickerRequestedEvent, view_id), 8);
    assert_eq!(
        offset_of!(SoleneFilePickerRequestedEvent, allow_multiple),
        16
    );
    assert_eq!(offset_of!(SoleneFilePickerRequestedEvent, reserved), 20);
    assert_eq!(
        offset_of!(SoleneFilePickerRequestedEvent, accepted_types),
        24
    );
    assert_eq!(size_of::<SoleneDownloadPathRequestedEvent>(), 24);
    assert_eq!(offset_of!(SoleneDownloadPathRequestedEvent, path_id), 0);
    assert_eq!(
        offset_of!(SoleneDownloadPathRequestedEvent, suggested_path),
        8
    );
    assert_eq!(size_of::<SoleneDownloadEvent>(), 96);
    assert_eq!(offset_of!(SoleneDownloadEvent, download_id), 0);
    assert_eq!(offset_of!(SoleneDownloadEvent, change), 8);
    assert_eq!(offset_of!(SoleneDownloadEvent, status), 12);
    assert_eq!(offset_of!(SoleneDownloadEvent, is_private), 16);
    assert_eq!(offset_of!(SoleneDownloadEvent, can_resume), 20);
    assert_eq!(offset_of!(SoleneDownloadEvent, can_retry), 24);
    assert_eq!(offset_of!(SoleneDownloadEvent, waiting_to_retry), 28);
    assert_eq!(offset_of!(SoleneDownloadEvent, downloaded_size), 32);
    assert_eq!(offset_of!(SoleneDownloadEvent, total_size), 40);
    assert_eq!(offset_of!(SoleneDownloadEvent, url), 48);
    assert_eq!(offset_of!(SoleneDownloadEvent, destination), 64);
    assert_eq!(offset_of!(SoleneDownloadEvent, error), 80);
    assert_eq!(size_of::<SoleneHistoryEntry>(), 48);
    assert_eq!(offset_of!(SoleneHistoryEntry, url), 0);
    assert_eq!(offset_of!(SoleneHistoryEntry, title), 16);
    assert_eq!(offset_of!(SoleneHistoryEntry, visit_count), 32);
    assert_eq!(offset_of!(SoleneHistoryEntry, last_visited_unix), 40);
    assert_eq!(size_of::<SoleneHistoryListEvent>(), 24);
    assert_eq!(offset_of!(SoleneHistoryListEvent, request_id), 0);
    assert_eq!(offset_of!(SoleneHistoryListEvent, entry_count), 8);
    assert_eq!(offset_of!(SoleneHistoryListEvent, reserved), 12);
    assert_eq!(offset_of!(SoleneHistoryListEvent, entries), 16);
    assert_eq!(size_of::<SoleneAutocompleteEntry>(), 56);
    assert_eq!(offset_of!(SoleneAutocompleteEntry, url), 0);
    assert_eq!(offset_of!(SoleneAutocompleteEntry, title), 16);
    assert_eq!(offset_of!(SoleneAutocompleteEntry, subtitle), 32);
    assert_eq!(offset_of!(SoleneAutocompleteEntry, source), 48);
    assert_eq!(offset_of!(SoleneAutocompleteEntry, reserved), 52);
    assert_eq!(size_of::<SoleneAutocompleteResultsEvent>(), 24);
    assert_eq!(offset_of!(SoleneAutocompleteResultsEvent, request_id), 0);
    assert_eq!(offset_of!(SoleneAutocompleteResultsEvent, entry_count), 8);
    assert_eq!(offset_of!(SoleneAutocompleteResultsEvent, reserved), 12);
    assert_eq!(offset_of!(SoleneAutocompleteResultsEvent, entries), 16);

    assert_eq!(size_of::<SoleneExtensionsChangedEvent>(), 8);
    assert_eq!(offset_of!(SoleneExtensionsChangedEvent, change), 0);
    assert_eq!(size_of::<SoleneExtensionsStateEvent>(), 24);
    assert_eq!(offset_of!(SoleneExtensionsStateEvent, request_id), 0);
    assert_eq!(offset_of!(SoleneExtensionsStateEvent, json), 8);
    assert_eq!(size_of::<SoleneExtensionPromptEvent>(), 24);
    assert_eq!(offset_of!(SoleneExtensionPromptEvent, prompt_id), 0);
    assert_eq!(offset_of!(SoleneExtensionPromptEvent, json), 8);
    assert_eq!(size_of::<SoleneExtensionPermissionClosedEvent>(), 16);
    assert_eq!(size_of::<SoleneExtensionNoticeEvent>(), 32);
    assert_eq!(size_of::<SoleneExtensionWindowRequestEvent>(), 24);
    assert_eq!(offset_of!(SoleneExtensionWindowRequestEvent, request_id), 0);
    assert_eq!(offset_of!(SoleneExtensionWindowRequestEvent, json), 8);

    assert_eq!(size_of::<SoleneEvent>(), 120);
    assert_eq!(offset_of!(SoleneEvent, event_type), 0);
    assert_eq!(offset_of!(SoleneEvent, data), 8);

    assert_eq!(size_of::<SoleneBridgeOptions>(), 72);
    assert_eq!(offset_of!(SoleneBridgeOptions, api_version), 0);
    assert_eq!(offset_of!(SoleneBridgeOptions, flags), 4);
    assert_eq!(offset_of!(SoleneBridgeOptions, sdk_directory), 8);
    assert_eq!(offset_of!(SoleneBridgeOptions, profile_directory), 24);
    assert_eq!(offset_of!(SoleneBridgeOptions, mode), 40);
    assert_eq!(offset_of!(SoleneBridgeOptions, reserved), 44);
    assert_eq!(
        offset_of!(SoleneBridgeOptions, presentation_gpu_enabled),
        48
    );
    assert_eq!(
        offset_of!(SoleneBridgeOptions, presentation_render_node_major),
        52
    );
    assert_eq!(
        offset_of!(SoleneBridgeOptions, presentation_render_node_minor),
        56
    );
    assert_eq!(
        offset_of!(SoleneBridgeOptions, presentation_modifier_count),
        60
    );
    assert_eq!(offset_of!(SoleneBridgeOptions, presentation_modifiers), 64);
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
