//! The bridge's event callback.
use super::ffi::{SoleneBridge, solene_bridge_release_frame};
use super::frames::{self, CpuBufferPool};
use super::lock_or_recover;
use crate::EngineEvent;
use crate::memory_handle::BorrowedFd;
use std::collections::VecDeque;
use std::ffi::{c_int, c_void};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

type Wake = Arc<dyn Fn() + Send + Sync + 'static>;

#[derive(Default)]
pub(super) struct CallbackState {
    pub(super) events: Mutex<VecDeque<EngineEvent>>,
    pub(super) wake: Mutex<Option<Wake>>,
    /// The bridge, once it is created, so the callback can give unusable
    /// frames back.
    pub(super) handle: AtomicPtr<SoleneBridge>,
    /// The thread that runs the callback. Drop must not join it from itself.
    pub(super) engine_thread: Mutex<Option<ThreadId>>,
    /// Pixel buffers the UI is done with.
    pub(super) buffer_pool: Arc<CpuBufferPool>,
}

impl CallbackState {
    fn receive(&self, message: &[u8], fds: &[BorrowedFd<'_>], pixels: &[u8]) {
        let mut event = match EngineEvent::decode(message) {
            Ok(event) => event,
            Err(error) => {
                // Both sides checked the same schema hash, so this is a bug.
                eprintln!("solene: dropped an engine event: {error}");
                return;
            }
        };
        if let EngineEvent::FrameReady {
            view_id,
            frame_id,
            frame,
        } = &mut event
            && frames::attach(frame, fds, pixels, &self.buffer_pool).is_none()
        {
            self.release_frame(view_id.get(), frame_id.get());
            return;
        }
        lock_or_recover(&self.events).push_back(event);
        let wake = lock_or_recover(&self.wake).clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    fn release_frame(&self, view_id: u64, frame_id: u64) {
        let handle = self.handle.load(Ordering::Acquire);
        if !handle.is_null() {
            // SAFETY: The callback only runs while the bridge is alive, and
            // this call only queues work.
            unsafe { solene_bridge_release_frame(handle, view_id, frame_id) };
        }
    }
}

/// # Safety
/// A non-null `data` must point to `len` initialized values that stay valid
/// and unchanged for `'a`.
unsafe fn borrow<'a, T>(data: *const T, len: usize) -> &'a [T] {
    if data.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: Promised by the caller.
    unsafe { std::slice::from_raw_parts(data, len) }
}

/// Runs on the engine thread. Panics stop here: they must not unwind into C++.
///
/// # Safety
/// `user_data` is null or a live `CallbackState`; the other pointers and
/// lengths describe memory and open descriptors valid for this call.
pub(super) unsafe extern "C" fn bridge_event_callback(
    user_data: *mut c_void,
    message: *const u8,
    message_len: usize,
    fds: *const c_int,
    fd_count: usize,
    pixels: *const c_void,
    pixels_len: usize,
) {
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `RealEngine` keeps a strong reference for the C side until
        // the bridge is destroyed.
        let Some(state) = (unsafe { user_data.cast::<CallbackState>().as_ref() }) else {
            return;
        };
        *lock_or_recover(&state.engine_thread) = Some(std::thread::current().id());
        // SAFETY: The bridge passes valid pointers and lengths for this call.
        let (message, fds, pixels) = unsafe {
            (
                borrow(message, message_len),
                borrow(fds, fd_count),
                borrow(pixels.cast::<u8>(), pixels_len),
            )
        };
        #[cfg(not(unix))]
        let fds: Vec<BorrowedFd<'_>> = {
            let _ = fds;
            Vec::new()
        };
        #[cfg(unix)]
        let fds: Vec<_> = fds
            .iter()
            .filter(|fd| **fd >= 0)
            // SAFETY: The bridge passes descriptors that stay open for this
            // call, and -1 was filtered out.
            .map(|fd| unsafe { BorrowedFd::borrow_raw(*fd) })
            .collect();
        state.receive(message, &fds, pixels);
    }));
}
