//! Browser UI state, engine event mapping, navigation helpers and snapshot scenes.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use rune::native_surface::{ByteFrame, ColorInfo, Format};
use rune::{ColorScheme, Key, KeyEvent, NativeSurface, PointerEvent, TextEdit, Tx, Waker};
use solene_core::{
    AddressShows, AppearanceMode, BrowserState, Config, ConfigError, ConfigStore, LoadState,
    ReloadResult, RequestId, SidebarSide, TabId, TabState, ViewId,
};
use solene_engine::{
    CreateViewOptions, Engine, EngineCommand, EngineError, EngineEvent, EngineReply, FrameData,
    PixelFormat, ViewportSize,
};

use crate::theme::{ThemeTokens, resolve_theme};

pub(crate) const TOOLBAR_HEIGHT: f32 = 40.0;
pub(crate) const SIDEBAR_MIN: f32 = 160.0;
pub(crate) const SIDEBAR_MAX: f32 = 360.0;
pub(crate) const SIDEBAR_DEFAULT: f32 = 200.0;
pub(crate) const SIDEBAR_COLLAPSED: f32 = 44.0;
const FRAMELESS_HIDE_DELAY: f64 = 0.6;
const CONFIG_POLL_INTERVAL: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuKind {
    Main,
    Profile,
    Extensions,
    SiteControls,
}

