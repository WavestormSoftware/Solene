/*
 * Solene bridge: C ABI for the Ladybird LibWebView host engine.
 *
 * The bridge runs WebView::Application and its event loop on one dedicated
 * engine thread. Commands may be called from any thread and return after they
 * are queued; each queued command produces exactly one SOLENE_EVENT_REPLY
 * event from the engine thread, carrying the command's request ID. Callers
 * must not block the UI thread waiting for the engine.
 *
 * Failure contract:
 *  - Engine-level failures (NULL bridge, engine not running, closed, invalid
 *    arguments) are returned synchronously as a status and produce no reply
 *    event.
 *  - Command-level failures (unknown view, unknown popup, unknown frame,
 *    malformed URL) are delivered asynchronously as a SOLENE_EVENT_REPLY with
 *    the command's request ID and a non-OK status. The command call itself
 *    returns SOLENE_STATUS_OK when it was queued.
 *  - The C++ bridge is compiled with -fno-exceptions; allocation failure in
 *    the bridge terminates the process rather than returning a status.
 *
 * Lifetime contract:
 *  - Strings and pixel buffers passed to the event callback are borrowed and
 *    valid only for the duration of that callback. Copy anything that must
 *    outlive it. Strings are UTF-8 and are not NUL-terminated; a NULL data
 *    pointer with length 0 denotes an empty string.
 *  - The event callback runs on the engine thread. It must not block and must
 *    not call solene_bridge_destroy(). Calling solene_bridge_shutdown() from
 *    the engine thread is rejected with SOLENE_STATUS_INVALID_REQUEST without
 *    joining, so the host should schedule shutdown from another thread after
 *    the callback returns. The callback may be invoked until
 *    solene_bridge_shutdown() returns.
 *  - Opaque view, frame and popup IDs are owned by the bridge. View IDs are
 *    never 0; 0 is accepted for `opener` to mean "no opener". A view ID stops
 *    being valid when its SOLENE_EVENT_VIEW_CLOSED event is delivered.
 *  - Frames remain valid for release until their view closes or they are
 *    released; newer frames do not evict older outstanding frame IDs.
 *  - One bridge engine may be created per process; LibCore keeps process-global
 *    event-loop signal state. Creating a second engine, including after
 *    solene_bridge_destroy(), is rejected.
 *  - solene_bridge_destroy() must be called exactly once for a bridge returned
 *    by solene_bridge_create(), and no other bridge call may race with it. It
 *    shuts the engine down (if still running), joins the engine thread and
 *    frees the handle. The callback/userdata pair must stay valid until
 *    solene_bridge_destroy() returns.
 *
 * API version 6 adds WebExtension host support: extension state queries, install
 * and optional permission prompts, manager actions, toolbar action clicks,
 * sidebar toggling, shortcuts and extension popup/sidebar auxiliary views.
 * Version 5 added GPU presentation configuration and dma-buf frames
 * (SOLENE_FRAME_KIND_DMABUF) with per-view CPU fallback, on top of version 4's
 * find, zoom, context menu, permission, authentication, file picker, download,
 * history and opt-in search suggestion interfaces. Version 3 added the
 * clipboard read confirmation; version 2 added the normal persistent profile
 * host mode, input/IME, clipboard/dialog events and silent frame release.
 */

#ifndef SOLENE_BRIDGE_H
#define SOLENE_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define SOLENE_BRIDGE_API_VERSION 8u

/* Opaque engine handle. */
typedef struct solene_bridge solene_bridge;

/* Opaque identifiers. View IDs are allocated by the bridge and are never 0. */
typedef uint64_t solene_view_id;
typedef uint64_t solene_request_id;
typedef uint64_t solene_frame_id;
typedef uint64_t solene_popup_id;
typedef uint64_t solene_dialog_id;
typedef uint64_t solene_clipboard_read_id;
typedef uint64_t solene_permission_id;
typedef uint64_t solene_auth_id;
typedef uint64_t solene_file_picker_id;
typedef uint64_t solene_download_path_id;

/* Fixed-width status values (maps to solene_engine::EngineError in Rust). */
typedef int32_t solene_status;
enum {
    SOLENE_STATUS_OK = 0,
    SOLENE_STATUS_NOT_RUNNING = 1,
    SOLENE_STATUS_CLOSED = 2,
    SOLENE_STATUS_INVALID_VIEW = 3,
    SOLENE_STATUS_INVALID_REQUEST = 4,
    SOLENE_STATUS_UNSUPPORTED = 5,
    SOLENE_STATUS_BACKEND_ERROR = 6,
};

/* UTF-8 byte slice. Not NUL-terminated. NULL data with len 0 is empty. */
typedef struct solene_str {
    const char* data;
    size_t len;
} solene_str;

/* solene_bridge_options.flags bits. */
enum {
    /* The profile directory is an ephemeral private-window profile. The
     * bridge keeps history and favicons in memory so nothing is written to
     * disk for them. */
    SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE = 1u,
};

enum {
    /* Normal application host: no headless/test mode, persistent profile,
     * SQL database and helper sandboxes on, normal painting. */
    SOLENE_BRIDGE_MODE_NORMAL = 0,
    /* Headless smoke-test host: HeadlessMode::Test and IsTestMode::Yes with a
     * temporary profile. Never use for the app. */
    SOLENE_BRIDGE_MODE_SMOKE_TEST = 1,
};

