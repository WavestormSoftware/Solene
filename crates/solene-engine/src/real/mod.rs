//! Real LibWebView bridge engine implementation.
//!
//! This module talks to `libsolene_bridge.so` through the pure C ABI in
//! `bridge/include/solene_bridge.h`. All `unsafe` in the crate lives here:
//! the FFI declarations, the event callback, and the handle lifetime.

use crate::{
    BufferRecycler, Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent,
    WakeCallback,
};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

mod commands;
mod events;
mod ffi;
#[cfg(test)]
mod tests;

use commands::send_command;
use events::{CallbackState, CpuBufferPool, bridge_event_callback, lock_or_recover};
use ffi::*;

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
    /// Private ephemeral profile: keep history/favicons in memory only.
    pub private_profile: bool,
    /// Enable GPU dma-buf presentation from engine startup.
    pub presentation_gpu_enabled: bool,
    /// Optional Linux DRM render node `(major, minor)` used by the UI GPU.
    pub presentation_render_node: Option<(u32, u32)>,
    /// Supported DRM format modifiers for `DRM_FORMAT_ARGB8888`.
    pub presentation_modifiers: Vec<u64>,
}

impl Default for RealEngineOptions {
    fn default() -> Self {
        Self {
            sdk_directory: None,
            profile_directory: None,
            mode: RealEngineMode::Normal,
            private_profile: false,
            presentation_gpu_enabled: false,
            presentation_render_node: None,
            presentation_modifiers: Vec::new(),
        }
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

        let (render_node_major, render_node_minor) =
            options.presentation_render_node.unwrap_or((0, 0));
        let presentation_modifier_count = u32::try_from(options.presentation_modifiers.len())
            .map_err(|_| {
                EngineError::Backend("too many presentation DRM format modifiers".to_string())
            })?;
        let presentation_modifiers_ptr = if options.presentation_modifiers.is_empty() {
            ptr::null()
        } else {
            options.presentation_modifiers.as_ptr()
        };

        let options_c = SoleneBridgeOptions {
            api_version: BRIDGE_API_VERSION,
            flags: if options.private_profile {
                SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE
            } else {
                0
            },
            sdk_directory: solene_str_from_str(sdk_directory.as_deref()),
            profile_directory: solene_str_from_str(profile_directory.as_deref()),
            mode,
            reserved: 0,
            presentation_gpu_enabled: u32::from(options.presentation_gpu_enabled),
            presentation_render_node_major: render_node_major,
            presentation_render_node_minor: render_node_minor,
            presentation_modifier_count,
            presentation_modifiers: presentation_modifiers_ptr,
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
            dmabuf_frames: true,
            popups: true,
            crash_events: true,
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

    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
        send_command(self.handle, command)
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
