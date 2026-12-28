#include "bridge_internal.h"

#include <algorithm>
#include <libdrm/drm_fourcc.h>

namespace solene {

void BridgeEngine::handle_release_frame(Command const& command, bool send_reply)
{
    if (!m_views.contains(command.view_id)) {
        if (send_reply)
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    auto frames = m_outstanding_frames.find(command.view_id);
    if (frames == m_outstanding_frames.end() || frames->second.erase(command.frame_id) == 0) {
        if (send_reply)
            emit_reply(command.request_id, SOLENE_STATUS_INVALID_REQUEST, command.view_id, 0, "unknown frame"sv);
        return;
    }

    auto info = m_frame_info.find(command.frame_id);
    if (info != m_frame_info.end()) {
        auto frame_info = info->second;
        m_frame_info.erase(info);
        if (frame_info.bitmap_id.has_value()) {
            auto view_id = frame_info.view_id;
            auto bitmap_id = *frame_info.bitmap_id;
            bool release_now = false;
            auto refs = m_bitmap_frame_refs.find(view_id);
            if (refs != m_bitmap_frame_refs.end()) {
                auto bitmap = refs->second.find(bitmap_id);
                if (bitmap != refs->second.end()) {
                    if (--bitmap->second <= 0) {
                        refs->second.erase(bitmap);
                        auto deferred = m_deferred_bitmap_releases.find(view_id);
                        if (deferred != m_deferred_bitmap_releases.end() && deferred->second.erase(bitmap_id) > 0)
                            release_now = true;
                    }
                }
            }
            if (release_now) {
                if (auto view = m_views.contains(view_id) ? m_views.at(view_id).get() : nullptr)
                    view->release_backing_store_now(bitmap_id);
            }
        }
    }

    if (send_reply)
        emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

void BridgeEngine::defer_or_release_backing_store(BridgeView& view, i32 bitmap_id)
{
    if (bitmap_id <= 0) {
        view.release_backing_store_now(bitmap_id);
        return;
    }
    auto view_id = view.bridge_id();
    auto refs = m_bitmap_frame_refs.find(view_id);
    if (refs != m_bitmap_frame_refs.end()) {
        auto bitmap = refs->second.find(bitmap_id);
        if (bitmap != refs->second.end() && bitmap->second > 0) {
            // Something the host still reads points at this store: keep it until
            // the host releases every frame that references it.
            m_deferred_bitmap_releases[view_id].insert(bitmap_id);
            return;
        }
    }
    view.release_backing_store_now(bitmap_id);
}

void BridgeEngine::clear_view_frame_accounting(solene_view_id view_id)
{
    m_bitmap_frame_refs.erase(view_id);
    m_deferred_bitmap_releases.erase(view_id);
    for (auto& [frame_id, info] : m_frame_info) {
        (void)frame_id;
        if (info.view_id == view_id)
            info.bitmap_id.clear();
    }
}

void BridgeView::emit_current_frame()
{
    auto frame = backing_stores().displayed_frame();
    if (!frame.has_value() || !frame->shared_image_buffer)
        return;

#ifdef USE_VULKAN_DMABUF_IMAGES
    if (m_engine.gpu_frames_enabled() && !m_presents_from_cpu_memory) {
        if (auto const* dmabuf = frame->shared_image_buffer->linux_dmabuf_handle()) {
            m_engine.emit_frame_ready_dmabuf(m_bridge_id, *dmabuf, frame->size, frame->bitmap_id);
            return;
        }
    }
#endif

    auto bitmap = frame->shared_image_buffer->bitmap_if_present();
    if (bitmap)
        m_engine.emit_frame_ready(m_bridge_id, *bitmap, frame->size);
}

void BridgeView::did_accept_presented_backing_store(i32, Gfx::IntRect)
{
    if (m_suppress_bootstrap_frames)
        return;
    if (!should_emit())
        return;
    emit_current_frame();
}

void BridgeView::release_backing_store(i32 bitmap_id)
{
    m_engine.defer_or_release_backing_store(*this, bitmap_id);
}

void BridgeView::release_backing_store_now(i32 bitmap_id)
{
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
    m_frame_info.emplace(frame_id, GpuFrameInfo { view_id, {} });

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

void BridgeEngine::emit_frame_ready_dmabuf(solene_view_id view_id, Gfx::LinuxDmaBufHandle const& dmabuf, Gfx::IntSize frame_size, Optional<i32> bitmap_id)
{
    if (!m_callback)
        return;
    if (dmabuf.size.width() <= 0 || dmabuf.size.height() <= 0)
        return;
    // Like the CPU frame path, emit only the painted viewport region even when
    // the compositor over-allocated or retained a larger backing store.
    int painted_width = dmabuf.size.width();
    int painted_height = dmabuf.size.height();
    if (frame_size.width() > 0)
        painted_width = std::min(painted_width, frame_size.width());
    if (frame_size.height() > 0)
        painted_height = std::min(painted_height, frame_size.height());
    if (painted_width <= 0 || painted_height <= 0)
        return;
    if (dmabuf.objects.is_empty() || dmabuf.objects.size() > Gfx::LinuxDmaBufHandle::MAXIMUM_PLANE_COUNT)
        return;
    if (dmabuf.planes.is_empty() || dmabuf.planes.size() > Gfx::LinuxDmaBufHandle::MAXIMUM_PLANE_COUNT)
        return;
    if (dmabuf.modifier == DRM_FORMAT_MOD_INVALID)
        return;

    int32_t fds[Gfx::LinuxDmaBufHandle::MAXIMUM_PLANE_COUNT];
    for (size_t i = 0; i < dmabuf.objects.size(); ++i) {
        int fd = dmabuf.objects[i].fd();
        if (fd < 0)
            return;
        fds[i] = static_cast<int32_t>(fd);
    }
    solene_dmabuf_plane planes[Gfx::LinuxDmaBufHandle::MAXIMUM_PLANE_COUNT];
    for (size_t i = 0; i < dmabuf.planes.size(); ++i) {
        auto const& plane = dmabuf.planes[i];
        if (plane.object_index >= dmabuf.objects.size())
            return;
        planes[i].object_index = plane.object_index;
        planes[i].offset = plane.offset;
        planes[i].pitch = plane.pitch;
    }

    auto frame_id = m_next_frame_id++;
    m_outstanding_frames[view_id].insert(frame_id);
    m_frame_info.emplace(frame_id, GpuFrameInfo { view_id, bitmap_id });
    if (bitmap_id.has_value())
        ++m_bitmap_frame_refs[view_id][*bitmap_id];

    solene_event event {};
    event.type = SOLENE_EVENT_FRAME_READY;
    event.u.frame_ready.view_id = view_id;
    event.u.frame_ready.frame_id = frame_id;
    event.u.frame_ready.frame_kind = SOLENE_FRAME_KIND_DMABUF;
    event.u.frame_ready.reserved = 0;
    // Import MUST use the buffer's full allocated size because pitch and
    // DRM format modifier belong to the allocation; pass painted_width/height
    // separately so the UI crops to the painted viewport region when drawing.
    event.u.frame_ready.frame.dmabuf.width = static_cast<uint32_t>(dmabuf.size.width());
    event.u.frame_ready.frame.dmabuf.height = static_cast<uint32_t>(dmabuf.size.height());
    event.u.frame_ready.frame.dmabuf.drm_format = dmabuf.drm_format;
    event.u.frame_ready.frame.dmabuf.object_count = static_cast<uint32_t>(dmabuf.objects.size());
    event.u.frame_ready.frame.dmabuf.modifier = dmabuf.modifier;
    event.u.frame_ready.frame.dmabuf.object_fds = fds;
    event.u.frame_ready.frame.dmabuf.planes = planes;
    event.u.frame_ready.frame.dmabuf.plane_count = static_cast<uint32_t>(dmabuf.planes.size());
    event.u.frame_ready.frame.dmabuf.reserved = 0;
    event.u.frame_ready.frame.dmabuf.painted_width = static_cast<uint32_t>(painted_width);
    event.u.frame_ready.frame.dmabuf.painted_height = static_cast<uint32_t>(painted_height);
    emit(event);
}

Optional<Gfx::DrmRenderNode> BridgeEngine::presentation_render_node() const
{
    if (!m_has_render_node)
        return {};
    return m_render_node;
}

Vector<u64> BridgeEngine::presentation_drm_format_modifiers() const
{
    return m_presentation_modifiers;
}

void BridgeEngine::handle_configure_presentation_gpu(Command const& command)
{
    m_has_render_node = command.render_node_major != 0 || command.render_node_minor != 0;
    m_render_node = { command.render_node_major, command.render_node_minor };
    m_presentation_modifiers.clear();
    for (auto modifier : command.presentation_modifiers)
        m_presentation_modifiers.append(modifier);
    m_gpu_enabled = command.flag != 0 && !m_presentation_modifiers.is_empty();
    for (auto const& entry : m_views) {
        if (entry.second)
            entry.second->set_presents_from_cpu_memory(!m_gpu_enabled);
    }
    emit_reply(command.request_id, SOLENE_STATUS_OK);
}

void BridgeEngine::handle_set_view_cpu_frames(Command const& command)
{
    auto* view = m_views.contains(command.view_id) ? m_views.at(command.view_id).get() : nullptr;
    if (!view) {
        emit_reply(command.request_id, SOLENE_STATUS_INVALID_VIEW, command.view_id, 0, "unknown view"sv);
        return;
    }
    bool use_cpu = command.flag != 0 || !m_gpu_enabled;
    view->set_presents_from_cpu_memory(use_cpu);
    view->request_repaint_from_host();
    if (view->should_emit())
        view->emit_current_frame();
    emit_reply(command.request_id, SOLENE_STATUS_OK, command.view_id);
}

}
