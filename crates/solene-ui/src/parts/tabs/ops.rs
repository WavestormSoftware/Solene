//! What can be done with tabs, and the named actions for it.

use rune::Tx;
use solene_core::{TabId, TabState, TabsLayout};
use solene_store::ClosedItem;

use super::order::{self, Slot};
use super::{Question, groups};
use crate::shell::{Ask, Open};
use crate::state::{State, is_http_or_https};

pub(super) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    let active = s.browser.active_tab_id();
    let picked = active.map(|id| s.picked_with(id)).unwrap_or_default();
    let motion = s.motion().standard();
    match action {
        "tab.new" => s.open_tab(tx),
        "tab.close" => s.close_tabs(&picked, tx),
        "tab.duplicate" => s.duplicate_tabs(&picked),
        "tab.pin" => s.toggle_pins(&picked),
        "tab.mute" => s.toggle_mutes(&picked),
        "tab.sleep" => s.sleep_tabs(&picked, tx),
        "tab.close_others" => {
            let others = s.other_tabs(&picked);
            s.close_tabs(&others, tx);
        }
        "tab.close_below" => {
            let below = picked.last().map(|id| s.tabs_below(*id));
            s.close_tabs(&below.unwrap_or_default(), tx);
        }
        "tab.next" => s.switch(1, tx),
        "tab.prev" => s.switch(-1, tx),
        "tab.down" => s.step_tab(1),
        "tab.up" => s.step_tab(-1),
        "tab.move_down" => s.nudge_tab(1),
        "tab.move_up" => s.nudge_tab(-1),
        "tab.go_last" => s.go_to_tab(usize::MAX),
        "tab.group" => s.group_tabs_together(&picked, tx),
        "tab.to_window" => s.tabs_to_window(&picked),
        "tab.reopen" => s.reopen_closed(None),
        "window.new" => s.ask(Ask::Window(Open::Empty)),
        "window.close" => s.close_this_window(tx),
        "window.reopen" => s.reopen_window(),
        "sidebar.toggle" => {
            s.toggle_sidebar();
            tx.motion(s.motion().gentle());
            return true;
        }
        _ => {
            let Some(number) = action
                .strip_prefix("tab.go_")
                .and_then(|number| number.parse::<usize>().ok())
            else {
                return false;
            };
            s.go_to_tab(number.saturating_sub(1));
        }
    }
    tx.motion(motion);
    true
}

impl State {
    pub(crate) fn open_tab(&mut self, tx: &mut Tx) {
        self.unpick();
        self.new_tab();
        self.focus_address(tx);
        tx.motion(self.motion().standard());
    }

    /// A new tab right after another one, whatever the setting says.
    pub(super) fn open_tab_after(&mut self, id: TabId, tx: &mut Tx) {
        self.open_tab(tx);
        if let Some(new) = self.browser.active_tab_id() {
            self.put_behind(new, id);
        }
    }

    /// Give a new tab its place. Several from one page keep their order.
    pub(crate) fn place_new_tab(&mut self, id: TabId, opener: Option<TabId>) {
        if self.config.text("tabs.new_position") == "end" {
            return;
        }
        let Some(opener) = opener.filter(|opener| *opener != id) else {
            return;
        };
        let last = self
            .parts
            .tabs
            .opened
            .filter(|(from, last)| *from == opener && self.browser.tab(*last).is_some())
            .map_or(opener, |(_, last)| last);
        self.put_behind(id, last);
        self.parts.tabs.opened = Some((opener, id));
    }

    fn put_behind(&mut self, id: TabId, other: TabId) {
        let Some(tab) = self.browser.tab(other) else {
            return;
        };
        let group = tab.group;
        let rest = self.browser.tabs.iter().filter(|tab| tab.id != id);
        let index = rest.take_while(|tab| tab.id != other).count() + 1;
        let slot = Slot {
            index,
            pinned: false,
            group,
        };
        order::place(&mut self.browser, &[id], slot, false);
    }

    pub(super) fn split_partner(&self, id: TabId) -> Option<TabId> {
        let pair = self.split_pairs().find(|pair| pair.contains(&id))?;
        pair.into_iter().find(|other| *other != id)
    }

