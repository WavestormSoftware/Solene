use super::events::*;
use super::ffi::*;
use super::frames::*;
use super::*;
use crate::{CpuFrame, DmaBufFrame, DmaBufPlane, FrameData, PixelFormat};
use solene_core::{FrameId, ViewId};
use std::fs::File;
use std::mem::{offset_of, size_of};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::panic::AssertUnwindSafe;

#[test]
fn c_abi_layout_matches_solene_bridge_h() {
    // Layouts of bridge/include/solene_bridge.h on x86-64 Linux.
    assert_eq!(size_of::<SoleneStr>(), 16);
    assert_eq!(offset_of!(SoleneStr, data), 0);
    assert_eq!(offset_of!(SoleneStr, len), 8);

    assert_eq!(size_of::<SoleneBridgeOptions>(), 80);
    assert_eq!(offset_of!(SoleneBridgeOptions, api_version), 0);
    assert_eq!(offset_of!(SoleneBridgeOptions, flags), 4);
    assert_eq!(offset_of!(SoleneBridgeOptions, protocol_hash), 8);
    assert_eq!(offset_of!(SoleneBridgeOptions, sdk_directory), 16);
    assert_eq!(offset_of!(SoleneBridgeOptions, profile_directory), 32);
    assert_eq!(offset_of!(SoleneBridgeOptions, mode), 48);
    assert_eq!(offset_of!(SoleneBridgeOptions, reserved), 52);
    assert_eq!(
        offset_of!(SoleneBridgeOptions, presentation_gpu_enabled),
        56
    );
    assert_eq!(
        offset_of!(SoleneBridgeOptions, presentation_render_node_major),
        60
    );
    assert_eq!(
        offset_of!(SoleneBridgeOptions, presentation_render_node_minor),
        64
    );
    assert_eq!(
        offset_of!(SoleneBridgeOptions, presentation_modifier_count),
        68
    );
    assert_eq!(offset_of!(SoleneBridgeOptions, presentation_modifiers), 72);
}

#[test]
fn library_was_built_from_the_same_schema() {
    // SAFETY: These take nothing and return a constant.
    let (api_version, hash) =
        unsafe { (solene_bridge_api_version(), solene_bridge_protocol_hash()) };
    assert_eq!((api_version, hash), (BRIDGE_API_VERSION, PROTOCOL_HASH));
}

fn cpu_frame(width: u32, height: u32, stride: u32) -> FrameData {
    FrameData::Cpu(CpuFrame {
        width,
        height,
        stride,
        format: PixelFormat::Bgra8888Premultiplied,
        pixels: Vec::new(),
    })
}

fn dmabuf_frame() -> DmaBufFrame {
    DmaBufFrame {
        width: 64,
        height: 32,
        painted_width: 60,
        painted_height: 30,
        drm_format: 0x3432_5241,
        modifier: 0,
        objects: Vec::new(),
        planes: vec![DmaBufPlane {
            object_index: 0,
            offset: 0,
            pitch: 256,
        }],
    }
}

#[test]
fn invalid_cpu_frame_geometry_is_rejected() {
    let buffer = [0u8; 64];
    let pool = CpuBufferPool::default();
    let accepts = |width, height, stride, pixels: &[u8]| {
        attach(&mut cpu_frame(width, height, stride), &[], pixels, &pool).is_some()
    };

    assert!(accepts(4, 4, 16, &buffer));
    assert!(!accepts(0, 4, 16, &buffer));
    assert!(!accepts(4, 0, 16, &buffer));
    assert!(!accepts(4, 4, 12, &buffer));
    assert!(!accepts(4, 4, 16, &buffer[..63]));
    assert!(!accepts(u32::MAX, 1, 16, &buffer));
    assert!(!accepts(4, 4, u32::MAX, &buffer));
    assert!(!accepts(4, 4, 16, &[]));
}

#[test]
fn invalid_dmabuf_geometry_is_rejected() {
    let file = File::open("/dev/null").unwrap();
    let fd = file.as_fd();
    let pool = CpuBufferPool::default();
    let accepts = |change: fn(&mut DmaBufFrame), fds: &[BorrowedFd<'_>]| {
        let mut frame = dmabuf_frame();
        change(&mut frame);
        attach(&mut FrameData::DmaBuf(frame), fds, &[], &pool).is_some()
    };

    assert!(accepts(|_| (), &[fd]));
    assert!(!accepts(|_| (), &[]));
    assert!(!accepts(|_| (), &[fd; 5]));
    assert!(!accepts(|frame| frame.width = 0, &[fd]));
    assert!(!accepts(|frame| frame.painted_width = 0, &[fd]));
    assert!(!accepts(|frame| frame.painted_width = 65, &[fd]));
    assert!(!accepts(|frame| frame.painted_height = 33, &[fd]));
    assert!(!accepts(|frame| frame.planes.clear(), &[fd]));
    assert!(!accepts(
        |frame| frame.planes = vec![frame.planes[0]; 5],
        &[fd]
    ));
    assert!(!accepts(|frame| frame.planes[0].object_index = 1, &[fd]));
}

