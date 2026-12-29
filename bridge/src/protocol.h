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

inline constexpr u64 HASH = 0x631dd8ce0e619a38;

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
    // Leave a page that may have unsaved changes.
    BeforeUnload,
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
    u64 bytes_per_second { 0 };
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
    // From `SnapshotView`: brings back the history, the scroll position and
    // what was typed. The view opens `url` when it can't be used.
    Optional<Vector<u8>> state {};
};

enum class ScreenshotArea : u8 {
    Visible,
    FullPage,
};

// Paper sizes and margins are in millimetres.
struct PrintOptions {
    String path {};
    f32 paper_width { 0 };
    f32 paper_height { 0 };
    f32 margin_top { 0 };
    f32 margin_right { 0 };
    f32 margin_bottom { 0 };
    f32 margin_left { 0 };
    bool landscape { false };
    f32 scale { 0 };
    bool backgrounds { false };
    bool headers { false };
    // Such as `1-3, 7`; empty prints everything.
    String pages {};
};

struct SelectItem {
    // Unique in this list, for the answer.
    u32 id { 0 };
    String label {};
    // The label of the group it is in, or empty.
    String group {};
    bool selected { false };
    bool disabled { false };
};

// A page opened a `<select>`. The rectangle is in page points.
struct SelectRequest {
    u64 view_id { 0 };
    f32 x { 0 };
    f32 y { 0 };
    f32 min_width { 0 };
    Vector<protocol::SelectItem> items {};
};

enum class DateInputKind : u8 {
    Date,
    Time,
    DateTime,
    Month,
    Week,
};

struct DateRequest {
    u64 view_id { 0 };
    protocol::DateInputKind kind {};
    // The value as the page holds it, such as `2026-12-29`.
    String value {};
    String min {};
    String max {};
};

enum class MediaCommand : u8 {
    Play,
    Pause,
    Previous,
    Next,
};

struct MediaInfo {
    u64 view_id { 0 };
    String title {};
    String artist {};
    bool playing { false };
    bool can_previous { false };
    bool can_next { false };
};

struct Indicators {
    bool playing_audio { false };
    bool muted { false };
    bool camera { false };
    bool microphone { false };
    bool location { false };
};

struct HistoryStep {
    String url {};
    String title {};
};

struct PageNotification {
    u64 notification_id { 0 };
    Optional<u64> view_id {};
    String origin {};
    String title {};
    String body {};
};

enum class ConnectionState : u8 {
    // Not a network page.
    Internal,
    // Encrypted and the certificate was accepted by the engine.
    Secure,
    // Plain HTTP.
    NotSecure,
    // The certificate was refused, or accepted by hand.
    BadCertificate,
    // The engine did not say.
    Unknown,
};

struct ConnectionInfo {
    protocol::ConnectionState state {};
    // Such as `TLS 1.3`, or empty.
    String protocol {};
    String cipher {};
    String http_version {};
    String subject {};
    String issuer {};
    i64 valid_from_unix { 0 };
    i64 valid_until_unix { 0 };
    // SHA-256 of the certificate as hex pairs, or empty.
    String fingerprint {};
    String problem {};
    // The request went through a proxy.
    bool proxied { false };
};

enum class PermissionSetting : u8 {
    Ask,
    Allow,
    Block,
};

struct SitePermission {
    protocol::PermissionKind permission {};
    protocol::PermissionSetting setting {};
};

struct SiteInfo {
    protocol::ConnectionInfo connection {};
    Vector<protocol::SitePermission> permissions {};
    u32 cookies { 0 };
    u64 stored_bytes { 0 };
};

struct SiteData {
    // Registrable domain.
    String site {};
    u32 cookies { 0 };
    u64 stored_bytes { 0 };
};

struct BlockedHost {
    String host {};
    String kind {};
    u32 count { 0 };
};

// `bytes` empty keeps the contents that are there.
struct BlockList {
    // ASCII letters, digits and `-`.
    String id {};
    String name {};
    bool enabled { false };
    Vector<u8> bytes {};
};

enum class ProxyMode : u8 {
    // What the desktop says.
    System,
    None,
    Manual,
    // Proxy auto-config address.
    Script,
};

struct ProxyOptions {
    protocol::ProxyMode mode {};
    // `http://`, `https://`, `socks5://` with host and port, or the script address.
    String url {};
    String username {};
    String password {};
    // Hosts that connect directly.
    Vector<String> bypass {};
};