impl MenuKind {
    pub(crate) fn first_item_key(self) -> &'static str {
        match self {
            Self::Main => "menu-item-newtab",
            Self::Profile => "profile-item-history",
            Self::Extensions => "extensions-item-install",
            Self::SiteControls => "site-item-cookies",
        }
    }

    pub(crate) fn trigger_key(self) -> &'static str {
        match self {
            Self::Main => "tb-main-menu",
            Self::Profile => "tb-profile",
            Self::Extensions => "tb-extensions",
            Self::SiteControls => "site-controls",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Main => "Main menu",
            Self::Profile => "Profile menu",
            Self::Extensions => "Extensions menu",
            Self::SiteControls => "Site controls",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageKind {
    NewTab,
    Loading,
    Loaded,
    Failed,
    Crashed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Suggestion {
    pub url: String,
    pub title: String,
    pub subtitle: String,
    pub search: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingKind {
    CreateView,
    Navigate,
    Reload,
    Stop,
    Back,
    Forward,
    CloseView,
    Other,
}

#[derive(Debug, Clone, Copy)]
struct PendingRequest {
    tab: TabId,
    kind: PendingKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AddressSig {
    tab: Option<TabId>,
    url: String,
    title: String,
    new_tab: bool,
    shows: AddressShows,
}

/// Everything the Rune view and event handlers need for one Solene window.
pub(crate) struct State {
    pub browser: BrowserState,
    pub config: Config,
    pub config_store: ConfigStore,
    pub config_error: Option<ConfigError>,
    pub engine: Box<dyn Engine>,
    next_request_id: u64,
    pending: HashMap<RequestId, PendingRequest>,

    pub address_edit: TextEdit,
    pub address_focused: bool,
    pub suggestions_open: bool,
    pub selected_suggestion: usize,
    pub bookmarks: BTreeSet<String>,
    pub menu: Option<MenuKind>,
    pub hovered_tab: Option<TabId>,
    pub sidebar_width_override: Option<f32>,
    sidebar_drag_base: f32,
    pub frameless_revealed: bool,
    frameless_hide_at: Option<f64>,
    pub pending_focus: Option<&'static str>,
    pub focused_key: Option<String>,
    last_address_sig: Option<AddressSig>,
    next_config_check: f64,
    applied_appearance: (AppearanceMode, bool),
    pub viewport: ViewportSize,
    pub extensions: Vec<&'static str>,
    surfaces: HashMap<ViewId, NativeSurface>,
    render_waker: Option<Waker>,
}

impl State {
    pub(crate) fn new(engine: Box<dyn Engine>, config_store: ConfigStore) -> Self {
        let config = config_store.config().clone();
        let config_error = config_store.last_error().cloned();
        let applied_appearance = (
            config.appearance.mode,
            config.appearance.theme.eq_ignore_ascii_case("wavestorm"),
        );
        let mut state = Self {
            browser: BrowserState::new(),
            applied_appearance,
            frameless_revealed: !config.layout.frameless,
            config,
            config_store,
            config_error,
            engine,
            next_request_id: 1,
            pending: HashMap::new(),
            address_edit: TextEdit::default(),
            address_focused: false,
            suggestions_open: false,
            selected_suggestion: 0,
            bookmarks: BTreeSet::new(),
            menu: None,
            hovered_tab: None,
            sidebar_width_override: None,
            sidebar_drag_base: SIDEBAR_DEFAULT,
            frameless_hide_at: None,
            pending_focus: None,
            focused_key: None,
            last_address_sig: None,
            next_config_check: 0.0,
            viewport: ViewportSize::new(1064, 700, 1.0),
            extensions: Vec::new(),
            surfaces: HashMap::new(),
            render_waker: None,
        };
        state.sync_address_text_now();
        state
    }

    #[cfg(test)]
    pub(crate) fn for_test(engine: Box<dyn Engine>) -> Self {
        let path = std::env::temp_dir().join(format!(
            "solene-ui-test-{}-{}.toml",
            std::process::id(),
            next_test_id()
        ));
        let _ = std::fs::remove_file(&path);
        Self::new(engine, ConfigStore::new(path))
    }

    pub(crate) fn tokens(&self, system_dark: bool) -> ThemeTokens {
        resolve_theme(
            &self.config.appearance.theme,
            self.config.appearance.mode,
            system_dark,
        )
    }

    pub(crate) fn set_theme_override(&mut self, theme: &str) {
        self.config.appearance.theme = theme.to_string();
        self.applied_appearance = (
            self.config.appearance.mode,
            theme.eq_ignore_ascii_case("wavestorm"),
        );
    }

    pub(crate) fn effective_sidebar_width(&self) -> f32 {
        if self.config.layout.collapsed {
            SIDEBAR_COLLAPSED
        } else {
            self.sidebar_width_override
                .unwrap_or(clamp_sidebar_width(self.config.layout.sidebar_width as f32))
        }
    }

    pub(crate) fn active_surface(&self) -> Option<&NativeSurface> {
        let tab = self.browser.active_tab()?;
        let view_id = tab.view?;
        self.surfaces.get(&view_id)
    }

    pub(crate) fn install_render_waker(&mut self, waker: Waker) {
        self.render_waker = Some(waker.clone());
        for surface in self.surfaces.values() {
            surface.set_waker(waker.clone());
        }
    }

    fn surface_for_view(&mut self, view_id: ViewId) -> &NativeSurface {
        let surface = self.surfaces.entry(view_id).or_default();
        if let Some(waker) = &self.render_waker {
            surface.set_waker(waker.clone());
        }
        surface
    }

    pub(crate) fn page_kind(&self) -> PageKind {
        match self.browser.active_tab().map(|tab| &tab.navigation.load) {
            Some(LoadState::Loading { .. }) => PageKind::Loading,
            Some(LoadState::Loaded) => PageKind::Loaded,
            Some(LoadState::Failed { .. }) => PageKind::Failed,
            Some(LoadState::Crashed { .. }) => PageKind::Crashed,
            _ => PageKind::NewTab,
        }
    }

    pub(crate) fn history(&self) -> (bool, bool) {
        self.browser
            .active_tab()
            .map(|tab| (tab.navigation.can_go_back, tab.navigation.can_go_forward))
            .unwrap_or((false, false))
    }

    pub(crate) fn active_is_loading(&self) -> bool {
        self.browser
            .active_tab()
            .is_some_and(|tab| tab.navigation.load.is_loading())
    }

    pub(crate) fn can_reload(&self) -> bool {
        self.browser.active_tab().is_some_and(|tab| {
            tab.view.is_some()
                || !tab.is_new_tab()
                || matches!(tab.navigation.load, LoadState::Loaded)
        })
    }

    pub(crate) fn bookmarked_active(&self) -> bool {
        self.browser
            .active_tab()
            .filter(|tab| !tab.is_new_tab())
            .is_some_and(|tab| self.bookmarks.contains(&tab.url))
    }

    pub(crate) fn can_bookmark(&self) -> bool {
        self.browser
            .active_tab()
            .is_some_and(|tab| !tab.is_new_tab())
    }

    pub(crate) fn site_security(&self) -> &'static str {
        match self.browser.active_tab().map(|tab| tab.url.as_str()) {
            Some(url) if url.starts_with("https://") => "Connection is secure",
            Some(url) if url.starts_with("http://") => "Not secure",
            Some(url) if url.starts_with("solene://") => "Solene page",
            _ => "No site loaded",
        }
    }

    pub(crate) fn shortcut_label(&self, action: &str) -> Option<String> {
        self.config
            .keys
            .iter()
            .find(|(_, value)| value.as_str() == action)
            .map(|(chord, _)| format_chord(chord))
    }

    pub(crate) fn suggestions(&self) -> Vec<Suggestion> {
        if !self.suggestions_open {
            return Vec::new();
        }
        suggestions_for(&self.config, &self.address_edit.text)
    }

    // ----- Engine bridge -------------------------------------------------

    fn next_request(&mut self) -> RequestId {
        let id = RequestId::new(self.next_request_id);
        self.next_request_id = self.next_request_id.wrapping_add(1).max(1);
        id
    }

    fn send_tracked(
        &mut self,
        request_id: RequestId,
        tab: TabId,
        kind: PendingKind,
        command: EngineCommand,
    ) {
        self.pending
            .insert(request_id, PendingRequest { tab, kind });
        if let Err(error) = self.engine.send(command) {
            self.pending.remove(&request_id);
            self.command_failed(tab, kind, error);
        }
    }

    fn send_untracked(&mut self, command: EngineCommand) {
        let _ = self.engine.send(command);
    }

    fn command_failed(&mut self, tab: TabId, kind: PendingKind, error: EngineError) {
        match kind {
            PendingKind::CreateView | PendingKind::Navigate | PendingKind::Reload
                if self.browser.tab(tab).is_some() =>
            {
                self.browser
                    .fail_load(tab, format!("Engine error: {error}"));
            }
            _ => {}
        }
    }

    pub(crate) fn handle_engine_event(&mut self, event: EngineEvent) -> bool {
        match event {
            EngineEvent::Reply { request_id, reply } => self.handle_reply(request_id, reply),
            EngineEvent::LoadStarted { view_id, url } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                let is_new_tab = is_new_tab_url(&url);
                let Some(tab) = self.browser.tab_mut(tab_id) else {
                    return false;
                };
                tab.url = if is_new_tab {
                    TabState::NEW_TAB_URL.to_string()
                } else {
                    url
                };
                if is_new_tab {
                    tab.title = "New Tab".to_string();
                    tab.navigation.load = LoadState::NewTab;
                } else {
                    if tab.title.is_empty() || tab.title == "New Tab" {
                        tab.title = fallback_title(&tab.url);
                    }
                    tab.navigation.load = LoadState::Loading { progress: None };
                }
                self.refresh_address_if_idle();
                true
            }
            EngineEvent::UrlChanged { view_id, url } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                let changed = self.browser.tab(tab_id).is_none_or(|tab| tab.url != url);
                if changed {
                    self.browser.set_url(tab_id, url);
                    self.refresh_address_if_idle();
                }
                changed
            }
            EngineEvent::TitleChanged { view_id, title } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                if self
                    .browser
                    .tab(tab_id)
                    .is_some_and(|tab| tab.title == title)
                {
                    return false;
                }
                self.browser.set_title(tab_id, title)
            }
            EngineEvent::LoadProgress { view_id, progress } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                let before = self
                    .browser
                    .tab(tab_id)
                    .map(|tab| tab.navigation.load.clone());
                let after = self.browser.set_progress(tab_id, progress);
                if after {
                    let now = self
                        .browser
                        .tab(tab_id)
                        .map(|tab| tab.navigation.load.clone());
                    return now != before;
                }
                false
            }
            EngineEvent::HistoryChanged {
                view_id,
                can_go_back,
                can_go_forward,
            } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                self.browser
                    .set_history_flags(tab_id, can_go_back, can_go_forward)
            }
            EngineEvent::LoadFinished { view_id, url } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                let host = host_of_url(&url);
                let title_was_placeholder = self
                    .browser
                    .tab(tab_id)
                    .is_some_and(|tab| tab.title.is_empty() || tab.title == "New Tab");
                let Some(tab) = self.browser.tab_mut(tab_id) else {
                    return false;
                };
                let changed = tab.url != url
                    || tab.navigation.load != LoadState::Loaded
                    || (title_was_placeholder && !host.is_empty());
                tab.url = url;
                tab.navigation.load = LoadState::Loaded;
                if title_was_placeholder && !host.is_empty() {
                    tab.title = host;
                }
                self.refresh_address_if_idle();
                changed
            }
            EngineEvent::LoadFailed {
                view_id,
                url,
                message,
            } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                if !url.is_empty() {
                    self.browser.set_url(tab_id, url);
                }
                if self
                    .browser
                    .tab(tab_id)
                    .is_some_and(|tab| tab.title.is_empty() || tab.title == "New Tab")
                {
                    let title = fallback_title(
                        self.browser
                            .tab(tab_id)
                            .map(|tab| tab.url.as_str())
                            .unwrap_or(""),
                    );
                    if !title.is_empty() {
                        self.browser.set_title(tab_id, title);
                    }
                }
                self.browser.fail_load(tab_id, message);
                self.refresh_address_if_idle();
                true
            }
            EngineEvent::Crashed { view_id, reason } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                if self
                    .browser
                    .tab(tab_id)
                    .is_some_and(|tab| tab.title.is_empty() || tab.title == "New Tab")
                {
                    let title = fallback_title(
                        self.browser
                            .tab(tab_id)
                            .map(|tab| tab.url.as_str())
                            .unwrap_or(""),
                    );
                    if !title.is_empty() {
                        self.browser.set_title(tab_id, title);
                    }
                }
                self.browser.crash(tab_id, reason)
            }
            EngineEvent::ViewClosed { view_id } => {
                self.surfaces.remove(&view_id);
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                self.browser.set_view(tab_id, None)
            }
            EngineEvent::FrameReady {
                view_id,
                frame_id,
                frame,
            } => {
                let mut changed = false;
                if self.tab_for_view(view_id).is_some() {
                    let mut pushed = false;
                    if let FrameData::Cpu(cpu) = frame {
                        let mut pixels = cpu.pixels;
                        let format = match cpu.format {
                            PixelFormat::Bgra8888Premultiplied => Format::Bgra,
                            PixelFormat::Rgba8888Premultiplied => {
                                // Rune's CPU NativeSurface has no RGBA8888 format; swizzle to BGRA.
                                for pixel in pixels.as_chunks_mut::<4>().0 {
                                    pixel.swap(0, 2);
                                }
                                Format::Bgra
                            }
                        };
                        let byte_frame = ByteFrame::new(
                            cpu.width,
                            cpu.height,
                            format,
                            ColorInfo::default(),
                            [pixels, Vec::new()],
                        );
                        let surface = self.surface_for_view(view_id);
                        let result = if cpu.stride == cpu.width.saturating_mul(4) {
                            surface.push_bytes(byte_frame, frame_id.get())
                        } else {
                            let stride = cpu.stride as usize;
                            surface.push_strided_bytes(
                                byte_frame.with_stride_bytes(stride),
                                frame_id.get(),
                            )
                        };
                        pushed = result.is_ok();
                        if let Err(error) = result {
                            eprintln!("solene: failed to present page frame: {error}");
                        }
                    }
                    changed = pushed;
                    let request_id = self.next_request();
                    self.send_untracked(EngineCommand::ReleaseFrame {
                        request_id,
                        view_id,
                        frame_id,
                    });
                }
                changed
            }
            EngineEvent::PopupRequested {
                popup_id,
                opener: _,
                url: _,
            } => {
                let request_id = self.next_request();
                self.send_untracked(EngineCommand::AnswerPopup {
                    request_id,
                    popup_id,
                    accept: false,
                });
                false
            }
        }
    }

    fn handle_reply(
        &mut self,
        request_id: RequestId,
        reply: Result<EngineReply, EngineError>,
    ) -> bool {
        let Some(pending) = self.pending.remove(&request_id) else {
            return false;
        };
        let tab_exists = self.browser.tab(pending.tab).is_some();
        match reply {
            Ok(EngineReply::Empty) => {
                if pending.kind == PendingKind::Stop
                    && tab_exists
                    && let Some(tab) = self.browser.tab_mut(pending.tab)
                    && tab.navigation.load.is_loading()
                {
                    tab.navigation.load = LoadState::Loaded;
                    return true;
                }
                false
            }
            Ok(EngineReply::ViewCreated { view_id }) => {
                if tab_exists {
                    let changed = self.browser.set_view(pending.tab, Some(view_id));
                    self.push_resize_to_tab(pending.tab, view_id);
                    changed
                } else {
                    // The tab closed while CreateView was in flight. Close the orphan view
                    // and drop the late answer.
                    let request_id = self.next_request();
                    self.send_untracked(EngineCommand::CloseView {
                        request_id,
                        view_id,
                    });
                    false
                }
            }
            Err(error) => {
                if tab_exists {
                    self.command_failed(pending.tab, pending.kind, error);
                    matches!(
                        pending.kind,
                        PendingKind::CreateView | PendingKind::Navigate | PendingKind::Reload
                    )
                } else {
                    false
                }
            }
        }
    }

    pub(crate) fn drain_engine(&mut self) -> bool {
        let mut changed = false;
        for _ in 0..256 {
            match self.engine.poll_event() {
                Some(event) => changed |= self.handle_engine_event(event),
                None => break,
            }
        }
        changed
    }

    fn tab_for_view(&self, view_id: ViewId) -> Option<TabId> {
        self.browser
            .tabs
            .iter()
            .find(|tab| tab.view == Some(view_id))
            .map(|tab| tab.id)
    }

    fn push_resize_to_tab(&mut self, tab: TabId, view_id: ViewId) {
        let request_id = self.next_request();
        let viewport = self.viewport;
        self.send_tracked(
            request_id,
            tab,
            PendingKind::Other,
            EngineCommand::Resize {
                request_id,
                view_id,
                viewport,
            },
        );
    }

    pub(crate) fn update_viewport(&mut self, rect: [f32; 4], scale: f32) {
        let width = rect[2].max(1.0).round() as u32;
        let height = rect[3].max(1.0).round() as u32;
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let viewport = ViewportSize::new(width, height, scale);
        if viewport == self.viewport {
            return;
        }
        self.viewport = viewport;
        let views: Vec<(TabId, ViewId)> = self
            .browser
            .tabs
            .iter()
            .filter_map(|tab| tab.view.map(|view| (tab.id, view)))
            .collect();
        for (tab, view_id) in views {
            let request_id = self.next_request();
            self.send_tracked(
                request_id,
                tab,
                PendingKind::Other,
                EngineCommand::Resize {
                    request_id,
                    view_id,
                    viewport,
                },
            );
        }
    }

    // ----- Tab and navigation actions ----------------------------------

    fn sync_address_after_tab_switch(&mut self) {
        if self.address_focused || self.focused_key.as_deref() == Some("address-input") {
            self.address_focused = true;
            self.suggestions_open = false;
            self.selected_suggestion = 0;
            self.address_edit.text = self.full_address_for_active();
            let len = self.address_edit.text.len();
            self.address_edit.set_selection(0, len);
            self.last_address_sig = Some(self.current_address_sig());
        } else {
            self.sync_address_text_now();
        }
    }

    pub(crate) fn new_tab(&mut self) {
        let id = self.browser.new_tab("", "New Tab");
        self.browser.select_tab(id);
        self.menu = None;
        self.suggestions_open = false;
        self.sync_address_after_tab_switch();
    }

    pub(crate) fn select_tab(&mut self, id: TabId) {
        if self.browser.select_tab(id) {
            self.menu = None;
            self.suggestions_open = false;
            self.hovered_tab = None;
            self.sync_address_after_tab_switch();
        }
    }

    pub(crate) fn close_tab(&mut self, id: TabId) {
        let view = self.browser.tab(id).and_then(|tab| tab.view);
        if let Some(view_id) = view {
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
        }
        let _new_active = self.browser.close_tab(id);
        if self.hovered_tab == Some(id) {
            self.hovered_tab = None;
        }
        self.suggestions_open = false;
        self.sync_address_after_tab_switch();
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
    }

    pub(crate) fn toggle_pin_active(&mut self) {
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        let (id, pinned) = (tab.id, tab.pinned);
        self.browser.set_pinned(id, !pinned);
    }

    pub(crate) fn toggle_sidebar(&mut self) {
        self.config.layout.collapsed = !self.config.layout.collapsed;
    }

    pub(crate) fn toggle_bookmark_active(&mut self) {
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        if tab.is_new_tab() {
            return;
        }
        let url = tab.url.clone();
        if !self.bookmarks.remove(&url) {
            self.bookmarks.insert(url);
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
        self.navigate_tab(tab_id, url);
    }

    pub(crate) fn navigate_tab(&mut self, tab_id: TabId, url: String) {
        if !self.browser.begin_navigation(tab_id, url.clone()) {
            return;
        }
        if url.eq_ignore_ascii_case(TabState::NEW_TAB_URL) {
            self.refresh_address_if_idle();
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

    pub(crate) fn submit_address(&mut self, tx: &mut Tx) {
        let typed = self.address_edit.text.trim().to_string();
        let selected_url = if self.suggestions_open && !typed.is_empty() {
            self.selected_suggestion_url()
        } else {
            None
        };
        let url = selected_url.unwrap_or_else(|| normalize_address_input(&typed, &self.config));
        self.menu = None;
        self.suggestions_open = false;
        self.address_focused = false;
        self.navigate_active(&url);
        tx.blur();
        self.sync_address_text_now();
    }

    pub(crate) fn selected_suggestion_url(&self) -> Option<String> {
        let list = suggestions_for(&self.config, &self.address_edit.text);
        let index = self.selected_suggestion.min(list.len().saturating_sub(1));
        list.get(index).map(|item| item.url.clone())
    }

    pub(crate) fn pick_suggestion(&mut self, index: usize, tx: &mut Tx) {
        let url = suggestions_for(&self.config, &self.address_edit.text)
            .get(index)
            .map(|item| item.url.clone());
        if let Some(url) = url {
            self.navigate_active(&url);
        }
        self.menu = None;
        self.suggestions_open = false;
        self.address_focused = false;
        tx.blur();
        self.sync_address_text_now();
    }

    pub(crate) fn move_suggestion(&mut self, delta: i32) -> bool {
        let list = suggestions_for(&self.config, &self.address_edit.text);
        if list.is_empty() {
            return false;
        }
        if !self.suggestions_open {
            self.suggestions_open = true;
            self.selected_suggestion = 0;
            return true;
        }
        let len = list.len() as i32;
        let next = ((self.selected_suggestion as i32 + delta) % len + len) % len;
        self.selected_suggestion = next as usize;
        true
    }

    pub(crate) fn focus_address(&mut self, tx: &mut Tx) {
        if self.config.layout.frameless {
            self.frameless_revealed = true;
            self.frameless_hide_at = None;
        }
        self.menu = None;
        self.suggestions_open = false;
        self.selected_suggestion = 0;
        self.address_focused = true;
        self.address_edit.text = self.full_address_for_active();
        let len = self.address_edit.text.len();
        self.address_edit.set_selection(0, len);
        self.last_address_sig = Some(self.current_address_sig());
        tx.focus("address-input", true);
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
                self.pending_focus = Some(kind.first_item_key());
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

    pub(crate) fn toggle_site_menu(&mut self, tx: &mut Tx) {
        self.toggle_menu(MenuKind::SiteControls, Some(tx));
    }

    pub(crate) fn on_pointer_move(&mut self, event: PointerEvent, tx: &mut Tx) {
        if !self.config.layout.frameless {
            return;
        }
        let (x, y, w, h) = (event.x, event.y, event.w.max(1.0), event.h.max(1.0));
        let edge = x <= 6.0 || y <= 6.0 || x >= w - 6.0 || y >= h - 6.0;
        if edge {
            if !self.frameless_revealed {
                self.frameless_revealed = true;
            }
            self.frameless_hide_at = None;
        } else if self.frameless_revealed {
            let in_toolbar = y <= TOOLBAR_HEIGHT + 4.0;
            let sidebar_w = self.effective_sidebar_width();
            let in_sidebar = match self.config.layout.sidebar_side {
                SidebarSide::Left => x <= sidebar_w + 4.0,
                SidebarSide::Right => x >= w - sidebar_w - 4.0,
            };
            if in_toolbar
                || in_sidebar
                || self.menu.is_some()
                || self.suggestions_open
                || self.address_focused
            {
                self.frameless_hide_at = None;
            } else if self.frameless_hide_at.is_none() {
                let now = tx.clock();
                self.frameless_hide_at = Some(now + FRAMELESS_HIDE_DELAY);
                tx.wake_after(Duration::from_secs_f64(FRAMELESS_HIDE_DELAY));
            }
        }
    }

    // ----- Address display sync ----------------------------------------

    fn current_address_sig(&self) -> AddressSig {
        let tab = self.browser.active_tab();
        AddressSig {
            tab: tab.map(|tab| tab.id),
            url: tab.map(|tab| tab.url.clone()).unwrap_or_default(),
            title: tab.map(|tab| tab.title.clone()).unwrap_or_default(),
            new_tab: tab.is_some_and(|tab| tab.is_new_tab()),
            shows: self.config.toolbar.address_shows,
        }
    }

    fn full_address_for_active(&self) -> String {
        self.browser
            .active_tab()
            .filter(|tab| !tab.is_new_tab())
            .map(|tab| tab.url.clone())
            .unwrap_or_default()
    }

    fn display_address_for_active(&self) -> String {
        self.browser
            .active_tab()
            .map(|tab| display_address(tab, &self.config))
            .unwrap_or_default()
    }

    pub(crate) fn sync_address_text_now(&mut self) {
        let text = if self.address_focused {
            self.full_address_for_active()
        } else {
            self.display_address_for_active()
        };
        if self.address_edit.text != text {
            self.address_edit.text = text;
        }
        let len = self.address_edit.text.len();
        self.address_edit.set_caret(len);
        self.last_address_sig = Some(self.current_address_sig());
    }

    fn refresh_address_if_idle(&mut self) {
        if self.address_focused || self.suggestions_open {
            return;
        }
        let sig = self.current_address_sig();
        if self.last_address_sig.as_ref() == Some(&sig) {
            return;
        }
        self.last_address_sig = Some(sig);
        let text = self.display_address_for_active();
        self.address_edit.text = text;
        let len = self.address_edit.text.len();
        self.address_edit.set_caret(len);
    }

    pub(crate) fn sync_focus(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        let observed = tx.focused().map(str::to_owned);
        match observed {
            Some(key) => {
                if self.focused_key.as_deref() != Some(key.as_str()) {
                    let was_address = self.address_focused;
                    let now_address = key == "address-input";
                    self.focused_key = Some(key);
                    if now_address && !was_address {
                        self.address_focused = true;
                        self.suggestions_open = false;
                        self.selected_suggestion = 0;
                        self.menu = None;
                        self.address_edit.text = self.full_address_for_active();
                        let len = self.address_edit.text.len();
                        self.address_edit.set_selection(0, len);
                        self.last_address_sig = Some(self.current_address_sig());
                    } else if !now_address && was_address {
                        self.address_focused = false;
                        self.suggestions_open = false;
                        let text = self.display_address_for_active();
                        self.address_edit.text = text;
                        let len = self.address_edit.text.len();
                        self.address_edit.set_caret(len);
                        self.last_address_sig = Some(self.current_address_sig());
                    } else if now_address && was_address {
                        // Focus arrived after a scene or shortcut already prepared the field.
                        self.last_address_sig = Some(self.current_address_sig());
                    }
                    changed = true;
                }
            }
            None => {
                if let Some(previous) = self.focused_key.take() {
                    if previous == "address-input" || self.address_focused {
                        self.address_focused = false;
                        self.suggestions_open = false;
                        let text = self.display_address_for_active();
                        self.address_edit.text = text;
                        let len = self.address_edit.text.len();
                        self.address_edit.set_caret(len);
                        self.last_address_sig = Some(self.current_address_sig());
                    }
                    changed = true;
                }
            }
        }
        changed
    }

    // ----- Config reload -----------------------------------------------

    fn apply_config_reload(&mut self, result: ReloadResult) -> bool {
        match result {
            ReloadResult::Unchanged => {
                // Keep the banner if an earlier failed parse is still on disk.
                let store_error = self.config_store.last_error().cloned();
                if store_error != self.config_error && store_error.is_some() {
                    self.config_error = store_error;
                    true
                } else {
                    false
                }
            }
            ReloadResult::Reloaded => {
                let was_frameless = self.config.layout.frameless;
                self.config = self.config_store.config().clone();
                self.config_error = None;
                self.sidebar_width_override = None;
                if was_frameless != self.config.layout.frameless {
                    self.frameless_revealed = !self.config.layout.frameless;
                    self.frameless_hide_at = None;
                }
                if !self.address_focused && !self.suggestions_open {
                    self.last_address_sig = None;
                    self.refresh_address_if_idle();
                }
                true
            }
            ReloadResult::Failed(error) => {
                if self.config_error.as_ref() == Some(&error) {
                    false
                } else {
                    self.config_error = Some(error);
                    true
                }
            }
        }
    }

    pub(crate) fn finish_poll(&mut self, t: f64, tx: &mut Tx) -> bool {
        let mut changed = self.sync_focus(tx);
        if let Some(key) = self.pending_focus.take() {
            tx.focus(key, true);
            changed = true;
        }
        let appearance = (
            self.config.appearance.mode,
            self.config
                .appearance
                .theme
                .eq_ignore_ascii_case("wavestorm"),
        );
        if appearance != self.applied_appearance {
            self.applied_appearance = appearance;
            tx.set_color_scheme(desired_color_scheme(&self.config));
            changed = true;
        }
        if let Some(deadline) = self.frameless_hide_at
            && t >= deadline
        {
            self.frameless_hide_at = None;
            if self.config.layout.frameless {
                self.frameless_revealed = false;
                changed = true;
            }
        }
        if t >= self.next_config_check {
            self.next_config_check = t + CONFIG_POLL_INTERVAL;
            let result = self.config_store.reload_if_changed();
            changed |= self.apply_config_reload(result);
            tx.wake_after(Duration::from_secs_f64(CONFIG_POLL_INTERVAL));
        }
        changed
    }
}

pub(crate) fn color_scheme_for(mode: AppearanceMode) -> ColorScheme {
    match mode {
        AppearanceMode::System => ColorScheme::System,
        AppearanceMode::Light => ColorScheme::Light,
        AppearanceMode::Dark => ColorScheme::Dark,
    }
}

pub(crate) fn desired_color_scheme(config: &Config) -> ColorScheme {
    if config.appearance.theme.eq_ignore_ascii_case("wavestorm") {
        ColorScheme::Dark
    } else {
        color_scheme_for(config.appearance.mode)
    }
}

pub(crate) fn setup_state(s: &mut State, waker: Waker) {
    let wake: Waker = waker.clone();
    s.install_render_waker(waker);
    s.engine.set_wake_callback(Some(Box::new(move || wake())));
}

pub(crate) fn poll_state(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let mut changed = s.drain_engine();
    changed |= s.finish_poll(t, tx);
    changed
}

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

pub(crate) fn host_of_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        if let Some(rest) = url.strip_prefix("about:") {
            return rest.to_string();
        }
        return String::new();
    };
    if scheme.eq_ignore_ascii_case("solene") || scheme.eq_ignore_ascii_case("about") {
        return String::new();
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or(authority);
    host.trim().to_string()
}

pub(crate) fn is_new_tab_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case(TabState::NEW_TAB_URL)
}

/// A short tab title used until the engine reports a real page title.
pub(crate) fn fallback_title(url: &str) -> String {
    let trimmed = url.trim();
    if is_new_tab_url(trimmed) {
        return "New Tab".to_string();
    }
    if let Some(rest) = trimmed.strip_prefix("solene://") {
        let path = rest.split(['/', '?', '#']).next().unwrap_or("");
        return match path.to_ascii_lowercase().as_str() {
            "newtab" => "New Tab".to_string(),
            "error" => "Error".to_string(),
            "crash" => "Crashed".to_string(),
            "slow" => "Slow page".to_string(),
            "popup" => "Popup".to_string(),
            "" => "Solene".to_string(),
            other => format!("solene://{other}"),
        };
    }
    let host = host_of_url(trimmed);
    if host.is_empty() {
        trimmed.to_string()
    } else {
        host
    }
}

pub(crate) fn display_address(tab: &TabState, config: &Config) -> String {
    if tab.is_new_tab() {
        return String::new();
    }
    match config.toolbar.address_shows {
        AddressShows::Full => tab.url.clone(),
        AddressShows::Host => {
            let host = host_of_url(&tab.url);
            if host.is_empty() {
                tab.url.clone()
            } else {
                host
            }
        }
    }
}

pub(crate) fn format_chord(chord: &str) -> String {
    chord
        .split('+')
        .map(|part| match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            "cmd" | "mod" => "Ctrl".to_string(),
            "enter" => "Enter".to_string(),
            "tab" => "Tab".to_string(),
            "escape" => "Esc".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    out
}

fn engine_search(config: &Config) -> (&'static str, &'static str) {
    match config.search.default.trim().to_ascii_lowercase().as_str() {
        "google" => ("Google", "https://www.google.com/search?q="),
        "bing" => ("Bing", "https://www.bing.com/search?q="),
        "brave" => ("Brave Search", "https://search.brave.com/search?q="),
        "startpage" => ("Startpage", "https://www.startpage.com/sp/search?query="),
        "kagi" => ("Kagi", "https://kagi.com/search?q="),
        _ => ("DuckDuckGo", "https://duckduckgo.com/?q="),
    }
}

pub(crate) fn search_url(config: &Config, query: &str) -> String {
    let trimmed = query.trim();
    if config.search.bangs
        && let Some(rest) = trimmed.strip_prefix('!')
    {
        let mut parts = rest.splitn(2, char::is_whitespace);
        let bang = parts.next().unwrap_or("").to_ascii_lowercase();
        let term = parts.next().unwrap_or("").trim();
        if !term.is_empty() {
            let mapped = match bang.as_str() {
                "w" | "wiki" | "wikipedia" => Some(format!(
                    "https://en.wikipedia.org/w/index.php?search={}",
                    percent_encode(term)
                )),
                "gh" | "github" => Some(format!(
                    "https://github.com/search?q={}",
                    percent_encode(term)
                )),
                "mdn" => Some(format!(
                    "https://developer.mozilla.org/en-US/search?q={}",
                    percent_encode(term)
                )),
                "ddg" => Some(format!(
                    "https://duckduckgo.com/?q={}",
                    percent_encode(term)
                )),
                "g" | "google" => Some(format!(
                    "https://www.google.com/search?q={}",
                    percent_encode(term)
                )),
                _ => None,
            };
            if let Some(url) = mapped {
                return url;
            }
        }
    }
    let (_, base) = engine_search(config);
    format!("{}{}", base, percent_encode(trimmed))
}

pub(crate) fn looks_like_url_input(input: &str) -> bool {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return false;
    }
    let has_scheme = trimmed.split_once("://").is_some_and(|(scheme, rest)| {
        !scheme.is_empty() && !rest.is_empty() && !scheme.contains(' ')
    });
    if has_scheme || trimmed.starts_with("about:") || trimmed.starts_with("data:") {
        return true;
    }
    !trimmed.contains(char::is_whitespace)
        && (trimmed.contains('.')
            || trimmed.starts_with("localhost")
            || trimmed.contains("localhost:")
            || trimmed.contains(":/"))
}

pub(crate) fn normalize_address_input(input: &str, config: &Config) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return TabState::NEW_TAB_URL.to_string();
    }
    let has_scheme = trimmed.split_once("://").is_some_and(|(scheme, rest)| {
        !scheme.is_empty() && !rest.is_empty() && !scheme.contains(' ')
    });
    if has_scheme || trimmed.starts_with("about:") || trimmed.starts_with("data:") {
        return trimmed.to_string();
    }
    if looks_like_url_input(trimmed) {
        return format!("https://{trimmed}");
    }
    search_url(config, trimmed)
}

