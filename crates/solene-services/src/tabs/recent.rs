//! Ctrl+Tab through tabs in the order they were last used.

use solene_core::TabId;

/// Tabs of one window, most recently used first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecentOrder {
    order: Vec<TabId>,
}

impl RecentOrder {
    pub fn activated(&mut self, id: TabId) {
        self.closed(id);
        self.order.insert(0, id);
    }

    /// A tab opened in the background comes right after the current one.
    pub fn opened_in_background(&mut self, id: TabId) {
        if !self.order.contains(&id) {
            self.order.insert(self.order.len().min(1), id);
        }
    }

    pub fn closed(&mut self, id: TabId) {
        self.order.retain(|known| *known != id);
    }

    pub fn as_slice(&self) -> &[TabId] {
        &self.order
    }

    /// Starts switching. The first step goes to the previous tab.
    pub fn switcher(&self) -> Switcher {
        Switcher {
            tabs: self.order.clone(),
            selected: 0,
        }
    }
}

/// Lives while Ctrl is held. The order changes only when a tab is chosen, so
/// one press always flips between the last two tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switcher {
    tabs: Vec<TabId>,
    selected: usize,
}

impl Switcher {
    pub fn tabs(&self) -> &[TabId] {
        &self.tabs
    }

    pub fn selected(&self) -> Option<TabId> {
        self.tabs.get(self.selected).copied()
    }

    /// Moves by `step`, around either end.
    pub fn step(&mut self, step: isize) -> Option<TabId> {
        let count = self.tabs.len() as isize;
        if count > 0 {
            self.selected = (self.selected as isize + step % count).rem_euclid(count) as usize;
        }
        self.selected()
    }

    /// Selects a tab under the pointer.
    pub fn select(&mut self, id: TabId) {
        if let Some(at) = self.tabs.iter().position(|tab| *tab == id) {
            self.selected = at;
        }
    }

    /// A tab closed while switching. The selection stays or moves to the next.
    pub fn closed(&mut self, id: TabId) {
        let Some(at) = self.tabs.iter().position(|tab| *tab == id) else {
            return;
        };
        self.tabs.remove(at);
        if at < self.selected || self.selected == self.tabs.len() {
            self.selected = self.selected.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(ids: &[u64]) -> RecentOrder {
        let mut order = RecentOrder::default();
        for id in ids.iter().rev() {
            order.activated(TabId::new(*id));
        }
        order
    }

    #[test]
    fn one_step_flips_between_two_tabs() {
        let mut order = order(&[1, 2, 3]);
        for expected in [2, 1, 2] {
            let chosen = order.switcher().step(1).unwrap();
            assert_eq!(chosen.get(), expected);
            order.activated(chosen);
        }
        order.opened_in_background(TabId::new(9));
        assert_eq!(
            order.as_slice().iter().map(|t| t.get()).collect::<Vec<_>>(),
            [2, 9, 1, 3]
        );
    }

    #[test]
    fn steps_wrap_and_survive_closing() {
        let mut switcher = order(&[1, 2, 3]).switcher();
        assert_eq!(switcher.step(-1).unwrap().get(), 3);
        assert_eq!(switcher.step(1).unwrap().get(), 1);
        assert_eq!(switcher.step(-7).unwrap().get(), 3);
        switcher.closed(TabId::new(1));
        assert_eq!(switcher.selected().unwrap().get(), 3);
        switcher.closed(TabId::new(3));
        assert_eq!(switcher.selected().unwrap().get(), 2);
        switcher.closed(TabId::new(2));
        assert_eq!(switcher.step(1), None);
    }
}
