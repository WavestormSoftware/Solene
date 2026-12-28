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

Web::UIEvents::KeyModifier key_modifier_from_bridge(uint32_t modifiers)
{
    uint32_t result = 0;
    if (modifiers & SOLENE_MOD_ALT)
        result |= static_cast<uint32_t>(Web::UIEvents::Mod_Alt);
    if (modifiers & SOLENE_MOD_CTRL)
        result |= static_cast<uint32_t>(Web::UIEvents::Mod_Ctrl);
    if (modifiers & SOLENE_MOD_SHIFT)
        result |= static_cast<uint32_t>(Web::UIEvents::Mod_Shift);
    if (modifiers & SOLENE_MOD_SUPER)
        result |= static_cast<uint32_t>(Web::UIEvents::Mod_Super);
    if (modifiers & SOLENE_MOD_KEYPAD)
        result |= static_cast<uint32_t>(Web::UIEvents::Mod_Keypad);
    return static_cast<Web::UIEvents::KeyModifier>(result);
}

bool mouse_event_type_from_bridge(int32_t type, Web::MouseEvent::Type& out)
{
    switch (type) {
    case SOLENE_MOUSE_EVENT_MOVE:
        out = Web::MouseEvent::Type::MouseMove;
        return true;
    case SOLENE_MOUSE_EVENT_DOWN:
        out = Web::MouseEvent::Type::MouseDown;
        return true;
    case SOLENE_MOUSE_EVENT_UP:
        out = Web::MouseEvent::Type::MouseUp;
        return true;
    case SOLENE_MOUSE_EVENT_LEAVE:
        out = Web::MouseEvent::Type::MouseLeave;
        return true;
    case SOLENE_MOUSE_EVENT_CANCEL:
        out = Web::MouseEvent::Type::MouseCancel;
        return true;
    case SOLENE_MOUSE_EVENT_WHEEL:
        out = Web::MouseEvent::Type::MouseWheel;
        return true;
    default:
        return false;
    }
}

bool mouse_button_from_bridge(int32_t button, Web::UIEvents::MouseButton& out)
{
    switch (button) {
    case SOLENE_MOUSE_BUTTON_NONE:
        out = Web::UIEvents::MouseButton::None;
        return true;
    case SOLENE_MOUSE_BUTTON_PRIMARY:
        out = Web::UIEvents::MouseButton::Primary;
        return true;
    case SOLENE_MOUSE_BUTTON_MIDDLE:
        out = Web::UIEvents::MouseButton::Middle;
        return true;
    case SOLENE_MOUSE_BUTTON_SECONDARY:
        out = Web::UIEvents::MouseButton::Secondary;
        return true;
    case SOLENE_MOUSE_BUTTON_BACKWARD:
        out = Web::UIEvents::MouseButton::Backward;
        return true;
    case SOLENE_MOUSE_BUTTON_FORWARD:
        out = Web::UIEvents::MouseButton::Forward;
        return true;
    default:
        return false;
    }
}

bool mouse_buttons_from_bridge(uint32_t buttons, Web::UIEvents::MouseButton& out)
{
    constexpr uint32_t valid_mask = SOLENE_MOUSE_BUTTON_PRIMARY | SOLENE_MOUSE_BUTTON_MIDDLE
        | SOLENE_MOUSE_BUTTON_SECONDARY | SOLENE_MOUSE_BUTTON_BACKWARD | SOLENE_MOUSE_BUTTON_FORWARD;
    if (buttons & ~valid_mask)
        return false;

    uint32_t result = 0;
    if (buttons & SOLENE_MOUSE_BUTTON_PRIMARY)
        result |= static_cast<uint32_t>(Web::UIEvents::MouseButton::Primary);
    if (buttons & SOLENE_MOUSE_BUTTON_MIDDLE)
        result |= static_cast<uint32_t>(Web::UIEvents::MouseButton::Middle);
    if (buttons & SOLENE_MOUSE_BUTTON_SECONDARY)
        result |= static_cast<uint32_t>(Web::UIEvents::MouseButton::Secondary);
    if (buttons & SOLENE_MOUSE_BUTTON_BACKWARD)
        result |= static_cast<uint32_t>(Web::UIEvents::MouseButton::Backward);
    if (buttons & SOLENE_MOUSE_BUTTON_FORWARD)
        result |= static_cast<uint32_t>(Web::UIEvents::MouseButton::Forward);
    out = static_cast<Web::UIEvents::MouseButton>(result);
    return true;
}