const RECENTS: &[(&str, &str, &str)] = &[
    (
        "https://en.wikipedia.org/wiki/Web_browser",
        "Web browser — Wikipedia",
        "en.wikipedia.org",
    ),
    (
        "https://en.wikipedia.org/wiki/World_Wide_Web",
        "World Wide Web — Wikipedia",
        "en.wikipedia.org",
    ),
    (
        "https://github.com/anomalyco/solene",
        "anomalyco/solene — GitHub",
        "github.com",
    ),
    ("https://example.com/", "Example Domain", "example.com"),
    (
        "https://developer.mozilla.org/",
        "MDN Web Docs",
        "developer.mozilla.org",
    ),
    ("https://docs.rs/", "docs.rs", "docs.rs"),
    (
        "https://news.ycombinator.com/",
        "Hacker News",
        "news.ycombinator.com",
    ),
];

pub(crate) fn suggestions_for(config: &Config, query: &str) -> Vec<Suggestion> {
    let query = query.trim();
    let mut out = Vec::new();
    if query.is_empty() {
        for (url, title, subtitle) in RECENTS.iter().take(5) {
            out.push(Suggestion {
                url: (*url).to_string(),
                title: (*title).to_string(),
                subtitle: (*subtitle).to_string(),
                search: false,
            });
        }
        return out;
    }
    if looks_like_url_input(query) {
        out.push(Suggestion {
            url: normalize_address_input(query, config),
            title: format!("Go to {query}"),
            subtitle: "Open address".to_string(),
            search: false,
        });
    }
    let lower = query.to_ascii_lowercase();
    for (url, title, subtitle) in RECENTS {
        if url.to_ascii_lowercase().contains(&lower)
            || title.to_ascii_lowercase().contains(&lower)
            || subtitle.to_ascii_lowercase().contains(&lower)
        {
            out.push(Suggestion {
                url: (*url).to_string(),
                title: (*title).to_string(),
                subtitle: (*subtitle).to_string(),
                search: false,
            });
        }
    }
    let (engine, _) = engine_search(config);
    out.push(Suggestion {
        url: search_url(config, query),
        title: format!("Search {engine} for “{query}”"),
        subtitle: format!("Search with {engine}"),
        search: true,
    });
    out
}

