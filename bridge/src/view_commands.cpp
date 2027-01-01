#include "bridge_internal.h"
#include <LibURL/Parser.h>

#include <cmath>

namespace solene {

namespace {

Optional<Web::DevicePixelSize> device_size_of(protocol::ViewportSize const& viewport)
{
    if (viewport.width == 0 || viewport.height == 0 || !std::isfinite(viewport.scale) || viewport.scale <= 0.0f)
        return {};
    double width = static_cast<double>(viewport.width) * static_cast<double>(viewport.scale);
    double height = static_cast<double>(viewport.height) * static_cast<double>(viewport.scale);
    if (width > 65536.0 || height > 65536.0)
        return {};
    Web::DevicePixelSize size { static_cast<int>(std::lround(width)), static_cast<int>(std::lround(height)) };
    if (size.is_empty())
        return {};
    return size;
}

}

// Fast window and sidebar drags queue many sizes; only the last of a run needs a layout.
bool BridgeEngine::is_superseded_resize(std::deque<QueuedCommand> const& batch, size_t index)
{
    auto resize_of = [&](size_t i) -> commands::Resize const* {
        auto const* command = batch[i].get_pointer<protocol::Command>();
        return command ? command->get_pointer<commands::Resize>() : nullptr;
    };
    auto const* resize = resize_of(index);
    if (!resize)
        return false;
    for (size_t i = index + 1; i < batch.size(); ++i) {
        if (batch[i].has<Shutdown>())
            return false;
        auto view_id = batch[i].visit(
            [](protocol::Command const& command) { return command.visit([](auto const& value) { return view_id_of(value); }); },
            [](SilentFrameRelease const& release) { return release.view_id; },
            [](Shutdown const&) -> u64 { return 0; });
        if (view_id != resize->view_id)
            continue;
        // Any other command for this view must see the size it was sent after.
        auto const* later = resize_of(i);
        return later && device_size_of(later->viewport).has_value();
    }
    return false;
}

void BridgeEngine::process_commands()
{
    for (;;) {
        std::deque<QueuedCommand> batch;
        {
            std::lock_guard lock(m_mutex);
            batch.swap(m_commands);
        }
        if (batch.empty())
            return;
        for (size_t i = 0; i < batch.size(); ++i) {
            if (batch[i].has<Shutdown>()) {
                m_tearing_down = true;
                shutdown_extensions();
                destroy_all_views(true);
                m_event_loop->quit(0);
                return;
            }
            if (auto const* release = batch[i].get_pointer<SilentFrameRelease>()) {
                (void)release_frame(release->view_id, release->frame_id);
                continue;
            }
            auto const& command = batch[i].get<protocol::Command>();
            if (is_superseded_resize(batch, i))
                apply_resize(command.get<commands::Resize>(), false);
            else
                command.visit([&](auto const& value) { handle(value); });
        }
    }
}

void BridgeEngine::handle(commands::Resize const& command)
{
    apply_resize(command, true);
}

void BridgeEngine::apply_resize(commands::Resize const& command, bool is_latest)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto device_size = device_size_of(command.viewport);
    if (!device_size.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid viewport"sv);
        return;
    }
    if (is_latest)
        view->resize(*device_size, static_cast<double>(command.viewport.scale));
    video_window_resized(command.view_id);
    reply_ok(command);
}

void BridgeEngine::handle(commands::Reload const& command)
{
    if (auto* view = view_for(command)) {
        view->reload_from_host();
        reply_ok(command);
    }
}

void BridgeEngine::handle(commands::Stop const& command)
{
    if (auto* view = view_for(command)) {
        view->stop_loading_from_host();
        reply_ok(command);
    }
}

void BridgeEngine::handle(commands::GoBack const& command)
{
    if (auto* view = view_for(command)) {
        view->traverse(-1);
        reply_ok(command);
    }
}

void BridgeEngine::handle(commands::GoForward const& command)
{
    if (auto* view = view_for(command)) {
        view->traverse(1);
        reply_ok(command);
    }
}

void BridgeEngine::handle(commands::Traverse const& command)
{
    if (auto* view = view_for(command)) {
        view->traverse(command.delta);
        reply_ok(command);
    }
}