enum class DnsMode : u8 {
    System,
    OverTls,
    OverHttps,
};

enum class AutoplayMode : u8 {
    Allow,
    BlockAudio,
    BlockAll,
};

enum class PageScheme : u8 {
    Auto,
    Light,
    Dark,
};

// Every setting that lives in the engine. Sent whole, at start and on change.
struct Preferences {
    Vector<String> languages {};
    protocol::PageScheme page_scheme {};
    bool reduced_motion { false };
    protocol::AutoplayMode autoplay {};
    bool block_popups { false };
    bool global_privacy_control { false };
    protocol::DnsMode dns_mode {};
    String dns_server {};
    bool autoscroll { false };
    bool javascript { false };
    // 1.0 is 100%.
    f64 default_zoom { 0 };
    bool report_logins { false };
    bool content_blocking { false };
};

struct ClearDataOptions {
    // Data used at or after this time; 0 clears everything.
    i64 since_unix { 0 };
    bool cookies_and_storage { false };
    bool cache { false };
    bool history { false };
    bool downloads { false };
};

enum class LoginKind : u8 {
    Login,
    SignUp,
    PasswordChange,
};

struct LoginField {
    u64 view_id { 0 };
    // Names the document for `FillLogin`; opaque.
    String document {};
    String origin {};
    f32 x { 0 };
    f32 y { 0 };
    f32 width { 0 };
    f32 height { 0 };
    bool is_password { false };
    bool is_new_password { false };
    // False when the page focused it by itself.
    bool by_user { false };
};

struct SubmittedLogin {
    u64 view_id { 0 };
    String origin {};
    protocol::LoginKind kind {};
    String username {};
    String password {};
};

struct ProcessInfo {
    u32 pid { 0 };
    String kind {};
    String title {};
    u64 memory_bytes { 0 };
    f32 cpu_percent { 0 };
    Vector<u64> views {};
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
    u64 request_id { 0 };
    protocol::CreateViewOptions options {};
};

