// Extension popups and sidebars: views that belong to a tab or window.
#include "bridge_internal.h"

#include <algorithm>
#include <cmath>

namespace solene {

namespace {

class BridgeExtensionPopup final : public WebView::ExtensionPopup {
public:
    BridgeExtensionPopup(BridgeEngine& engine, u64 bridge_view_id, u64 owner_internal_view_id,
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
    u64 m_bridge_view_id { 0 };
    BridgeView& m_view;
};

class BridgeExtensionSidebar final : public WebView::ExtensionSidebar {
public:
    BridgeExtensionSidebar(BridgeEngine& engine, u64 bridge_view_id, String extension_id, BridgeView& view)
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
    u64 m_bridge_view_id { 0 };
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

BridgeView* BridgeEngine::find_bridge_view_by_impl(WebView::ViewImplementation const& view)
{
    for (auto const& [id, candidate] : m_views) {
        (void)id;
        if (candidate.get() == &view)
            return candidate.get();
    }
    return nullptr;
}

void BridgeEngine::extension_popup_changed(u64 view_id)
{
    if (m_extension_popups.contains(view_id))
        extensions_did_change(2);
}

void BridgeEngine::extension_popup_shown(u64 view_id)
{
    auto it = m_extension_popups.find(view_id);
    if (it == m_extension_popups.end())
        return;
    it->second.shown = true;
    extensions_did_change(2);
}

void BridgeEngine::extension_popup_closed(u64 view_id)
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

void BridgeEngine::extension_sidebar_changed(u64 view_id)
{
    if (m_extension_sidebars.contains(view_id))
        extensions_did_change(3);
}

void BridgeEngine::extension_sidebar_closed(u64 view_id)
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

}
