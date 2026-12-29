//! Dragging tabs and groups: within the window, out of it and into another.
//!
//! While something is held its row is gone from the list and the others leave
//! room where it would land. The copy under the pointer has the same identity
//! as the row, so on release it flies into its place.

use rune::{
    ActiveAppDragInfo, Anim, Cx, DragPayload, El, PayloadDragOutcome, PayloadHover,
    PayloadHoverPhase, Tx, el,
};
use solene_core::{TabId, TabState};
use solene_store::TabGroup;

use super::layout::{Form, Frame, Hole, Plan};
use super::order::{self, Slot};
use super::row::Tab;
use super::strip;
use crate::shell::{Ask, Open, Shell};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui;

/// What the pointer carries. Another window draws and takes it from this alone.
struct Carried {
    window: String,
    tabs: Vec<TabId>,
    lead: TabState,
    group: Option<TabGroup>,
    form: Form,
}

/// What this window is missing while it is being dragged.
pub(super) struct Held {
    pub(super) tabs: Vec<TabId>,
    pub(super) group: Option<i64>,
    /// Where it came from: the place to go back to.
    home: Slot,
}

fn window_key(key: Option<&str>) -> String {
    key.unwrap_or(crate::shell::MAIN).to_string()
}

pub(super) fn source(s: &State, cx: &Cx<Shell>, element: El, id: TabId, frame: Frame) -> El {
    let tabs = s.picked_with(id);
    grab(cx, element, id, tabs, None, frame)
}

pub(super) fn group_source(s: &State, cx: &Cx<Shell>, element: El, id: i64, frame: Frame) -> El {
    let tabs = s.group_tabs(id);
    match tabs.first() {
        Some(lead) if s.parts.tabs.renaming != Some(id) => {
            grab(cx, element, *lead, tabs.clone(), Some(id), frame)
        }
        _ => element,
    }
}

fn grab(
    cx: &Cx<Shell>,
    element: El,
    lead: TabId,
    tabs: Vec<TabId>,
    group: Option<i64>,
    frame: Frame,
) -> El {
    let key = window_key(cx.window_key());
    let (start, end) = (key.clone(), key.clone());
    element
        .on_drag_payload(move |shell: &Shell| {
            let s = shell.window(Some(&key));
            Some(DragPayload::new(Carried {
                window: key.clone(),
                tabs: tabs.clone(),
                lead: s.browser.tab(lead)?.clone(),
                group: group.and_then(|id| s.groups_here().into_iter().find(|g| g.id == id)),
                form: frame.form,
            }))
        })
        // The copy under the pointer is ours, see `ghost`.
        .drag_preview_opacity(0.0)
        .on_payload_drag_start(move |shell: &mut Shell, payload, tx| {
            if let Some(carried) = payload.downcast_ref::<Carried>() {
                shell.window_mut(Some(&start)).lift(carried, tx);
            }
        })
        .on_payload_drag_end(move |shell: &mut Shell, outcome, tx| {
            shell.window_mut(Some(&end)).let_go(outcome, tx);
        })
}

/// The whole tab area takes drops, also the empty part.
pub(super) fn target(cx: &Cx<Shell>, element: El) -> El {
    let key = window_key(cx.window_key());
    let (hover, drop) = (key.clone(), key);
    element
        .accepts_payload(|_: &Shell, payload: &DragPayload| payload.is::<Carried>())
        .on_payload_hover(move |shell: &mut Shell, at: &PayloadHover, tx| {
            let s = shell.window_mut(Some(&hover));
            let hole = match (at.phase(), at.downcast_ref::<Carried>()) {
                (PayloadHoverPhase::Leave, _) | (_, None) => None,
                (_, Some(carried)) => tx
                    .active_app_drag()
                    .zip(at.point())
                    .map(|(info, point)| s.hole_at(carried, &info, [point.x, point.y])),
            };
            let own = at
                .downcast_ref::<Carried>()
                .is_some_and(|carried| carried.window == hover);
            s.set_hole(hole, own, tx);
        })
        .on_payload_drop_as(move |shell: &mut Shell, carried: &Carried, _, tx| {
            shell.take_drop(&drop, carried, tx);
        })
}

