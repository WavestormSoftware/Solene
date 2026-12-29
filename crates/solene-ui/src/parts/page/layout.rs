//! How big a page is, and when the engine hears about it.
//!
//! Layout reports where things come to rest, never a step of an animation. A
//! change by hand (dragging the sidebar or the split) goes to the engine when
//! the button is released. While the window itself changes size the page
//! follows, at most thirty times a second.

use std::collections::VecDeque;
use std::time::Duration;

use rune::Tx;
use solene_core::{TabId, ViewId};
use solene_engine::ViewportSize;

use super::split;
use crate::state::State;

const WINDOW_STEP: f64 = 1.0 / 30.0;
/// After this long without a change the window has its size.
const WINDOW_REST: f64 = 0.2;
const HOLD_CHECK: Duration = Duration::from_millis(30);
/// Pictures of an older size can still be on their way.
const SIZES_KEPT: usize = 8;

#[derive(Default)]
pub(crate) struct Layout {
    /// Someone is dragging a border; the end size isn't known yet.
    held: bool,
    /// The whole area for pages, as measured but not yet passed on.
    full: Option<ViewportSize>,
    halves: [Option<ViewportSize>; 2],
    /// What the halves of the split were told.
    pub(super) sizes: [Option<ViewportSize>; 2],
    pub(super) rects: [Option<[f32; 4]>; 2],
    window: (f32, f32),
    window_moved: Option<f64>,
    applied: Option<f64>,
    /// Sizes in device pixels that each view was told, newest last.
    told: std::collections::HashMap<ViewId, VecDeque<[u32; 2]>>,
    /// Views whose picture doesn't match any size they were told.
    scaled: std::collections::HashSet<ViewId>,
}

fn device(size: ViewportSize) -> [u32; 2] {
    [size.width, size.height].map(|side| (side as f32 * size.scale).round() as u32)
}

pub(crate) fn viewport_of(rect: [f32; 4], scale: f32) -> Option<ViewportSize> {
    let [_, _, w, h] = rect;
    if !w.is_finite() || !h.is_finite() || w < 1.0 || h < 1.0 {
        return None;
    }
    // Fractional and high scales pass through, so pages stay sharp.
    let scale = if scale.is_finite() {
        scale.clamp(1.0, 4.0)
    } else {
        1.0
    };
    Some(ViewportSize::new(w.round() as u32, h.round() as u32, scale))
}

impl State {
    /// The area for pages came to rest somewhere.
    pub(super) fn pages_measured(
        &mut self,
        rect: [f32; 4],
        scale: f32,
        window: (f32, f32),
        tx: &mut Tx,
    ) {
        let Some(size) = viewport_of(rect, scale) else {
            return;
        };
        let now = tx.clock();
        let layout = &mut self.parts.page.layout;
        if layout.window != window {
            if layout.window != (0.0, 0.0) {
                layout.window_moved = Some(now);
            }
            layout.window = window;
        }
        layout.full = Some(size);
        self.parts.page.split.room = rect[2] >= split::ROOM && split::window_has_room(window.0);
        self.apply_sizes(now, tx);
    }

    pub(super) fn half_measured(&mut self, half: usize, rect: [f32; 4], scale: f32, tx: &mut Tx) {
        let layout = &mut self.parts.page.layout;
        layout.rects[half] = Some(rect);
        if self.split_shown().is_some() {
            self.parts.page.layout.halves[half] = viewport_of(rect, scale);
            self.apply_sizes(tx.clock(), tx);
        }
    }

    /// Keep the engine at its size while a border is dragged. Whoever holds
    /// also lets go, on `Phase::Up`.
    pub(crate) fn hold_page_size(&mut self, held: bool) {
        self.parts.page.layout.held = held;
    }

    pub(super) fn page_size_held(&self) -> bool {
        self.parts.page.layout.held
    }

    /// Pass measured sizes on, unless more changes are certain to follow.
    pub(super) fn apply_sizes(&mut self, now: f64, tx: &mut Tx) -> bool {
        let layout = &mut self.parts.page.layout;
        if layout.full.is_none() && layout.halves == [None, None] {
            return false;
        }
        if layout.held && layout.applied.is_some() {
            tx.wake_after(HOLD_CHECK);
            return false;
        }
        let moving = layout
            .window_moved
            .is_some_and(|moved| now - moved < WINDOW_REST);
        let wait = layout
            .applied
            .map_or(0.0, |applied| applied + WINDOW_STEP - now);
        if moving && wait > 0.0 {
            tx.wake_after(Duration::from_secs_f64(wait));
            return false;
        }
        layout.applied = Some(now);
        let full = layout.full.take();
        for half in 0..2 {
            if let Some(size) = layout.halves[half].take() {
                layout.sizes[half] = Some(size);
            }
        }
        if let Some(size) = full {
            self.set_viewport(size);
        }
        self.sync_view_state();
        true
    }

    /// The size a tab's page should have. `None` while its half is not
    /// measured yet.
    pub(crate) fn page_size(&self, tab: TabId) -> Option<ViewportSize> {
        match self.split_half(tab) {
            Some(half) => self.parts.page.layout.sizes[half],
            None => Some(self.viewport),
        }
    }

    /// Where a page is in the window, `[x, y, w, h]` in points.
    pub(crate) fn page_rect(&self, view: ViewId) -> Option<[f32; 4]> {
        self.tab_rect(self.tab_for_view(view)?)
    }

    /// The same for a tab, which can show one of Solene's own pages.
    pub(crate) fn tab_rect(&self, tab: TabId) -> Option<[f32; 4]> {
        self.parts.page.layout.rects[self.split_half(tab).unwrap_or(0)]
    }

    pub(crate) fn page_was_told(&mut self, view: ViewId, size: ViewportSize) {
        let told = self.parts.page.layout.told.entry(view).or_default();
        told.push_back(device(size));
        if told.len() > SIZES_KEPT {
            told.pop_front();
        }
    }

    /// Look at the size of a new picture. One that has a size the view was told
    /// is drawn pixel for pixel, so it never stretches while the next is made.
    pub(crate) fn page_picture(&mut self, view: ViewId, width: u32, height: u32) {
        let now = self.told_size(view).map(device);
        let layout = &mut self.parts.page.layout;
        let near = |size: &[u32; 2]| size[0].abs_diff(width) <= 2 && size[1].abs_diff(height) <= 2;
        let known = now.iter().any(near)
            || layout
                .told
                .get(&view)
                .is_some_and(|told| told.iter().any(near));
        if known {
            layout.scaled.remove(&view);
        } else {
            layout.scaled.insert(view);
        }
    }

    pub(super) fn picture_is_exact(&self, view: ViewId) -> bool {
        !self.parts.page.layout.scaled.contains(&view)
    }

    pub(crate) fn forget_page_layouts(&mut self, keep: impl Fn(&ViewId) -> bool) {
        let layout = &mut self.parts.page.layout;
        layout.told.retain(|view, _| keep(view));
        layout.scaled.retain(|view| keep(view));
    }
}