typedef struct solene_bridge_options {
    /* Must be SOLENE_BRIDGE_API_VERSION. */
    uint32_t api_version;
    /* Bit set of SOLENE_BRIDGE_FLAG_* values; 0 when none. */
    uint32_t flags;
    /*
     * Optional UTF-8 path to the directory passed to WebView::Application
     * (normally <sdk>/bin or <sdk>/libexec). Empty uses the SDK directory the
     * bridge was built against.
     */
    solene_str sdk_directory;
    /*
     * Normal mode: absolute UTF-8 path to Solene's persistent profile root
     * (for example ~/.local/share/solene/profile). Passed to LibWebView as
     * --profile-path; must be non-empty, absolute, and contain no NUL bytes in
     * normal mode. Smoke-test mode ignores it because test mode always uses a
     * temporary profile. The bridge never calls setenv.
     */
    solene_str profile_directory;
    /* solene_bridge_mode value. */
    int32_t mode;
    /* Must be 0. */
    int32_t reserved;
    /*
     * Optional initial GPU presentation configuration supplied before
     * WebView::Application launches helper processes so the GPU helper receives
     * the exact render node and DRM format modifiers at startup without racing.
     */
    uint32_t presentation_gpu_enabled;
    uint32_t presentation_render_node_major;
    uint32_t presentation_render_node_minor;
    uint32_t presentation_modifier_count;
    const uint64_t* presentation_modifiers;
} solene_bridge_options;

#define SOLENE_BRIDGE_OPTIONS_INIT                                                       \
    {                                                                                    \
        SOLENE_BRIDGE_API_VERSION, 0u, { NULL, 0u }, { NULL, 0u },                        \
            SOLENE_BRIDGE_MODE_NORMAL, 0, 0u, 0u, 0u, 0u, NULL                           \
    }

/* Event type tags for solene_event.type. */
enum {
    SOLENE_EVENT_REPLY = 1,
    SOLENE_EVENT_LOAD_STARTED = 2,
    SOLENE_EVENT_URL_CHANGED = 3,
    SOLENE_EVENT_TITLE_CHANGED = 4,
    SOLENE_EVENT_HISTORY_CHANGED = 5,
    SOLENE_EVENT_LOAD_PROGRESS = 6,
    SOLENE_EVENT_LOAD_FINISHED = 7,
    SOLENE_EVENT_LOAD_FAILED = 8,
    SOLENE_EVENT_FRAME_READY = 9,
    SOLENE_EVENT_CRASHED = 10,
    SOLENE_EVENT_POPUP_REQUESTED = 11,
    SOLENE_EVENT_VIEW_CLOSED = 12,
    SOLENE_EVENT_CURSOR_CHANGED = 13,
    SOLENE_EVENT_INPUT_METHOD_STATE = 14,
    SOLENE_EVENT_CLIPBOARD_CHANGED = 15,
    SOLENE_EVENT_DIALOG_REQUESTED = 16,
    /* The host process received SIGINT/SIGTERM. The engine stays alive until
     * the host shuts it down; the event has no payload. */
    SOLENE_EVENT_SHUTDOWN_REQUESTED = 17,
    /* A page wants to read the system clipboard. Answer with
     * solene_bridge_answer_clipboard_read(); until then the read waits and
     * must not be treated as allowed. */
    SOLENE_EVENT_CLIPBOARD_READ_REQUESTED = 18,
    SOLENE_EVENT_FIND_IN_PAGE = 19,
    SOLENE_EVENT_ZOOM_CHANGED = 20,
    SOLENE_EVENT_CONTEXT_MENU_REQUESTED = 21,
    SOLENE_EVENT_PERMISSION_REQUESTED = 22,
    SOLENE_EVENT_PERMISSION_CANCELLED = 23,
    SOLENE_EVENT_AUTH_REQUESTED = 24,
    SOLENE_EVENT_AUTH_CANCELLED = 25,
    SOLENE_EVENT_FILE_PICKER_REQUESTED = 26,
    SOLENE_EVENT_DOWNLOAD_PATH_REQUESTED = 27,
    SOLENE_EVENT_DOWNLOAD_CHANGED = 28,
    SOLENE_EVENT_HISTORY_LIST = 29,
    SOLENE_EVENT_AUTOCOMPLETE_RESULTS = 30,
    SOLENE_EVENT_EXTENSIONS_CHANGED = 31,
    SOLENE_EVENT_EXTENSIONS_STATE = 32,
    SOLENE_EVENT_EXTENSION_INSTALL_PROMPT = 33,
    SOLENE_EVENT_EXTENSION_PERMISSION_PROMPT = 34,
    SOLENE_EVENT_EXTENSION_PERMISSION_CLOSED = 35,
    SOLENE_EVENT_EXTENSION_NOTICE = 36,
    /* An extension asked the UI to act on its tabs/windows. Answer with
     * solene_bridge_extension_window_request_done(). */
    SOLENE_EVENT_EXTENSION_WINDOW_REQUEST = 37,
};

enum {
    SOLENE_CONTEXT_MENU_PAGE = 0,
    SOLENE_CONTEXT_MENU_LINK = 1,
    SOLENE_CONTEXT_MENU_IMAGE = 2,
    SOLENE_CONTEXT_MENU_MEDIA = 3,
};

enum {
    SOLENE_CONTEXT_ACTION_COPY_IMAGE = 1,
    SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_PLAY = 2,
    SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_MUTE = 3,
    SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_CONTROLS = 4,
    SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_LOOP = 5,
    SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_STATISTICS = 6,
    SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_PICTURE_IN_PICTURE = 7,
    SOLENE_CONTEXT_ACTION_MEDIA_TOGGLE_FULLSCREEN = 8,
    SOLENE_CONTEXT_ACTION_SELECT_ALL = 9,
};