impl Shell {
    fn take_drop(&mut self, window: &str, carried: &Carried, tx: &mut Tx) {
        let s = self.window_mut(Some(window));
        let whole = carried.group.is_some();
        let own = carried.window == window;
        let ui = &mut s.parts.tabs;
        let hole = if own { ui.hole.take() } else { ui.guest.take() };
        tx.motion(s.motion().standard());
        let Some(hole) = hole else { return };
        if own {
            s.parts.tabs.held = None;
            order::place(&mut s.browser, &carried.tabs, hole.slot, whole);
            s.force_extension_window_report();
            return;
        }
        let mut landed = Vec::new();
        let from = self.window_mut(Some(&carried.window));
        from.parts.tabs.emptied = from
            .browser
            .tabs
            .iter()
            .all(|tab| carried.tabs.contains(&tab.id));
        for id in &carried.tabs {
            landed.extend(self.move_tab(&carried.window, window, *id));
        }
        let s = self.window_mut(Some(window));
        order::place(&mut s.browser, &landed, hole.slot, whole);
        s.unpick();
        if let Some(first) = landed.first() {
            s.select_tab(*first);
        }
    }
}

impl State {
    fn lift(&mut self, carried: &Carried, tx: &mut Tx) {
        let rest = |tab: &&TabState| !carried.tabs.contains(&tab.id);
        let first = self.browser.index_of(carried.lead.id).unwrap_or(0);
        let home = Slot {
            index: self.browser.tabs[..first].iter().filter(rest).count(),
            pinned: carried.lead.pinned,
            group: carried.lead.group.filter(|_| carried.group.is_none()),
        };
        let ui = &mut self.parts.tabs;
        ui.preview = None;
        ui.held = Some(Held {
            tabs: carried.tabs.clone(),
            group: carried.group.as_ref().map(|group| group.id),
            home,
        });
        ui.hole = None;
        tx.motion(self.motion().standard());
    }

    fn let_go(&mut self, outcome: PayloadDragOutcome, tx: &mut Tx) {
        let held = self.parts.tabs.held.take();
        self.parts.tabs.hole = None;
        tx.motion(self.motion().standard());
        if matches!(outcome, PayloadDragOutcome::ReleasedOutside { .. })
            && let Some(held) = held
        {
            self.tabs_to_window(&held.tabs);
        }
        // Everything went to another window.
        if self.parts.tabs.emptied {
            tx.close_window();
        }
    }

    /// Open a window with these tabs, unless they are all this one has.
    pub(super) fn tabs_to_window(&mut self, tabs: &[TabId]) {
        if self.browser.tabs.iter().all(|tab| tabs.contains(&tab.id)) {
            return;
        }
        self.leave_split_groups(tabs);
        self.unpick();
        self.ask(Ask::Window(Open::Tabs(tabs.to_vec())));
    }

    /// Tabs that leave a group behind leave it for good; a whole group stays one.
    fn leave_split_groups(&mut self, tabs: &[TabId]) {
        for id in tabs {
            let Some(group) = self.browser.tab(*id).and_then(|tab| tab.group) else {
                continue;
            };
            let whole = self.group_tabs(group).iter().all(|id| tabs.contains(id));
            if !whole && let Some(tab) = self.browser.tab_mut(*id) {
                tab.group = None;
            }
        }
    }

    /// The list as it is drawn now, with room for what is being dragged.
    pub(super) fn plan_now(&self, frame: Frame) -> Plan {
        let ui = &self.parts.tabs;
        match &ui.held {
            Some(held) => {
                let count = if held.group.is_some() {
                    1
                } else {
                    held.tabs.len()
                };
                let home = Hole {
                    slot: held.home,
                    count,
                };
                self.plan(frame, &held.tabs, Some(ui.hole.unwrap_or(home)))
            }
            None => self.plan(frame, &[], ui.guest),
        }
    }

    fn hole_at(&self, carried: &Carried, info: &ActiveAppDragInfo, at: [f32; 2]) -> Hole {
        let frame = self.tab_frame(self.drawn_sidebar_width());
        let whole = carried.group.is_some();
        let own = self.parts.tabs.held.is_some();
        let moving: &[TabId] = if own { &carried.tabs } else { &[] };
        let plan = self.plan(frame, moving, None);
        let scroll = self.parts.tabs.scroll.get();
        let [w, h] = info.source_size();
        // Coming from a window with other tabs, the grip point can be outside.
        let grab = info.grab_offset();
        let (mut x, mut y) = (at[0] - grab[0].min(w) - strip::PAD, at[1] - grab[1].min(h));
        match frame.form {
            Form::Top => x += scroll,
            _ => y += scroll - strip::RING,
        }
        Hole {
            slot: plan.slot_at([x, y, w, h], whole, frame),
            count: if whole { 1 } else { carried.tabs.len() },
        }
    }

