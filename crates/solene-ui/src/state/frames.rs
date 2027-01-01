//! Viewport, native surfaces, frame delivery and GPU/CPU presentation.

use super::*;
use rune::{El, SurfaceFit};
use std::sync::Mutex;

#[derive(Default)]
pub(crate) struct FrameCallbackQueue {
    inner: Mutex<FrameCallbackQueueInner>,
}

type FrameRelease = (ViewId, solene_core::FrameId);
type FrameFailure = (ViewId, String);

#[derive(Default)]
struct FrameCallbackQueueInner {
    releases: Vec<FrameRelease>,
    failures: Vec<FrameFailure>,
}

impl FrameCallbackQueue {
    #[cfg(target_os = "linux")]
    pub(crate) fn push_release(&self, view_id: ViewId, frame_id: solene_core::FrameId) {
        self.lock().releases.push((view_id, frame_id));
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FrameCallbackQueueInner> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn take(&self) -> (Vec<FrameRelease>, Vec<FrameFailure>) {
        let mut inner = self.lock();
        (
            std::mem::take(&mut inner.releases),
            std::mem::take(&mut inner.failures),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GpuSignature {
    pub(crate) render_node: Option<(u32, u32)>,
    pub(crate) modifiers: Vec<u64>,
}

#[derive(Debug, Default)]
pub(crate) struct GpuDiagnostics {
    pub(crate) configured: bool,
    pub(crate) enabled: bool,
    pub(crate) render_node: Option<(u32, u32)>,
    pub(crate) modifiers: Vec<u64>,
    pub(crate) requested: Option<GpuSignature>,
    pub(crate) frames_dmabuf: u64,
    pub(crate) frames_cpu: u64,
    pub(crate) last_error: Option<String>,
    pub(crate) fallback_views: BTreeSet<ViewId>,
}

pub(crate) struct EnginePlaneRecycler(pub(crate) BufferRecycler);

impl PlaneRecycler for EnginePlaneRecycler {
    fn recycle(&self, planes: [Vec<u8>; 2]) {
        let [plane0, _plane1] = planes;
        if plane0.capacity() > 0 {
            (self.0)(plane0);
        }
    }
}

pub(crate) fn initial_viewport_for_config(config: &Config) -> ViewportSize {
    let chrome_visible = !config.layout.frameless;
    let horizontal_tabs = config.layout.tabs == solene_core::TabsLayout::Horizontal;
    let sidebar_w = if !chrome_visible || horizontal_tabs {
        0.0
    } else if config.layout.collapsed {
        SIDEBAR_COLLAPSED
    } else {
        clamp_sidebar_width(config.layout.sidebar_width as f32)
    };
    let toolbar_h = if chrome_visible { TOOLBAR_HEIGHT } else { 0.0 };
    let tab_bar_h = if chrome_visible && horizontal_tabs {
        crate::parts::tabs::TAB_BAR_HEIGHT
    } else {
        0.0
    };
    let [top, right, bottom, left] = crate::parts::page::insets(&config.layout);
    let width = (DEFAULT_WINDOW_WIDTH - sidebar_w - left - right)
        .max(1.0)
        .round() as u32;
    let height = (DEFAULT_WINDOW_HEIGHT - toolbar_h - tab_bar_h - top - bottom)
        .max(1.0)
        .round() as u32;
    ViewportSize::new(width, height, 1.0)
}

pub(crate) fn cpu_frame_to_byte_frame(cpu: CpuFrame) -> (ByteFrame, u32) {
    let CpuFrame {
        width,
        height,
        stride,
        format,
        mut pixels,
    } = cpu;
    let format = match format {
        PixelFormat::Bgra8888Premultiplied => Format::Bgra,
        PixelFormat::Bgrx8888 => Format::Bgrx,
        PixelFormat::Rgbx8888 => Format::Rgbx,
        PixelFormat::Rgba8888Premultiplied => {
            // Rune's CPU NativeSurface has no RGBA8888 format; swizzle each
            // row from RGBA to BGRA, respecting any row padding in `stride`.
            let row_bytes = width as usize * 4;
            let stride = stride as usize;
            for row in 0..height as usize {
                let start = row.saturating_mul(stride);
                let Some(row_pixels) = pixels.get_mut(start..start.saturating_add(row_bytes))
                else {
                    break;
                };
                for pixel in row_pixels.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            Format::Bgra
        }
    };
    (
        ByteFrame::new(
            width,
            height,
            format,
            ColorInfo::default(),
            [pixels, Vec::new()],
        ),
        stride,
    )
}

#[cfg(target_os = "linux")]
fn render_node_major_minor(path: &str) -> Option<(u32, u32)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path).ok()?;
    let device = metadata.rdev();
    // Linux gnu_dev_major / gnu_dev_minor encoding.
    let major = (((device >> 8) & 0xfff) | ((device >> 32) & !0xfff)) as u32;
    let minor = ((device & 0xff) | ((device >> 12) & !0xff)) as u32;
    (major != 0 || minor != 0).then_some((major, minor))
}

impl State {
    pub(crate) fn surface_of(&self, view_id: ViewId) -> Option<&NativeSurface> {
        self.surfaces.get(&view_id)
    }

    /// Shows the page of a view in `element`. Without a graphics chip Rune
    /// leaves surfaces blank, so then it is a plain image.
    pub(crate) fn show_page(&self, element: El, view_id: ViewId) -> El {
        match (
            self.surfaces.get(&view_id),
            self.plain_pictures.get(&view_id),
        ) {
            (_, Some(picture)) if self.software.get() => element.pixels(picture),
            (Some(surface), _) => element.native_surface(surface, SurfaceFit::Stretch),
            (None, _) => element,
        }
    }

    /// Keeps a copy for [`Self::show_page`].
    fn keep_plain_picture(&mut self, view_id: ViewId, frame: &CpuFrame) {
        self.plain_pictures
            .retain(|view_id, _| self.surfaces.contains_key(view_id));
        let (width, height) = (frame.width as usize, frame.height as usize);
        let swapped = !matches!(
            frame.format,
            PixelFormat::Rgba8888Premultiplied | PixelFormat::Rgbx8888
        );
        let mut pixels = Vec::with_capacity(width * height * 4);
        for row in frame.pixels.chunks(frame.stride as usize).take(height) {
            for &[a, b, c, _] in row.as_chunks::<4>().0.iter().take(width) {
                pixels.extend(if swapped {
                    [c, b, a, 255]
                } else {
                    [a, b, c, 255]
                });
            }
        }
        let picture = self.plain_pictures.entry(view_id).or_default();
        picture.set(frame.width, frame.height, pixels);
    }

    /// The last size a view was given.
    pub(crate) fn told_size(&self, view_id: ViewId) -> Option<ViewportSize> {
        self.view_viewports.get(&view_id).copied()
    }

    pub(crate) fn install_render_waker(&mut self, waker: Waker) {
        self.render_waker = Some(waker.clone());
        for surface in self.surfaces.values() {
            surface.set_waker(waker.clone());
        }
    }

    /// Draws the window again when work on another thread is done.
    pub(crate) fn waker(&self) -> Option<Waker> {
        self.render_waker.clone()
    }

    pub(crate) fn surface_for_view(&mut self, view_id: ViewId) -> &NativeSurface {
        let surface = self.surfaces.entry(view_id).or_default();
        if let Some(waker) = &self.render_waker {
            surface.set_waker(waker.clone());
        }
        surface
    }

    pub(crate) fn recycle_cpu_buffer(&self, pixels: Vec<u8>) {
        if let Some(recycler) = &self.buffer_recycler
            && pixels.capacity() > 0
        {
            recycler(pixels);
        }
    }

    pub(crate) fn handle_frame_ready(
        &mut self,
        view_id: ViewId,
        frame_id: solene_core::FrameId,
        frame: FrameData,
        superseded: bool,
    ) -> bool {
        match &frame {
            FrameData::Cpu(cpu) => self.page_picture(view_id, cpu.width, cpu.height),
            FrameData::DmaBuf(buffer) => {
                self.page_picture(view_id, buffer.painted_width, buffer.painted_height);
            }
        }
        let is_tab = self.tab_for_view(view_id).is_some();
        // Extension popup/sidebar views may paint before the ExtensionsState
        // event names them; keep their frames so a static popup does not stay
        // blank forever. Background tab frames still wait for their tab.
        let allowed = if is_tab {
            self.view_is_visible(view_id)
        } else {
            self.window_visible && (self.extensions.is_aux_view(view_id) || self.extensions.started)
        };
        let mut changed = false;
        match frame {
            FrameData::Cpu(cpu) => {
                self.gpu.frames_cpu += 1;
                if !superseded && allowed {
                    self.note_picture(view_id, &cpu);
                    if self.software.get() {
                        self.keep_plain_picture(view_id, &cpu);
                    }
                    let packed = cpu.width.saturating_mul(4) == cpu.stride;
                    let (byte_frame, stride) = cpu_frame_to_byte_frame(cpu);
                    let recycler = self.plane_recycler.clone();
                    let surface = self.surface_for_view(view_id);
                    let result = match (packed, recycler) {
                        (true, Some(recycler)) => {
                            surface.push_bytes_with_recycler(byte_frame, frame_id.get(), recycler)
                        }
                        (true, None) => surface.push_bytes(byte_frame, frame_id.get()),
                        (false, Some(recycler)) => surface.push_strided_bytes_with_recycler(
                            byte_frame.with_stride_bytes(stride as usize),
                            frame_id.get(),
                            recycler,
                        ),
                        (false, None) => surface.push_strided_bytes(
                            byte_frame.with_stride_bytes(stride as usize),
                            frame_id.get(),
                        ),
                    };
                    changed = result.is_ok();
                    if let Err(error) = result {
                        eprintln!("solene: failed to present page frame: {error}");
                    }
                } else {
                    // Hidden, orphan or superseded frame: skip swizzling/upload and
                    // return the pixel buffer to the engine pool right away.
                    self.recycle_cpu_buffer(cpu.pixels);
                }
                // CPU frames are copied or dropped before this point, so the
                // engine's backing store can be released immediately.
                self.send_frame_release(view_id, frame_id);
            }
            FrameData::DmaBuf(dmabuf) => {
                self.gpu.frames_dmabuf += 1;
                let mut release_immediately = true;
                let in_cpu_fallback = self.gpu.fallback_views.contains(&view_id);
                if !superseded && allowed && !in_cpu_fallback {
                    match self.build_dmabuf_video_frame(dmabuf, view_id, frame_id) {
                        Ok(video_frame) => {
                            // The VideoFrame owns release from here on until
                            // both NativeSurface and any in-flight GPU work
                            // drop their strong reference.
                            release_immediately = false;
                            let surface = self.surface_for_view(view_id);
                            surface.push_video_frame(&video_frame);
                            changed = true;
                            if let Some(error) = surface.last_error() {
                                self.gpu.last_error = Some(error);
                            }
                            self.picture_changed(view_id);
                        }
                        Err(error) => {
                            eprintln!("solene: invalid dma-buf frame: {error}");
                            self.gpu.last_error = Some(error);
                            self.request_cpu_fallback(view_id);
                            changed = true;
                        }
                    }
                }
                if release_immediately {
                    self.send_frame_release(view_id, frame_id);
                }
            }
        }
        changed
    }

    pub(crate) fn send_frame_release(&mut self, view_id: ViewId, frame_id: solene_core::FrameId) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ReleaseFrame {
            request_id,
            view_id,
            frame_id,
        });
    }

    #[cfg(target_os = "linux")]
    fn build_dmabuf_video_frame(
        &self,
        frame: solene_engine::DmaBufFrame,
        view_id: ViewId,
        frame_id: solene_core::FrameId,
    ) -> Result<rune::VideoFrame, String> {
        use rune::native_surface::linux::{Dmabuf, DmabufBuffer, DmabufPlane as RuneDmabufPlane};

        let solene_engine::DmaBufFrame {
            width,
            height,
            painted_width,
            painted_height,
            drm_format,
            modifier,
            objects,
            planes,
        } = frame;
        if width == 0 || height == 0 || painted_width == 0 || painted_height == 0 {
            return Err("empty dma-buf frame".to_string());
        }
        if painted_width > width || painted_height > height {
            return Err(format!(
                "dma-buf painted size {painted_width}x{painted_height} exceeds buffer {width}x{height}"
            ));
        }
        if planes.is_empty() {
            return Err("dma-buf frame has no planes".to_string());
        }
        let mut rune_planes = Vec::with_capacity(planes.len());
        for plane in planes {
            let object = objects
                .get(plane.object_index as usize)
                .ok_or_else(|| "dma-buf plane references a missing object".to_string())?;
            let fd = object
                .try_clone()
                .map_err(|error| format!("could not duplicate dma-buf fd: {error}"))?;
            rune_planes.push(RuneDmabufPlane {
                fd,
                offset: plane.offset,
                stride: plane.pitch,
                modifier,
            });
        }
        // Import at the buffer's full allocated size so pitch and DRM modifier
        // always match the backing allocation, then attach a clean-aperture crop
        // when the painted viewport is smaller than the allocated buffer.
        let buffer = DmabufBuffer::from_planes(rune_planes, [width, height], drm_format)?;
        let gpu_frame = rune::native_surface::GpuFrame::from_dmabuf(Dmabuf::new(Arc::new(buffer)));
        let mut builder = rune::VideoFrame::builder_from_gpu(gpu_frame, frame_id.get())
            .map_err(|error| error.to_string())?;
        if painted_width < width || painted_height < height {
            let right_inset = width - painted_width;
            let bottom_inset = height - painted_height;
            builder = builder
                .crop_insets(0, 0, right_inset, bottom_inset)
                .map_err(|error| error.to_string())?;
        }
        let queue = Arc::clone(&self.frame_callbacks);
        let waker = self.render_waker.clone();
        Ok(builder
            .on_release(move || {
                queue.push_release(view_id, frame_id);
                if let Some(waker) = &waker {
                    waker();
                }
            })
            .build())
    }

    #[cfg(not(target_os = "linux"))]
    fn build_dmabuf_video_frame(
        &self,
        _frame: solene_engine::DmaBufFrame,
        _view_id: ViewId,
        _frame_id: solene_core::FrameId,
    ) -> Result<rune::VideoFrame, String> {
        Err("dma-buf frames are only supported on Linux".to_string())
    }

    pub(crate) fn drain_frame_callbacks(&mut self) -> bool {
        let (releases, failures) = self.frame_callbacks.take();
        let mut changed = false;
        for (view_id, message) in failures {
            self.gpu.last_error = Some(message);
            changed |= self.request_cpu_fallback(view_id);
        }
        for (view_id, frame_id) in releases {
            self.send_frame_release(view_id, frame_id);
            changed = true;
        }
        if self.gpu.enabled {
            let errors: Vec<(ViewId, String)> = self
                .surfaces
                .iter()
                .filter_map(|(view_id, surface)| {
                    surface.last_error().map(|error| (*view_id, error))
                })
                .collect();
            for (view_id, error) in errors {
                self.gpu.last_error = Some(error);
                let newly_fallback = self.request_cpu_fallback(view_id);
                if newly_fallback {
                    changed = true;
                }
                if let Some(surface) = self.surfaces.get(&view_id) {
                    surface.clear();
                    // `clear()` does not reset `last_error`; without this the
                    // error loop would clear every fresh CPU frame forever.
                    surface.set_error(None);
                }
            }
        }
        changed
    }

    pub(crate) fn request_cpu_fallback(&mut self, view_id: ViewId) -> bool {
        if !self.gpu.fallback_views.insert(view_id) {
            return false;
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::SetViewCpuFrames {
            request_id,
            view_id,
            use_cpu: true,
        });
        true
    }

    pub(crate) fn force_cpu_for_all_views(&mut self) -> bool {
        if !self.gpu.enabled {
            return false;
        }
        let mut views = self.views_in_tabs();
        for view_id in self.extensions.aux_view_ids() {
            if !views.contains(&view_id) {
                views.push(view_id);
            }
        }
        let mut changed = false;
        for view_id in views {
            if self.gpu.fallback_views.insert(view_id) {
                let request_id = self.next_request();
                self.send_untracked(EngineCommand::SetViewCpuFrames {
                    request_id,
                    view_id,
                    use_cpu: true,
                });
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn retry_gpu_all_views(&mut self) -> bool {
        if !self.gpu.enabled {
            return false;
        }
        let mut views = self.views_in_tabs();
        for view_id in self.extensions.aux_view_ids() {
            if !views.contains(&view_id) {
                views.push(view_id);
            }
        }
        let was_fallback = !self.gpu.fallback_views.is_empty();
        self.gpu.fallback_views.clear();
        self.gpu.last_error = None;
        let mut changed = was_fallback;
        for view_id in views {
            // A failed import leaves `last_error` on the surface until the next
            // successful import; replace the surface so a retry starts clean and
            // does not immediately fall back on the stale error.
            if self
                .surfaces
                .get(&view_id)
                .is_some_and(|surface| surface.last_error().is_some())
            {
                self.surfaces.remove(&view_id);
            }
            let request_id = self.next_request();
            self.send_untracked(EngineCommand::SetViewCpuFrames {
                request_id,
                view_id,
                use_cpu: false,
            });
            changed = true;
        }
        changed
    }

    #[cfg(target_os = "linux")]
    fn runtime_gpu_signature() -> Option<GpuSignature> {
        // Ladybird exports VK_FORMAT_B8G8R8A8_UNORM backing stores as
        // DRM_FORMAT_ARGB8888 ('AR24'). Only advertise modifiers that Rune's
        // Vulkan device supports for ARGB8888 so the compositor never picks a
        // modifier valid only for another format.
        const DRM_FORMAT_ARGB8888: u32 = 0x3432_5241;
        let target = rune::native_surface::linux::import_target()?;
        let mut modifiers = Vec::new();
        for (fourcc, modifier) in rune::native_surface::linux::import_formats() {
            if fourcc != DRM_FORMAT_ARGB8888
                || modifier == u64::MAX
                || modifiers.contains(&modifier)
            {
                continue;
            }
            modifiers.push(modifier);
        }
        if modifiers.is_empty() {
            return None;
        }
        let render_node = target
            .render_node
            .as_deref()
            .and_then(render_node_major_minor);
        Some(GpuSignature {
            render_node,
            modifiers,
        })
    }

    #[cfg(not(target_os = "linux"))]
    fn runtime_gpu_signature() -> Option<GpuSignature> {
        None
    }

    pub(crate) fn sync_presentation_gpu(&mut self) -> bool {
        if !self.engine.capabilities().dmabuf_frames {
            return false;
        }
        let Some(signature) = Self::runtime_gpu_signature() else {
            return false;
        };
        if self.gpu.requested.as_ref() == Some(&signature) {
            return false;
        }
        self.gpu.requested = Some(signature.clone());
        self.gpu.configured = true;
        self.gpu.enabled = true;
        self.gpu.render_node = signature.render_node;
        self.gpu.modifiers = signature.modifiers.clone();
        self.gpu.fallback_views.clear();
        self.gpu.last_error = None;
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ConfigurePresentationGpu {
            request_id,
            render_node: signature.render_node,
            modifiers: signature.modifiers,
            enable: true,
        });
        true
    }

    pub(crate) fn push_resize_to_tab(&mut self, tab: TabId, view_id: ViewId) {
        let request_id = self.next_request();
        let viewport = self.page_size(tab).unwrap_or(self.viewport);
        self.view_viewports.insert(view_id, viewport);
        self.page_was_told(view_id, viewport);
        self.send_tracked(
            request_id,
            tab,
            PendingKind::Other,
            EngineCommand::Resize {
                request_id,
                view_id,
                viewport,
            },
        );
    }

    pub(crate) fn push_resize_to_view(&mut self, view_id: ViewId, viewport: ViewportSize) {
        let request_id = self.next_request();
        self.view_viewports.insert(view_id, viewport);
        self.page_was_told(view_id, viewport);
        self.send_untracked(EngineCommand::Resize {
            request_id,
            view_id,
            viewport,
        });
    }

    #[cfg(test)]
    pub(crate) fn update_viewport(&mut self, rect: [f32; 4], scale: f32) {
        if let Some(size) = crate::parts::page::viewport_of(rect, scale) {
            self.set_viewport(size);
        }
    }

    pub(crate) fn set_viewport(&mut self, viewport: ViewportSize) {
        if viewport == self.viewport {
            return;
        }
        self.viewport = viewport;
        // Only the active tab's view hears it now, so dragging the window does
        // not lay out every background tab on every frame. Hidden tabs and the
        // halves of a split catch up in `sync_view_state`.
        if let Some(tab) = self.browser.active_tab()
            && let Some(view_id) = tab.view
            && self.split_half(tab.id).is_none()
        {
            self.push_resize_to_tab(tab.id, view_id);
        }
    }
}