/* Permission names match Web::Permissions::PermissionName. */
enum {
    SOLENE_PERMISSION_CAMERA = 0,
    SOLENE_PERMISSION_GEOLOCATION = 1,
    SOLENE_PERMISSION_MICROPHONE = 2,
    SOLENE_PERMISSION_NOTIFICATIONS = 3,
};

enum {
    SOLENE_PERMISSION_PROMPT_QUESTION = 0,
    SOLENE_PERMISSION_PROMPT_SYSTEM_DENIED = 1,
};

/* Outcomes match Web::Permissions::PromptOutcome. */
enum {
    SOLENE_PERMISSION_OUTCOME_ALLOW_ALWAYS = 0,
    SOLENE_PERMISSION_OUTCOME_ALLOW_ONCE = 1,
    SOLENE_PERMISSION_OUTCOME_BLOCK = 2,
    SOLENE_PERMISSION_OUTCOME_DISMISSED = 3,
    SOLENE_PERMISSION_OUTCOME_IGNORED = 4,
    SOLENE_PERMISSION_OUTCOME_CANCELLED = 5,
};

/* Download status and change/action tags. */
enum {
    SOLENE_DOWNLOAD_STATUS_IN_PROGRESS = 0,
    SOLENE_DOWNLOAD_STATUS_PAUSED = 1,
    SOLENE_DOWNLOAD_STATUS_COMPLETED = 2,
    SOLENE_DOWNLOAD_STATUS_CANCELED = 3,
    SOLENE_DOWNLOAD_STATUS_FAILED = 4,
};

enum {
    SOLENE_DOWNLOAD_CHANGE_ADDED = 1,
    SOLENE_DOWNLOAD_CHANGE_UPDATED = 2,
    SOLENE_DOWNLOAD_CHANGE_REMOVED = 3,
};

enum {
    SOLENE_DOWNLOAD_ACTION_CANCEL = 1,
    SOLENE_DOWNLOAD_ACTION_PAUSE = 2,
    SOLENE_DOWNLOAD_ACTION_RESUME = 3,
    SOLENE_DOWNLOAD_ACTION_RETRY = 4,
    SOLENE_DOWNLOAD_ACTION_REMOVE = 5,
};

enum {
    SOLENE_AUTOCOMPLETE_SOURCE_HISTORY = 0,
    SOLENE_AUTOCOMPLETE_SOURCE_SEARCH = 1,
};

/* Frame payload tags for solene_frame_ready_event.frame_kind. */
enum {
    SOLENE_FRAME_KIND_CPU = 1,
    SOLENE_FRAME_KIND_DMABUF = 2,
};

/*
 * CPU pixel formats for solene_cpu_frame.pixel_format. BGRx/RGBx formats are
 * opaque; the unused x byte is ignored and the frame is treated as opaque.
 */
enum {
    SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED = 1,
    SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED = 2,
    SOLENE_PIXEL_FORMAT_BGRX8888 = 3,
    SOLENE_PIXEL_FORMAT_RGBX8888 = 4,
};

typedef struct solene_reply_event {
    solene_request_id request_id;
    /* View ID the command targeted, or 0 when it has no target view. */
    solene_view_id view_id;
    /* Set for a successful CreateView or accepted AnswerPopup, else 0. */
    solene_view_id created_view_id;
    /* solene_status value. */
    int32_t status;
    int32_t reserved;
    /* UTF-8 error detail; empty on success. */
    solene_str message;
} solene_reply_event;

typedef struct solene_view_url_event {
    solene_view_id view_id;
    solene_str url;
} solene_view_url_event;

typedef struct solene_view_title_event {
    solene_view_id view_id;
    solene_str title;
} solene_view_title_event;

typedef struct solene_history_changed_event {
    solene_view_id view_id;
    int32_t can_go_back;
    int32_t can_go_forward;
} solene_history_changed_event;

typedef struct solene_load_progress_event {
    solene_view_id view_id;
    /* Coarse progress in [0, 1]: 0 at load start, 0.5 at commit, 1 at finish. */
    float progress;
} solene_load_progress_event;

typedef struct solene_load_failed_event {
    solene_view_id view_id;
    solene_str url;
    solene_str message;
} solene_load_failed_event;

/* Input event constants. */

enum {
    SOLENE_MOD_ALT = 1u << 0,
    SOLENE_MOD_CTRL = 1u << 1,
    SOLENE_MOD_SHIFT = 1u << 2,
    SOLENE_MOD_SUPER = 1u << 3,
    SOLENE_MOD_KEYPAD = 1u << 4,
};

enum {
    SOLENE_MOUSE_EVENT_MOVE = 1,
    SOLENE_MOUSE_EVENT_DOWN = 2,
    SOLENE_MOUSE_EVENT_UP = 3,
    SOLENE_MOUSE_EVENT_LEAVE = 4,
    SOLENE_MOUSE_EVENT_CANCEL = 5,
    SOLENE_MOUSE_EVENT_WHEEL = 6,
};

/* Bit values for solene_mouse_event.button (one bit) and .buttons (OR of bits). */
enum {
    SOLENE_MOUSE_BUTTON_NONE = 0,
    SOLENE_MOUSE_BUTTON_PRIMARY = 1,
    SOLENE_MOUSE_BUTTON_MIDDLE = 2,
    SOLENE_MOUSE_BUTTON_SECONDARY = 4,
    SOLENE_MOUSE_BUTTON_BACKWARD = 8,
    SOLENE_MOUSE_BUTTON_FORWARD = 16,
};

enum {
    SOLENE_WHEEL_DISCRETE = 0,
    SOLENE_WHEEL_PRECISE = 1,
};

enum {
    SOLENE_SCROLL_PHASE_NONE = 0,
    SOLENE_SCROLL_PHASE_ONGOING = 1,
    SOLENE_SCROLL_PHASE_MOMENTUM = 2,
    SOLENE_SCROLL_PHASE_ENDED = 3,
};

