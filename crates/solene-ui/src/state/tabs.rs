//! Tab, navigation, sidebar and menu actions.

use super::*;
use solene_core::{Step, Trail};

pub(crate) fn clamp_sidebar_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(SIDEBAR_MIN, SIDEBAR_MAX)
    } else {
        SIDEBAR_DEFAULT
    }
}

pub(crate) fn snap_sidebar_width(width: f32) -> f32 {
    let clamped = clamp_sidebar_width(width);
    if (clamped - SIDEBAR_DEFAULT).abs() <= 8.0 {
        SIDEBAR_DEFAULT
    } else {
        clamped.round()
    }
}

impl State {
    pub(crate) fn new_tab(&mut self) {
        self.release_page_input();
        let id = self.browser.new_tab("", "New Tab");
        if self.private_window
            && let Some(tab) = self.browser.tab_mut(id)
        {
            tab.private = true;
        }
        self.browser.select_tab(id);
        self.menu = None;
        self.close_suggestions();
        self.sync_address_after_tab_switch();
        self.sync_view_state();
        self.maybe_send_extension_window_report();
    }

    pub(crate) fn select_tab(&mut self, id: TabId) {
        if self.browser.active_tab_id() != Some(id) {
            if let Some(prev) = self.browser.active_tab_id() {
                self.user_action_at.remove(&prev);
            }
            self.release_page_input();
        }
        if self.browser.select_tab(id) {
            self.menu = None;
            self.close_suggestions();
            self.hovered_tab = None;
            self.sync_address_after_tab_switch();
            if self.browser.tab(id).is_some_and(|tab| tab.is_asleep()) {
                self.wake_tab(id);
            }
            let internal_refresh = self.browser.active_tab().and_then(|tab| {
                let url = tab.url.clone();
                if url.starts_with("solene://history") {
                    if self.session.history_pending.is_none() {
                        Some(url)
                    } else {
                        None
                    }
                } else if url.starts_with("solene://downloads") {
                    Some(url)
                } else {
                    None
                }
            });
            if let Some(url) = internal_refresh {
                if url.starts_with("solene://downloads") {
                    self.downloads.open = true;
                    let request_id = self.next_request();
                    self.send_untracked(EngineCommand::SyncDownloads { request_id });
                } else {
                    self.request_history_list();
                }
            }
            self.sync_view_state();
            self.maybe_send_extension_window_report();
        }
    }

    pub(crate) fn close_tab(&mut self, id: TabId) {
        let view = self.browser.tab(id).and_then(|tab| tab.view);
        self.user_action_at.remove(&id);
        self.prune_tab_prompts(id);
        self.pending_creates.remove(&id);
        self.remember_closed_tab(id);
        if self.browser.active_tab_id() == Some(id) {
            self.release_page_input();
        }
        if let Some(view_id) = view {
            self.prune_view_dialogs(view_id);
            if self.page_pointer_view == Some(view_id) {
                self.page_buttons = MouseButtons::default();
                self.page_pointer_view = None;
            }
            self.send_extension_window_report_before_close_tab(id);
            // Drop any presented frame/surface before asking the engine to close
            // the view so GPU backing-store release runs cleanly first.
            let request_id = self.next_request();
            self.send_tracked(
                request_id,
                id,
                PendingKind::CloseView,
                EngineCommand::CloseView {
                    request_id,
                    view_id,
                },
            );
            self.forget_view(view_id);
        }
        let _new_active = self.browser.close_tab(id);
        if self.hovered_tab == Some(id) {
            self.hovered_tab = None;
        }
        self.close_suggestions();
        self.sync_address_after_tab_switch();
        self.sync_view_state();
        self.maybe_send_extension_window_report();
    }

    pub(crate) fn close_active_tab(&mut self) {
        if let Some(id) = self.browser.active_tab_id() {
            self.close_tab(id);
        }
    }

    pub(crate) fn cycle_tab(&mut self, delta: i32) {
        let tabs = &self.browser.tabs;
        if tabs.len() <= 1 {
            return;
        }
        let Some(active) = self.browser.active_tab_id() else {
            return;
        };
        let Some(index) = tabs.iter().position(|tab| tab.id == active) else {
            return;
        };
        let len = tabs.len() as i32;
        let next = ((index as i32 + delta) % len + len) % len;
        let id = tabs[next as usize].id;
        self.select_tab(id);
    }

    pub(crate) fn set_pinned(&mut self, id: TabId, pinned: bool) {
        self.browser.set_pinned(id, pinned);
        self.force_extension_window_report();
    }

