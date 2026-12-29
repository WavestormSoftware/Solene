//! A bubble with the zoom, for as long as you are changing it.

use std::time::Duration;

use rune::{El, Transition, Tx, row};
use solene_engine::{EngineCommand, EngineEvent};

use super::{find, reader};
use crate::icons;
use crate::shell::on1;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, Tone, sp};

const STAYS: f64 = 1.8;

#[derive(Default)]
pub(super) struct Zoom {
    /// You asked for a change. A zoom that comes with a site shows nothing.
    asked: bool,
    shown: bool,
    hovered: bool,
    until: Option<f64>,
}

#[derive(Clone, Copy)]
pub(super) enum Change {
    In,
    Out,
    Reset,
}

pub(super) fn change(s: &mut State, change: Change) {
    if reader::is_open(s) {
        return reader::resize(
            s,
            match change {
                Change::In => Some(1),
                Change::Out => Some(-1),
                Change::Reset => None,
            },
        );
    }
    let Some(view_id) = s.browser.active_tab().and_then(|tab| tab.shown_view()) else {
        return;
    };
    s.parts.tools.zoom.asked = true;
    crate::parts::privacy::zooming(s, view_id);
    s.tell(|request_id| match change {
        Change::In => EngineCommand::ZoomIn {
            request_id,
            view_id,
        },
        Change::Out => EngineCommand::ZoomOut {
            request_id,
            view_id,
        },
        Change::Reset => EngineCommand::ZoomReset {
            request_id,
            view_id,
        },
    });
}

pub(super) fn event(s: &mut State, event: &EngineEvent) -> bool {
    let EngineEvent::ZoomChanged { view_id, .. } = event else {
        return false;
    };
    let active = s.browser.active_tab().and_then(|tab| tab.shown_view());
    let tools = &mut s.parts.tools;
    if active != Some(*view_id) || !std::mem::take(&mut tools.zoom.asked) {
        return false;
    }
    tools.zoom.until = None;
    tools.moved |= !std::mem::replace(&mut tools.zoom.shown, true);
    true
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let motion = s.motion();
    let zoom = &mut s.parts.tools.zoom;
    if !zoom.shown || zoom.hovered {
        return false;
    }
    let until = *zoom.until.get_or_insert(t + STAYS);
    if t < until {
        tx.wake_after(Duration::from_secs_f64((until - t).max(0.01)));
        return false;
    }
    *zoom = Zoom::default();
    tx.motion(motion.quick());
    true
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    if !s.parts.tools.zoom.shown {
        return None;
    }
    s.browser.active_tab()?.shown_view()?;
    let [x, y, w, _] = super::area(s);
    let percent = format!("{}%", (s.active_zoom() * 100.0).round());
    let width = 200.0;
    let top = if find::is_open(s) { 56.0 } else { 0.0 };
    let bubble = row()
        .role("group")
        .label("Zoom")
        .w(width)
        .padding(ui::POPOVER_PAD)
        .gap(sp(t, 2.0))
        .center_y()
        .child(
            IconButton::new("zoom-out", "Zoom out", &icons::MINUS)
                .action(s, "zoom.out")
                .small()
                .build(t, |s, _| change(s, Change::Out)),
        )
        .child(
            ui::number(t, percent.clone(), ui::size::BODY, ui::MEDIUM, t.text)
                .key("zoom-percent")
                .role("status")
                .label(percent)
                .align(rune::Align::Center)
                .w(48.0),
        )
        .child(
            IconButton::new("zoom-in", "Zoom in", &icons::PLUS)
                .action(s, "zoom.in")
                .small()
                .build(t, |s, _| change(s, Change::In)),
        )
        .child(ui::grow())
        .child(ui::button(t, "zoom-reset", "Reset", Tone::Quiet, |s, _| {
            change(s, Change::Reset)
        }))
        .on_hover_change(on1(|s: &mut State, inside: bool, _: &mut Tx| {
            let zoom = &mut s.parts.tools.zoom;
            zoom.hovered = inside;
            zoom.until = None;
        }));
    Some(
        ui::popover(t, "zoom-bubble", bubble)
            .absolute(x + w - width - find::EDGE, y + find::EDGE + top)
            .transition(Transition::offset(0.0, -16.0).combined(Transition::opacity())),
    )
}

pub(super) fn scene(s: &mut State) {
    super::scene_page(s, 11);
    s.on_zoom_changed(solene_core::ViewId::new(11), 1.1);
    s.parts.tools.zoom.shown = true;
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use solene_core::ViewId;

    fn zoomed(rt: &mut Rt, view: u64, zoom: f64) {
        rt.tell(EngineEvent::ZoomChanged {
            view_id: ViewId::new(view),
            zoom,
        });
    }

    #[test]
    fn the_bubble_follows_what_you_ask_and_leaves() {
        let mut rt = Rt::with_page(5);
        // A site that opens with its own zoom is no news.
        zoomed(&mut rt, 5, 1.5);
        assert!(!rt.shows("zoom-bubble"));

        for (action, wanted) in [("zoom.in", 0), ("zoom.out", 1), ("zoom.reset", 2)] {
            rt.act(action);
            let sent = rt.take();
            let [command] = sent.as_slice() else {
                panic!("{action} sent {sent:?}");
            };
            let got = match command {
                EngineCommand::ZoomIn { .. } => 0,
                EngineCommand::ZoomOut { .. } => 1,
                EngineCommand::ZoomReset { .. } => 2,
                other => panic!("{other:?}"),
            };
            assert_eq!(got, wanted);
        }
        zoomed(&mut rt, 5, 1.1);
        assert!(rt.labels("zoom-percent").contains("110%"));
        rt.click("zoom-in");
        assert!(matches!(
            rt.take().as_slice(),
            [EngineCommand::ZoomIn { view_id, .. }] if *view_id == ViewId::new(5)
        ));

        // The pointer is on it, so it waits.
        rt.poll_at(100.0);
        rt.poll_at(110.0);
        assert!(rt.shows("zoom-bubble"));
        rt.move_to(5.0, 5.0);
        rt.poll_at(200.0);
        assert!(rt.shows("zoom-bubble"));
        rt.poll_at(200.0 + STAYS + 0.1);
        assert!(!rt.shows("zoom-bubble"));
    }

    #[test]
    fn another_tab_does_not_show_it_and_no_page_asks_nothing() {
        let mut rt = Rt::new();
        rt.act("zoom.in");
        assert!(rt.take().is_empty());
        let mut rt = Rt::with_page(5);
        rt.act("zoom.in");
        zoomed(&mut rt, 6, 1.1);
        assert!(!rt.shows("zoom-bubble"));
    }
}