void BridgeEngine::handle(commands::CreateView const& command)
{
    auto const& options = command.options;
    Optional<URL::URL> parsed_url;
    if (!options.url.is_empty()) {
        parsed_url = URL::Parser::basic_parse(options.url);
        if (!parsed_url.has_value()) {
            reply_error(command, Failure::InvalidRequest, "invalid URL"sv);
            return;
        }
    }

    auto device_size = device_size_of(options.viewport);
    if (!device_size.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid viewport"sv);
        return;
    }

    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, *device_size, static_cast<double>(options.viewport.scale),
        options.private_ ? WebView::IsPrivate::Yes : WebView::IsPrivate::No, m_theme, true, options.opener.value_or(0));
    if (options.state.has_value())
        view->set_pending_state(*options.state);
    if (parsed_url.has_value())
        view->set_pending_initial_url(*parsed_url);
    else
        view->set_waiting_for_initial_about_blank(true);

    auto init_result = view->initialize(Web::HTML::VisibilityState::Visible);
    if (init_result.is_error()) {
        warnln("solene-bridge: failed to create view: {}", init_result.error());
        reply_error(command, Failure::Backend, "failed to create view"sv);
        return;
    }

    m_views.emplace(id, std::move(view));
    reply_created(command, id);
    m_views.at(id)->begin_event_reporting();
}

void BridgeEngine::handle(commands::CloseView const& command)
{
    // The engine ends the page of a video itself, and `ViewClosed` comes from there.
    if (m_video_windows.contains(command.view_id)) {
        reply_ok(command);
        close_video_window(command.view_id, false);
        return;
    }
    if (!destroy_view(command.view_id, false)) {
        reply_error(command, Failure::InvalidView, "unknown view"sv);
        return;
    }
    reply_ok(command);
    emit(events::ViewClosed { .view_id = command.view_id });
}

void BridgeEngine::handle(commands::Navigate const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto parsed = URL::Parser::basic_parse(command.url.bytes_as_string_view());
    if (!parsed.has_value()) {
        reply_error(command, Failure::InvalidRequest, "invalid URL"sv);
        return;
    }
    m_last_used_view = command.view_id;
    view->navigate_to(*parsed);
    reply_ok(command);
}

void BridgeEngine::handle(commands::AnswerPopup const& command)
{
    auto popup = m_pending_popups.find(command.popup_id);
    if (popup == m_pending_popups.end()) {
        reply_error(command, Failure::InvalidRequest, "unknown popup"sv);
        return;
    }
    auto view_id = popup->second;
    m_pending_popups.erase(popup);

    if (!command.accept) {
        // Rejecting a pending popup drops its suppressed view and tracked state; no events were emitted for the
        // unexposed view ID.
        destroy_view(view_id, false);
        reply_ok(command);
        return;
    }

    auto view = m_views.find(view_id);
    if (view == m_views.end()) {
        reply_error(command, Failure::InvalidRequest, "popup view is gone"sv);
        return;
    }
    reply_created(command, view_id);
    view->second->activate_after_popup_accept();
}

bool BridgeEngine::destroy_view(u64 view_id, bool notify_closed, bool prepare_close)
{
    auto it = m_views.find(view_id);
    if (it == m_views.end())
        return false;

    // Extension popup/sidebar views are owned by the WebView Application via the
    // ExtensionPopup/ExtensionSidebar objects. Route destruction through those
    // owners first so no object keeps a dangling BridgeView reference.
    if (view_id != 0 && (m_extension_popups.contains(view_id) || m_extension_sidebars.contains(view_id))) {
        bool is_popup = m_extension_popups.contains(view_id);
        u64 internal_view_id = it->second ? it->second->view_id() : 0;
        u64 owner_bridge_id = 0;
        u64 popup_owner_internal_id = 0;
        if (is_popup) {
            auto popup_it = m_extension_popups.find(view_id);
            if (popup_it != m_extension_popups.end()) {
                owner_bridge_id = popup_it->second.owner_bridge_view_id;
                if (popup_it->second.popup)
                    popup_owner_internal_id = popup_it->second.popup->owner_view_id();
            }
        }
        auto previous_aux = m_destroying_aux_view;
        m_destroying_aux_view = view_id;
        if (WebView::Application::is_initialized() && WebView::Application::has_extension_registry()) {
            auto& app = WebView::Application::the();
            if (is_popup) {
                auto* owner = find_bridge_view(owner_bridge_id);
                auto owner_internal_id = owner ? owner->view_id() : popup_owner_internal_id;
                if (owner_internal_id != 0)
                    app.close_extension_popup(owner_internal_id);
            } else if (internal_view_id != 0) {
                app.close_extension_sidebar_view(internal_view_id);
            }
        }
        m_destroying_aux_view = previous_aux;
        // If Application did not own the object (for example during partial
        // startup), drop stale bookkeeping before destroying the view.
        if (auto popup_it = m_extension_popups.find(view_id); popup_it != m_extension_popups.end()) {
            m_popup_by_owner.erase(popup_it->second.owner_bridge_view_id);
            m_extension_popups.erase(popup_it);
        }
        m_extension_sidebars.erase(view_id);
    } else if (view_id != 0) {
        // An owner tab is closing: close any extension popup or sidebar tied
        // to it first so auxiliary views never outlive their owner.
        if (auto owner_popup = m_popup_by_owner.find(view_id); owner_popup != m_popup_by_owner.end()) {
            auto popup_view_id = owner_popup->second;
            destroy_view(popup_view_id, false, false);
        }
        Vector<u64> owned_sidebars;
        for (auto const& [sidebar_view_id, record] : m_extension_sidebars) {
            if (record.owner_bridge_view_id == view_id)
                owned_sidebars.append(sidebar_view_id);
        }
        for (auto sidebar_view_id : owned_sidebars)
            destroy_view(sidebar_view_id, false, false);
    }

    // Re-lookup after any re-entrant callbacks into m_views.
    it = m_views.find(view_id);
    if (it == m_views.end())
        return false;

    auto view = std::move(it->second);
    m_views.erase(it);
    m_outstanding_frames.erase(view_id);
    for (auto popup = m_pending_popups.begin(); popup != m_pending_popups.end();) {
        if (popup->second == view_id)
            popup = m_pending_popups.erase(popup);
        else
            ++popup;
    }
    for (auto dialog = m_pending_dialogs.begin(); dialog != m_pending_dialogs.end();) {
        if (dialog->second.view_id == view_id)
            dialog = m_pending_dialogs.erase(dialog);
        else
            ++dialog;
    }

    // Mark the view detached and remove every callback before resolving pending
    // reads, so an answer callback cannot register a fresh read on this view.
    view->detach_handlers();
    fail_expected_answers(view_id);
    cancel_clipboard_reads_for_view(view_id);
    remove_pending_prompts_for_view(view_id);
    m_bitmap_frame_refs.erase(view_id);
    m_deferred_bitmap_releases.erase(view_id);
    for (auto it = m_frame_info.begin(); it != m_frame_info.end();) {
        if (it->second.view_id == view_id)
            it = m_frame_info.erase(it);
        else
            ++it;
    }
    if (prepare_close && view->has_traversable()) {
        if (view->needs_beforeunload_check()) {
            auto close = view->prepare_for_close_without_prompting();
            close();
        } else {
            view->prepare_for_immediate_close();
        }
    }
    view.reset();

    if (notify_closed)
        emit(events::ViewClosed { .view_id = view_id });
    return true;
}

