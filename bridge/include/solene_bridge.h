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
 *    not call solene_bridge_shutdown() or solene_bridge_destroy(). It may be
 *    invoked until solene_bridge_shutdown() returns.
 *  - Opaque view, frame and popup IDs are owned by the bridge. View IDs are
 *    never 0; 0 is accepted for `opener` to mean "no opener". A view ID stops
 *    being valid when its SOLENE_EVENT_VIEW_CLOSED event is delivered.
 *  - One bridge engine may be created per process; LibCore keeps process-global
 *    event-loop signal state, so creating a second engine after destroy is not supported.
 *  - solene_bridge_destroy() must be called exactly once for a bridge returned
 *    by solene_bridge_create(), and no other bridge call may race with it. It
 *    shuts the engine down (if still running), joins the engine thread and
 *    frees the handle. The callback/userdata pair must stay valid until
 *    solene_bridge_destroy() returns.
 *
 * This version delivers CPU frames only (SOLENE_FRAME_KIND_CPU); the dma-buf
 * frame payload is declared for a later version and is not emitted.
 */

#ifndef SOLENE_BRIDGE_H
#define SOLENE_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define SOLENE_BRIDGE_API_VERSION 1u

/* Opaque engine handle. */
typedef struct solene_bridge solene_bridge;

/* Opaque identifiers. View IDs are allocated by the bridge and are never 0. */
typedef uint64_t solene_view_id;
typedef uint64_t solene_request_id;
typedef uint64_t solene_frame_id;
typedef uint64_t solene_popup_id;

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

typedef struct solene_bridge_options {
    /* Must be SOLENE_BRIDGE_API_VERSION. */
    uint32_t api_version;
    /* Must be 0. */
    uint32_t flags;
    /*
     * Optional UTF-8 path to the directory passed to WebView::Application
     * (normally <sdk>/bin or <sdk>/libexec). Empty uses the SDK directory the
     * bridge was built against.
     */
    solene_str sdk_directory;
    /*
     * Optional UTF-8 path used as XDG_CONFIG_HOME, XDG_DATA_HOME and
     * XDG_CACHE_HOME for this engine's profile and helpers while the engine
     * runs. The previous environment values are restored when the engine
     * thread exits, whether startup succeeds or fails. Empty keeps the process
     * environment as is. Note that LibWebView's test mode (used by this
     * headless bridge) still forces a temporary profile under the system temp
     * directory; the XDG directories still point at this directory.
     */
    solene_str user_data_directory;
} solene_bridge_options;

#define SOLENE_BRIDGE_OPTIONS_INIT \
    { SOLENE_BRIDGE_API_VERSION, 0u, { NULL, 0u }, { NULL, 0u } }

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
};

/* Frame payload tags for solene_frame_ready_event.frame_kind. */
enum {
    SOLENE_FRAME_KIND_CPU = 1,
    SOLENE_FRAME_KIND_DMABUF = 2,
};

/*
 * CPU pixel formats for solene_cpu_frame.pixel_format. Shared CPU buffers
 * from the SDK are normally BGRA8888 premultiplied; BGRx8888 bitmaps are
 * reported as BGRA8888_PREMULTIPLIED (opaque) and RGBA8888/RGBx8888 bitmaps as
 * RGBA8888_PREMULTIPLIED.
 */
enum {
    SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED = 1,
    SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED = 2,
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

/* Declared for a later bridge version; not emitted by API version 1. */
typedef struct solene_dmabuf_plane {
    uint32_t object_index;
    uint32_t offset;
    uint32_t pitch;
} solene_dmabuf_plane;

/*
 * Declared for a later bridge version; not emitted by API version 1.
 * object_fds and planes are borrowed and valid only during the callback.
 */
typedef struct solene_dmabuf_frame {
    uint32_t width;
    uint32_t height;
    uint32_t drm_format;
    uint32_t object_count;
    uint64_t modifier;
    const int32_t* object_fds;
    const solene_dmabuf_plane* planes;
    uint32_t plane_count;
    uint32_t reserved;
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

typedef struct solene_popup_requested_event {
    solene_popup_id popup_id;
    solene_view_id opener;
    solene_str url;
} solene_popup_requested_event;

typedef struct solene_view_closed_event {
    solene_view_id view_id;
} solene_view_closed_event;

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
 * for release until a bounded number of newer frames replaces them.
 */
solene_status solene_bridge_release_frame(solene_bridge* bridge,
    solene_request_id request_id, solene_view_id view_id,
    solene_frame_id frame_id);

/*
 * Answer a SOLENE_EVENT_POPUP_REQUESTED. Accepting replies with
 * EngineReply::ViewCreated carrying the popup's view ID and replays the
 * popup's current load/URL/title/history/frame state before its subsequent
 * events; rejecting drops the pending view (and its suppressed state) and
 * replies Empty, with no ViewClosed event for the never-exposed view.
 */
solene_status solene_bridge_answer_popup(solene_bridge* bridge,
    solene_request_id request_id, solene_popup_id popup_id, int32_t accept);

#ifdef __cplusplus
}
#endif

#endif /* SOLENE_BRIDGE_H */