    pub(crate) fn toggle_pin_active(&mut self) {
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        let (id, pinned) = (tab.id, tab.pinned);
        self.browser.set_pinned(id, !pinned);
        self.force_extension_window_report();
    }

    pub(crate) fn toggle_sidebar(&mut self) {
        self.config.layout.collapsed = !self.config.layout.collapsed;
    }

    pub(crate) fn toggle_bookmark_active(&mut self) {
        if self.private_window {
            return;
        }
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        if tab.is_new_tab() {
            return;
        }
        let bookmarks = self.store.bookmarks();
        if bookmarks.remove_url(&tab.url) == 0 {
            bookmarks.add(solene_store::ROOT_FOLDER, None, &tab.title, &tab.url);
        }
    }

    pub(crate) fn sidebar_drag_start(&mut self) {
        if self.config.layout.collapsed {
            return;
        }
        self.sidebar_drag_base = self
            .sidebar_width_override
            .unwrap_or(clamp_sidebar_width(self.config.layout.sidebar_width as f32));
    }

    pub(crate) fn sidebar_drag_to(&mut self, dx: f32) {
        if self.config.layout.collapsed {
            return;
        }
        let dir = match self.config.layout.sidebar_side {
            SidebarSide::Left => 1.0,
            SidebarSide::Right => -1.0,
        };
        let raw = self.sidebar_drag_base + dx * dir;
        self.sidebar_width_override = Some(snap_sidebar_width(raw));
    }

    pub(crate) fn resize_sidebar_by(&mut self, delta: f32) {
        if self.config.layout.collapsed {
            return;
        }
        let base = self
            .sidebar_width_override
            .unwrap_or(clamp_sidebar_width(self.config.layout.sidebar_width as f32));
        self.sidebar_width_override = Some(snap_sidebar_width(base + delta));
    }

    pub(crate) fn navigate_active(&mut self, input: &str) {
        let Some(tab_id) = self.browser.active_tab_id() else {
            return;
        };
        let url = normalize_address_input(input, &self.config);
        self.session.typed = Some((tab_id, url.clone()));
        self.navigate_tab(tab_id, url);
    }

    pub(crate) fn navigate_tab(&mut self, tab_id: TabId, url: String) {
        if is_new_tab_url(&url) || internal_page_title(&url).is_some() {
            self.open_internal(tab_id, &url);
            return;
        }
        if !self.browser.begin_navigation(tab_id, url.clone()) {
            return;
        }
        if let Some(tab) = self.browser.tab_mut(tab_id) {
            // Going somewhere else: the kept state is of the page before.
            tab.snapshot = None;
        }
        let title = fallback_title(&url);
        if !title.is_empty() && title != "New Tab" {
            self.browser.set_title(tab_id, title);
        }
        let Some(view) = self.browser.tab(tab_id).map(|tab| tab.view) else {
            return;
        };
        if let Some(view_id) = view {
            let request_id = self.next_request();
            self.send_tracked(
                request_id,
                tab_id,
                PendingKind::Navigate,
                EngineCommand::Navigate {
                    request_id,
                    view_id,
                    url,
                },
            );
            self.sync_view_state();
        } else {
            if let Some(tab) = self.browser.tab_mut(tab_id) {
                tab.trail.forget_engine_entries();
                tab.sync_history_flags();
            }
            self.create_view(tab_id, url, 0);
        }
        self.refresh_address_if_idle();
    }

    /// Show one of Solene's pages. The web view stays alive behind it.
    fn open_internal(&mut self, tab_id: TabId, url: &str) {
        let title = internal_page_title(url).unwrap_or("New Tab");
        let url = if title == "New Tab" {
            TabState::NEW_TAB_URL
        } else {
            url
        };
        let Some(tab) = self.browser.tab_mut(tab_id) else {
            return;
        };
        tab.trail.open_internal(url, title);
        self.show_internal(tab_id, url.to_string(), title.to_string());
    }

    fn show_internal(&mut self, tab_id: TabId, url: String, title: String) {
        let active = self.browser.active_tab_id() == Some(tab_id);
        if active {
            self.release_page_input();
        }
        let Some(tab) = self.browser.tab_mut(tab_id) else {
            return;
        };
        tab.navigation.load = if is_new_tab_url(&url) {
            LoadState::NewTab
        } else {
            LoadState::Loaded
        };
        tab.url.clone_from(&url);
        tab.title = title;
        tab.sync_history_flags();
        self.sync_view_state();
        self.maybe_send_extension_window_report();
        self.refresh_address_if_idle();
        if active {
            self.prepare_internal_page(&url);
        }
    }

