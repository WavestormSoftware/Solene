#include "bridge_internal.h"

namespace solene {

void BridgeEngine::handle_release_frame(Command const& command, bool send_reply)
{
    if (!m_views.contains(command.view_id)) {
        if (send_reply)
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto frames = m_outstanding_frames.find(command.view_id);
    if (frames != m_outstanding_frames.end() && frames->second.erase(command.frame_id) > 0) {
        if (send_reply)
            emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
        return;
    }
    if (send_reply)
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "unknown frame"sv);
}

void BridgeView::emit_current_frame()
{
    auto frame = backing_stores().displayed_frame();
    if (!frame.has_value() || !frame->shared_image_buffer)
        return;
    auto bitmap = frame->shared_image_buffer->bitmap_if_present();
    if (!bitmap)
        return;
    // The compositor may over-allocate backing stores during a resize (for example +256 px on
    // each axis) or retain a larger store after shrinking; `frame->size` is the painted region.
    m_engine.emit_frame_ready(m_bridge_id, *bitmap, frame->size);
}
void BridgeView::did_accept_presented_backing_store(i32, Gfx::IntRect)
{
    if (!should_emit())
        return;
    emit_current_frame();
}
void BridgeView::release_backing_store(i32 bitmap_id)
{
    // Frames are copied synchronously before the view returns from did_accept_presented_backing_store(),
    // so the previous front backing store can go back to the compositor right away.
    ViewImplementation::release_backing_store(bitmap_id);
}


void BridgeEngine::emit_frame_ready(solene_view_id view_id, Gfx::Bitmap const& bitmap, Gfx::IntSize frame_size)
{
    if (!m_callback)
        return;
    int32_t pixel_format = 0;
    switch (bitmap.format()) {
    case Gfx::BitmapFormat::BGRA8888:
        pixel_format = SOLENE_PIXEL_FORMAT_BGRA8888_PREMULTIPLIED;
        break;
    case Gfx::BitmapFormat::BGRx8888:
        pixel_format = SOLENE_PIXEL_FORMAT_BGRX8888;
        break;
    case Gfx::BitmapFormat::RGBA8888:
        pixel_format = SOLENE_PIXEL_FORMAT_RGBA8888_PREMULTIPLIED;
        break;
    case Gfx::BitmapFormat::RGBx8888:
        pixel_format = SOLENE_PIXEL_FORMAT_RGBX8888;
        break;
    default:
        return;
    }

    if (bitmap.width() <= 0 || bitmap.height() <= 0)
        return;
    int painted_width = frame_size.width() > 0 ? std::min(frame_size.width(), bitmap.width()) : bitmap.width();
    int painted_height = frame_size.height() > 0 ? std::min(frame_size.height(), bitmap.height()) : bitmap.height();
    if (painted_width <= 0 || painted_height <= 0)
        return;

    auto const* pixels = bitmap.scanline_u8(0);
    if (!pixels)
        return;
    size_t stride = bitmap.pitch();
    size_t row_bytes = static_cast<size_t>(painted_width) * 4;
    if (stride < row_bytes)
        return;
    size_t pixels_len = static_cast<size_t>(painted_height) * stride;
    if (pixels_len > bitmap.data_size())
        return;

    auto frame_id = m_next_frame_id++;
    m_outstanding_frames[view_id].insert(frame_id);

    solene_event event {};
    event.type = SOLENE_EVENT_FRAME_READY;
    event.u.frame_ready.view_id = view_id;
    event.u.frame_ready.frame_id = frame_id;
    event.u.frame_ready.frame_kind = SOLENE_FRAME_KIND_CPU;
    event.u.frame_ready.reserved = 0;
    event.u.frame_ready.frame.cpu.width = static_cast<uint32_t>(painted_width);
    event.u.frame_ready.frame.cpu.height = static_cast<uint32_t>(painted_height);
    event.u.frame_ready.frame.cpu.stride = static_cast<uint32_t>(stride);
    event.u.frame_ready.frame.cpu.pixel_format = pixel_format;
    event.u.frame_ready.frame.cpu.pixels = pixels;
    event.u.frame_ready.frame.cpu.pixels_len = pixels_len;
    emit(event);
}

}