bool wheel_precision_from_bridge(int32_t precision, Web::WheelDeltaPrecision& out)
{
    switch (precision) {
    case SOLENE_WHEEL_DISCRETE:
        out = Web::WheelDeltaPrecision::Discrete;
        return true;
    case SOLENE_WHEEL_PRECISE:
        out = Web::WheelDeltaPrecision::Precise;
        return true;
    default:
        return false;
    }
}

bool scroll_gesture_phase_from_bridge(int32_t phase, Web::ScrollGesturePhase& out)
{
    switch (phase) {
    case SOLENE_SCROLL_PHASE_NONE:
        out = Web::ScrollGesturePhase::None;
        return true;
    case SOLENE_SCROLL_PHASE_ONGOING:
        out = Web::ScrollGesturePhase::Ongoing;
        return true;
    case SOLENE_SCROLL_PHASE_MOMENTUM:
        out = Web::ScrollGesturePhase::Momentum;
        return true;
    case SOLENE_SCROLL_PHASE_ENDED:
        out = Web::ScrollGesturePhase::Ended;
        return true;
    default:
        return false;
    }
}

bool modifiers_from_bridge_are_valid(uint32_t modifiers)
{
    constexpr uint32_t valid_mask = SOLENE_MOD_ALT | SOLENE_MOD_CTRL | SOLENE_MOD_SHIFT | SOLENE_MOD_SUPER | SOLENE_MOD_KEYPAD;
    return (modifiers & ~valid_mask) == 0;
}