    /// Make the web view of a tab, from its kept state when there is one.
    fn create_view(&mut self, tab_id: TabId, url: String, traverse: i32) {
        let Some(tab) = self.browser.tab(tab_id) else {
            return;
        };
        let options = CreateViewOptions {
            url,
            viewport: self.viewport,
            private: tab.private,
            opener: None,
            state: tab.snapshot.as_ref().map(|state| state.to_vec()),
        };
        let request_id = self.next_request();
        self.pending_creates.insert(
            tab_id,
            PendingCreate {
                request_id,
                viewport: self.viewport,
                traverse,
            },
        );
        self.send_tracked(
            request_id,
            tab_id,
            PendingKind::CreateView,
            EngineCommand::CreateView {
                request_id,
                options,
            },
        );
    }

    /// Load a tab that shows a page without having it in memory.
    pub(crate) fn wake_tab(&mut self, tab_id: TabId) {
        self.load_from_trail(tab_id, 0);
    }

    fn load_from_trail(&mut self, tab_id: TabId, traverse: i32) {
        let Some(tab) = self.browser.tab_mut(tab_id) else {
            return;
        };
        let Some(url) = tab.trail.page().map(|(url, _)| url.to_string()) else {
            return;
        };
        let traverse = if tab.snapshot.is_some() {
            traverse
        } else {
            tab.trail.forget_engine_entries();
            0
        };
        tab.navigation.load = LoadState::Loading { progress: None };
        tab.sync_history_flags();
        self.create_view(tab_id, url, traverse);
    }

    pub(crate) fn go_back(&mut self) {
        self.travel(Trail::back);
    }

    pub(crate) fn go_forward(&mut self) {
        self.travel(Trail::forward);
    }

    /// Move through the tab's history and show what `go` arrives at.
    pub(crate) fn travel(&mut self, go: impl FnOnce(&mut Trail) -> Option<Step>) {
        let Some(tab) = self.browser.active_tab_mut() else {
            return;
        };
        let tab_id = tab.id;
        let was_web = tab.trail.shows_web();
        let step = go(&mut tab.trail);
        match step {
            Some(Step::Internal { url, title }) => self.show_internal(tab_id, url, title),
            Some(Step::Web { delta, url, title }) => {
                let view = tab.view;
                if !was_web || delta == 0 {
                    tab.url = url;
                    if !title.is_empty() {
                        tab.title = title;
                    }
                    tab.navigation.load = LoadState::Loaded;
                }
                tab.sync_history_flags();
                match view {
                    None => self.load_from_trail(tab_id, delta),
                    Some(view_id) => {
                        if let Some(load) = self.page(view_id).and_then(|page| page.load.clone())
                            && let Some(tab) = self.browser.tab_mut(tab_id)
                        {
                            tab.navigation.load = load;
                        }
                        if delta != 0 {
                            let request_id = self.next_request();
                            self.send_tracked(
                                request_id,
                                tab_id,
                                PendingKind::Traverse,
                                EngineCommand::Traverse {
                                    request_id,
                                    view_id,
                                    delta,
                                },
                            );
                        }
                    }
                }
                self.sync_view_state();
                self.maybe_send_extension_window_report();
                self.refresh_address_if_idle();
            }
            None => {}
        }
    }

    pub(crate) fn reload_or_stop(&mut self) {
        self.reload(false);
    }

    /// Reload, or stop when the page is still loading. `fresh` skips the cache.
    pub(crate) fn reload(&mut self, fresh: bool) {
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        let tab_id = tab.id;
        let loading = tab.navigation.load.is_loading();
        let url = tab.url.clone();
        if !tab.trail.shows_web() {
            if !is_new_tab_url(&url) {
                self.prepare_internal_page(&url);
            }
            return;
        }
        let Some(view_id) = tab.view else {
            if !loading {
                self.wake_tab(tab_id);
            }
            return;
        };
        let request_id = self.next_request();
        if loading && !fresh {
            self.send_tracked(
                request_id,
                tab_id,
                PendingKind::Stop,
                EngineCommand::Stop {
                    request_id,
                    view_id,
                },
            );
            return;
        }
        if let Some(tab) = self.browser.tab_mut(tab_id) {
            tab.navigation.load = LoadState::Loading { progress: None };
        }
        let command = if fresh {
            EngineCommand::HardReload {
                request_id,
                view_id,
            }
        } else {
            EngineCommand::Reload {
                request_id,
                view_id,
            }
        };
        self.send_tracked(request_id, tab_id, PendingKind::Reload, command);
    }

