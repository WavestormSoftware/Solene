#include "bridge_internal.h"

#include <algorithm>
#ifdef USE_VULKAN_DMABUF_IMAGES
#    include <libdrm/drm_fourcc.h>
#endif

namespace solene {

void BridgeEngine::handle(commands::ReleaseFrame const& command)
{
    // Also those of a view that is closed already, which `view_for` no longer knows.
    if (!find_bridge_view(command.view_id)) {
        reply_error(command, Failure::InvalidView, "unknown view"sv);
        return;
    }
    if (!release_frame(command.view_id, command.frame_id)) {
        reply_error(command, Failure::InvalidRequest, "unknown frame"sv);
        return;
    }
    reply_ok(command);
}

bool BridgeEngine::release_frame(u64 view_id, u64 frame_id)
{
    if (auto* view = find_bridge_view(view_id))
        view->forget_frames_of_another_page();

    auto frames = m_outstanding_frames.find(view_id);
    if (frames == m_outstanding_frames.end() || frames->second.erase(frame_id) == 0)
        return false;

    auto entry = m_frame_info.find(frame_id);
    if (entry == m_frame_info.end())
        return true;
    auto info = entry->second;
    m_frame_info.erase(entry);
    if (!info.bitmap_id.has_value())
        return true;
    auto bitmap_id = *info.bitmap_id;

    auto refs = m_bitmap_frame_refs.find(info.view_id);
    if (refs == m_bitmap_frame_refs.end())
        return true;
    auto bitmap = refs->second.find(bitmap_id);
    if (bitmap == refs->second.end() || --bitmap->second > 0)
        return true;
    refs->second.erase(bitmap);

    // The page gave this backing store back while the host still read it.
    auto deferred = m_deferred_bitmap_releases.find(info.view_id);
    if (deferred != m_deferred_bitmap_releases.end() && deferred->second.erase(bitmap_id) > 0) {
        if (auto* view = find_bridge_view(info.view_id))
            view->release_backing_store_now(bitmap_id);
    }
    return true;
}

void BridgeEngine::defer_or_release_backing_store(BridgeView& view, i32 bitmap_id)
{
    // Stores count from 0.
    if (bitmap_id < 0) {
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

void BridgeEngine::clear_view_frame_accounting(u64 view_id)
{
    m_bitmap_frame_refs.erase(view_id);
    m_deferred_bitmap_releases.erase(view_id);
    for (auto& [frame_id, info] : m_frame_info) {
        (void)frame_id;
        if (info.view_id == view_id)
            info.bitmap_id.clear();
    }
}

// Backing stores have the same numbers in every page. A frame of the page before keeps its own memory alive.
void BridgeView::forget_frames_of_another_page()
{
    auto context = compositor_context_id_of_display_page();
    if (m_frames_context == context)
        return;
    m_frames_context = context;
    m_engine.clear_view_frame_accounting(m_bridge_id);
}

void BridgeView::emit_current_frame()
{
    forget_frames_of_another_page();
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
    forget_frames_of_another_page();
    m_engine.defer_or_release_backing_store(*this, bitmap_id);
}

void BridgeView::release_backing_store_now(i32 bitmap_id)
{
    ViewImplementation::release_backing_store(bitmap_id);
}

void BridgeEngine::emit_frame_ready(u64 view_id, Gfx::Bitmap const& bitmap, Gfx::IntSize frame_size)
{
    if (!m_callback)
        return;
    protocol::PixelFormat format;
    switch (bitmap.format()) {
    case Gfx::BitmapFormat::BGRA8888:
        format = protocol::PixelFormat::Bgra8888Premultiplied;
        break;
    case Gfx::BitmapFormat::BGRx8888:
        format = protocol::PixelFormat::Bgrx8888;
        break;
    case Gfx::BitmapFormat::RGBA8888:
        format = protocol::PixelFormat::Rgba8888Premultiplied;
        break;
    case Gfx::BitmapFormat::RGBx8888:
        format = protocol::PixelFormat::Rgbx8888;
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

    protocol::CpuFrame frame {
        .width = static_cast<u32>(painted_width),
        .height = static_cast<u32>(painted_height),
        .stride = static_cast<u32>(stride),
        .format = format,
    };
    emit(events::FrameReady { .view_id = view_id, .frame_id = frame_id, .frame = { protocol::FrameData::Cpu { frame } } },
        { .pixels = { pixels, pixels_len } });
}

#ifdef USE_VULKAN_DMABUF_IMAGES
void BridgeEngine::emit_frame_ready_dmabuf(u64 view_id, Gfx::LinuxDmaBufHandle const& dmabuf, Gfx::IntSize frame_size, Optional<i32> bitmap_id)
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

    Array<int, Gfx::LinuxDmaBufHandle::MAXIMUM_PLANE_COUNT> fds;
    for (size_t i = 0; i < dmabuf.objects.size(); ++i) {
        int fd = dmabuf.objects[i].fd();
        if (fd < 0)
            return;
        fds[i] = fd;
    }
    Vector<protocol::DmaBufPlane> planes;
    for (auto const& plane : dmabuf.planes) {
        if (plane.object_index >= dmabuf.objects.size())
            return;
        planes.append({ .object_index = plane.object_index, .offset = plane.offset, .pitch = plane.pitch });
    }

    auto frame_id = m_next_frame_id++;
    m_outstanding_frames[view_id].insert(frame_id);
    m_frame_info.emplace(frame_id, GpuFrameInfo { view_id, bitmap_id });
    if (bitmap_id.has_value())
        ++m_bitmap_frame_refs[view_id][*bitmap_id];

    // Import MUST use the buffer's full allocated size because pitch and
    // DRM format modifier belong to the allocation; pass painted_width/height
    // separately so the UI crops to the painted viewport region when drawing.
    protocol::DmaBufFrame frame {
        .width = static_cast<u32>(dmabuf.size.width()),
        .height = static_cast<u32>(dmabuf.size.height()),
        .painted_width = static_cast<u32>(painted_width),
        .painted_height = static_cast<u32>(painted_height),
        .drm_format = dmabuf.drm_format,
        .modifier = dmabuf.modifier,
        .planes = move(planes),
    };
    emit(events::FrameReady { .view_id = view_id, .frame_id = frame_id, .frame = { protocol::FrameData::DmaBuf { move(frame) } } },
        { .fds = fds.span().slice(0, dmabuf.objects.size()) });
}
#endif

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

void BridgeEngine::handle(commands::ConfigurePresentationGpu const& command)
{
    configure_gpu(command.enable, command.render_node.value_or({ 0, 0 }), command.modifiers);
    for (auto const& entry : m_views) {
        if (entry.second)
            entry.second->set_presents_from_cpu_memory(!m_gpu_enabled);
    }
    reply_ok(command);
}

void BridgeEngine::configure_gpu(bool enable, Array<u32, 2> render_node, Vector<u64> modifiers)
{
    m_has_render_node = render_node[0] != 0 || render_node[1] != 0;
    m_render_node = { render_node[0], render_node[1] };
    m_presentation_modifiers = move(modifiers);
    m_gpu_enabled = enable && !m_presentation_modifiers.is_empty();
}

void BridgeEngine::handle(commands::SetViewCpuFrames const& command)
{
    auto* view = view_for(command);
    if (!view)
        return;
    bool use_cpu = command.use_cpu || !m_gpu_enabled;
    view->set_presents_from_cpu_memory(use_cpu);
    view->request_repaint_from_host();
    if (view->should_emit())
        view->emit_current_frame();
    reply_ok(command);
}

}
