//! Where a tab goes. Pinned tabs come first and are in no group, the tabs of a
//! group are neighbours. [`tidy`] brings any list back to that.

use solene_core::{BrowserState, TabId, TabState};

/// A place between the tabs that aren't being moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Slot {
    pub(super) index: usize,
    pub(super) pinned: bool,
    pub(super) group: Option<i64>,
}

/// Put `moving` at `slot`, in the order given. A whole group keeps itself.
pub(super) fn place(browser: &mut BrowserState, moving: &[TabId], slot: Slot, whole_group: bool) {
    let mut taken = Vec::new();
    for id in moving {
        if let Some(at) = browser.index_of(*id) {
            taken.push(browser.tabs.remove(at));
        }
    }
    let at = slot.index.min(browser.tabs.len());
    for (offset, mut tab) in taken.into_iter().enumerate() {
        tab.pinned = slot.pinned;
        if slot.pinned {
            tab.group = None;
        } else if !whole_group {
            tab.group = slot.group;
        }
        browser.tabs.insert(at + offset, tab);
    }
    tidy(&mut browser.tabs);
}

pub(crate) fn tidy(tabs: &mut Vec<TabState>) {
    for tab in tabs.iter_mut().filter(|tab| tab.pinned) {
        tab.group = None;
    }
    let mut keyed: Vec<_> = std::mem::take(tabs)
        .into_iter()
        .enumerate()
        .map(|(index, tab)| (index, index, tab))
        .collect();
    let starts: Vec<_> = keyed.iter().map(|(at, _, tab)| (*at, tab.group)).collect();
    for (rank, _, tab) in &mut keyed {
        let Some(group) = tab.group else { continue };
        // Everyone takes the rank of the first of the group.
        if let Some((first, _)) = starts.iter().find(|(_, other)| *other == Some(group)) {
            *rank = *first;
        }
    }
    keyed.sort_by_key(|(rank, index, tab)| (!tab.pinned, *rank, *index));
    tabs.extend(keyed.into_iter().map(|(_, _, tab)| tab));
}

pub(super) fn members(tabs: &[TabState], group: i64) -> Vec<TabId> {
    tabs.iter()
        .filter(|tab| tab.group == Some(group))
        .map(|tab| tab.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser(spec: &str) -> BrowserState {
        // "p" pinned, "-" loose, a digit is the group.
        let mut browser = BrowserState::new();
        browser.tabs.clear();
        for mark in spec.chars() {
            let id = browser.new_tab("https://a.org/", "");
            let tab = browser.tab_mut(id).unwrap();
            tab.pinned = mark == 'p';
            tab.group = mark.to_digit(10).map(i64::from);
        }
        browser
    }

    fn ids(browser: &BrowserState) -> Vec<u64> {
        // The first tab of a browser had id 1, so ours start at 2.
        browser.tabs.iter().map(|tab| tab.id.get() - 1).collect()
    }

    #[test]
    fn tidy_keeps_groups_together_and_pins_in_front() {
        let mut state = browser("1-p1-2");
        tidy(&mut state.tabs);
        assert_eq!(ids(&state), [3, 1, 4, 2, 5, 6]);
    }

    #[test]
    fn a_tab_joins_and_leaves_a_group_by_its_slot() {
        let mut state = browser("-11-");
        let slot = |index, group| Slot {
            index,
            pinned: false,
            group,
        };
        place(&mut state, &[TabId(2)], slot(1, Some(1)), false);
        assert_eq!(ids(&state), [2, 1, 3, 4]);
        assert_eq!(state.tabs[1].group, Some(1));
        place(&mut state, &[TabId(2)], slot(3, None), false);
        assert_eq!(ids(&state), [2, 3, 4, 1]);
        assert_eq!(state.tabs[3].group, None);
    }

    #[test]
    fn a_group_moves_as_one_and_pinning_leaves_the_group() {
        let mut state = browser("p--11");
        let group = members(&state.tabs, 1);
        let slot = Slot {
            index: 1,
            pinned: false,
            group: None,
        };
        place(&mut state, &group, slot, true);
        assert_eq!(ids(&state), [1, 4, 5, 2, 3]);
        assert_eq!(state.tabs[2].group, Some(1));
        let slot = Slot {
            index: 0,
            pinned: true,
            group: None,
        };
        place(&mut state, &[TabId(5)], slot, false);
        assert_eq!(ids(&state), [4, 1, 5, 2, 3]);
        assert!(state.tabs[0].pinned && state.tabs[0].group.is_none());
    }
}
