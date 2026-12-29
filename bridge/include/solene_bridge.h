/*
 * Solene bridge: C ABI for the Ladybird LibWebView host engine.
 *
 * Commands and events are messages. bridge/protocol.schema defines them;
 * `cargo xtask protocol` generates their encoders and decoders for Rust
 * (crates/solene-engine/src/protocol.rs) and C++ (bridge/src/protocol.h).
 * This header only moves them.
 *
 * The bridge runs WebView::Application and its event loop on one dedicated
 * engine thread. solene_bridge_send() may be called from any thread and
 * returns once the command is queued.
 *
 * Failure contract:
 *  - A command the bridge cannot queue (NULL arguments, a message that does not
 *    decode or breaks a rule of the schema, an engine that is not running or
 *    closed) is reported by the returned status and produces no reply event.
 *  - Every queued command produces exactly one Reply event with its request ID.
 *    Failures found while running it (unknown view, malformed URL, ...) are in
 *    that reply.
 *  - The bridge is compiled with -fno-exceptions; allocation failure terminates
 *    the process.
 *
 * Lifetime contract:
 *  - Everything passed to the event callback is borrowed until it returns. Copy
 *    the bytes and dup() the file descriptors that must outlive it.
 *  - The callback runs on the engine thread, must not block and must not call
 *    solene_bridge_destroy(). It may be invoked until solene_bridge_shutdown()
 *    returns.
 *  - View IDs are never 0 and stop being valid with their ViewClosed event.
 *    Frames stay valid until they are released or their view closes; newer
 *    frames do not evict older ones.
 *  - One engine may be created per process, also after solene_bridge_destroy():
 *    LibCore keeps process-global event-loop and signal state.
 */

#ifndef SOLENE_BRIDGE_H
#define SOLENE_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Version of this header. The messages are versioned by their schema hash. */
#define SOLENE_BRIDGE_API_VERSION 9u

/* Opaque engine handle. */
typedef struct solene_bridge solene_bridge;

typedef int32_t solene_status;
enum {
    SOLENE_STATUS_OK = 0,
    SOLENE_STATUS_NOT_RUNNING = 1,
    SOLENE_STATUS_CLOSED = 2,
    SOLENE_STATUS_INVALID_REQUEST = 4,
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
    /* The schema hash the host was built with. Must equal
     * solene_bridge_protocol_hash(). */
    uint64_t protocol_hash;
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
    /* SOLENE_BRIDGE_MODE_* value. */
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

/*
 * Called on the engine thread for every event. `message` is an encoded event.
 * A FrameReady event also carries the page's memory, never inside the message:
 * dma-buf frames their file descriptors in `fds`, CPU frames their rows in
 * `pixels`. Every other event has fd_count 0 and pixels_len 0.
 */
typedef void (*solene_event_callback)(void* user_data,
    const uint8_t* message, size_t message_len,
    const int* fds, size_t fd_count,
    const void* pixels, size_t pixels_len);

/* The API version and schema hash of the loaded library. */
uint32_t solene_bridge_api_version(void);
uint64_t solene_bridge_protocol_hash(void);

/* A static human-readable version string; do not free. */
const char* solene_bridge_version(void);

/*
 * Start the engine thread and initialize LibWebView. On success writes a handle
 * to *out_bridge and returns SOLENE_STATUS_OK. On failure *out_bridge is NULL. A
 * different API version or schema hash is SOLENE_STATUS_BACKEND_ERROR. callback
 * may be NULL (events are then dropped); it and user_data must stay valid until
 * solene_bridge_destroy() returns.
 */
solene_status solene_bridge_create(const solene_bridge_options* options,
    solene_event_callback callback, void* user_data, solene_bridge** out_bridge);

/* Queue one encoded command. The bytes are not used after this returns. */
solene_status solene_bridge_send(solene_bridge* bridge,
    const uint8_t* message, size_t message_len);

/*
 * Queue the release of a frame without a Reply event, for frames the host could
 * not use. frame_id must not be 0; an unknown frame is ignored.
 */
solene_status solene_bridge_release_frame(solene_bridge* bridge,
    uint64_t view_id, uint64_t frame_id);

/*
 * Close all views (emitting ViewClosed for each), stop the event loop, destroy
 * the application and join the engine thread. Blocks until that is done and is
 * idempotent; no callback runs after it returns. From the engine thread it
 * returns SOLENE_STATUS_INVALID_REQUEST and does nothing.
 */
solene_status solene_bridge_shutdown(solene_bridge* bridge);

/*
 * Shut the engine down if necessary and free the handle. Must be called exactly
 * once per created bridge and must not race with any other call.
 */
void solene_bridge_destroy(solene_bridge* bridge);

#ifdef __cplusplus
}
#endif

#endif
