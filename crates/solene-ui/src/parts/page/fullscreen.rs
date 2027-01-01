//! A page that fills the screen, such as a video. The page asks, the person
//! can always leave, and the window goes back to how it was.

use std::time::Duration;

use rune::{El, Key, KeyEvent, Transition, Tx, col, row};
use solene_core::ViewId;
use solene_engine::EngineCommand;

use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, size, sp};

const HINT: f64 = 3.0;

#[derive(Default)]
pub(crate) struct Fullscreen {
    view: Option<ViewId>,
    /// The window filled the screen before the page asked.
    window_was_full: bool,
    pub(super) window_full: bool,
    /// The window did fill the screen for this page.
    arrived: bool,
    hint: Option<f64>,
}

impl State {
    pub(crate) fn window_is_full(&mut self, full: bool) {
        self.parts.page.fullscreen.window_full = full;
    }

    pub(crate) fn window_fills_screen(&self) -> bool {
        self.parts.page.fullscreen.window_full
    }

    /// What the window should do for the page: never leave a full screen that
    /// the person chose.
    pub(crate) fn window_full_for_page(&self, wanted: bool) -> bool {
        wanted || self.parts.page.fullscreen.window_was_full
    }

    /// Follow the page in front: start, or end for one that is no longer it.
    pub(crate) fn settle_fullscreen(&mut self) {
        let now = self
            .active_view()
            .filter(|view| self.page(*view).is_some_and(|page| page.fullscreen));
        let state = &mut self.parts.page.fullscreen;
        if state.view == now {
            return;
        }
        let before = std::mem::replace(&mut state.view, now);
        if let Some(view) = before
            && self.page(view).is_some_and(|page| page.fullscreen)
        {
            self.refuse_fullscreen(view);
        }
        let state = &mut self.parts.page.fullscreen;
        if now.is_some() {
            if before.is_none() {
                state.window_was_full = state.window_full;
            }
            state.arrived = false;
            state.hint = Some(f64::NAN);
            self.want_window_full(true);
        } else {
            state.hint = None;
            self.want_window_full(false);
        }
    }

    pub(crate) fn refuse_fullscreen(&mut self, view_id: ViewId) {
        self.page_mut(view_id).fullscreen = false;
        self.tell(|request_id| EngineCommand::ExitFullscreen {
            request_id,
            view_id,
        });
    }

    pub(crate) fn leave_page_fullscreen(&mut self) -> bool {
        let Some(view) = self.active_view().filter(|_| self.is_page_fullscreen()) else {
            return false;
        };
        self.refuse_fullscreen(view);
        self.sync_view_state();
        true
    }

    /// Escape always gets out, whatever the page does with its keys.
    pub(crate) fn fullscreen_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.key != Key::Escape || !self.leave_page_fullscreen() {
            return false;
        }
        tx.motion(self.motion().gentle());
        true
    }
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let state = &mut s.parts.page.fullscreen;
    if state.view.is_none() {
        return false;
    }
    if state.window_full {
        state.arrived = true;
    } else if state.arrived {
        // Someone used the window manager to leave.
        return s.leave_page_fullscreen();
    }
    let Some(since) = &mut state.hint else {
        return false;
    };
    if since.is_nan() {
        *since = t;
    }
    let left = *since + HINT - t;
    if left > 0.0 {
        tx.wake_after(Duration::from_secs_f64(left));
        return false;
    }
    state.hint = None;
    true
}

pub(super) fn hint(s: &State, t: &ThemeTokens) -> Option<El> {
    s.parts.page.fullscreen.hint?;
    let text = "Press Esc to leave full screen";
    let pill = row()
        .role("status")
        .label(text)
        .h(36.0)
        .px(sp(t, 16.0))
        .center_y()
        .child(ui::words(t, text, size::BODY, MEDIUM, t.text).a11y_hidden());
    Some(
        col()
            .key("fullscreen-hint-place")
            .absolute(0.0, 0.0)
            .w_full()
            .pt(sp(t, 24.0))
            .items_center()
            .inert()
            .child(
                ui::popover(t, "fullscreen-hint", pill)
                    .transition(Transition::offset(0.0, -12.0).combined(Transition::opacity())),
            ),
    )
}