    fn set_hole(&mut self, hole: Option<Hole>, own: bool, tx: &mut Tx) {
        let motion = self.motion().standard();
        let ui = &mut self.parts.tabs;
        let place = if own { &mut ui.hole } else { &mut ui.guest };
        if *place == hole || (own && ui.held.is_none()) {
            tx.live_only();
            return;
        }
        *place = hole;
        tx.motion(motion);
    }
}

/// The copy under the pointer.
pub(super) fn ghost(s: &State, t: &ThemeTokens, cx: &Cx<Shell>) -> Option<El> {
    let ui = &s.parts.tabs;
    if ui.held.is_none() && ui.guest.is_none() {
        return None;
    }
    let info = cx.active_app_drag()?;
    let carried = info.payload().downcast_ref::<Carried>()?;
    let [x, y] = info.pointer()?;
    let ([gx, gy], [w, h]) = (info.grab_offset(), info.source_size());
    let frame = Frame {
        form: carried.form,
        width: w,
        row: h,
    };
    let rect = [0.0, 0.0, w, h];
    let inner = match &carried.group {
        Some(group) => strip::header(s, t, group, rect, frame, Some(carried.tabs.len())),
        None => Tab {
            tab: &carried.lead,
            active: true,
            picked: false,
            frame,
            index: 0,
            count: 1,
        }
        .body(s, t, w, h)
        .matched_motion(Anim::INSTANT),
    };
    let mut copy = strip::raised(t, el())
        .key("tab-ghost")
        .absolute(x - gx, y - gy)
        .size(w, h)
        .frame_motion(Anim::INSTANT)
        .box_shadow(ui::shadow(6.0, 18.0, -2.0, if t.dark { 0.5 } else { 0.2 }))
        .transition(rune::Transition::none())
        .a11y_hidden()
        // The list below has to notice the pointer.
        .inert()
        .child(inner);
    if carried.tabs.len() > 1 && carried.group.is_none() {
        let count = carried.tabs.len().to_string();
        copy = copy.child(el().absolute(w - 14.0, -7.0).child(ui::badge(
            t,
            count,
            t.accent,
            t.accent_text,
        )));
    }
    Some(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::tabs::tests::{app, live_tab, settle, title_event};
    use crate::state::tests::queue;

    #[test]
    fn a_tab_dropped_on_another_window_goes_there_and_empties_its_own() {
        let (mut rt, _, events) = app();
        let id = live_tab(&mut rt.state, 91);
        live_tab(&mut rt.state, 92);
        rt.state.ask(Ask::Window(Open::Tabs(vec![id])));
        settle(&mut rt);
        let key = rt.shared_window_keys()[0].to_string();
        rt.with_window(&key, settle);
        let lead = rt.state.window(Some(&key)).browser.tabs[0].clone();
        let carried = Carried {
            window: key.clone(),
            tabs: vec![lead.id],
            lead,
            group: None,
            form: Form::Rows,
        };
        rt.with_window(&key, |rt| {
            rt.update(|shell, tx| shell.window_mut(Some(&key)).lift(&carried, tx));
        });
        rt.update(|shell, tx| {
            let slot = Slot {
                index: 1,
                pinned: false,
                group: None,
            };
            let home = shell.window_mut(Some("main"));
            home.set_hole(Some(Hole { slot, count: 1 }), false, tx);
            shell.take_drop("main", &carried, tx);
        });
        rt.with_window(&key, |rt| {
            rt.update(|shell, tx| {
                let s = shell.window_mut(Some(&key));
                s.let_go(PayloadDragOutcome::Dropped, tx);
            });
            settle(rt);
        });
        settle(&mut rt);
        assert_eq!(rt.state.len(), 1, "the empty window stays open");
        queue(&events, title_event(91, "Back home"));
        settle(&mut rt);
        let titles: Vec<_> = rt
            .state
            .browser
            .tabs
            .iter()
            .map(|t| t.title.clone())
            .collect();
        assert_eq!(titles[1..], ["Back home", "Site 92"]);
        assert!(rt.state.parts.tabs.guest.is_none());
    }
}
