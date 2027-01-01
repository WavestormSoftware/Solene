// The C ABI: validates what the host passes in and queues it for the engine thread.
#include "bridge_internal.h"

#include <AK/LexicalPath.h>

#include <atomic>

namespace {

// Stays set after destroy: LibCore's process-global event loop and signal state cannot be restarted.
std::atomic<bool> s_engine_exists { false };

solene::BridgeEngine& engine_of(solene_bridge* bridge)
{
    return *reinterpret_cast<solene::BridgeEngine*>(bridge);
}

bool is_valid(solene_str text)
{
    if (!text.data)
        return text.len == 0;
    return !StringView { text.data, text.len }.contains('\0');
}

bool is_valid(solene_bridge_options const& options)
{
    if (!is_valid(options.sdk_directory) || !is_valid(options.profile_directory) || options.reserved != 0)
        return false;
    if (options.presentation_modifier_count > 0 && !options.presentation_modifiers)
        return false;
    if (options.mode == SOLENE_BRIDGE_MODE_SMOKE_TEST)
        return true;
    if (options.mode != SOLENE_BRIDGE_MODE_NORMAL)
        return false;
    if (options.profile_directory.len == 0)
        return false;
    StringView profile { options.profile_directory.data, options.profile_directory.len };
    return LexicalPath { profile }.is_absolute() && Utf8View { profile }.validate(AllowLonelySurrogates::No);
}

}

extern "C" {

uint32_t solene_bridge_api_version(void)
{
    return SOLENE_BRIDGE_API_VERSION;
}

uint64_t solene_bridge_protocol_hash(void)
{
    return solene::protocol::HASH;
}

char const* solene_bridge_version(void)
{
    return "solene-bridge 0.7.0";
}

solene_status solene_bridge_create(solene_bridge_options const* options, solene_event_callback callback, void* user_data, solene_bridge** out_bridge)
{
    if (!options || !out_bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    *out_bridge = nullptr;
    if (options->api_version != SOLENE_BRIDGE_API_VERSION || options->protocol_hash != solene::protocol::HASH
        || (options->flags & ~static_cast<uint32_t>(SOLENE_BRIDGE_FLAG_PRIVATE_PROFILE)) != 0)
        return SOLENE_STATUS_BACKEND_ERROR;
    if (!is_valid(*options))
        return SOLENE_STATUS_INVALID_REQUEST;

    if (s_engine_exists.exchange(true))
        return SOLENE_STATUS_BACKEND_ERROR;

    auto engine = std::make_unique<solene::BridgeEngine>(*options, callback, user_data);
    if (!engine->start())
        return SOLENE_STATUS_BACKEND_ERROR;
    *out_bridge = reinterpret_cast<solene_bridge*>(engine.release());
    return SOLENE_STATUS_OK;
}

solene_status solene_bridge_send(solene_bridge* bridge, uint8_t const* message, size_t message_len)
{
    if (!bridge || !message)
        return SOLENE_STATUS_INVALID_REQUEST;
    auto command = solene::protocol::decode_command({ message, message_len });
    if (command.is_error())
        return SOLENE_STATUS_INVALID_REQUEST;
    // The one rule that spans two fields, so the schema cannot state it.
    if (auto const* gpu = command.value().get_pointer<solene::commands::ConfigurePresentationGpu>();
        gpu && gpu->enable && gpu->modifiers.is_empty())
        return SOLENE_STATUS_INVALID_REQUEST;
    return engine_of(bridge).enqueue(command.release_value());
}

solene_status solene_bridge_release_frame(solene_bridge* bridge, uint64_t view_id, uint64_t frame_id)
{
    if (!bridge || frame_id == 0)
        return SOLENE_STATUS_INVALID_REQUEST;
    return engine_of(bridge).enqueue(solene::SilentFrameRelease { view_id, frame_id });
}

solene_status solene_bridge_shutdown(solene_bridge* bridge)
{
    if (!bridge)
        return SOLENE_STATUS_INVALID_REQUEST;
    return engine_of(bridge).shutdown();
}

void solene_bridge_destroy(solene_bridge* bridge)
{
    if (!bridge)
        return;
    (void)engine_of(bridge).shutdown();
    delete &engine_of(bridge);
}
}
