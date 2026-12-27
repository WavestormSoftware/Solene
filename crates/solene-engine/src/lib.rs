use solene_core::{FrameId, RequestId, ViewId};
use std::fmt;
use std::os::fd::OwnedFd;

#[cfg(feature = "mock")]
pub mod mock;

#[cfg(feature = "real")]
pub mod real;

pub type WakeCallback = Box<dyn Fn() + Send + Sync + 'static>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportSize {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl ViewportSize {
    pub const fn new(width: u32, height: u32, scale: f32) -> Self {
        Self {
            width,
            height,
            scale,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Bgra8888Premultiplied,
    Rgba8888Premultiplied,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuFrame {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: PixelFormat,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaBufPlane {
    pub object_index: u32,
    pub offset: u32,
    pub pitch: u32,
}

#[derive(Debug)]
pub struct DmaBufFrame {
    pub width: u32,
    pub height: u32,
    pub drm_format: u32,
    pub modifier: u64,
    pub objects: Vec<OwnedFd>,
    pub planes: Vec<DmaBufPlane>,
}

#[derive(Debug)]
pub enum FrameData {
    Cpu(CpuFrame),
    DmaBuf(DmaBufFrame),
}

impl FrameData {
    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            Self::Cpu(frame) => (frame.width, frame.height),
            Self::DmaBuf(frame) => (frame.width, frame.height),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    NotRunning,
    Closed,
    InvalidView(ViewId),
    InvalidRequest(RequestId),
    Unsupported(String),
    Backend(String),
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

#[derive(Debug, Clone, PartialEq)]
pub struct CreateViewOptions {
    pub url: String,
    pub viewport: ViewportSize,
    pub private: bool,
    pub opener: Option<ViewId>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineCommand {
    CreateView {
        request_id: RequestId,
        options: CreateViewOptions,
    },
    CloseView {
        request_id: RequestId,
        view_id: ViewId,
    },
    Navigate {
        request_id: RequestId,
        view_id: ViewId,
        url: String,
    },
    Reload {
        request_id: RequestId,
        view_id: ViewId,
    },
    Stop {
        request_id: RequestId,
        view_id: ViewId,
    },
    GoBack {
        request_id: RequestId,
        view_id: ViewId,
    },
    GoForward {
        request_id: RequestId,
        view_id: ViewId,
    },
    Resize {
        request_id: RequestId,
        view_id: ViewId,
        viewport: ViewportSize,
    },
    ReleaseFrame {
        request_id: RequestId,
        view_id: ViewId,
        frame_id: FrameId,
    },
    AnswerPopup {
        request_id: RequestId,
        popup_id: RequestId,
        accept: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineReply {
    Empty,
    ViewCreated { view_id: ViewId },
}

#[derive(Debug)]
pub enum EngineEvent {
    Reply {
        request_id: RequestId,
        reply: Result<EngineReply, EngineError>,
    },
    LoadStarted {
        view_id: ViewId,
        url: String,
    },
    UrlChanged {
        view_id: ViewId,
        url: String,
    },
    TitleChanged {
        view_id: ViewId,
        title: String,
    },
    LoadProgress {
        view_id: ViewId,
        progress: f32,
    },
    HistoryChanged {
        view_id: ViewId,
        can_go_back: bool,
        can_go_forward: bool,
    },
    LoadFinished {
        view_id: ViewId,
        url: String,
    },
    LoadFailed {
        view_id: ViewId,
        url: String,
        message: String,
    },
    FrameReady {
        view_id: ViewId,
        frame_id: FrameId,
        frame: FrameData,
    },
    Crashed {
        view_id: ViewId,
        reason: String,
    },
    PopupRequested {
        popup_id: RequestId,
        opener: Option<ViewId>,
        url: String,
    },
    ViewClosed {
        view_id: ViewId,
    },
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

    fn shutdown(&self) -> Result<(), EngineError>;
}
