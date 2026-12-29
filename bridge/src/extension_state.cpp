// Installed extensions, toolbar actions, shortcuts and prompts, as the JSON the host reads.
#include "bridge_internal.h"

#include <AK/Array.h>
#include <AK/Base64.h>
#include <AK/JsonArray.h>
#include <AK/JsonObject.h>
#include <AK/JsonValue.h>
#include <LibGfx/Bitmap.h>
#include <LibWebView/Settings.h>

#include <algorithm>
#include <cmath>

namespace solene {

namespace {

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

JsonValue color_value(Optional<Array<u8, 4>> const& color)
{
    if (!color.has_value())
        return JsonValue {};
    JsonArray array;
    for (auto component : *color)
        array.must_append(component);
    return JsonValue { move(array) };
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

}

void BridgeEngine::handle(commands::ExtensionsList const& command)
{
    auto view_id = command.view_id.value_or(0);
    JsonObject root;
    root.set("allow_unsigned"sv, false);
    root.set("active_view"sv, view_id);
    JsonArray extensions;
    JsonArray toolbar;
    JsonArray sidebars;
    JsonArray shortcuts;

    if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry()) {
        auto& app = WebView::Application::the();
        auto& registry = app.extension_registry();
        auto bridge_view = view_id != 0 ? find_bridge_view(view_id) : nullptr;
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
            if (extension)
                object.set("base_url"sv, extension->base_url().serialize());
            object.set("has_options"sv, extension && extension->options_url().has_value());
            if (extension && extension->options_url().has_value()) {
                object.set("options_url"sv, extension->options_url()->serialize());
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

        for (auto const& [id, record] : m_extension_sidebars) {
            (void)id;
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
            item.set("url"sv, sidebar.url().serialize());
            sidebars.must_append(move(item));
        }
    }

    Optional<JsonObject> popup_object;
    if (view_id != 0) {
        auto owner_it = m_popup_by_owner.find(view_id);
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
                        item.set("url"sv, popup.view().url().serialize());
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

#if SOLENE_ENGINE_PATCHED
    // The extension that turned the browser's own password saving off last, also while it doesn't run.
    if (auto manager = WebView::ExtensionRegistry::password_manager(); manager.has_value())
        root.set("password_manager"sv, manager.release_value());
    root.set("password_saving"sv, WebView::ExtensionRegistry::password_saving_enabled());
#endif
    root.set("extensions"sv, move(extensions));
    root.set("toolbar"sv, move(toolbar));
    root.set("shortcuts"sv, move(shortcuts));
    root.set("sidebars"sv, move(sidebars));
    root.set("popup"sv, popup_object.has_value() ? JsonValue { move(*popup_object) } : JsonValue {});
    root.set("sidebar"sv, active_sidebar.has_value() ? JsonValue { move(*active_sidebar) } : JsonValue {});

    reply_ok(command);
    emit(events::ExtensionsState { .request_id = command.request_id, .json = root.serialized() });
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

    emit(events::ExtensionInstallPrompt { .prompt_id = prompt.request_id, .json = root.serialized() });
}

void BridgeEngine::handle_show_extension_permission_prompt(WebView::ExtensionPermissionPrompt const& prompt)
{
    if (m_tearing_down)
        return;
    JsonObject root;
    root.set("title"sv, prompt.title);
    root.set("intro"sv, prompt.intro);
    put_groups(root, "groups"sv, prompt.groups);

    emit(events::ExtensionPermissionPrompt { .prompt_id = prompt.request_id, .json = root.serialized() });
}

}
