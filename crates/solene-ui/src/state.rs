//! Browser UI state, engine event mapping, navigation helpers and snapshot scenes.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use rune::native_surface::{ByteFrame, ColorInfo, Format, PlaneRecycler};
use rune::{
    ColorScheme, Cursor, Drag, Ime, Key, KeyEvent, NativeSurface, Phase, PhysicalKeyCode,
    PointerEvent, TextEdit, Tx, Waker, WheelEvent,
};
use solene_core::{
    AddressShows, AppearanceMode, BrowserState, Config, ConfigError, ConfigStore, LoadState,
    ReloadResult, RequestId, SidebarSide, TabId, TabState, ViewId,
};
use solene_engine::{
    BufferRecycler, CpuFrame, CreateViewOptions, Engine, EngineCommand, EngineError, EngineEvent,
    EngineReply, FrameData, KeyEventType, KeyInput, MouseButton, MouseButtons, MouseEventType,
    MouseInput, PixelFormat, ScrollGesturePhase, TextInputEvent, ViewportSize,
};

use crate::input_map;
use crate::theme::{ThemeTokens, resolve_theme};

pub(crate) const DEFAULT_WINDOW_WIDTH: f32 = 1280.0;
pub(crate) const DEFAULT_WINDOW_HEIGHT: f32 = 800.0;
pub(crate) const TOOLBAR_HEIGHT: f32 = 40.0;
pub(crate) const SIDEBAR_MIN: f32 = 160.0;
pub(crate) const SIDEBAR_MAX: f32 = 360.0;
pub(crate) const SIDEBAR_DEFAULT: f32 = 200.0;
pub(crate) const SIDEBAR_COLLAPSED: f32 = 44.0;
const FRAMELESS_HIDE_DELAY: f64 = 0.6;
const CONFIG_POLL_INTERVAL: f64 = 0.5;
const DRAIN_BATCH_LIMIT: usize = 512;
const DRAIN_EVENT_BUDGET: usize = 1024;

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

#[derive(Debug, Clone, Copy)]
struct PendingCreate {
    request_id: RequestId,
    viewport: ViewportSize,
}

struct EnginePlaneRecycler(BufferRecycler);

impl PlaneRecycler for EnginePlaneRecycler {
    fn recycle(&self, planes: [Vec<u8>; 2]) {
        let [plane0, _plane1] = planes;
        if plane0.capacity() > 0 {
            (self.0)(plane0);
        }
    }
}

