// Picture in picture: the engine makes a second page with only the video, and the host shows it in a small window.
#include "bridge_internal.h"

#include <cmath>

namespace solene {

namespace {

// The engine wants to know the screen to keep the window in proportion to it. Only the host knows the real one, and
// Wayland tells nobody where a window is.
constexpr Gfx::IntSize assumed_screen { 1920, 1080 };

class VideoWindow final : public WebView::PictureInPictureWindow {
public:
    AK_ALLOC_WITH_KMALLOC;

    // `view` belongs to the engine's list of views, and leaves it when this window is destroyed.
    VideoWindow(BridgeEngine& engine, BridgeView& view)
        : m_engine(engine)
        , m_view(view)
        , m_view_id(view.bridge_id())
    {
        report_page_close_of(view);
    }

    virtual ~VideoWindow() override { m_engine.video_window_destroyed(m_view_id); }

    virtual Gfx::IntSize size() const override
    {
        auto size = m_view.device_viewport_size();
        auto scale = m_view.device_scale();
        return { static_cast<int>(std::lround(size.width().value() / scale)), static_cast<int>(std::lround(size.height().value() / scale)) };
    }

    virtual String handle() const override { return m_view.handle(); }
    virtual void hide() override { m_engine.video_window_hidden(m_view_id); }

    virtual void set_video_size(Gfx::IntSize video_size) override
    {
        auto wanted = size_for_video_size(size(), video_size, assumed_screen);
        if (wanted != size() && m_view.should_emit())
            m_engine.emit(events::VideoWindowResized { .view_id = m_view_id, .width = static_cast<u32>(wanted.width()), .height = static_cast<u32>(wanted.height()) });
    }

private:
    BridgeEngine& m_engine;
    BridgeView& m_view;
    u64 m_view_id { 0 };
};

}

void BridgeView::mark_as_video_window(WebView::ViewImplementation& owner_view)
{
    set_owner_view(owner_view);
    // Its page is there from the start and never navigates.
    m_suppress_bootstrap_frames = false;
}

OwnPtr<WebView::PictureInPictureWindow> BridgeEngine::create_video_window(WebView::WebContentPage& page, WebView::CanonicalTraversable& traversable, Gfx::IntSize video_size)
{
    auto* owner = find_bridge_view_by_impl(page.view());
    if (!owner || !owner->should_emit() || m_tearing_down)
        return {};

    auto size = WebView::PictureInPictureWindow::initial_size(video_size, assumed_screen);
    if (size.width() <= 0 || size.height() <= 0)
        return {};
    auto scale = owner->device_scale();
    Web::DevicePixelSize device_size { static_cast<int>(std::lround(size.width() * scale)), static_cast<int>(std::lround(size.height() * scale)) };

    auto id = m_next_view_id++;
    auto view = std::make_unique<BridgeView>(*this, id, device_size, scale, owner->is_private(), m_theme, true, owner->bridge_id());
    view->set_waiting_for_initial_about_blank(false);
    view->mark_as_video_window(*owner);
    if (auto result = view->initialize(Web::HTML::VisibilityState::Visible, traversable); result.is_error()) {
        warnln("solene-bridge: failed to create the view of a video: {}", result.error());
        return {};
    }
    auto& created = *view;
    m_views.emplace(id, std::move(view));
    auto window = make<VideoWindow>(*this, created);
    m_video_windows.emplace(id, window.ptr());
    emit(events::VideoWindowOpened { .view_id = owner->bridge_id(), .video = id, .width = static_cast<u32>(size.width()), .height = static_cast<u32>(size.height()) });
    created.begin_event_reporting();
    return window;
}

// The page of the video takes a moment to end. For the host the window is gone at once.
void BridgeEngine::video_window_hidden(u64 view_id)
{
    auto* view = find_bridge_view(view_id);
    if (!view || !view->should_emit())
        return;
    emit(events::ViewClosed { .view_id = view_id });
    view->retire();
}

void BridgeEngine::video_window_destroyed(u64 view_id)
{
    video_window_hidden(view_id);
    m_video_windows.erase(view_id);
    destroy_view(view_id, false, false);
}

void BridgeEngine::video_window_resized(u64 view_id)
{
    if (auto window = m_video_windows.find(view_id); window != m_video_windows.end() && window->second->on_resize)
        window->second->on_resize(window->second->size());
}

void BridgeEngine::close_video_window(u64 view_id, bool keep_playing)
{
    using VideoKeepsPlaying = WebView::PictureInPictureWindow::VideoKeepsPlaying;
    auto window = m_video_windows.find(view_id);
    if (window != m_video_windows.end() && window->second->on_close)
        window->second->on_close(keep_playing ? VideoKeepsPlaying::Yes : VideoKeepsPlaying::No);
}

void BridgeEngine::handle(commands::CloseVideoWindow const& command)
{
    if (!m_video_windows.contains(command.view_id)) {
        reply_error(command, Failure::InvalidView, "no window of a video"sv);
        return;
    }
    reply_ok(command);
    close_video_window(command.view_id, command.keep_playing);
}

}
