// WebExtensions host integration: installed/action state, prompts, popup and
// sidebar views, shortcuts and UI window reports.
#include "bridge_internal.h"

#include <AK/Array.h>
#include <AK/Base64.h>
#include <AK/JsonArray.h>
#include <AK/JsonObject.h>
#include <AK/JsonValue.h>
#include <LibGfx/Bitmap.h>
#include <LibURL/Parser.h>
#include <LibWebView/ExtensionActions.h>
#include <LibWebView/ExtensionRegistry.h>
#include <LibWebView/ExtensionTabs.h>
#include <LibWebView/Settings.h>

#include <algorithm>
#include <cmath>
#include <limits>

namespace solene {

namespace {

JsonValue color_value(Optional<Array<u8, 4>> const& color)
{
    if (!color.has_value())
        return JsonValue {};
    JsonArray array;
    for (auto component : *color)
        array.must_append(component);
    return JsonValue { move(array) };
}

void put_groups(JsonObject& root, StringView key, Vector<WebView::ExtensionPermissionGroup> const& groups)
{
    JsonArray array;
    for (auto const& group : groups) {
        JsonObject object;
        object.set("heading"sv, group.heading);
        JsonArray lines;
        for (auto const& line : group.lines)
            lines.must_append(line);
        object.set("lines"sv, move(lines));
        array.must_append(move(object));
    }
    root.set(key, move(array));
}

void put_rgba_icon(JsonObject& object, u64 serial, u32 width, u32 height, ReadonlyBytes rgba)
{
    constexpr u32 max_dim = 64;
    if (serial == 0 || width == 0 || height == 0)
        return;
    size_t expected = static_cast<size_t>(width) * static_cast<size_t>(height) * 4;
    if (rgba.size() != expected)
        return;
    if (width <= max_dim && height <= max_dim) {
        auto encoded = encode_base64(rgba);
        if (encoded.is_error())
            return;
        object.set("has_icon"sv, true);
        object.set("icon_serial"sv, serial);
        object.set("icon_width"sv, width);
        object.set("icon_height"sv, height);
        object.set("icon_rgba_b64"sv, encoded.release_value());
        return;
    }
    double scale = std::min(static_cast<double>(max_dim) / width, static_cast<double>(max_dim) / height);
    u32 out_w = std::max<u32>(1, static_cast<u32>(std::lround(width * scale)));
    u32 out_h = std::max<u32>(1, static_cast<u32>(std::lround(height * scale)));
    Vector<u8> scaled;
    scaled.resize(static_cast<size_t>(out_w) * out_h * 4);
    for (u32 y = 0; y < out_h; ++y) {
        u32 sy = std::min(height - 1, static_cast<u32>((static_cast<u64>(y) * height) / out_h));
        for (u32 x = 0; x < out_w; ++x) {
            u32 sx = std::min(width - 1, static_cast<u32>((static_cast<u64>(x) * width) / out_w));
            size_t src = (static_cast<size_t>(sy) * width + sx) * 4;
            size_t dst = (static_cast<size_t>(y) * out_w + x) * 4;
            scaled[dst] = rgba[src];
            scaled[dst + 1] = rgba[src + 1];
            scaled[dst + 2] = rgba[src + 2];
            scaled[dst + 3] = rgba[src + 3];
        }
    }
    auto encoded = encode_base64(scaled.span());
    if (encoded.is_error())
        return;
    object.set("has_icon"sv, true);
    object.set("icon_serial"sv, serial);
    object.set("icon_width"sv, out_w);
    object.set("icon_height"sv, out_h);
    object.set("icon_rgba_b64"sv, encoded.release_value());
}

void put_bitmap_icon(JsonObject& object, u64 serial, Gfx::Bitmap const& bitmap)
{
    int w = bitmap.width();
    int h = bitmap.height();
    if (serial == 0 || w <= 0 || h <= 0 || w > 1024 || h > 1024)
        return;
    constexpr u32 max_dim = 64;
    u32 out_w = static_cast<u32>(w);
    u32 out_h = static_cast<u32>(h);
    if (out_w > max_dim || out_h > max_dim) {
        double scale = std::min(static_cast<double>(max_dim) / w, static_cast<double>(max_dim) / h);
        out_w = std::max<u32>(1, static_cast<u32>(std::lround(w * scale)));
        out_h = std::max<u32>(1, static_cast<u32>(std::lround(h * scale)));
    }
    Vector<u8> rgba;
    rgba.resize(static_cast<size_t>(out_w) * out_h * 4);
    for (u32 y = 0; y < out_h; ++y) {
        int sy = std::min(h - 1, static_cast<int>((static_cast<u64>(y) * h) / out_h));
        for (u32 x = 0; x < out_w; ++x) {
            int sx = std::min(w - 1, static_cast<int>((static_cast<u64>(x) * w) / out_w));
            auto color = bitmap.get_pixel(sx, sy);
            size_t dst = (static_cast<size_t>(y) * out_w + x) * 4;
            rgba[dst] = color.red();
            rgba[dst + 1] = color.green();
            rgba[dst + 2] = color.blue();
            rgba[dst + 3] = color.alpha();
        }
    }
    auto encoded = encode_base64(rgba.span());
    if (encoded.is_error())
        return;
    object.set("has_icon"sv, true);
    object.set("icon_serial"sv, serial);
    object.set("icon_width"sv, out_w);
    object.set("icon_height"sv, out_h);
    object.set("icon_rgba_b64"sv, encoded.release_value());
}

void put_action_state(JsonObject& object, WebView::ExtensionActionState const& state,
    WebView::Extension const* extension, bool sidebar, WebView::ExtensionToolbarIcons* icons)
{
    object.set("title"sv, state.title);
    object.set("badge_text"sv, state.badge_text);
    object.set("badge_background_color"sv, color_value(state.badge_background_color));
    object.set("badge_text_color"sv, color_value(state.badge_text_color));
    object.set("enabled"sv, state.enabled);
    object.set("opens_sidebar"sv, state.opens_sidebar);
    object.set("has_popup"sv, state.popup_url_path.has_value());
    object.set("popup_is_set"sv, state.popup_is_set);
    object.set("has_icon"sv, false);
    if (state.icon_serial != 0 && state.icon_width > 0 && state.icon_height > 0 && !state.icon_rgba.is_empty()) {
        put_rgba_icon(object, state.icon_serial, state.icon_width, state.icon_height, state.icon_rgba.bytes());
    } else if (extension && icons) {
        if (auto icon = icons->icon_of(*extension, sidebar); icon.has_value() && icon->is_valid() && icon->bitmap()) {
            u64 serial = extension->load_serial();
            if (serial == 0)
                serial = 1;
            put_bitmap_icon(object, serial, *icon->bitmap());
        }
    }
}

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
    }
    return "update"sv;
}

