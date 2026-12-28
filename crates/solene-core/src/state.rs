use crate::ids::{TabId, ViewId, WindowId};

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
    pub view: Option<ViewId>,
    pub private: bool,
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
        }
    }

    pub fn is_new_tab(&self) -> bool {
        self.url.is_empty() || self.url == Self::NEW_TAB_URL || self.navigation.load.is_new_tab()
    }

    pub fn is_loading(&self) -> bool {
        self.navigation.load.is_loading()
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
        if self.tabs.iter().any(|tab| tab.id == id) {
            self.active_tab = Some(id);
            true
        } else {
            false
        }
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

    pub fn set_pinned(&mut self, id: TabId, pinned: bool) -> bool {
        if let Some(tab) = self.tab_mut(id) {
            tab.pinned = pinned;
            true
        } else {
            false
        }
    }

    pub fn set_view(&mut self, id: TabId, view: Option<ViewId>) -> bool {
        if let Some(tab) = self.tab_mut(id) {
            tab.view = view;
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
        tab.url = if url.trim().is_empty() {
            TabState::NEW_TAB_URL.to_string()
        } else {
            url
        };
        if is_new_tab {
            tab.title = "New Tab".to_string();
            tab.navigation.load = LoadState::NewTab;
            tab.navigation.can_go_back = false;
            tab.navigation.can_go_forward = false;
        } else {
            tab.navigation.load = LoadState::Loading { progress: None };
        }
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
        tab.navigation.can_go_back = true;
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

/// State for one top-level browser window. Views are engine-global, while
/// tabs, active selection, private mode and focus belong to the window.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowState {
    pub id: WindowId,
    pub browser: BrowserState,
    pub private: bool,
    pub focused: bool,
    pub visible: bool,
}

impl WindowState {
    pub fn new(id: WindowId, private: bool) -> Self {
        Self {
            id,
            browser: BrowserState::new(),
            private,
            focused: true,
            visible: true,
        }
    }
}

/// Ordered set of top-level windows for one engine process. The first window
/// is always the primary (`WindowId::new(1)`).
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSet {
    pub windows: Vec<WindowState>,
    pub active: Option<WindowId>,
    next_id: u64,
}

impl Default for WindowSet {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowSet {
    pub fn new() -> Self {
        let mut set = Self {
            windows: Vec::new(),
            active: None,
            next_id: 1,
        };
        let id = set.add(false);
        set.active = Some(id);
        set
    }

    pub fn add(&mut self, private: bool) -> WindowId {
        let id = WindowId::new(self.next_id);
        self.next_id += 1;
        self.windows.push(WindowState::new(id, private));
        if self.active.is_none() {
            self.active = Some(id);
        }
        id
    }

    pub fn active_window(&self) -> Option<&WindowState> {
        let id = self.active?;
        self.window(id)
    }

    pub fn active_window_mut(&mut self) -> Option<&mut WindowState> {
        let id = self.active?;
        self.window_mut(id)
    }

    pub fn window(&self, id: WindowId) -> Option<&WindowState> {
        self.windows.iter().find(|window| window.id == id)
    }

    pub fn window_mut(&mut self, id: WindowId) -> Option<&mut WindowState> {
        self.windows.iter_mut().find(|window| window.id == id)
    }

    pub fn select_window(&mut self, id: WindowId) -> bool {
        if self.window(id).is_some() {
            self.active = Some(id);
            true
        } else {
            false
        }
    }

    /// Remove a window. Closing the last window leaves no windows; the host
    /// decides whether to quit. Returns the new active window, if any.
    pub fn remove_window(&mut self, id: WindowId) -> Option<WindowId> {
        let Some(index) = self.windows.iter().position(|window| window.id == id) else {
            return self.active;
        };
        self.windows.remove(index);
        if self.active == Some(id) {
            self.active = self
                .windows
                .get(index.min(self.windows.len().saturating_sub(1)))
                .map(|window| window.id);
        }
        self.active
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
    #[test]
    fn window_set_tracks_private_and_active_windows() {
        let mut set = WindowSet::new();
        let main = set.active.unwrap();
        assert!(!set.window(main).unwrap().private);
        let private = set.add(true);
        assert!(set.window(private).unwrap().private);
        assert_eq!(set.windows.len(), 2);
        assert!(set.select_window(private));
        assert_eq!(set.active, Some(private));
        assert_eq!(set.remove_window(private), Some(main));
        assert_eq!(set.windows.len(), 1);
        assert_eq!(set.remove_window(main), None);
        assert!(set.windows.is_empty());
        let fresh = set.add(false);
        assert!(set.select_window(fresh));
    }
}