    /// The page in a view went somewhere or changed its state. While one of
    /// Solene's pages is in front only the trail hears of it.
    pub(super) fn on_page_moved(
        &mut self,
        tab_id: TabId,
        view_id: ViewId,
        url: Option<String>,
        load: Option<LoadState>,
    ) -> bool {
        let page = self.page_mut(view_id);
        if let Some(load) = &load {
            page.load = Some(load.clone());
        }
        let Some(tab) = self.browser.tab_mut(tab_id) else {
            return false;
        };
        if let Some(url) = &url {
            tab.trail.set_page(url, "");
        }
        if !tab.trail.shows_web() {
            return false;
        }
        let before = (tab.url.clone(), tab.title.clone(), tab.navigation.clone());
        if let Some(url) = url {
            tab.url = if is_new_tab_url(&url) {
                TabState::NEW_TAB_URL.to_string()
            } else {
                url
            };
        }
        if let Some(load) = load {
            if load == LoadState::NewTab {
                tab.title = "New Tab".to_string();
            }
            tab.navigation.load = load;
        }
        if (tab.title.is_empty() || tab.title == "New Tab") && !tab.is_new_tab() {
            tab.title = fallback_title(&tab.url);
        }
        let changed = before != (tab.url.clone(), tab.title.clone(), tab.navigation.clone());
        if changed {
            self.refresh_address_if_idle();
        }
        changed
    }

    pub(super) fn on_page_title(&mut self, view_id: ViewId, title: String) -> bool {
        let Some(tab) = self
            .tab_for_view(view_id)
            .and_then(|id| self.browser.tab_mut(id))
        else {
            return false;
        };
        tab.trail.set_page("", &title);
        if !tab.private
            && let Some((url, _)) = tab.trail.page()
        {
            self.store.history().set_title(url, &title);
        }
        if !tab.trail.shows_web() || tab.title == title {
            return false;
        }
        let id = tab.id;
        self.browser.set_title(id, title)
    }

    pub(super) fn on_view_created(&mut self, tab_id: TabId, view_id: ViewId) {
        if self.browser.tab(tab_id).is_some_and(|tab| tab.muted) {
            self.set_tab_muted(tab_id, true);
        }
        let _ = view_id;
    }

    pub(super) fn record_visit(&mut self, tab_id: TabId, url: &str) {
        let Some(tab) = self.browser.tab(tab_id).filter(|tab| !tab.private) else {
            return;
        };
        if !is_http_or_https(url) || matches!(tab.navigation.load, LoadState::Failed { .. }) {
            return;
        }
        let transition = if self
            .session
            .typed
            .take_if(|typed| typed.0 == tab_id)
            .is_some()
        {
            solene_store::Transition::Typed
        } else {
            solene_store::Transition::Link
        };
        let title = tab.trail.page().map_or("", |(_, title)| title);
        self.store.history().record_visit(url, title, transition);
    }

    pub(crate) fn retry_active_tab(&mut self) {
        self.reload_or_stop();
    }

    /// Bring back a toolbar that hides itself, before something opens from it.
    pub(crate) fn reveal_toolbar(&mut self) {
        if self.config.layout.frameless {
            self.frameless_revealed = true;
            self.frameless_hide_at = None;
        }
    }

    pub(crate) fn toggle_menu(&mut self, kind: MenuKind, tx: Option<&mut Tx>) {
        self.reveal_toolbar();
        if self.menu == Some(kind) {
            self.close_menu(tx);
            return;
        }
        self.menu = Some(kind);
        self.popover = None;
        self.parts.toolbar.more = false;
        self.close_suggestions();
        if let Some(tx) = tx {
            tx.focus(kind.first_item_key(), tx.by_keys());
            tx.motion(self.motion().standard());
        } else {
            self.pending_focus = Some(kind.first_item_key().to_string());
        }
    }

    /// Focus goes back to what opened the menu; an item that wants it elsewhere
    /// asks for it afterwards.
    pub(crate) fn close_menu(&mut self, tx: Option<&mut Tx>) {
        let Some(kind) = self.menu.take() else { return };
        if let Some(tx) = tx {
            tx.focus(kind.trigger_key(), tx.by_keys());
            tx.motion(self.motion().quick());
        }
    }
}

pub(crate) fn internal_page_title(url: &str) -> Option<&'static str> {
    let path = url.strip_prefix("solene://")?;
    let page = path.split(['/', '?', '#']).next().unwrap_or("");
    match page.to_ascii_lowercase().as_str() {
        "history" => Some("History"),
        "bookmarks" => Some("Bookmarks"),
        "downloads" => Some("Downloads"),
        "diagnostics" => Some("Diagnostics"),
        "passwords" => Some("Passwords"),
        "tasks" => Some("Task manager"),
        "settings" => Some("Settings"),
        "extensions" => Some("Extensions"),
        _ => None,
    }
}
