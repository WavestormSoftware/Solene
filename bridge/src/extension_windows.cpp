// What extensions see of the host's windows and tabs, and what they ask it to change.
#include "bridge_internal.h"

#include <AK/JsonArray.h>
#include <AK/JsonObject.h>
#include <AK/JsonValue.h>

#include <algorithm>
#include <limits>
#include <utility>

namespace solene {

namespace {

StringView window_state_name(WebView::WindowState state)
{
    switch (state) {
    case WebView::WindowState::Normal:
        return "normal"sv;
    case WebView::WindowState::Minimized:
        return "minimized"sv;
    case WebView::WindowState::Maximized:
        return "maximized"sv;
    case WebView::WindowState::Fullscreen:
        return "fullscreen"sv;
    }
    return "normal"sv;
}

StringView window_request_kind_name(WebView::WindowRequest::Kind kind)
{
    switch (kind) {
    case WebView::WindowRequest::Kind::MoveTabs:
        return "move"sv;
    case WebView::WindowRequest::Kind::ActivateTab:
        return "activate"sv;
    case WebView::WindowRequest::Kind::SetTabPinned:
        return "pin"sv;
    case WebView::WindowRequest::Kind::OpenWindow:
        return "create"sv;
    case WebView::WindowRequest::Kind::ChangeWindow:
        return "update"sv;
    case WebView::WindowRequest::Kind::RemoveWindow:
        return "close"sv;
    case WebView::WindowRequest::Kind::RemoveTab:
        return "remove"sv;
    }
    return "update"sv;
}

}

BridgeView* BridgeEngine::find_bridge_view_for_internal(u64 internal_id)
{
    for (auto const& [id, candidate] : m_views) {
        (void)id;
        if (candidate->view_id() == internal_id)
            return candidate.get();
    }
    return nullptr;
}

void BridgeEngine::handle(commands::ExtensionWindowReport const& command)
{
    auto parsed = JsonValue::from_string(command.json.bytes_as_string_view());
    if (parsed.is_error() || !parsed.value().is_object()) {
        reply_error(command, Failure::InvalidRequest, "invalid window report"sv);
        return;
    }
    auto const& root = parsed.value().as_object();
    auto window_key = root.get_u64("window_key"sv);
    if (!window_key.has_value() || *window_key == 0) {
        reply_error(command, Failure::InvalidRequest, "missing window key"sv);
        return;
    }

    WebView::WindowReport report;
    report.window_key = *window_key;
    report.is_popup = root.get_bool("is_popup"sv).value_or(false);
    report.is_focused = root.get_bool("focused"sv).value_or(false);
    report.is_closing = root.get_bool("is_closing"sv).value_or(false);
    report.is_private = root.get_bool("is_private"sv).value_or(false);

    if (auto preface = root.get_string("title_preface"sv); preface.has_value())
        report.title_preface = *preface;

    if (auto state = root.get_string("state"sv); state.has_value()) {
        if (*state == "minimized"sv)
            report.state = WebView::WindowState::Minimized;
        else if (*state == "maximized"sv)
            report.state = WebView::WindowState::Maximized;
        else if (*state == "fullscreen"sv)
            report.state = WebView::WindowState::Fullscreen;
        else
            report.state = WebView::WindowState::Normal;
    }

    i64 left = 0, top = 0, width = 0, height = 0;
    if (auto bounds = root.get_object("bounds"sv); bounds.has_value()) {
        left = bounds->get_i64("x"sv).value_or(0);
        top = bounds->get_i64("y"sv).value_or(0);
        width = bounds->get_i64("width"sv).value_or(0);
        height = bounds->get_i64("height"sv).value_or(0);
    }
    auto clamp_i32 = [](i64 value) { return static_cast<int>(std::clamp<i64>(value, -2147483647, 2147483647)); };
    report.bounds = Gfx::IntRect { clamp_i32(left), clamp_i32(top), clamp_i32(width), clamp_i32(height) };

    if (auto array = root.get_array("view_ids"sv); array.has_value()) {
        if (array->values().size() > WebView::WindowReport::max_view_count) {
            reply_error(command, Failure::InvalidRequest, "too many views in report"sv);
            return;
        }
        for (auto const& value : array->values()) {
            if (value.is_null()) {
                report.view_ids.append({});
                continue;
            }
            auto bridge_id = value.get_u64();
            if (!bridge_id.has_value()) {
                reply_error(command, Failure::InvalidRequest, "invalid view id in report"sv);
                return;
            }
            auto* view = find_bridge_view(*bridge_id);
            if (view)
                report.view_ids.append(view->view_id());
            else
                report.view_ids.append({});
        }
    }
    // New tabs open next to the one in front. A popup window holds no other tabs.
    bool is_in_front = report.is_focused && !report.is_popup && !report.is_closing;
    if (is_in_front)
        m_current_tab = 0;
    if (auto current = root.get_u64("current_index"sv); current.has_value()) {
        if (*current > std::numeric_limits<u32>::max()) {
            reply_error(command, Failure::InvalidRequest, "invalid current index"sv);
            return;
        }
        report.current_index = static_cast<u32>(*current);
        if (auto array = root.get_array("view_ids"sv); is_in_front && array.has_value() && *current < array->size())
            m_current_tab = array->at(*current).get_u64().value_or(0);
    }
    if (auto moved = root.get_u64("moved_view_id"sv); moved.has_value()) {
        if (auto* view = find_bridge_view(*moved))
            report.moved_view_id = view->view_id();
    }

    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        reply_ok(command);
        return;
    }
    if (!WebView::ExtensionTabs::window_did_report(report)) {
        reply_error(command, Failure::InvalidRequest, "window report rejected"sv);
        return;
    }
    // Extensions wait for the tabs of the start, in every window that comes back.
    if (!m_reported_windows && !root.get_bool("is_starting"sv).value_or(false)) {
        m_reported_windows = true;
        WebView::ExtensionTabs::ui_did_start();
    }
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionWindowRequestDone const& command)
{
    if (auto it = m_window_requests.find(command.window_request_id); it != m_window_requests.end()) {
        auto answer = std::move(it->second);
        m_window_requests.erase(it);
        Optional<String> error;
        if (!command.error.is_empty())
            error = command.error;
        Optional<u64> window_key;
        if (command.has_window_key)
            window_key = command.window_key;
        answer(move(error), window_key);
    }
    reply_ok(command);
}