enum {
    SOLENE_POINTER_MOUSE = 0,
    SOLENE_POINTER_PEN = 1,
    SOLENE_POINTER_TOUCH = 2,
};

enum {
    SOLENE_KEY_EVENT_DOWN = 1,
    SOLENE_KEY_EVENT_UP = 2,
};

enum {
    SOLENE_TEXT_INPUT_SET_MARKED = 1,
    SOLENE_TEXT_INPUT_COMMIT = 2,
    SOLENE_TEXT_INPUT_UNMARK = 3,
};

/* Cursor shapes reported by SOLENE_EVENT_CURSOR_CHANGED. */
enum {
    SOLENE_CURSOR_NONE = 0,
    SOLENE_CURSOR_HIDDEN = 1,
    SOLENE_CURSOR_ARROW = 2,
    SOLENE_CURSOR_CROSSHAIR = 3,
    SOLENE_CURSOR_IBEAM = 4,
    SOLENE_CURSOR_RESIZE_HORIZONTAL = 5,
    SOLENE_CURSOR_RESIZE_VERTICAL = 6,
    SOLENE_CURSOR_RESIZE_DIAGONAL_TLBR = 7,
    SOLENE_CURSOR_RESIZE_DIAGONAL_BLTR = 8,
    SOLENE_CURSOR_RESIZE_COLUMN = 9,
    SOLENE_CURSOR_RESIZE_ROW = 10,
    SOLENE_CURSOR_HAND = 11,
    SOLENE_CURSOR_HELP = 12,
    SOLENE_CURSOR_OPEN_HAND = 13,
    SOLENE_CURSOR_DRAG = 14,
    SOLENE_CURSOR_DRAG_COPY = 15,
    SOLENE_CURSOR_DRAG_LINK = 16,
    SOLENE_CURSOR_MOVE = 17,
    SOLENE_CURSOR_WAIT = 18,
    SOLENE_CURSOR_PROGRESS = 19,
    SOLENE_CURSOR_DISALLOWED = 20,
    SOLENE_CURSOR_EYEDROPPER = 21,
    SOLENE_CURSOR_ZOOM_IN = 22,
    SOLENE_CURSOR_ZOOM_OUT = 23,
};

/* Input modes in SOLENE_EVENT_INPUT_METHOD_STATE. */
enum {
    SOLENE_INPUT_MODE_NONE = 0,
    SOLENE_INPUT_MODE_TEXT = 1,
    SOLENE_INPUT_MODE_TELEPHONE = 2,
    SOLENE_INPUT_MODE_URL = 3,
    SOLENE_INPUT_MODE_EMAIL = 4,
    SOLENE_INPUT_MODE_NUMERIC = 5,
    SOLENE_INPUT_MODE_DECIMAL = 6,
    SOLENE_INPUT_MODE_SEARCH = 7,
};

/* Dialog kinds in SOLENE_EVENT_DIALOG_REQUESTED. */
enum {
    SOLENE_DIALOG_ALERT = 1,
    SOLENE_DIALOG_CONFIRM = 2,
    SOLENE_DIALOG_PROMPT = 3,
};

/*
 * Mouse input in logical (CSS) pixels relative to the page viewport's
 * top-left. The bridge scales by the current device-pixel ratio.
 * wheel_delta_x/y are positive scroll amounts in logical pixels; discrete
 * wheel notches are reported as 40 logical pixels per line (the bridge derives
 * tick counts). scroll_phase is meaningful for precise touchpad gestures.
 */
typedef struct solene_mouse_event {
    solene_view_id view_id;
    /* SOLENE_MOUSE_EVENT_* value. */
    int32_t type;
    /* SOLENE_MOUSE_BUTTON_* bit for Down/Up (NONE otherwise). */
    int32_t button;
    /* Bitmask of SOLENE_MOUSE_BUTTON_* currently held. */
    uint32_t buttons;
    /* Bitmask of SOLENE_MOD_* held. */
    uint32_t modifiers;
    int32_t click_count;
    float x;
    float y;
    float wheel_delta_x;
    float wheel_delta_y;
    /* SOLENE_WHEEL_* value. */
    int32_t wheel_precision;
    /* SOLENE_SCROLL_PHASE_* value. */
    int32_t scroll_phase;
    /* SOLENE_POINTER_* value. */
    int32_t pointer_type;
    int32_t reserved;
} solene_mouse_event;

/*
 * Keyboard event. key_code, physical_key and unmodified_key are Ladybird
 * UIEvents::KeyCode numeric values (0 = Key_Invalid). code_point is a Unicode
 * scalar for text-producing key presses (0 if none).
 */
typedef struct solene_key_event {
    solene_view_id view_id;
    /* SOLENE_KEY_EVENT_* value. */
    int32_t type;
    /* Bitmask of SOLENE_MOD_* held. */
    uint32_t modifiers;
    uint32_t key_code;
    uint32_t physical_key;
    uint32_t unmodified_key;
    uint32_t code_point;
    int32_t repeat;
    int32_t should_insert_text;
    int32_t reserved;
} solene_key_event;

/* Input-method (IME/dead-key composition) command. */
typedef struct solene_text_input_event {
    solene_view_id view_id;
    /* SOLENE_TEXT_INPUT_* value. */
    int32_t type;
    int32_t replacement_start;
    int32_t replacement_length;
    int32_t reserved;
    /* UTF-8 marked/committed text for SET_MARKED and COMMIT. */
    solene_str text;
} solene_text_input_event;

