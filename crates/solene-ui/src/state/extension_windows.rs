//! The windows of Solene as extensions see them, and what they ask of them.

use rune::Tx;
use serde_json::json;
use solene_core::{TabId, ViewId};
use solene_engine::{EngineCommand, ViewportSize};
use solene_store::Geometry;

use super::windows::MovedTab;
use super::{ExtensionWindowRequestData, parse_extension_window_request};
use super::{State, is_extension_window_url_allowed, is_new_tab_url};
use crate::shell::{Ask, EXTENSION_WINDOW_SHIFT, Hub, Open};

/// A popup without a size gets this one.
const POPUP_SIZE: (f32, f32) = (480.0, 640.0);
pub(crate) const POPUP_MIN_SIZE: (f32, f32) = (200.0, 120.0);
const MAX_SIZE: f32 = 16_000.0;

/// Extensions know a window by its number above `EXTENSION_WINDOW_SHIFT` and
/// this below it, so that no window has the key 0.
const WINDOW: u64 = 1;

/// What makes a window one that an extension opened.
pub(crate) struct Opened {
    /// It shows one page and no tabs.
    is_popup: bool,
    extension: String,
    /// The page a popup was opened for. They close together.
    tab: Option<TabId>,
    page_is_gone: bool,
    /// The request that waits until the pages exist.
    waiting: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExtensionWindowReportKey {
    view_ids: Vec<Option<u64>>,
    current_index: Option<u64>,
    focused: bool,
    is_private: bool,
    state: &'static str,
    bounds: [i64; 4],
    title_preface: String,
    is_closing: bool,
    is_starting: bool,
}

/// The number of the window in a key that extensions use.
pub(crate) fn window_of_key(key: u64) -> u32 {
    (key >> EXTENSION_WINDOW_SHIFT) as u32
}

/// The size for a new window, with what the extension left out filled in.
pub(crate) fn asked_size(request: &ExtensionWindowRequestData, usual: (f32, f32)) -> (f32, f32) {
    let side = |asked: Option<i32>, usual: f32, least: f32| {
        asked
            .map_or(usual, |asked| asked as f32)
            .clamp(least, MAX_SIZE)
    };
    (
        side(request.width, usual.0, POPUP_MIN_SIZE.0),
        side(request.height, usual.1, POPUP_MIN_SIZE.1),
    )
}

impl State {
    /// One page in a small window without tabs, as an extension asked for.
    pub(crate) fn is_popup_window(&self) -> bool {
        self.opened.as_ref().is_some_and(|opened| opened.is_popup)
    }

    /// Other tabs can come here.
    pub(crate) fn has_tab_strip(&self) -> bool {
        !self.is_video_window() && !self.is_popup_window()
    }

    /// The extension that opened this window.
    pub(crate) fn opened_by(&self) -> Option<&str> {
        let opened = self.opened.as_ref()?;
        Some(opened.extension.as_str()).filter(|name| !name.is_empty())
    }

    /// For a scene: this window is one that an extension opened.
    pub(crate) fn show_as_popup(&mut self, extension: &str) {
        self.opened = Some(Opened {
            is_popup: true,
            extension: extension.to_string(),
            tab: None,
            page_is_gone: false,
            waiting: None,
        });
    }

    /// Fill a new window for an extension.
    pub(crate) fn open_for_extension(
        &mut self,
        request: &ExtensionWindowRequestData,
        moved: Option<MovedTab>,
        hub: &Hub,
    ) {
        // Several pages need tabs to get from one to the other.
        let is_popup = request.popup && request.urls.len() <= 1;
        let (width, height) = self.asked_geometry(request);
        self.viewport = ViewportSize {
            width: width as u32,
            height: height as u32,
            ..self.viewport
        };
        self.opened = Some(Opened {
            is_popup,
            extension: request.extension.clone(),
            tab: None,
            page_is_gone: false,
            waiting: Some(request.id),
        });
        if is_popup {
            hub.hear_only_own_views(self.window_id);
            self.extensions.started = true;
        } else {
            self.start_extensions();
        }
        if self.private_window {
            self.set_private_window(true);
        }
        if let Some(moved) = moved {
            self.adopt_only_tab(moved, hub);
        }
        for (at, url) in request.urls.iter().enumerate() {
            let tab = match self.browser.active_tab_id() {
                Some(tab) if at == 0 => tab,
                _ => self.browser.new_tab("", "New Tab"),
            };
            let private = self.private_window;
            if let Some(tab) = self.browser.tab_mut(tab) {
                tab.private = private;
            }
            let url = url.trim();
            if !url.is_empty() && !is_new_tab_url(url) {
                self.navigate_tab(tab, url.to_string());
            }
        }
        let tab = self.browser.active_tab_id();
        if let Some(opened) = self.opened.as_mut().filter(|_| is_popup) {
            opened.tab = tab;
        }
        self.pending_focus = Some("page-surface".into());
        if request.state.is_some() {
            // Needs the window itself, which comes with the first poll.
            let state = request.state.clone();
            self.ask(Ask::Extension(Box::new(ExtensionWindowRequestData {
                kind: "update".into(),
                state,
                ..ExtensionWindowRequestData::default()
            })));
        }
        self.maybe_send_extension_window_report();
    }

