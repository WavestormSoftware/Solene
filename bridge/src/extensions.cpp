// WebExtensions: setup, manager commands, toolbar clicks and shortcuts.
#include "bridge_internal.h"

#include <AK/JsonArray.h>
#include <AK/JsonValue.h>
#include <LibWebView/ExtensionActions.h>
#include <LibWebView/ExtensionTabs.h>
#include <LibWebView/Settings.h>

namespace solene {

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
    WebView::ExtensionTabs::set_ui_window_request_handler([this](WebView::WindowRequest const& request, WebView::ExtensionTabs::WindowRequestCallback answer) {
        handle_extension_window_request_from_engine(request, move(answer));
    });
    WebView::ExtensionTabs::set_ui_tab_successor_handler([this](u64 tab_id, Optional<u64> successor_id) {
        report_tab_successor(tab_id, successor_id);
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
        fail_extension_window_requests();
        WebView::ExtensionTabs::set_ui_window_request_handler({});
        WebView::ExtensionTabs::set_ui_tab_successor_handler({});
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
    emit(events::ExtensionsChanged { .change = change });
}

Vector<String> BridgeEngine::browser_shortcuts() const
{
    return m_reserved_browser_shortcuts;
}

void BridgeEngine::handle(commands::ExtensionInstall const& command)
{
    if (!require_extensions(command))
        return;
    auto source = command.path.bytes_as_string_view();
    auto prompt = WebView::Application::the().extension_registry().begin_install(source, false);
    if (prompt.is_error()) {
        auto const& error = prompt.error();
        auto text = error.message;
        if (!error.detail.is_empty() && error.detail != error.message) {
            if (auto combined = String::formatted("{} {}", error.message, error.detail); !combined.is_error())
                text = combined.release_value();
        }
        if (command.unattended) {
            reply_error(command, Failure::Backend, text.bytes_as_string_view());
            return;
        }
        handle_show_extension_notice("Couldn’t install extension"_string, text);
        reply_ok(command);
        return;
    }
    if (command.unattended) {
        auto const& found = prompt.value();
        if (!found.is_signed || found.is_reapproval || found.replaces_folder_copy) {
            WebView::Application::the().answer_extension_install(found.request_id, false);
            reply_error(command, Failure::Backend, "this extension needs your approval"sv);
            return;
        }
        if (!found.is_update || found.groups.is_empty()) {
            WebView::Application::the().answer_extension_install(found.request_id, true);
            reply_ok(command);
            return;
        }
    }
    handle_show_extension_install_prompt(prompt.value());
    reply_ok(command);
}

void BridgeEngine::handle(commands::RestorePasswordManager const& command)
{
    if (!require_extensions(command))
        return;
#if SOLENE_ENGINE_PATCHED
    WebView::ExtensionRegistry::restore_password_manager(command.extension_id.bytes_as_string_view());
    WebView::Application::the().extension_settings_may_have_changed();
    reply_ok(command);
#else
    reply_needs_patched_engine(command);
#endif
}

void BridgeEngine::handle(commands::AnswerExtensionInstall const& command)
{
    if (!require_extensions(command))
        return;
    WebView::Application::the().answer_extension_install(command.prompt_id, command.accept);
    reply_ok(command);
}

void BridgeEngine::handle(commands::AnswerExtensionPermission const& command)
{
    if (!require_extensions(command))
        return;
    WebView::Application::the().answer_extension_permission_prompt(command.prompt_id, command.accept);
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionSetEnabled const& command)
{
    if (!require_extensions(command))
        return;
    auto id = command.extension_id.bytes_as_string_view();
    WebView::Application::the().set_installed_extension_enabled(id, command.enabled);
    extensions_did_change(0);
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionRemove const& command)
{
    if (!require_extensions(command))
        return;
    auto id = command.extension_id.bytes_as_string_view();
    WebView::Application::the().remove_installed_extension(id);
    extensions_did_change(0);
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionSetPrivateAllowed const& command)
{
    if (!require_extensions(command))
        return;
    auto id = command.extension_id.bytes_as_string_view();
    auto result = WebView::Application::the().set_installed_extension_private_browsing_allowed(id, command.allowed);
    if (result.is_error()) {
        auto error = result.error().to_byte_string();
        reply_error(command, Failure::Backend, error.view());
        return;
    }
    extensions_did_change(0);
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionSetPinned const& command)
{
    if (!require_extensions(command))
        return;
    auto id = command.extension_id.bytes_as_string_view();
    auto result = WebView::Application::the().extension_registry().set_pinned_to_toolbar(id, command.pinned);
    if (result.is_error()) {
        auto error = result.error().to_byte_string();
        reply_error(command, Failure::Backend, error.view());
        return;
    }
    extensions_did_change(0);
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionSetAllowUnsigned const& command)
{
    if (!WebView::Application::is_initialized()) {
        reply_error(command, Failure::Backend, "extensions unavailable"sv);
        return;
    }
    WebView::Application::settings().set_config_variable(
        WebView::ConfigVariableID::AllowUnsignedExtensions, command.enabled ? 1 : 0);
    extensions_did_change(0);
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionClickAction const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (!require_extensions(command))
        return;
    auto result = WebView::ExtensionActions::click(*view, command.extension_id.bytes_as_string_view());
    if (result.is_error()) {
        auto error = result.error().to_byte_string();
        reply_error(command, Failure::Backend, error.view());
        return;
    }
    reply_ok(command);
    extensions_did_change(0);
}

void BridgeEngine::handle(commands::ExtensionOpenOptions const& command)
{
    auto* opener = view_for(command);
    if (!opener)
        return;
    if (!require_extensions(command))
        return;
    auto& registry = WebView::Application::the().extension_registry();
    auto extension = registry.find_by_id(command.extension_id.bytes_as_string_view());
    if (!extension || !extension->is_loaded()) {
        reply_error(command, Failure::Backend, "No loaded extension has this ID"sv);
        return;
    }
    if (!extension->may_run_in(opener->is_private())) {
        reply_error(command, Failure::Backend, "The extension does not run in private browsing"sv);
        return;
    }
    if (auto result = WebView::ExtensionActions::open_options_page(*opener, command.extension_id.bytes_as_string_view()); result.is_error()) {
        reply_error(command, Failure::Backend, result.error().bytes_as_string_view());
        return;
    }
    reply_ok(command);
}

Optional<WebView::ViewImplementation&> BridgeEngine::open_blank_new_tab(bool activate, WebView::ViewImplementation const* source, bool may_be_private)
{
    if (m_tearing_down)
        return {};
    // A popup or sidebar opens tabs next to the tab it belongs to. A background page belongs to none.
    auto* opener = source ? find_bridge_view_by_impl(*source) : nullptr;
    if (opener && opener->opener_id() != 0 && (opener->is_extension_popup() || opener->extension_sidebar_window().has_value()))
        opener = find_bridge_view(opener->opener_id());
    if (!opener)
        opener = find_bridge_view(m_current_tab);
    // Every window of a private profile is private, so its tabs never reach a normal one.
    if (opener && (!source && !may_be_private && !m_private_profile && opener->is_private() == WebView::IsPrivate::Yes))
        return {};
    // The start page has no view to open next to. The host gives the tab its size once it shows it.
    auto size = opener ? opener->device_viewport_size() : Web::DevicePixelSize { 1280, 800 };
    auto scale = opener ? opener->device_scale() : 1.0;
    auto is_private = opener ? opener->is_private() : m_private_profile ? WebView::IsPrivate::Yes : WebView::IsPrivate::No;
    auto opener_id = opener ? opener->bridge_id() : 0;

    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, size, scale, is_private, m_theme, true, opener_id);
    view->set_waiting_for_initial_about_blank(false);
    if (auto result = view->initialize(Web::HTML::VisibilityState::Visible); result.is_error()) {
        warnln("solene-bridge: failed to open a tab for an extension: {}", result.error());
        return {};
    }
    auto& opened = *view;
    m_views.emplace(id, std::move(view));
    auto popup_id = m_next_popup_id++;
    m_pending_popups.emplace(popup_id, id);
    emit(events::PopupRequested {
        .popup_id = popup_id,
        .opener = opener ? Optional<u64> { opener_id } : Optional<u64> {},
        .url = "about:blank"_string,
        .activate = activate,
        .is_popup = false,
        .trusted = true,
    });
    return opened;
}

void BridgeEngine::handle(commands::ExtensionToggleSidebar const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (!require_extensions(command))
        return;
    auto result = WebView::ExtensionActions::toggle_sidebar(*view, command.extension_id.bytes_as_string_view());
    if (result.is_error()) {
        auto error = result.error().to_byte_string();
        reply_error(command, Failure::Backend, error.view());
        return;
    }
    reply_ok(command);
    extensions_did_change(0);
}

void BridgeEngine::handle(commands::ExtensionDispatchShortcut const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto handled = WebView::ExtensionActions::dispatch_command(*view, command.shortcut.bytes_as_string_view());
    if (!handled) {
        reply_error(command, Failure::Backend, "no extension command for shortcut"sv);
        return;
    }
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionReserveShortcuts const& command)
{
    Vector<String> chords;
    auto parsed = JsonValue::from_string(command.shortcuts_json.bytes_as_string_view());
    if (!parsed.is_error() && parsed.value().is_array()) {
        for (auto const& value : parsed.value().as_array().values()) {
            if (value.is_string())
                chords.append(value.as_string());
        }
    }
    m_reserved_browser_shortcuts = chords;
    if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry())
        WebView::Application::the().extension_registry().reserve_browser_shortcuts(chords);
    reply_ok(command);
}

void BridgeEngine::handle(commands::ExtensionClosePopup const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry())
        WebView::Application::the().close_extension_popup(view->view_id());
    reply_ok(command);
}

void BridgeEngine::handle_close_extension_permission_prompt(u64 request_id)
{
    if (m_tearing_down)
        return;
    emit(events::ExtensionPermissionClosed { .prompt_id = request_id });
}

void BridgeEngine::handle_show_extension_notice(String const& title, String const& text)
{
    if (m_tearing_down)
        return;
    emit(events::ExtensionNotice { .title = title, .text = text });
}

}