typedef struct solene_cpu_frame {
    uint32_t width;
    uint32_t height;
    /* Bytes between consecutive rows. */
    uint32_t stride;
    /* SOLENE_PIXEL_FORMAT_* value. */
    int32_t pixel_format;
    /* Borrowed pixels, stride * height bytes; valid only during the callback. */
    const uint8_t* pixels;
    size_t pixels_len;
} solene_cpu_frame;

/* One plane of a dma-buf frame. object_fds[plane.object_index] is its fd. */
typedef struct solene_dmabuf_plane {
    uint32_t object_index;
    uint32_t offset;
    uint32_t pitch;
} solene_dmabuf_plane;

/*
 * Dma-buf frame payload. object_fds and planes are borrowed and valid only
 * during the callback; the host must duplicate any fd it keeps. modifier is
 * never DRM_FORMAT_MOD_INVALID.
 */
typedef struct solene_dmabuf_frame {
    /* Full allocated buffer dimensions (used for Vulkan DRM modifier import). */
    uint32_t width;
    uint32_t height;
    uint32_t drm_format;
    uint32_t object_count;
    uint64_t modifier;
    const int32_t* object_fds;
    const solene_dmabuf_plane* planes;
    uint32_t plane_count;
    uint32_t reserved;
    /* Painted viewport region inside [0..width, 0..height] for clean-aperture crop. */
    uint32_t painted_width;
    uint32_t painted_height;
} solene_dmabuf_frame;

typedef struct solene_frame_ready_event {
    solene_view_id view_id;
    solene_frame_id frame_id;
    /* SOLENE_FRAME_KIND_* value. */
    int32_t frame_kind;
    int32_t reserved;
    union {
        solene_cpu_frame cpu;
        solene_dmabuf_frame dmabuf;
    } frame;
} solene_frame_ready_event;

typedef struct solene_crashed_event {
    solene_view_id view_id;
    solene_str reason;
} solene_crashed_event;

typedef struct solene_view_closed_event {
    solene_view_id view_id;
} solene_view_closed_event;

typedef struct solene_cursor_changed_event {
    solene_view_id view_id;
    /* SOLENE_CURSOR_* value. */
    int32_t cursor;
    int32_t reserved;
} solene_cursor_changed_event;

/*
 * The focused page field's text-input state. Text strings are UTF-8. caret_* is
 * a logical-pixel rectangle relative to the page viewport when
 * has_caret_rect != 0.
 */
typedef struct solene_input_method_state_event {
    solene_view_id view_id;
    int32_t enabled;
    int32_t sensitive;
    int32_t cursor_position;
    int32_t anchor_position;
    solene_str text_before_cursor;
    solene_str text_after_cursor;
    int32_t has_caret_rect;
    float caret_x;
    float caret_y;
    float caret_width;
    float caret_height;
    /* SOLENE_INPUT_MODE_* value. */
    int32_t input_mode;
    int32_t reserved;
} solene_input_method_state_event;

/* The page wrote plain text to the system clipboard (copy/cut/JS clipboard). */
typedef struct solene_clipboard_changed_event {
    solene_view_id view_id;
    solene_str text;
} solene_clipboard_changed_event;

typedef struct solene_dialog_requested_event {
    solene_dialog_id dialog_id;
    solene_view_id view_id;
    /* SOLENE_DIALOG_* value. */
    int32_t type;
    int32_t reserved;
    solene_str message;
    solene_str default_text;
} solene_dialog_requested_event;

typedef struct solene_clipboard_read_requested_event {
    solene_clipboard_read_id read_id;
    solene_view_id view_id;
} solene_clipboard_read_requested_event;

typedef struct solene_find_in_page_event {
    solene_view_id view_id;
    uint32_t current_match;
    int32_t has_total;
    uint32_t total_matches;
    int32_t reserved;
} solene_find_in_page_event;

typedef struct solene_zoom_changed_event {
    solene_view_id view_id;
    double zoom;
} solene_zoom_changed_event;

typedef struct solene_context_menu_requested_event {
    solene_view_id view_id;
    int32_t kind;
    int32_t is_editable;
    int32_t x;
    int32_t y;
    int32_t image_can_be_copied;
    int32_t has_media;
    solene_str link_url;
    solene_str page_url;
    solene_str selected_text;
    solene_str image_mime_type;
    solene_str extension_menus_json;
} solene_context_menu_requested_event;

typedef struct solene_permission_requested_event {
    solene_permission_id permission_id;
    solene_view_id view_id;
    int32_t permission;
    int32_t kind;
    int32_t is_file;
    int32_t show_os_hint;
    solene_str origin;
} solene_permission_requested_event;

typedef struct solene_permission_cancelled_event {
    solene_permission_id permission_id;
    solene_view_id view_id;
} solene_permission_cancelled_event;

typedef struct solene_auth_requested_event {
    solene_auth_id auth_id;
    solene_view_id view_id;
    int32_t navigates_top_level;
    int32_t reserved;
    solene_str url;
} solene_auth_requested_event;

typedef struct solene_auth_cancelled_event {
    solene_auth_id auth_id;
    solene_view_id view_id;
} solene_auth_cancelled_event;

typedef struct solene_file_picker_requested_event {
    solene_file_picker_id picker_id;
    solene_view_id view_id;
    int32_t allow_multiple;
    int32_t reserved;
    solene_str accepted_types;
} solene_file_picker_requested_event;

typedef struct solene_download_path_requested_event {
    solene_download_path_id path_id;
    solene_str suggested_path;
} solene_download_path_requested_event;

typedef struct solene_download_event {
    uint64_t download_id;
    int32_t change;
    int32_t status;
    int32_t is_private;
    int32_t can_resume;
    int32_t can_retry;
    int32_t waiting_to_retry;
    uint64_t downloaded_size;
    uint64_t total_size;
    solene_str url;
    solene_str destination;
    solene_str error;
} solene_download_event;

