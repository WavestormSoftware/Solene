#![allow(unused_imports)]
//! Tab, navigation, sidebar and menu actions.

use super::*;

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
        self.suggestions_open = false;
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
            self.suggestions_open = false;
            self.hovered_tab = None;
            self.sync_address_after_tab_switch();
            if let Some(url) = self.session.lazy_tabs.remove(&id) {
                let title = self
                    .browser
                    .tab(id)
                    .map(|tab| tab.title.clone())
                    .unwrap_or_default();
                self.navigate_tab(id, url);
                if let Some(tab) = self.browser.tab_mut(id)
                    && !title.trim().is_empty()
                    && title != "New Tab"
                {
                    tab.title = title;
                }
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
        self.session.lazy_tabs.remove(&id);
        if !self.private_window
            && let Some(tab) = self.browser.tab(id)
            && !tab.private
            && !tab.url.trim().is_empty()
        {
            self.session.closed_tabs.push_back(ClosedTab {
                url: tab.url.clone(),
                title: tab.title.clone(),
                pinned: tab.pinned,
            });
            while self.session.closed_tabs.len() > MAX_CLOSED_TABS {
                self.session.closed_tabs.pop_front();
            }
        }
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
            self.surfaces.remove(&view_id);
            self.gpu.fallback_views.remove(&view_id);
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
            self.view_visible.remove(&view_id);
            self.view_focus.remove(&view_id);
            self.view_viewports.remove(&view_id);
            self.view_cursors.remove(&view_id);
            self.view_ime.remove(&view_id);
            self.held_page_keys.retain(|key| key.view_id != view_id);
        }
        let _new_active = self.browser.close_tab(id);
        if self.hovered_tab == Some(id) {
            self.hovered_tab = None;
        }
        self.suggestions_open = false;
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
        let url = tab.url.clone();
        let title = tab.title.clone();
        let _ = self.bookmarks.toggle(url, title);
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
        self.navigate_tab(tab_id, url);
    }

    pub(crate) fn navigate_tab(&mut self, tab_id: TabId, url: String) {
        if !self.browser.begin_navigation(tab_id, url.clone()) {
            return;
        }
        self.session.lazy_tabs.remove(&tab_id);
        if url.eq_ignore_ascii_case(TabState::NEW_TAB_URL) {
            self.refresh_address_if_idle();
            return;
        }
        if let Some(title) = internal_page_title(&url) {
            let old_view = self.browser.tab(tab_id).and_then(|tab| tab.view);
            if let Some(view_id) = old_view {
                if self.browser.active_tab_id() == Some(tab_id) {
                    self.release_page_input();
                }
                self.user_action_at.remove(&tab_id);
                self.pending_creates.remove(&tab_id);
                self.prune_tab_prompts(tab_id);
                self.prune_view_dialogs(view_id);
                if self.page_pointer_view == Some(view_id) {
                    self.page_buttons = MouseButtons::default();
                    self.page_pointer_view = None;
                }
                self.send_extension_window_report_before_close_view(view_id);
                self.surfaces.remove(&view_id);
                self.gpu.fallback_views.remove(&view_id);
                let request_id = self.next_request();
                self.send_tracked(
                    request_id,
                    tab_id,
                    PendingKind::CloseView,
                    EngineCommand::CloseView {
                        request_id,
                        view_id,
                    },
                );
                self.view_visible.remove(&view_id);
                self.view_focus.remove(&view_id);
                self.view_viewports.remove(&view_id);
                self.view_cursors.remove(&view_id);
                self.view_ime.remove(&view_id);
                self.held_page_keys.retain(|key| key.view_id != view_id);
                self.browser.set_view(tab_id, None);
            }
            if let Some(tab) = self.browser.tab_mut(tab_id) {
                tab.title = title.to_string();
                tab.navigation.load = LoadState::Loaded;
            }
            self.sync_view_state();
            self.maybe_send_extension_window_report();
            self.refresh_address_if_idle();
            if self.browser.active_tab_id() == Some(tab_id) {
                self.prepare_internal_page(&url);
            }
            return;
        }
        let title = fallback_title(&url);
        if !title.is_empty() && title != "New Tab" {
            self.browser.set_title(tab_id, title);
        }
        let (view, private) = match self.browser.tab(tab_id) {
            Some(tab) => (tab.view, tab.private),
            None => return,
        };
        let request_id = self.next_request();
        if let Some(view_id) = view {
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
        } else {
            let options = CreateViewOptions {
                url,
                viewport: self.viewport,
                private,
                opener: None,
            };
            self.pending_creates.insert(
                tab_id,
                PendingCreate {
                    request_id,
                    viewport: self.viewport,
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
        self.refresh_address_if_idle();
    }

    pub(crate) fn go_back(&mut self) {
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        if !tab.navigation.can_go_back {
            return;
        }
        let Some(view_id) = tab.view else { return };
        let tab_id = tab.id;
        let request_id = self.next_request();
        self.send_tracked(
            request_id,
            tab_id,
            PendingKind::Back,
            EngineCommand::GoBack {
                request_id,
                view_id,
            },
        );
    }

    pub(crate) fn go_forward(&mut self) {
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        if !tab.navigation.can_go_forward {
            return;
        }
        let Some(view_id) = tab.view else { return };
        let tab_id = tab.id;
        let request_id = self.next_request();
        self.send_tracked(
            request_id,
            tab_id,
            PendingKind::Forward,
            EngineCommand::GoForward {
                request_id,
                view_id,
            },
        );
    }

    pub(crate) fn reload_or_stop(&mut self) {
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        let tab_id = tab.id;
        let loading = tab.navigation.load.is_loading();
        let view = tab.view;
        let url = tab.url.clone();
        if let Some(view_id) = view {
            let request_id = self.next_request();
            if loading {
                self.send_tracked(
                    request_id,
                    tab_id,
                    PendingKind::Stop,
                    EngineCommand::Stop {
                        request_id,
                        view_id,
                    },
                );
            } else {
                if let Some(tab) = self.browser.tab_mut(tab_id) {
                    tab.navigation.load = LoadState::Loading { progress: None };
                }
                self.send_tracked(
                    request_id,
                    tab_id,
                    PendingKind::Reload,
                    EngineCommand::Reload {
                        request_id,
                        view_id,
                    },
                );
            }
        } else if !is_new_tab_url(&url) {
            self.navigate_tab(tab_id, url);
        }
    }

    pub(crate) fn retry_active_tab(&mut self) {
        self.reload_or_stop();
    }

    pub(crate) fn toggle_menu(&mut self, kind: MenuKind, tx: Option<&mut Tx>) {
        if self.config.layout.frameless {
            self.frameless_revealed = true;
            self.frameless_hide_at = None;
        }
        if self.menu == Some(kind) {
            self.close_menu(tx);
        } else {
            self.menu = Some(kind);
            self.suggestions_open = false;
            if let Some(tx) = tx {
                tx.focus(kind.first_item_key(), true);
            } else {
                self.pending_focus = Some(kind.first_item_key().to_string());
            }
        }
    }

    pub(crate) fn close_menu(&mut self, tx: Option<&mut Tx>) {
        let Some(kind) = self.menu.take() else { return };
        if let Some(tx) = tx {
            // Return focus to the menu trigger if focus was inside the menu and the trigger
            // still exists on screen.
            let trigger = kind.trigger_key();
            let inside_menu = self
                .focused_key
                .as_deref()
                .is_some_and(|key| key.starts_with("menu-item-") || key.contains("-item-"));
            if inside_menu {
                tx.focus(trigger, true);
            }
        }
    }

    #[allow(dead_code)]
    pub(crate) fn toggle_site_menu(&mut self, tx: &mut Tx) {
        self.toggle_menu(MenuKind::SiteControls, Some(tx));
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
        "settings" => Some("Settings"),
        "extensions" => Some("Extensions"),
        _ => None,
    }
}
