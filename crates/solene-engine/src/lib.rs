use solene_core::{
    AuthId, ClipboardReadId, DownloadPathId, FilePickerId, FrameId, PermissionId, RequestId, ViewId,
};
use std::fmt;
use std::os::fd::OwnedFd;
use std::sync::Arc;

#[cfg(feature = "mock")]
pub mod mock;
mod route;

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
    /// Full allocated buffer width (matches plane pitches and DRM modifier).
    pub width: u32,
    /// Full allocated buffer height (matches plane pitches and DRM modifier).
    pub height: u32,
    /// Painted viewport width inside `0..=width` for clean-aperture cropping.
    pub painted_width: u32,
    /// Painted viewport height inside `0..=height` for clean-aperture cropping.
    pub painted_height: u32,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuKind {
    Page,
    Link,
    Image,
    Media,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContextMenuRequested {
    pub view_id: ViewId,
    pub kind: ContextMenuKind,
    pub x: i32,
    pub y: i32,
    pub is_editable: bool,
    pub link_url: Option<String>,
    pub page_url: Option<String>,
    pub selected_text: Option<String>,
    pub image_can_be_copied: bool,
    pub image_mime_type: Option<String>,
    pub has_media: bool,
    pub extension_menus_json: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuAction {
    CopyImage,
    MediaTogglePlay,
    MediaToggleMute,
    MediaToggleControls,
    MediaToggleLoop,
    MediaToggleStatistics,
    MediaTogglePictureInPicture,
    MediaToggleFullscreen,
    SelectAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    Camera,
    Geolocation,
    Microphone,
    Notifications,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionPromptKind {
    Question,
    SystemDeniedNotice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionOutcome {
    AllowAlways,
    AllowOnce,
    Block,
    Dismissed,
    Ignored,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRequest {
    pub permission_id: PermissionId,
    pub view_id: ViewId,
    pub permission: PermissionKind,
    pub kind: PermissionPromptKind,
    pub is_file: bool,
    pub show_os_hint: bool,
    pub origin: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticationRequest {
    pub auth_id: AuthId,
    pub view_id: ViewId,
    pub url: String,
    pub navigates_top_level: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePickerRequest {
    pub picker_id: FilePickerId,
    pub view_id: ViewId,
    pub allow_multiple: bool,
    pub accepted_types: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatus {
    InProgress,
    Paused,
    Completed,
    Canceled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadChange {
    Added,
    Updated,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadAction {
    Cancel,
    Pause,
    Resume,
    Retry,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadEntry {
    pub id: u64,
    pub url: String,
    pub destination: String,
    pub status: DownloadStatus,
    pub is_private: bool,
    pub downloaded_size: u64,
    pub total_size: Option<u64>,
    pub can_resume: bool,
    pub can_retry: bool,
    pub waiting_to_retry: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visit_count: i64,
    pub last_visited_unix: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutocompleteSource {
    History,
    Search,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocompleteEntry {
    pub url: String,
    pub title: String,
    pub subtitle: String,
    pub source: AutocompleteSource,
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
    Traverse {
        request_id: RequestId,
        view_id: ViewId,
        delta: i32,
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
    FindInPage {
        request_id: RequestId,
        view_id: ViewId,
        query: String,
    },
    FindNext {
        request_id: RequestId,
        view_id: ViewId,
    },
    FindPrevious {
        request_id: RequestId,
        view_id: ViewId,
    },
    FindEnd {
        request_id: RequestId,
        view_id: ViewId,
    },
    ZoomIn {
        request_id: RequestId,
        view_id: ViewId,
    },
    ZoomOut {
        request_id: RequestId,
        view_id: ViewId,
    },
    ZoomReset {
        request_id: RequestId,
        view_id: ViewId,
    },
    ContextMenuAction {
        request_id: RequestId,
        view_id: ViewId,
        action: ContextMenuAction,
    },
    ExtensionContextMenuClick {
        request_id: RequestId,
        view_id: ViewId,
        item_id: u64,
        modifiers: u32,
    },
    DownloadUrl {
        request_id: RequestId,
        view_id: ViewId,
        url: String,
        prompt_for_path: bool,
    },
    AnswerPermission {
        request_id: RequestId,
        permission_id: PermissionId,
        outcome: PermissionOutcome,
    },
    AnswerAuthentication {
        request_id: RequestId,
        auth_id: AuthId,
        accept: bool,
        username: String,
        password: String,
    },
    AnswerFilePicker {
        request_id: RequestId,
        picker_id: FilePickerId,
        paths: Vec<String>,
    },
    AnswerDownloadPath {
        request_id: RequestId,
        path_id: DownloadPathId,
        path: Option<String>,
    },
    DownloadAction {
        request_id: RequestId,
        download_id: u64,
        action: DownloadAction,
    },
    SyncDownloads {
        request_id: RequestId,
    },
    HistoryList {
        request_id: RequestId,
        query: String,
        offset: u32,
        limit: u32,
    },
    HistoryRemove {
        request_id: RequestId,
        url: String,
    },
    ConfigureSearch {
        request_id: RequestId,
        engine: String,
        suggestions: bool,
    },
    AutocompleteQuery {
        request_id: RequestId,
        query: String,
        limit: u32,
    },
    ConfigurePresentationGpu {
        request_id: RequestId,
        render_node: Option<(u32, u32)>,
        modifiers: Vec<u64>,
        enable: bool,
    },
    SetViewCpuFrames {
        request_id: RequestId,
        view_id: ViewId,
        use_cpu: bool,
    },
    ExtensionsList {
        request_id: RequestId,
        view_id: Option<ViewId>,
    },
    ExtensionInstall {
        request_id: RequestId,
        path: String,
    },
    AnswerExtensionInstall {
        request_id: RequestId,
        prompt_id: u64,
        accept: bool,
    },
    AnswerExtensionPermission {
        request_id: RequestId,
        prompt_id: u64,
        accept: bool,
    },
    ExtensionSetEnabled {
        request_id: RequestId,
        extension_id: String,
        enabled: bool,
    },
    ExtensionRemove {
        request_id: RequestId,
        extension_id: String,
    },
    ExtensionSetPrivateAllowed {
        request_id: RequestId,
        extension_id: String,
        allowed: bool,
    },
    ExtensionSetPinned {
        request_id: RequestId,
        extension_id: String,
        pinned: bool,
    },
    ExtensionSetAllowUnsigned {
        request_id: RequestId,
        enabled: bool,
    },
    ExtensionClickAction {
        request_id: RequestId,
        view_id: ViewId,
        extension_id: String,
    },
    ExtensionOpenOptions {
        request_id: RequestId,
        view_id: ViewId,
        extension_id: String,
    },
    ExtensionToggleSidebar {
        request_id: RequestId,
        view_id: ViewId,
        extension_id: String,
    },
    ExtensionDispatchShortcut {
        request_id: RequestId,
        view_id: ViewId,
        shortcut: String,
    },
    ExtensionReserveShortcuts {
        request_id: RequestId,
        shortcuts_json: String,
    },
    ExtensionClosePopup {
        request_id: RequestId,
        view_id: ViewId,
    },
    ExtensionWindowReport {
        request_id: RequestId,
        json: String,
    },
    ExtensionWindowRequestDone {
        request_id: RequestId,
        window_request_id: u64,
        error: String,
        window_key: u64,
        has_window_key: bool,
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
        /// Index of the current entry, and how many there are.
        position: u32,
        length: u32,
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
    FindInPageResult {
        view_id: ViewId,
        current_match: u32,
        total_matches: Option<u32>,
    },
    ZoomChanged {
        view_id: ViewId,
        zoom: f64,
    },
    ContextMenuRequested(ContextMenuRequested),
    PermissionRequested(PermissionRequest),
    PermissionCancelled {
        permission_id: PermissionId,
        view_id: ViewId,
    },
    AuthenticationRequested(AuthenticationRequest),
    AuthenticationCancelled {
        auth_id: AuthId,
        view_id: ViewId,
    },
    FilePickerRequested(FilePickerRequest),
    DownloadPathRequested {
        path_id: DownloadPathId,
        suggested_path: String,
    },
    DownloadChanged {
        change: DownloadChange,
        download: DownloadEntry,
    },
    HistoryListResult {
        request_id: RequestId,
        entries: Vec<HistoryEntry>,
    },
    AutocompleteResults {
        request_id: RequestId,
        entries: Vec<AutocompleteEntry>,
    },
    ExtensionsChanged {
        change: u32,
    },
    ExtensionsState {
        request_id: RequestId,
        json: String,
    },
    ExtensionInstallPrompt {
        prompt_id: u64,
        json: String,
    },
    ExtensionPermissionPrompt {
        prompt_id: u64,
        json: String,
    },
    ExtensionPermissionClosed {
        prompt_id: u64,
    },
    ExtensionNotice {
        title: String,
        text: String,
    },
    ExtensionWindowRequest {
        request_id: u64,
        json: String,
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
