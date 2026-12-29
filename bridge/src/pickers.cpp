// The menus and pickers a page asks the host to show, and links that belong to another app.

#include "bridge_internal.h"
#include "wire.h"

namespace solene {

namespace {

Optional<protocol::DateInputKind> date_kind_of(Utf16String const& input_type)
{
    using protocol::DateInputKind;
    auto type = input_type.to_well_formed_utf8();
    if (type == "date"sv)
        return DateInputKind::Date;
    if (type == "time"sv)
        return DateInputKind::Time;
    if (type == "datetime-local"sv)
        return DateInputKind::DateTime;
    if (type == "month"sv)
        return DateInputKind::Month;
    if (type == "week"sv)
        return DateInputKind::Week;
    return {};
}

void append_option(Vector<protocol::SelectItem>& items, Web::HTML::SelectItemOption const& option, String const& group)
{
    // The host refuses longer lists, and the page would wait for an answer forever.
    if (items.size() == wire::max_list_length)
        return;
    items.append({
        .id = option.id,
        .label = option.label.to_well_formed_utf8(),
        .group = group,
        .selected = option.selected,
        .disabled = option.disabled,
    });
}

}

void BridgeView::install_picker_callbacks()
{
    on_request_select_dropdown = [this](u64 request_id, Gfx::IntRect rect, float, Vector<Web::HTML::SelectItem> const& items) {
        // Suggestions for a text field update while the user types. The host has only a menu that takes the focus.
        bool is_suggestion_list = !items.is_empty() && items.first().has<Web::HTML::DataListSuggestion>();
        if (!should_emit() || is_suggestion_list) {
            select_dropdown_closed(request_id, {});
            return;
        }
        m_select_request = request_id;
        protocol::SelectRequest request {
            .view_id = m_bridge_id,
            .x = static_cast<float>(rect.x() / m_device_pixel_ratio),
            .y = static_cast<float>((rect.y() + rect.height()) / m_device_pixel_ratio),
            .min_width = static_cast<float>(rect.width() / m_device_pixel_ratio),
        };
        for (auto const& item : items) {
            item.visit(
                [&](Web::HTML::SelectItemOption const& option) { append_option(request.items, option, {}); },
                [&](Web::HTML::SelectItemOptionGroup const& group) {
                    auto label = group.label.to_well_formed_utf8();
                    for (auto const& option : group.items)
                        append_option(request.items, option, label);
                },
                [](auto const&) {});
        }
        m_engine.emit(events::SelectRequested { move(request) });
    };
    on_close_select_dropdown = [this] {
        if (m_select_request.has_value()) {
            m_select_request.clear();
            report_picker_closed();
        }
    };
    on_request_color_picker = [this](Color current) {
        if (!should_emit()) {
            color_picker_update({}, Web::HTML::ColorPickerUpdateState::Closed);
            return;
        }
        m_color_picker_open = true;
        m_engine.emit(events::ColorRequested { .view_id = m_bridge_id, .color = current.value() & 0xffffff });
    };
    on_request_date_picker = [this](Utf16String const& type, Utf16String const& value, Utf16String const& minimum, Utf16String const& maximum) {
        auto kind = date_kind_of(type);
        if (!should_emit() || !kind.has_value()) {
            date_picker_closed({});
            return;
        }
        m_date_picker_open = true;
        m_engine.emit(events::DateRequested { {
            .view_id = m_bridge_id,
            .kind = *kind,
            .value = value.to_well_formed_utf8(),
            .min = minimum.to_well_formed_utf8(),
            .max = maximum.to_well_formed_utf8(),
        } });
    };
    on_request_external_url_confirmation = [this](URL::URL const& url, URL::Origin const&, WebView::ExternalURLHandler const&, Function<void(bool)> on_complete) {
        // The host asks the user and opens it; for the engine the request ends here.
        if (should_emit())
            m_engine.emit(events::ExternalLinkRequested { .view_id = m_bridge_id, .url = url.serialize() });
        on_complete(false);
    };
}

void BridgeView::detach_picker_callbacks()
{
    on_request_select_dropdown = nullptr;
    on_close_select_dropdown = nullptr;
    on_request_color_picker = nullptr;
    on_request_date_picker = nullptr;
    on_request_external_url_confirmation = nullptr;
}

void BridgeView::report_picker_closed()
{
    if (should_emit())
        m_engine.emit(events::PickerClosed { .view_id = m_bridge_id });
}

// The page that asked is gone. Its process may be too, so nothing is sent to it.
void BridgeView::forget_pickers()
{
    bool was_open = m_select_request.has_value() || m_color_picker_open || m_date_picker_open;
    m_select_request.clear();
    m_color_picker_open = false;
    m_date_picker_open = false;
    if (was_open)
        report_picker_closed();
}

bool BridgeView::answer_select(Optional<u32> item_id)
{
    if (!m_select_request.has_value())
        return false;
    select_dropdown_closed(*std::exchange(m_select_request, {}), item_id);
    return true;
}

bool BridgeView::answer_color(Optional<Color> color, bool done)
{
    if (!m_color_picker_open)
        return false;
    m_color_picker_open = !done;
    color_picker_update(color, done ? Web::HTML::ColorPickerUpdateState::Closed : Web::HTML::ColorPickerUpdateState::Update);
    return true;
}

bool BridgeView::answer_date(Optional<Utf16String> value)
{
    if (!std::exchange(m_date_picker_open, false))
        return false;
    date_picker_closed(move(value));
    return true;
}

void BridgeEngine::handle(commands::AnswerSelect const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (view->answer_select(command.id))
        reply_ok(command);
    else
        reply_error(command, Failure::InvalidRequest, "no select is open"sv);
}

void BridgeEngine::handle(commands::AnswerColor const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (command.color.value_or(0) > 0xffffff) {
        reply_error(command, Failure::InvalidRequest, "invalid color"sv);
        return;
    }
    auto color = command.color.map([](u32 rgb) { return Color(rgb >> 16, (rgb >> 8) & 0xff, rgb & 0xff); });
    if (view->answer_color(color, command.done))
        reply_ok(command);
    else
        reply_error(command, Failure::InvalidRequest, "no color picker is open"sv);
}

void BridgeEngine::handle(commands::AnswerDate const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto value = command.value.map([](String const& text) { return Utf16String::from_utf8(text); });
    if (view->answer_date(move(value)))
        reply_ok(command);
    else
        reply_error(command, Failure::InvalidRequest, "no date picker is open"sv);
}

void BridgeEngine::report_external_link(URL::URL const& url)
{
    if (auto* view = find_bridge_view(m_last_used_view); view && view->should_emit())
        emit(events::ExternalLinkRequested { .view_id = view->bridge_id(), .url = url.serialize() });
}

}