    /// The size of a new window for the request. Without one, a window with
    /// tabs is as large as the one it comes from.
    pub(crate) fn asked_geometry(&mut self, request: &ExtensionWindowRequestData) -> (f32, f32) {
        let usual = match self.geometry {
            Some(geometry) if !request.popup => (geometry.width as f32, geometry.height as f32),
            None if !request.popup => (super::DEFAULT_WINDOW_WIDTH, super::DEFAULT_WINDOW_HEIGHT),
            _ => POPUP_SIZE,
        };
        let size = asked_size(request, usual);
        let (x, y) = self.geometry.map_or((0, 0), |from| (from.x, from.y));
        self.geometry = Some(Geometry {
            x: request.left.unwrap_or(x),
            y: request.top.unwrap_or(y),
            width: size.0 as i32,
            height: size.1 as i32,
            maximized: false,
        });
        size
    }

    /// The page of a popup closed itself.
    pub(super) fn popup_page_closed(&mut self, tab: TabId) {
        if let Some(opened) = &mut self.opened
            && opened.tab == Some(tab)
        {
            opened.page_is_gone = true;
        }
    }

    /// A popup goes with its page. Other pages that it opens go to a window
    /// with tabs.
    pub(crate) fn poll_popup(&mut self, tx: &mut Tx) {
        let Some(opened) = self.opened.as_ref().filter(|opened| opened.is_popup) else {
            return;
        };
        let own = opened.tab;
        if opened.page_is_gone || own.is_none_or(|tab| self.browser.tab(tab).is_none()) {
            tx.close_window();
            return;
        }
        let others: Vec<TabId> = self
            .browser
            .tabs
            .iter()
            .map(|tab| tab.id)
            .filter(|id| Some(*id) != own && !self.pending_creates.contains_key(id))
            .collect();
        let front = self.hub.as_ref().and_then(|hub| hub.front_window());
        if let Some(front) = front.filter(|_| !others.is_empty()) {
            self.ask(Ask::MoveTabs {
                tabs: others,
                window: crate::shell::window_name(front),
            });
        }
    }

    // ---------------------------------------------------------------- reports

    fn extension_window_report_key(
        &self,
        excluded_tab: Option<TabId>,
        is_closing: bool,
    ) -> ExtensionWindowReportKey {
        let included: Vec<(TabId, Option<ViewId>)> = self
            .browser
            .tabs
            .iter()
            .filter(|tab| Some(tab.id) != excluded_tab && !is_closing)
            .map(|tab| (tab.id, tab.view))
            .collect();
        let current_index = self.browser.active_tab_id().and_then(|id| {
            let position = included.iter().position(|(tab, _)| *tab == id);
            position.or_else(|| {
                // The shown tab closes: the one that takes its place.
                let before = self.browser.index_of(id)?;
                (!included.is_empty()).then(|| before.min(included.len() - 1))
            })
        });
        let maximized = self.geometry.is_some_and(|geometry| geometry.maximized);
        let size = || [self.viewport.width, self.viewport.height].map(i64::from);
        let bounds = match self.geometry {
            Some(at) if !maximized => [at.x, at.y, at.width, at.height].map(i64::from),
            _ => [0, 0, size()[0], size()[1]],
        };
        ExtensionWindowReportKey {
            view_ids: included
                .iter()
                .map(|(_, view)| view.map(ViewId::get))
                .collect(),
            current_index: current_index.map(|index| index as u64),
            focused: self.window_focused && !is_closing,
            is_private: self.private_window,
            state: if self.window_fills_screen() {
                "fullscreen"
            } else if maximized {
                "maximized"
            } else {
                "normal"
            },
            bounds,
            title_preface: self.extensions.title_preface.clone(),
            is_closing,
            is_starting: self.defer_session_restore
                || self.hub.as_ref().is_some_and(|hub| hub.expects_windows()),
        }
    }