#[test]
fn dmabuf_frames_own_a_duplicate_of_each_descriptor() {
    let file = File::open("/dev/null").unwrap();
    let mut frame = FrameData::DmaBuf(dmabuf_frame());
    let pool = CpuBufferPool::default();
    attach(&mut frame, &[file.as_fd()], &[], &pool).unwrap();
    let FrameData::DmaBuf(frame) = frame else {
        unreachable!()
    };
    assert_eq!(frame.objects.len(), 1);
    assert_ne!(frame.objects[0].as_raw_fd(), file.as_raw_fd());
}

/// Runs the callback the way the bridge does.
fn deliver(state: &Arc<CallbackState>, event: &EngineEvent, fds: &[i32], pixels: &[u8]) {
    let mut message = Vec::new();
    event.encode(&mut message);
    let user_data = Arc::as_ptr(state).cast_mut().cast::<c_void>();
    // SAFETY: `state`, `message`, `fds` and `pixels` outlive the call, and the
    // tests only pass open descriptors or negative ones.
    unsafe {
        bridge_event_callback(
            user_data,
            message.as_ptr(),
            message.len(),
            fds.as_ptr(),
            fds.len(),
            pixels.as_ptr().cast(),
            pixels.len(),
        );
    }
}

fn frame_ready(frame: FrameData) -> EngineEvent {
    EngineEvent::FrameReady {
        view_id: ViewId::new(7),
        frame_id: FrameId::new(42),
        frame,
    }
}

#[test]
fn callback_delivers_frames_and_drops_unusable_ones() {
    let state = Arc::new(CallbackState::default());
    let pixels = [9u8; 64];
    deliver(&state, &frame_ready(cpu_frame(4, 4, 12)), &[], &pixels);
    deliver(
        &state,
        &frame_ready(cpu_frame(4, 4, 16)),
        &[],
        &pixels[..63],
    );
    let dmabuf = || frame_ready(FrameData::DmaBuf(dmabuf_frame()));
    deliver(&state, &dmabuf(), &[-1], &[]);
    assert!(lock_or_recover(&state.events).is_empty());

    deliver(&state, &frame_ready(cpu_frame(4, 4, 16)), &[], &pixels);
    let file = File::open("/dev/null").unwrap();
    deliver(&state, &dmabuf(), &[file.as_raw_fd()], &[]);
    let mut events = lock_or_recover(&state.events);
    assert!(matches!(
        events.pop_front(),
        Some(EngineEvent::FrameReady { view_id, frame_id, frame: FrameData::Cpu(frame) })
            if view_id == ViewId::new(7) && frame_id == FrameId::new(42) && frame.pixels == pixels
    ));
    assert!(matches!(
        events.pop_front(),
        Some(EngineEvent::FrameReady {
            frame: FrameData::DmaBuf(_),
            ..
        })
    ));
}

#[test]
fn callback_ignores_messages_that_do_not_decode() {
    let state = Arc::new(CallbackState::default());
    let user_data = Arc::as_ptr(&state).cast_mut().cast::<c_void>();
    let message = [0xFFu8; 3];
    // SAFETY: `state` and `message` outlive the calls; the null pointers come
    // with a length of 0 or are the null user data the callback allows.
    unsafe {
        bridge_event_callback(
            user_data,
            message.as_ptr(),
            3,
            ptr::null(),
            0,
            ptr::null(),
            0,
        );
        bridge_event_callback(user_data, ptr::null(), 0, ptr::null(), 0, ptr::null(), 0);
        bridge_event_callback(
            ptr::null_mut(),
            message.as_ptr(),
            3,
            ptr::null(),
            0,
            ptr::null(),
            0,
        );
    }
    assert!(lock_or_recover(&state.events).is_empty());
}

#[test]
fn callback_contains_wake_panics_and_still_delivers_events() {
    let state = Arc::new(CallbackState::default());
    *lock_or_recover(&state.wake) = Some(Arc::new(|| panic!("wake callback panicked")));

    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        deliver(&state, &EngineEvent::ShutdownRequested, &[], &[]);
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
    // 4 pixels (16 bytes) a row in a store with 24 bytes a row.
    let mut raw = [0xDEu8; 24 * 3];
    for row in 0..3usize {
        for col in 0..16usize {
            raw[row * 24 + col] = (row as u8 * 16) + col as u8;
        }
    }
    let pool = CpuBufferPool::default();
    let kept = Vec::with_capacity(64);
    let kept_ptr = kept.as_ptr();
    pool.recycle(kept);

    let mut frame = cpu_frame(4, 3, 24);
    attach(&mut frame, &[], &raw, &pool).expect("valid strided frame");
    let FrameData::Cpu(cpu) = frame else {
        unreachable!()
    };
    assert_eq!((cpu.width, cpu.height, cpu.stride), (4, 3, 16));
    assert_eq!(cpu.pixels.as_ptr(), kept_ptr);
    let expected: Vec<u8> = (0..48).collect();
    assert_eq!(cpu.pixels, expected);
}