bool pointer_type_from_bridge(int32_t pointer_type, Web::PointerType& out)
{
    switch (pointer_type) {
    case SOLENE_POINTER_MOUSE:
        out = Web::PointerType::Mouse;
        return true;
    case SOLENE_POINTER_PEN:
        out = Web::PointerType::Pen;
        return true;
    case SOLENE_POINTER_TOUCH:
        out = Web::PointerType::Touch;
        return true;
    default:
        return false;
    }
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

StringView string_view_for(std::string const& text)
{
    if (text.empty())
        return {};
    return StringView { text.data(), text.size() };
}

int32_t input_mode_from_bridge(Web::HTML::InputMode input_mode)
{
    switch (input_mode) {
    case Web::HTML::InputMode::None:
        return SOLENE_INPUT_MODE_NONE;
    case Web::HTML::InputMode::Text:
        return SOLENE_INPUT_MODE_TEXT;
    case Web::HTML::InputMode::Telephone:
        return SOLENE_INPUT_MODE_TELEPHONE;
    case Web::HTML::InputMode::URL:
        return SOLENE_INPUT_MODE_URL;
    case Web::HTML::InputMode::Email:
        return SOLENE_INPUT_MODE_EMAIL;
    case Web::HTML::InputMode::Numeric:
        return SOLENE_INPUT_MODE_NUMERIC;
    case Web::HTML::InputMode::Decimal:
        return SOLENE_INPUT_MODE_DECIMAL;
    case Web::HTML::InputMode::Search:
        return SOLENE_INPUT_MODE_SEARCH;
    }
    return SOLENE_INPUT_MODE_TEXT;
}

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

void BridgeEngine::emit_cursor_changed(solene_view_id view_id, Gfx::Cursor const& cursor)
{
    solene_event event {};
    event.type = SOLENE_EVENT_CURSOR_CHANGED;
    event.u.cursor_changed.view_id = view_id;
    event.u.cursor_changed.cursor = SOLENE_CURSOR_ARROW;
    if (auto const* standard = cursor.get_pointer<Gfx::StandardCursor>()) {
        auto value = static_cast<int32_t>(*standard);
        if (value >= SOLENE_CURSOR_NONE && value <= SOLENE_CURSOR_ZOOM_OUT)
            event.u.cursor_changed.cursor = value;
    }
    // Image cursors have no bridge shape, so they fall back to Arrow.
    emit(event);
}

void BridgeEngine::emit_input_method_state(solene_view_id view_id, WebView::ViewImplementation::InputMethodState const& state,
    double device_pixel_ratio)
{
    // Keep the UTF-8 buffers alive until emit() returns: the callback borrows their bytes.
    auto text_before = state.text_before_cursor.to_well_formed_utf8().to_byte_string();
    auto text_after = state.text_after_cursor.to_well_formed_utf8().to_byte_string();
    double scale = usable_device_pixel_ratio(device_pixel_ratio);

    solene_event event {};
    event.type = SOLENE_EVENT_INPUT_METHOD_STATE;
    auto& payload = event.u.input_method_state;
    payload.view_id = view_id;
    payload.enabled = state.is_enabled ? 1 : 0;
    payload.sensitive = state.is_sensitive ? 1 : 0;
    payload.cursor_position = state.cursor_position;
    payload.anchor_position = state.anchor_position;
    payload.text_before_cursor = to_c_str(text_before.view());
    payload.text_after_cursor = to_c_str(text_after.view());
    payload.has_caret_rect = state.caret_rect.has_value() ? 1 : 0;
    if (state.caret_rect.has_value()) {
        auto const& caret = *state.caret_rect;
        payload.caret_x = static_cast<float>(caret.x().value() / scale);
        payload.caret_y = static_cast<float>(caret.y().value() / scale);
        payload.caret_width = static_cast<float>(caret.width().value() / scale);
        payload.caret_height = static_cast<float>(caret.height().value() / scale);
    }
    payload.input_mode = input_mode_from_bridge(state.input_mode);
    emit(event);
}

void BridgeEngine::handle_mouse_event(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (!view->accepts_input()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "view is hidden"sv);
        return;
    }
    if (!modifiers_from_bridge_are_valid(command.modifiers)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid modifiers"sv);
        return;
    }

    Web::MouseEvent event {};
    if (!mouse_event_type_from_bridge(command.mouse_type, event.type)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid mouse event type"sv);
        return;
    }
    if (!std::isfinite(command.x) || !std::isfinite(command.y)
        || !std::isfinite(command.wheel_delta_x) || !std::isfinite(command.wheel_delta_y)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "non-finite mouse event value"sv);
        return;
    }
    if (command.click_count < 0) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid click count"sv);
        return;
    }

    Web::UIEvents::MouseButton button = Web::UIEvents::MouseButton::None;
    if (!mouse_button_from_bridge(command.mouse_button, button)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid mouse button"sv);
        return;
    }
    if ((event.type == Web::MouseEvent::Type::MouseDown || event.type == Web::MouseEvent::Type::MouseUp)
        && button == Web::UIEvents::MouseButton::None) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "mouse press needs a button"sv);
        return;
    }

    Web::UIEvents::MouseButton buttons = Web::UIEvents::MouseButton::None;
    if (!mouse_buttons_from_bridge(command.buttons, buttons)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid held mouse buttons"sv);
        return;
    }

    Web::WheelDeltaPrecision precision = Web::WheelDeltaPrecision::Discrete;
    if (!wheel_precision_from_bridge(command.wheel_precision, precision)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid wheel precision"sv);
        return;
    }
    Web::ScrollGesturePhase scroll_phase = Web::ScrollGesturePhase::None;
    if (!scroll_gesture_phase_from_bridge(command.scroll_phase, scroll_phase)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid scroll phase"sv);
        return;
    }
    Web::PointerType pointer_type = Web::PointerType::Mouse;
    if (!pointer_type_from_bridge(command.pointer_type, pointer_type)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid pointer type"sv);
        return;
    }

    // The bridge receives logical CSS pixels, while LibWeb's input events carry device pixels.
    double device_pixel_ratio = usable_device_pixel_ratio(view->device_scale());
    auto device_x = logical_to_device_coordinate(command.x, device_pixel_ratio);
    auto device_y = logical_to_device_coordinate(command.y, device_pixel_ratio);
    Web::DevicePixelPoint position { Web::DevicePixels { device_x }, Web::DevicePixels { device_y } };

    // The C ABI carries no screen origin, so screen_position is viewport-local like position.
    event.position = position;
    event.screen_position = position;
    event.button = button;
    event.buttons = buttons;
    event.modifiers = key_modifier_from_bridge(command.modifiers);
    event.click_count = command.click_count;

    if (event.type == Web::MouseEvent::Type::MouseWheel) {
        // Wheel deltas are CSS pixels in LibWeb, so they are not scaled by the device pixel ratio.
        event.wheel_delta_x = static_cast<double>(command.wheel_delta_x);
        event.wheel_delta_y = static_cast<double>(command.wheel_delta_y);
        event.wheel_delta_precision = precision;
        event.wheel_tick_120ths_x = Web::wheel_tick_120ths_from_pixel_delta(event.wheel_delta_x, precision);
        event.wheel_tick_120ths_y = Web::wheel_tick_120ths_from_pixel_delta(event.wheel_delta_y, precision);
        event.scroll_gesture_phase = scroll_phase;
    }

    if (pointer_type != Web::PointerType::Mouse) {
        // Native mouse input leaves pointer_data empty. Pen and touch need a non-mouse pointer id.
        Web::PointerProperties properties;
        properties.pointer_id = pointer_type == Web::PointerType::Pen ? 1 : 2;
        properties.pointer_type = pointer_type;
        event.pointer_data = Web::PointerInputData { properties };
    }

    // enqueue_input_event assigns the event id and handles thread-safe delivery through the engine's input queue.
    view->enqueue_input_event(std::move(event));
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_key_event(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (!view->accepts_input()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "view is hidden"sv);
        return;
    }
    if (!modifiers_from_bridge_are_valid(command.modifiers)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid modifiers"sv);
        return;
    }

    Web::KeyEvent event {};
    switch (command.key_type) {
    case SOLENE_KEY_EVENT_DOWN:
        event.type = Web::KeyEvent::Type::KeyDown;
        break;
    case SOLENE_KEY_EVENT_UP:
        event.type = Web::KeyEvent::Type::KeyUp;
        break;
    default:
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid key event type"sv);
        return;
    }

    if (!is_defined_key_code(command.key_code) || !is_defined_key_code(command.physical_key)
        || !is_defined_key_code(command.unmodified_key)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid key code"sv);
        return;
    }
    if (command.code_point > 0x10FFFF || (command.code_point >= 0xD800 && command.code_point <= 0xDFFF)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid key code point"sv);
        return;
    }

    event.key = Web::UIEvents::KeyCode::Key_Invalid;
    if (command.key_code != 0)
        event.key = static_cast<Web::UIEvents::KeyCode>(command.key_code);
    else if (command.code_point != 0)
        event.key = Web::UIEvents::code_point_to_key_code(command.code_point);

    event.modifiers = key_modifier_from_bridge(command.modifiers);
    event.code_point = command.code_point;
    event.repeat = command.repeat != 0;
    event.should_insert_text = command.should_insert_text != 0;
    event.physical_key = command.physical_key != 0
        ? static_cast<Web::UIEvents::KeyCode>(command.physical_key)
        : Web::UIEvents::KeyCode::Key_Invalid;
    event.unmodified_key = command.unmodified_key != 0
        ? static_cast<Web::UIEvents::KeyCode>(command.unmodified_key)
        : Web::UIEvents::KeyCode::Key_Invalid;

    // enqueue_input_event numbers the event (Web::set_input_event_id), so the bridge leaves id at 0.
    view->enqueue_input_event(std::move(event));
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_text_input(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (!view->accepts_input()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "view is hidden"sv);
        return;
    }

    auto make_text = [&](Utf16String& out) -> bool {
        auto parsed = utf8_to_utf16(string_view_for(command.text));
        if (!parsed.has_value())
            return false;
        out = parsed.release_value();
        return true;
    };

    switch (command.text_input_type) {
    case SOLENE_TEXT_INPUT_SET_MARKED: {
        Utf16String text;
        if (!make_text(text)) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid UTF-8 text"sv);
            return;
        }
        view->set_marked_text_from_input_method(text);
        break;
    }
    case SOLENE_TEXT_INPUT_COMMIT: {
        if (command.replacement_length < 0) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid replacement length"sv);
            return;
        }
        Utf16String text;
        if (!make_text(text)) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid UTF-8 text"sv);
            return;
        }
        view->commit_text_from_input_method(text, command.replacement_start, command.replacement_length);
        break;
    }
    case SOLENE_TEXT_INPUT_UNMARK:
        view->unmark_text_from_input_method();
        break;
    default:
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "invalid text input type"sv);
        return;
    }

    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_set_focus(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (!view->accepts_input() && command.flag != 0) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "view is hidden"sv);
        return;
    }
    view->set_has_system_focus(command.flag != 0);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

}
