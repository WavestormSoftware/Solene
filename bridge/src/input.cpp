// Input, focus, visibility, cursor and input-method handling for the bridge.

#include "bridge_internal.h"

#include <AK/ByteString.h>
#include <AK/StringView.h>
#include <LibGfx/Cursor.h>
#include <LibWebCommon/Page/InputEvent.h>
#include <LibWebCommon/UIEvents/KeyCode.h>
#include <LibWebCommon/UIEvents/MouseButton.h>

#include <cmath>
#include <limits>
#include <utility>

namespace solene {

namespace {

double usable_device_pixel_ratio(double device_pixel_ratio)
{
    if (!std::isfinite(device_pixel_ratio) || device_pixel_ratio <= 0.0)
        return 1.0;
    return device_pixel_ratio;
}

int logical_to_device_coordinate(float value, double device_pixel_ratio)
{
    double scaled = static_cast<double>(value) * device_pixel_ratio;
    if (!std::isfinite(scaled))
        return scaled < 0.0 ? std::numeric_limits<int>::min() : std::numeric_limits<int>::max();
    if (scaled >= static_cast<double>(std::numeric_limits<int>::max()))
        return std::numeric_limits<int>::max();
    if (scaled <= static_cast<double>(std::numeric_limits<int>::min()))
        return std::numeric_limits<int>::min();
    return static_cast<int>(std::lround(scaled));
}

Web::MouseEvent::Type to_web(protocol::MouseEventType type)
{
    switch (type) {
    case protocol::MouseEventType::Move:
        return Web::MouseEvent::Type::MouseMove;
    case protocol::MouseEventType::Down:
        return Web::MouseEvent::Type::MouseDown;
    case protocol::MouseEventType::Up:
        return Web::MouseEvent::Type::MouseUp;
    case protocol::MouseEventType::Leave:
        return Web::MouseEvent::Type::MouseLeave;
    case protocol::MouseEventType::Cancel:
        return Web::MouseEvent::Type::MouseCancel;
    case protocol::MouseEventType::Wheel:
        return Web::MouseEvent::Type::MouseWheel;
    }
    VERIFY_NOT_REACHED();
}

Web::UIEvents::MouseButton to_web(protocol::MouseButton button)
{
    switch (button) {
    case protocol::MouseButton::None:
        return Web::UIEvents::MouseButton::None;
    case protocol::MouseButton::Primary:
        return Web::UIEvents::MouseButton::Primary;
    case protocol::MouseButton::Middle:
        return Web::UIEvents::MouseButton::Middle;
    case protocol::MouseButton::Secondary:
        return Web::UIEvents::MouseButton::Secondary;
    case protocol::MouseButton::Backward:
        return Web::UIEvents::MouseButton::Backward;
    case protocol::MouseButton::Forward:
        return Web::UIEvents::MouseButton::Forward;
    }
    VERIFY_NOT_REACHED();
}

Web::UIEvents::MouseButton to_web(protocol::MouseButtons buttons)
{
    using Web::UIEvents::MouseButton;
    u32 result = 0;
    auto add = [&](u8 flag, MouseButton button) {
        if (buttons.has(flag))
            result |= static_cast<u32>(button);
    };
    add(protocol::MouseButtons::PRIMARY, MouseButton::Primary);
    add(protocol::MouseButtons::MIDDLE, MouseButton::Middle);
    add(protocol::MouseButtons::SECONDARY, MouseButton::Secondary);
    add(protocol::MouseButtons::BACKWARD, MouseButton::Backward);
    add(protocol::MouseButtons::FORWARD, MouseButton::Forward);
    return static_cast<MouseButton>(result);
}

Web::WheelDeltaPrecision to_web(protocol::WheelPrecision precision)
{
    switch (precision) {
    case protocol::WheelPrecision::Discrete:
        return Web::WheelDeltaPrecision::Discrete;
    case protocol::WheelPrecision::Precise:
        return Web::WheelDeltaPrecision::Precise;
    }
    VERIFY_NOT_REACHED();
}

Web::ScrollGesturePhase to_web(protocol::ScrollGesturePhase phase)
{
    switch (phase) {
    case protocol::ScrollGesturePhase::None:
        return Web::ScrollGesturePhase::None;
    case protocol::ScrollGesturePhase::Ongoing:
        return Web::ScrollGesturePhase::Ongoing;
    case protocol::ScrollGesturePhase::Momentum:
        return Web::ScrollGesturePhase::Momentum;
    case protocol::ScrollGesturePhase::Ended:
        return Web::ScrollGesturePhase::Ended;
    }
    VERIFY_NOT_REACHED();
}

Web::PointerType to_web(protocol::PointerType type)
{
    switch (type) {
    case protocol::PointerType::Mouse:
        return Web::PointerType::Mouse;
    case protocol::PointerType::Pen:
        return Web::PointerType::Pen;
    case protocol::PointerType::Touch:
        return Web::PointerType::Touch;
    }
    VERIFY_NOT_REACHED();
}

bool is_defined_key_code(uint32_t value)
{
    if (value > 0xFF)
        return false;
    switch (static_cast<Web::UIEvents::KeyCode>(value)) {
#define __ENUMERATE_KEY_CODE(name, ui_name, code) \
    case Web::UIEvents::KeyCode::Key_##name:
        ENUMERATE_KEY_CODES
#undef __ENUMERATE_KEY_CODE
        return true;
    }
    return false;
}

protocol::InputMode from_web(Web::HTML::InputMode input_mode)
{
    switch (input_mode) {
    case Web::HTML::InputMode::None:
        return protocol::InputMode::None;
    case Web::HTML::InputMode::Text:
        return protocol::InputMode::Text;
    case Web::HTML::InputMode::Telephone:
        return protocol::InputMode::Telephone;
    case Web::HTML::InputMode::URL:
        return protocol::InputMode::Url;
    case Web::HTML::InputMode::Email:
        return protocol::InputMode::Email;
    case Web::HTML::InputMode::Numeric:
        return protocol::InputMode::Numeric;
    case Web::HTML::InputMode::Decimal:
        return protocol::InputMode::Decimal;
    case Web::HTML::InputMode::Search:
        return protocol::InputMode::Search;
    }
    return protocol::InputMode::Text;
}

// CursorShape lists the standard cursors in Gfx order.
static_assert(to_underlying(Gfx::StandardCursor::None) == to_underlying(protocol::CursorShape::None));
static_assert(to_underlying(Gfx::StandardCursor::Arrow) == to_underlying(protocol::CursorShape::Arrow));
static_assert(to_underlying(Gfx::StandardCursor::Hand) == to_underlying(protocol::CursorShape::Hand));

}

Web::UIEvents::KeyModifier to_web(protocol::KeyModifiers modifiers)
{
    u32 result = 0;
    auto add = [&](u8 flag, Web::UIEvents::KeyModifier modifier) {
        if (modifiers.has(flag))
            result |= static_cast<u32>(modifier);
    };
    add(protocol::KeyModifiers::ALT, Web::UIEvents::Mod_Alt);
    add(protocol::KeyModifiers::CTRL, Web::UIEvents::Mod_Ctrl);
    add(protocol::KeyModifiers::SHIFT, Web::UIEvents::Mod_Shift);
    add(protocol::KeyModifiers::SUPER_KEY, Web::UIEvents::Mod_Super);
    add(protocol::KeyModifiers::KEYPAD, Web::UIEvents::Mod_Keypad);
    return static_cast<Web::UIEvents::KeyModifier>(result);
}

void BridgeView::install_input_callbacks()
{
    on_cursor_change = [this](Gfx::Cursor const& cursor) {
        if (m_suppressed) {
            m_last_cursor = cursor;
            return;
        }
        if (should_emit())
            m_engine.emit_cursor_changed(m_bridge_id, cursor);
    };
    on_input_method_state_change = [this] {
        if (m_suppressed) {
            m_last_input_method_state = input_method_state();
            m_has_input_method_state = true;
            return;
        }
        if (should_emit())
            m_engine.emit_input_method_state(m_bridge_id, input_method_state(), m_device_pixel_ratio);
    };
}

void BridgeView::detach_input_callbacks()
{
    on_cursor_change = nullptr;
    on_input_method_state_change = nullptr;
}

void BridgeEngine::emit_cursor_changed(u64 view_id, Gfx::Cursor const& cursor)
{
    // Image cursors have no bridge shape, so they fall back to Arrow.
    auto shape = protocol::CursorShape::Arrow;
    if (auto const* standard = cursor.get_pointer<Gfx::StandardCursor>()) {
        auto value = to_underlying(*standard);
        if (value >= 0 && value <= to_underlying(protocol::CursorShape::ZoomOut))
            shape = static_cast<protocol::CursorShape>(value);
    }
    emit(events::CursorChanged { .view_id = view_id, .cursor = shape });
}

void BridgeEngine::emit_input_method_state(u64 view_id, WebView::ViewImplementation::InputMethodState const& state,
    double device_pixel_ratio)
{
    double scale = usable_device_pixel_ratio(device_pixel_ratio);
    Optional<Array<f32, 4>> caret_rect;
    if (state.caret_rect.has_value()) {
        auto const& caret = *state.caret_rect;
        caret_rect = Array<f32, 4> {
            static_cast<f32>(caret.x().value() / scale),
            static_cast<f32>(caret.y().value() / scale),
            static_cast<f32>(caret.width().value() / scale),
            static_cast<f32>(caret.height().value() / scale),
        };
    }
    emit(events::InputMethodStateChanged {
        .view_id = view_id,
        .state = {
            .enabled = state.is_enabled,
            .sensitive = state.is_sensitive,
            .cursor_position = state.cursor_position,
            .anchor_position = state.anchor_position,
            .caret_rect = caret_rect,
            .input_mode = from_web(state.input_mode),
            .text_before_cursor = state.text_before_cursor.to_well_formed_utf8(),
            .text_after_cursor = state.text_after_cursor.to_well_formed_utf8(),
        },
    });
}

void BridgeEngine::handle(commands::MouseInput const& command)
{
    auto* view = input_view_for(command);
    if (!view)
        return;
    auto const& input = command.event;
    if (!std::isfinite(input.x) || !std::isfinite(input.y)
        || !std::isfinite(input.wheel_delta_x) || !std::isfinite(input.wheel_delta_y)) {
        reply_error(command, Failure::InvalidRequest, "non-finite mouse event value"sv);
        return;
    }
    if (input.click_count < 0) {
        reply_error(command, Failure::InvalidRequest, "invalid click count"sv);
        return;
    }
    if (input.button == protocol::MouseButton::None
        && (input.event_type == protocol::MouseEventType::Down || input.event_type == protocol::MouseEventType::Up)) {
        reply_error(command, Failure::InvalidRequest, "mouse press needs a button"sv);
        return;
    }

    // The bridge receives logical CSS pixels, while LibWeb's input events carry device pixels.
    double device_pixel_ratio = usable_device_pixel_ratio(view->device_scale());
    auto device_x = logical_to_device_coordinate(input.x, device_pixel_ratio);
    auto device_y = logical_to_device_coordinate(input.y, device_pixel_ratio);
    Web::DevicePixelPoint position { Web::DevicePixels { device_x }, Web::DevicePixels { device_y } };

    Web::MouseEvent event {};
    event.type = to_web(input.event_type);
    // The protocol carries no screen origin, so screen_position is viewport-local like position.
    event.position = position;
    event.screen_position = position;
    event.button = to_web(input.button);
    event.buttons = to_web(input.buttons);
    event.modifiers = to_web(input.modifiers);
    event.click_count = input.click_count;

    if (event.type == Web::MouseEvent::Type::MouseWheel) {
        // Wheel deltas are CSS pixels in LibWeb, so they are not scaled by the device pixel ratio.
        auto precision = to_web(input.wheel_precision);
        event.wheel_delta_x = static_cast<double>(input.wheel_delta_x);
        event.wheel_delta_y = static_cast<double>(input.wheel_delta_y);
        event.wheel_delta_precision = precision;
        event.wheel_tick_120ths_x = Web::wheel_tick_120ths_from_pixel_delta(event.wheel_delta_x, precision);
        event.wheel_tick_120ths_y = Web::wheel_tick_120ths_from_pixel_delta(event.wheel_delta_y, precision);
        event.scroll_gesture_phase = to_web(input.scroll_phase);
    }

    if (input.pointer_type != protocol::PointerType::Mouse) {
        // Native mouse input leaves pointer_data empty. Pen and touch need a non-mouse pointer id.
        Web::PointerProperties properties;
        properties.pointer_id = input.pointer_type == protocol::PointerType::Pen ? 1 : 2;
        properties.pointer_type = to_web(input.pointer_type);
        event.pointer_data = Web::PointerInputData { properties };
    }

    // enqueue_input_event assigns the event id and handles thread-safe delivery through the engine's input queue.
    view->enqueue_input_event(std::move(event));
    reply_ok(command);
}

void BridgeEngine::handle(commands::KeyInput const& command)
{
    auto* view = input_view_for(command);
    if (!view)
        return;
    auto const& input = command.event;
    if (!is_defined_key_code(input.key_code) || !is_defined_key_code(input.physical_key)
        || !is_defined_key_code(input.unmodified_key)) {
        reply_error(command, Failure::InvalidRequest, "invalid key code"sv);
        return;
    }
    if (input.code_point > 0x10FFFF || (input.code_point >= 0xD800 && input.code_point <= 0xDFFF)) {
        reply_error(command, Failure::InvalidRequest, "invalid key code point"sv);
        return;
    }

    // Key code 0 is Key_Invalid.
    Web::KeyEvent event {};
    event.type = input.event_type == protocol::KeyEventType::Down ? Web::KeyEvent::Type::KeyDown : Web::KeyEvent::Type::KeyUp;
    event.key = static_cast<Web::UIEvents::KeyCode>(input.key_code);
    if (input.key_code == 0 && input.code_point != 0)
        event.key = Web::UIEvents::code_point_to_key_code(input.code_point);
    event.modifiers = to_web(input.modifiers);
    event.code_point = input.code_point;
    event.repeat = input.repeat;
    event.should_insert_text = input.should_insert_text;
    event.physical_key = static_cast<Web::UIEvents::KeyCode>(input.physical_key);
    event.unmodified_key = static_cast<Web::UIEvents::KeyCode>(input.unmodified_key);

    // enqueue_input_event numbers the event (Web::set_input_event_id), so the bridge leaves id at 0.
    view->enqueue_input_event(std::move(event));
    reply_ok(command);
}

void BridgeEngine::handle(commands::TextInput const& command)
{
    using protocol::TextInputEvent;
    auto* view = input_view_for(command);
    if (!view)
        return;
    bool valid = command.event.value.visit(
        [&](TextInputEvent::SetMarked const& marked) {
            view->set_marked_text_from_input_method(Utf16String::from_utf8(marked.value));
            return true;
        },
        [&](TextInputEvent::Commit const& commit) {
            if (commit.replacement_length < 0)
                return false;
            view->commit_text_from_input_method(Utf16String::from_utf8(commit.text), commit.replacement_start, commit.replacement_length);
            return true;
        },
        [&](TextInputEvent::Unmark const&) {
            view->unmark_text_from_input_method();
            return true;
        });
    if (!valid) {
        reply_error(command, Failure::InvalidRequest, "invalid replacement length"sv);
        return;
    }
    reply_ok(command);
}

void BridgeEngine::handle(commands::SetFocus const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (!view->accepts_input() && command.focused) {
        reply_error(command, Failure::InvalidRequest, "view is hidden"sv);
        return;
    }
    view->set_has_system_focus(command.focused);
    reply_ok(command);
}

}