void BridgeEngine::destroy_all_views(bool notify)
{
    Vector<u64> view_ids;
    view_ids.ensure_capacity(m_views.size());
    for (auto const& entry : m_views) {
        // A page that ends still works with the page of its video, so that one goes last, with its window.
        if (!m_video_windows.contains(entry.first))
            view_ids.append(entry.first);
    }
    for (auto view_id : view_ids) {
        auto view = m_views.find(view_id);
        bool notify_closed = notify && view != m_views.end() && !view->second->is_suppressed();
        destroy_view(view_id, notify_closed);
    }
    if (WebView::Application::is_initialized())
        WebView::PictureInPictureManager::the().destroy_all_windows();
    m_pending_popups.clear();
    m_pending_dialogs.clear();
    fail_expected_answers({});
}

String BridgeEngine::create_popup_view(BridgeView& opener, WebView::CanonicalTraversable& traversable,
    bool activate_tab, bool is_popup)
{
    // A nested popup from a still-suppressed popup cannot be shown before its
    // parent is accepted; drop it so no unexposed view or event can leak.
    if (opener.is_suppressed())
        return {};

    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, opener.device_viewport_size(), opener.device_scale(),
        opener.is_private(), m_theme, true, opener.bridge_id());
    view->set_waiting_for_initial_about_blank(false);

    auto init_result = view->initialize(Web::HTML::VisibilityState::Visible, traversable);
    if (init_result.is_error()) {
        warnln("solene-bridge: failed to create popup view: {}", init_result.error());
        return {};
    }

    auto view_handle = view->handle();
    auto url = traversable.active_document_url().serialize();
    m_views.emplace(id, std::move(view));

    auto popup_id = m_next_popup_id++;
    m_pending_popups.emplace(popup_id, id);
    emit(events::PopupRequested {
        .popup_id = popup_id,
        .opener = opener.bridge_id(),
        .url = move(url),
        .activate = activate_tab,
        .is_popup = is_popup,
        // A page of an extension opens windows as the extension does.
        .trusted = opener.is_extension_popup() || opener.extension_sidebar_window().has_value(),
    });

    return view_handle;
}

void BridgeEngine::request_view_close_from_page(u64 view_id)
{
    if (m_tearing_down)
        return;
    auto view = m_views.find(view_id);
    if (view == m_views.end())
        return;
    if (view->second->is_suppressed()) {
        // A popup that closes itself before the host answers never becomes an exposed view.
        for (auto popup = m_pending_popups.begin(); popup != m_pending_popups.end();) {
            if (popup->second == view_id)
                popup = m_pending_popups.erase(popup);
            else
                ++popup;
        }
        destroy_view(view_id, false, false);
        return;
    }
    // The page has already closed itself; do not ask it to prepare for a close again.
    destroy_view(view_id, true, false);
}

}