void BridgeEngine::fail_extension_window_requests()
{
    for (auto& [id, answer] : std::exchange(m_window_requests, {}))
        answer("The browser is closing"_string, {});
}

void BridgeEngine::report_tab_successor(u64 tab_id, Optional<u64> successor_id)
{
    auto* view = find_bridge_view_for_internal(tab_id);
    if (!view || m_tearing_down)
        return;
    JsonObject root;
    root.set("id"sv, 0);
    root.set("kind"sv, "successor"sv);
    root.set("tab"sv, view->bridge_id());
    if (auto* successor = successor_id.has_value() ? find_bridge_view_for_internal(*successor_id) : nullptr)
        root.set("next"sv, successor->bridge_id());
    emit(events::ExtensionWindowRequest { .request_id = 0, .json = root.serialized() });
}

void BridgeEngine::handle_extension_window_request_from_engine(WebView::WindowRequest const& request, WebView::ExtensionTabs::WindowRequestCallback answer)
{
    if (m_tearing_down) {
        answer("The browser is closing"_string, {});
        return;
    }
    auto id = m_next_window_request_id++;
    m_window_requests.emplace(id, std::move(answer));
    auto bridge_id_for = [&](u64 internal_id) -> u64 {
        auto* view = find_bridge_view_for_internal(internal_id);
        return view ? view->bridge_id() : 0;
    };

    JsonObject root;
    root.set("id"sv, id);
    root.set("kind"sv, window_request_kind_name(request.kind));
    JsonArray moves;
    for (auto const& tab_move : request.moves) {
        JsonObject step;
        step.set("tab"sv, bridge_id_for(tab_move.view_id));
        step.set("window"sv, tab_move.window_key);
        step.set("index"sv, tab_move.index);
        moves.must_append(move(step));
    }
    root.set("moves"sv, move(moves));
    if (request.view_id.has_value())
        root.set("tab"sv, bridge_id_for(*request.view_id));
    root.set("window"sv, request.window_key);
    root.set("pinned"sv, request.pinned);
    JsonArray urls;
    for (auto const& url : request.urls)
        urls.must_append(url.serialize());
    root.set("urls"sv, move(urls));
    if (request.focused.has_value())
        root.set("focused"sv, *request.focused);
    if (request.state.has_value())
        root.set("state"sv, window_state_name(*request.state));
    root.set("popup"sv, request.is_popup);
    root.set("private"sv, request.is_private);
    if (request.left.has_value())
        root.set("left"sv, *request.left);
    if (request.top.has_value())
        root.set("top"sv, *request.top);
    if (request.width.has_value())
        root.set("width"sv, *request.width);
    if (request.height.has_value())
        root.set("height"sv, *request.height);
    root.set("drawAttention"sv, request.draw_attention);
    if (request.title_preface.has_value())
        root.set("titlePreface"sv, *request.title_preface);
    if (!request.extension_name.is_empty())
        root.set("extension"sv, request.extension_name);

    emit(events::ExtensionWindowRequest { .request_id = id, .json = root.serialized() });
}

}