class BridgeExtensionPopup final : public WebView::ExtensionPopup {
public:
    BridgeExtensionPopup(BridgeEngine& engine, solene_view_id bridge_view_id, solene_view_id owner_internal_view_id,
        BridgeView& view, String extension_id)
        : ExtensionPopup(owner_internal_view_id, move(extension_id))
        , m_engine(engine)
        , m_bridge_view_id(bridge_view_id)
        , m_view(view)
    {
        attach_to_view();
    }

    virtual ~BridgeExtensionPopup() override
    {
        m_engine.extension_popup_closed(m_bridge_view_id);
    }

    virtual WebView::ViewImplementation& view() override { return m_view; }

private:
    virtual void did_resize(Gfx::IntSize size) override
    {
        auto scale = m_view.device_scale();
        auto width = static_cast<int>(std::lround(static_cast<double>(size.width()) * scale));
        auto height = static_cast<int>(std::lround(static_cast<double>(size.height()) * scale));
        if (width > 0 && height > 0)
            m_view.resize(Web::DevicePixelSize { width, height }, scale);
        m_engine.extension_popup_changed(m_bridge_view_id);
    }

    virtual void did_become_ready_to_show() override
    {
        m_engine.extension_popup_shown(m_bridge_view_id);
    }

    BridgeEngine& m_engine;
    solene_view_id m_bridge_view_id { 0 };
    BridgeView& m_view;
};

class BridgeExtensionSidebar final : public WebView::ExtensionSidebar {
public:
    BridgeExtensionSidebar(BridgeEngine& engine, solene_view_id bridge_view_id, String extension_id, BridgeView& view)
        : ExtensionSidebar(move(extension_id))
        , m_engine(engine)
        , m_bridge_view_id(bridge_view_id)
        , m_view(view)
    {
    }

    virtual ~BridgeExtensionSidebar() override
    {
        m_engine.extension_sidebar_closed(m_bridge_view_id);
    }

    virtual WebView::ViewImplementation& view() override { return m_view; }

private:
    virtual void set_view_visible(bool visible) override
    {
        m_view.set_system_visibility_state(visible ? Web::HTML::VisibilityState::Visible : Web::HTML::VisibilityState::Hidden);
        m_engine.extension_sidebar_changed(m_bridge_view_id);
    }

    BridgeEngine& m_engine;
    solene_view_id m_bridge_view_id { 0 };
    BridgeView& m_view;
};


}

void BridgeView::mark_as_extension_popup(WebView::ViewImplementation& owner_view)
{
    m_is_extension_popup = true;
    set_owner_view(owner_view);
}

