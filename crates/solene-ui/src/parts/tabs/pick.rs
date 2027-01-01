//! Selecting several tabs, closing them, and getting them back.

use rune::Tx;
use solene_core::TabId;
use solene_store::ClosedItem;

use super::order;
use crate::icons;
use crate::state::{Notice, State};

impl State {
    pub(super) fn tab_pressed(&mut self, id: TabId, tx: &mut Tx) {
        let mods = tx.mods();
        self.parts.tabs.preview = None;
        if mods.cmd || mods.ctrl {
            self.pick_toggle(id);
        } else if mods.shift {
            self.pick_range(id);
        } else {
            self.unpick();
            self.select_tab(id);
        }
        tx.motion(self.motion().standard());
    }

    /// The tabs an action on `id` is about: all selected ones when it is one of them.
    pub(super) fn picked_with(&self, id: TabId) -> Vec<TabId> {
        let ui = &self.parts.tabs;
        if ui.picked.len() < 2 || !ui.picked.contains(&id) {
            return vec![id];
        }
        let tabs = self.browser.tabs.iter().map(|tab| tab.id);
        tabs.filter(|id| ui.picked.contains(id)).collect()
    }

    pub(super) fn unpick(&mut self) {
        self.parts.tabs.picked.clear();
        self.parts.tabs.anchor = None;
    }

    pub(super) fn pick_toggle(&mut self, id: TabId) {
        let active = self.browser.active_tab_id();
        let ui = &mut self.parts.tabs;
        if ui.picked.is_empty() {
            ui.picked.extend(active);
        }
        ui.anchor = Some(id);
        if !ui.picked.insert(id) && ui.picked.len() > 1 {
            ui.picked.remove(&id);
        }
        // The tab on screen is always one of them.
        if active.is_some_and(|active| !ui.picked.contains(&active))
            && let Some(other) = ui.picked.first().copied()
        {
            self.select_tab(other);
        }
        if self.parts.tabs.picked.len() < 2 {
            self.unpick();
        }
    }

    fn pick_range(&mut self, id: TabId) {
        let shown = self.shown_tabs();
        let from = self.parts.tabs.anchor.or(self.browser.active_tab_id());
        let at = |id: Option<TabId>| shown.iter().position(|other| Some(*other) == id);
        let (Some(a), Some(b)) = (at(from), at(Some(id))) else {
            return;
        };
        let ui = &mut self.parts.tabs;
        ui.anchor = from;
        ui.picked = shown[a.min(b)..=a.max(b)].iter().copied().collect();
        ui.picked.extend(self.browser.active_tab_id());
        if ui.picked.len() < 2 {
            self.unpick();
        }
    }

    /// Close tabs, or ask first when there are several and the user wants that.
    pub(crate) fn close_tabs(&mut self, ids: &[TabId], tx: &mut Tx) {
        if ids.len() > 1 && self.config.on("general.confirm_close") {
            self.parts.tabs.question = Some(super::Question::Tabs(ids.to_vec()));
            tx.motion(self.motion().standard());
            return;
        }
        self.close_tabs_now(ids, tx);
    }

    pub(crate) fn close_tabs_now(&mut self, ids: &[TabId], tx: &mut Tx) {
        let everything = self.browser.tabs.iter().all(|tab| ids.contains(&tab.id));
        if everything && self.config.text("general.last_tab") == "window" {
            self.close_this_window(tx);
            return;
        }
        let known: Vec<i64> = self.closed_ids();
        let active = self.browser.active_tab_id();
        if everything {
            self.new_tab();
        } else if active.is_some_and(|active| ids.contains(&active))
            && let Some(next) = self.tab_after_closing(ids)
        {
            self.select_tab(next);
        }
        for id in ids {
            self.close_tab(*id);
        }
        self.unpick();
        let gone: Vec<i64> = self
            .closed_ids()
            .into_iter()
            .filter(|id| !known.contains(id))
            .collect();
        if ids.len() > 1 && !gone.is_empty() {
            let text = format!("Closed {} tabs", ids.len());
            let notice = Notice::new(text).icon(&icons::X);
            self.notify(notice.action("Undo", move |s, tx| {
                s.bring_back(&gone, active);
                tx.motion(s.motion().standard());
            }));
        }
        tx.motion(self.motion().standard());
    }

    fn closed_ids(&self) -> Vec<i64> {
        let list = self.store.closed().list();
        list.into_iter().map(|entry| entry.id).collect()
    }

    /// Undo a close of several tabs. They come back asleep, except the one in front.
    fn bring_back(&mut self, entries: &[i64], front: Option<TabId>) {
        let mut select = None;
        for entry in entries {
            let Some(ClosedItem::Tab { tab, index, .. }) = self
                .store
                .closed()
                .take(Some(*entry))
                .map(|entry| entry.item)
            else {
                continue;
            };
            let was_front = front.is_some_and(|id| id.get() == tab.id);
            let id = self.restored_tab(tab);
            self.browser.move_tab(id, index);
            if was_front {
                select = Some(id);
            }
        }
        order::tidy(&mut self.browser.tabs);
        if let Some(id) = select {
            self.select_tab(id);
        }
    }

    /// Which tab to show when `closing` go, the active one with them.
    pub(super) fn tab_after_closing(&self, closing: &[TabId]) -> Option<TabId> {
        let tabs = &self.browser.tabs;
        let stays = |tab: &&solene_core::TabState| !closing.contains(&tab.id);
        let wanted = self.browser.active_tab_id().and_then(|active| {
            let next = self.extensions.successors.get(&active)?;
            tabs.iter().filter(stays).find(|tab| tab.id == *next)
        });
        if let Some(tab) = wanted {
            return Some(tab.id);
        }
        if self.config.text("tabs.close_selects") == "recent" {
            let recent = tabs.iter().filter(stays).max_by_key(|tab| tab.used);
            if let Some(tab) = recent.filter(|tab| tab.used > 0) {
                return Some(tab.id);
            }
        }
        let at = self.browser.index_of(self.browser.active_tab_id()?)?;
        let group = tabs[at].group;
        let (before, after) = (&tabs[..at], &tabs[at..]);
        let in_group = |tab: &&solene_core::TabState| group.is_some() && tab.group == group;
        after
            .iter()
            .filter(stays)
            .find(in_group)
            .or_else(|| before.iter().rev().filter(stays).find(in_group))
            .or_else(|| after.iter().find(stays))
            .or_else(|| before.iter().rev().find(stays))
            .map(|tab| tab.id)
    }
}
