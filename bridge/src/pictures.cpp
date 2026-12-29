// Pictures of a page: screenshots as PNG and thumbnails as pixels. A worker thread encodes and scales them.

#include "bridge_internal.h"

#include <LibCore/EventLoop.h>
#include <LibGfx/ImageFormats/PNGWriter.h>
#include <LibThreading/ThreadPool.h>
#include <LibWebView/ViewImplementation.h>

namespace solene {

#if SOLENE_ENGINE_PATCHED
namespace {

constexpr auto SCREENSHOT_LIMIT = AK::Duration::from_seconds(30);
constexpr auto THUMBNAIL_LIMIT = AK::Duration::from_seconds(3);
constexpr u32 MAX_THUMBNAIL_SIDE = 2048;

struct Picture {
    u32 width { 0 };
    u32 height { 0 };
    Vector<u8> bytes;
};

ErrorOr<Picture> encode_png(Gfx::Bitmap const& bitmap)
{
    auto png = TRY(Gfx::PNGWriter::encode(bitmap));
    return Picture { static_cast<u32>(bitmap.width()), static_cast<u32>(bitmap.height()), to_vector(png) };
}

// Every pixel is the average of those it covers, so text and thin lines stay visible.
Picture scale_down(Gfx::Bitmap const& bitmap, u32 max_width, u32 max_height)
{
    auto source_width = static_cast<u64>(bitmap.width());
    auto source_height = static_cast<u64>(bitmap.height());
    auto width = min<u64>(max_width, source_width);
    auto height = clamp<u64>(source_height * width / source_width, 1, max_height);

    Picture picture { static_cast<u32>(width), static_cast<u32>(height), {} };
    picture.bytes.ensure_capacity(width * height * 4);
    for (u64 y = 0; y < height; ++y) {
        auto top = y * source_width / width;
        auto bottom = min(max((y + 1) * source_width / width, top + 1), source_height);
        for (u64 x = 0; x < width; ++x) {
            auto left = x * source_width / width;
            auto right = (x + 1) * source_width / width;
            u64 red = 0, green = 0, blue = 0;
            for (auto from_y = top; from_y < bottom; ++from_y) {
                for (auto from_x = left; from_x < right; ++from_x) {
                    auto color = bitmap.get_pixel(static_cast<int>(from_x), static_cast<int>(from_y));
                    red += color.red();
                    green += color.green();
                    blue += color.blue();
                }
            }
            auto count = (bottom - top) * (right - left);
            picture.bytes.unchecked_append(static_cast<u8>(red / count));
            picture.bytes.unchecked_append(static_cast<u8>(green / count));
            picture.bytes.unchecked_append(static_cast<u8>(blue / count));
            picture.bytes.unchecked_append(255);
        }
    }
    return picture;
}

// Hands the screenshot to a worker thread and what that makes of it to `done`, back on the engine thread.
template<typename Work, typename Done>
WebView::ViewImplementation::OnScreenshot made_from_screenshot(Work work, Done done)
{
    return [work = move(work), done = move(done)](ErrorOr<NonnullRefPtr<Gfx::Bitmap const>> bitmap) mutable {
        if (bitmap.is_error()) {
            done(bitmap.release_error());
            return;
        }
        Threading::ThreadPool::the().submit([loop = Core::EventLoop::current_weak(), bitmap = bitmap.release_value(), work = move(work), done = move(done)] mutable {
            ErrorOr<Picture> picture = work(*bitmap);
            if (auto engine = loop->take())
                engine->deferred_invoke([picture = move(picture), done = move(done)] mutable { done(move(picture)); });
        });
    };
}

}
#endif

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
    auto send = when_answered(command, SCREENSHOT_LIMIT, [this, command](ErrorOr<Picture> picture) {
        if (picture.is_error()) {
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", picture.error())));
            return;
        }
        reply_ok(command);
        emit(events::ScreenshotReady {
            .request_id = command.request_id,
            .view_id = command.view_id,
            .width = picture.value().width,
            .height = picture.value().height,
            .png = move(picture.value().bytes),
        });
    });
    auto encode = made_from_screenshot(encode_png, move(send));
    using Type = WebView::ViewImplementation::ScreenshotType;
    if (area.has_value())
        view->take_area_screenshot_to_memory(*area, move(encode));
    else
        view->take_screenshot_to_memory(command.area == protocol::ScreenshotArea::FullPage ? Type::Full : Type::Visible, move(encode));
#else
    reply_needs_patched_engine(command);
#endif
}

void BridgeEngine::handle(commands::Thumbnail const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    if (command.width == 0 || command.height == 0) {
        reply_error(command, Failure::InvalidRequest, "a thumbnail needs a width and a height"sv);
        return;
    }
#if SOLENE_ENGINE_PATCHED
    if (command.width > MAX_THUMBNAIL_SIDE || command.height > MAX_THUMBNAIL_SIDE) {
        reply_error(command, Failure::InvalidRequest, "the thumbnail is too large"sv);
        return;
    }
    // The compositor draws nothing for a hidden view, so the answer would never come.
    if (!view->is_visible()) {
        reply_error(command, Failure::InvalidRequest, "view is hidden"sv);
        return;
    }
    auto send = when_answered(command, THUMBNAIL_LIMIT, [this, command](ErrorOr<Picture> picture) {
        if (picture.is_error()) {
            reply_error(command, Failure::Backend, MUST(String::formatted("{}", picture.error())));
            return;
        }
        reply_ok(command);
        emit(events::ThumbnailReady {
            .request_id = command.request_id,
            .view_id = command.view_id,
            .width = picture.value().width,
            .height = picture.value().height,
            .rgba = move(picture.value().bytes),
        });
    });
    auto scale = [width = command.width, height = command.height](Gfx::Bitmap const& bitmap) { return scale_down(bitmap, width, height); };
    view->take_screenshot_to_memory(WebView::ViewImplementation::ScreenshotType::Visible, made_from_screenshot(move(scale), move(send)));
#else
    reply_needs_patched_engine(command);
#endif
}

}
