use solene_core::{ClipboardReadId, FrameId, RequestId, ViewId};
use std::fmt;
use std::os::fd::OwnedFd;
use std::sync::Arc;

#[cfg(feature = "mock")]
pub mod mock;

#[cfg(feature = "real")]
pub mod real;

pub type WakeCallback = Box<dyn Fn() + Send + Sync + 'static>;

/// Callback returning an owned CPU pixel buffer to the engine's pool so steady-state
/// rendering avoids allocating and freeing multi-megabyte buffers on every frame.
pub type BufferRecycler = Arc<dyn Fn(Vec<u8>) + Send + Sync + 'static>;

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
    /// Opaque BGRX8888; the unused X byte is ignored.
    Bgrx8888,
    /// Opaque RGBX8888; the unused X byte is ignored.
    Rgbx8888,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyModifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub super_key: bool,
    pub keypad: bool,
}

impl KeyModifiers {
    pub const fn bits(self) -> u32 {
        (if self.alt { 1 } else { 0 })
            | (if self.ctrl { 2 } else { 0 })
            | (if self.shift { 4 } else { 0 })
            | (if self.super_key { 8 } else { 0 })
            | (if self.keypad { 16 } else { 0 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEventType {
    Move,
    Down,
    Up,
    Leave,
    Cancel,
    Wheel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseButton {
    #[default]
    None,
    Primary,
    Middle,
    Secondary,
    Backward,
    Forward,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MouseButtons {
    pub primary: bool,
    pub middle: bool,
    pub secondary: bool,
    pub backward: bool,
    pub forward: bool,
}

impl MouseButtons {
    pub const fn bits(self) -> u32 {
        (if self.primary { 1 } else { 0 })
            | (if self.middle { 2 } else { 0 })
            | (if self.secondary { 4 } else { 0 })
            | (if self.backward { 8 } else { 0 })
            | (if self.forward { 16 } else { 0 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelPrecision {
    Discrete,
    Precise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollGesturePhase {
    None,
    Ongoing,
    Momentum,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerType {
    Mouse,
    Pen,
    Touch,
}

/// Mouse input in logical CSS pixels relative to the page viewport.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseInput {
    pub event_type: MouseEventType,
    pub x: f32,
    pub y: f32,
    pub button: MouseButton,
    pub buttons: MouseButtons,
    pub modifiers: KeyModifiers,
    pub click_count: i32,
    pub wheel_delta_x: f32,
    pub wheel_delta_y: f32,
    pub wheel_precision: WheelPrecision,
    pub scroll_phase: ScrollGesturePhase,
    pub pointer_type: PointerType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEventType {
    Down,
    Up,
}

/// Keyboard input. `key_code`, `physical_key` and `unmodified_key` are
/// Ladybird `Web::UIEvents::KeyCode` numeric values (0 = invalid).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInput {
    pub event_type: KeyEventType,
    pub modifiers: KeyModifiers,
    pub key_code: u32,
    pub physical_key: u32,
    pub unmodified_key: u32,
    pub code_point: u32,
    pub repeat: bool,
    pub should_insert_text: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextInputEvent {
    SetMarked(String),
    Commit {
        text: String,
        replacement_start: i32,
        replacement_length: i32,
    },
    Unmark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    None,
    Hidden,
    Arrow,
    Crosshair,
    IBeam,
    ResizeHorizontal,
    ResizeVertical,
    ResizeDiagonalTlbr,
    ResizeDiagonalBltr,
    ResizeColumn,
    ResizeRow,
    Hand,
    Help,
    OpenHand,
    Drag,
    DragCopy,
    DragLink,
    Move,
    Wait,
    Progress,
    Disallowed,
    Eyedropper,
    ZoomIn,
    ZoomOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    None,
    Text,
    Telephone,
    Url,
    Email,
    Numeric,
    Decimal,
    Search,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputMethodState {
    pub enabled: bool,
    pub sensitive: bool,
    pub cursor_position: i32,
    pub anchor_position: i32,
    /// Logical-pixel caret rectangle relative to the page viewport.
    pub caret_rect: Option<(f32, f32, f32, f32)>,
    pub input_mode: InputMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Alert,
    Confirm,
    Prompt,
}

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
    MouseInput {
        request_id: RequestId,
        view_id: ViewId,
        event: MouseInput,
    },
    KeyInput {
        request_id: RequestId,
        view_id: ViewId,
        event: KeyInput,
    },
    TextInput {
        request_id: RequestId,
        view_id: ViewId,
        event: TextInputEvent,
    },
    SetFocus {
        request_id: RequestId,
        view_id: ViewId,
        focused: bool,
    },
    SetVisible {
        request_id: RequestId,
        view_id: ViewId,
        visible: bool,
    },
    SetClipboardText {
        request_id: RequestId,
        text: String,
    },
    CopySelection {
        request_id: RequestId,
        view_id: ViewId,
    },
    CutSelection {
        request_id: RequestId,
        view_id: ViewId,
    },
    PasteFromClipboard {
        request_id: RequestId,
        view_id: ViewId,
    },
    AnswerDialog {
        request_id: RequestId,
        dialog_id: RequestId,
        accept: bool,
        text: Option<String>,
    },
    AnswerClipboardRead {
        request_id: RequestId,
        read_id: ClipboardReadId,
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
        activate: bool,
        is_popup: bool,
    },
    ViewClosed {
        view_id: ViewId,
    },
    CursorChanged {
        view_id: ViewId,
        cursor: CursorShape,
    },
    InputMethodStateChanged {
        view_id: ViewId,
        state: InputMethodState,
    },
    ClipboardChanged {
        view_id: ViewId,
        text: String,
    },
    DialogRequested {
        dialog_id: RequestId,
        view_id: ViewId,
        kind: DialogKind,
        message: String,
        default_text: String,
    },
    ClipboardReadRequested {
        read_id: ClipboardReadId,
        view_id: ViewId,
    },
    /// The engine host received a process termination signal (SIGINT/SIGTERM).
    /// The host should shut the application down through its normal quit path.
    ShutdownRequested,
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
