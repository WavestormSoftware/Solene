#![allow(unused_imports)]
//! Viewport, native surfaces, frame delivery and GPU/CPU presentation.

use super::*;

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
    let sidebar_w = if !chrome_visible {
        0.0
    } else if config.layout.collapsed {
        SIDEBAR_COLLAPSED
    } else {
        clamp_sidebar_width(config.layout.sidebar_width as f32)
    };
    let toolbar_h = if chrome_visible { TOOLBAR_HEIGHT } else { 0.0 };
    let card_inset = if config.layout.page_card { 2.0 } else { 0.0 };
    let width = (DEFAULT_WINDOW_WIDTH - sidebar_w - card_inset)
        .max(1.0)
        .round() as u32;
    let height = (DEFAULT_WINDOW_HEIGHT - toolbar_h - card_inset)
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

impl State {
    pub(crate) fn active_surface(&self) -> Option<&NativeSurface> {
        let tab = self.browser.active_tab()?;
        let view_id = tab.view?;
        self.surfaces.get(&view_id)
    }

    pub(crate) fn install_render_waker(&mut self, waker: Waker) {
        self.render_waker = Some(waker.clone());
        for surface in self.surfaces.values() {
            surface.set_waker(waker.clone());
        }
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
        let known_tab = self.tab_for_view(view_id).is_some();
        let mut changed = false;
        if let FrameData::Cpu(cpu) = frame {
            if !superseded && known_tab && self.view_is_visible(view_id) {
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
        }
        // Every frame (including hidden, orphan or coalesced ones) needs
        // exactly one release acknowledgement.
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ReleaseFrame {
            request_id,
            view_id,
            frame_id,
        });
        changed
    }

    pub(crate) fn push_resize_to_tab(&mut self, tab: TabId, view_id: ViewId) {
        let request_id = self.next_request();
        let viewport = self.viewport;
        self.view_viewports.insert(view_id, viewport);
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
        self.send_untracked(EngineCommand::Resize {
            request_id,
            view_id,
            viewport,
        });
    }

    pub(crate) fn update_viewport(&mut self, rect: [f32; 4], scale: f32) {
        if !rect[2].is_finite() || !rect[3].is_finite() || rect[2] < 1.0 || rect[3] < 1.0 {
            return;
        }
        let width = rect[2].round().max(1.0) as u32;
        let height = rect[3].round().max(1.0) as u32;
        // Phase 2 supports 1x-2x content scale; clamp larger HiDPI factors
        // until the page viewport can carry them without blurring.
        let scale = if scale.is_finite() {
            scale.clamp(1.0, 2.0)
        } else {
            1.0
        };
        let viewport = ViewportSize::new(width, height, scale);
        if viewport == self.viewport {
            return;
        }
        self.viewport = viewport;
        // Resize only the active tab's view immediately so dragging the window
        // or sidebar does not relayout every background tab on every frame.
        // Hidden tabs catch up in `sync_view_state` when selected.
        if let Some(tab) = self.browser.active_tab()
            && let Some(view_id) = tab.view
        {
            self.push_resize_to_tab(tab.id, view_id);
        }
    }
}