// ----- Key handling -----------------------------------------------------

pub(crate) fn chord_of(ev: &KeyEvent) -> Option<String> {
    let mut ctrl = ev.mods.cmd || ev.mods.ctrl;
    let key = match &ev.key {
        Key::Command(c) => {
            ctrl = true;
            c.to_ascii_lowercase().to_string()
        }
        Key::Text(text) => {
            let lower = text.to_ascii_lowercase();
            if lower.chars().count() == 1 {
                lower
            } else {
                return None;
            }
        }
        Key::Enter => "enter".to_string(),
        Key::Escape => "escape".to_string(),
        Key::Tab => "tab".to_string(),
        Key::Backspace => "backspace".to_string(),
        Key::Delete => "delete".to_string(),
        Key::Left => "left".to_string(),
        Key::Right => "right".to_string(),
        Key::Up => "up".to_string(),
        Key::Down => "down".to_string(),
        Key::Home => "home".to_string(),
        Key::End => "end".to_string(),
        Key::Function(n) => format!("f{n}"),
        _ => return None,
    };
    let mut parts = Vec::new();
    if ctrl {
        parts.push("ctrl");
    }
    if ev.mods.alt {
        parts.push("alt");
    }
    if ev.mods.shift {
        parts.push("shift");
    }
    parts.push(&key);
    Some(parts.join("+"))
}

