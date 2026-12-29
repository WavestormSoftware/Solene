//! Tab order with pinned tabs first and groups that always stay together.

use solene_core::TabId;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub u64);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Group {
    pub title: String,
    /// Name of a theme colour.
    pub color: String,
    pub collapsed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Item {
    tab: TabId,
    group: Option<GroupId>,
}

/// The tabs of one window. Pinned tabs come first and belong to no group,
/// tabs of a group are neighbours, and no group is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Strip {
    pinned: usize,
    items: Vec<Item>,
    groups: BTreeMap<GroupId, Group>,
    next_group: u64,
}

impl Strip {
    pub fn tabs(&self) -> impl ExactSizeIterator<Item = TabId> + '_ {
        self.items.iter().map(|item| item.tab)
    }

    pub fn position(&self, tab: TabId) -> Option<usize> {
        self.items.iter().position(|item| item.tab == tab)
    }

    pub fn is_pinned(&self, tab: TabId) -> bool {
        self.position(tab).is_some_and(|at| at < self.pinned)
    }

    pub fn group_of(&self, tab: TabId) -> Option<GroupId> {
        self.items[self.position(tab)?].group
    }

    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.get(&id)
    }

    pub fn group_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.groups.get_mut(&id)
    }

    pub fn members(&self, id: GroupId) -> impl Iterator<Item = TabId> + '_ {
        self.items
            .iter()
            .filter(move |item| item.group == Some(id))
            .map(|item| item.tab)
    }

    /// Tabs that are drawn: members of collapsed groups are hidden, except the
    /// active one.
    pub fn visible(&self, active: Option<TabId>) -> Vec<TabId> {
        let hidden = |item: &Item| {
            item.group
                .and_then(|id| self.groups.get(&id))
                .is_some_and(|group| group.collapsed)
                && Some(item.tab) != active
        };
        self.items
            .iter()
            .filter(|item| !hidden(item))
            .map(|item| item.tab)
            .collect()
    }

    /// Adds a tab at the end, or right after `opener` and in its group.
    pub fn open(&mut self, tab: TabId, opener: Option<TabId>) {
        if self.position(tab).is_some() {
            return;
        }
        let (at, group) = match opener.and_then(|opener| self.position(opener)) {
            Some(at) if at >= self.pinned => (at + 1, self.items[at].group),
            Some(_) => (self.pinned, None),
            None => (self.items.len(), None),
        };
        self.items.insert(at, Item { tab, group });
    }

    /// Removes a tab and returns the one to show instead: a neighbour in the
    /// same group if possible, else the next tab, else the previous.
    pub fn close(&mut self, tab: TabId) -> Option<TabId> {
        let at = self.position(tab)?;
        let item = self.items.remove(at);
        self.pinned -= usize::from(at < self.pinned);
        self.drop_empty_groups();
        let next = self.items.get(at);
        let previous = at.checked_sub(1).and_then(|at| self.items.get(at));
        let same_group = |other: &&Item| item.group.is_some() && other.group == item.group;
        next.filter(same_group)
            .or(previous.filter(same_group))
            .or(next)
            .or(previous)
            .map(|item| item.tab)
    }

    pub fn set_pinned(&mut self, tab: TabId, pinned: bool) {
        let Some(at) = self.position(tab) else {
            return;
        };
        if pinned == (at < self.pinned) {
            return;
        }
        self.items.remove(at);
        if !pinned {
            self.pinned -= 1;
        }
        self.items.insert(self.pinned, Item { tab, group: None });
        if pinned {
            self.pinned += 1;
        }
        self.drop_empty_groups();
    }

    /// Moves a tab to `index`, counted without the tab itself. It stays on its
    /// side of the pinned border. Inside a group it joins, elsewhere it leaves.
    pub fn move_tab(&mut self, tab: TabId, index: usize) {
        let Some(at) = self.position(tab) else {
            return;
        };
        let was_pinned = at < self.pinned;
        let mut item = self.items.remove(at);
        let index = if was_pinned {
            index.min(self.pinned - 1)
        } else {
            index.clamp(self.pinned, self.items.len())
        };
        let before = index.checked_sub(1).and_then(|at| self.items[at].group);
        let after = self.items.get(index).and_then(|next| next.group);
        item.group = if before.is_some() && before == after {
            before
        } else {
            // At the edge of its own group it still belongs there.
            item.group
                .filter(|_| item.group == before || item.group == after)
        };
        self.items.insert(index, item);
        self.drop_empty_groups();
    }

    /// Makes a group of the given tabs where the first of them stands. Pinned
    /// tabs are left out.
    pub fn create_group(&mut self, tabs: &[TabId], group: Group) -> Option<GroupId> {
        let first = self.items[self.pinned..]
            .iter()
            .position(|item| tabs.contains(&item.tab))?;
        let id = GroupId(self.next_group);
        self.next_group += 1;
        self.groups.insert(id, group);
        let mut at = self.pinned + first;
        // Do not split the group that surrounds the first tab.
        if let Some(around) = self.items[at].group {
            while at > self.pinned && self.items[at - 1].group == Some(around) {
                at -= 1;
            }
        }
        self.gather(tabs, id, at);
        Some(id)
    }

    /// Adds tabs at the end of a group.
    pub fn add_to_group(&mut self, tabs: &[TabId], id: GroupId) {
        if let Some(last) = self.items.iter().rposition(|item| item.group == Some(id)) {
            self.gather(tabs, id, last + 1);
        }
    }

    fn gather(&mut self, tabs: &[TabId], id: GroupId, at: usize) {
        let pinned = self.pinned;
        let chosen = |index: usize, item: &Item| {
            index >= pinned && tabs.contains(&item.tab) && item.group != Some(id)
        };
        let before = self.items[..at]
            .iter()
            .enumerate()
            .filter(|(i, item)| chosen(*i, item))
            .count();
        let mut moved = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        for (index, item) in self.items.iter().enumerate() {
            if chosen(index, item) {
                moved.push(Item {
                    group: Some(id),
                    ..*item
                });
            } else {
                kept.push(*item);
            }
        }
        kept.splice(at - before..at - before, moved);
        self.items = kept;
        self.drop_empty_groups();
    }

    /// Takes a tab out of its group and puts it right behind it.
    pub fn remove_from_group(&mut self, tab: TabId) {
        let Some(id) = self.group_of(tab) else {
            return;
        };
        let last = self.items.iter().rposition(|item| item.group == Some(id));
        if let (Some(at), Some(last)) = (self.position(tab), last) {
            self.items.remove(at);
            self.items.insert(last, Item { tab, group: None });
        }
        self.drop_empty_groups();
    }

    /// Dissolves a group. Its tabs stay where they are.
    pub fn ungroup(&mut self, id: GroupId) {
        for item in &mut self.items {
            item.group = item.group.filter(|group| *group != id);
        }
        self.groups.remove(&id);
    }

    /// Moves a whole group so that it starts near `index`, counted without its
    /// own tabs, and never inside another group.
    pub fn move_group(&mut self, id: GroupId, index: usize) {
        let (moved, mut rest): (Vec<Item>, Vec<Item>) =
            self.items.iter().partition(|item| item.group == Some(id));
        let mut at = index.clamp(self.pinned, rest.len());
        while at > self.pinned
            && at < rest.len()
            && rest[at].group.is_some()
            && rest[at].group == rest[at - 1].group
        {
            at += 1;
        }
        rest.splice(at..at, moved);
        self.items = rest;
    }

    /// Closes all tabs of a group and returns them.
    pub fn close_group(&mut self, id: GroupId) -> Vec<TabId> {
        let closed: Vec<TabId> = self.members(id).collect();
        self.items.retain(|item| item.group != Some(id));
        self.groups.remove(&id);
        closed
    }

    fn drop_empty_groups(&mut self) {
        let items = &self.items;
        self.groups
            .retain(|id, _| items.iter().any(|item| item.group == Some(*id)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    fn t(id: u64) -> TabId {
        TabId::new(id)
    }

    fn strip(count: u64) -> Strip {
        let mut strip = Strip::default();
        for id in 1..=count {
            strip.open(t(id), None);
        }
        strip
    }

    fn ids(strip: &Strip) -> Vec<u64> {
        strip.tabs().map(|tab| tab.get()).collect()
    }

    #[test]
    fn grouping_gathers_tabs() {
        let mut strip = strip(6);
        let id = strip.create_group(&[t(2), t(5)], Group::default()).unwrap();
        assert_eq!(ids(&strip), [1, 2, 5, 3, 4, 6]);
        strip.add_to_group(&[t(1), t(6)], id);
        assert_eq!(ids(&strip), [2, 5, 1, 6, 3, 4]);
        strip.open(t(7), Some(t(5)));
        assert_eq!(strip.group_of(t(7)), Some(id));
        strip.remove_from_group(t(2));
        assert_eq!(ids(&strip), [5, 7, 1, 6, 2, 3, 4]);
        strip.move_group(id, 99);
        assert_eq!(ids(&strip), [2, 3, 4, 5, 7, 1, 6]);
        strip.group_mut(id).unwrap().collapsed = true;
        assert_eq!(strip.visible(Some(t(7))), [t(2), t(3), t(4), t(7)]);
        assert_eq!(strip.close_group(id).len(), 4);
        assert_eq!((ids(&strip), strip.group(id)), (vec![2, 3, 4], None));
    }

    #[test]
    fn closing_picks_a_sensible_neighbour() {
        let mut strip = strip(5);
        strip.create_group(&[t(2), t(3)], Group::default());
        assert_eq!(strip.close(t(3)), Some(t(2)));
        assert_eq!(strip.close(t(2)), Some(t(4)));
        assert_eq!(strip.close(t(5)), Some(t(4)));
        assert_eq!(strip.close(t(4)), Some(t(1)));
        assert_eq!(strip.close(t(1)), None);
        assert_eq!(strip.close(t(1)), None);
    }

    #[test]
    fn moving_respects_pins_and_groups() {
        let mut strip = strip(6);
        strip.set_pinned(t(3), true);
        strip.move_tab(t(6), 0);
        assert_eq!(ids(&strip), [3, 6, 1, 2, 4, 5]);
        strip.move_tab(t(3), 4);
        assert_eq!(ids(&strip)[0], 3);
        let id = strip.create_group(&[t(1), t(2)], Group::default()).unwrap();
        strip.move_tab(t(5), 3);
        assert_eq!(ids(&strip), [3, 6, 1, 5, 2, 4]);
        assert_eq!(strip.group_of(t(5)), Some(id));
        strip.move_tab(t(5), 99);
        assert_eq!(strip.group_of(t(5)), None);
    }

    #[test]
    fn any_sequence_keeps_the_order_valid() {
        let mut g = Gen::new(16);
        for _ in 0..300 {
            let mut strip = strip(8);
            let mut ever = 8;
            for _ in 0..60 {
                let tab = t(g.below(12) as u64 + 1);
                let other = t(g.below(12) as u64 + 1);
                let id = GroupId(g.below(6) as u64);
                match g.below(11) {
                    0 => strip.open(t(9 + g.below(4) as u64), Some(tab)),
                    1 => drop(strip.close(tab)),
                    2 => strip.set_pinned(tab, true),
                    3 => strip.set_pinned(tab, false),
                    4 | 5 => strip.move_tab(tab, g.below(14)),
                    6 => drop(strip.create_group(&[tab, other], Group::default())),
                    7 => strip.add_to_group(&[tab, other], id),
                    8 => strip.remove_from_group(tab),
                    9 => strip.move_group(id, g.below(14)),
                    _ => strip.ungroup(id),
                }
                ever = ever.max(strip.items.len());
                let mut seen = Vec::new();
                let mut last = None;
                for (index, item) in strip.items.iter().enumerate() {
                    assert!(index >= strip.pinned || item.group.is_none());
                    if item.group.is_some() && item.group != last {
                        assert!(!seen.contains(&item.group), "a group was split: {strip:?}");
                        seen.push(item.group);
                    }
                    last = item.group;
                }
                assert_eq!(seen.len(), strip.groups.len());
                let mut unique = ids(&strip);
                unique.sort();
                unique.dedup();
                assert_eq!(unique.len(), strip.items.len());
                assert!(strip.pinned <= strip.items.len());
            }
            assert!(ever <= 12);
        }
    }
}
