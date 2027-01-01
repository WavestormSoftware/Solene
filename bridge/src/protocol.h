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

inline constexpr u64 HASH = 0x6cb61905e63fb8c5;

struct ViewportSize {
    u32 width { 0 };
    u32 height { 0 };
    f32 scale { 0 };
    bool operator==(ViewportSize const&) const = default;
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
    bool operator==(DmaBufPlane const&) const = default;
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
    bool operator==(KeyModifiers const&) const = default;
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
    bool operator==(MouseButtons const&) const = default;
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
    Canceled,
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

// Paper sizes and margins are in millimeters.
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
    bool operator==(Indicators const&) const = default;
};

struct HistoryStep {
    String url {};
    String title {};
};

struct Location {
    f64 latitude { 0 };
    f64 longitude { 0 };
    // In meters, like the others.
    f64 accuracy { 0 };
    Optional<f64> altitude {};
};

enum class LocationError : u8 {
    Denied,
    Unavailable,
    Timeout,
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
    bool operator==(SitePermission const&) const = default;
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
    bool operator==(ClearDataOptions const&) const = default;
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

// `unattended` is for a package Solene chose itself. It is added without a
// question if its store signed it, and the reply tells whether that worked. An
// update that wants more than before still asks.
struct ExtensionInstall {
    static constexpr u16 TAG = 45;
    u64 request_id { 0 };
    String path {};
    bool unattended { false };
};

// The extension that took over the passwords before this start, which
// `ExtensionsState` named as `password_manager`.
struct RestorePasswordManager {
    static constexpr u16 TAG = 46;
    u64 request_id { 0 };
    String extension_id {};
};

struct AnswerExtensionInstall {
    static constexpr u16 TAG = 47;
    u64 request_id { 0 };
    u64 prompt_id { 0 };
    bool accept { false };
};

struct AnswerExtensionPermission {
    static constexpr u16 TAG = 48;
    u64 request_id { 0 };
    u64 prompt_id { 0 };
    bool accept { false };
};

struct ExtensionSetEnabled {
    static constexpr u16 TAG = 49;
    u64 request_id { 0 };
    String extension_id {};
    bool enabled { false };
};

struct ExtensionRemove {
    static constexpr u16 TAG = 50;
    u64 request_id { 0 };
    String extension_id {};
};

struct ExtensionSetPrivateAllowed {
    static constexpr u16 TAG = 51;
    u64 request_id { 0 };
    String extension_id {};
    bool allowed { false };
};

struct ExtensionSetPinned {
    static constexpr u16 TAG = 52;
    u64 request_id { 0 };
    String extension_id {};
    bool pinned { false };
};

struct ExtensionSetAllowUnsigned {
    static constexpr u16 TAG = 53;
    u64 request_id { 0 };
    bool enabled { false };
};

struct ExtensionClickAction {
    static constexpr u16 TAG = 54;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionOpenOptions {
    static constexpr u16 TAG = 55;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionToggleSidebar {
    static constexpr u16 TAG = 56;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String extension_id {};
};

struct ExtensionDispatchShortcut {
    static constexpr u16 TAG = 57;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String shortcut {};
};

struct ExtensionReserveShortcuts {
    static constexpr u16 TAG = 58;
    u64 request_id { 0 };
    String shortcuts_json {};
};

struct ExtensionClosePopup {
    static constexpr u16 TAG = 59;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct ExtensionWindowReport {
    static constexpr u16 TAG = 60;
    u64 request_id { 0 };
    String json {};
};

struct ExtensionWindowRequestDone {
    static constexpr u16 TAG = 61;
    u64 request_id { 0 };
    u64 window_request_id { 0 };
    String error {};
    u64 window_key { 0 };
    bool has_window_key { false };
};

// Reloads without the cache.
struct HardReload {
    static constexpr u16 TAG = 62;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

struct SetZoom {
    static constexpr u16 TAG = 63;
    u64 request_id { 0 };
    u64 view_id { 0 };
    // 1.0 is 100%.
    f64 zoom { 0 };
};

struct SetMuted {
    static constexpr u16 TAG = 64;
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool muted { false };
};

// 0.0 to 1.0, besides mute.
struct SetVolume {
    static constexpr u16 TAG = 65;
    u64 request_id { 0 };
    u64 view_id { 0 };
    f64 volume { 0 };
};

struct MediaCommand {
    static constexpr u16 TAG = 66;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::MediaCommand action {};
};

// The user closes the window of a video, to stop it or to go on in its tab.
// `CloseView` for such a view stops the video too.
struct CloseVideoWindow {
    static constexpr u16 TAG = 67;
    u64 request_id { 0 };
    u64 view_id { 0 };
    bool keep_playing { false };
};

// Leaves page fullscreen after the user pressed Escape or F11.
struct ExitFullscreen {
    static constexpr u16 TAG = 68;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Answers `ScreenshotReady`.
struct Screenshot {
    static constexpr u16 TAG = 69;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::ScreenshotArea area {};
    // Page points relative to the document: x, y, width, height. Wins over `area`.
    Optional<Array<f32, 4>> rect {};
};

// A small picture of what the view shows, `width` by at most `height` pixels.
// What does not fit is cut off at the bottom. Works for CPU and GPU frames, but
// not for a hidden view: take it before hiding. Answers `ThumbnailReady`.
struct Thumbnail {
    static constexpr u16 TAG = 70;
    u64 request_id { 0 };
    u64 view_id { 0 };
    u32 width { 0 };
    u32 height { 0 };
};

// Replies when the file is written.
struct PrintToPdf {
    static constexpr u16 TAG = 71;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::PrintOptions options {};
};

// Answers `PageSource`.
struct GetPageSource {
    static constexpr u16 TAG = 72;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Runs a script beside the page, out of its reach. Answers `ScriptResult`.
struct RunScript {
    static constexpr u16 TAG = 73;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String source {};
};

// Answers `ViewHistory`.
struct GetViewHistory {
    static constexpr u16 TAG = 74;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Answers `ViewSnapshot`.
struct SnapshotView {
    static constexpr u16 TAG = 75;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Closes a `<select>` with an item, or with nothing.
struct AnswerSelect {
    static constexpr u16 TAG = 76;
    u64 request_id { 0 };
    u64 view_id { 0 };
    Optional<u32> id {};
};

// `0xRRGGBB`. `done` false previews the color while the picker stays open.
struct AnswerColor {
    static constexpr u16 TAG = 77;
    u64 request_id { 0 };
    u64 view_id { 0 };
    Optional<u32> color {};
    bool done { false };
};

struct AnswerDate {
    static constexpr u16 TAG = 78;
    u64 request_id { 0 };
    u64 view_id { 0 };
    Optional<String> value {};
};

struct ClickNotification {
    static constexpr u16 TAG = 79;
    u64 request_id { 0 };
    u64 notification_id { 0 };
};

struct CloseNotification {
    static constexpr u16 TAG = 80;
    u64 request_id { 0 };
    u64 notification_id { 0 };
};

// The answer to every `LocationRequested` so far.
struct SetLocation {
    static constexpr u16 TAG = 81;
    u64 request_id { 0 };
    Variant<protocol::Location, protocol::LocationError> location { protocol::Location {} };
};

struct SetPreferences {
    static constexpr u16 TAG = 82;
    u64 request_id { 0 };
    protocol::Preferences preferences {};
};

struct SetProxy {
    static constexpr u16 TAG = 83;
    u64 request_id { 0 };
    protocol::ProxyOptions proxy {};
};

// Answers `SiteInfoResult`.
struct GetSiteInfo {
    static constexpr u16 TAG = 84;
    u64 request_id { 0 };
    u64 view_id { 0 };
};

// Counts for every tab in the session of this view: the private one or the normal one.
struct SetSitePermission {
    static constexpr u16 TAG = 85;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String origin {};
    protocol::PermissionKind permission {};
    protocol::PermissionSetting setting {};
};

// Answers `SiteDataResult`.
struct ListSiteData {
    static constexpr u16 TAG = 86;
    u64 request_id { 0 };
};

// Forgets cookies and stored data of one registrable domain.
struct ClearSite {
    static constexpr u16 TAG = 87;
    u64 request_id { 0 };
    String site {};
};

struct ClearData {
    static constexpr u16 TAG = 88;
    u64 request_id { 0 };
    protocol::ClearDataOptions options {};
};

// Adds a filter list, replaces its contents, or switches it.
struct SetBlockList {
    static constexpr u16 TAG = 89;
    u64 request_id { 0 };
    protocol::BlockList list {};
};

struct RemoveBlockList {
    static constexpr u16 TAG = 90;
    u64 request_id { 0 };
    String id {};
};

// The user's own filter rules, one on each line.
struct SetBlockRules {
    static constexpr u16 TAG = 91;
    u64 request_id { 0 };
    String rules {};
};

struct SetBlockingForSite {
    static constexpr u16 TAG = 92;
    u64 request_id { 0 };
    String site {};
    bool enabled { false };
};

// Loads something for Solene itself, such as a filter list. No cookies are
// sent. Answers `Fetched`.
struct Fetch {
    static constexpr u16 TAG = 93;
    u64 request_id { 0 };
    String url {};
    u32 max_bytes { 0 };
};

// Like `Fetch`, into a new file at an absolute path, for what is too large to
// keep in memory. `Fetched` has no bytes then, and after a failure the file is
// gone.
struct FetchFile {
    static constexpr u16 TAG = 94;
    u64 request_id { 0 };
    String url {};
    u32 max_bytes { 0 };
    String path {};
};

struct FillLogin {
    static constexpr u16 TAG = 95;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String document {};
    String origin {};
    String username {};
    String password {};
};

// Answers `Processes`.
struct GetProcesses {
    static constexpr u16 TAG = 96;
    u64 request_id { 0 };
};

struct EndProcess {
    static constexpr u16 TAG = 97;
    u64 request_id { 0 };
    u32 pid { 0 };
};

// Starts or stops the server for remote developer tools. Answers `DevTools`.
struct SetDevTools {
    static constexpr u16 TAG = 98;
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
    commands::RestorePasswordManager,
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
    commands::CloseVideoWindow,
    commands::ExitFullscreen,
    commands::Screenshot,
    commands::Thumbnail,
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
    commands::SetLocation,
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
    commands::FetchFile,
    commands::FillLogin,
    commands::GetProcesses,
    commands::EndProcess,
    commands::SetDevTools>;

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
    // The browser or an extension opens it, not a page, so nothing blocks it.
    bool trusted { false };
};

// An extension asked to show this tab.
struct TabActivationRequested {
    static constexpr u16 TAG = 11;
    u64 view_id { 0 };
};

// A page asked for a small window with its video, which is a view of its own.
// Show it right away; `ViewClosed` tells when the window has to go.
struct VideoWindowOpened {
    static constexpr u16 TAG = 12;
    u64 view_id { 0 };
    u64 video { 0 };
    u32 width { 0 };
    u32 height { 0 };
};

// The video changed its shape. The size is a wish, in points.
struct VideoWindowResized {
    static constexpr u16 TAG = 13;
    u64 view_id { 0 };
    u32 width { 0 };
    u32 height { 0 };
};

struct ViewClosed {
    static constexpr u16 TAG = 14;
    u64 view_id { 0 };
};

struct CursorChanged {
    static constexpr u16 TAG = 15;
    u64 view_id { 0 };
    protocol::CursorShape cursor {};
};

struct InputMethodStateChanged {
    static constexpr u16 TAG = 16;
    u64 view_id { 0 };
    protocol::InputMethodState state {};
};

struct ClipboardChanged {
    static constexpr u16 TAG = 17;
    u64 view_id { 0 };
    String text {};
};

struct DialogRequested {
    static constexpr u16 TAG = 18;
    u64 dialog_id { 0 };
    u64 view_id { 0 };
    protocol::DialogKind kind {};
    String message {};
    String default_text {};
};

struct ClipboardReadRequested {
    static constexpr u16 TAG = 19;
    u64 read_id { 0 };
    u64 view_id { 0 };
};

struct FindInPageResult {
    static constexpr u16 TAG = 20;
    u64 view_id { 0 };
    u32 current_match { 0 };
    Optional<u32> total_matches {};
};

struct ZoomChanged {
    static constexpr u16 TAG = 21;
    u64 view_id { 0 };
    f64 zoom { 0 };
};

struct ContextMenuRequested {
    static constexpr u16 TAG = 22;
    protocol::ContextMenuRequested value {};
};

struct PermissionRequested {
    static constexpr u16 TAG = 23;
    protocol::PermissionRequest value {};
};

struct PermissionCanceled {
    static constexpr u16 TAG = 24;
    u64 permission_id { 0 };
    u64 view_id { 0 };
};

struct AuthenticationRequested {
    static constexpr u16 TAG = 25;
    protocol::AuthenticationRequest value {};
};

struct AuthenticationCanceled {
    static constexpr u16 TAG = 26;
    u64 auth_id { 0 };
    u64 view_id { 0 };
};

struct FilePickerRequested {
    static constexpr u16 TAG = 27;
    protocol::FilePickerRequest value {};
};

struct DownloadPathRequested {
    static constexpr u16 TAG = 28;
    u64 path_id { 0 };
    String suggested_path {};
};

struct DownloadChanged {
    static constexpr u16 TAG = 29;
    protocol::DownloadChange change {};
    protocol::DownloadEntry download {};
};

struct HistoryListResult {
    static constexpr u16 TAG = 30;
    u64 request_id { 0 };
    Vector<protocol::HistoryEntry> entries {};
};

struct AutocompleteResults {
    static constexpr u16 TAG = 31;
    u64 request_id { 0 };
    Vector<protocol::AutocompleteEntry> entries {};
};

struct ExtensionsChanged {
    static constexpr u16 TAG = 32;
    u32 change { 0 };
};

struct ExtensionsState {
    static constexpr u16 TAG = 33;
    u64 request_id { 0 };
    String json {};
};

struct ExtensionInstallPrompt {
    static constexpr u16 TAG = 34;
    u64 prompt_id { 0 };
    String json {};
};

struct ExtensionPermissionPrompt {
    static constexpr u16 TAG = 35;
    u64 prompt_id { 0 };
    String json {};
};

struct ExtensionPermissionClosed {
    static constexpr u16 TAG = 36;
    u64 prompt_id { 0 };
};

struct ExtensionNotice {
    static constexpr u16 TAG = 37;
    String title {};
    String text {};
};

struct ExtensionWindowRequest {
    static constexpr u16 TAG = 38;
    u64 request_id { 0 };
    String json {};
};

struct FaviconChanged {
    static constexpr u16 TAG = 39;
    u64 view_id { 0 };
    // PNG; empty when the page has none.
    Vector<u8> png {};
};

struct IndicatorsChanged {
    static constexpr u16 TAG = 40;
    u64 view_id { 0 };
    protocol::Indicators indicators {};
};

struct MediaChanged {
    static constexpr u16 TAG = 41;
    protocol::MediaInfo value {};
};

// The pointer is over a link, or left it.
struct LinkHovered {
    static constexpr u16 TAG = 42;
    u64 view_id { 0 };
    Optional<String> url {};
};

struct TooltipChanged {
    static constexpr u16 TAG = 43;
    u64 view_id { 0 };
    Optional<String> text {};
};

// `0xRRGGBB`.
struct ThemeColorChanged {
    static constexpr u16 TAG = 44;
    u64 view_id { 0 };
    Optional<u32> color {};
};

struct FullscreenChanged {
    static constexpr u16 TAG = 45;
    u64 view_id { 0 };
    bool fullscreen { false };
};

struct SelectRequested {
    static constexpr u16 TAG = 46;
    protocol::SelectRequest value {};
};

struct ColorRequested {
    static constexpr u16 TAG = 47;
    u64 view_id { 0 };
    u32 color { 0 };
};

struct DateRequested {
    static constexpr u16 TAG = 48;
    protocol::DateRequest value {};
};

// The page closed its own select, color or date picker.
struct PickerClosed {
    static constexpr u16 TAG = 49;
    u64 view_id { 0 };
};

// The page whose alert, question or "leave this page?" was open is gone.
struct DialogWithdrawn {
    static constexpr u16 TAG = 50;
    u64 view_id { 0 };
};

// The page that asked for files is gone. An answer does nothing any more.
struct FilePickerWithdrawn {
    static constexpr u16 TAG = 51;
    u64 view_id { 0 };
};

// The page asked to be printed, with `window.print()`. At most once a second.
struct PrintRequested {
    static constexpr u16 TAG = 52;
    u64 view_id { 0 };
};

struct NotificationShown {
    static constexpr u16 TAG = 53;
    protocol::PageNotification value {};
};

struct NotificationClosed {
    static constexpr u16 TAG = 54;
    u64 notification_id { 0 };
};

// A page that may know the position asks for it. One question at a time.
struct LocationRequested {
    static constexpr u16 TAG = 55;
};

// A page wants to open an address that belongs to another app.
struct ExternalLinkRequested {
    static constexpr u16 TAG = 56;
    u64 view_id { 0 };
    String url {};
};

struct LoginFieldFocused {
    static constexpr u16 TAG = 57;
    protocol::LoginField value {};
};

struct LoginFieldBlurred {
    static constexpr u16 TAG = 58;
    u64 view_id { 0 };
};

// Sent after a form with a password; it does not mean the login worked.
struct LoginSubmitted {
    static constexpr u16 TAG = 59;
    protocol::SubmittedLogin value {};
};

// Blocked on this page since it started loading.
struct PageBlockedChanged {
    static constexpr u16 TAG = 60;
    u64 view_id { 0 };
    u64 total { 0 };
    Vector<protocol::BlockedHost> hosts {};
};

// Blocked in the whole browser since the last event.
struct RequestsBlocked {
    static constexpr u16 TAG = 61;
    u64 count { 0 };
    bool private_ { false };
};

struct ScreenshotReady {
    static constexpr u16 TAG = 62;
    u64 request_id { 0 };
    u64 view_id { 0 };
    u32 width { 0 };
    u32 height { 0 };
    Vector<u8> png {};
};

// Opaque RGBA, 8 bits each, rows without padding.
struct ThumbnailReady {
    static constexpr u16 TAG = 63;
    u64 request_id { 0 };
    u64 view_id { 0 };
    u32 width { 0 };
    u32 height { 0 };
    Vector<u8> rgba {};
};

struct PageSource {
    static constexpr u16 TAG = 64;
    u64 request_id { 0 };
    u64 view_id { 0 };
    String url {};
    String source {};
};

struct ScriptResult {
    static constexpr u16 TAG = 65;
    u64 request_id { 0 };
    u64 view_id { 0 };
    // The value as JSON.
    Optional<String> json {};
    String error {};
};

struct ViewHistory {
    static constexpr u16 TAG = 66;
    u64 request_id { 0 };
    u64 view_id { 0 };
    Vector<protocol::HistoryStep> entries {};
    u32 position { 0 };
};

struct ViewSnapshot {
    static constexpr u16 TAG = 67;
    u64 request_id { 0 };
    u64 view_id { 0 };
    // Empty when the page can't be brought back.
    Vector<u8> state {};
};

struct SiteInfoResult {
    static constexpr u16 TAG = 68;
    u64 request_id { 0 };
    u64 view_id { 0 };
    protocol::SiteInfo info {};
};

struct SiteDataResult {
    static constexpr u16 TAG = 69;
    u64 request_id { 0 };
    Vector<protocol::SiteData> sites {};
};

struct Fetched {
    static constexpr u16 TAG = 70;
    u64 request_id { 0 };
    u32 status { 0 };
    Vector<u8> bytes {};
    String error {};
};

struct Processes {
    static constexpr u16 TAG = 71;
    u64 request_id { 0 };
    Vector<protocol::ProcessInfo> processes {};
};

struct DevTools {
    static constexpr u16 TAG = 72;
    u64 request_id { 0 };
    bool enabled { false };
    u32 port { 0 };
};

// The engine host received a process termination signal (SIGINT/SIGTERM).
// The host should shut the application down through its normal quit path.
struct ShutdownRequested {
    static constexpr u16 TAG = 73;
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
    events::TabActivationRequested,
    events::VideoWindowOpened,
    events::VideoWindowResized,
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
    events::PermissionCanceled,
    events::AuthenticationRequested,
    events::AuthenticationCanceled,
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
    events::DialogWithdrawn,
    events::FilePickerWithdrawn,
    events::PrintRequested,
    events::NotificationShown,
    events::NotificationClosed,
    events::LocationRequested,
    events::ExternalLinkRequested,
    events::LoginFieldFocused,
    events::LoginFieldBlurred,
    events::LoginSubmitted,
    events::PageBlockedChanged,
    events::RequestsBlocked,
    events::ScreenshotReady,
    events::ThumbnailReady,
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
    M(RestorePasswordManager) \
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
    M(CloseVideoWindow) \
    M(ExitFullscreen) \
    M(Screenshot) \
    M(Thumbnail) \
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
    M(SetLocation) \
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
    M(FetchFile) \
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
    M(TabActivationRequested) \
    M(VideoWindowOpened) \
    M(VideoWindowResized) \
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
    M(PermissionCanceled) \
    M(AuthenticationRequested) \
    M(AuthenticationCanceled) \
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
    M(DialogWithdrawn) \
    M(FilePickerWithdrawn) \
    M(PrintRequested) \
    M(NotificationShown) \
    M(NotificationClosed) \
    M(LocationRequested) \
    M(ExternalLinkRequested) \
    M(LoginFieldFocused) \
    M(LoginFieldBlurred) \
    M(LoginSubmitted) \
    M(PageBlockedChanged) \
    M(RequestsBlocked) \
    M(ScreenshotReady) \
    M(ThumbnailReady) \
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