pub(crate) fn action_for_key(state: &State, ev: &KeyEvent) -> Option<String> {
    let chord = chord_of(ev)?;
    if let Some(action) = state.config.keys.get(&chord) {
        return Some(action.clone());
    }
    let action = match chord.as_str() {
        "ctrl+w" => "tab.close",
        "ctrl+r" | "f5" => "page.reload",
        "ctrl+tab" => "tab.next",
        "ctrl+shift+tab" => "tab.prev",
        "alt+left" => "page.back",
        "alt+right" => "page.forward",
        "f11" => "window.fullscreen",
        "escape" if state.menu.is_some() || state.suggestions_open => "dismiss",
        _ => return None,
    };
    Some(action.to_string())
}

pub(crate) fn run_action(
    state: &mut State,
    action: &str,
    ev: Option<&KeyEvent>,
    tx: &mut Tx,
) -> bool {
    match action {
        "tab.new" => {
            state.new_tab();
            true
        }
        "tab.close" => {
            state.close_active_tab();
            true
        }
        "tab.next" => {
            state.cycle_tab(1);
            true
        }
        "tab.prev" => {
            state.cycle_tab(-1);
            true
        }
        "address.focus" => {
            state.focus_address(tx);
            true
        }
        "sidebar.toggle" => {
            state.toggle_sidebar();
            true
        }
        "page.reload" => {
            state.reload_or_stop();
            true
        }
        "page.back" => {
            state.go_back();
            true
        }
        "page.forward" => {
            state.go_forward();
            true
        }
        "menu.open" => {
            state.toggle_menu(MenuKind::Main, Some(tx));
            true
        }
        "dismiss" => {
            if state.menu.is_some() {
                state.close_menu(Some(tx));
            } else if state.suggestions_open {
                state.suggestions_open = false;
            }
            true
        }
        "window.fullscreen" => {
            let _ = ev;
            tx.toggle_full_screen();
            true
        }
        _ => {
            let _ = ev;
            false
        }
    }
}

pub(crate) fn on_app_key(state: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if let Key::Escape = ev.key {
        if state.menu.is_some() {
            state.close_menu(Some(tx));
            return true;
        }
        if state.suggestions_open {
            state.suggestions_open = false;
            return true;
        }
    }
    let Some(action) = action_for_key(state, ev) else {
        return false;
    };
    run_action(state, &action, Some(ev), tx)
}

// ----- Snapshot scenes --------------------------------------------------

fn reset_browser(state: &mut State) {
    state.browser.tabs.clear();
    state.browser.active_tab = None;
    state.surfaces.clear();
}

fn push_tab(
    state: &mut State,
    title: &str,
    url: &str,
    pinned: bool,
    load: LoadState,
    can_back: bool,
    can_forward: bool,
) -> TabId {
    let id = state.browser.new_tab(url, title);
    if let Some(tab) = state.browser.tab_mut(id) {
        tab.title = title.to_string();
        tab.url = url.to_string();
        tab.pinned = pinned;
        tab.navigation.load = load;
        tab.navigation.can_go_back = can_back;
        tab.navigation.can_go_forward = can_forward;
    }
    id
}

fn scene_single_page(state: &mut State, title: &str, url: &str, load: LoadState) {
    reset_browser(state);
    let id = push_tab(state, title, url, false, load, true, false);
    state.browser.select_tab(id);
    state.menu = None;
    state.hovered_tab = None;
    state.suggestions_open = false;
    state.address_focused = false;
    state.pending_focus = None;
    state.focused_key = None;
    state.sync_address_text_now();
}

fn scene_wavestorm(state: &mut State) {
    state.config.appearance.theme = "wavestorm".to_string();
}

fn scene_sidebar_collapsed(state: &mut State) {
    state.config.layout.collapsed = true;
}

fn scene_sidebar_right(state: &mut State) {
    state.config.layout.sidebar_side = SidebarSide::Right;
}

fn scene_sidebar_narrow(state: &mut State) {
    state.config.layout.sidebar_width = 160;
}

fn scene_sidebar_wide(state: &mut State) {
    state.config.layout.sidebar_width = 360;
}

fn scene_tabs_one(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
}

fn scene_tabs_many(state: &mut State) {
    reset_browser(state);
    let entries: &[(&str, &str)] = &[
        (
            "Web browser — Wikipedia",
            "https://en.wikipedia.org/wiki/Web_browser",
        ),
        (
            "anomalyco/solene: A calmer browser built on Rune and Ladybird",
            "https://github.com/anomalyco/solene",
        ),
        (
            "A very long page title that keeps going and going and going — Example Domain",
            "https://example.com/articles/a-very-long-title",
        ),
        ("Hacker News", "https://news.ycombinator.com/"),
        ("docs.rs — rune 0.0.1 documentation", "https://docs.rs/rune"),
        (
            "CSS grid layout — MDN Web Docs",
            "https://developer.mozilla.org/en-US/docs/Web/CSS/CSS_grid_layout",
        ),
        ("Example Domain", "https://example.com/"),
        ("Rust Programming Language", "https://www.rust-lang.org/"),
        ("Wavestorm Software", "https://wavestorm.example/"),
        (
            "A second very long title to check that titles fade out cleanly at the edge",
            "https://example.org/a-second-very-long-title",
        ),
    ];
    let mut active = None;
    for (index, (title, url)) in entries.iter().enumerate() {
        let id = push_tab(
            state,
            title,
            url,
            false,
            LoadState::Loaded,
            index > 0,
            false,
        );
        if index == 0 {
            active = Some(id);
        }
    }
    state.browser.active_tab = active;
    state.menu = None;
    state.hovered_tab = None;
    state.suggestions_open = false;
    state.address_focused = false;
    state.sync_address_text_now();
}

fn scene_tabs_pinned(state: &mut State) {
    reset_browser(state);
    let wiki = push_tab(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        true,
        LoadState::Loaded,
        true,
        false,
    );
    push_tab(
        state,
        "anomalyco/solene — GitHub",
        "https://github.com/anomalyco/solene",
        true,
        LoadState::Loaded,
        true,
        false,
    );
    push_tab(
        state,
        "Example Domain",
        "https://example.com/",
        false,
        LoadState::Loaded,
        true,
        false,
    );
    push_tab(
        state,
        "MDN Web Docs",
        "https://developer.mozilla.org/",
        false,
        LoadState::Loaded,
        true,
        false,
    );
    state.browser.active_tab = Some(wiki);
    state.menu = None;
    state.hovered_tab = None;
    state.suggestions_open = false;
    state.address_focused = false;
    state.sync_address_text_now();
}

fn scene_address_focused(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
    state.address_focused = true;
    state.suggestions_open = false;
    state.address_edit.text = "https://en.wikipedia.org/wiki/Web_browser".to_string();
    let len = state.address_edit.text.len();
    state.address_edit.set_selection(0, len);
    state.pending_focus = Some("address-input");
    state.focused_key = None;
    let sig = state.current_address_sig();
    state.last_address_sig = Some(sig);
}

fn scene_address_suggestions(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
    state.address_focused = true;
    state.suggestions_open = true;
    state.selected_suggestion = 0;
    state.address_edit.text = "wiki".to_string();
    let len = state.address_edit.text.len();
    state.address_edit.set_caret(len);
    state.pending_focus = Some("address-input");
    state.focused_key = None;
}

fn scene_frameless_hidden(state: &mut State) {
    state.config.layout.frameless = true;
    state.frameless_revealed = false;
    state.frameless_hide_at = None;
}

fn scene_frameless_revealed(state: &mut State) {
    state.config.layout.frameless = true;
    state.frameless_revealed = true;
    state.frameless_hide_at = None;
}

fn scene_page_loading(state: &mut State) {
    scene_single_page(
        state,
        "en.wikipedia.org",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loading {
            progress: Some(0.55),
        },
    );
}

fn scene_page_error(state: &mut State) {
    scene_single_page(
        state,
        "unreachable.example",
        "https://unreachable.example/",
        LoadState::Failed {
            message: "ERR_NAME_NOT_RESOLVED — the host could not be reached.".to_string(),
        },
    );
}

fn scene_page_crashed(state: &mut State) {
    scene_single_page(
        state,
        "Example Domain",
        "https://example.com/",
        LoadState::Crashed {
            message: "The renderer process stopped unexpectedly.".to_string(),
        },
    );
}

fn scene_page_loaded_github(state: &mut State) {
    scene_single_page(
        state,
        "anomalyco/solene — GitHub",
        "https://github.com/anomalyco/solene",
        LoadState::Loaded,
    );
}

fn scene_no_page_card(state: &mut State) {
    state.config.layout.page_card = false;
}

fn scene_config_error(state: &mut State) {
    state.config_error = Some(ConfigError::new(
        Some(4),
        "sidebar_width must be between 160 and 360",
    ));
}

fn scene_dense(state: &mut State) {
    state.config.appearance.density = solene_core::Density::Compact;
}

fn scene_menu_main(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::Main);
}

fn scene_menu_profile(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::Profile);
}

fn scene_menu_extensions(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::Extensions);
}

fn scene_site_menu(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::SiteControls);
}

fn scene_extensions(state: &mut State) {
    scene_tabs_one(state);
    state.extensions = vec!["Shield", "Reader"];
}

