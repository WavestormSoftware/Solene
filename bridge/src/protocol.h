// Generated from bridge/protocol.schema by `cargo xtask protocol`. Do not edit.

#pragma once

#include <AK/Array.h>
#include <AK/Error.h>
#include <AK/Optional.h>
#include <AK/Span.h>
#include <AK/String.h>
#include <AK/Types.h>
#include <AK/Variant.h>
#include <AK/Vector.h>

namespace solene::protocol {

inline constexpr u64 HASH = 0xb8cb21b14474dfcc;

struct ViewportSize {
    u32 width { 0 };
    u32 height { 0 };
    f32 scale { 0 };
};

enum class PixelFormat : u8 {
    Bgra8888Premultiplied,
    Rgba8888Premultiplied,
    // Opaque BGRX8888; the unused X byte is ignored.
    Bgrx8888,
    // Opaque RGBX8888; the unused X byte is ignored.
    Rgbx8888,
};

struct CpuFrame {
    u32 width { 0 };
    u32 height { 0 };
    u32 stride { 0 };
    protocol::PixelFormat format {};
};

struct DmaBufPlane {
    u32 object_index { 0 };
    u32 offset { 0 };
    u32 pitch { 0 };
};

struct DmaBufFrame {
    // Full allocated buffer width (matches plane pitches and DRM modifier).
    u32 width { 0 };
    // Full allocated buffer height (matches plane pitches and DRM modifier).
    u32 height { 0 };
    // Painted viewport width inside `0..=width` for clean-aperture cropping.
    u32 painted_width { 0 };
    // Painted viewport height inside `0..=height` for clean-aperture cropping.
    u32 painted_height { 0 };
    u32 drm_format { 0 };
    u64 modifier { 0 };
    Vector<protocol::DmaBufPlane> planes {};
};

struct FrameData {
    struct Cpu {
        protocol::CpuFrame value {};
    };
    struct DmaBuf {
        protocol::DmaBufFrame value {};
    };

    Variant<Cpu, DmaBuf> value { Cpu {} };
};

struct EngineError {
    struct NotRunning {
    };
    struct Closed {
    };
    struct InvalidView {
        u64 value {};
    };
    struct InvalidRequest {
        u64 value {};
    };
    struct Unsupported {
        String value {};
    };
    struct Backend {
        String value {};
    };

    Variant<NotRunning, Closed, InvalidView, InvalidRequest, Unsupported, Backend> value { NotRunning {} };
};

struct KeyModifiers {
    static constexpr u8 ALT = 1 << 0;
    static constexpr u8 CTRL = 1 << 1;
    static constexpr u8 SHIFT = 1 << 2;
    static constexpr u8 SUPER_KEY = 1 << 3;
    static constexpr u8 KEYPAD = 1 << 4;
    u8 bits { 0 };
    bool has(u8 flag) const { return (bits & flag) != 0; }
};

enum class MouseEventType : u8 {
    Move,
    Down,
    Up,
    Leave,
    Cancel,
    Wheel,
};

enum class MouseButton : u8 {
    None,
    Primary,
    Middle,
    Secondary,
    Backward,
    Forward,
};

struct MouseButtons {
    static constexpr u8 PRIMARY = 1 << 0;
    static constexpr u8 MIDDLE = 1 << 1;
    static constexpr u8 SECONDARY = 1 << 2;
    static constexpr u8 BACKWARD = 1 << 3;
    static constexpr u8 FORWARD = 1 << 4;
    u8 bits { 0 };
    bool has(u8 flag) const { return (bits & flag) != 0; }
};

enum class WheelPrecision : u8 {
    Discrete,
    Precise,
};

enum class ScrollGesturePhase : u8 {
    None,
    Ongoing,
    Momentum,
    Ended,
};

enum class PointerType : u8 {
    Mouse,
    Pen,
    Touch,
};

// Mouse input in logical CSS pixels relative to the page viewport.
struct MouseInput {
    protocol::MouseEventType event_type {};
    f32 x { 0 };
    f32 y { 0 };
    protocol::MouseButton button {};
    protocol::MouseButtons buttons {};
    protocol::KeyModifiers modifiers {};
    i32 click_count { 0 };
    f32 wheel_delta_x { 0 };
    f32 wheel_delta_y { 0 };
    protocol::WheelPrecision wheel_precision {};
    protocol::ScrollGesturePhase scroll_phase {};
    protocol::PointerType pointer_type {};
};

enum class KeyEventType : u8 {
    Down,
    Up,
};

// Keyboard input. `key_code`, `physical_key` and `unmodified_key` are
// Ladybird `Web::UIEvents::KeyCode` numeric values (0 = invalid).
struct KeyInput {
    protocol::KeyEventType event_type {};
    protocol::KeyModifiers modifiers {};
    u32 key_code { 0 };
    u32 physical_key { 0 };
    u32 unmodified_key { 0 };
    u32 code_point { 0 };
    bool repeat { false };
    bool should_insert_text { false };
};

struct TextInputEvent {
    struct SetMarked {
        String value {};
    };
    struct Commit {
        String text {};
        i32 replacement_start { 0 };
        i32 replacement_length { 0 };
    };
    struct Unmark {
    };

