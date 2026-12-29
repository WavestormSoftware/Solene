// Notifications from pages. The host shows them and reports what the user did.

#include "bridge_internal.h"

#include <LibWebView/NotificationBackend.h>
#include <LibWebView/NotificationManager.h>

namespace solene {

namespace {

// The engine keeps it until the process ends, so it may outlive the bridge.
class HostNotifications final : public WebView::NotificationBackend {
public:
    HostNotifications(BridgeEngine& engine)
        : m_engine(engine)
        , m_lifetime(engine.lifetime_token())
    {
    }

    virtual void show(WebView::PlatformNotification const& notification) override
    {
        auto alive = m_lifetime.lock();
        if (!alive) {
            on_failed(notification.id);
            return;
        }
        if (notification.replaces.has_value())
            m_engine.emit(events::NotificationClosed { .notification_id = *notification.replaces });
        m_engine.emit(events::NotificationShown { {
            .notification_id = notification.id,
            .view_id = m_engine.view_id_for_page(notification.page_id),
            .origin = notification.attribution,
            .title = notification.data.title.to_well_formed_utf8(),
            .body = notification.data.body.to_well_formed_utf8(),
        } });
        // Its page only hears of it once show() returned.
        Core::deferred_invoke([this, id = notification.id] { on_shown(id); });
    }

    virtual void close(u64 id) override
    {
        if (auto alive = m_lifetime.lock())
            m_engine.emit(events::NotificationClosed { .notification_id = id });
        Core::deferred_invoke([this, id] { on_closed(id, ByUser::No); });
    }

private:
    BridgeEngine& m_engine;
    std::weak_ptr<char> m_lifetime;
};

}

NonnullOwnPtr<WebView::NotificationBackend> BridgeEngine::create_notification_backend()
{
    return make<HostNotifications>(*this);
}

Optional<u64> BridgeEngine::view_id_for_page(Web::PageId page_id) const
{
    for (auto const& [id, view] : m_views) {
        if (!view->should_emit() || !view->has_traversable())
            continue;
        if (auto page = view->traversable().display_page(); page && page->id() == page_id)
            return id;
    }
    return {};
}

void BridgeEngine::handle(commands::ClickNotification const& command)
{
    using ByUser = WebView::NotificationBackend::ByUser;
    auto& backend = WebView::NotificationManager::the().backend();
    reply_ok(command);
    backend.on_clicked(command.notification_id);
    backend.on_closed(command.notification_id, ByUser::Yes);
}

void BridgeEngine::handle(commands::CloseNotification const& command)
{
    reply_ok(command);
    WebView::NotificationManager::the().backend().on_closed(command.notification_id, WebView::NotificationBackend::ByUser::Yes);
}

}