pub(crate) type SceneEntry = (&'static str, fn(&mut State));

pub(crate) static SCENES: &[SceneEntry] = &[
    ("wavestorm", scene_wavestorm),
    ("sidebar-collapsed", scene_sidebar_collapsed),
    ("sidebar-right", scene_sidebar_right),
    ("sidebar-narrow", scene_sidebar_narrow),
    ("sidebar-wide", scene_sidebar_wide),
    ("tabs-one", scene_tabs_one),
    ("tabs-many", scene_tabs_many),
    ("tabs-pinned", scene_tabs_pinned),
    ("address-focused", scene_address_focused),
    ("address-suggestions", scene_address_suggestions),
    ("frameless", scene_frameless_hidden),
    ("frameless-revealed", scene_frameless_revealed),
    ("page-loaded", scene_tabs_one),
    ("page-github", scene_page_loaded_github),
    ("page-loading", scene_page_loading),
    ("page-error", scene_page_error),
    ("page-crashed", scene_page_crashed),
    ("no-page-card", scene_no_page_card),
    ("config-error", scene_config_error),
    ("dense", scene_dense),
    ("menu-main", scene_menu_main),
    ("menu-profile", scene_menu_profile),
    ("menu-extensions", scene_menu_extensions),
    ("site-menu", scene_site_menu),
    ("extensions", scene_extensions),
];

#[cfg(test)]
fn next_test_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use rune::Mods;
    use solene_core::FrameId;
    use solene_engine::{CpuFrame, EngineCapabilities, FrameData, PixelFormat, WakeCallback};

    type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
    type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

    struct FakeEngine {
        commands: CommandLog,
        events: EventQueue,
    }

    impl FakeEngine {
        fn new() -> (Self, CommandLog, EventQueue) {
            let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
            let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
            (
                Self {
                    commands: Arc::clone(&commands),
                    events: Arc::clone(&events),
                },
                commands,
                events,
            )
        }
    }

    impl Engine for FakeEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }

        fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            self.events.lock().unwrap().pop_front()
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    fn fake_state() -> (State, CommandLog, EventQueue) {
        let (engine, commands, events) = FakeEngine::new();
        (State::for_test(Box::new(engine)), commands, events)
    }

    fn simple_state() -> State {
        fake_state().0
    }

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn queue(events: &EventQueue, event: EngineEvent) {
        events.lock().unwrap().push_back(event);
    }

    fn key_event(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    fn ctrl_key(key: Key) -> KeyEvent {
        key_event(
            key,
            Mods {
                cmd: true,
                ctrl: true,
                ..Mods::NONE
            },
        )
    }

    struct TempConfig {
        path: PathBuf,
    }

    impl TempConfig {
        fn new(contents: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "solene-ui-config-test-{}-{}.toml",
                std::process::id(),
                next_test_id()
            ));
            std::fs::write(&path, contents).unwrap();
            Self { path }
        }

        fn write(&self, contents: &str) {
            std::fs::write(&self.path, contents).unwrap();
        }
    }

    impl Drop for TempConfig {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    #[test]
    fn url_search_and_bang_normalization() {
        let mut config = Config::default();
        assert_eq!(normalize_address_input("", &config), "solene://newtab");
        assert_eq!(normalize_address_input("  ", &config), "solene://newtab");
        assert_eq!(
            normalize_address_input("example.com", &config),
            "https://example.com"
        );
        assert_eq!(
            normalize_address_input("localhost:3000", &config),
            "https://localhost:3000"
        );
        assert_eq!(
            normalize_address_input("https://example.com/path", &config),
            "https://example.com/path"
        );
        assert_eq!(
            normalize_address_input("solene://slow", &config),
            "solene://slow"
        );
        assert_eq!(
            normalize_address_input("about:blank", &config),
            "about:blank"
        );
        assert_eq!(
            normalize_address_input("rust browser", &config),
            "https://duckduckgo.com/?q=rust%20browser"
        );
        assert_eq!(
            normalize_address_input("a&b", &config),
            "https://duckduckgo.com/?q=a%26b"
        );
        assert_eq!(
            normalize_address_input("hello world.com", &config),
            "https://duckduckgo.com/?q=hello%20world.com"
        );

        assert_eq!(
            search_url(&config, "!w Rust"),
            "https://en.wikipedia.org/w/index.php?search=Rust"
        );
        assert_eq!(
            search_url(&config, "!wiki Web browser"),
            "https://en.wikipedia.org/w/index.php?search=Web%20browser"
        );
        assert_eq!(
            search_url(&config, "!gh rune"),
            "https://github.com/search?q=rune"
        );
        assert_eq!(
            search_url(&config, "!mdn grid"),
            "https://developer.mozilla.org/en-US/search?q=grid"
        );
        assert_eq!(
            search_url(&config, "!g solene"),
            "https://www.google.com/search?q=solene"
        );
        assert_eq!(
            search_url(&config, "!ddg web"),
            "https://duckduckgo.com/?q=web"
        );
        assert_eq!(
            search_url(&config, "!zzz keep"),
            "https://duckduckgo.com/?q=%21zzz%20keep"
        );

        config.search.bangs = false;
        assert_eq!(
            search_url(&config, "!w Rust"),
            "https://duckduckgo.com/?q=%21w%20Rust"
        );
        config.search.bangs = true;
        config.search.default = "Google".to_string();
        assert_eq!(
            search_url(&config, "rust browser"),
            "https://www.google.com/search?q=rust%20browser"
        );
        config.search.default = "kagi".to_string();
        assert_eq!(
            search_url(&config, "rust"),
            "https://kagi.com/search?q=rust"
        );
    }

    #[test]
    fn hosts_titles_and_address_display() {
        assert_eq!(
            host_of_url("https://user@en.wikipedia.org:8443/wiki?x=1#top"),
            "en.wikipedia.org:8443"
        );
        assert_eq!(host_of_url("https://example.com/"), "example.com");
        assert_eq!(host_of_url("http://localhost:8080/x"), "localhost:8080");
        assert_eq!(host_of_url("solene://newtab"), "");
        assert_eq!(host_of_url("about:blank"), "blank");
        assert_eq!(host_of_url("not a url"), "");

        assert!(is_new_tab_url(""));
        assert!(is_new_tab_url("solene://newtab"));
        assert!(!is_new_tab_url("https://example.com"));
        assert_eq!(fallback_title("solene://newtab"), "New Tab");
        assert_eq!(fallback_title("solene://error"), "Error");
        assert_eq!(fallback_title("solene://crash"), "Crashed");
        assert_eq!(fallback_title("solene://slow"), "Slow page");
        assert_eq!(fallback_title("solene://popup"), "Popup");
        assert_eq!(fallback_title("solene://unknown"), "solene://unknown");
        assert_eq!(fallback_title("https://example.com/a"), "example.com");
        assert_eq!(fallback_title("about:blank"), "blank");

        let mut config = Config::default();
        let mut tab = TabState::new(TabId::new(1));
        assert_eq!(display_address(&tab, &config), "");

        tab.url = "https://en.wikipedia.org/wiki/Web_browser".to_string();
        tab.navigation.load = LoadState::Loaded;
        assert_eq!(display_address(&tab, &config), "en.wikipedia.org");

        config.toolbar.address_shows = AddressShows::Full;
        assert_eq!(
            display_address(&tab, &config),
            "https://en.wikipedia.org/wiki/Web_browser"
        );

        config.toolbar.address_shows = AddressShows::Host;
        tab.url = "solene://slow".to_string();
        assert_eq!(display_address(&tab, &config), "solene://slow");
    }

    #[test]
    fn suggestions_cover_recents_urls_and_searches() {
        let config = Config::default();
        let recent = suggestions_for(&config, "");
        assert_eq!(recent.len(), 5);
        assert!(recent.iter().all(|item| !item.search));

        let wiki = suggestions_for(&config, "wiki");
        assert_eq!(wiki.len(), 3);
        assert!(wiki[0].url.contains("Web_browser"));
        assert!(!wiki[0].search);
        let search = wiki.last().unwrap();
        assert!(search.search);
        assert_eq!(search.url, "https://duckduckgo.com/?q=wiki");
        assert!(search.title.contains("DuckDuckGo"));

        let url = suggestions_for(&config, "example.com");
        assert_eq!(url[0].title, "Go to example.com");
        assert_eq!(url[0].url, "https://example.com");
        assert!(!url[0].search);
        assert!(url.last().unwrap().search);

        let internal = suggestions_for(&config, "solene://slow");
        assert_eq!(internal[0].url, "solene://slow");
        assert_eq!(internal[0].title, "Go to solene://slow");

        let mut state = simple_state();
        state.address_edit.text = "wiki".to_string();
        state.suggestions_open = true;
        state.selected_suggestion = 0;
        assert_eq!(state.suggestions().len(), 3);
        assert!(state.move_suggestion(1));
        assert_eq!(state.selected_suggestion, 1);
        assert!(state.move_suggestion(1));
        assert_eq!(state.selected_suggestion, 2);
        assert_eq!(
            state.selected_suggestion_url().as_deref(),
            Some("https://duckduckgo.com/?q=wiki")
        );
        assert!(state.move_suggestion(1));
        assert_eq!(state.selected_suggestion, 0);
        assert!(state.move_suggestion(-1));
        assert_eq!(state.selected_suggestion, 2);
        assert_eq!(
            state.selected_suggestion_url().as_deref(),
            Some("https://duckduckgo.com/?q=wiki")
        );

        state.selected_suggestion = 0;
        state.suggestions_open = false;
        assert_eq!(
            state.selected_suggestion_url().as_deref(),
            Some("https://en.wikipedia.org/wiki/Web_browser")
        );
    }

    #[test]
    fn sidebar_width_clamps_drags_and_snaps() {
        assert_eq!(clamp_sidebar_width(100.0), SIDEBAR_MIN);
        assert_eq!(clamp_sidebar_width(500.0), SIDEBAR_MAX);
        assert_eq!(clamp_sidebar_width(f32::NAN), SIDEBAR_DEFAULT);
        assert_eq!(clamp_sidebar_width(f32::INFINITY), SIDEBAR_DEFAULT);

        assert_eq!(snap_sidebar_width(192.0), 200.0);
        assert_eq!(snap_sidebar_width(208.0), 200.0);
        assert_eq!(snap_sidebar_width(209.0), 209.0);
        assert_eq!(snap_sidebar_width(191.0), 191.0);
        assert_eq!(snap_sidebar_width(100.0), 160.0);
        assert_eq!(snap_sidebar_width(500.0), 360.0);

        let mut state = simple_state();
        assert_eq!(state.effective_sidebar_width(), 200.0);
        state.config.layout.sidebar_width = 400;
        assert_eq!(state.effective_sidebar_width(), 360.0);
        state.config.layout.sidebar_width = 10;
        assert_eq!(state.effective_sidebar_width(), 160.0);

        state.config.layout.sidebar_width = 200;
        state.config.layout.collapsed = true;
        assert_eq!(state.effective_sidebar_width(), SIDEBAR_COLLAPSED);
        state.toggle_sidebar();
        assert_eq!(state.effective_sidebar_width(), 200.0);

        state.sidebar_drag_start();
        state.sidebar_drag_to(100.0);
        assert_eq!(state.effective_sidebar_width(), 300.0);
        state.sidebar_drag_start();
        state.sidebar_drag_to(-103.0);
        assert_eq!(state.effective_sidebar_width(), 200.0);

        state.config.layout.sidebar_side = SidebarSide::Right;
        state.sidebar_drag_start();
        state.sidebar_drag_to(-60.0);
        assert_eq!(state.effective_sidebar_width(), 260.0);

        state.resize_sidebar_by(15.0);
        assert_eq!(state.effective_sidebar_width(), 275.0);
    }

    #[test]
    fn key_chords_and_actions_follow_config_with_fallbacks() {
        let mut state = simple_state();
        assert_eq!(
            chord_of(&ctrl_key(Key::Command('t'))).as_deref(),
            Some("ctrl+t")
        );
        assert_eq!(
            chord_of(&ctrl_key(Key::Text("l".to_string()))).as_deref(),
            Some("ctrl+l")
        );
        assert_eq!(
            chord_of(&key_event(Key::Function(11), Mods::NONE)).as_deref(),
            Some("f11")
        );
        assert_eq!(
            chord_of(&key_event(Key::Text("ab".to_string()), Mods::NONE)),
            None
        );

        assert_eq!(
            action_for_key(&state, &ctrl_key(Key::Command('t'))).as_deref(),
            Some("tab.new")
        );
        assert_eq!(
            action_for_key(&state, &ctrl_key(Key::Text("l".to_string()))).as_deref(),
            Some("address.focus")
        );
        assert_eq!(
            action_for_key(&state, &ctrl_key(Key::Text("s".to_string()))).as_deref(),
            Some("sidebar.toggle")
        );
        assert_eq!(
            action_for_key(&state, &ctrl_key(Key::Text("w".to_string()))).as_deref(),
            Some("tab.close")
        );
        assert_eq!(
            action_for_key(&state, &ctrl_key(Key::Text("r".to_string()))).as_deref(),
            Some("page.reload")
        );
        assert_eq!(
            action_for_key(&state, &key_event(Key::Function(5), Mods::NONE)).as_deref(),
            Some("page.reload")
        );
        assert_eq!(
            action_for_key(&state, &ctrl_key(Key::Tab)).as_deref(),
            Some("tab.next")
        );
        assert_eq!(
            action_for_key(
                &state,
                &key_event(
                    Key::Tab,
                    Mods {
                        cmd: true,
                        ctrl: true,
                        shift: true,
                        ..Mods::NONE
                    }
                )
            )
            .as_deref(),
            Some("tab.prev")
        );
        assert_eq!(
            action_for_key(&state, &key_event(Key::Left, Mods::ALT)).as_deref(),
            Some("page.back")
        );
        assert_eq!(
            action_for_key(&state, &key_event(Key::Right, Mods::ALT)).as_deref(),
            Some("page.forward")
        );
        assert_eq!(
            action_for_key(&state, &key_event(Key::Function(11), Mods::NONE)).as_deref(),
            Some("window.fullscreen")
        );
        assert_eq!(
            action_for_key(&state, &key_event(Key::Escape, Mods::NONE)),
            None
        );
        state.menu = Some(MenuKind::Main);
        assert_eq!(
            action_for_key(&state, &key_event(Key::Escape, Mods::NONE)).as_deref(),
            Some("dismiss")
        );
        state.menu = None;
        state.suggestions_open = true;
        assert_eq!(
            action_for_key(&state, &key_event(Key::Escape, Mods::NONE)).as_deref(),
            Some("dismiss")
        );

        state.config.keys.remove("ctrl+t");
        state
            .config
            .keys
            .insert("alt+t".to_string(), "tab.new".to_string());
        assert_eq!(
            action_for_key(&state, &key_event(Key::Text("t".to_string()), Mods::ALT)).as_deref(),
            Some("tab.new")
        );
        assert_eq!(action_for_key(&state, &ctrl_key(Key::Command('t'))), None);

        assert_eq!(format_chord("ctrl+shift+tab"), "Ctrl+Shift+Tab");
        assert_eq!(format_chord("alt+left"), "Alt+Left");
        assert_eq!(format_chord("ctrl+l"), "Ctrl+L");
        assert_eq!(
            state.shortcut_label("sidebar.toggle").as_deref(),
            Some("Ctrl+S")
        );
    }

    #[test]
    fn tab_and_bookmark_actions_update_state() {
        let mut state = simple_state();
        assert_eq!(state.browser.tabs.len(), 1);
        let first = state.browser.active_tab_id().unwrap();
        state.toggle_pin_active();
        assert!(state.browser.tab(first).unwrap().pinned);

        state.new_tab();
        assert_eq!(state.browser.tabs.len(), 2);
        let second = state.browser.active_tab_id().unwrap();
        assert_ne!(second, first);

        state.select_tab(first);
        assert_eq!(state.browser.active_tab_id(), Some(first));
        state.set_pinned(second, false);
        assert!(!state.browser.tab(second).unwrap().pinned);

        state.cycle_tab(1);
        assert_eq!(state.browser.active_tab_id(), Some(second));
        state.close_tab(second);
        assert_eq!(state.browser.tabs.len(), 1);
        assert_eq!(state.browser.active_tab_id(), Some(first));

        state.navigate_active("https://example.com/");
        assert!(state.can_bookmark());
        assert!(!state.bookmarked_active());
        state.toggle_bookmark_active();
        assert!(state.bookmarked_active());
        state.toggle_bookmark_active();
        assert!(!state.bookmarked_active());
    }

    #[test]
    fn navigation_creates_views_and_maps_engine_events() {
        let (mut state, commands, events) = fake_state();
        state.viewport = ViewportSize::new(900, 600, 2.0);
        state.navigate_active("example.com");
        let tab_id = state.browser.active_tab_id().unwrap();
        assert!(state.browser.tab(tab_id).unwrap().is_loading());

        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        match &sent[0] {
            EngineCommand::CreateView {
                request_id,
                options,
            } => {
                assert_eq!(*request_id, RequestId::new(1));
                assert_eq!(options.url, "https://example.com");
                assert_eq!(options.viewport, ViewportSize::new(900, 600, 2.0));
                assert!(!options.private);
                assert!(options.opener.is_none());
            }
            other => panic!("expected CreateView, got {other:?}"),
        }

        queue(
            &events,
            EngineEvent::Reply {
                request_id: RequestId::new(1),
                reply: Ok(EngineReply::ViewCreated {
                    view_id: ViewId::new(7),
                }),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(
            state.browser.tab(tab_id).unwrap().view,
            Some(ViewId::new(7))
        );
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        match &sent[0] {
            EngineCommand::Resize {
                request_id,
                view_id,
                viewport,
            } => {
                assert_eq!(*request_id, RequestId::new(2));
                assert_eq!(*view_id, ViewId::new(7));
                assert_eq!(*viewport, ViewportSize::new(900, 600, 2.0));
            }
            other => panic!("expected Resize, got {other:?}"),
        }

        queue(
            &events,
            EngineEvent::LoadStarted {
                view_id: ViewId::new(7),
                url: "https://example.com".to_string(),
            },
        );
        queue(
            &events,
            EngineEvent::TitleChanged {
                view_id: ViewId::new(7),
                title: "Example Domain".to_string(),
            },
        );
        queue(
            &events,
            EngineEvent::LoadProgress {
                view_id: ViewId::new(7),
                progress: 0.5,
            },
        );
        queue(
            &events,
            EngineEvent::HistoryChanged {
                view_id: ViewId::new(7),
                can_go_back: false,
                can_go_forward: true,
            },
        );
        queue(
            &events,
            EngineEvent::LoadFinished {
                view_id: ViewId::new(7),
                url: "https://example.com".to_string(),
            },
        );
        assert!(state.drain_engine());
        let tab = state.browser.tab(tab_id).unwrap();
        assert_eq!(tab.url, "https://example.com");
        assert_eq!(tab.title, "Example Domain");
        assert_eq!(tab.navigation.load, LoadState::Loaded);
        assert!(!tab.navigation.can_go_back);
        assert!(tab.navigation.can_go_forward);
        assert_eq!(state.address_edit.text, "example.com");

        queue(
            &events,
            EngineEvent::FrameReady {
                view_id: ViewId::new(7),
                frame_id: FrameId::new(3),
                frame: FrameData::Cpu(CpuFrame {
                    width: 1,
                    height: 1,
                    stride: 4,
                    format: PixelFormat::Bgra8888Premultiplied,
                    pixels: vec![0, 0, 0, 255],
                }),
            },
        );
        assert!(state.drain_engine());
        assert!(state.active_surface().is_some());
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        match &sent[0] {
            EngineCommand::ReleaseFrame {
                view_id, frame_id, ..
            } => {
                assert_eq!(*view_id, ViewId::new(7));
                assert_eq!(*frame_id, FrameId::new(3));
            }
            other => panic!("expected ReleaseFrame, got {other:?}"),
        }

        state.navigate_active("https://github.com/");
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        match &sent[0] {
            EngineCommand::Navigate {
                request_id,
                view_id,
                url,
            } => {
                assert!(*request_id > RequestId::new(2));
                assert_eq!(*view_id, ViewId::new(7));
                assert_eq!(url, "https://github.com/");
            }
            other => panic!("expected Navigate, got {other:?}"),
        }
        assert_eq!(state.browser.tab(tab_id).unwrap().title, "github.com");
    }

    #[test]
    fn history_reload_and_stop_commands_map_to_engine() {
        let (mut state, commands, events) = fake_state();
        let tab_id = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab_id, Some(ViewId::new(4)));
        state.browser.set_history_flags(tab_id, false, false);
        state.go_back();
        state.go_forward();
        assert!(take_commands(&commands).is_empty());

        state.browser.set_history_flags(tab_id, true, true);
        state.go_back();
        state.go_forward();
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 2);
        assert!(matches!(
            &sent[0],
            EngineCommand::GoBack { request_id, view_id }
                if *request_id == RequestId::new(1) && *view_id == ViewId::new(4)
        ));
        assert!(matches!(
            &sent[1],
            EngineCommand::GoForward { request_id, view_id }
                if *request_id == RequestId::new(2) && *view_id == ViewId::new(4)
        ));

        state.reload_or_stop();
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        assert!(matches!(
            &sent[0],
            EngineCommand::Reload { request_id, view_id }
                if *request_id == RequestId::new(3) && *view_id == ViewId::new(4)
        ));
        assert!(state.active_is_loading());

        state.reload_or_stop();
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        assert!(matches!(
            &sent[0],
            EngineCommand::Stop { request_id, view_id }
                if *request_id == RequestId::new(4) && *view_id == ViewId::new(4)
        ));

        queue(
            &events,
            EngineEvent::Reply {
                request_id: RequestId::new(4),
                reply: Ok(EngineReply::Empty),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(
            state.browser.tab(tab_id).unwrap().navigation.load,
            LoadState::Loaded
        );
    }

    #[test]
    fn engine_errors_failures_crashes_and_closed_tabs_are_handled() {
        let (mut state, commands, events) = fake_state();
        let first = state.browser.active_tab_id().unwrap();
        state.navigate_active("https://broken.example/");
        let sent = take_commands(&commands);
        let create_request = match &sent[0] {
            EngineCommand::CreateView { request_id, .. } => *request_id,
            other => panic!("expected CreateView, got {other:?}"),
        };
        queue(
            &events,
            EngineEvent::Reply {
                request_id: create_request,
                reply: Err(EngineError::Backend("boom".to_string())),
            },
        );
        assert!(state.drain_engine());
        match &state.browser.tab(first).unwrap().navigation.load {
            LoadState::Failed { message } => assert!(message.contains("boom")),
            other => panic!("expected Failed, got {other:?}"),
        }

        // A late ViewCreated for a tab that closed meanwhile closes the orphan view.
        let second = state.browser.active_tab_id().unwrap();
        state.close_tab(second);
        let _ = take_commands(&commands);
        state.close_tab(first);
        let _ = take_commands(&commands);
        let fresh = state.browser.active_tab_id().unwrap();
        state.navigate_active("https://example.com/");
        let sent = take_commands(&commands);
        let pending_request = match &sent[0] {
            EngineCommand::CreateView { request_id, .. } => *request_id,
            other => panic!("expected CreateView, got {other:?}"),
        };
        state.close_tab(fresh);
        assert_eq!(state.browser.tabs.len(), 1);
        let _ = take_commands(&commands);
        queue(
            &events,
            EngineEvent::Reply {
                request_id: pending_request,
                reply: Ok(EngineReply::ViewCreated {
                    view_id: ViewId::new(9),
                }),
            },
        );
        assert!(!state.drain_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::CloseView { view_id, .. }] if *view_id == ViewId::new(9)
        ));
        assert!(state.browser.tabs.iter().all(|tab| tab.view.is_none()));

        queue(
            &events,
            EngineEvent::Reply {
                request_id: RequestId::new(9_999),
                reply: Ok(EngineReply::Empty),
            },
        );
        assert!(!state.drain_engine());

        // Error, crash, view close and popup events map to the active view's tab.
        let active = state.browser.active_tab_id().unwrap();
        state.browser.set_view(active, Some(ViewId::new(3)));
        queue(
            &events,
            EngineEvent::LoadFailed {
                view_id: ViewId::new(3),
                url: "https://down.example/".to_string(),
                message: "offline".to_string(),
            },
        );
        assert!(state.drain_engine());
        let tab = state.browser.tab(active).unwrap();
        assert_eq!(tab.url, "https://down.example/");
        assert_eq!(tab.title, "down.example");
        assert!(matches!(
            &tab.navigation.load,
            LoadState::Failed { message } if message == "offline"
        ));

        queue(
            &events,
            EngineEvent::Crashed {
                view_id: ViewId::new(3),
                reason: "renderer gone".to_string(),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(
            state.browser.tab(active).unwrap().navigation.load,
            LoadState::Crashed {
                message: "renderer gone".to_string()
            }
        );

        queue(
            &events,
            EngineEvent::PopupRequested {
                popup_id: RequestId::new(12),
                opener: Some(ViewId::new(3)),
                url: "https://example.com/popup".to_string(),
            },
        );
        assert!(!state.drain_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::AnswerPopup { popup_id, accept: false, .. }]
                if *popup_id == RequestId::new(12)
        ));

        queue(
            &events,
            EngineEvent::ViewClosed {
                view_id: ViewId::new(3),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.browser.tab(active).unwrap().view, None);

        queue(
            &events,
            EngineEvent::LoadStarted {
                view_id: ViewId::new(404),
                url: "https://ignored.example/".to_string(),
            },
        );
        assert!(!state.drain_engine());
    }

    #[test]
    fn close_tab_sends_close_view_and_viewport_changes_send_resize() {
        let (mut state, commands, _events) = fake_state();
        let tab_id = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab_id, Some(ViewId::new(6)));
        state.close_tab(tab_id);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::CloseView { view_id, .. }] if *view_id == ViewId::new(6)
        ));
        assert_eq!(state.browser.tabs.len(), 1);
        assert!(state.browser.active_tab().unwrap().is_new_tab());

        let active = state.browser.active_tab_id().unwrap();
        state.browser.set_view(active, Some(ViewId::new(8)));
        state.update_viewport([12.0, 48.0, 800.4, 600.6], 2.0);
        assert_eq!(state.viewport, ViewportSize::new(800, 601, 2.0));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::Resize { view_id, viewport, .. }]
                if *view_id == ViewId::new(8) && *viewport == ViewportSize::new(800, 601, 2.0)
        ));
        state.update_viewport([12.0, 48.0, 800.4, 600.6], 2.0);
        assert!(take_commands(&commands).is_empty());
    }

    #[test]
    fn config_failures_keep_last_good_settings_and_recover() {
        let file = TempConfig::new("[layout]\nsidebar_width = 250\n");
        let (engine, _commands, _events) = FakeEngine::new();
        let store = ConfigStore::new(&file.path);
        let mut state = State::new(Box::new(engine), store);
        assert_eq!(state.config.layout.sidebar_width, 250);
        assert!(state.config_error.is_none());
        state.sidebar_width_override = Some(320.0);

        file.write("[layout]\nsidebar_width = 10\n");
        let result = state.config_store.reload();
        match &result {
            ReloadResult::Failed(error) => assert_eq!(error.line, Some(2)),
            other => panic!("expected parse failure, got {other:?}"),
        }
        assert!(state.apply_config_reload(result));
        assert_eq!(state.config.layout.sidebar_width, 250);
        let error = state.config_error.clone().expect("config error");
        assert_eq!(error.line, Some(2));
        assert!(!state.apply_config_reload(ReloadResult::Failed(error)));
        assert!(!state.apply_config_reload(ReloadResult::Unchanged));
        assert_eq!(state.config.layout.sidebar_width, 250);

        file.write(
            "[layout]\nsidebar_width = 300\ncollapsed = true\nframeless = true\n[appearance]\ntheme = \"wavestorm\"\n",
        );
        let result = state.config_store.reload();
        assert_eq!(result, ReloadResult::Reloaded);
        assert!(state.apply_config_reload(result));
        assert_eq!(state.config.layout.sidebar_width, 300);
        assert!(state.config.layout.collapsed);
        assert!(state.config.layout.frameless);
        assert_eq!(state.config.appearance.theme, "wavestorm");
        assert!(state.config_error.is_none());
        assert_eq!(state.sidebar_width_override, None);
        assert_eq!(state.effective_sidebar_width(), SIDEBAR_COLLAPSED);
        assert!(!state.frameless_revealed);
        assert_eq!(desired_color_scheme(&state.config), ColorScheme::Dark);

        let bad_initial = TempConfig::new("[layout]\nsidebar_width = 5\n");
        let (engine, _, _) = FakeEngine::new();
        let store = ConfigStore::new(&bad_initial.path);
        let state = State::new(Box::new(engine), store);
        assert_eq!(
            state.config.layout.sidebar_width,
            Config::default().layout.sidebar_width
        );
        assert_eq!(
            state.config_error.as_ref().and_then(|error| error.line),
            Some(2)
        );
    }

    #[test]
    fn color_scheme_tracks_theme_and_mode() {
        let mut config = Config::default();
        assert_eq!(desired_color_scheme(&config), ColorScheme::System);
        config.appearance.mode = AppearanceMode::Light;
        assert_eq!(desired_color_scheme(&config), ColorScheme::Light);
        config.appearance.mode = AppearanceMode::Dark;
        assert_eq!(desired_color_scheme(&config), ColorScheme::Dark);
        config.appearance.mode = AppearanceMode::System;
        config.appearance.theme = "wavestorm".to_string();
        assert_eq!(desired_color_scheme(&config), ColorScheme::Dark);
        assert_eq!(
            color_scheme_for(AppearanceMode::System),
            ColorScheme::System
        );
    }
}