    Variant<SetMarked, Commit, Unmark> value { SetMarked {} };
};

enum class CursorShape : u8 {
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
};

enum class InputMode : u8 {
    None,
    Text,
    Telephone,
    Url,
    Email,
    Numeric,
    Decimal,
    Search,
};

struct InputMethodState {
    bool enabled { false };
    bool sensitive { false };
    i32 cursor_position { 0 };
    i32 anchor_position { 0 };
    // Logical-pixel caret rectangle relative to the page viewport.
    Optional<Array<f32, 4>> caret_rect {};
    protocol::InputMode input_mode {};
    String text_before_cursor {};
    String text_after_cursor {};
};

enum class DialogKind : u8 {
    Alert,
    Confirm,
    Prompt,
};

enum class ContextMenuKind : u8 {
    Page,
    Link,
    Image,
    Media,
};

struct ContextMenuRequested {
    u64 view_id { 0 };
    protocol::ContextMenuKind kind {};
    i32 x { 0 };
    i32 y { 0 };
    bool is_editable { false };
    Optional<String> link_url {};
    Optional<String> page_url {};
    Optional<String> selected_text {};
    bool image_can_be_copied { false };
    Optional<String> image_mime_type {};
    bool has_media { false };
    Optional<String> extension_menus_json {};
};

enum class ContextMenuAction : u8 {
    CopyImage,
    MediaTogglePlay,
    MediaToggleMute,
    MediaToggleControls,
    MediaToggleLoop,
    MediaToggleStatistics,
    MediaTogglePictureInPicture,
    MediaToggleFullscreen,
    SelectAll,
};

enum class PermissionKind : u8 {
    Camera,
    Geolocation,
    Microphone,
    Notifications,
};

enum class PermissionPromptKind : u8 {
    Question,
    SystemDeniedNotice,
};

enum class PermissionOutcome : u8 {
    AllowAlways,
    AllowOnce,
    Block,
    Dismissed,
    Ignored,
    Cancelled,
};

struct PermissionRequest {
    u64 permission_id { 0 };
    u64 view_id { 0 };
    protocol::PermissionKind permission {};
    protocol::PermissionPromptKind kind {};
    bool is_file { false };
    bool show_os_hint { false };
    String origin {};
};

struct AuthenticationRequest {
    u64 auth_id { 0 };
    u64 view_id { 0 };
    String url {};
    bool navigates_top_level { false };
};

struct FilePickerRequest {
    u64 picker_id { 0 };
    u64 view_id { 0 };
    bool allow_multiple { false };
    String accepted_types {};
};

enum class DownloadStatus : u8 {
    InProgress,
    Paused,
    Completed,
    Canceled,
    Failed,
};

enum class DownloadChange : u8 {
    Added,
    Updated,
    Removed,
};

enum class DownloadAction : u8 {
    Cancel,
    Pause,
    Resume,
    Retry,
    Remove,
};

struct DownloadEntry {
    u64 id { 0 };
    String url {};
    String destination {};
    protocol::DownloadStatus status {};
    bool is_private { false };
    u64 downloaded_size { 0 };
    Optional<u64> total_size {};
    bool can_resume { false };
    bool can_retry { false };
    bool waiting_to_retry { false };
    Optional<String> error {};
};

struct HistoryEntry {
    String url {};
    String title {};
    i64 visit_count { 0 };
    i64 last_visited_unix { 0 };
};

enum class AutocompleteSource : u8 {
    History,
    Search,
};

struct AutocompleteEntry {
    String url {};
    String title {};
    String subtitle {};
    protocol::AutocompleteSource source {};
};

struct CreateViewOptions {
    String url {};
    protocol::ViewportSize viewport {};
    bool private_ { false };
    Optional<u64> opener {};
};

struct EngineReply {
    struct Empty {
    };
    struct ViewCreated {
        u64 view_id { 0 };
    };

