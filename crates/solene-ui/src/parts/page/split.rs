//! Two pages side by side. A split belongs to its two tabs: it shows while one
//! of them is the active tab, and that one has the keyboard.

use rune::{Cursor, El, Key, KeyEvent, Orientation, Phase, Tx, el};
use solene_core::{TabId, ViewId};
use solene_store::SessionSplit;

use super::card::GAP;
use crate::shell::{on_drag, on_key};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui;

/// Neither side gets smaller than this.
const MIN_SIDE: f32 = 280.0;
/// Less room than this and only the active page shows.
pub(super) const ROOM: f32 = MIN_SIDE * 2.0 + GAP;
/// A window narrower than this shows one page, also without a sidebar.
const MIN_WINDOW: f32 = 700.0;
const KEY_STEP: f32 = 0.02;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pair {
    pub(crate) tabs: [TabId; 2],
    /// The left side's part of the width.
    share: f32,
}

pub(crate) struct Split {
    pairs: Vec<Pair>,
    /// The area is wide enough for two.
    pub(super) room: bool,
    /// The pair that showed last, to notice when it goes.
    showing: Option<[TabId; 2]>,
    drag_from: f32,
}

impl Default for Split {
    fn default() -> Self {
        Self {
            pairs: Vec::new(),
            room: true,
            showing: None,
            drag_from: 0.5,
        }
    }
}

/// Width of the left side, on a whole point.
pub(super) fn left_width(pair: &Pair, width: f32) -> f32 {
    let free = (width - GAP).max(0.0);
    let most = (free - MIN_SIDE).max(MIN_SIDE);
    (free * pair.share).clamp(MIN_SIDE, most).round()
}

impl State {
    fn split_pair(&self) -> Option<&Pair> {
        let active = self.browser.active_tab_id()?;
        self.parts
            .page
            .split
            .pairs
            .iter()
            .find(|pair| pair.tabs.contains(&active))
            .filter(|pair| pair.tabs.iter().all(|tab| self.browser.tab(*tab).is_some()))
    }

    /// The split on screen now.
    pub(crate) fn split_shown(&self) -> Option<&Pair> {
        let room = self.parts.page.split.room && !self.is_page_fullscreen();
        self.split_pair().filter(|_| room)
    }

    /// Which half of the split on screen shows this tab.
    pub(crate) fn split_half(&self, tab: TabId) -> Option<usize> {
        self.split_shown()?.tabs.iter().position(|id| *id == tab)
    }

    /// The tabs on screen, left to right.
    pub(crate) fn visible_tabs(&self) -> Vec<TabId> {
        match self.split_shown() {
            Some(pair) => pair.tabs.to_vec(),
            None => self.browser.active_tab_id().into_iter().collect(),
        }
    }

    /// Every web page on screen. [`State::active_view`] is the one with focus.
    pub(crate) fn visible_views(&self) -> Vec<ViewId> {
        self.visible_tabs()
            .into_iter()
            .filter_map(|id| self.browser.tab(id)?.shown_view())
            .collect()
    }

