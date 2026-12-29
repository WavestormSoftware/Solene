use std::sync::Arc;

use crate::ids::{TabId, ViewId};
use crate::trail::Trail;

#[derive(Debug, Clone, PartialEq)]
pub enum LoadState {
    NewTab,
    Loading { progress: Option<f32> },
    Loaded,
    Failed { message: String },
    Crashed { message: String },
}

impl LoadState {
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading { .. })
    }

    pub fn is_new_tab(&self) -> bool {
        matches!(self, Self::NewTab)
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }

    pub fn is_crashed(&self) -> bool {
        matches!(self, Self::Crashed { .. })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NavigationState {
    pub load: LoadState,
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

impl Default for NavigationState {
    fn default() -> Self {
        Self {
            load: LoadState::NewTab,
            can_go_back: false,
            can_go_forward: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TabState {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub navigation: NavigationState,
    pub pinned: bool,
    /// The web view. It stays alive, out of sight, while the tab shows one of
    /// Solene's own pages.
    pub view: Option<ViewId>,
    pub private: bool,
    /// Every page this tab has been at.
    pub trail: Trail,
    pub muted: bool,
    /// Id of its tab group.
    pub group: Option<i64>,
    /// Unix seconds of the last time it was the active tab.
    pub last_active: i64,
    /// Order of use in this window, higher is later. For switching by recency.
    pub used: u64,
    /// The engine's own state of the page, to bring a sleeping, closed or
    /// restored tab back as it was.
    pub snapshot: Option<Arc<[u8]>>,
}

impl TabState {
    pub const NEW_TAB_URL: &'static str = "solene://newtab";

    pub fn new(id: TabId) -> Self {
        Self {
            id,
            title: "New Tab".to_string(),
            url: Self::NEW_TAB_URL.to_string(),
            navigation: NavigationState::default(),
            pinned: false,
            view: None,
            private: false,
            trail: Trail::internal(Self::NEW_TAB_URL, "New Tab"),
            muted: false,
            group: None,
            last_active: 0,
            used: 0,
            snapshot: None,
        }
    }

    pub fn is_new_tab(&self) -> bool {
        self.url.is_empty() || self.url == Self::NEW_TAB_URL || self.navigation.load.is_new_tab()
    }

    pub fn is_loading(&self) -> bool {
        self.navigation.load.is_loading()
    }

    /// The web view when it is what the tab shows.
    pub fn shown_view(&self) -> Option<ViewId> {
        self.view.filter(|_| self.trail.shows_web())
    }

    /// Shows a page that isn't in memory. Selecting the tab loads it.
    pub fn is_asleep(&self) -> bool {
        self.view.is_none()
            && self.trail.shows_web()
            && matches!(self.navigation.load, LoadState::Loaded)
    }

    pub fn sync_history_flags(&mut self) {
        self.navigation.can_go_back = self.trail.can_go_back();
        self.navigation.can_go_forward = self.trail.can_go_forward();
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BrowserState {
    pub tabs: Vec<TabState>,
    pub active_tab: Option<TabId>,
    next_tab_id: u64,
}

impl Default for BrowserState {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserState {
    pub fn new() -> Self {
        let mut state = Self {
            tabs: Vec::new(),
            active_tab: None,
            next_tab_id: 1,
        };
        let id = state.new_tab("", "New Tab");
        state.active_tab = Some(id);
        state
    }

    pub fn new_tab(&mut self, url: impl Into<String>, title: impl Into<String>) -> TabId {
        let id = TabId(self.next_tab_id);
        self.next_tab_id += 1;
        let mut tab = TabState::new(id);
        tab.url = url.into();
        tab.title = title.into();
        if tab.url.trim().is_empty() {
            tab.url = TabState::NEW_TAB_URL.to_string();
            tab.navigation.load = LoadState::NewTab;
        } else if !tab.url.eq_ignore_ascii_case(TabState::NEW_TAB_URL) {
            tab.navigation.load = LoadState::Loaded;
            tab.trail = if tab.url.starts_with("solene://") {
                Trail::internal(tab.url.clone(), tab.title.clone())
            } else {
                Trail::web(tab.url.clone(), tab.title.clone())
            };
        }
        self.tabs.push(tab);
        id
    }

    pub fn close_tab(&mut self, id: TabId) -> Option<TabId> {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return self.active_tab;
        };
        let was_active = self.active_tab == Some(id);
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            let new_id = self.new_tab("", "New Tab");
            self.active_tab = Some(new_id);
        } else if was_active {
            let next_index = index.min(self.tabs.len() - 1);
            self.active_tab = Some(self.tabs[next_index].id);
        }
        self.active_tab
    }

    pub fn select_tab(&mut self, id: TabId) -> bool {
        let used = self.tabs.iter().map(|tab| tab.used).max().unwrap_or(0) + 1;
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        tab.used = used;
        self.active_tab = Some(id);
        true
    }

    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// Move a tab to `index`. Pinned tabs stay in front of the others.
    pub fn move_tab(&mut self, id: TabId, index: usize) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let tab = self.tabs.remove(from);
        let pinned = self.tabs.iter().filter(|tab| tab.pinned).count();
        let index = if tab.pinned {
            index.min(pinned)
        } else {
            index.clamp(pinned, self.tabs.len())
        };
        self.tabs.insert(index, tab);
        index != from
    }

    pub fn active_tab_id(&self) -> Option<TabId> {
        self.active_tab
    }

    pub fn active_tab(&self) -> Option<&TabState> {
        let id = self.active_tab?;
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabState> {
        let id = self.active_tab?;
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    pub fn tab(&self, id: TabId) -> Option<&TabState> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut TabState> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    /// Pinning moves the tab to the end of the pinned ones, unpinning to the
    /// start of the rest. A pinned tab is in no group.
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        if tab.pinned == pinned {
            return true;
        }
        tab.pinned = pinned;
        if pinned {
            tab.group = None;
        }
        let edge = self.tabs.iter().filter(|tab| tab.pinned).count();
        self.move_tab(id, if pinned { edge.saturating_sub(1) } else { edge });
        true
    }

    pub fn set_view(&mut self, id: TabId, view: Option<ViewId>) -> bool {
        if let Some(tab) = self.tab_mut(id) {
            tab.view = view;
            if view.is_some() && !tab.trail.has_web() {
                tab.trail = Trail::web(tab.url.clone(), tab.title.clone());
            }
            true
        } else {
            false
        }
    }

    pub fn begin_navigation(&mut self, id: TabId, url: impl Into<String>) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        let url = url.into();
        let is_new_tab = url.trim().is_empty() || url.eq_ignore_ascii_case(TabState::NEW_TAB_URL);
        if is_new_tab {
            tab.url = TabState::NEW_TAB_URL.to_string();
            tab.title = "New Tab".to_string();
            tab.navigation.load = LoadState::NewTab;
            tab.trail.open_internal(TabState::NEW_TAB_URL, "New Tab");
        } else {
            tab.url = url;
            tab.navigation.load = LoadState::Loading { progress: None };
            if !tab.url.starts_with("solene://") {
                tab.trail.open_web(&tab.url, "");
            }
        }
        tab.sync_history_flags();
        true
    }

    pub fn set_progress(&mut self, id: TabId, progress: f32) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        if tab.navigation.load.is_loading() {
            tab.navigation.load = LoadState::Loading {
                progress: Some(progress.clamp(0.0, 1.0)),
            };
        }
        true
    }

    pub fn set_url(&mut self, id: TabId, url: impl Into<String>) -> bool {
        if let Some(tab) = self.tab_mut(id) {
            tab.url = url.into();
            true
        } else {
            false
        }
    }

    pub fn set_title(&mut self, id: TabId, title: impl Into<String>) -> bool {
        if let Some(tab) = self.tab_mut(id) {
            tab.title = title.into();
            true
        } else {
            false
        }
    }

    pub fn finish_load(&mut self, id: TabId, url: Option<&str>, title: Option<&str>) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        if let Some(url) = url {
            tab.url = url.to_string();
        }
        if let Some(title) = title {
            tab.title = title.to_string();
        }
        tab.navigation.load = LoadState::Loaded;
        true
    }

    pub fn fail_load(&mut self, id: TabId, message: impl Into<String>) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        tab.navigation.load = LoadState::Failed {
            message: message.into(),
        };
        true
    }

    pub fn crash(&mut self, id: TabId, reason: impl Into<String>) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        tab.navigation.load = LoadState::Crashed {
            message: reason.into(),
        };
        true
    }

    pub fn set_history_flags(
        &mut self,
        id: TabId,
        can_go_back: bool,
        can_go_forward: bool,
    ) -> bool {
        if let Some(tab) = self.tab_mut(id) {
            tab.navigation.can_go_back = can_go_back;
            tab.navigation.can_go_forward = can_go_forward;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_one_active_new_tab() {
        let state = BrowserState::new();
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.active_tab, Some(state.tabs[0].id));
        assert!(state.active_tab().unwrap().is_new_tab());
    }

    #[test]
    fn closing_last_tab_creates_a_new_one() {
        let mut state = BrowserState::new();
        let first = state.tabs[0].id;
        let active = state.close_tab(first).unwrap();
        assert_ne!(first, active);
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.active_tab, Some(active));
    }

    #[test]
    fn navigation_and_failure_update_tab() {
        let mut state = BrowserState::new();
        let id = state.tabs[0].id;
        assert!(state.begin_navigation(id, "https://example.com"));
        assert!(state.active_tab().unwrap().is_loading());
        assert!(state.set_title(id, "Example"));
        assert!(state.finish_load(id, Some("https://example.com/"), Some("Example Domain")));
        let tab = state.active_tab().unwrap();
        assert_eq!(tab.navigation.load, LoadState::Loaded);
        assert_eq!(tab.title, "Example Domain");
        assert!(state.fail_load(id, "offline"));
        assert!(state.active_tab().unwrap().navigation.load.is_failed());
        assert!(state.crash(id, "renderer gone"));
        assert!(state.active_tab().unwrap().navigation.load.is_crashed());
    }
}