    /// One tab next to the active one, or two selected ones, or end their split.
    pub(super) fn split_tabs(&mut self, ids: &[TabId], tx: &mut Tx) {
        let Some(active) = self.browser.active_tab_id() else {
            return;
        };
        let first = ids[0];
        let ends = ids.iter().any(|id| self.split_partner(*id).is_some());
        if ends || ids == [active] {
            self.select_tab(first);
            crate::state::run_action(self, "split.toggle", None, tx);
        } else {
            let (left, right) = match ids {
                [one] => (active, *one),
                [one, other, ..] => (*one, *other),
                [] => return,
            };
            let pinned = |id| self.browser.tab(id).is_some_and(|tab| tab.pinned);
            if !pinned(left) && !pinned(right) {
                self.put_behind(right, left);
            }
            self.select_tab(left);
            self.split_with(left, right);
            self.sync_view_state();
        }
        self.unpick();
        tx.motion(self.motion().gentle());
    }

    pub(super) fn duplicate_tabs(&mut self, ids: &[TabId]) {
        for id in ids.iter().copied() {
            match self.browser.tab(id).and_then(|tab| tab.view) {
                // With the state of now: scroll position and typed text.
                Some(view) => self.take_snapshot(view, move |s, _| s.copy_tab(id)),
                None => self.copy_tab(id),
            }
        }
    }

    fn copy_tab(&mut self, id: TabId) {
        let Some(tab) = self.browser.tab(id).cloned() else {
            return;
        };
        let new = self.browser.new_tab(tab.url.clone(), tab.title.clone());
        if let Some(slot) = self.browser.tab_mut(new) {
            let blank = slot.clone();
            *slot = TabState {
                id: new,
                view: None,
                used: 0,
                navigation: blank.navigation,
                ..tab
            };
            if slot.snapshot.is_none() {
                slot.trail.forget_engine_entries();
            }
            slot.sync_history_flags();
        }
        if tab.pinned {
            let index = self.browser.index_of(id).unwrap_or(0) + 1;
            self.browser.move_tab(new, index);
        } else {
            self.put_behind(new, id);
        }
        if self.browser.active_tab_id() == Some(id) {
            self.select_tab(new);
        }
    }

    /// Pin them all, or unpin when all of them are pinned.
    pub(crate) fn toggle_pins(&mut self, ids: &[TabId]) {
        let pinned = |id: &TabId| self.browser.tab(*id).is_some_and(|tab| tab.pinned);
        let pin = !ids.iter().all(pinned);
        // Unpinning puts a tab in front of the others, so go backwards.
        let mut ids = ids.to_vec();
        if !pin {
            ids.reverse();
        }
        for id in ids {
            self.browser.set_pinned(id, pin);
        }
        order::tidy(&mut self.browser.tabs);
        self.force_extension_window_report();
    }

    pub(super) fn toggle_mutes(&mut self, ids: &[TabId]) {
        let muted = |id: &TabId| self.browser.tab(*id).is_some_and(|tab| tab.muted);
        let mute = !ids.iter().all(muted);
        for id in ids {
            self.set_tab_muted(*id, mute);
        }
    }

    pub(super) fn bookmark_tabs(&mut self, ids: &[TabId]) {
        let bookmarks = self.store.bookmarks();
        for tab in ids.iter().filter_map(|id| self.browser.tab(*id)) {
            if is_http_or_https(&tab.url) && !tab.private && !bookmarks.is_bookmarked(&tab.url) {
                bookmarks.add(solene_store::ROOT_FOLDER, None, &tab.title, &tab.url);
            }
        }
    }

    pub(super) fn group_tabs_together(&mut self, ids: &[TabId], tx: &mut Tx) {
        let Some(first) = ids.first().and_then(|id| self.browser.index_of(*id)) else {
            return;
        };
        // The first colour that no group in this window has.
        let here = self.groups_here();
        let free = groups::COLOURS[1..]
            .iter()
            .chain(&groups::COLOURS[..1])
            .find(|(name, ..)| !here.iter().any(|group| group.colour == *name));
        let colour = free.map_or("grey", |(name, ..)| name);
        let group = self.store.groups().add("", colour);
        let pinned = self.browser.tabs.iter().filter(|tab| tab.pinned).count();
        let before = self.browser.tabs[..first]
            .iter()
            .filter(|tab| !ids.contains(&tab.id))
            .count();
        let slot = Slot {
            index: before.max(pinned.min(before + 1)),
            pinned: false,
            group: Some(group),
        };
        order::place(&mut self.browser, ids, slot, false);
        self.unpick();
        self.rename_group(group, tx);
    }

    pub(super) fn add_to_group(&mut self, ids: &[TabId], group: i64) {
        let last = self
            .group_tabs(group)
            .into_iter()
            .rfind(|id| !ids.contains(id));
        let Some(last) = last else { return };
        for id in ids.iter().rev() {
            self.put_behind(*id, last);
        }
    }