void BridgeView::mark_as_extension_sidebar(u64 window_id)
{
    m_extension_sidebar_window = window_id;
}

BridgeView* BridgeEngine::find_bridge_view(solene_view_id view_id)
{
    auto it = m_views.find(view_id);
    return it == m_views.end() ? nullptr : it->second.get();
}

BridgeView* BridgeEngine::find_bridge_view_by_impl(WebView::ViewImplementation const& view)
{
    for (auto const& [id, candidate] : m_views) {
        (void)id;
        if (candidate.get() == &view)
            return candidate.get();
    }
    return nullptr;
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

void BridgeEngine::initialize_extensions()
{
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry())
        return;
    m_extensions_initialized = true;
    auto lifetime = std::weak_ptr<char> { m_lifetime_token };
    m_extension_toolbar_icons = make<WebView::ExtensionToolbarIcons>([this, lifetime] {
        auto token = lifetime.lock();
        if (!token || m_tearing_down)
            return;
        extensions_did_change(1);
    });
    WebView::ExtensionTabs::set_ui_window_request_handler([this](WebView::WindowRequest const& request) {
        handle_extension_window_request_from_engine(request);
    });
    extensions_did_change(0);
}

void BridgeEngine::shutdown_extensions()
{
    if (!m_extensions_initialized) {
        m_extension_popups.clear();
        m_popup_by_owner.clear();
        m_extension_sidebars.clear();
        return;
    }
    m_extensions_initialized = false;
    m_extension_toolbar_icons = nullptr;
    if (WebView::Application::is_initialized()) {
        WebView::ExtensionTabs::set_ui_window_request_handler({});
        if (WebView::Application::has_extension_registry()) {
            WebView::Application::the().close_all_extension_popups();
            WebView::Application::the().close_all_extension_sidebars();
        }
    }
    m_extension_popups.clear();
    m_popup_by_owner.clear();
    m_extension_sidebars.clear();
    m_reserved_browser_shortcuts.clear();
}

void BridgeEngine::extensions_did_change(uint32_t change)
{
    if (m_tearing_down)
        return;
    solene_event event {};
    event.type = SOLENE_EVENT_EXTENSIONS_CHANGED;
    event.u.extensions_changed.change = change;
    event.u.extensions_changed.reserved = 0;
    emit(event);
}

void BridgeEngine::extension_popup_changed(solene_view_id view_id)
{
    if (m_extension_popups.contains(view_id))
        extensions_did_change(2);
}

void BridgeEngine::extension_popup_shown(solene_view_id view_id)
{
    auto it = m_extension_popups.find(view_id);
    if (it == m_extension_popups.end())
        return;
    it->second.shown = true;
    extensions_did_change(2);
}

void BridgeEngine::extension_popup_closed(solene_view_id view_id)
{
    auto it = m_extension_popups.find(view_id);
    if (it == m_extension_popups.end())
        return;
    auto owner = it->second.owner_bridge_view_id;
    m_popup_by_owner.erase(owner);
    m_extension_popups.erase(it);
    if (view_id != m_destroying_aux_view && m_views.contains(view_id))
        destroy_view(view_id, false, false);
    extensions_did_change(2);
}

void BridgeEngine::extension_sidebar_changed(solene_view_id view_id)
{
    if (m_extension_sidebars.contains(view_id))
        extensions_did_change(3);
}

void BridgeEngine::extension_sidebar_closed(solene_view_id view_id)
{
    auto it = m_extension_sidebars.find(view_id);
    if (it == m_extension_sidebars.end())
        return;
    m_extension_sidebars.erase(it);
    if (view_id != m_destroying_aux_view && m_views.contains(view_id))
        destroy_view(view_id, false, false);
    extensions_did_change(3);
}

OwnPtr<WebView::ExtensionPopup> BridgeEngine::create_extension_popup(WebView::ViewImplementation& owner_view, String extension_id)
{
    auto* owner = find_bridge_view_by_impl(owner_view);
    if (!owner)
        return {};

    auto bridge_id = m_next_view_id++;
    auto scale = owner->device_scale();
    auto minimum = WebView::ExtensionPopup::minimum_size;
    auto width = std::max(1, static_cast<int>(std::lround(static_cast<double>(minimum.width()) * scale)));
    auto height = std::max(1, static_cast<int>(std::lround(static_cast<double>(minimum.height()) * scale)));
    auto view = std::make_unique<BridgeView>(*this, bridge_id, Web::DevicePixelSize { width, height }, scale,
        owner->is_private(), m_theme, false, owner->bridge_id());
    view->set_waiting_for_initial_about_blank(false);
    view->mark_as_extension_popup(owner_view);
    if (auto result = view->initialize(Web::HTML::VisibilityState::Visible); result.is_error()) {
        warnln("solene-bridge: failed to create extension popup view: {}", result.error());
        return {};
    }
    auto* view_ptr = view.get();
    m_views.emplace(bridge_id, std::move(view));
    auto popup = make<BridgeExtensionPopup>(*this, bridge_id, owner->view_id(), *view_ptr, move(extension_id));
    auto* popup_ptr = popup.ptr();
    m_extension_popups.emplace(bridge_id, ExtensionPopupRecord { bridge_id, owner->bridge_id(), popup_ptr, false });
    m_popup_by_owner[owner->bridge_id()] = bridge_id;
    view_ptr->begin_event_reporting();
    extensions_did_change(2);
    return popup;
}