    fn send_extension_window_report_for(
        &mut self,
        key: &ExtensionWindowReportKey,
        moved_view_id: Option<ViewId>,
    ) {
        let [x, y, width, height] = key.bounds;
        let mut value = json!({
            "window_key": self.extension_window_key(),
            "is_popup": self.is_popup_window(),
            "state": key.state,
            "focused": key.focused,
            "is_closing": key.is_closing,
            "bounds": { "x": x, "y": y, "width": width, "height": height },
            "title_preface": key.title_preface,
            "view_ids": key.view_ids,
            "current_index": key.current_index,
            "is_private": key.is_private,
            "is_starting": key.is_starting,
        });
        if let Some(moved) = moved_view_id {
            value["moved_view_id"] = json!(moved.get());
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionWindowReport {
            request_id,
            json: value.to_string(),
        });
    }

    /// Extensions hear about this window of the last session now.
    fn came_back(&mut self) {
        if std::mem::take(&mut self.extensions.comes_back)
            && let Some(hub) = &self.hub
        {
            hub.expected_window_came();
        }
    }

    pub(crate) fn extension_window_key(&self) -> u64 {
        u64::from(self.window_id) << EXTENSION_WINDOW_SHIFT | WINDOW
    }

    fn send_extension_window_reports(&mut self, force: bool, excluded_tab: Option<TabId>) -> bool {
        // Extensions only know windows with pages.
        if !self.extensions.started || self.extensions.closing_reported || self.is_video_window() {
            return false;
        }
        self.came_back();
        let moved = self.extensions.pending_moved_view.take();
        let key = self.extension_window_report_key(excluded_tab, false);
        let send =
            force || moved.is_some() || self.extensions.last_window_report.as_ref() != Some(&key);
        if send {
            self.send_extension_window_report_for(&key, moved);
            self.extensions.last_window_report = Some(key);
        }
        // The extension hears about its window once the pages in it exist.
        if self.pending_creates.is_empty()
            && let Some(opened) = &mut self.opened
            && let Some(request) = opened.waiting.take()
        {
            self.reply_extension_window_request(request, "", Some(self.extension_window_key()));
        }
        send
    }

    pub(crate) fn maybe_send_extension_window_report(&mut self) -> bool {
        self.send_extension_window_reports(false, None)
    }

    pub(crate) fn force_extension_window_report(&mut self) -> bool {
        self.send_extension_window_reports(true, None)
    }

    pub(crate) fn send_extension_window_report_before_close_tab(&mut self, tab: TabId) -> bool {
        self.send_extension_window_reports(true, Some(tab))
    }

    pub(crate) fn send_closing_extension_window_report(&mut self) -> bool {
        self.came_back();
        if !self.extensions.started || self.extensions.closing_reported || self.is_video_window() {
            return false;
        }
        self.extensions.closing_reported = true;
        let waiting = self.opened.as_mut().and_then(|it| it.waiting.take());
        if let Some(request) = waiting {
            self.reply_extension_window_request(request, "The window was closed", None);
        }
        let key = self.extension_window_report_key(None, true);
        self.send_extension_window_report_for(&key, None);
        self.extensions.last_window_report = Some(key);
        for request in std::mem::take(&mut self.extensions.reply_when_closed) {
            self.reply_extension_window_request(request, "", None);
        }
        true
    }

    // --------------------------------------------------------------- requests

    /// Answer one request, with the reason when it could not be done.
    pub(crate) fn reply_extension_window_request(
        &mut self,
        window_request_id: u64,
        error: &str,
        window_key: Option<u64>,
    ) {
        // Nobody waits for this one.
        if window_request_id == 0 {
            return;
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionWindowRequestDone {
            request_id,
            window_request_id,
            error: error.to_string(),
            window_key: window_key.unwrap_or(0),
            has_window_key: window_key.is_some(),
        });
    }

    pub(crate) fn on_extension_window_request(&mut self, request_id: u64, json: String) -> bool {
        self.extensions.started = true;
        let Some(mut request) = parse_extension_window_request(&json) else {
            self.reply_extension_window_request(request_id, "Invalid window request", None);
            return false;
        };
        if request.id == 0 {
            request.id = request_id;
        }
        let id = request.id;
        let tab = request.tab.and_then(|view| self.tab_for_view(view));
        let done = match (request.kind.as_str(), tab) {
            ("activate" | "pin" | "remove", None) => Err("Unknown tab"),
            ("activate", Some(tab)) => {
                self.select_tab(tab);
                Ok(())
            }
            ("pin", Some(tab)) => {
                self.browser.set_pinned(tab, request.pinned);
                self.force_extension_window_report();
                Ok(())
            }
            ("successor", tab) => {
                if let Some(tab) = tab {
                    let next = request.next.and_then(|view| self.tab_for_view(view));
                    self.extensions.successors.remove(&tab);
                    self.extensions
                        .successors
                        .extend(next.map(|next| (tab, next)));
                }
                return false;
            }
            ("move", _) => self.on_extension_move(&request),
            ("create", _) => self.on_extension_create(&mut request),
            ("update" | "close", _) if request.window != self.extension_window_key() => {
                Err("The window is gone")
            }
            ("close", _) if self.opened.is_none() => {
                Err("An extension can only close the windows it opened")
            }
            ("update" | "close", _) | ("remove", Some(_)) => {
                // These need the window itself.
                self.ask(Ask::Extension(Box::new(request)));
                return true;
            }
            _ => Err("Unsupported window request"),
        };
        match done {
            // A new window answers once its pages exist.
            Ok(()) if request.kind == "create" => {}
            Ok(())
                if request
                    .moves
                    .iter()
                    .any(|step| self.is_elsewhere(step.window)) => {}
            Ok(()) => self.reply_extension_window_request(id, "", None),
            Err(reason) => self.reply_extension_window_request(id, reason, None),
        }
        done.is_ok()
    }