typedef struct solene_history_entry {
    solene_str url;
    solene_str title;
    int64_t visit_count;
    int64_t last_visited_unix;
} solene_history_entry;

typedef struct solene_history_list_event {
    solene_request_id request_id;
    uint32_t entry_count;
    uint32_t reserved;
    const solene_history_entry* entries;
} solene_history_list_event;

typedef struct solene_autocomplete_entry {
    solene_str url;
    solene_str title;
    solene_str subtitle;
    int32_t source;
    int32_t reserved;
} solene_autocomplete_entry;

typedef struct solene_autocomplete_results_event {
    solene_request_id request_id;
    uint32_t entry_count;
    uint32_t reserved;
    const solene_autocomplete_entry* entries;
} solene_autocomplete_results_event;

typedef struct solene_extensions_changed_event {
    /* Non-zero for changes the host may want to announce (for example a new install). */
    uint32_t change;
    uint32_t reserved;
} solene_extensions_changed_event;

typedef struct solene_extensions_state_event {
    solene_request_id request_id;
    /* UTF-8 JSON object with installed extensions, actions, popup and sidebar state. */
    solene_str json;
} solene_extensions_state_event;

typedef struct solene_extension_prompt_event {
    uint64_t prompt_id;
    /* UTF-8 JSON object describing the install or optional-permission prompt. */
    solene_str json;
} solene_extension_prompt_event;

typedef struct solene_extension_permission_closed_event {
    uint64_t prompt_id;
    uint32_t reserved;
} solene_extension_permission_closed_event;

typedef struct solene_extension_notice_event {
    solene_str title;
    solene_str text;
} solene_extension_notice_event;

typedef struct solene_extension_window_request_event {
    uint64_t request_id;
    /* UTF-8 JSON object with kind (move, activate, pin, create, update,
     * close), tab/window keys, moves, urls, bounds and flags. */
    solene_str json;
} solene_extension_window_request_event;

typedef struct solene_popup_requested_event {
    solene_popup_id popup_id;
    solene_view_id opener;
    solene_str url;
    /* Non-zero asks the host to activate/select the new tab. */
    int32_t activate;
    /* Non-zero when the page opened a popup window rather than a tab. */
    int32_t is_popup;
} solene_popup_requested_event;

typedef struct solene_event {
    /* SOLENE_EVENT_* value. */
    int32_t type;
    union {
        solene_reply_event reply;
        solene_view_url_event load_started;
        solene_view_url_event url_changed;
        solene_view_title_event title_changed;
        solene_history_changed_event history_changed;
        solene_load_progress_event load_progress;
        solene_view_url_event load_finished;
        solene_load_failed_event load_failed;
        solene_frame_ready_event frame_ready;
        solene_crashed_event crashed;
        solene_popup_requested_event popup_requested;
        solene_view_closed_event view_closed;
        solene_cursor_changed_event cursor_changed;
        solene_input_method_state_event input_method_state;
        solene_clipboard_changed_event clipboard_changed;
        solene_dialog_requested_event dialog_requested;
        solene_clipboard_read_requested_event clipboard_read_requested;
        solene_find_in_page_event find_in_page;
        solene_zoom_changed_event zoom_changed;
        solene_context_menu_requested_event context_menu_requested;
        solene_permission_requested_event permission_requested;
        solene_permission_cancelled_event permission_cancelled;
        solene_auth_requested_event auth_requested;
        solene_auth_cancelled_event auth_cancelled;
        solene_file_picker_requested_event file_picker_requested;
        solene_download_path_requested_event download_path_requested;
        solene_download_event download_changed;
        solene_history_list_event history_list;
        solene_autocomplete_results_event autocomplete_results;
        solene_extensions_changed_event extensions_changed;
        solene_extensions_state_event extensions_state;
        solene_extension_prompt_event extension_install_prompt;
        solene_extension_prompt_event extension_permission_prompt;
        solene_extension_permission_closed_event extension_permission_closed;
        solene_extension_notice_event extension_notice;
        solene_extension_window_request_event extension_window_request;
    } u;
} solene_event;

/* Called on the engine thread for every event. */
typedef void (*solene_event_callback)(void* user_data, const solene_event* event);

/* Return the bridge ABI version implemented by the loaded library. */
uint32_t solene_bridge_api_version(void);

/* Return a static human-readable bridge version string; do not free. */
const char* solene_bridge_version(void);

/*
 * Start the engine thread and initialize LibWebView. options->api_version
 * must equal SOLENE_BRIDGE_API_VERSION. On success writes a handle to
 * *out_bridge and returns SOLENE_STATUS_OK. On failure *out_bridge is set to
 * NULL and a non-OK status is returned. callback may be NULL (events are then
 * dropped); user_data is passed through unchanged.
 */
solene_status solene_bridge_create(solene_bridge_options const* options,
    solene_event_callback callback, void* user_data, solene_bridge** out_bridge);

/*
 * Shut the engine down: close all views (emitting ViewClosed for each), stop
 * the event loop, destroy the application and join the engine thread. This
 * blocks until shutdown completes. It is idempotent. No callback runs after
 * this returns. The handle remains valid until solene_bridge_destroy().
 * Calling this from the engine thread (including from the event callback)
 * returns SOLENE_STATUS_INVALID_REQUEST without joining.
 */
solene_status solene_bridge_shutdown(solene_bridge* bridge);

/*
 * Shut the engine down if necessary, close the wake pipes and free the handle.
 * Must be called exactly once and must not race with any other call.
 */