OwnPtr<WebView::ExtensionSidebar> BridgeEngine::create_extension_sidebar(WebView::ViewImplementation& owner_view, u64 window_id, String extension_id)
{
    auto* owner = find_bridge_view_by_impl(owner_view);
    if (!owner)
        return {};

    auto bridge_id = m_next_view_id++;
    auto scale = owner->device_scale();
    auto width = std::max(1, static_cast<int>(std::lround(360.0 * scale)));
    auto height = std::max(1, static_cast<int>(std::lround(600.0 * scale)));
    auto view = std::make_unique<BridgeView>(*this, bridge_id, Web::DevicePixelSize { width, height }, scale,
        owner->is_private(), m_theme, false, owner->bridge_id());
    view->set_waiting_for_initial_about_blank(false);
    view->mark_as_extension_sidebar(window_id);
    if (auto result = view->initialize(Web::HTML::VisibilityState::Visible); result.is_error()) {
        warnln("solene-bridge: failed to create extension sidebar view: {}", result.error());
        return {};
    }
    auto* view_ptr = view.get();
    m_views.emplace(bridge_id, std::move(view));
    auto sidebar = make<BridgeExtensionSidebar>(*this, bridge_id, move(extension_id), *view_ptr);
    auto* sidebar_ptr = sidebar.ptr();
    m_extension_sidebars.emplace(bridge_id, ExtensionSidebarRecord { bridge_id, owner->bridge_id(), window_id, sidebar_ptr });
    view_ptr->begin_event_reporting();
    auto internal_view_id = view_ptr->view_id();
    auto lifetime = std::weak_ptr<char> { m_lifetime_token };
    Core::deferred_invoke([this, lifetime, internal_view_id, bridge_id] {
        auto token = lifetime.lock();
        if (!token || m_tearing_down || !m_extension_sidebars.contains(bridge_id))
            return;
        if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry())
            WebView::Application::the().extension_sidebar_opened(internal_view_id);
        extensions_did_change(3);
    });
    extensions_did_change(3);
    return sidebar;
}

Vector<String> BridgeEngine::browser_shortcuts() const
{
    return m_reserved_browser_shortcuts;
}