fn initial_viewport_for_config(config: &Config) -> ViewportSize {
    let chrome_visible = !config.layout.frameless;
    let sidebar_w = if !chrome_visible {
        0.0
    } else if config.layout.collapsed {
        SIDEBAR_COLLAPSED
    } else {
        clamp_sidebar_width(config.layout.sidebar_width as f32)
    };
    let toolbar_h = if chrome_visible { TOOLBAR_HEIGHT } else { 0.0 };
    let card_inset = if config.layout.page_card { 2.0 } else { 0.0 };
    let width = (DEFAULT_WINDOW_WIDTH - sidebar_w - card_inset)
        .max(1.0)
        .round() as u32;
    let height = (DEFAULT_WINDOW_HEIGHT - toolbar_h - card_inset)
        .max(1.0)
        .round() as u32;
    ViewportSize::new(width, height, 1.0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AddressSig {
    tab: Option<TabId>,
    url: String,
    title: String,
    new_tab: bool,
    shows: AddressShows,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct PageImeState {
    enabled: bool,
    caret_rect: Option<(f32, f32, f32, f32)>,
}

#[derive(Debug, Clone)]
struct HeldPageKey {
    view_id: ViewId,
    key: Key,
    physical: Option<PhysicalKeyCode>,
    input: KeyInput,
}

/// Convert engine CPU pixels into the single BGRA buffer Rune's NativeSurface
/// accepts, keeping the source row stride for padded frames.
fn cpu_frame_to_byte_frame(cpu: CpuFrame) -> (ByteFrame, u32) {
    let CpuFrame {
        width,
        height,
        stride,
        format,
        mut pixels,
    } = cpu;
    let format = match format {
        PixelFormat::Bgra8888Premultiplied => Format::Bgra,
        PixelFormat::Bgrx8888 => Format::Bgrx,
        PixelFormat::Rgbx8888 => Format::Rgbx,
        PixelFormat::Rgba8888Premultiplied => {
            // Rune's CPU NativeSurface has no RGBA8888 format; swizzle each
            // row from RGBA to BGRA, respecting any row padding in `stride`.
            let row_bytes = width as usize * 4;
            let stride = stride as usize;
            for row in 0..height as usize {
                let start = row.saturating_mul(stride);
                let Some(row_pixels) = pixels.get_mut(start..start.saturating_add(row_bytes))
                else {
                    break;
                };
                for pixel in row_pixels.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            Format::Bgra
        }
    };
    (
        ByteFrame::new(
            width,
            height,
            format,
            ColorInfo::default(),
            [pixels, Vec::new()],
        ),
        stride,
    )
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
    pending_creates: HashMap<TabId, PendingCreate>,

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
    pub pending_focus: Option<String>,
    pub focused_key: Option<String>,
    page_focused: bool,
    window_focused: bool,
    window_visible: bool,
    page_pointer: (f32, f32),
    page_pointer_view: Option<ViewId>,
    page_pointer_cancelled: bool,
    page_buttons: MouseButtons,
    held_page_keys: Vec<HeldPageKey>,
    wheel_gesture_active: bool,
    last_address_sig: Option<AddressSig>,
    next_config_check: f64,
    applied_appearance: (AppearanceMode, bool),
    pub viewport: ViewportSize,
    pub extensions: Vec<&'static str>,
    #[allow(dead_code)]
    pub(crate) basics: crate::basics::BasicsState,
    surfaces: HashMap<ViewId, NativeSurface>,
    buffer_recycler: Option<BufferRecycler>,
    plane_recycler: Option<Arc<dyn PlaneRecycler>>,
    render_waker: Option<Waker>,
    view_visible: HashMap<ViewId, bool>,
    view_focus: HashMap<ViewId, bool>,
    view_viewports: HashMap<ViewId, ViewportSize>,
    view_cursors: HashMap<ViewId, Cursor>,
    view_ime: HashMap<ViewId, PageImeState>,
    clipboard_primed: bool,
    shutdown_requested: bool,
    engine_drain_pending: bool,
}

impl State {
    pub(crate) fn new(engine: Box<dyn Engine>, config_store: ConfigStore) -> Self {
        let config = config_store.config().clone();
        let config_error = config_store.last_error().cloned();
        let applied_appearance = (
            config.appearance.mode,
            config.appearance.theme.eq_ignore_ascii_case("wavestorm"),
        );
        let initial_viewport = initial_viewport_for_config(&config);
        let buffer_recycler = engine.cpu_buffer_recycler();
        let plane_recycler: Option<Arc<dyn PlaneRecycler>> = buffer_recycler
            .as_ref()
            .map(|recycler| Arc::new(EnginePlaneRecycler(Arc::clone(recycler))) as _);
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
            pending_creates: HashMap::new(),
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
            page_focused: false,
            window_focused: true,
            window_visible: true,
            page_pointer: (0.0, 0.0),
            page_pointer_view: None,
            page_pointer_cancelled: false,
            page_buttons: MouseButtons::default(),
            held_page_keys: Vec::new(),
            wheel_gesture_active: false,
            last_address_sig: None,
            next_config_check: 0.0,
            viewport: initial_viewport,
            extensions: Vec::new(),
            basics: crate::basics::BasicsState::default(),
            surfaces: HashMap::new(),
            buffer_recycler,
            plane_recycler,
            render_waker: None,
            view_visible: HashMap::new(),
            view_focus: HashMap::new(),
            view_viewports: HashMap::new(),
            view_cursors: HashMap::new(),
            view_ime: HashMap::new(),
            clipboard_primed: false,
            shutdown_requested: false,
            engine_drain_pending: false,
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

    #[cfg(test)]
    pub(crate) fn page_focused(&self) -> bool {
        self.page_focused
    }

    pub(crate) fn page_cursor(&self) -> Cursor {
        self.active_view()
            .and_then(|view_id| self.view_cursors.get(&view_id))
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn page_ime_cursor(&self) -> Option<[f32; 4]> {
        if !self.page_focused || !self.window_visible || !self.window_focused {
            return None;
        }
        let view_id = self.active_page_view()?;
        let ime = self.view_ime.get(&view_id)?;
        if !ime.enabled {
            return None;
        }
        Some(
            ime.caret_rect
                .map(|(x, y, w, h)| [x, y, w.max(1.0), h.max(1.0)])
                .unwrap_or([0.0, 0.0, 1.0, 18.0]),
        )
    }

    fn active_view(&self) -> Option<ViewId> {
        self.browser.active_tab().and_then(|tab| tab.view)
    }

    /// The view that should receive page input: the active tab's view while a
    /// real page surface is displayed (Loading or Loaded) and the window is visible.
    pub(crate) fn active_page_view(&self) -> Option<ViewId> {
        if !self.window_visible {
            return None;
        }
        let tab = self.browser.active_tab()?;
        let view_id = tab.view?;
        matches!(
            tab.navigation.load,
            LoadState::Loading { .. } | LoadState::Loaded
        )
        .then_some(view_id)
    }

    pub(crate) fn page_can_receive_clipboard_action(&self, view_id: ViewId) -> bool {
        self.window_visible
            && self.window_focused
            && self.page_focused
            && self.active_page_view() == Some(view_id)
    }

    fn view_is_visible(&self, view_id: ViewId) -> bool {
        self.window_visible && self.active_view() == Some(view_id)
    }

    fn views_in_tabs(&self) -> Vec<ViewId> {
        let mut views = Vec::new();
        for tab in &self.browser.tabs {
            if let Some(view_id) = tab.view
                && !views.contains(&view_id)
            {
                views.push(view_id);
            }
        }
        views
    }

    fn send_set_visible(&mut self, view_id: ViewId, visible: bool) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::SetVisible {
            request_id,
            view_id,
            visible,
        });
    }

    fn send_set_focus(&mut self, view_id: ViewId, focused: bool) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::SetFocus {
            request_id,
            view_id,
            focused,
        });
    }

    /// Reconcile per-view visibility, keyboard focus and resize state with the
    /// current tabs, window visibility/focus and page focus.
    pub(crate) fn sync_view_state(&mut self) {
        let views = self.views_in_tabs();
        let current: BTreeSet<ViewId> = views.iter().copied().collect();
        let active_view = self.active_view();
        self.view_visible
            .retain(|view_id, _| current.contains(view_id));
        self.view_focus
            .retain(|view_id, _| current.contains(view_id));
        self.view_viewports
            .retain(|view_id, _| current.contains(view_id));
        self.view_cursors
            .retain(|view_id, _| current.contains(view_id));
        self.view_ime.retain(|view_id, _| current.contains(view_id));

        for view_id in views {
            let want_visible = self.window_visible && active_view == Some(view_id);
            let previous_visible = self.view_visible.get(&view_id).copied();
            let visibility_changed = previous_visible != Some(want_visible);
            if visibility_changed {
                self.send_set_visible(view_id, want_visible);
                self.view_visible.insert(view_id, want_visible);
            }

            let want_focus = want_visible
                && self.window_focused
                && self.page_focused
                && active_view == Some(view_id);
            let had_focus = self.view_focus.get(&view_id).copied().unwrap_or(false);
            if had_focus != want_focus {
                self.send_set_focus(view_id, want_focus);
            }
            self.view_focus.insert(view_id, want_focus);

            let viewport_changed = self.view_viewports.get(&view_id) != Some(&self.viewport);
            if want_visible && (viewport_changed || previous_visible == Some(false)) {
                self.push_resize_to_view(view_id, self.viewport);
            }
        }
    }

    fn push_resize_to_view(&mut self, view_id: ViewId, viewport: ViewportSize) {
        let request_id = self.next_request();
        self.view_viewports.insert(view_id, viewport);
        self.send_untracked(EngineCommand::Resize {
            request_id,
            view_id,
            viewport,
        });
    }

    fn set_page_focused(&mut self, focused: bool) -> bool {
        if self.page_focused == focused {
            return false;
        }
        self.page_focused = focused;
        if !focused {
            self.release_page_input();
        }
        self.sync_view_state();
        true
    }

    fn release_page_input(&mut self) {
        let held = std::mem::take(&mut self.held_page_keys);
        for key in held {
            let request_id = self.next_request();
            self.send_untracked(EngineCommand::KeyInput {
                request_id,
                view_id: key.view_id,
                event: KeyInput {
                    event_type: KeyEventType::Up,
                    repeat: false,
                    should_insert_text: false,
                    ..key.input
                },
            });
        }
        if self.page_buttons.bits() != 0 {
            self.page_pointer_cancelled = true;
            if let Some(view_id) = self.page_pointer_view.or_else(|| self.active_page_view()) {
                let request_id = self.next_request();
                let (x, y) = self.page_pointer;
                self.send_untracked(EngineCommand::MouseInput {
                    request_id,
                    view_id,
                    event: MouseInput {
                        event_type: MouseEventType::Cancel,
                        x,
                        y,
                        button: MouseButton::None,
                        buttons: MouseButtons::default(),
                        modifiers: Default::default(),
                        click_count: 0,
                        wheel_delta_x: 0.0,
                        wheel_delta_y: 0.0,
                        wheel_precision: solene_engine::WheelPrecision::Discrete,
                        scroll_phase: ScrollGesturePhase::None,
                        pointer_type: solene_engine::PointerType::Mouse,
                    },
                });
            }
            self.page_buttons = MouseButtons::default();
        }
        self.page_pointer_view = None;
        self.wheel_gesture_active = false;
    }

    pub(crate) fn on_window_focus(&mut self, focused: bool) {
        if self.window_focused == focused {
            return;
        }
        self.window_focused = focused;
        if !focused {
            self.release_page_input();
            self.page_buttons = MouseButtons::default();
            self.held_page_keys.clear();
        }
        self.sync_view_state();
    }

    pub(crate) fn on_window_visibility(&mut self, visible: bool) {
        if self.window_visible == visible {
            return;
        }
        if !visible {
            self.release_page_input();
            self.page_buttons = MouseButtons::default();
            self.held_page_keys.clear();
            self.wheel_gesture_active = false;
        }
        self.window_visible = visible;
        self.sync_view_state();
    }

    pub(crate) fn on_page_focus_change(&mut self, focused: bool) -> bool {
        self.set_page_focused(focused)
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

    pub(crate) fn next_request(&mut self) -> RequestId {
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
            if kind == PendingKind::CreateView
                && self
                    .pending_creates
                    .get(&tab)
                    .is_some_and(|pending| pending.request_id == request_id)
            {
                self.pending_creates.remove(&tab);
                self.command_failed(tab, kind, error);
            } else if kind != PendingKind::CreateView {
                self.command_failed(tab, kind, error);
            }
        }
    }

    pub(crate) fn send_untracked(&mut self, command: EngineCommand) {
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
            } => self.on_load_failed(view_id, url, message),
            EngineEvent::Crashed { view_id, reason } => {
                let pruned = self.prune_view_dialogs(view_id);
                self.view_ime.remove(&view_id);
                self.view_cursors.remove(&view_id);
                pruned | self.on_crashed(view_id, reason)
            }
            EngineEvent::ViewClosed { view_id } => {
                let pruned = self.prune_view_dialogs(view_id);
                let had_pointer = self.page_pointer_view == Some(view_id);
                if self.page_pointer_view == Some(view_id) {
                    if self.page_buttons.bits() != 0 {
                        self.page_pointer_cancelled = true;
                    }
                    self.page_buttons = MouseButtons::default();
                    self.page_pointer_view = None;
                }
                self.surfaces.remove(&view_id);
                self.view_visible.remove(&view_id);
                self.view_focus.remove(&view_id);
                self.view_viewports.remove(&view_id);
                self.view_cursors.remove(&view_id);
                self.view_ime.remove(&view_id);
                self.held_page_keys.retain(|key| key.view_id != view_id);
                let changed = if let Some(tab_id) = self.tab_for_view(view_id) {
                    let changed = self.browser.set_view(tab_id, None);
                    self.sync_view_state();
                    changed
                } else {
                    false
                };
                pruned | had_pointer | changed
            }
            EngineEvent::FrameReady {
                view_id,
                frame_id,
                frame,
            } => self.handle_frame_ready(view_id, frame_id, frame, false),
            EngineEvent::PopupRequested {
                popup_id,
                opener,
                url,
                activate,
                is_popup,
            } => self.on_popup_requested(popup_id, opener, url, activate, is_popup),
            EngineEvent::CursorChanged { view_id, cursor } => {
                let mapped = input_map::cursor_from_engine(cursor);
                let changed = self.active_view().is_some_and(|active| active == view_id)
                    && self.view_cursors.get(&view_id) != Some(&mapped);
                self.view_cursors.insert(view_id, mapped);
                changed
            }
            EngineEvent::InputMethodStateChanged { view_id, state } => {
                let next = PageImeState {
                    enabled: state.enabled,
                    caret_rect: state.caret_rect,
                };
                let active = self.active_view() == Some(view_id);
                let changed = active && self.view_ime.get(&view_id) != Some(&next);
                self.view_ime.insert(view_id, next);
                changed
            }
            EngineEvent::ClipboardChanged { view_id, text } => {
                self.on_clipboard_changed(view_id, text)
            }
            EngineEvent::DialogRequested {
                dialog_id,
                view_id,
                kind,
                message,
                default_text,
            } => self.on_dialog_requested(dialog_id, view_id, kind, message, default_text),
            EngineEvent::ShutdownRequested => {
                self.shutdown_requested = true;
                true
            }
        }
    }

    fn handle_reply(
        &mut self,
        request_id: RequestId,
        reply: Result<EngineReply, EngineError>,
    ) -> bool {
        let Some(pending) = self.pending.remove(&request_id) else {
            return self.handle_basics_reply(request_id, reply).unwrap_or(false);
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
                let created_viewport = if pending.kind == PendingKind::CreateView {
                    let entry = self.pending_creates.get(&pending.tab).copied();
                    let current = entry.is_some_and(|create| create.request_id == request_id);
                    if current {
                        self.pending_creates.remove(&pending.tab);
                    }
                    if !tab_exists || !current {
                        // The tab closed or a newer CreateView superseded this one.
                        // Close the orphan view and drop the late answer.
                        let close_request = self.next_request();
                        self.send_untracked(EngineCommand::CloseView {
                            request_id: close_request,
                            view_id,
                        });
                        return false;
                    }
                    entry.map(|create| create.viewport)
                } else {
                    None
                };
                if !tab_exists {
                    let close_request = self.next_request();
                    self.send_untracked(EngineCommand::CloseView {
                        request_id: close_request,
                        view_id,
                    });
                    return false;
                }
                let previous = self.browser.tab(pending.tab).and_then(|tab| tab.view);
                if let Some(previous) = previous
                    && previous != view_id
                {
                    let close_request = self.next_request();
                    self.send_untracked(EngineCommand::CloseView {
                        request_id: close_request,
                        view_id: previous,
                    });
                }
                let changed = self.browser.set_view(pending.tab, Some(view_id));
                if let Some(viewport) = created_viewport {
                    self.view_viewports.insert(view_id, viewport);
                }
                self.sync_view_state();
                changed
            }
            Err(error) => {
                if pending.kind == PendingKind::CreateView
                    && self
                        .pending_creates
                        .get(&pending.tab)
                        .is_none_or(|create| create.request_id != request_id)
                {
                    return false;
                }
                if pending.kind == PendingKind::CreateView {
                    self.pending_creates.remove(&pending.tab);
                }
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

    fn recycle_cpu_buffer(&self, pixels: Vec<u8>) {
        if let Some(recycler) = &self.buffer_recycler
            && pixels.capacity() > 0
        {
            recycler(pixels);
        }
    }

    fn handle_frame_ready(
        &mut self,
        view_id: ViewId,
        frame_id: solene_core::FrameId,
        frame: FrameData,
        superseded: bool,
    ) -> bool {
        let known_tab = self.tab_for_view(view_id).is_some();
        let mut changed = false;
        if let FrameData::Cpu(cpu) = frame {
            if !superseded && known_tab && self.view_is_visible(view_id) {
                let packed = cpu.width.saturating_mul(4) == cpu.stride;
                let (byte_frame, stride) = cpu_frame_to_byte_frame(cpu);
                let recycler = self.plane_recycler.clone();
                let surface = self.surface_for_view(view_id);
                let result = match (packed, recycler) {
                    (true, Some(recycler)) => {
                        surface.push_bytes_with_recycler(byte_frame, frame_id.get(), recycler)
                    }
                    (true, None) => surface.push_bytes(byte_frame, frame_id.get()),
                    (false, Some(recycler)) => surface.push_strided_bytes_with_recycler(
                        byte_frame.with_stride_bytes(stride as usize),
                        frame_id.get(),
                        recycler,
                    ),
                    (false, None) => surface.push_strided_bytes(
                        byte_frame.with_stride_bytes(stride as usize),
                        frame_id.get(),
                    ),
                };
                changed = result.is_ok();
                if let Err(error) = result {
                    eprintln!("solene: failed to present page frame: {error}");
                }
            } else {
                // Hidden, orphan or superseded frame: skip swizzling/upload and
                // return the pixel buffer to the engine pool right away.
                self.recycle_cpu_buffer(cpu.pixels);
            }
        }
        // Every frame (including hidden, orphan or coalesced ones) needs
        // exactly one release acknowledgement.
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ReleaseFrame {
            request_id,
            view_id,
            frame_id,
        });
        changed
    }

    pub(crate) fn drain_engine(&mut self) -> bool {
        let mut changed = false;
        let mut budget = DRAIN_EVENT_BUDGET;
        self.engine_drain_pending = false;
        while budget > 0 {
            let batch = self.engine.drain_events(DRAIN_BATCH_LIMIT.min(budget));
            let batch_len = batch.len();
            if batch.is_empty() {
                break;
            }
            budget -= batch_len;
            // Coalesce multiple pending frames for the same view within a batch:
            // superseded frames are still released once and recycled immediately,
            // while only the latest frame per view is swizzled and pushed to Rune.
            let mut seen_later_frame: HashSet<ViewId> = HashSet::new();
            let mut superseded = vec![false; batch.len()];
            for (index, event) in batch.iter().enumerate().rev() {
                match event {
                    EngineEvent::FrameReady { view_id, .. } => {
                        if !seen_later_frame.insert(*view_id) {
                            superseded[index] = true;
                        }
                    }
                    EngineEvent::ViewClosed { view_id } | EngineEvent::Crashed { view_id, .. } => {
                        seen_later_frame.remove(view_id);
                    }
                    _ => {}
                }
            }
            for (index, event) in batch.into_iter().enumerate() {
                changed |= match event {
                    EngineEvent::FrameReady {
                        view_id,
                        frame_id,
                        frame,
                    } => self.handle_frame_ready(view_id, frame_id, frame, superseded[index]),
                    other => self.handle_engine_event(other),
                };
            }
            if batch_len < DRAIN_BATCH_LIMIT {
                break;
            }
            if budget == 0 {
                // Keep one poll bounded while ensuring remaining queued events
                // wake the UI again on the next frame.
                self.engine_drain_pending = true;
                break;
            }
        }
        changed
    }

    pub(crate) fn tab_for_view(&self, view_id: ViewId) -> Option<TabId> {
        self.browser
            .tabs
            .iter()
            .find(|tab| tab.view == Some(view_id))
            .map(|tab| tab.id)
    }

    pub(crate) fn push_resize_to_tab(&mut self, tab: TabId, view_id: ViewId) {
        let request_id = self.next_request();
        let viewport = self.viewport;
        self.view_viewports.insert(view_id, viewport);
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
        if !rect[2].is_finite() || !rect[3].is_finite() || rect[2] < 1.0 || rect[3] < 1.0 {
            return;
        }
        let width = rect[2].round().max(1.0) as u32;
        let height = rect[3].round().max(1.0) as u32;
        // Phase 2 supports 1x-2x content scale; clamp larger HiDPI factors
        // until the page viewport can carry them without blurring.
        let scale = if scale.is_finite() {
            scale.clamp(1.0, 2.0)
        } else {
            1.0
        };
        let viewport = ViewportSize::new(width, height, scale);
        if viewport == self.viewport {
            return;
        }
        self.viewport = viewport;
        // Resize only the active tab's view immediately so dragging the window
        // or sidebar does not relayout every background tab on every frame.
        // Hidden tabs catch up in `sync_view_state` when selected.
        if let Some(tab) = self.browser.active_tab()
            && let Some(view_id) = tab.view
        {
            self.push_resize_to_tab(tab.id, view_id);
        }
    }

    // ----- Tab and navigation actions ----------------------------------

    pub(crate) fn sync_address_after_tab_switch(&mut self) {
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
        self.release_page_input();
        let id = self.browser.new_tab("", "New Tab");
        self.browser.select_tab(id);
        self.menu = None;
        self.suggestions_open = false;
        self.sync_address_after_tab_switch();
        self.sync_view_state();
    }

    pub(crate) fn select_tab(&mut self, id: TabId) {
        if self.browser.active_tab_id() != Some(id) {
            self.release_page_input();
        }
        if self.browser.select_tab(id) {
            self.menu = None;
            self.suggestions_open = false;
            self.hovered_tab = None;
            self.sync_address_after_tab_switch();
            self.sync_view_state();
        }
    }

    pub(crate) fn close_tab(&mut self, id: TabId) {
        let view = self.browser.tab(id).and_then(|tab| tab.view);
        self.pending_creates.remove(&id);
        if self.browser.active_tab_id() == Some(id) {
            self.release_page_input();
        }
        if let Some(view_id) = view {
            self.prune_view_dialogs(view_id);
            if self.page_pointer_view == Some(view_id) {
                self.page_buttons = MouseButtons::default();
                self.page_pointer_view = None;
            }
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
            self.surfaces.remove(&view_id);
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
        tx.focus("page-surface", false);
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
        tx.focus("page-surface", false);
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

    // ----- Page pointer, keyboard and input method ---------------------

    fn send_mouse_to_page(&mut self, event: MouseInput) {
        let Some(view_id) = self.active_page_view() else {
            return;
        };
        self.send_mouse_to_view(view_id, event);
    }

    fn send_mouse_to_view(&mut self, view_id: ViewId, event: MouseInput) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::MouseInput {
            request_id,
            view_id,
            event,
        });
    }

    fn update_page_button(&mut self, button: MouseButton, down: bool) {
        match button {
            MouseButton::Primary => self.page_buttons.primary = down,
            MouseButton::Middle => self.page_buttons.middle = down,
            MouseButton::Secondary => self.page_buttons.secondary = down,
            MouseButton::Backward => self.page_buttons.backward = down,
            MouseButton::Forward => self.page_buttons.forward = down,
            MouseButton::None => {}
        }
        if self.page_buttons.bits() == 0 {
            self.page_pointer_view = None;
        }
    }

    fn page_mouse_event(
        event_type: MouseEventType,
        x: f32,
        y: f32,
        button: MouseButton,
        buttons: MouseButtons,
        modifiers: solene_engine::KeyModifiers,
        pointer_type: solene_engine::PointerType,
    ) -> MouseInput {
        MouseInput {
            event_type,
            x,
            y,
            button,
            buttons,
            modifiers,
            click_count: 0,
            wheel_delta_x: 0.0,
            wheel_delta_y: 0.0,
            wheel_precision: solene_engine::WheelPrecision::Discrete,
            scroll_phase: ScrollGesturePhase::None,
            pointer_type,
        }
    }

    pub(crate) fn on_page_pointer_move(&mut self, ev: PointerEvent, tx: &mut Tx) {
        self.page_pointer = (ev.x, ev.y);
        if self.page_buttons.bits() != 0 {
            // A held button sends Move through on_drag; avoid duplicate moves.
            return;
        }
        let event = Self::page_mouse_event(
            MouseEventType::Move,
            ev.x,
            ev.y,
            MouseButton::None,
            self.page_buttons,
            input_map::key_modifiers(tx.mods()),
            input_map::pointer_type(ev.pointer_kind()),
        );
        self.send_mouse_to_page(event);
    }

    pub(crate) fn on_page_hover_change(&mut self, inside: bool, tx: &mut Tx) {
        if inside {
            return;
        }
        if self.active_page_view().is_none() {
            return;
        }
        let (x, y) = self.page_pointer;
        let event = Self::page_mouse_event(
            MouseEventType::Leave,
            x,
            y,
            MouseButton::None,
            self.page_buttons,
            input_map::key_modifiers(tx.mods()),
            solene_engine::PointerType::Mouse,
        );
        self.send_mouse_to_page(event);
    }

    pub(crate) fn on_page_pointer_drag(&mut self, drag: &mut Drag, tx: &mut Tx) {
        let button = input_map::mouse_button(tx.button());
        if button == MouseButton::None {
            return;
        }
        let pointer_type = input_map::pointer_type(drag.pointer_kind());
        let (x, y) = (drag.x, drag.y);
        self.page_pointer = (x, y);
        match drag.phase {
            Phase::Down => {
                let view_id = self.active_page_view();
                self.page_pointer_cancelled = false;
                self.page_pointer_view = view_id;
                self.update_page_button(button, true);
                let modifiers = input_map::key_modifiers(drag.press_mods());
                let mut event = Self::page_mouse_event(
                    MouseEventType::Down,
                    x,
                    y,
                    button,
                    self.page_buttons,
                    modifiers,
                    pointer_type,
                );
                event.click_count = drag.clicks as i32;
                if let Some(view_id) = view_id {
                    self.send_mouse_to_view(view_id, event);
                }
            }
            Phase::Move => {
                if self.page_pointer_cancelled {
                    return;
                }
                let event = Self::page_mouse_event(
                    MouseEventType::Move,
                    x,
                    y,
                    MouseButton::None,
                    self.page_buttons,
                    input_map::key_modifiers(tx.mods()),
                    pointer_type,
                );
                if let Some(view_id) = self.page_pointer_view {
                    self.send_mouse_to_view(view_id, event);
                } else {
                    self.send_mouse_to_page(event);
                }
            }
            Phase::Up => {
                if self.page_pointer_cancelled {
                    // The gesture was already cancelled when the tab, window
                    // focus or visibility changed; do not deliver a stray Up
                    // or Move to whichever tab is active now.
                    self.page_pointer_cancelled = false;
                    self.page_buttons = MouseButtons::default();
                    self.page_pointer_view = None;
                    return;
                }
                let modifiers = input_map::key_modifiers(tx.mods());
                let press_view = self.page_pointer_view;
                if drag.cancelled() || drag.escaped() {
                    self.page_buttons = MouseButtons::default();
                    self.page_pointer_view = None;
                    let event = Self::page_mouse_event(
                        MouseEventType::Cancel,
                        x,
                        y,
                        MouseButton::None,
                        MouseButtons::default(),
                        modifiers,
                        pointer_type,
                    );
                    if let Some(view_id) = press_view {
                        self.send_mouse_to_view(view_id, event);
                    } else {
                        self.send_mouse_to_page(event);
                    }
                } else {
                    self.update_page_button(button, false);
                    let mut event = Self::page_mouse_event(
                        MouseEventType::Up,
                        x,
                        y,
                        button,
                        self.page_buttons,
                        modifiers,
                        pointer_type,
                    );
                    event.click_count = drag.clicks as i32;
                    if let Some(view_id) = press_view {
                        self.send_mouse_to_view(view_id, event);
                    } else {
                        self.send_mouse_to_page(event);
                    }
                }
            }
        }
    }

    pub(crate) fn on_page_wheel(&mut self, ev: WheelEvent, _tx: &mut Tx) -> bool {
        self.page_pointer = (ev.x, ev.y);
        if self.active_page_view().is_some() {
            let event =
                input_map::wheel_input(&ev, self.page_buttons, &mut self.wheel_gesture_active);
            self.send_mouse_to_page(event);
        }
        true
    }

    pub(crate) fn on_page_key_down(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if let Some(action) = action_for_key(self, ev) {
            let _ = run_action(self, &action, Some(ev), tx);
            return true;
        }
        let Some(view_id) = self.active_page_view() else {
            // On New Tab, error, crash or closed-view pages the page shell has
            // no engine view. Let Rune's focus navigation and default button
            // handling see keys such as Tab.
            return false;
        };
        if let Some(command) = input_map::clipboard_command(ev) {
            match command {
                'c' => self.request_page_copy(),
                'x' => self.request_page_cut(),
                'v' => self.request_page_paste(tx),
                _ => {}
            }
            return true;
        }
        if matches!(ev.key, Key::Dead(_)) {
            // Dead-key composition arrives through App::on_ime.
            return true;
        }
        let repeat = tx.key_repeat();
        let alt_graph = tx.key_modifier_state().alt_graph();
        let Some(input) = input_map::key_input(ev, true, repeat, tx.key_base(), alt_graph) else {
            return true;
        };
        if !repeat {
            self.held_page_keys.push(HeldPageKey {
                view_id,
                key: ev.key.clone(),
                physical: tx.physical_key(),
                input: input.clone(),
            });
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::KeyInput {
            request_id,
            view_id,
            event: input,
        });
        true
    }

    pub(crate) fn on_page_key_up(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let alt_graph = tx.key_modifier_state().alt_graph();
        let physical = tx.physical_key();
        let Some(up) = input_map::key_input(ev, false, false, tx.key_base(), alt_graph) else {
            return false;
        };
        let Some(pos) = self.held_page_keys.iter().rposition(|held| {
            held.key == ev.key
                || (physical.is_some() && held.physical == physical)
                || (held.input.key_code != 0
                    && held.input.key_code == up.key_code
                    && (held.input.code_point == up.code_point
                        || held.input.code_point == 0
                        || up.code_point == 0))
        }) else {
            return false;
        };
        let held = self.held_page_keys.remove(pos);
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::KeyInput {
            request_id,
            view_id: held.view_id,
            event: KeyInput {
                event_type: KeyEventType::Up,
                modifiers: up.modifiers,
                repeat: false,
                should_insert_text: false,
                ..held.input
            },
        });
        true
    }

    pub(crate) fn on_app_ime(&mut self, ime: &Ime, _tx: &mut Tx) -> bool {
        if !self.page_focused {
            return false;
        }
        let Some(view_id) = self.active_page_view() else {
            return false;
        };
        let event = match ime {
            // Ladybird treats an empty marked string as the end of the
            // composition (clearing the preedit), matching Rune's empty
            // Preedit. Commit replaces the marked text and ends composition.
            Ime::Preedit(text, _, _) => TextInputEvent::SetMarked(text.clone()),
            Ime::Commit(text) => TextInputEvent::Commit {
                text: text.clone(),
                replacement_start: 0,
                replacement_length: 0,
            },
            Ime::Select(_) | Ime::Enabled | Ime::Disabled => return true,
        };
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::TextInput {
            request_id,
            view_id,
            event,
        });
        true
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

    pub(crate) fn refresh_address_if_idle(&mut self) {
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
        let page_focused = self.focused_key.as_deref() == Some("page-surface");
        if self.set_page_focused(page_focused) {
            changed = true;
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
        let visible = tx.window_visible();
        if visible != self.window_visible {
            self.on_window_visibility(visible);
            changed = true;
        }
        self.sync_view_state();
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
    if !s.clipboard_primed {
        s.clipboard_primed = true;
        s.sync_clipboard_from_system(tx);
    }
    let mut changed = s.drain_engine();
    if std::mem::take(&mut s.engine_drain_pending) {
        // More engine events are queued; yield to input/rendering and poll again.
        tx.wake_after(Duration::ZERO);
        changed = true;
    }
    if std::mem::take(&mut s.shutdown_requested) {
        tx.quit();
        changed = true;
    }
    changed |= s.finish_poll(t, tx);
    s.flush_basics_side_effects(tx);
    changed
}

pub(crate) fn app_clipboard_change_hook(s: &mut State, tx: &mut Tx) {
    s.sync_clipboard_from_system(tx);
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
    if state.basics.current_dialog().is_some() {
        // A modal page dialog owns keyboard focus; do not run global tab/window
        // shortcuts that could prune the dialog behind its own handlers.
        return false;
    }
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

pub(crate) fn window_focus_hook(state: &mut State, focused: bool, _tx: &mut Tx) {
    state.on_window_focus(focused);
}

pub(crate) fn window_visibility_hook(state: &mut State, visible: bool, _tx: &mut Tx) {
    state.on_window_visibility(visible);
}

pub(crate) fn app_ime_hook(state: &mut State, ime: &Ime, tx: &mut Tx) -> bool {
    state.on_app_ime(ime, tx)
}

// ----- Snapshot scenes --------------------------------------------------

fn reset_browser(state: &mut State) {
    state.browser.tabs.clear();
    state.browser.active_tab = None;
    state.surfaces.clear();
    state.view_visible.clear();
    state.view_focus.clear();
    state.view_viewports.clear();
    state.view_cursors.clear();
    state.view_ime.clear();
    state.page_focused = false;
    state.page_buttons = MouseButtons::default();
    state.page_pointer_view = None;
    state.page_pointer_cancelled = false;
    state.held_page_keys.clear();
    state.shutdown_requested = false;
    state.engine_drain_pending = false;
    state.wheel_gesture_active = false;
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
    state.pending_focus = Some("address-input".to_string());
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
    state.pending_focus = Some("address-input".to_string());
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

    fn test_drag(phase: Phase) -> Drag {
        Drag {
            phase,
            x: 10.0,
            y: 10.0,
            w: 100.0,
            h: 100.0,
            start_x: 10.0,
            start_y: 10.0,
            dx: 0.0,
            dy: 0.0,
            data: 0.0,
            data_xy: [0.0; 2],
            data_rect: [0.0; 4],
            clicks: 1,
            cancelled: false,
            escaped: false,
            rtl: false,
            touch: false,
            window: [10.0, 10.0],
            screen: None,
            edge: None,
            press_mods: Mods::NONE,
            velocity: [0.0; 2],
            time: 0.0,
            frame_id: 0,
            telemetry: rune::el::PointerTelemetry::mouse(),
        }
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
        assert!(matches!(
            &sent[0],
            EngineCommand::SetVisible {
                request_id,
                view_id,
                visible: true,
            } if *request_id == RequestId::new(2) && *view_id == ViewId::new(7)
        ));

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
                activate: true,
                is_popup: false,
            },
        );
        assert!(!state.drain_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::AnswerPopup { popup_id, accept: true, .. }]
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

    fn state_with_active_view(view_id: ViewId, loaded: bool) -> (State, CommandLog, EventQueue) {
        let (mut state, commands, events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "https://example.com/".to_string();
            tab.navigation.load = if loaded {
                LoadState::Loaded
            } else {
                LoadState::Loading { progress: None }
            };
        }
        state.browser.set_view(tab, Some(view_id));
        state.sync_view_state();
        let _ = take_commands(&commands);
        (state, commands, events)
    }

    fn frame_event(view_id: ViewId, frame_id: u64, pixel: u8) -> EngineEvent {
        EngineEvent::FrameReady {
            view_id,
            frame_id: FrameId::new(frame_id),
            frame: FrameData::Cpu(CpuFrame {
                width: 1,
                height: 1,
                stride: 4,
                format: PixelFormat::Bgra8888Premultiplied,
                pixels: vec![pixel, pixel, pixel, 255],
            }),
        }
    }

    #[test]
    fn superseded_create_view_replies_close_the_old_view() {
        let (mut state, commands, events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        state.navigate_active("https://first.example/");
        let first_request = match take_commands(&commands).as_slice() {
            [EngineCommand::CreateView { request_id, .. }] => *request_id,
            other => panic!("expected first CreateView, got {other:?}"),
        };
        state.navigate_active("https://second.example/");
        let second_request = match take_commands(&commands).as_slice() {
            [EngineCommand::CreateView { request_id, .. }] => *request_id,
            other => panic!("expected second CreateView, got {other:?}"),
        };
        assert_ne!(first_request, second_request);

        queue(
            &events,
            EngineEvent::Reply {
                request_id: first_request,
                reply: Ok(EngineReply::ViewCreated {
                    view_id: ViewId::new(101),
                }),
            },
        );
        assert!(!state.drain_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::CloseView { view_id, .. }] if *view_id == ViewId::new(101)
        ));
        assert_eq!(state.browser.tab(tab).unwrap().view, None);

        queue(
            &events,
            EngineEvent::Reply {
                request_id: second_request,
                reply: Ok(EngineReply::ViewCreated {
                    view_id: ViewId::new(102),
                }),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.browser.tab(tab).unwrap().view, Some(ViewId::new(102)));
        assert!(state.pending_creates.is_empty());
    }

    #[test]
    fn frames_accept_rgba_and_strided_pixel_layouts() {
        let (mut state, commands, events) = state_with_active_view(ViewId::new(12), true);
        let rgba = CpuFrame {
            width: 2,
            height: 2,
            stride: 12,
            format: PixelFormat::Rgba8888Premultiplied,
            pixels: vec![
                10, 20, 30, 255, 40, 50, 60, 255, 1, 2, 3, 4, 70, 80, 90, 255, 100, 110, 120, 255,
                5, 6, 7, 8,
            ],
        };
        let (converted, stride) = cpu_frame_to_byte_frame(rgba.clone());
        assert_eq!(stride, 12);
        assert!(matches!(converted.format, Format::Bgra));
        // Row 0: RGBA -> BGRA, then padding; row 1 starts after the 12-byte stride.
        assert_eq!(
            &converted.planes[0][0..8],
            &[30, 20, 10, 255, 60, 50, 40, 255]
        );
        assert_eq!(
            &converted.planes[0][12..20],
            &[90, 80, 70, 255, 120, 110, 100, 255]
        );

        queue(
            &events,
            EngineEvent::FrameReady {
                view_id: ViewId::new(12),
                frame_id: FrameId::new(1),
                frame: FrameData::Cpu(rgba),
            },
        );
        assert!(state.drain_engine());
        {
            let surface = state.surfaces.get(&ViewId::new(12)).expect("surface");
            let frame = surface.latest().expect("latest frame");
            assert_eq!(frame.size, [2, 2]);
            assert!(matches!(frame.format, Format::Bgra));
        }
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { frame_id, .. }] if *frame_id == FrameId::new(1)
        ));

        let bgra = CpuFrame {
            width: 2,
            height: 2,
            stride: 8,
            format: PixelFormat::Bgra8888Premultiplied,
            pixels: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        };
        let (converted, stride) = cpu_frame_to_byte_frame(bgra.clone());
        assert_eq!(stride, 8);
        assert!(matches!(converted.format, Format::Bgra));
        assert_eq!(
            &converted.planes[0],
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        );

        // Padded RGBA rows must be swizzled at each row's real stride offset.
        let rgba_padded = CpuFrame {
            width: 2,
            height: 2,
            stride: 10,
            format: PixelFormat::Rgba8888Premultiplied,
            pixels: vec![
                1, 2, 3, 255, 4, 5, 6, 255, 90, 91, 10, 20, 30, 255, 40, 50, 60, 255, 80, 81,
            ],
        };
        let (converted, stride) = cpu_frame_to_byte_frame(rgba_padded);
        assert_eq!(stride, 10);
        assert_eq!(&converted.planes[0][0..8], &[3, 2, 1, 255, 6, 5, 4, 255]);
        assert_eq!(
            &converted.planes[0][10..18],
            &[30, 20, 10, 255, 60, 50, 40, 255]
        );

        // Opaque BGRx/RGBx formats keep their channel order and report opaque formats.
        let bgrx = CpuFrame {
            width: 1,
            height: 1,
            stride: 4,
            format: PixelFormat::Bgrx8888,
            pixels: vec![1, 2, 3, 0],
        };
        let (converted, _) = cpu_frame_to_byte_frame(bgrx);
        assert!(matches!(converted.format, Format::Bgrx));
        assert_eq!(converted.planes[0], [1, 2, 3, 0]);
        let rgbx = CpuFrame {
            width: 1,
            height: 1,
            stride: 4,
            format: PixelFormat::Rgbx8888,
            pixels: vec![1, 2, 3, 0],
        };
        let (converted, _) = cpu_frame_to_byte_frame(rgbx);
        assert!(matches!(converted.format, Format::Rgbx));
        assert_eq!(converted.planes[0], [1, 2, 3, 0]);
        queue(
            &events,
            EngineEvent::FrameReady {
                view_id: ViewId::new(12),
                frame_id: FrameId::new(2),
                frame: FrameData::Cpu(bgra),
            },
        );
        assert!(state.drain_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { frame_id, .. }] if *frame_id == FrameId::new(2)
        ));
    }

    #[test]
    fn draining_releases_every_queued_frame_beyond_256_events() {
        let (mut state, commands, events) = state_with_active_view(ViewId::new(30), true);
        for frame_id in 1..=300u64 {
            queue(&events, frame_event(ViewId::new(30), frame_id, 7));
        }
        assert!(state.drain_engine());
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 300);
        let mut released = Vec::new();
        for command in sent {
            match command {
                EngineCommand::ReleaseFrame {
                    view_id, frame_id, ..
                } => {
                    assert_eq!(view_id, ViewId::new(30));
                    released.push(frame_id.get());
                }
                other => panic!("expected ReleaseFrame, got {other:?}"),
            }
        }
        assert_eq!(released, (1..=300u64).collect::<Vec<_>>());
    }

    #[test]
    fn drain_budget_bounds_work_and_marks_more_events_pending() {
        let (mut state, commands, events) = state_with_active_view(ViewId::new(33), true);
        for frame_id in 1..=1100u64 {
            queue(&events, frame_event(ViewId::new(33), frame_id, 7));
        }
        assert!(state.drain_engine());
        assert!(state.engine_drain_pending);
        let first: Vec<u64> = take_commands(&commands)
            .into_iter()
            .filter_map(|command| match command {
                EngineCommand::ReleaseFrame { frame_id, .. } => Some(frame_id.get()),
                _ => None,
            })
            .collect();
        assert_eq!(first.len(), DRAIN_EVENT_BUDGET);
        assert!(state.drain_engine());
        assert!(!state.engine_drain_pending);
        let rest: Vec<u64> = take_commands(&commands)
            .into_iter()
            .filter_map(|command| match command {
                EngineCommand::ReleaseFrame { frame_id, .. } => Some(frame_id.get()),
                _ => None,
            })
            .collect();
        assert_eq!(rest.len(), 1100 - DRAIN_EVENT_BUDGET);
        assert_eq!(
            first.into_iter().chain(rest).collect::<Vec<_>>(),
            (1..=1100u64).collect::<Vec<_>>()
        );
    }

    #[test]
    fn view_closed_reports_repaint_when_tab_was_already_detached() {
        let (mut state, _commands, events) = state_with_active_view(ViewId::new(31), true);
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(60),
                view_id: ViewId::new(31),
                kind: solene_engine::DialogKind::Prompt,
                message: "Name?".to_string(),
                default_text: String::new(),
            },
        );
        assert!(state.drain_engine());
        let tab = state.tab_for_view(ViewId::new(31)).unwrap();
        state.browser.set_view(tab, None);
        queue(
            &events,
            EngineEvent::ViewClosed {
                view_id: ViewId::new(31),
            },
        );
        assert!(
            state.drain_engine(),
            "pruning a dialog for a detached view must still request a repaint"
        );
        assert_eq!(state.basics.dialog_count(), 0);
    }

    #[test]
    fn viewport_measures_the_page_surface_shell_not_the_card() {
        use rune::{Env, Runtime};

        // Even on New Tab before any engine view or frame exists, the page-surface
        // shell measures its exact rect and monitor scale from frame 0.
        let (state, _commands, _events) = fake_state();
        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.5),
        );
        rt.frame(0.0);
        rt.frame(0.0);
        assert_eq!(rt.state.viewport, ViewportSize::new(1078, 758, 1.5));

        // Loading (with the overlay loading-line visible) and Loaded keep the exact
        // same 1078x758 page-surface height with no 3 px layout shift.
        let (mut state, _commands, events) = state_with_active_view(ViewId::new(32), false);
        queue(&events, frame_event(ViewId::new(32), 1, 7));
        assert!(state.drain_engine());
        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);
        rt.frame(0.0);
        assert_eq!(rt.state.viewport, ViewportSize::new(1078, 758, 1.0));

        queue(
            &events,
            EngineEvent::LoadFinished {
                view_id: ViewId::new(32),
                url: "https://example.com/".to_string(),
            },
        );
        rt.update(|s, _| {
            assert!(s.drain_engine());
        });
        rt.frame(0.0);
        rt.frame(0.0);
        assert_eq!(rt.state.viewport, ViewportSize::new(1078, 758, 1.0));
    }

    #[test]
    fn create_view_resizes_on_reply_only_if_viewport_changed_in_flight() {
        let (mut state, commands, events) = fake_state();
        state.viewport = ViewportSize::new(900, 600, 1.0);
        state.navigate_active("example.com");
        let create_req = match take_commands(&commands).as_slice() {
            [EngineCommand::CreateView { request_id, .. }] => *request_id,
            other => panic!("expected CreateView, got {other:?}"),
        };

        // Window resizes before CreateView finishes.
        state.update_viewport([0.0, 40.0, 1078.0, 758.0], 1.5);
        assert!(take_commands(&commands).is_empty());

        queue(
            &events,
            EngineEvent::Reply {
                request_id: create_req,
                reply: Ok(EngineReply::ViewCreated {
                    view_id: ViewId::new(9),
                }),
            },
        );
        assert!(state.drain_engine());
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::Resize { view_id, viewport, .. }
                if *view_id == ViewId::new(9) && *viewport == ViewportSize::new(1078, 758, 1.5)
        )));
    }

    #[test]
    fn update_viewport_resizes_only_active_tab_and_ignores_degenerate_rects() {
        let (mut state, commands, _events) = state_with_active_view(ViewId::new(1), true);
        let second = state.browser.new_tab("https://second.example/", "Second");
        state.browser.set_view(second, Some(ViewId::new(2)));
        state.sync_view_state();
        let _ = take_commands(&commands);

        // Degenerate / minimized rects must be ignored.
        let before = state.viewport;
        state.update_viewport([0.0, 0.0, 0.0, 0.0], 1.0);
        state.update_viewport([0.0, 0.0, f32::NAN, 700.0], 1.0);
        assert_eq!(state.viewport, before);
        assert!(take_commands(&commands).is_empty());

        // Real resize updates only the active tab's view immediately.
        state.update_viewport([201.0, 41.0, 1200.0, 820.0], 1.25);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::Resize { view_id, viewport, .. }]
                if *view_id == ViewId::new(1) && *viewport == ViewportSize::new(1200, 820, 1.25)
        ));

        // Switching to the hidden tab catches it up to the new viewport.
        state.select_tab(second);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::Resize { view_id, viewport, .. }
                if *view_id == ViewId::new(2) && *viewport == ViewportSize::new(1200, 820, 1.25)
        )));
    }

    #[test]
    fn frame_coalescing_releases_every_frame_and_recycles_superseded_buffers() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct RecyclingEngine {
            commands: CommandLog,
            events: EventQueue,
            recycled: Arc<AtomicUsize>,
        }

        impl Engine for RecyclingEngine {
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

            fn cpu_buffer_recycler(&self) -> Option<BufferRecycler> {
                let recycled = Arc::clone(&self.recycled);
                Some(Arc::new(move |buf| {
                    assert!(buf.capacity() > 0);
                    recycled.fetch_add(1, Ordering::SeqCst);
                }))
            }

            fn shutdown(&self) -> Result<(), EngineError> {
                Ok(())
            }
        }

        let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
        let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
        let recycled = Arc::new(AtomicUsize::new(0));
        let engine = RecyclingEngine {
            commands: Arc::clone(&commands),
            events: Arc::clone(&events),
            recycled: Arc::clone(&recycled),
        };
        let mut state = State::for_test(Box::new(engine));
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "https://example.com/".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(tab, Some(ViewId::new(5)));
        state.sync_view_state();
        let _ = take_commands(&commands);

        for id in 1..=5u64 {
            queue(&events, frame_event(ViewId::new(5), id, id as u8));
        }
        assert!(state.drain_engine());

        // All 5 frames must be acknowledged with ReleaseFrame in order.
        let released: Vec<u64> = take_commands(&commands)
            .into_iter()
            .filter_map(|cmd| match cmd {
                EngineCommand::ReleaseFrame {
                    view_id, frame_id, ..
                } if view_id == ViewId::new(5) => Some(frame_id.get()),
                _ => None,
            })
            .collect();
        assert_eq!(released, vec![1, 2, 3, 4, 5]);

        // The 4 superseded frames were recycled immediately without uploading,
        // and the surface holds the newest frame (5).
        assert_eq!(recycled.load(Ordering::SeqCst), 4);
        let latest = state
            .surfaces
            .get(&ViewId::new(5))
            .and_then(|surface| surface.latest_video_frame())
            .expect("latest frame uploaded");
        assert_eq!(latest.id(), 5);
        assert_eq!(latest.as_bytes().expect("packed bytes").planes[0][0], 5);

        // Dropping the surface recycles the 5th buffer too.
        drop(latest);
        state.surfaces.remove(&ViewId::new(5));
        assert_eq!(recycled.load(Ordering::SeqCst), 5);
    }

    #[test]
    fn shutdown_requested_event_requests_a_quit() {
        use rune::el::Shell;
        use rune::{Env, Runtime};

        let (state, _commands, events) = fake_state();
        queue(&events, EngineEvent::ShutdownRequested);
        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(poll_state);
        rt.frame(0.0);
        assert_eq!(rt.take_shell_request(), Some(Shell::Quit));
    }

    #[test]
    fn page_without_a_view_does_not_swallow_tab_navigation() {
        let (mut state, commands, _events) = fake_state();
        let mut tx = Tx::default();
        assert!(!state.on_page_key_down(&key_event(Key::Tab, Mods::NONE), &mut tx));
        assert!(
            !state.on_page_key_down(&key_event(Key::Text("x".to_string()), Mods::NONE), &mut tx)
        );
        assert!(take_commands(&commands).is_empty());

        // A real page view still consumes the same key for the engine.
        let (mut state, commands, _events) = state_with_active_view(ViewId::new(11), true);
        assert!(state.on_page_key_down(&key_event(Key::Tab, Mods::NONE), &mut tx));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::KeyInput { view_id, event, .. }]
                if *view_id == ViewId::new(11) && event.key_code == 0x09
        ));
    }

    #[test]
    fn tab_key_moves_focus_off_a_failed_page_shell() {
        use rune::{Env, Runtime};

        let (state, _commands, _events) = fake_state();
        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(poll_state);
        rt.on_key = Some(on_app_key);
        rt.update(|s, tx| {
            let tab = s.browser.active_tab_id().unwrap();
            if let Some(tab) = s.browser.tab_mut(tab) {
                tab.url = "https://offline.example/".to_string();
                tab.navigation.load = LoadState::Failed {
                    message: "offline".to_string(),
                };
            }
            tx.focus("page-surface", true);
        });
        rt.frame(0.0);
        assert_eq!(
            rt.elements()
                .into_iter()
                .find(|element| element.focused)
                .and_then(|element| element.key)
                .as_deref(),
            Some("page-surface")
        );
        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        let focused = rt
            .elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key);
        assert_eq!(focused.as_deref(), Some("page-retry"));
    }

    #[test]
    fn frame_for_a_missing_tab_is_still_released_once() {
        let (mut state, commands, events) = fake_state();
        queue(&events, frame_event(ViewId::new(90), 7, 1));
        assert!(!state.drain_engine());
        assert!(!state.surfaces.contains_key(&ViewId::new(90)));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
                if *view_id == ViewId::new(90) && *frame_id == FrameId::new(7)
        ));
    }

    #[test]
    fn closing_or_crashing_a_view_drops_its_queued_dialogs() {
        let (mut state, _commands, events) = state_with_active_view(ViewId::new(3), true);
        state.focused_key = Some("address-input".to_string());

        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(21),
                view_id: ViewId::new(3),
                kind: solene_engine::DialogKind::Prompt,
                message: "Name?".to_string(),
                default_text: "Ada".to_string(),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.basics.dialog_count(), 1);
        assert_eq!(state.pending_focus.as_deref(), Some("dialog-input"));

        // A renderer crash makes the pending prompt unanswerable; the overlay closes and focus returns.
        queue(
            &events,
            EngineEvent::Crashed {
                view_id: ViewId::new(3),
                reason: "renderer gone".to_string(),
            },
        );
        assert!(state.drain_engine());
        assert!(state.basics.dialog_count() == 0);
        assert_eq!(state.pending_focus.as_deref(), Some("address-input"));

        // Closing a tab removes only that view's dialogs; the next queued one stays focused.
        let active = state.browser.active_tab_id().unwrap();
        state.browser.set_view(active, Some(ViewId::new(3)));
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(22),
                view_id: ViewId::new(3),
                kind: solene_engine::DialogKind::Confirm,
                message: "Close?".to_string(),
                default_text: String::new(),
            },
        );
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(23),
                view_id: ViewId::new(4),
                kind: solene_engine::DialogKind::Prompt,
                message: "Other?".to_string(),
                default_text: String::new(),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.basics.dialog_count(), 2);
        state.close_tab(active);
        assert_eq!(state.basics.dialog_count(), 1);
        assert_eq!(
            state.basics.current_dialog().map(|dialog| dialog.dialog_id),
            Some(RequestId::new(23))
        );
        assert_eq!(state.pending_focus.as_deref(), Some("dialog-input"));
    }

    #[test]
    fn tab_switch_releases_held_pointer_buttons_to_the_press_view() {
        let (mut state, commands, _events) = state_with_active_view(ViewId::new(7), true);
        let second = state.browser.new_tab("https://second.example/", "Second");
        if let Some(tab) = state.browser.tab_mut(second) {
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(second, Some(ViewId::new(8)));
        state.sync_view_state();
        let _ = take_commands(&commands);

        state.page_pointer_view = Some(ViewId::new(7));
        state.page_buttons.primary = true;
        state.select_tab(second);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::MouseInput { view_id, event, .. }
                if *view_id == ViewId::new(7) && event.event_type == MouseEventType::Cancel
        )));
        assert!(!sent.iter().any(|command| matches!(
            command,
            EngineCommand::MouseInput { view_id, event, .. }
                if *view_id == ViewId::new(8) && event.event_type == MouseEventType::Cancel
        )));
        assert_eq!(state.page_buttons.bits(), 0);
        assert!(state.page_pointer_cancelled);

        // The rest of the same drag must not deliver Move/Up to the new tab.
        let mut tx = Tx {
            button: rune::PointerButton::Primary,
            ..Tx::default()
        };
        let mut move_drag = test_drag(Phase::Move);
        state.on_page_pointer_drag(&mut move_drag, &mut tx);
        assert!(take_commands(&commands).is_empty());
        let mut up_drag = test_drag(Phase::Up);
        state.on_page_pointer_drag(&mut up_drag, &mut tx);
        assert!(take_commands(&commands).is_empty());
        assert!(!state.page_pointer_cancelled);
        assert_eq!(state.page_buttons.bits(), 0);
    }

    #[test]
    fn frames_only_push_for_the_visible_tab_and_release_once() {
        let (mut state, commands, events) = state_with_active_view(ViewId::new(7), true);
        let second_tab = state.browser.new_tab("https://second.example/", "Second");
        if let Some(tab) = state.browser.tab_mut(second_tab) {
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(second_tab, Some(ViewId::new(8)));
        state.sync_view_state();
        let _ = take_commands(&commands);

        // Active view: push the frame and release it exactly once.
        queue(&events, frame_event(ViewId::new(7), 1, 10));
        assert!(state.drain_engine());
        assert!(state.surfaces.contains_key(&ViewId::new(7)));
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        assert!(matches!(
            &sent[0],
            EngineCommand::ReleaseFrame { view_id, frame_id, .. }
                if *view_id == ViewId::new(7) && *frame_id == FrameId::new(1)
        ));

        // Hidden view: drop the frame without creating a surface, release it once.
        queue(&events, frame_event(ViewId::new(8), 2, 20));
        assert!(!state.drain_engine());
        assert!(!state.surfaces.contains_key(&ViewId::new(8)));
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        assert!(matches!(
            &sent[0],
            EngineCommand::ReleaseFrame { view_id, frame_id, .. }
                if *view_id == ViewId::new(8) && *frame_id == FrameId::new(2)
        ));

        // Switching tabs makes the new view visible (and refreshes it), hides the old one.
        let first_tab = state
            .browser
            .tabs
            .iter()
            .find(|tab| tab.view == Some(ViewId::new(7)))
            .unwrap()
            .id;
        state.select_tab(second_tab);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetVisible {
                view_id,
                visible: false,
                ..
            } if *view_id == ViewId::new(7)
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetVisible {
                view_id,
                visible: true,
                ..
            } if *view_id == ViewId::new(8)
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::Resize { view_id, .. } if *view_id == ViewId::new(8)
        )));

        // Now view 8 is pushed; view 7's late frame is dropped and released once.
        queue(&events, frame_event(ViewId::new(8), 3, 30));
        assert!(state.drain_engine());
        assert!(state.surfaces.contains_key(&ViewId::new(8)));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
                if *view_id == ViewId::new(8) && *frame_id == FrameId::new(3)
        ));
        queue(&events, frame_event(ViewId::new(7), 4, 40));
        assert!(!state.drain_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
                if *view_id == ViewId::new(7) && *frame_id == FrameId::new(4)
        ));

        // Hiding the window drops visible frames too, still releasing once.
        state.on_window_visibility(false);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetVisible {
                view_id,
                visible: false,
                ..
            } if *view_id == ViewId::new(8)
        )));
        queue(&events, frame_event(ViewId::new(8), 5, 50));
        assert!(!state.drain_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
                if *view_id == ViewId::new(8) && *frame_id == FrameId::new(5)
        ));
        state.select_tab(first_tab);
        // Not visible while window is hidden, so frames for the active tab stay dropped.
        queue(&events, frame_event(ViewId::new(7), 6, 60));
        assert!(!state.drain_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
                if *view_id == ViewId::new(7) && *frame_id == FrameId::new(6)
        ));
    }

    #[test]
    fn visibility_and_focus_follow_window_and_tab_state() {
        let (mut state, commands, _events) = state_with_active_view(ViewId::new(4), true);

        state.on_page_focus_change(true);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::SetFocus { view_id, focused: true, .. }] if *view_id == ViewId::new(4)
        ));

        // Window focus loss drops page focus without forgetting that the page is focused.
        state.on_window_focus(false);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::SetFocus { view_id, focused: false, .. }] if *view_id == ViewId::new(4)
        ));
        assert!(state.page_focused());
        state.on_window_focus(true);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::SetFocus { view_id, focused: true, .. }] if *view_id == ViewId::new(4)
        ));

        // Hiding the window hides and unfocuses every view; showing refreshes the active one.
        state.on_window_visibility(false);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetVisible { view_id, visible: false, .. } if *view_id == ViewId::new(4)
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetFocus { view_id, focused: false, .. } if *view_id == ViewId::new(4)
        )));
        state.on_window_visibility(true);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetVisible { view_id, visible: true, .. } if *view_id == ViewId::new(4)
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetFocus { view_id, focused: true, .. } if *view_id == ViewId::new(4)
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::Resize { view_id, .. } if *view_id == ViewId::new(4)
        )));

        // Leaving page focus clears SetFocus, for example when the address bar or a control
        // takes keyboard focus.
        state.on_page_focus_change(false);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::SetFocus { view_id, focused: false, .. }] if *view_id == ViewId::new(4)
        ));
        state.on_page_focus_change(true);
        let _ = take_commands(&commands);
        // A focus change observed from Rune's Tx path moves focus to the address bar.
        state.focused_key = Some("page-surface".to_string());
        let mut tx = Tx {
            focused: Some("address-input".into()),
            ..Tx::default()
        };
        assert!(state.sync_focus(&mut tx));
        assert_eq!(state.focused_key.as_deref(), Some("address-input"));
        assert!(state.address_focused);
        assert!(!state.page_focused());
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetFocus { view_id, focused: false, .. } if *view_id == ViewId::new(4)
        )));
    }

    #[test]
    fn viewport_scale_is_clamped_to_one_through_two_and_changes_resize() {
        let (mut state, commands, _events) = state_with_active_view(ViewId::new(5), true);
        state.update_viewport([0.0, 40.0, 800.4, 600.6], 0.5);
        assert_eq!(state.viewport, ViewportSize::new(800, 601, 1.0));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::Resize { view_id, viewport, .. }]
                if *view_id == ViewId::new(5) && *viewport == ViewportSize::new(800, 601, 1.0)
        ));
        state.update_viewport([0.0, 40.0, 800.4, 600.6], 3.0);
        assert_eq!(state.viewport, ViewportSize::new(800, 601, 2.0));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::Resize { view_id, viewport, .. }]
                if *view_id == ViewId::new(5) && *viewport == ViewportSize::new(800, 601, 2.0)
        ));
        // Same viewport and scale coalesce into no command.
        state.update_viewport([0.0, 40.0, 800.4, 600.6], 2.5);
        assert_eq!(state.viewport, ViewportSize::new(800, 601, 2.0));
        assert!(take_commands(&commands).is_empty());
    }

    #[test]
    fn page_keys_route_shortcuts_clipboard_and_page_keys() {
        let (mut state, commands, _events) = state_with_active_view(ViewId::new(6), true);
        state.on_page_focus_change(true);
        let _ = take_commands(&commands);
        let mut tx = Tx::default();

        // A printable key goes to the page with key down and a matching key up.
        assert!(state.on_page_key_down(&key_event(Key::Text("a".into()), Mods::NONE), &mut tx));
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        assert!(matches!(
            &sent[0],
            EngineCommand::KeyInput { view_id, event, .. }
                if *view_id == ViewId::new(6)
                    && event.event_type == KeyEventType::Down
                    && event.key_code == 0x41
                    && event.code_point == u32::from('a')
                    && event.should_insert_text
        ));
        assert!(state.on_page_key_up(&key_event(Key::Text("a".into()), Mods::NONE), &mut tx));
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 1);
        assert!(matches!(
            &sent[0],
            EngineCommand::KeyInput { view_id, event, .. }
                if *view_id == ViewId::new(6)
                    && event.event_type == KeyEventType::Up
                    && !event.should_insert_text
        ));
        assert!(!state.on_page_key_up(&key_event(Key::Text("a".into()), Mods::NONE), &mut tx));
        assert!(take_commands(&commands).is_empty());

        // Tab goes to the page, not Solene focus navigation.
        assert!(state.on_page_key_down(&key_event(Key::Tab, Mods::NONE), &mut tx));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::KeyInput { event, .. }]
                if event.event_type == KeyEventType::Down && event.key_code == 0x09
        ));
        assert!(state.on_page_key_up(&key_event(Key::Tab, Mods::NONE), &mut tx));
        let _ = take_commands(&commands);

        // Solene shortcuts win over the page and are not sent as KeyInput.
        let tabs_before = state.browser.tabs.len();
        assert!(state.on_page_key_down(&ctrl_key(Key::Command('t')), &mut tx));
        assert_eq!(state.browser.tabs.len(), tabs_before + 1);
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .all(|command| !matches!(command, EngineCommand::KeyInput { .. }))
        );
        assert!(sent.iter().all(|command| !matches!(
            command,
            EngineCommand::Navigate { .. } | EngineCommand::CreateView { .. }
        )));

        // Go back to the view tab for the remaining key checks.
        let view_tab = state
            .browser
            .tabs
            .iter()
            .find(|tab| tab.view == Some(ViewId::new(6)))
            .unwrap()
            .id;
        state.select_tab(view_tab);
        let _ = take_commands(&commands);
        state.on_page_focus_change(true);
        let _ = take_commands(&commands);

        // F5 reloads through Solene.
        assert!(state.on_page_key_down(&key_event(Key::Function(5), Mods::NONE), &mut tx));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::Reload { view_id, .. }] if *view_id == ViewId::new(6)
        ));

        // Escape closes an open Solene menu instead of going to the page.
        state.menu = Some(MenuKind::Main);
        assert!(state.on_page_key_down(&key_event(Key::Escape, Mods::NONE), &mut tx));
        assert!(state.menu.is_none());
        assert!(take_commands(&commands).is_empty());

        // Clipboard shortcuts call the browser-basics hooks and are not sent as KeyInput.
        assert!(state.on_page_key_down(&ctrl_key(Key::Command('c')), &mut tx));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::CopySelection { view_id, .. }] if *view_id == ViewId::new(6)
        ));
        assert!(state.on_page_key_down(&ctrl_key(Key::Command('x')), &mut tx));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::CutSelection { view_id, .. }] if *view_id == ViewId::new(6)
        ));

        // Ctrl+V queues an asynchronous system-clipboard read for the page.
        use rune::{Env, Runtime};
        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.on_key = Some(on_app_key);
        rt.update(|s, tx| {
            assert!(s.on_page_key_down(&ctrl_key(Key::Command('v')), tx));
        });
        let reads = rt.take_clipboard_read_requests();
        assert_eq!(reads.len(), 1, "Ctrl+V must read the system clipboard");
        assert!(take_commands(&commands).is_empty());
        assert!(rt.complete_clipboard_read(reads[0].id, rune::ClipboardContent::new("clip")));
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [
                EngineCommand::SetClipboardText { text, .. },
                EngineCommand::PasteFromClipboard { view_id, .. }
            ] if text == "clip" && *view_id == ViewId::new(6)
        ));
    }

    #[test]
    fn page_wheel_is_consumed_and_mapped_for_the_active_view() {
        let (mut state, commands, _events) = state_with_active_view(ViewId::new(12), true);
        state.on_page_focus_change(true);
        let _ = take_commands(&commands);
        let mut tx = Tx::default();
        let event = WheelEvent::new(0.0, 120.0).at(25.0, 35.0).mods(Mods {
            shift: true,
            ..Mods::NONE
        });
        assert!(state.on_page_wheel(event, &mut tx));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::MouseInput { view_id, event, .. }]
                if *view_id == ViewId::new(12)
                    && event.event_type == MouseEventType::Wheel
                    && event.x == 25.0
                    && event.y == 35.0
                    && event.wheel_delta_y == -120.0
                    && event.wheel_precision == solene_engine::WheelPrecision::Discrete
                    && event.scroll_phase == ScrollGesturePhase::None
                    && event.modifiers.shift
        ));

        // While the window is hidden the page has no visible view: drop the
        // wheel event but keep consuming it over the page surface.
        state.on_window_visibility(false);
        let _ = take_commands(&commands);
        assert!(state.on_page_wheel(event, &mut tx));
        assert!(take_commands(&commands).is_empty());
    }

    #[test]
    fn ime_and_cursor_events_track_the_active_view() {
        let (mut state, commands, events) = state_with_active_view(ViewId::new(9), true);
        queue(
            &events,
            EngineEvent::CursorChanged {
                view_id: ViewId::new(9),
                cursor: solene_engine::CursorShape::IBeam,
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.page_cursor(), Cursor::Text);
        queue(
            &events,
            EngineEvent::InputMethodStateChanged {
                view_id: ViewId::new(9),
                state: solene_engine::InputMethodState {
                    enabled: true,
                    sensitive: true,
                    cursor_position: 0,
                    anchor_position: 0,
                    caret_rect: Some((10.0, 12.0, 2.0, 18.0)),
                    input_mode: solene_engine::InputMode::Text,
                },
            },
        );
        assert!(state.drain_engine());
        state.on_page_focus_change(true);
        let _ = take_commands(&commands);
        assert_eq!(state.page_ime_cursor(), Some([10.0, 12.0, 2.0, 18.0]));
        let mut tx = Tx::default();
        assert!(state.on_app_ime(
            &Ime::Preedit("か".into(), Some((0, 3)), Vec::new()),
            &mut tx
        ));
        assert!(state.on_app_ime(&Ime::Commit("家".into()), &mut tx));
        let sent = take_commands(&commands);
        assert_eq!(sent.len(), 2);
        assert!(matches!(
            &sent[0],
            EngineCommand::TextInput {
                view_id,
                event: TextInputEvent::SetMarked(text),
                ..
            } if *view_id == ViewId::new(9) && text == "か"
        ));
        assert!(matches!(
            &sent[1],
            EngineCommand::TextInput {
                view_id,
                event: TextInputEvent::Commit { text, .. },
                ..
            } if *view_id == ViewId::new(9) && text == "家"
        ));
    }

    #[test]
    fn ime_cursor_element_routes_rune_ime_to_the_page() {
        use rune::{Env, Runtime};

        let (mut state, commands, events) = state_with_active_view(ViewId::new(10), true);
        queue(&events, frame_event(ViewId::new(10), 1, 10));
        assert!(state.drain_engine());
        queue(
            &events,
            EngineEvent::InputMethodStateChanged {
                view_id: ViewId::new(10),
                state: solene_engine::InputMethodState {
                    enabled: true,
                    sensitive: true,
                    cursor_position: 0,
                    anchor_position: 0,
                    caret_rect: Some((20.0, 24.0, 2.0, 18.0)),
                    input_mode: solene_engine::InputMode::Text,
                },
            },
        );
        assert!(state.drain_engine());
        let _ = take_commands(&commands);

        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(poll_state);
        rt.on_key = Some(on_app_key);
        rt.hooks.on_ime = Some(app_ime_hook);
        rt.frame(0.0);
        let (px, py) = rt.find("page-surface").expect("page-surface missing");
        rt.pointer_down(px, py);
        rt.pointer_up(px, py);
        rt.frame(0.0);
        rt.frame(0.0);
        assert!(
            rt.ime_area.is_some(),
            "the page caret should publish an IME area"
        );
        let _ = take_commands(&commands);

        rt.ime(Ime::Preedit("か".into(), Some((0, 3)), Vec::new()));
        rt.frame(0.0);
        rt.ime(Ime::Commit("家".into()));
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::TextInput {
                view_id,
                event: TextInputEvent::SetMarked(text),
                ..
            } if *view_id == ViewId::new(10) && text == "か"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::TextInput {
                view_id,
                event: TextInputEvent::Commit { text, .. },
                ..
            } if *view_id == ViewId::new(10) && text == "家"
        )));
    }

    #[test]
    fn page_surface_click_focus_and_key_routing_in_rune() {
        use rune::{Env, KeyEvent as RuneKeyEvent, Mods as RuneMods, Runtime};

        let (state, commands, _events) = state_with_active_view(ViewId::new(11), true);
        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(poll_state);
        rt.on_key = Some(on_app_key);
        rt.frame(0.0);
        let _ = take_commands(&commands);
        assert!(!rt.state.page_focused());

        let (px, py) = rt.find("page-surface").expect("page-surface missing");
        rt.pointer_down(px, py);
        rt.pointer_up(px, py);
        rt.frame(0.0);
        assert!(rt.state.page_focused(), "clicking the page focuses it");
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetFocus {
                view_id,
                focused: true,
                ..
            } if *view_id == ViewId::new(11)
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::MouseInput { event, .. }
                if event.event_type == MouseEventType::Down
                    && event.button == MouseButton::Primary
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::MouseInput { event, .. }
                if event.event_type == MouseEventType::Up
                    && event.button == MouseButton::Primary
        )));

        rt.key(RuneKeyEvent {
            key: Key::Text("a".into()),
            mods: RuneMods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::KeyInput { event, .. }
                if event.event_type == KeyEventType::Down
                    && event.code_point == u32::from('a')
        )));
        rt.key_up(RuneKeyEvent {
            key: Key::Text("a".into()),
            mods: RuneMods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::KeyInput { event, .. }
                if event.event_type == KeyEventType::Up
        )));

        // Tab goes to the page while it has focus.
        rt.key(RuneKeyEvent {
            key: Key::Tab,
            mods: RuneMods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::KeyInput { event, .. }
                if event.event_type == KeyEventType::Down && event.key_code == 0x09
        )));
        rt.key_up(RuneKeyEvent {
            key: Key::Tab,
            mods: RuneMods::NONE,
        });
        rt.frame(0.0);
        let _ = take_commands(&commands);

        // Clicking the address bar moves focus and stops page key delivery.
        let (ax, ay) = rt.find("address-input").expect("address-input missing");
        rt.pointer_down(ax, ay);
        rt.pointer_up(ax, ay);
        rt.frame(0.0);
        assert!(!rt.state.page_focused());
        assert_eq!(rt.state.focused_key.as_deref(), Some("address-input"));
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .any(|command| matches!(command, EngineCommand::SetFocus { focused: false, .. }))
        );
        rt.key(RuneKeyEvent {
            key: Key::Text("b".into()),
            mods: RuneMods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .all(|command| !matches!(command, EngineCommand::KeyInput { .. })),
            "typing in the address bar must not reach the page"
        );
        assert!(rt.state.address_edit.text.contains('b'));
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
