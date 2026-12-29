// What a page can be asked for (a picture, a PDF, its source, a script, its history), and what it
// shows beside its content (favicon, colour, link under the pointer, fullscreen).

#include "bridge_internal.h"

#include <AK/AllOf.h>
#include <LibCore/File.h>
#include <LibCore/System.h>
#include <LibGfx/ImageFormats/PNGWriter.h>
#include <LibURL/Parser.h>

namespace solene {

namespace {

Vector<u8> to_vector(ReadonlyBytes bytes)
{
    Vector<u8> copy;
    copy.append(bytes.data(), bytes.size());
    return copy;
}

#if SOLENE_ENGINE_PATCHED
constexpr auto SCREENSHOT_LIMIT = AK::Duration::from_seconds(30);
constexpr auto SCRIPT_LIMIT = AK::Duration::from_seconds(30);
constexpr auto SOURCE_LIMIT = AK::Duration::from_seconds(30);
// The engine asks the pages for one second at most.
constexpr auto SNAPSHOT_LIMIT = AK::Duration::from_seconds(5);
// Long pages take a while; a page that hangs never answers.
constexpr auto PRINT_LIMIT = AK::Duration::from_seconds(120);

float to_points(float millimetres)
{
    return millimetres * 72.0f / 25.4f;
}

ErrorOr<void> write_file(StringView path, ReadonlyBytes bytes)
{
    auto file = TRY(Core::File::open(path, Core::File::OpenMode::Write));
    auto written = file->write_until_depleted(bytes);
    if (written.is_error()) {
        // Half a PDF is of no use to anyone.
        file->close();
        (void)Core::System::unlink(path);
    }
    return written;
}
#endif

}

void BridgeEngine::handle(commands::HardReload const& command)
{
    if (auto* view = view_for(command)) {
        view->reload_from_host(WebView::BypassCache::Yes);
        reply_ok(command);
    }
}

void BridgeEngine::handle(commands::SetZoom const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (!std::isfinite(command.zoom) || command.zoom <= 0.0) {
        reply_error(command, Failure::InvalidRequest, "invalid zoom"sv);
        return;
    }
    view->set_zoom(command.zoom);
    reply_ok(command);
    emit(events::ZoomChanged { .view_id = command.view_id, .zoom = view->zoom_level() });
}

void BridgeEngine::handle(commands::ExitFullscreen const& command)
{
    if (auto* view = view_for(command)) {
        view->exit_fullscreen();
        reply_ok(command);
    }
}

void BridgeEngine::handle(commands::Screenshot const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
#if SOLENE_ENGINE_PATCHED
    Optional<Gfx::IntRect> area;
    if (command.rect.has_value()) {
        auto const& rect = *command.rect;
        bool in_range = all_of(rect, [](float value) { return std::isfinite(value) && std::abs(value) <= 1'000'000.0f; });
        if (!in_range || rect[2] <= 0 || rect[3] <= 0) {
            reply_error(command, Failure::InvalidRequest, "invalid rectangle"sv);
            return;
        }
        area = Gfx::enclosing_int_rect(Gfx::FloatRect { rect[0], rect[1], rect[2], rect[3] });
    }
    auto send = when_answered(command, SCREENSHOT_LIMIT, [this, command](ErrorOr<NonnullRefPtr<Gfx::Bitmap const>> bitmap) {
        if (bitmap.is_error()) {
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", bitmap.error())));
            return;
        }
        auto png = Gfx::PNGWriter::encode(*bitmap.value());
        if (png.is_error()) {
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", png.error())));
            return;
        }
        reply_ok(command);
        emit(events::ScreenshotReady {
            .request_id = command.request_id,
            .view_id = command.view_id,
            .width = static_cast<u32>(bitmap.value()->width()),
            .height = static_cast<u32>(bitmap.value()->height()),
            .png = to_vector(png.value()),
        });
    });
    using Type = WebView::ViewImplementation::ScreenshotType;
    if (area.has_value())
        view->take_area_screenshot_to_memory(*area, move(send));
    else
        view->take_screenshot_to_memory(command.area == protocol::ScreenshotArea::FullPage ? Type::Full : Type::Visible, move(send));
#else
    reply_needs_patched_engine(command);
#endif
}

void BridgeEngine::handle(commands::PrintToPdf const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    auto const& options = command.options;
    if (!options.path.starts_with('/')) {
        reply_error(command, Failure::InvalidRequest, "the PDF needs an absolute path"sv);
        return;
    }
    if (options.headers || !options.pages.bytes_as_string_view().is_whitespace()) {
        reply_error(command, Failure::Unsupported, "the engine prints no headers and no page ranges"sv);
        return;
    }
#if SOLENE_ENGINE_PATCHED
    WebView::PrintOptions print {
        .paper_size = { to_points(options.paper_width), to_points(options.paper_height) },
        .landscape = options.landscape,
        .margin_top = to_points(options.margin_top),
        .margin_right = to_points(options.margin_right),
        .margin_bottom = to_points(options.margin_bottom),
        .margin_left = to_points(options.margin_left),
        .scale = options.scale,
        .print_backgrounds = options.backgrounds,
    };
    view->print_to_pdf(print, when_answered(command, PRINT_LIMIT, [this, command](ErrorOr<Core::AnonymousBuffer> pdf) {
        auto written = [&] -> ErrorOr<void> {
            auto buffer = TRY(move(pdf));
            return write_file(command.options.path, buffer.bytes());
        }();
        if (written.is_error())
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", written.error())));
        else
            reply_ok(command);
    }));
#else
    reply_needs_patched_engine(command);
#endif
}

void BridgeEngine::handle(commands::GetPageSource const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
#if SOLENE_ENGINE_PATCHED
    view->get_page_source(when_answered(command, SOURCE_LIMIT, [this, command](ErrorOr<WebView::PageSource> source) {
        if (source.is_error()) {
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", source.error())));
            return;
        }
        reply_ok(command);
        emit(events::PageSource {
            .request_id = command.request_id,
            .view_id = command.view_id,
            .url = source.value().url.serialize(),
            .source = move(source.value().source),
        });
    }));
#else
    reply_needs_patched_engine(command);
#endif
}

void BridgeEngine::handle(commands::RunScript const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
#if SOLENE_ENGINE_PATCHED
    view->run_javascript_with_result(command.source, when_answered(command, SCRIPT_LIMIT, [this, command](WebView::ScriptResult result) {
        reply_ok(command);
        emit(events::ScriptResult {
            .request_id = command.request_id,
            .view_id = command.view_id,
            .json = move(result.json),
            .error = move(result.error),
        });
    }));
#else
    reply_needs_patched_engine(command);
#endif
}

void BridgeEngine::handle(commands::GetViewHistory const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    events::ViewHistory history { .request_id = command.request_id, .view_id = command.view_id };
    auto append = [&](WebView::ViewImplementation::SessionHistoryTraversalItem const& item) {
#if SOLENE_ENGINE_PATCHED
        history.entries.append({ .url = item.url.serialize(), .title = item.title.to_well_formed_utf8() });
#else
        history.entries.append({ .url = item.url.serialize(), .title = {} });
#endif
    };
    // Both lists start at the current entry, which is in neither.
    auto back = view->session_history_traversal_items(-1);
    for (auto const& item : back.in_reverse())
        append(item);
    history.position = static_cast<u32>(back.size());
    history.entries.append({ .url = view->url().serialize(), .title = view->title().to_well_formed_utf8() });
    for (auto const& item : view->session_history_traversal_items(1))
        append(item);
    reply_ok(command);
    emit(history);
}

void BridgeEngine::handle(commands::SnapshotView const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
#if SOLENE_ENGINE_PATCHED
    view->capture_session_history_snapshot(when_answered(command, SNAPSHOT_LIMIT, [this, command](WebView::SessionHistorySnapshot snapshot) {
        events::ViewSnapshot event { .request_id = command.request_id, .view_id = command.view_id };
        if (auto encoded = WebView::encode_session_history_snapshot(snapshot); !encoded.is_error())
            event.state = to_vector(encoded.value());
        reply_ok(command);
        emit(event);
    }));
#else
    reply_needs_patched_engine(command);
#endif
}

// Returns whether the view shows its earlier history now; if not, it opens its URL.
bool BridgeView::restore_pending_state()
{
    auto state = std::exchange(m_pending_state, {});
    if (!state.has_value())
        return false;
#if SOLENE_ENGINE_PATCHED
    auto restored = [&] -> ErrorOr<void> {
        return restore_session_history_from_snapshot(TRY(WebView::decode_session_history_snapshot(*state)));
    }();
    if (!restored.is_error()) {
        m_pending_initial_url.clear();
        return true;
    }
    warnln("solene-bridge: could not restore a view: {}", restored.error());
#endif
    return false;
}

void BridgeView::install_page_feature_callbacks()
{
    on_favicon_change = [this](Optional<Gfx::Bitmap const&> favicon, Optional<URL::URL const&>) {
        m_features.favicon_png = {};
        if (favicon.has_value()) {
            if (auto png = Gfx::PNGWriter::encode(*favicon); !png.is_error())
                m_features.favicon_png = to_vector(png.value());
        }
        if (should_emit())
            m_engine.emit(events::FaviconChanged { .view_id = m_bridge_id, .png = m_features.favicon_png });
    };
    on_theme_color_change = [this](Gfx::Color color) {
        report_theme_color(color.value() & 0xffffff);
    };
    on_link_hover = [this](URL::URL const& url) {
        if (should_emit())
            m_engine.emit(events::LinkHovered { .view_id = m_bridge_id, .url = url.serialize() });
    };
    on_link_unhover = [this] {
        if (should_emit())
            m_engine.emit(events::LinkHovered { .view_id = m_bridge_id });
    };
    on_enter_tooltip_area = [this](ByteString const& text) {
        if (should_emit())
            m_engine.emit(events::TooltipChanged { .view_id = m_bridge_id, .text = to_text(text) });
    };
    on_leave_tooltip_area = [this] {
        if (should_emit())
            m_engine.emit(events::TooltipChanged { .view_id = m_bridge_id });
    };
    on_fullscreen_window = [this] {
        // A popup that is not on screen yet must not take the screen.
        if (should_emit())
            report_fullscreen(true);
        else
            deny_fullscreen_window();
    };
    on_exit_fullscreen_window = [this] {
        report_fullscreen(false);
    };
}

void BridgeView::detach_page_feature_callbacks()
{
    on_favicon_change = nullptr;
    on_theme_color_change = nullptr;
    on_link_hover = nullptr;
    on_link_unhover = nullptr;
    on_enter_tooltip_area = nullptr;
    on_leave_tooltip_area = nullptr;
    on_fullscreen_window = nullptr;
    on_exit_fullscreen_window = nullptr;
}

void BridgeView::report_theme_color(Optional<u32> color)
{
    if (m_features.theme_color == color)
        return;
    m_features.theme_color = color;
    if (should_emit())
        m_engine.emit(events::ThemeColorChanged { .view_id = m_bridge_id, .color = color });
}

void BridgeView::report_fullscreen(bool fullscreen)
{
    auto state = fullscreen ? Web::ViewportIsFullscreen::Yes : Web::ViewportIsFullscreen::No;
    if (is_fullscreen() == state)
        return;
    set_is_fullscreen(state);
    if (should_emit())
        m_engine.emit(events::FullscreenChanged { .view_id = m_bridge_id, .fullscreen = fullscreen });
}

// Tells the host of an accepted popup what the page showed before.
void BridgeView::replay_page_features()
{
    if (!m_features.favicon_png.is_empty())
        m_engine.emit(events::FaviconChanged { .view_id = m_bridge_id, .png = m_features.favicon_png });
    if (m_features.theme_color.has_value())
        m_engine.emit(events::ThemeColorChanged { .view_id = m_bridge_id, .color = m_features.theme_color });
    if (m_features.indicators != protocol::Indicators {})
        m_engine.emit(events::IndicatorsChanged { .view_id = m_bridge_id, .indicators = m_features.indicators });
}

// The page's process died: nothing it showed counts any more.
void BridgeView::reset_page_features()
{
    m_before_unload_answer = nullptr;
    forget_pickers();
    report_theme_color({});
    report_fullscreen(false);
}

}