    Variant<Empty, ViewCreated> value { Empty {} };
};

namespace commands {

struct CreateView {
    static constexpr u16 TAG = 0;
    u64 request_id { 0 };
    protocol::CreateViewOptions options {};
};

struct CloseView {
    static constexpr u16 TAG = 1;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct Navigate {
    static constexpr u16 TAG = 2;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String url {};
};

struct Reload {
    static constexpr u16 TAG = 3;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct Stop {
    static constexpr u16 TAG = 4;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct GoBack {
    static constexpr u16 TAG = 5;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct GoForward {
    static constexpr u16 TAG = 6;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Moves through the session history: -1 is one entry back, 1 is one forward.
struct Traverse {
    static constexpr u16 TAG = 7;
    u64 request_id { 0 };
    u64 view_id { 0 };
    i32 delta { 0 };
};

struct Resize {
    static constexpr u16 TAG = 8;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::ViewportSize viewport {};
};

struct ReleaseFrame {
    static constexpr u16 TAG = 9;
    u64 request_id { 0 };
    u64 view_id { 0 };
    u64 frame_id { 0 };
};

struct AnswerPopup {
    static constexpr u16 TAG = 10;
    u64 request_id { 0 };
    u64 popup_id { 0 };
    bool accept { false };
};

struct MouseInput {
    static constexpr u16 TAG = 11;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::MouseInput event {};
};

struct KeyInput {
    static constexpr u16 TAG = 12;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::KeyInput event {};
};

struct TextInput {
    static constexpr u16 TAG = 13;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::TextInputEvent event {};
};

struct SetFocus {
    static constexpr u16 TAG = 14;
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool focused { false };
};

struct SetVisible {
    static constexpr u16 TAG = 15;
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool visible { false };
};

struct SetClipboardText {
    static constexpr u16 TAG = 16;
    u64 request_id { 0 };
    String text {};
};

struct CopySelection {
    static constexpr u16 TAG = 17;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct CutSelection {
    static constexpr u16 TAG = 18;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct PasteFromClipboard {
    static constexpr u16 TAG = 19;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct AnswerDialog {
    static constexpr u16 TAG = 20;
    u64 request_id { 0 };
    u64 dialog_id { 0 };
    bool accept { false };
    Optional<String> text {};
};

struct AnswerClipboardRead {
    static constexpr u16 TAG = 21;
    u64 request_id { 0 };
    u64 read_id { 0 };
    bool accept { false };
};

struct FindInPage {
    static constexpr u16 TAG = 22;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String query {};
};

struct FindNext {
    static constexpr u16 TAG = 23;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct FindPrevious {
    static constexpr u16 TAG = 24;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct FindEnd {
    static constexpr u16 TAG = 25;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ZoomIn {
    static constexpr u16 TAG = 26;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ZoomOut {
    static constexpr u16 TAG = 27;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ZoomReset {
    static constexpr u16 TAG = 28;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ContextMenuAction {
    static constexpr u16 TAG = 29;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::ContextMenuAction action {};
};

struct ExtensionContextMenuClick {
    static constexpr u16 TAG = 30;
    u64 request_id { 0 };
    u64 view_id { 0 };
    u64 item_id { 0 };
    u32 modifiers { 0 };
};

struct DownloadUrl {
    static constexpr u16 TAG = 31;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String url {};
    bool prompt_for_path { false };
};

struct AnswerPermission {
    static constexpr u16 TAG = 32;
    u64 request_id { 0 };
    u64 permission_id { 0 };
    protocol::PermissionOutcome outcome {};
};

struct AnswerAuthentication {
    static constexpr u16 TAG = 33;
    u64 request_id { 0 };
    u64 auth_id { 0 };
    bool accept { false };
    String username {};
    String password {};
};

struct AnswerFilePicker {
    static constexpr u16 TAG = 34;
    u64 request_id { 0 };
    u64 picker_id { 0 };
    Vector<String> paths {};
};

struct AnswerDownloadPath {
    static constexpr u16 TAG = 35;
    u64 request_id { 0 };
    u64 path_id { 0 };
    Optional<String> path {};
};

struct DownloadAction {
    static constexpr u16 TAG = 36;
    u64 request_id { 0 };
    u64 download_id { 0 };
    protocol::DownloadAction action {};
};

struct SyncDownloads {
    static constexpr u16 TAG = 37;
    u64 request_id { 0 };
};

struct HistoryList {
    static constexpr u16 TAG = 38;
    u64 request_id { 0 };
    String query {};
    u32 offset { 0 };
    u32 limit { 0 };
};

struct HistoryRemove {
    static constexpr u16 TAG = 39;
    u64 request_id { 0 };
    String url {};
};

struct ConfigureSearch {
    static constexpr u16 TAG = 40;
    u64 request_id { 0 };
    String engine {};
    bool suggestions { false };
};

struct AutocompleteQuery {
    static constexpr u16 TAG = 41;
    u64 request_id { 0 };
    String query {};
    u32 limit { 0 };
};

struct ConfigurePresentationGpu {
    static constexpr u16 TAG = 42;
    u64 request_id { 0 };
    Optional<Array<u32, 2>> render_node {};
    Vector<u64> modifiers {};
    bool enable { false };
};

struct SetViewCpuFrames {
    static constexpr u16 TAG = 43;
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool use_cpu { false };
};

struct ExtensionsList {
    static constexpr u16 TAG = 44;
    u64 request_id { 0 };
    Optional<u64> view_id {};
};

struct ExtensionInstall {
    static constexpr u16 TAG = 45;
    u64 request_id { 0 };
    String path {};
};

struct AnswerExtensionInstall {
    static constexpr u16 TAG = 46;
    u64 request_id { 0 };
    u64 prompt_id { 0 };
    bool accept { false };
};

struct AnswerExtensionPermission {
    static constexpr u16 TAG = 47;
    u64 request_id { 0 };
    u64 prompt_id { 0 };
    bool accept { false };
};

struct ExtensionSetEnabled {
    static constexpr u16 TAG = 48;
    u64 request_id { 0 };
    String extension_id {};
    bool enabled { false };
};

struct ExtensionRemove {
    static constexpr u16 TAG = 49;
    u64 request_id { 0 };
    String extension_id {};
};

struct ExtensionSetPrivateAllowed {
    static constexpr u16 TAG = 50;
    u64 request_id { 0 };
    String extension_id {};
    bool allowed { false };
};

struct ExtensionSetPinned {
    static constexpr u16 TAG = 51;
    u64 request_id { 0 };
    String extension_id {};
    bool pinned { false };
};

struct ExtensionSetAllowUnsigned {
    static constexpr u16 TAG = 52;
    u64 request_id { 0 };
    bool enabled { false };
};

struct ExtensionClickAction {
    static constexpr u16 TAG = 53;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionOpenOptions {
    static constexpr u16 TAG = 54;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionToggleSidebar {
    static constexpr u16 TAG = 55;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionDispatchShortcut {
    static constexpr u16 TAG = 56;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String shortcut {};
};

struct ExtensionReserveShortcuts {
    static constexpr u16 TAG = 57;
    u64 request_id { 0 };
    String shortcuts_json {};
};

struct ExtensionClosePopup {
    static constexpr u16 TAG = 58;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ExtensionWindowReport {
    static constexpr u16 TAG = 59;
    u64 request_id { 0 };
    String json {};
};

struct ExtensionWindowRequestDone {
    static constexpr u16 TAG = 60;
    u64 request_id { 0 };
    u64 window_request_id { 0 };
    String error {};
    u64 window_key { 0 };
    bool has_window_key { false };
};

}

using Command = Variant<
    commands::CreateView,
    commands::CloseView,
    commands::Navigate,
    commands::Reload,
    commands::Stop,
    commands::GoBack,
    commands::GoForward,
    commands::Traverse,
    commands::Resize,
    commands::ReleaseFrame,
    commands::AnswerPopup,
    commands::MouseInput,
    commands::KeyInput,
    commands::TextInput,
    commands::SetFocus,
    commands::SetVisible,
    commands::SetClipboardText,
    commands::CopySelection,
    commands::CutSelection,
    commands::PasteFromClipboard,
    commands::AnswerDialog,
    commands::AnswerClipboardRead,
    commands::FindInPage,
    commands::FindNext,
    commands::FindPrevious,
    commands::FindEnd,
    commands::ZoomIn,
    commands::ZoomOut,
    commands::ZoomReset,
    commands::ContextMenuAction,
    commands::ExtensionContextMenuClick,
    commands::DownloadUrl,
    commands::AnswerPermission,
    commands::AnswerAuthentication,
    commands::AnswerFilePicker,
    commands::AnswerDownloadPath,
    commands::DownloadAction,
    commands::SyncDownloads,
    commands::HistoryList,
    commands::HistoryRemove,
    commands::ConfigureSearch,
    commands::AutocompleteQuery,
    commands::ConfigurePresentationGpu,
    commands::SetViewCpuFrames,
    commands::ExtensionsList,
    commands::ExtensionInstall,
    commands::AnswerExtensionInstall,
    commands::AnswerExtensionPermission,
    commands::ExtensionSetEnabled,
    commands::ExtensionRemove,
    commands::ExtensionSetPrivateAllowed,
    commands::ExtensionSetPinned,
    commands::ExtensionSetAllowUnsigned,
    commands::ExtensionClickAction,
    commands::ExtensionOpenOptions,
    commands::ExtensionToggleSidebar,
    commands::ExtensionDispatchShortcut,
    commands::ExtensionReserveShortcuts,
    commands::ExtensionClosePopup,
    commands::ExtensionWindowReport,
    commands::ExtensionWindowRequestDone>;

namespace events {

// The one answer to a command.
struct Reply {
    static constexpr u16 TAG = 0;
    u64 request_id { 0 };
    // The view the command was for.
    Optional<u64> view_id {};
    // Why it failed, also for errors that have no text in Rust.
    String message {};
    Variant<protocol::EngineReply, protocol::EngineError> reply { protocol::EngineReply {} };
};

struct LoadStarted {
    static constexpr u16 TAG = 1;
    u64 view_id { 0 };
    String url {};
};

struct UrlChanged {
    static constexpr u16 TAG = 2;
    u64 view_id { 0 };
    String url {};
};

struct TitleChanged {
    static constexpr u16 TAG = 3;
    u64 view_id { 0 };
    String title {};
};

struct LoadProgress {
    static constexpr u16 TAG = 4;
    u64 view_id { 0 };
    f32 progress { 0 };
};

struct HistoryChanged {
    static constexpr u16 TAG = 5;
    u64 view_id { 0 };
    bool can_go_back { false };
    bool can_go_forward { false };
    // Index of the current entry.
    u32 position { 0 };
    // Number of entries.
    u32 length { 0 };
};

struct LoadFinished {
    static constexpr u16 TAG = 6;
    u64 view_id { 0 };
    String url {};
};

struct LoadFailed {
    static constexpr u16 TAG = 7;
    u64 view_id { 0 };
    String url {};
    String message {};
};

struct FrameReady {
    static constexpr u16 TAG = 8;
    u64 view_id { 0 };
    u64 frame_id { 0 };
    protocol::FrameData frame {};
};

struct Crashed {
    static constexpr u16 TAG = 9;
    u64 view_id { 0 };
    String reason {};
};

struct PopupRequested {
    static constexpr u16 TAG = 10;
    u64 popup_id { 0 };
    Optional<u64> opener {};
    String url {};
    bool activate { false };
    bool is_popup { false };
};

struct ViewClosed {
    static constexpr u16 TAG = 11;
    u64 view_id { 0 };
};

struct CursorChanged {
    static constexpr u16 TAG = 12;
    u64 view_id { 0 };
    protocol::CursorShape cursor {};
};

struct InputMethodStateChanged {
    static constexpr u16 TAG = 13;
    u64 view_id { 0 };
    protocol::InputMethodState state {};
};

struct ClipboardChanged {
    static constexpr u16 TAG = 14;
    u64 view_id { 0 };
    String text {};
};

struct DialogRequested {
    static constexpr u16 TAG = 15;
    u64 dialog_id { 0 };
    u64 view_id { 0 };
    protocol::DialogKind kind {};
    String message {};
    String default_text {};
};

struct ClipboardReadRequested {
    static constexpr u16 TAG = 16;
    u64 read_id { 0 };
    u64 view_id { 0 };
};

struct FindInPageResult {
    static constexpr u16 TAG = 17;
    u64 view_id { 0 };
    u32 current_match { 0 };
    Optional<u32> total_matches {};
};

struct ZoomChanged {
    static constexpr u16 TAG = 18;
    u64 view_id { 0 };
    f64 zoom { 0 };
};

struct ContextMenuRequested {
    static constexpr u16 TAG = 19;
    protocol::ContextMenuRequested value {};
};

struct PermissionRequested {
    static constexpr u16 TAG = 20;
    protocol::PermissionRequest value {};
};

struct PermissionCancelled {
    static constexpr u16 TAG = 21;
    u64 permission_id { 0 };
    u64 view_id { 0 };
};

struct AuthenticationRequested {
    static constexpr u16 TAG = 22;
    protocol::AuthenticationRequest value {};
};

struct AuthenticationCancelled {
    static constexpr u16 TAG = 23;
    u64 auth_id { 0 };
    u64 view_id { 0 };
};

struct FilePickerRequested {
    static constexpr u16 TAG = 24;
    protocol::FilePickerRequest value {};
};

struct DownloadPathRequested {
    static constexpr u16 TAG = 25;
    u64 path_id { 0 };
    String suggested_path {};
};

struct DownloadChanged {
    static constexpr u16 TAG = 26;
    protocol::DownloadChange change {};
    protocol::DownloadEntry download {};
};

struct HistoryListResult {
    static constexpr u16 TAG = 27;
    u64 request_id { 0 };
    Vector<protocol::HistoryEntry> entries {};
};

struct AutocompleteResults {
    static constexpr u16 TAG = 28;
    u64 request_id { 0 };
    Vector<protocol::AutocompleteEntry> entries {};
};

struct ExtensionsChanged {
    static constexpr u16 TAG = 29;
    u32 change { 0 };
};

struct ExtensionsState {
    static constexpr u16 TAG = 30;
    u64 request_id { 0 };
    String json {};
};

struct ExtensionInstallPrompt {
    static constexpr u16 TAG = 31;
    u64 prompt_id { 0 };
    String json {};
};

struct ExtensionPermissionPrompt {
    static constexpr u16 TAG = 32;
    u64 prompt_id { 0 };
    String json {};
};

struct ExtensionPermissionClosed {
    static constexpr u16 TAG = 33;
    u64 prompt_id { 0 };
};

struct ExtensionNotice {
    static constexpr u16 TAG = 34;
    String title {};
    String text {};
};

struct ExtensionWindowRequest {
    static constexpr u16 TAG = 35;
    u64 request_id { 0 };
    String json {};
};

// The engine host received a process termination signal (SIGINT/SIGTERM).
// The host should shut the application down through its normal quit path.
struct ShutdownRequested {
    static constexpr u16 TAG = 36;
};

}

using Event = Variant<
    events::Reply,
    events::LoadStarted,
    events::UrlChanged,
    events::TitleChanged,
    events::LoadProgress,
    events::HistoryChanged,
    events::LoadFinished,
    events::LoadFailed,
    events::FrameReady,
    events::Crashed,
    events::PopupRequested,
    events::ViewClosed,
    events::CursorChanged,
    events::InputMethodStateChanged,
    events::ClipboardChanged,
    events::DialogRequested,
    events::ClipboardReadRequested,
    events::FindInPageResult,
    events::ZoomChanged,
    events::ContextMenuRequested,
    events::PermissionRequested,
    events::PermissionCancelled,
    events::AuthenticationRequested,
    events::AuthenticationCancelled,
    events::FilePickerRequested,
    events::DownloadPathRequested,
    events::DownloadChanged,
    events::HistoryListResult,
    events::AutocompleteResults,
    events::ExtensionsChanged,
    events::ExtensionsState,
    events::ExtensionInstallPrompt,
    events::ExtensionPermissionPrompt,
    events::ExtensionPermissionClosed,
    events::ExtensionNotice,
    events::ExtensionWindowRequest,
    events::ShutdownRequested>;

// Reads one whole message. Unknown tags, invalid UTF-8, bytes left over and broken field
// rules are errors.
ErrorOr<Command> decode_command(ReadonlyBytes);
ErrorOr<Event> decode_event(ReadonlyBytes);

// Appends the wire form of a command or an event.
template<typename Message>
void encode(Vector<u8>&, Message const&);

}

#define SOLENE_FOR_EACH_COMMAND(M) \
    M(CreateView) \
    M(CloseView) \
    M(Navigate) \
    M(Reload) \
    M(Stop) \
    M(GoBack) \
    M(GoForward) \
    M(Traverse) \
    M(Resize) \
    M(ReleaseFrame) \
    M(AnswerPopup) \
    M(MouseInput) \
    M(KeyInput) \
    M(TextInput) \
    M(SetFocus) \
    M(SetVisible) \
    M(SetClipboardText) \
    M(CopySelection) \
    M(CutSelection) \
    M(PasteFromClipboard) \
    M(AnswerDialog) \
    M(AnswerClipboardRead) \
    M(FindInPage) \
    M(FindNext) \
    M(FindPrevious) \
    M(FindEnd) \
    M(ZoomIn) \
    M(ZoomOut) \
    M(ZoomReset) \
    M(ContextMenuAction) \
    M(ExtensionContextMenuClick) \
    M(DownloadUrl) \
    M(AnswerPermission) \
    M(AnswerAuthentication) \
    M(AnswerFilePicker) \
    M(AnswerDownloadPath) \
    M(DownloadAction) \
    M(SyncDownloads) \
    M(HistoryList) \
    M(HistoryRemove) \
    M(ConfigureSearch) \
    M(AutocompleteQuery) \
    M(ConfigurePresentationGpu) \
    M(SetViewCpuFrames) \
    M(ExtensionsList) \
    M(ExtensionInstall) \
    M(AnswerExtensionInstall) \
    M(AnswerExtensionPermission) \
    M(ExtensionSetEnabled) \
    M(ExtensionRemove) \
    M(ExtensionSetPrivateAllowed) \
    M(ExtensionSetPinned) \
    M(ExtensionSetAllowUnsigned) \
    M(ExtensionClickAction) \
    M(ExtensionOpenOptions) \
    M(ExtensionToggleSidebar) \
    M(ExtensionDispatchShortcut) \
    M(ExtensionReserveShortcuts) \
    M(ExtensionClosePopup) \
    M(ExtensionWindowReport) \
    M(ExtensionWindowRequestDone)

#define SOLENE_FOR_EACH_EVENT(M) \
    M(Reply) \
    M(LoadStarted) \
    M(UrlChanged) \
    M(TitleChanged) \
    M(LoadProgress) \
    M(HistoryChanged) \
    M(LoadFinished) \
    M(LoadFailed) \
    M(FrameReady) \
    M(Crashed) \
    M(PopupRequested) \
    M(ViewClosed) \
    M(CursorChanged) \
    M(InputMethodStateChanged) \
    M(ClipboardChanged) \
    M(DialogRequested) \
    M(ClipboardReadRequested) \
    M(FindInPageResult) \
    M(ZoomChanged) \
    M(ContextMenuRequested) \
    M(PermissionRequested) \
    M(PermissionCancelled) \
    M(AuthenticationRequested) \
    M(AuthenticationCancelled) \
    M(FilePickerRequested) \
    M(DownloadPathRequested) \
    M(DownloadChanged) \
    M(HistoryListResult) \
    M(AutocompleteResults) \
    M(ExtensionsChanged) \
    M(ExtensionsState) \
    M(ExtensionInstallPrompt) \
    M(ExtensionPermissionPrompt) \
    M(ExtensionPermissionClosed) \
    M(ExtensionNotice) \
    M(ExtensionWindowRequest) \
    M(ShutdownRequested)
