// A small client for the bridge: typed commands in, typed events out.
#pragma once

#include "protocol.h"
#include "solene_bridge.h"

#include <span>
#include <string>
#include <string_view>

namespace solene::client {

namespace commands = protocol::commands;
namespace events = protocol::events;

inline String text(std::string const& value)
{
    return MUST(String::from_utf8(StringView { value.data(), value.size() }));
}

inline std::string to_std(String const& value)
{
    auto view = value.bytes_as_string_view();
    return { view.characters_without_null_termination(), view.length() };
}

template<typename Command>
Vector<u8> encoded(Command const& command)
{
    Vector<u8> message;
    protocol::encode(message, command);
    return message;
}

inline solene_status send_message(solene_bridge* bridge, Vector<u8> const& message)
{
    return solene_bridge_send(bridge, message.data(), message.size());
}

template<typename Command>
solene_status send(solene_bridge* bridge, u64 request_id, Command command)
{
    command.request_id = request_id;
    return send_message(bridge, encoded(command));
}

// Sends `command` with its one text of the form "~~~" replaced by raw bytes of the same length, which a String cannot
// hold.
template<typename Command>
solene_status send_with_raw_text(solene_bridge* bridge, u64 request_id, Command command, std::string_view bytes)
{
    command.request_id = request_id;
    auto message = encoded(command);
    std::string_view haystack { reinterpret_cast<char const*>(message.data()), message.size() };
    auto offset = haystack.find(std::string(bytes.size(), '~'));
    VERIFY(offset != std::string_view::npos);
    for (size_t i = 0; i < bytes.size(); ++i)
        message[offset + i] = static_cast<u8>(bytes[i]);
    return send_message(bridge, message);
}

// The view an event is about, if it names one that the host knows already.
template<typename Event>
Optional<u64> view_id_of(Event const& event)
{
    if constexpr (requires { event.view_id.has_value(); })
        return event.view_id;
    else if constexpr (requires { event.view_id; })
        return event.view_id;
    else
        return {};
}

}