    fn is_elsewhere(&self, window: u64) -> bool {
        window != 0 && window != self.extension_window_key()
    }

    fn on_extension_move(
        &mut self,
        request: &ExtensionWindowRequestData,
    ) -> Result<(), &'static str> {
        if self.is_popup_window() {
            return Err("Tabs can only be moved between normal windows");
        }
        let (there, here): (Vec<_>, Vec<_>) = request
            .moves
            .iter()
            .partition(|step| self.is_elsewhere(step.window));
        let mut moved = None;
        for step in here {
            let Some(view) = step.tab else { continue };
            let at = self.browser.tabs.iter().position(|t| t.view == Some(view));
            let Some(at) = at else { continue };
            let tab = self.browser.tabs.remove(at);
            let index = step.index.min(self.browser.tabs.len());
            self.browser.tabs.insert(index, tab);
            moved = Some(view);
        }
        if moved.is_some() {
            self.extensions.pending_moved_view = moved;
            self.sync_address_after_tab_switch();
            self.sync_view_state();
            self.force_extension_window_report();
        }
        if !there.is_empty() {
            let request = ExtensionWindowRequestData {
                moves: there.into_iter().cloned().collect(),
                ..request.clone()
            };
            self.ask(Ask::Extension(Box::new(request)));
        }
        Ok(())
    }

    fn on_extension_create(
        &mut self,
        request: &mut ExtensionWindowRequestData,
    ) -> Result<(), &'static str> {
        if request.private != self.private_window {
            return Err("Extensions cannot open such a window from this one");
        }
        if request
            .urls
            .iter()
            .any(|url| !is_extension_window_url_allowed(url))
        {
            return Err("Extensions cannot open restricted URLs");
        }
        self.ask(Ask::Window(Open::Extension(Box::new(request.clone()))));
        Ok(())
    }

    /// Do to this window what an extension asks.
    pub(crate) fn change_for_extension(
        &mut self,
        request: &ExtensionWindowRequestData,
        tx: &mut Tx,
    ) {
        match request.kind.as_str() {
            "close" => {
                self.extensions.reply_when_closed.push(request.id);
                tx.close_window();
                return;
            }
            "remove" => {
                let tab = request.tab.and_then(|view| self.tab_for_view(view));
                if self.is_popup_window() {
                    self.extensions.reply_when_closed.push(request.id);
                    tx.close_window();
                    return;
                }
                if let Some(tab) = tab {
                    self.close_tabs_now(&[tab], tx);
                }
            }
            _ => self.update_for_extension(request, tx),
        }
        self.reply_extension_window_request(request.id, "", None);
    }

    fn update_for_extension(&mut self, request: &ExtensionWindowRequestData, tx: &mut Tx) {
        if let Some(preface) = &request.title_preface {
            self.extensions.title_preface.clone_from(preface);
        }
        match request.state.as_deref() {
            Some("minimized") => tx.minimize(),
            Some("fullscreen") => tx.set_full_screen(true),
            Some("maximized") if !tx.window_maximized() => tx.toggle_maximized(),
            Some("normal") => {
                if self.window_fills_screen() {
                    tx.set_full_screen(false);
                }
                if tx.window_maximized() {
                    tx.toggle_maximized();
                }
            }
            _ => {}
        }
        let now = self
            .geometry
            .map_or((0, 0, 0, 0), |at| (at.x, at.y, at.width, at.height));
        let size = asked_size(request, (now.2 as f32, now.3 as f32));
        if request.left.is_some() || request.top.is_some() {
            let x = request.left.unwrap_or(now.0);
            let y = request.top.unwrap_or(now.1);
            tx.set_window_frame([x as f32, y as f32, size.0, size.1]);
            self.window_moved(x, y);
        } else if request.width.is_some() || request.height.is_some() {
            tx.resize_window_instant(size);
        }
        if request.focused == Some(true)
            && let Some(key) = tx.window_key().map(str::to_string)
        {
            tx.focus_window(key);
        }
        self.maybe_send_extension_window_report();
    }
}