void BridgeEngine::handle_extensions_list(Command const& command)
{
    JsonObject root;
    root.set("allow_unsigned"sv, false);
    root.set("active_view"sv, command.view_id);
    JsonArray extensions;
    JsonArray toolbar;
    JsonArray sidebars;
    JsonArray shortcuts;

    if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry()) {
        auto& app = WebView::Application::the();
        auto& registry = app.extension_registry();
        auto bridge_view = command.view_id != 0 ? find_bridge_view(command.view_id) : nullptr;
        Optional<u64> tab_id;
        if (bridge_view)
            tab_id = bridge_view->view_id();
        bool view_is_private = m_private_profile || (bridge_view && bridge_view->is_private() == WebView::IsPrivate::Yes);
        auto may_run_in_view = [&](StringView extension_id) {
            auto extension = registry.find_by_id(extension_id);
            return extension && extension->may_run_in(view_is_private ? WebView::IsPrivate::Yes : WebView::IsPrivate::No);
        };
        root.set("allow_unsigned"sv, WebView::Application::settings().config_variable_as_bool(WebView::ConfigVariableID::AllowUnsignedExtensions));

        Vector<u64> live_load_serials;
        for (auto const& installed : registry.installed()) {
            auto id = installed.id.bytes_as_string_view();
            auto extension = registry.find_by_id(id);
            bool loaded = extension && extension->is_loaded();
            if (loaded && extension->load_serial() != 0)
                live_load_serials.append(extension->load_serial());
            bool pinned = registry.is_pinned_to_toolbar(id);

            JsonObject object;
            object.set("id"sv, installed.id);
            object.set("name"sv, installed.name);
            object.set("version"sv, installed.version);
            object.set("enabled"sv, installed.enabled);
            object.set("loaded"sv, loaded);
            object.set("can_review"sv, installed.can_review);
            object.set("blocked"sv, installed.is_blocked);
            object.set("is_update_pending"sv, installed.is_update_pending);
            object.set("removed"sv, installed.removed);
            object.set("removal_pending"sv, installed.is_removal_pending);
            object.set("private_allowed"sv, installed.private_browsing_allowed);
            object.set("private_refused"sv, installed.private_browsing_refused);
            object.set("load_error"sv, installed.load_error.has_value() ? JsonValue { *installed.load_error } : JsonValue {});
            object.set("pinned"sv, pinned);
            object.set("has_options"sv, extension && extension->options_url().has_value());
            if (extension && extension->options_url().has_value()) {
                auto options_bytes = extension->options_url()->serialize().to_byte_string();
                object.set("options_url"sv, String::from_utf8_without_validation(options_bytes.bytes()));
            }
            if (extension && m_extension_toolbar_icons) {
                bool sidebar_icon = !extension->has_browser_action();
                if (auto icon = m_extension_toolbar_icons->icon_of(*extension, sidebar_icon);
                    icon.has_value() && icon->is_valid() && icon->bitmap()) {
                    u64 serial = extension->load_serial();
                    if (serial == 0)
                        serial = 1;
                    put_bitmap_icon(object, serial, *icon->bitmap());
                }
            }
            object.set("has_sidebar"sv, extension && extension->has_sidebar());
            object.set("opens_sidebar"sv, extension && extension->opens_sidebar_on_click());
            object.set("has_sidebar_action"sv, extension && extension->has_sidebar_action());
            object.set("has_side_panel"sv, extension && extension->has_side_panel_permission());

            JsonArray permissions;
            if (auto result = registry.installed_permissions(id); !result.is_error()) {
                for (auto const& group : result.value()) {
                    JsonObject permission;
                    permission.set("heading"sv, group.heading);
                    JsonArray lines;
                    for (auto const& line : group.lines)
                        lines.must_append(line);
                    permission.set("lines"sv, move(lines));
                    permissions.must_append(move(permission));
                }
            }
            object.set("permissions"sv, move(permissions));

            Optional<WebView::ExtensionActionState> action_state;
            bool sidebar_action = false;
            if (extension && may_run_in_view(id)) {
                sidebar_action = !extension->has_browser_action();
                action_state = extension->toolbar_state(tab_id, sidebar_action);
            }
            if (action_state.has_value()) {
                JsonObject action;
                put_action_state(action, *action_state, extension.ptr(), sidebar_action, m_extension_toolbar_icons.ptr());
                object.set("action"sv, move(action));

                if (pinned) {
                    JsonObject item;
                    item.set("extension_id"sv, installed.id);
                    item.set("name"sv, installed.name);
                    put_action_state(item, *action_state, extension.ptr(), sidebar_action, m_extension_toolbar_icons.ptr());
                    item.set("pinned"sv, true);
                    toolbar.must_append(move(item));
                }
            }
            extensions.must_append(move(object));
        }
        if (m_extension_toolbar_icons)
            m_extension_toolbar_icons->keep_only(live_load_serials);

        auto shortcuts_settings = registry.shortcuts();
        auto append_shortcut = [&](String const& chord) {
            auto target = registry.command_target(chord.bytes_as_string_view());
            if (!target.has_value() || !may_run_in_view(target->extension_id.bytes_as_string_view()))
                return;
            JsonObject item;
            item.set("shortcut"sv, chord);
            item.set("extension_id"sv, target->extension_id);
            item.set("command"sv, target->name);
            shortcuts.must_append(move(item));
        };
        for (auto const& chord : shortcuts_settings.normal)
            append_shortcut(chord);
        for (auto const& chord : shortcuts_settings.private_windows)
            append_shortcut(chord);

        for (auto const& [view_id, record] : m_extension_sidebars) {
            (void)view_id;
            if (!record.sidebar)
                continue;
            auto& sidebar = *record.sidebar;
            JsonObject item;
            item.set("view_id"sv, record.view_id);
            item.set("owner_view_id"sv, record.owner_bridge_view_id);
            item.set("extension_id"sv, sidebar.extension_id());
            item.set("window_id"sv, record.window_id);
            item.set("tab_id"sv, sidebar.tab_id.has_value() ? JsonValue { *sidebar.tab_id } : JsonValue {});
            item.set("visible"sv, sidebar.visible());
            item.set("presented"sv, sidebar.presented);
            item.set("follows_active_tab"sv, sidebar.follows_active_tab);
            auto url_bytes = sidebar.url().serialize().to_byte_string();
            item.set("url"sv, String::from_utf8_without_validation(url_bytes.bytes()));
            sidebars.must_append(move(item));
        }
    }

    Optional<JsonObject> popup_object;
    if (command.view_id != 0) {
        auto owner_it = m_popup_by_owner.find(command.view_id);
        if (owner_it != m_popup_by_owner.end()) {
            auto record_it = m_extension_popups.find(owner_it->second);
            if (record_it != m_extension_popups.end() && record_it->second.popup) {
                auto& record = record_it->second;
                auto& popup = *record.popup;
                JsonObject item;
                item.set("view_id"sv, record.view_id);
                item.set("owner_view_id"sv, record.owner_bridge_view_id);
                item.set("extension_id"sv, popup.extension_id());
                item.set("width"sv, popup.size().width());
                item.set("height"sv, popup.size().height());
                item.set("shown"sv, record.shown);
                if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry()) {
                    if (auto extension = WebView::Application::the().extension_registry().find_by_id(popup.extension_id().bytes_as_string_view()))
                        item.set("title"sv, extension->name());
                }
                if (popup.view().has_traversable()) {
                    auto url_bytes = popup.view().url().serialize().to_byte_string();
                    item.set("url"sv, String::from_utf8_without_validation(url_bytes.bytes()));
                }
                popup_object = move(item);
            }
        }
    }

    Optional<JsonObject> active_sidebar;
    for (auto const& value : sidebars.values()) {
        if (value.is_object() && value.as_object().get_bool("visible"sv).value_or(false)) {
            active_sidebar = value.as_object();
            break;
        }
    }

    root.set("extensions"sv, move(extensions));
    root.set("toolbar"sv, move(toolbar));
    root.set("shortcuts"sv, move(shortcuts));
    root.set("sidebars"sv, move(sidebars));
    root.set("popup"sv, popup_object.has_value() ? JsonValue { move(*popup_object) } : JsonValue {});
    root.set("sidebar"sv, active_sidebar.has_value() ? JsonValue { move(*active_sidebar) } : JsonValue {});

    auto json_bytes = root.serialized().to_byte_string();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    solene_event event {};
    event.type = SOLENE_EVENT_EXTENSIONS_STATE;
    event.u.extensions_state.request_id = command.request_id;
    event.u.extensions_state.json = to_c_str(json_bytes.view());
    emit(event);
}

