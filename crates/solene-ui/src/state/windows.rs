//! Tabs that move between windows.

use super::*;
use crate::shell::{Ask, Hub};

pub(crate) struct MovedTab {
    tab: TabState,
    zoom: Option<f64>,
}

impl State {
    pub(crate) fn ask(&mut self, ask: Ask) {
        self.asks.push(ask);
    }

    /// Another window on the same profile and engine.
    pub(crate) fn sibling(&self, engine: Box<dyn Engine>, window: u32) -> Self {
        let mut state = Self::new_with_data_dir_options(
            engine,
            ConfigStore::new(self.config_store.path()),
            None,
            true,
        );
        state.defer_session_restore = false;
        state.hub = self.hub.clone();
        state.window_id = window;
        state.private_window = self.private_window;
        state
    }

    pub(crate) fn detach_tab(&mut self, id: TabId) -> Option<MovedTab> {
        let mut tab = self.browser.tab(id)?.clone();
        // A view that is still being created answers this window; let it land.
        if self.pending_creates.contains_key(&id) {
            return None;
        }
        if self.browser.active_tab_id() == Some(id) {
            self.release_page_input();
        }
        self.prune_tab_prompts(id);
        let zoom = tab.view.and_then(|view| {
            self.prune_view_dialogs(view);
            self.forget_view(view)
        });
        if let Some(url) = self.session.lazy_tabs.remove(&id) {
            tab.url = url;
        }
        self.browser.close_tab(id);
        self.sync_address_after_tab_switch();
        self.sync_view_state();
        self.maybe_send_extension_window_report();
        Some(MovedTab { tab, zoom })
    }

    /// Drop everything this window knows about a view.
    pub(crate) fn forget_view(&mut self, view: ViewId) -> Option<f64> {
        if self.page_pointer_view == Some(view) {
            self.page_buttons = MouseButtons::default();
            self.page_pointer_view = None;
        }
        self.surfaces.remove(&view);
        self.gpu.fallback_views.remove(&view);
        self.view_visible.remove(&view);
        self.view_focus.remove(&view);
        self.view_viewports.remove(&view);
        self.view_cursors.remove(&view);
        self.view_ime.remove(&view);
        self.held_page_keys.retain(|key| key.view_id != view);
        self.find_zoom.zoom_by_view.remove(&view)
    }

    pub(crate) fn attach_tab(&mut self, moved: MovedTab, hub: Option<&Hub>) {
        let MovedTab { mut tab, zoom } = moved;
        let id = self.browser.new_tab(tab.url.clone(), tab.title.clone());
        if let Some(view) = tab.view {
            if let Some(hub) = hub {
                hub.move_view(view, self.window_id);
            }
            if let Some(zoom) = zoom {
                self.find_zoom.zoom_by_view.insert(view, zoom);
            }
            // Hidden first: turning visible makes the engine send its picture.
            self.send_set_visible(view, false);
            self.view_visible.insert(view, false);
        }
        tab.id = id;
        if let Some(slot) = self.browser.tab_mut(id) {
            *slot = tab;
        }
        self.select_tab(id);
        self.sync_view_state();
        self.maybe_send_extension_window_report();
    }

    /// Fill a new window with one tab in place of its empty one.
    pub(crate) fn adopt_only_tab(&mut self, moved: MovedTab, hub: &Hub) {
        let empty = self.browser.active_tab_id();
        self.attach_tab(moved, Some(hub));
        if let Some(empty) = empty {
            self.browser.close_tab(empty);
        }
    }

    /// The window is gone while others stay.
    pub(crate) fn window_closed(&mut self) {
        self.send_closing_extension_window_report();
        for view_id in self.views_in_tabs() {
            let request_id = self.next_request();
            self.send_untracked(EngineCommand::CloseView {
                request_id,
                view_id,
            });
        }
        if let Some(hub) = &self.hub {
            hub.close(self.window_id);
        }
    }
}