void solene_bridge_destroy(solene_bridge* bridge);

/*
 * Commands. All return a synchronous solene_status as described at the top of
 * this header. `request_id` is returned in the command's Reply event.
 */

solene_status solene_bridge_create_view(solene_bridge* bridge,
    solene_request_id request_id, solene_str url,
    uint32_t viewport_width, uint32_t viewport_height, float scale,
    int32_t is_private, solene_view_id opener);

solene_status solene_bridge_close_view(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

solene_status solene_bridge_navigate(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, solene_str url);

solene_status solene_bridge_reload(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

solene_status solene_bridge_stop(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

solene_status solene_bridge_go_back(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

solene_status solene_bridge_go_forward(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

solene_status solene_bridge_resize(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id,
    uint32_t viewport_width, uint32_t viewport_height, float scale);

/*
 * Acknowledge that the pixels of frame_id were consumed. Frames remain valid
 * for release until their view closes or they are released; newer frames do
 * not evict older outstanding frame IDs.
 */
solene_status solene_bridge_release_frame(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id,
    solene_frame_id frame_id);

/*
 * Release a frame without emitting a Reply event. Intended for acknowledging
 * frame events that the host rejected while decoding; same frame validation
 * as solene_bridge_release_frame, queued like other commands.
 */
solene_status solene_bridge_release_frame_silent(solene_bridge* bridge,
    solene_view_id view_id, solene_frame_id frame_id);

/*
 * Answer a SOLENE_EVENT_POPUP_REQUESTED. Accepting replies with
 * EngineReply::ViewCreated carrying the popup's view ID and replays the
 * popup's current load/URL/title/history/frame state before its subsequent
 * events; rejecting drops the pending view (and its suppressed state) and
 * replies Empty, with no ViewClosed event for the never-exposed view.
 */
solene_status solene_bridge_answer_popup(solene_bridge* bridge,
    solene_request_id request_id, solene_popup_id popup_id, int32_t accept);

/* Input, focus and visibility. All return a synchronous status and emit Reply. */

solene_status solene_bridge_send_mouse_event(solene_bridge* bridge,
    solene_request_id request_id, solene_mouse_event const* event);

solene_status solene_bridge_send_key_event(solene_bridge* bridge,
    solene_request_id request_id, solene_key_event const* event);

solene_status solene_bridge_send_text_input(solene_bridge* bridge,
    solene_request_id request_id, solene_text_input_event const* event);

/* System focus of the window/tab (page focus, keyboard focus and caret). */
solene_status solene_bridge_set_view_focus(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, int32_t focused);

/* Whether the view is visible (visible tab/window). Hidden views get Hidden
 * visibility state, lose system focus, and reject input, focus gains, and
 * clipboard copy/cut/paste commands with SOLENE_STATUS_INVALID_REQUEST. */
solene_status solene_bridge_set_view_visible(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, int32_t visible);

/* Clipboard. The engine keeps the latest system clipboard text supplied by
 * SOLENE_EVENT_CLIPBOARD_CHANGED / set_clipboard_text for page reads. Text
 * must be well-formed UTF-8; malformed or WTF-8 input is rejected
 * synchronously with SOLENE_STATUS_INVALID_REQUEST. */

solene_status solene_bridge_set_clipboard_text(solene_bridge* bridge,
    solene_request_id request_id, solene_str text);

solene_status solene_bridge_copy_selection(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

solene_status solene_bridge_cut_selection(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

solene_status solene_bridge_paste_from_clipboard(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

/* Answer a SOLENE_EVENT_DIALOG_REQUESTED alert/confirm/prompt. `accept` is
 * ignored for alerts; `text` is the response for prompts when accepted. */
solene_status solene_bridge_answer_dialog(solene_bridge* bridge,
    solene_request_id request_id, solene_dialog_id dialog_id, int32_t accept,
    solene_str text);

/* Answer a SOLENE_EVENT_CLIPBOARD_READ_REQUESTED. The pending read resolves
 * with `accept` (non-zero allows the page to read the clipboard, zero denies).
 * Unknown/already-cancelled read IDs reply with INVALID_REQUEST. */
solene_status solene_bridge_answer_clipboard_read(solene_bridge* bridge,
    solene_request_id request_id, solene_clipboard_read_id read_id,
    int32_t accept);


/* Find in page. Results arrive as SOLENE_EVENT_FIND_IN_PAGE. */
solene_status solene_bridge_find_in_page(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, solene_str query);
solene_status solene_bridge_find_next_match(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);
solene_status solene_bridge_find_previous_match(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);
solene_status solene_bridge_find_end(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

/* Per-site zoom (stored in LibWebView Settings). Emits ZOOM_CHANGED. */
solene_status solene_bridge_zoom_in(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);
solene_status solene_bridge_zoom_out(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);
solene_status solene_bridge_zoom_reset(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);

/* Perform an action chosen from the last context menu of a view. */
solene_status solene_bridge_context_menu_action(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, int32_t action);

/* Click an extension-supplied item from the last context menu on `view_id`. */
solene_status solene_bridge_extension_context_menu_click(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, uint64_t item_id,
    uint32_t modifiers);

/* Ask the engine to download a URL, optionally asking the host for a path. */
solene_status solene_bridge_download_url(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, solene_str url,
    int32_t prompt_for_path);

/* Answer SOLENE_EVENT_PERMISSION_REQUESTED. */
solene_status solene_bridge_answer_permission(solene_bridge* bridge,
    solene_request_id request_id, solene_permission_id permission_id,
    int32_t outcome);

/* Answer SOLENE_EVENT_AUTH_REQUESTED. `accept == 0` cancels the request.
 * `username` and `password` are UTF-8 and must not contain NUL bytes. */
solene_status solene_bridge_answer_authentication(solene_bridge* bridge,
    solene_request_id request_id, solene_auth_id auth_id, int32_t accept,
    solene_str username, solene_str password);

/* Answer SOLENE_EVENT_FILE_PICKER_REQUESTED with zero or more selected file
 * paths (UTF-8). A zero count cancels the picker. */
solene_status solene_bridge_answer_file_picker(solene_bridge* bridge,
    solene_request_id request_id, solene_file_picker_id picker_id,
    const solene_str* paths, uint32_t path_count);

/* Answer SOLENE_EVENT_DOWNLOAD_PATH_REQUESTED. `accept == 0` cancels; an
 * accepted path must be an absolute UTF-8 path without NUL bytes. */
solene_status solene_bridge_answer_download_path(solene_bridge* bridge,
    solene_request_id request_id, solene_download_path_id path_id,
    int32_t accept, solene_str path);

/* Downloads: cancel/pause/resume/retry/remove and synchronise the list. */
solene_status solene_bridge_download_action(solene_bridge* bridge,
    solene_request_id request_id, uint64_t download_id, int32_t action);
solene_status solene_bridge_sync_downloads(solene_bridge* bridge,
    solene_request_id request_id);

/* History (LibWebView HistoryStore) and opt-in search suggestions. */
solene_status solene_bridge_history_list(solene_bridge* bridge,
    solene_request_id request_id, solene_str query, uint32_t offset,
    uint32_t limit);
solene_status solene_bridge_history_remove(solene_bridge* bridge,
    solene_request_id request_id, solene_str url);
solene_status solene_bridge_configure_search(solene_bridge* bridge,
    solene_request_id request_id, solene_str engine_name,
    int32_t suggestions_enabled);
solene_status solene_bridge_autocomplete_query(solene_bridge* bridge,
    solene_request_id request_id, solene_str query, uint32_t limit);


/* Configure the GPU that presentation dma-bufs are allocated on, and the DRM
 * format modifiers both sides can import. `render_node_major`/`minor` are 0
 * when unknown. `enable` turns dma-buf frames on (when modifiers is non-empty)
 * or falls back to CPU frames for every view without a restart. */
solene_status solene_bridge_configure_presentation_gpu(solene_bridge* bridge,
    solene_request_id request_id, uint32_t render_node_major,
    uint32_t render_node_minor, const uint64_t* modifiers,
    uint32_t modifier_count, int32_t enable);

/* Switch one view back to CPU frames (or retry GPU frames) at runtime. */
solene_status solene_bridge_set_view_cpu_frames(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, int32_t use_cpu);



/* WebExtensions: query state for a view (0 for none) and mutate installed extensions. */
solene_status solene_bridge_extensions_list(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);
/* Install a Mozilla-signed packed .xpi or unpacked extension directory by path. */
solene_status solene_bridge_extension_install(solene_bridge* bridge,
    solene_request_id request_id, solene_str path);
/* Answer SOLENE_EVENT_EXTENSION_INSTALL_PROMPT / ..._PERMISSION_PROMPT. */
solene_status solene_bridge_answer_extension_install(solene_bridge* bridge,
    solene_request_id request_id, uint64_t prompt_id, int32_t accept);
solene_status solene_bridge_answer_extension_permission(solene_bridge* bridge,
    solene_request_id request_id, uint64_t prompt_id, int32_t accept);
solene_status solene_bridge_extension_set_enabled(solene_bridge* bridge,
    solene_request_id request_id, solene_str extension_id, int32_t enabled);
solene_status solene_bridge_extension_remove(solene_bridge* bridge,
    solene_request_id request_id, solene_str extension_id);
solene_status solene_bridge_extension_set_private_allowed(solene_bridge* bridge,
    solene_request_id request_id, solene_str extension_id, int32_t allowed);
solene_status solene_bridge_extension_set_pinned(solene_bridge* bridge,
    solene_request_id request_id, solene_str extension_id, int32_t pinned);
solene_status solene_bridge_extension_set_allow_unsigned(solene_bridge* bridge,
    solene_request_id request_id, int32_t enabled);
/* Click a toolbar action button, open its options page, or toggle its sidebar. */
solene_status solene_bridge_extension_click_action(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, solene_str extension_id);
solene_status solene_bridge_extension_open_options(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, solene_str extension_id);
solene_status solene_bridge_extension_toggle_sidebar(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, solene_str extension_id);
/* Dispatch an extension command shortcut (for example "Ctrl+Shift+Y"). */
solene_status solene_bridge_extension_dispatch_shortcut(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id, solene_str shortcut);
/* Reserve the browser's own chords so extensions cannot bind them (JSON array string). */
solene_status solene_bridge_extension_reserve_shortcuts(solene_bridge* bridge,
    solene_request_id request_id, solene_str shortcuts_json);
/* Close the extension popup anchored to the tab's toolbar (if any). */
solene_status solene_bridge_extension_close_popup(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id);
/* Report the UI's window placement for extension tabs/windows. The JSON uses
 * Solene bridge view ids; the bridge translates them to engine ids. */
solene_status solene_bridge_extension_window_report(solene_bridge* bridge,
    solene_request_id request_id, solene_str report_json);
/* Answer SOLENE_EVENT_EXTENSION_WINDOW_REQUEST. Empty error means success. */
solene_status solene_bridge_extension_window_request_done(solene_bridge* bridge,
    solene_request_id request_id, uint64_t window_request_id, solene_str error,
    uint64_t window_key, int32_t has_window_key);

#ifdef __cplusplus
}
#endif

#endif /* SOLENE_BRIDGE_H */