void BridgeEngine::handle_extension_install(Command const& command)
{
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "extensions unavailable"sv);
        return;
    }
    auto source = StringView { command.text.data(), command.text.size() };
    auto prompt = WebView::Application::the().extension_registry().begin_install(source, false);
    if (prompt.is_error()) {
        auto const& error = prompt.error();
        auto text = error.message;
        if (!error.detail.is_empty() && error.detail != error.message) {
            if (auto combined = String::formatted("{} {}", error.message, error.detail); !combined.is_error())
                text = combined.release_value();
        }
        handle_show_extension_notice("Couldn’t install extension"_string, text);
        emit_reply(command.request_id, SOLENE_STATUS_OK);
        return;
    }
    handle_show_extension_install_prompt(prompt.value());
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_answer_extension_install(Command const& command)
{
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "extensions unavailable"sv);
        return;
    }
    WebView::Application::the().answer_extension_install(command.prompt_id, command.flag != 0);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_answer_extension_permission(Command const& command)
{
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "extensions unavailable"sv);
        return;
    }
    WebView::Application::the().answer_extension_permission_prompt(command.prompt_id, command.flag != 0);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_set_enabled(Command const& command)
{
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "extensions unavailable"sv);
        return;
    }
    auto id = StringView { command.text.data(), command.text.size() };
    WebView::Application::the().set_installed_extension_enabled(id, command.flag != 0);
    extensions_did_change(0);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_remove(Command const& command)
{
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "extensions unavailable"sv);
        return;
    }
    auto id = StringView { command.text.data(), command.text.size() };
    WebView::Application::the().remove_installed_extension(id);
    extensions_did_change(0);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_set_private_allowed(Command const& command)
{
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "extensions unavailable"sv);
        return;
    }
    auto id = StringView { command.text.data(), command.text.size() };
    auto result = WebView::Application::the().set_installed_extension_private_browsing_allowed(id, command.flag != 0);
    if (result.is_error()) {
        auto error = result.error().to_byte_string();
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, error.view());
        return;
    }
    extensions_did_change(0);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_set_pinned(Command const& command)
{
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "extensions unavailable"sv);
        return;
    }
    auto id = StringView { command.text.data(), command.text.size() };
    auto result = WebView::Application::the().extension_registry().set_pinned_to_toolbar(id, command.flag != 0);
    if (result.is_error()) {
        auto error = result.error().to_byte_string();
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, error.view());
        return;
    }
    extensions_did_change(0);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_set_allow_unsigned(Command const& command)
{
    if (!WebView::Application::is_initialized()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, 0, 0, "extensions unavailable"sv);
        return;
    }
    WebView::Application::settings().set_config_variable(
        WebView::ConfigVariableID::AllowUnsignedExtensions, JsonValue { command.flag != 0 });
    extensions_did_change(0);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_click_action(Command const& command)
{
    auto* view = find_bridge_view(command.view_id);
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, "extensions unavailable"sv);
        return;
    }
    auto result = WebView::ExtensionActions::click(*view, StringView { command.text.data(), command.text.size() });
    if (result.is_error()) {
        auto error = result.error().to_byte_string();
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, error.view());
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    extensions_did_change(0);
}

