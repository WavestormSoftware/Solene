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
        let mut state = Self::with_store(
            engine,
            ConfigStore::new(self.config_store.path()),
            self.store.clone(),
            true,
        );
        state.defer_session_restore = false;
        state.hub = self.hub.clone();
        state.window_id = window;
        state.private_window = self.private_window;
        state.parts.privacy = self.parts.privacy.sibling();
        state.parts.extras = self.parts.extras.sibling();
        state.parts.updates = self.parts.updates.clone();
        state.geometry = self.geometry.map(|geometry| solene_store::Geometry {
            maximized: false,
            ..geometry
        });
        state
    }

    fn geometry_mut(&mut self) -> &mut solene_store::Geometry {
        self.geometry.get_or_insert(solene_store::Geometry {
            x: 0,
            y: 0,
            width: DEFAULT_WINDOW_WIDTH as i32,
            height: DEFAULT_WINDOW_HEIGHT as i32,
            maximized: false,
        })
    }

    /// Remember the size to come back to. A maximized window keeps the one it
    /// had before.
    pub(crate) fn window_resized(&mut self, width: f32, height: f32, tx: &mut Tx) {
        let maximized = tx.window_maximized();
        let geometry = self.geometry_mut();
        geometry.maximized = maximized;
        if !maximized && width > 0.0 && height > 0.0 {
            geometry.width = width.round() as i32;
            geometry.height = height.round() as i32;
        }
    }

    /// Only X11 tells where a window is.
    pub(crate) fn window_moved(&mut self, x: i32, y: i32) {
        let geometry = self.geometry_mut();
        (geometry.x, geometry.y) = (x, y);
    }

    pub(crate) fn detach_tab(&mut self, id: TabId) -> Option<MovedTab> {
        let tab = self.browser.tab(id)?.clone();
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
        self.pages.remove(&view);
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

    /// Take a tab over. It stays in the background until it is selected.
    pub(crate) fn attach_tab(&mut self, moved: MovedTab, hub: Option<&Hub>) -> TabId {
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
        crate::parts::tabs::tidy(&mut self.browser.tabs);
        self.sync_view_state();
        self.maybe_send_extension_window_report();
        id
    }

    /// Fill a new window with one tab in place of its empty one.
    pub(crate) fn adopt_only_tab(&mut self, moved: MovedTab, hub: &Hub) {
        let empty = self.browser.active_tab_id();
        let id = self.attach_tab(moved, Some(hub));
        self.select_tab(id);
        if let Some(empty) = empty {
            self.browser.close_tab(empty);
        }
    }

    /// Fill a new window with the video of a page in another one.
    pub(crate) fn adopt_video(&mut self, view: ViewId, owner: ViewId, hub: &Hub) {
        hub.hear_only_own_views(self.window_id);
        let tab = self.become_video(view, owner);
        self.adopt_only_tab(MovedTab { tab, zoom: None }, hub);
    }

    /// The window is gone while others stay.
    pub(crate) fn window_closed(&mut self) {
        self.save_theme();
        self.send_closing_extension_window_report();
        self.remember_closed_window();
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
