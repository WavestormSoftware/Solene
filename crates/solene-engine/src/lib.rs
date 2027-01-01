use std::fmt;
use std::sync::Arc;

mod memory_handle;
mod protocol;
#[cfg(test)]
mod protocol_tests;
pub mod wire;

/// Which engine this is, from `engine/pin.toml` and `engine/patches`.
pub mod build {
    pub const NAME: &str = "Ladybird";
    pub const VERSION: &str = env!("SOLENE_ENGINE_VERSION");
    pub const COMMIT: &str = env!("SOLENE_ENGINE_COMMIT");
    /// Without it, only pictures of pages are shown.
    pub const IS_REAL: bool = cfg!(feature = "real");

    /// What Solene changes in the engine, one per patch: `print to pdf`.
    pub fn patches() -> impl Iterator<Item = String> {
        env!("SOLENE_ENGINE_PATCHES")
            .split(',')
            .filter_map(|name| Some(name.split_once('-')?.1.replace('-', " ")))
    }
}

pub use protocol::*;

#[cfg(feature = "mock")]
pub mod mock;

#[cfg(feature = "real")]
pub mod real;

pub type WakeCallback = Box<dyn Fn() + Send + Sync + 'static>;

/// Callback returning an owned CPU pixel buffer to the engine's pool so steady-state
/// rendering avoids allocating and freeing multi-megabyte buffers on every frame.
pub type BufferRecycler = Arc<dyn Fn(Vec<u8>) + Send + Sync + 'static>;

impl ViewportSize {
    pub const fn new(width: u32, height: u32, scale: f32) -> Self {
        Self {
            width,
            height,
            scale,
        }
    }
}

impl FrameData {
    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            Self::Cpu(frame) => (frame.width, frame.height),
            Self::DmaBuf(frame) => (frame.painted_width, frame.painted_height),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineCapabilities {
    pub cpu_frames: bool,
    pub dmabuf_frames: bool,
    pub popups: bool,
    pub crash_events: bool,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRunning => write!(f, "engine is not running"),
            Self::Closed => write!(f, "engine is closed"),
            Self::InvalidView(view) => write!(f, "unknown view {view}"),
            Self::InvalidRequest(request) => write!(f, "unknown request {request}"),
            Self::Unsupported(message) => write!(f, "unsupported: {message}"),
            Self::Backend(message) => write!(f, "engine error: {message}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl MouseButton {
    pub const fn bit(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Primary => 1,
            Self::Middle => 2,
            Self::Secondary => 4,
            Self::Backward => 8,
            Self::Forward => 16,
        }
    }
}

impl PermissionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Camera => "camera",
            Self::Geolocation => "location",
            Self::Microphone => "microphone",
            Self::Notifications => "notifications",
        }
    }
}

pub trait Engine: Send + Sync {
    fn capabilities(&self) -> EngineCapabilities;

    fn send(&self, command: EngineCommand) -> Result<(), EngineError>;

    fn poll_event(&self) -> Option<EngineEvent>;

    fn drain_events(&self, max: usize) -> Vec<EngineEvent> {
        let mut events = Vec::new();
        for _ in 0..max {
            match self.poll_event() {
                Some(event) => events.push(event),
                None => break,
            }
        }
        events
    }

    fn set_wake_callback(&self, callback: Option<WakeCallback>);

    /// Optional callback for recycling owned CPU pixel buffers back to the engine.
    fn cpu_buffer_recycler(&self) -> Option<BufferRecycler> {
        None
    }

    fn shutdown(&self) -> Result<(), EngineError>;
}