void BridgeEngine::handle_extension_open_options(Command const& command)
{
    auto* opener = find_bridge_view(command.view_id);
    if (!opener) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, "extensions unavailable"sv);
        return;
    }
    auto& registry = WebView::Application::the().extension_registry();
    auto extension = registry.find_by_id(StringView { command.text.data(), command.text.size() });
    if (!extension || !extension->is_loaded()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, "No loaded extension has this ID"sv);
        return;
    }
    auto options_url = extension->options_url();
    if (!options_url.has_value()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, "The extension has no options page"sv);
        return;
    }
    if (!extension->may_run_in(opener->is_private())) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, "The extension does not run in private browsing"sv);
        return;
    }
    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, opener->device_viewport_size(), opener->device_scale(),
        opener->is_private(), m_theme, true, opener->bridge_id());
    view->set_pending_initial_url(*options_url);
    if (auto result = view->initialize(Web::HTML::VisibilityState::Visible); result.is_error()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, "Unable to open the options page"sv);
        return;
    }
    auto view_handle = view->handle();
    (void)view_handle;
    auto url_bytes = options_url->serialize().to_byte_string();
    m_views.emplace(id, std::move(view));
    auto popup_id = m_next_popup_id++;
    m_pending_popups.emplace(popup_id, id);
    emit_popup_requested(popup_id, opener->bridge_id(), url_bytes.view(), true, false);
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_extension_toggle_sidebar(Command const& command)
{
    auto* view = find_bridge_view(command.view_id);
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, "extensions unavailable"sv);
        return;
    }
    auto result = WebView::ExtensionActions::toggle_sidebar(*view, StringView { command.text.data(), command.text.size() });
    if (result.is_error()) {
        auto error = result.error().to_byte_string();
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, error.view());
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
    extensions_did_change(0);
}