struct CloseView {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct Navigate {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String url {};
};

struct Reload {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct Stop {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct GoBack {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct GoForward {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Moves through the session history: -1 is one entry back, 1 is one forward.
struct Traverse {
    u64 request_id { 0 };
    u64 view_id { 0 };
    i32 delta { 0 };
};

struct Resize {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::ViewportSize viewport {};
};

struct ReleaseFrame {
    u64 request_id { 0 };
    u64 view_id { 0 };
    u64 frame_id { 0 };
};

struct AnswerPopup {
    u64 request_id { 0 };
    u64 popup_id { 0 };
    bool accept { false };
};

struct MouseInput {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::MouseInput event {};
};

struct KeyInput {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::KeyInput event {};
};

struct TextInput {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::TextInputEvent event {};
};

struct SetFocus {
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool focused { false };
};

struct SetVisible {
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool visible { false };
};

struct SetClipboardText {
    u64 request_id { 0 };
    String text {};
};

struct CopySelection {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct CutSelection {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct PasteFromClipboard {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct AnswerDialog {
    u64 request_id { 0 };
    u64 dialog_id { 0 };
    bool accept { false };
    Optional<String> text {};
};

struct AnswerClipboardRead {
    u64 request_id { 0 };
    u64 read_id { 0 };
    bool accept { false };
};

struct FindInPage {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String query {};
};

struct FindNext {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct FindPrevious {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct FindEnd {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ZoomIn {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ZoomOut {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ZoomReset {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ContextMenuAction {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::ContextMenuAction action {};
};

struct ExtensionContextMenuClick {
    u64 request_id { 0 };
    u64 view_id { 0 };
    u64 item_id { 0 };
    u32 modifiers { 0 };
};

struct DownloadUrl {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String url {};
    bool prompt_for_path { false };
};

struct AnswerPermission {
    u64 request_id { 0 };
    u64 permission_id { 0 };
    protocol::PermissionOutcome outcome {};
};

struct AnswerAuthentication {
    u64 request_id { 0 };
    u64 auth_id { 0 };
    bool accept { false };
    String username {};
    String password {};
};

struct AnswerFilePicker {
    u64 request_id { 0 };
    u64 picker_id { 0 };
    Vector<String> paths {};
};

struct AnswerDownloadPath {
    u64 request_id { 0 };
    u64 path_id { 0 };
    Optional<String> path {};
};

struct DownloadAction {
    u64 request_id { 0 };
    u64 download_id { 0 };
    protocol::DownloadAction action {};
};

struct SyncDownloads {
    u64 request_id { 0 };
};

struct HistoryList {
    u64 request_id { 0 };
    String query {};
    u32 offset { 0 };
    u32 limit { 0 };
};

struct HistoryRemove {
    u64 request_id { 0 };
    String url {};
};

struct ConfigureSearch {
    u64 request_id { 0 };
    String engine {};
    bool suggestions { false };
};

struct AutocompleteQuery {
    u64 request_id { 0 };
    String query {};
    u32 limit { 0 };
};

struct ConfigurePresentationGpu {
    u64 request_id { 0 };
    Optional<Array<u32, 2>> render_node {};
    Vector<u64> modifiers {};
    bool enable { false };
};

struct SetViewCpuFrames {
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool use_cpu { false };
};

struct ExtensionsList {
    u64 request_id { 0 };
    Optional<u64> view_id {};
};

struct ExtensionInstall {
    u64 request_id { 0 };
    String path {};
};

struct AnswerExtensionInstall {
    u64 request_id { 0 };
    u64 prompt_id { 0 };
    bool accept { false };
};

struct AnswerExtensionPermission {
    u64 request_id { 0 };
    u64 prompt_id { 0 };
    bool accept { false };
};

struct ExtensionSetEnabled {
    u64 request_id { 0 };
    String extension_id {};
    bool enabled { false };
};

struct ExtensionRemove {
    u64 request_id { 0 };
    String extension_id {};
};

struct ExtensionSetPrivateAllowed {
    u64 request_id { 0 };
    String extension_id {};
    bool allowed { false };
};

struct ExtensionSetPinned {
    u64 request_id { 0 };
    String extension_id {};
    bool pinned { false };
};

struct ExtensionSetAllowUnsigned {
    u64 request_id { 0 };
    bool enabled { false };
};

struct ExtensionClickAction {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionOpenOptions {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionToggleSidebar {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionDispatchShortcut {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String shortcut {};
};

struct ExtensionReserveShortcuts {
    u64 request_id { 0 };
    String shortcuts_json {};
};

struct ExtensionClosePopup {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ExtensionWindowReport {
    u64 request_id { 0 };
    String json {};
};

struct ExtensionWindowRequestDone {
    u64 request_id { 0 };
    u64 window_request_id { 0 };
    String error {};
    u64 window_key { 0 };
    bool has_window_key { false };
};

// Reloads without the cache.
struct HardReload {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct SetZoom {
    u64 request_id { 0 };
    u64 view_id { 0 };
    // 1.0 is 100%.
    f64 zoom { 0 };
};

struct SetMuted {
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool muted { false };
};

// 0.0 to 1.0, besides mute.
struct SetVolume {
    u64 request_id { 0 };
    u64 view_id { 0 };
    f64 volume { 0 };
};

struct MediaCommand {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::MediaCommand action {};
};

// Leaves page fullscreen after the user pressed Escape or F11.
struct ExitFullscreen {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Answers `ScreenshotReady`.
struct Screenshot {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::ScreenshotArea area {};
    // Page points relative to the document: x, y, width, height. Wins over `area`.
    Optional<Array<f32, 4>> rect {};
};

// Replies when the file is written.
struct PrintToPdf {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::PrintOptions options {};
};

// Answers `PageSource`.
struct GetPageSource {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Runs a script beside the page, out of its reach. Answers `ScriptResult`.
struct RunScript {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String source {};
};

// Answers `ViewHistory`.
struct GetViewHistory {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Answers `ViewSnapshot`.
struct SnapshotView {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Closes a `<select>` with an item, or with nothing.
struct AnswerSelect {
    u64 request_id { 0 };
    u64 view_id { 0 };
    Optional<u32> id {};
};

// `0xRRGGBB`. `done` false previews the colour while the picker stays open.
struct AnswerColor {
    u64 request_id { 0 };
    u64 view_id { 0 };
    Optional<u32> color {};
    bool done { false };
};

struct AnswerDate {
    u64 request_id { 0 };
    u64 view_id { 0 };
    Optional<String> value {};
};

struct ClickNotification {
    u64 request_id { 0 };
    u64 notification_id { 0 };
};

struct CloseNotification {
    u64 request_id { 0 };
    u64 notification_id { 0 };
};

struct SetPreferences {
    u64 request_id { 0 };
    protocol::Preferences preferences {};
};

struct SetProxy {
    u64 request_id { 0 };
    protocol::ProxyOptions proxy {};
};

// Answers `SiteInfoResult`.
struct GetSiteInfo {
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct SetSitePermission {
    u64 request_id { 0 };
    String origin {};
    protocol::PermissionKind permission {};
    protocol::PermissionSetting setting {};
};

// Answers `SiteDataResult`.
struct ListSiteData {
    u64 request_id { 0 };
};

// Forgets cookies and stored data of one registrable domain.
struct ClearSite {
    u64 request_id { 0 };
    String site {};
};

struct ClearData {
    u64 request_id { 0 };
    protocol::ClearDataOptions options {};
};

// Adds a filter list, replaces its contents, or switches it.
struct SetBlockList {
    u64 request_id { 0 };
    protocol::BlockList list {};
};

struct RemoveBlockList {
    u64 request_id { 0 };
    String id {};
};

// The user's own filter rules, one on each line.
struct SetBlockRules {
    u64 request_id { 0 };
    String rules {};
};

struct SetBlockingForSite {
    u64 request_id { 0 };
    String site {};
    bool enabled { false };
};

// Loads something for Solene itself, such as a filter list. No cookies are
// sent. Answers `Fetched`.
struct Fetch {
    u64 request_id { 0 };
    String url {};
    u32 max_bytes { 0 };
};

struct FillLogin {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String document {};
    String origin {};
    String username {};
    String password {};
};

// Answers `Processes`.
struct GetProcesses {
    u64 request_id { 0 };
};

struct EndProcess {
    u64 request_id { 0 };
    u32 pid { 0 };
};

// Starts or stops the server for remote developer tools. Answers `DevTools`.
struct SetDevTools {
    u64 request_id { 0 };
    bool enabled { false };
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
    commands::ExtensionWindowRequestDone,
    commands::HardReload,
    commands::SetZoom,
    commands::SetMuted,
    commands::SetVolume,
    commands::MediaCommand,
    commands::ExitFullscreen,
    commands::Screenshot,
    commands::PrintToPdf,
    commands::GetPageSource,
    commands::RunScript,
    commands::GetViewHistory,
    commands::SnapshotView,
    commands::AnswerSelect,
    commands::AnswerColor,
    commands::AnswerDate,
    commands::ClickNotification,
    commands::CloseNotification,
    commands::SetPreferences,
    commands::SetProxy,
    commands::GetSiteInfo,
    commands::SetSitePermission,
    commands::ListSiteData,
    commands::ClearSite,
    commands::ClearData,
    commands::SetBlockList,
    commands::RemoveBlockList,
    commands::SetBlockRules,
    commands::SetBlockingForSite,
    commands::Fetch,
    commands::FillLogin,
    commands::GetProcesses,
    commands::EndProcess,
    commands::SetDevTools>;

namespace events {

// The one answer to a command.
struct Reply {
    u64 request_id { 0 };
    // The view the command was for.
    Optional<u64> view_id {};
    // Why it failed, also for errors that have no text in Rust.
    String message {};
    Variant<protocol::EngineReply, protocol::EngineError> reply { protocol::EngineReply {} };
};

struct LoadStarted {
    u64 view_id { 0 };
    String url {};
};

struct UrlChanged {
    u64 view_id { 0 };
    String url {};
};

struct TitleChanged {
    u64 view_id { 0 };
    String title {};
};

struct LoadProgress {
    u64 view_id { 0 };
    f32 progress { 0 };
};

struct HistoryChanged {
    u64 view_id { 0 };
    bool can_go_back { false };
    bool can_go_forward { false };
    // Index of the current entry.
    u32 position { 0 };
    // Number of entries.
    u32 length { 0 };
};

struct LoadFinished {
    u64 view_id { 0 };
    String url {};
};

struct LoadFailed {
    u64 view_id { 0 };
    String url {};
    String message {};
};

struct FrameReady {
    u64 view_id { 0 };
    u64 frame_id { 0 };
    protocol::FrameData frame {};
};

struct Crashed {
    u64 view_id { 0 };
    String reason {};
};

struct PopupRequested {
    u64 popup_id { 0 };
    Optional<u64> opener {};
    String url {};
    bool activate { false };
    bool is_popup { false };
};

struct ViewClosed {
    u64 view_id { 0 };
};

struct CursorChanged {
    u64 view_id { 0 };
    protocol::CursorShape cursor {};
};

struct InputMethodStateChanged {
    u64 view_id { 0 };
    protocol::InputMethodState state {};
};

struct ClipboardChanged {
    u64 view_id { 0 };
    String text {};
};

struct DialogRequested {
    u64 dialog_id { 0 };
    u64 view_id { 0 };
    protocol::DialogKind kind {};
    String message {};
    String default_text {};
};

struct ClipboardReadRequested {
    u64 read_id { 0 };
    u64 view_id { 0 };
};

struct FindInPageResult {
    u64 view_id { 0 };
    u32 current_match { 0 };
    Optional<u32> total_matches {};
};

struct ZoomChanged {
    u64 view_id { 0 };
    f64 zoom { 0 };
};

struct ContextMenuRequested {
    protocol::ContextMenuRequested value {};
};

struct PermissionRequested {
    protocol::PermissionRequest value {};
};

struct PermissionCancelled {
    u64 permission_id { 0 };
    u64 view_id { 0 };
};

struct AuthenticationRequested {
    protocol::AuthenticationRequest value {};
};

struct AuthenticationCancelled {
    u64 auth_id { 0 };
    u64 view_id { 0 };
};

struct FilePickerRequested {
    protocol::FilePickerRequest value {};
};

struct DownloadPathRequested {
    u64 path_id { 0 };
    String suggested_path {};
};

struct DownloadChanged {
    protocol::DownloadChange change {};
    protocol::DownloadEntry download {};
};

struct HistoryListResult {
    u64 request_id { 0 };
    Vector<protocol::HistoryEntry> entries {};
};

struct AutocompleteResults {
    u64 request_id { 0 };
    Vector<protocol::AutocompleteEntry> entries {};
};

struct ExtensionsChanged {
    u32 change { 0 };
};

struct ExtensionsState {
    u64 request_id { 0 };
    String json {};
};

struct ExtensionInstallPrompt {
    u64 prompt_id { 0 };
    String json {};
};

struct ExtensionPermissionPrompt {
    u64 prompt_id { 0 };
    String json {};
};

struct ExtensionPermissionClosed {
    u64 prompt_id { 0 };
};

struct ExtensionNotice {
    String title {};
    String text {};
};

struct ExtensionWindowRequest {
    u64 request_id { 0 };
    String json {};
};

struct FaviconChanged {
    u64 view_id { 0 };
    // PNG; empty when the page has none.
    Vector<u8> png {};
};

struct IndicatorsChanged {
    u64 view_id { 0 };
    protocol::Indicators indicators {};
};

struct MediaChanged {
    protocol::MediaInfo value {};
};

// The pointer is over a link, or left it.
struct LinkHovered {
    u64 view_id { 0 };
    Optional<String> url {};
};

struct TooltipChanged {
    u64 view_id { 0 };
    Optional<String> text {};
};

// `0xRRGGBB`.
struct ThemeColorChanged {
    u64 view_id { 0 };
    Optional<u32> color {};
};

struct FullscreenChanged {
    u64 view_id { 0 };
    bool fullscreen { false };
};

struct SelectRequested {
    protocol::SelectRequest value {};
};

struct ColorRequested {
    u64 view_id { 0 };
    u32 color { 0 };
};

struct DateRequested {
    protocol::DateRequest value {};
};

// The page closed its own select, colour or date picker.
struct PickerClosed {
    u64 view_id { 0 };
};

struct NotificationShown {
    protocol::PageNotification value {};
};

struct NotificationClosed {
    u64 notification_id { 0 };
};

// A page wants to open an address that belongs to another app.
struct ExternalLinkRequested {
    u64 view_id { 0 };
    String url {};
};

struct LoginFieldFocused {
    protocol::LoginField value {};
};

struct LoginFieldBlurred {
    u64 view_id { 0 };
};

// Sent after a form with a password; it does not mean the login worked.
struct LoginSubmitted {
    protocol::SubmittedLogin value {};
};

// Blocked on this page since it started loading.
struct PageBlockedChanged {
    u64 view_id { 0 };
    u64 total { 0 };
    Vector<protocol::BlockedHost> hosts {};
};

// Blocked in the whole browser since the last event.
struct RequestsBlocked {
    u64 count { 0 };
    bool private_ { false };
};

struct ScreenshotReady {
    u64 request_id { 0 };
    u64 view_id { 0 };
    u32 width { 0 };
    u32 height { 0 };
    Vector<u8> png {};
};

struct PageSource {
    u64 request_id { 0 };
    u64 view_id { 0 };
    String url {};
    String source {};
};

struct ScriptResult {
    u64 request_id { 0 };
    u64 view_id { 0 };
    // The value as JSON.
    Optional<String> json {};
    String error {};
};

struct ViewHistory {
    u64 request_id { 0 };
    u64 view_id { 0 };
    Vector<protocol::HistoryStep> entries {};
    u32 position { 0 };
};

struct ViewSnapshot {
    u64 request_id { 0 };
    u64 view_id { 0 };
    // Empty when the page can't be brought back.
    Vector<u8> state {};
};

struct SiteInfoResult {
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::SiteInfo info {};
};

struct SiteDataResult {
    u64 request_id { 0 };
    Vector<protocol::SiteData> sites {};
};

struct Fetched {
    u64 request_id { 0 };
    u32 status { 0 };
    Vector<u8> bytes {};
    String error {};
};

struct Processes {
    u64 request_id { 0 };
    Vector<protocol::ProcessInfo> processes {};
};

struct DevTools {
    u64 request_id { 0 };
    bool enabled { false };
    u32 port { 0 };
};

// The engine host received a process termination signal (SIGINT/SIGTERM).
// The host should shut the application down through its normal quit path.
struct ShutdownRequested {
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
    events::FaviconChanged,
    events::IndicatorsChanged,
    events::MediaChanged,
    events::LinkHovered,
    events::TooltipChanged,
    events::ThemeColorChanged,
    events::FullscreenChanged,
    events::SelectRequested,
    events::ColorRequested,
    events::DateRequested,
    events::PickerClosed,
    events::NotificationShown,
    events::NotificationClosed,
    events::ExternalLinkRequested,
    events::LoginFieldFocused,
    events::LoginFieldBlurred,
    events::LoginSubmitted,
    events::PageBlockedChanged,
    events::RequestsBlocked,
    events::ScreenshotReady,
    events::PageSource,
    events::ScriptResult,
    events::ViewHistory,
    events::ViewSnapshot,
    events::SiteInfoResult,
    events::SiteDataResult,
    events::Fetched,
    events::Processes,
    events::DevTools,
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
    M(ExtensionWindowRequestDone) \
    M(HardReload) \
    M(SetZoom) \
    M(SetMuted) \
    M(SetVolume) \
    M(MediaCommand) \
    M(ExitFullscreen) \
    M(Screenshot) \
    M(PrintToPdf) \
    M(GetPageSource) \
    M(RunScript) \
    M(GetViewHistory) \
    M(SnapshotView) \
    M(AnswerSelect) \
    M(AnswerColor) \
    M(AnswerDate) \
    M(ClickNotification) \
    M(CloseNotification) \
    M(SetPreferences) \
    M(SetProxy) \
    M(GetSiteInfo) \
    M(SetSitePermission) \
    M(ListSiteData) \
    M(ClearSite) \
    M(ClearData) \
    M(SetBlockList) \
    M(RemoveBlockList) \
    M(SetBlockRules) \
    M(SetBlockingForSite) \
    M(Fetch) \
    M(FillLogin) \
    M(GetProcesses) \
    M(EndProcess) \
    M(SetDevTools)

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
    M(FaviconChanged) \
    M(IndicatorsChanged) \
    M(MediaChanged) \
    M(LinkHovered) \
    M(TooltipChanged) \
    M(ThemeColorChanged) \
    M(FullscreenChanged) \
    M(SelectRequested) \
    M(ColorRequested) \
    M(DateRequested) \
    M(PickerClosed) \
    M(NotificationShown) \
    M(NotificationClosed) \
    M(ExternalLinkRequested) \
    M(LoginFieldFocused) \
    M(LoginFieldBlurred) \
    M(LoginSubmitted) \
    M(PageBlockedChanged) \
    M(RequestsBlocked) \
    M(ScreenshotReady) \
    M(PageSource) \
    M(ScriptResult) \
    M(ViewHistory) \
    M(ViewSnapshot) \
    M(SiteInfoResult) \
    M(SiteDataResult) \
    M(Fetched) \
    M(Processes) \
    M(DevTools) \
    M(ShutdownRequested)
