//! Scrolling by a press of the middle button: the page follows the distance to
//! where the press was, until a click, a key or the wheel.

use std::time::Duration;

use rune::{Cursor, El, Tx, el};
use solene_core::ViewId;
use solene_engine::{
    MouseButton, MouseButtons, MouseEventType, PointerType, ScrollGesturePhase, WheelPrecision,
};

use crate::icons;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui;

/// No movement this close to the mark.
const STILL: f32 = 12.0;
/// A press that moved further than this is a drag: letting go ends it.
const DRAG: f32 = 8.0;
const FASTEST: f32 = 4000.0;
const TICK: Duration = Duration::from_millis(8);
const MARK: f32 = 32.0;

pub(crate) struct Scroller {
    view: ViewId,
    origin: (f32, f32),
    at: (f32, f32),
    last: Option<f64>,
}

/// Points per second for a distance to the mark. Slow near it, so reading along
/// works, and quickly faster.
fn speed(distance: f32) -> f32 {
    let past = distance.abs() - STILL;
    if past <= 0.0 {
        return 0.0;
    }
    (past * 2.0 + past * past * 0.045).min(FASTEST) * distance.signum()
}

impl State {
    /// The middle button went down on a page. `true` when it starts scrolling;
    /// links and pages that show a hand keep the button.
    pub(crate) fn start_autoscroll(&mut self, view: ViewId, at: (f32, f32)) -> bool {
        let on_link = self
            .page(view)
            .is_some_and(|page| page.hovered_link.is_some());
        if !self.config.on("pages.autoscroll")
            || on_link
            || self.aux_cursor(view) == Cursor::Pointer
        {
            return false;
        }
        self.parts.page.scroller = Some(Scroller {
            view,
            origin: at,
            at,
            last: None,
        });
        true
    }

    pub(crate) fn stop_autoscroll(&mut self) -> bool {
        self.parts.page.scroller.take().is_some()
    }

    pub(crate) fn autoscroll_moved(&mut self, at: (f32, f32)) -> bool {
        let scroller = &mut self.parts.page.scroller;
        scroller.as_mut().map(|scroller| scroller.at = at).is_some()
    }

    /// The middle button came up. A plain click leaves the mark in place.
    pub(crate) fn autoscroll_released(&mut self) {
        let dragged = self.parts.page.scroller.as_ref().is_some_and(|scroller| {
            let (dx, dy) = (
                scroller.at.0 - scroller.origin.0,
                scroller.at.1 - scroller.origin.1,
            );
            dx.hypot(dy) > DRAG
        });
        if dragged {
            self.stop_autoscroll();
        }
    }
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let Some(view) = s.parts.page.scroller.as_ref().map(|scroller| scroller.view) else {
        return false;
    };
    if s.active_page_view() != Some(view) || !s.window_has_focus() {
        return s.stop_autoscroll();
    }
    tx.wake_after(TICK);
    let Some(scroller) = &mut s.parts.page.scroller else {
        return false;
    };
    let Some(last) = scroller.last.replace(t) else {
        return false;
    };
    let origin = scroller.origin;
    // A stall must not end in a jump.
    let passed = (t - last).clamp(0.0, 0.05) as f32;
    let dx = speed(scroller.at.0 - origin.0) * passed;
    let dy = speed(scroller.at.1 - origin.1) * passed;
    if dx == 0.0 && dy == 0.0 {
        return false;
    }
    let mut event = State::page_mouse_event(
        MouseEventType::Wheel,
        origin.0,
        origin.1,
        MouseButton::None,
        MouseButtons::default(),
        Default::default(),
        PointerType::Mouse,
    );
    event.wheel_delta_x = dx;
    event.wheel_delta_y = dy;
    event.wheel_precision = WheelPrecision::Precise;
    event.scroll_phase = ScrollGesturePhase::None;
    s.send_mouse_to_view(view, event);
    false
}

pub(super) fn mark(s: &State, t: &ThemeTokens) -> Option<El> {
    let scroller = s.parts.page.scroller.as_ref()?;
    let [x, y, ..] = s.page_rect(scroller.view)?;
    let arrow = |icon, dx: f32, dy: f32| {
        el().absolute(dx, dy)
            .child(ui::glyph(icon, 10.0, t.text_secondary))
    };
    let middle = MARK / 2.0;
    let mark = el()
        .size(MARK, MARK)
        .fill(t.raised)
        .role("img")
        .label("Scrolling. Click or press a key to stop.")
        .child(arrow(&icons::CHEVRON_UP, middle - 5.0, 3.0))
        .child(arrow(&icons::CHEVRON_DOWN, middle - 5.0, MARK - 13.0))
        .child(
            el().absolute(middle - 1.5, middle - 1.5)
                .size(3.0, 3.0)
                .radius(ui::radius(t, 1.5))
                .fill(t.text),
        );
    let mark = ui::ring(t, mark.radius(ui::radius(t, middle)));
    Some(
        mark.key("autoscroll-mark")
            .absolute(
                x + scroller.origin.0 - middle,
                y + scroller.origin.1 - middle,
            )
            .inert()
            .box_shadow(ui::shadow(4.0, 14.0, -2.0, 0.2))
            .transition(rune::Transition::opacity())
            .transition_motion(t.motion.quick(), t.motion.quick()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_grows_with_distance_and_has_a_quiet_middle() {
        assert_eq!(speed(10.0), 0.0);
        assert!(speed(40.0) > 0.0 && speed(200.0) > speed(80.0) * 2.0);
        assert_eq!(speed(-80.0), -speed(80.0));
        assert_eq!(speed(10_000.0), FASTEST);
    }
}
