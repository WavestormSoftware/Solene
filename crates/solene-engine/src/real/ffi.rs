//! The C ABI of `bridge/include/solene_bridge.h`.
use std::ffi::{c_char, c_int, c_void};
use std::ptr;

pub(super) const BRIDGE_API_VERSION: u32 = 9;

pub(super) const STATUS_OK: i32 = 0;
pub(super) const STATUS_NOT_RUNNING: i32 = 1;
pub(super) const STATUS_CLOSED: i32 = 2;
pub(super) const STATUS_INVALID_REQUEST: i32 = 4;
pub(super) const STATUS_BACKEND_ERROR: i32 = 6;

pub(super) const FLAG_PRIVATE_PROFILE: u32 = 1;
pub(super) const MODE_NORMAL: i32 = 0;
pub(super) const MODE_SMOKE_TEST: i32 = 1;

#[repr(C)]
pub(super) struct SoleneBridge {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SoleneStr {
    pub(super) data: *const c_char,
    pub(super) len: usize,
}

impl SoleneStr {
    /// Borrows `value`, which must outlive the call it is passed to.
    pub(super) fn new(value: Option<&str>) -> Self {
        match value {
            Some(value) if !value.is_empty() => Self {
                data: value.as_ptr().cast(),
                len: value.len(),
            },
            _ => Self {
                data: ptr::null(),
                len: 0,
            },
        }
    }
}

#[repr(C)]
pub(super) struct SoleneBridgeOptions {
    pub(super) api_version: u32,
    pub(super) flags: u32,
    pub(super) protocol_hash: u64,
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

pub(super) type EventCallback = unsafe extern "C" fn(
    user_data: *mut c_void,
    message: *const u8,
    message_len: usize,
    fds: *const c_int,
    fd_count: usize,
    pixels: *const c_void,
    pixels_len: usize,
);

unsafe extern "C" {
    pub(super) fn solene_bridge_api_version() -> u32;
    pub(super) fn solene_bridge_protocol_hash() -> u64;
    pub(super) fn solene_bridge_create(
        options: *const SoleneBridgeOptions,
        callback: Option<EventCallback>,
        user_data: *mut c_void,
        out_bridge: *mut *mut SoleneBridge,
    ) -> i32;
    pub(super) fn solene_bridge_send(
        bridge: *mut SoleneBridge,
        message: *const u8,
        message_len: usize,
    ) -> i32;
    pub(super) fn solene_bridge_release_frame(
        bridge: *mut SoleneBridge,
        view_id: u64,
        frame_id: u64,
    ) -> i32;
    pub(super) fn solene_bridge_shutdown(bridge: *mut SoleneBridge) -> i32;
    pub(super) fn solene_bridge_destroy(bridge: *mut SoleneBridge);
}