    /// Drop splits that lost a tab, and keep the other half in front.
    /// Every split of this window, also those that don't show now.
    pub(crate) fn split_pairs(&self) -> impl Iterator<Item = [TabId; 2]> + '_ {
        self.parts.page.split.pairs.iter().map(|pair| pair.tabs)
    }

    pub(crate) fn settle_split(&mut self) {
        let dead: Vec<Pair> = {
            let browser = &self.browser;
            let split = &mut self.parts.page.split;
            let alive = |pair: &Pair| pair.tabs.iter().all(|tab| browser.tab(*tab).is_some());
            let dead = split.pairs.iter().filter(|p| !alive(p)).cloned().collect();
            split.pairs.retain(alive);
            dead
        };
        for pair in dead {
            let left = pair
                .tabs
                .into_iter()
                .find(|id| self.browser.tab(*id).is_some());
            if let Some(left) = left
                && self.parts.page.split.showing == Some(pair.tabs)
                && self.browser.active_tab_id() != Some(left)
            {
                self.select_tab(left);
            }
        }
        let now = self.split_shown().map(|pair| pair.tabs);
        if now.is_none() && self.parts.page.split.showing.is_some() {
            self.parts.page.layout.sizes = [None, None];
        }
        self.parts.page.split.showing = now;
        for id in now.into_iter().flatten() {
            if self.browser.tab(id).is_some_and(|tab| tab.is_asleep()) {
                self.wake_tab(id);
            }
        }
    }

    pub(super) fn toggle_split(&mut self, tx: &mut Tx) {
        let Some(active) = self.browser.active_tab_id() else {
            return;
        };
        let pairs = &mut self.parts.page.split.pairs;
        let before = pairs.len();
        pairs.retain(|pair| !pair.tabs.contains(&active));
        if pairs.len() == before {
            let other = self.partner_for(active);
            self.split_with(active, other);
        }
        self.sync_view_state();
        tx.motion(self.motion().gentle());
    }

    /// The tab next to the active one that isn't in a split. A new tab when
    /// there is none.
    fn partner_for(&mut self, active: TabId) -> TabId {
        let private = self.browser.tab(active).is_some_and(|tab| tab.private);
        let taken = |id: TabId| {
            let pairs = &self.parts.page.split.pairs;
            pairs.iter().any(|pair| pair.tabs.contains(&id))
        };
        let tabs = &self.browser.tabs;
        let at = tabs.iter().position(|tab| tab.id == active).unwrap_or(0);
        let free = tabs[at + 1..]
            .iter()
            .chain(tabs[..at].iter().rev())
            .find(|tab| !taken(tab.id))
            .map(|tab| tab.id);
        free.unwrap_or_else(|| {
            let id = self.browser.new_tab("", "New Tab");
            if let Some(tab) = self.browser.tab_mut(id) {
                tab.private = private;
            }
            self.browser.select_tab(active);
            id
        })
    }

    /// Show two tabs next to each other, the active one on the left.
    pub(crate) fn split_with(&mut self, left: TabId, right: TabId) {
        if left == right {
            return;
        }
        let pairs = &mut self.parts.page.split.pairs;
        pairs.retain(|pair| !pair.tabs.contains(&left) && !pair.tabs.contains(&right));
        pairs.push(Pair {
            tabs: [left, right],
            share: 0.5,
        });
    }

    /// All splits, for the session.
    pub(crate) fn splits(&self) -> impl Iterator<Item = SessionSplit> + '_ {
        self.parts.page.split.pairs.iter().map(|pair| SessionSplit {
            tabs: pair.tabs.map(TabId::get),
            share: pair.share,
        })
    }

    pub(crate) fn restore_split(&mut self, tabs: [TabId; 2], share: f32) {
        self.split_with(tabs[0], tabs[1]);
        let pairs = &mut self.parts.page.split.pairs;
        if let Some(pair) = pairs.iter_mut().find(|pair| pair.tabs == tabs) {
            pair.share = share;
        }
    }

    fn split_pair_mut(&mut self) -> Option<&mut Pair> {
        let tabs = self.split_pair()?.tabs;
        let pairs = &mut self.parts.page.split.pairs;
        pairs.iter_mut().find(|pair| pair.tabs == tabs)
    }

    pub(super) fn swap_split(&mut self, tx: &mut Tx) {
        let Some(pair) = self.split_pair_mut() else {
            return;
        };
        pair.tabs.swap(0, 1);
        pair.share = 1.0 - pair.share;
        // Same tabs, so nothing went away.
        let tabs = pair.tabs;
        self.parts.page.split.showing = Some(tabs);
        self.parts.page.layout.sizes.swap(0, 1);
        self.sync_view_state();
        tx.motion(self.motion().gentle());
    }

    /// Give the other half the keyboard.
    pub(super) fn focus_other_half(&mut self) -> bool {
        let active = self.browser.active_tab_id();
        let Some(pair) = self.split_shown() else {
            return false;
        };
        let other = pair.tabs[usize::from(Some(pair.tabs[0]) == active)];
        self.select_tab(other);
        true
    }

    fn set_share(&mut self, share: f32, width: f32) {
        let free = (width - GAP).max(1.0);
        let least = (MIN_SIDE / free).min(0.5);
        // The middle holds a little.
        let share = if (share - 0.5).abs() * free < 10.0 {
            0.5
        } else {
            share
        };
        if let Some(pair) = self.split_pair_mut() {
            pair.share = share.clamp(least, 1.0 - least);
        }
    }
}

pub(super) fn window_has_room(width: f32) -> bool {
    width >= MIN_WINDOW
}

/// The gap between the halves. `width` is of the whole area.
pub(super) fn divider(t: &ThemeTokens, pair: &Pair, width: f32) -> El {
    let share = pair.share;
    let mark = el()
        .size(3.0, 36.0)
        .radius(ui::radius(t, 1.5))
        .fill(t.text.alpha(0.18));
    el().key("split-divider")
        .role("slider")
        .orientation(Orientation::Horizontal)
        .label("Split position")
        .description("Drag, or press Left and Right. Double click for half.")
        .a11y_value(format!("{:.0} %", share * 100.0))
        .w(GAP)
        .h_full()
        .center()
        .hit_slop_xy(3.0, 0.0)
        .cursor(Cursor::ResizeEw)
        .focusable(true)
        .on_drag(on_drag(move |s, drag, tx| {
            s.hold_page_size(drag.phase != Phase::Up);
            if drag.phase == Phase::Down {
                s.parts.page.split.drag_from = share;
                if drag.clicks >= 2 {
                    s.set_share(0.5, width);
                    tx.motion(s.motion().standard());
                }
            } else if drag.cancelled() || drag.escaped() {
                let from = s.parts.page.split.drag_from;
                s.set_share(from, width);
            } else if drag.phase == Phase::Move {
                let from = s.parts.page.split.drag_from;
                s.set_share(from + drag.dx / (width - GAP).max(1.0), width);
            }
        }))
        .on_key(on_key(move |s, event: &KeyEvent, _tx| {
            let share = match event.key {
                Key::Left => share - KEY_STEP,
                Key::Right => share + KEY_STEP,
                Key::Home => 0.0,
                Key::End => 1.0,
                Key::Enter => 0.5,
                _ => return false,
            };
            // Past the middle, or the pull to it would hold a key press back.
            if let Some(pair) = s.split_pair_mut() {
                let least = (MIN_SIDE / (width - GAP).max(1.0)).min(0.5);
                pair.share = share.clamp(least, 1.0 - least);
            }
            true
        }))
        .child(mark)
}