    /// Out of the group, right behind it.
    pub(super) fn leave_group(&mut self, ids: &[TabId]) {
        for id in ids.iter().rev() {
            let Some(group) = self.browser.tab(*id).and_then(|tab| tab.group) else {
                continue;
            };
            let members = self.group_tabs(group);
            let rest = self.browser.tabs.iter().filter(|tab| tab.id != *id);
            let end = rest
                .enumerate()
                .filter(|(_, tab)| members.contains(&tab.id))
                .last();
            let index = end.map(|(index, _)| index + 1);
            if let (Some(index), false) = (index, members.iter().all(|id| ids.contains(id))) {
                let slot = Slot {
                    index,
                    pinned: false,
                    group: None,
                };
                order::place(&mut self.browser, &[*id], slot, false);
            } else if let Some(tab) = self.browser.tab_mut(*id) {
                tab.group = None;
            }
        }
        order::tidy(&mut self.browser.tabs);
    }

    pub(super) fn other_tabs(&self, ids: &[TabId]) -> Vec<TabId> {
        let tabs = self.browser.tabs.iter();
        tabs.filter(|tab| !tab.pinned && !ids.contains(&tab.id))
            .map(|tab| tab.id)
            .collect()
    }

    pub(super) fn tabs_below(&self, id: TabId) -> Vec<TabId> {
        let after = self.browser.tabs.iter().skip_while(|tab| tab.id != id);
        after
            .skip(1)
            .filter(|tab| !tab.pinned)
            .map(|tab| tab.id)
            .collect()
    }

    /// "Below" in the sidebar is "to the right" on top.
    pub(super) fn below_label(&self) -> &'static str {
        if self.config.layout.tabs == TabsLayout::Horizontal {
            "Close tabs to the right"
        } else {
            "Close tabs below"
        }
    }

    /// The tab `by` places further, around the ends.
    pub(crate) fn step_tab(&mut self, by: isize) {
        let shown = self.shown_tabs();
        let active = self.browser.active_tab_id();
        let Some(at) = shown.iter().position(|id| Some(*id) == active) else {
            return;
        };
        let next = (at as isize + by).rem_euclid(shown.len() as isize);
        self.unpick();
        self.select_tab(shown[next as usize]);
    }

    fn go_to_tab(&mut self, index: usize) {
        let shown = self.shown_tabs();
        let id = if index == usize::MAX {
            shown.last()
        } else {
            shown.get(index)
        };
        if let Some(id) = id.copied() {
            self.unpick();
            self.select_tab(id);
        }
    }

    /// Move the active tab by one, through the borders of groups.
    fn nudge_tab(&mut self, by: isize) {
        let Some(id) = self.browser.active_tab_id() else {
            return;
        };
        let Some(at) = self.browser.index_of(id) else {
            return;
        };
        let tabs = &self.browser.tabs;
        let tab = &tabs[at];
        let next = at
            .checked_add_signed(by)
            .and_then(|at| tabs.get(at))
            .filter(|next| next.pinned == tab.pinned);
        let next_group = next.and_then(|next| next.group);
        // At a border the tab first changes group, then place.
        let crosses = next_group != tab.group;
        let slot = match next {
            _ if crosses && tab.group.is_some() => Slot {
                index: at,
                pinned: false,
                group: None,
            },
            Some(_) if crosses => Slot {
                index: at,
                pinned: false,
                group: next_group,
            },
            Some(_) => Slot {
                index: at.saturating_add_signed(by),
                pinned: tab.pinned,
                group: tab.group,
            },
            None => return,
        };
        order::place(&mut self.browser, &[id], slot, false);
        self.force_extension_window_report();
    }

    pub(super) fn close_this_window(&mut self, tx: &mut Tx) {
        let tabs = self.browser.tabs.len();
        if tabs > 1 && self.config.on("general.confirm_close") {
            self.parts.tabs.question = Some(Question::Window);
        } else {
            tx.close_window();
        }
    }

    fn reopen_window(&mut self) {
        let list = self.store.closed().list();
        let window = list
            .iter()
            .find(|entry| matches!(entry.item, ClosedItem::Window(_)));
        if let Some(entry) = window {
            self.reopen_closed(Some(entry.id));
        }
    }

    pub(super) fn switch_tabs_layout(&mut self) {
        self.update_settings(|config| {
            config.layout.tabs = match config.layout.tabs {
                TabsLayout::Horizontal => TabsLayout::Vertical,
                TabsLayout::Vertical => TabsLayout::Horizontal,
            };
        });
    }
}