void BridgeEngine::handle_extension_dispatch_shortcut(Command const& command)
{
    auto* view = find_bridge_view(command.view_id);
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto handled = WebView::ExtensionActions::dispatch_command(*view, StringView { command.text.data(), command.text.size() });
    if (!handled) {
        emit_reply(command.request_id, SOLENE_STATUS_BACKEND_ERROR, command.view_id, 0, "no extension command for shortcut"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_extension_reserve_shortcuts(Command const& command)
{
    Vector<String> chords;
    auto parsed = JsonValue::from_string(StringView { command.text.data(), command.text.size() });
    if (!parsed.is_error() && parsed.value().is_array()) {
        for (auto const& value : parsed.value().as_array().values()) {
            if (value.is_string())
                chords.append(value.as_string());
        }
    }
    m_reserved_browser_shortcuts = chords;
    if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry())
        WebView::Application::the().extension_registry().reserve_browser_shortcuts(chords);
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_close_popup(Command const& command)
{
    auto* view = find_bridge_view(command.view_id);
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry())
        WebView::Application::the().close_extension_popup(view->view_id());
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::handle_extension_window_report(Command const& command)
{
    auto parsed = JsonValue::from_string(StringView { command.text.data(), command.text.size() });
    if (parsed.is_error() || !parsed.value().is_object()) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid window report"sv);
        return;
    }
    auto const& root = parsed.value().as_object();
    auto window_key = root.get_u64("window_key"sv);
    if (!window_key.has_value() || *window_key == 0) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "missing window key"sv);
        return;
    }

    WebView::WindowReport report;
    report.window_key = *window_key;
    report.is_popup = root.get_bool("is_popup"sv).value_or(false);
    report.is_focused = root.get_bool("focused"sv).value_or(false);
    report.is_closing = root.get_bool("is_closing"sv).value_or(false);
    report.is_private = root.get_bool("is_private"sv).value_or(false);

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
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "too many views in report"sv);
            return;
        }
        for (auto const& value : array->values()) {
            if (value.is_null()) {
                report.view_ids.append({});
                continue;
            }
            auto bridge_id = value.get_u64();
            if (!bridge_id.has_value()) {
                emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid view id in report"sv);
                return;
            }
            auto* view = find_bridge_view(*bridge_id);
            if (view)
                report.view_ids.append(view->view_id());
            else
                report.view_ids.append({});
        }
    }
    if (auto current = root.get_u64("current_index"sv); current.has_value()) {
        if (*current > std::numeric_limits<u32>::max()) {
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "invalid current index"sv);
            return;
        }
        report.current_index = static_cast<u32>(*current);
    }
    if (auto moved = root.get_u64("moved_view_id"sv); moved.has_value()) {
        if (auto* view = find_bridge_view(*moved))
            report.moved_view_id = view->view_id();
    }

    if (!WebView::Application::is_initialized() || !WebView::Application::has_extension_registry()) {
        emit_reply(command.request_id, SOLENE_STATUS_OK);
        return;
    }
    if (!WebView::ExtensionTabs::window_did_report(report)) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, 0, 0, "window report rejected"sv);
        return;
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_window_request_done(Command const& command)
{
    if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry()) {
        Optional<String> error;
        if (!command.text.empty()) {
            auto parsed = String::from_utf8(StringView { command.text.data(), command.text.size() });
            if (!parsed.is_error())
                error = parsed.release_value();
            else
                error = "Extension window request failed"_string;
        }
        Optional<u64> window_key;
        if (command.has_window_key != 0)
            window_key = command.window_key;
        WebView::ExtensionTabs::window_request_done(command.window_request_id, move(error), window_key);
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_extension_window_request_from_engine(WebView::WindowRequest const& request)
{
    if (m_tearing_down)
        return;
    auto bridge_id_for = [&](u64 internal_id) -> solene_view_id {
        auto* view = find_bridge_view_for_internal(internal_id);
        return view ? view->bridge_id() : 0;
    };

    JsonObject root;
    root.set("id"sv, request.id);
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
    if (!request.extension_name.is_empty())
        root.set("extension"sv, request.extension_name);

    auto json_bytes = root.serialized().to_byte_string();
    solene_event event {};
    event.type = SOLENE_EVENT_EXTENSION_WINDOW_REQUEST;
    event.u.extension_window_request.request_id = request.id;
    event.u.extension_window_request.json = to_c_str(json_bytes.view());
    emit(event);
}

void BridgeEngine::handle_show_extension_install_prompt(WebView::ExtensionInstallPrompt const& prompt)
{
    if (m_tearing_down)
        return;
    JsonObject root;
    root.set("is_update"sv, prompt.is_update);
    root.set("title"sv, prompt.title);
    root.set("version_line"sv, prompt.version_line);
    root.set("intro"sv, prompt.intro);
    put_groups(root, "groups"sv, prompt.groups);
    if (prompt.kept_intro.has_value())
        root.set("kept_intro"sv, *prompt.kept_intro);
    put_groups(root, "kept_groups"sv, prompt.kept_groups);
    root.set("notice"sv, prompt.notice);
    root.set("is_signed"sv, prompt.is_signed);
    root.set("is_reapproval"sv, prompt.is_reapproval);
    root.set("replaces_folder_copy"sv, prompt.replaces_folder_copy);

    auto json_bytes = root.serialized().to_byte_string();
    solene_event event {};
    event.type = SOLENE_EVENT_EXTENSION_INSTALL_PROMPT;
    event.u.extension_install_prompt.prompt_id = prompt.request_id;
    event.u.extension_install_prompt.json = to_c_str(json_bytes.view());
    emit(event);
}

void BridgeEngine::handle_show_extension_permission_prompt(WebView::ExtensionPermissionPrompt const& prompt)
{
    if (m_tearing_down)
        return;
    JsonObject root;
    root.set("title"sv, prompt.title);
    root.set("intro"sv, prompt.intro);
    put_groups(root, "groups"sv, prompt.groups);

    auto json_bytes = root.serialized().to_byte_string();
    solene_event event {};
    event.type = SOLENE_EVENT_EXTENSION_PERMISSION_PROMPT;
    event.u.extension_permission_prompt.prompt_id = prompt.request_id;
    event.u.extension_permission_prompt.json = to_c_str(json_bytes.view());
    emit(event);
}

void BridgeEngine::handle_close_extension_permission_prompt(u64 request_id)
{
    if (m_tearing_down)
        return;
    solene_event event {};
    event.type = SOLENE_EVENT_EXTENSION_PERMISSION_CLOSED;
    event.u.extension_permission_closed.prompt_id = request_id;
    event.u.extension_permission_closed.reserved = 0;
    emit(event);
}

void BridgeEngine::handle_show_extension_notice(String const& title, String const& text)
{
    if (m_tearing_down)
        return;
    auto title_bytes = title.to_byte_string();
    auto text_bytes = text.to_byte_string();
    solene_event event {};
    event.type = SOLENE_EVENT_EXTENSION_NOTICE;
    event.u.extension_notice.title = to_c_str(title_bytes.view());
    event.u.extension_notice.text = to_c_str(text_bytes.view());
    emit(event);
}

}
