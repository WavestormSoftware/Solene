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
    AppearanceMode, BrowserState, Config, ConfigError, ConfigStore, LoadState, ReloadResult,
    RequestId, SidebarSide, TabId, TabState, ViewId,
};
use solene_engine::{
    BufferRecycler, CpuFrame, CreateViewOptions, Engine, EngineCommand, EngineError, EngineEvent,
    EngineReply, FrameData, KeyEventType, KeyInput, MouseButton, MouseButtons, MouseEventType,
    MouseInput, PixelFormat, ScrollGesturePhase, TextInputEvent, ViewportSize,
};
use solene_services::extension_url;

use crate::input_map;
use solene_store::Store;

use crate::theme::ThemeTokens;

pub(crate) const DEFAULT_WINDOW_WIDTH: f32 = 1280.0;
pub(crate) const DEFAULT_WINDOW_HEIGHT: f32 = 800.0;
pub(crate) const TOOLBAR_HEIGHT: f32 = 46.0;
pub(crate) const SIDEBAR_MIN: f32 = 160.0;
pub(crate) const SIDEBAR_MAX: f32 = 360.0;
pub(crate) const SIDEBAR_DEFAULT: f32 = 200.0;
pub(crate) const SIDEBAR_COLLAPSED: f32 = 44.0;
/// Let go of the grip below this and only the icons stay.
const SIDEBAR_FOLD: f32 = 110.0;
/// How soon an edit of the settings file shows.
const CONFIG_POLL_INTERVAL: f64 = 1.0;
/// The progress the bridge reports when the new page takes over (`bridge/src/view.cpp`).
const PAGE_IS_THERE: f32 = 0.5;
const DRAIN_BATCH_LIMIT: usize = 512;
const DRAIN_EVENT_BUDGET: usize = 1024;
mod actions;
mod address;
mod ask;
mod config;
mod dialogs;
mod downloads;
mod extension_windows;
mod extensions;
mod find_zoom;
mod frames;
mod input;
mod page;
mod scenes;
mod session;
mod settings;
mod tabs;
mod windows;

#[cfg(test)]
pub(crate) mod tests;

pub(crate) use actions::*;
pub(crate) use address::*;
pub(crate) use ask::*;
pub(crate) use config::*;
pub(crate) use dialogs::*;
pub(crate) use downloads::*;
pub(crate) use extension_windows::*;
pub(crate) use extensions::*;
pub(crate) use find_zoom::*;
pub(crate) use frames::*;
pub(crate) use input::*;
pub(crate) use page::*;
pub(crate) use scenes::*;
pub(crate) use session::*;
pub(crate) use settings::*;
pub(crate) use tabs::*;

#[cfg(test)]
pub(crate) fn next_test_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuKind {
    Main,
    Profile,
    Extensions,
}

impl MenuKind {
    pub(crate) fn first_item_key(self) -> &'static str {
        match self {
            Self::Main => "menu-tab.new",
            Self::Profile => "menu-bookmarks.open",
            Self::Extensions => "extensions-item-install",
        }
    }

    pub(crate) fn trigger_key(self) -> &'static str {
        match self {
            Self::Main => "tb-main-menu",
            Self::Profile => "tb-profile",
            Self::Extensions => "tb-extensions",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Main => "Main menu",
            Self::Profile => "Your data",
            Self::Extensions => "Extensions",
        }
    }

    pub(crate) fn action(self) -> &'static str {
        match self {
            Self::Main => "menu.main",
            Self::Profile => "menu.profile",
            Self::Extensions => "menu.extensions",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingKind {
    CreateView,
    Navigate,
    Reload,
    Stop,
    Traverse,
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
    /// Entries to go back or forward once a restored view is there.
    traverse: i32,
}

pub(crate) struct State {
    pub browser: BrowserState,
    pub config: Config,
    pub config_store: ConfigStore,
    pub config_error: Option<ConfigError>,
    pub(crate) theme_error: Option<String>,
    pub engine: Box<dyn Engine>,
    /// Shared with the other windows; absent in tests.
    pub(crate) hub: Option<Arc<crate::shell::Hub>>,
    pub(crate) window_id: u32,
    /// Set in a window that only shows one video.
    pub(crate) video: Option<crate::parts::page::video::Video>,
    pub(crate) asks: Vec<crate::shell::Ask>,
    /// Set when an extension opened this window.
    pub(crate) opened: Option<Opened>,
    /// The select or panel that is open, by the key of what opened it.
    pub(crate) popover: Option<String>,
    /// The desktop can show what is behind the window.
    pub(crate) see_through: bool,
    /// Size and place to open with next time.
    pub(crate) geometry: Option<solene_store::Geometry>,
    /// What the window was last told about it.
    asked_see_through: bool,
    next_request_id: u64,
    answers: Answers,
    pub(crate) notices: Vec<Notice>,
    /// Key and front page of the other windows, for moving tabs there.
    pub(crate) other_windows: Vec<(String, String)>,
    notices_moved: bool,
    pub(crate) store: Store,
    pub(crate) parts: crate::parts::Parts,
    pages: HashMap<ViewId, PageInfo>,
    /// Icons of sites without an open page. Filled while drawing.
    icons: std::cell::RefCell<HashMap<String, Option<rune::Pixels>>>,
    /// The page asked to fill the screen, or to stop doing so.
    window_fullscreen_wanted: Option<bool>,
    pending: HashMap<RequestId, PendingRequest>,
    pending_creates: HashMap<TabId, PendingCreate>,

    pub address_edit: TextEdit,
    pub address_focused: bool,
    pub suggestions_open: bool,
    pub selected_suggestion: usize,
    pub menu: Option<MenuKind>,
    pub sidebar_width_override: Option<f32>,
    sidebar_drag_base: f32,
    pub frameless_revealed: bool,
    pub(crate) frameless_hide_at: Option<f64>,
    pub pending_focus: Option<String>,
    pub focused_key: Option<String>,
    page_focused: bool,
    window_focused: bool,
    pub(crate) window_visible: bool,
    page_pointer: (f32, f32),
    page_pointer_view: Option<ViewId>,
    page_pointer_canceled: bool,
    page_buttons: MouseButtons,
    held_page_keys: Vec<HeldPageKey>,
    wheel_gesture_active: bool,
    next_config_check: f64,
    applied_scheme: ColorScheme,
    pub viewport: ViewportSize,
    pub extensions: ExtensionsUi,
    pub(crate) dialogs: DialogsState,
    surfaces: HashMap<ViewId, NativeSurface>,
    /// Copies of the pages, only while [`Self::software`].
    plain_pictures: HashMap<ViewId, rune::Pixels>,
    /// The window is drawn without a graphics chip. Found while drawing.
    pub(crate) software: std::cell::Cell<bool>,
    buffer_recycler: Option<BufferRecycler>,
    plane_recycler: Option<Arc<dyn PlaneRecycler>>,
    render_waker: Option<Waker>,
    view_visible: HashMap<ViewId, bool>,
    view_focus: HashMap<ViewId, bool>,
    /// This view gets the focus once the page it was sent to is there. The page
    /// before it could answer the focus with a step back, which ends the load.
    focus_waits: Option<ViewId>,
    view_viewports: HashMap<ViewId, ViewportSize>,
    view_cursors: HashMap<ViewId, Cursor>,
    view_ime: HashMap<ViewId, PageImeState>,
    clipboard_primed: bool,
    /// Pages that Solene was started for.
    pub(crate) pending_addresses: Vec<String>,
    /// Whatever the settings say: Solene closed itself.
    pub(crate) always_restore: bool,
    defer_session_restore: bool,
    startup_gpu_wait_ticks: u8,
    pub(crate) popup_allowlist: HashSet<String>,
    pub(crate) user_action_at: HashMap<TabId, std::time::Instant>,
    pub(crate) private_window: bool,
    pub(crate) session: SessionUi,
    pub(crate) downloads: DownloadsState,
    pub(crate) find_zoom: FindZoomState,
    pub(crate) settings: SettingsUi,
    pub(crate) frame_callbacks: Arc<FrameCallbackQueue>,
    pub(crate) gpu: GpuDiagnostics,
    shutdown_requested: bool,
    engine_drain_pending: bool,
}

pub(crate) fn setup_state(s: &mut State, waker: Waker) {
    let wake: Waker = waker.clone();
    crate::parts::toolbar::follow_desktop(waker.clone());
    s.install_render_waker(waker);
    s.engine.set_wake_callback(Some(Box::new(move || wake())));
    // Apply the configured search engine and the opt-in suggestions setting
    // once the real app starts; tests using Runtime directly do not send it.
    let _ = s.sync_search_engine();
    crate::parts::extras::start(s);
    s.start_extensions();
    crate::parts::privacy::start(s);
}

pub(crate) fn poll_state(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    if !s.clipboard_primed {
        s.clipboard_primed = true;
        s.sync_clipboard_from_system(tx);
    }
    let mut changed = s.sync_presentation_gpu();
    let gpu_ready_for_startup = !s.engine.capabilities().dmabuf_frames
        || s.gpu.configured
        || s.startup_gpu_wait_ticks >= 10;
    if !gpu_ready_for_startup {
        s.startup_gpu_wait_ticks = s.startup_gpu_wait_ticks.saturating_add(1);
        tx.wake_after(Duration::from_millis(16));
    } else if !crate::parts::privacy::is_ready(s) {
        tx.wake_after(Duration::from_millis(10));
    } else {
        if s.defer_session_restore {
            s.defer_session_restore = false;
            s.restore_session_on_start();
            // Someone may be typing already.
            s.refresh_address_if_idle();
            changed = true;
        }
        for address in std::mem::take(&mut s.pending_addresses) {
            s.open_from_outside(&address);
            changed = true;
        }
    }
    changed |= s.drain_frame_callbacks();
    changed |= s.drain_engine();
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

/// `C:\folder` for that path and for `\\?\C:\folder`, which is the same one.
#[cfg(any(windows, test))]
fn drive_path(path: &str) -> Option<String> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let mut start = path.chars();
    let is_drive = start.next().is_some_and(|c| c.is_ascii_alphabetic())
        && start.next() == Some(':')
        && matches!(start.next(), Some('\\' | '/'));
    is_drive.then(|| path.to_string())
}

#[test]
fn only_paths_with_a_drive_reach_the_engine_on_windows() {
    assert_eq!(drive_path(r"C:\a b").as_deref(), Some(r"C:\a b"));
    assert_eq!(drive_path(r"\\?\D:\x").as_deref(), Some(r"D:\x"));
    for path in [
        r"\\server\share\x",
        r"\\?\UNC\server\share",
        "C:x",
        "",
        "/x",
    ] {
        assert_eq!(drive_path(path), None, "{path}");
    }
}

impl State {
    #[cfg(test)]
    pub(crate) fn new(engine: Box<dyn Engine>, config_store: ConfigStore) -> Self {
        Self::new_with_data_dir(engine, config_store, None)
    }

    #[cfg(test)]
    pub(crate) fn new_with_data_dir(
        engine: Box<dyn Engine>,
        config_store: ConfigStore,
        data_dir: Option<std::path::PathBuf>,
    ) -> Self {
        let store = data_dir.map_or_else(Store::in_memory, |dir| Store::open(&dir));
        Self::with_store(engine, config_store, store, false)
    }

    pub(crate) fn new_for_app(
        engine: Box<dyn Engine>,
        config_store: ConfigStore,
        store: Store,
    ) -> Self {
        Self::with_store(engine, config_store, store, true)
    }

    pub(crate) fn with_store(
        engine: Box<dyn Engine>,
        config_store: ConfigStore,
        store: Store,
        defer_session_restore: bool,
    ) -> Self {
        let config = config_store.config().clone();
        let config_error = config_store.last_error().cloned();
        let applied_scheme = color_scheme_for(config.appearance.mode);
        let initial_viewport = initial_viewport_for_config(&config);
        let buffer_recycler = engine.cpu_buffer_recycler();
        let plane_recycler: Option<Arc<dyn PlaneRecycler>> = buffer_recycler
            .as_ref()
            .map(|recycler| Arc::new(EnginePlaneRecycler(Arc::clone(recycler))) as _);
        let mut state = Self {
            browser: BrowserState::new(),
            applied_scheme,
            frameless_revealed: !config.layout.frameless,
            config,
            config_store,
            config_error,
            theme_error: None,
            engine,
            hub: None,
            window_id: 0,
            video: None,
            asks: Vec::new(),
            opened: None,
            popover: None,
            see_through: false,
            asked_see_through: false,
            geometry: None,
            next_request_id: 1,
            answers: Answers::default(),
            notices: Vec::new(),
            other_windows: Vec::new(),
            notices_moved: false,
            store,
            parts: Default::default(),
            pages: HashMap::new(),
            icons: Default::default(),
            window_fullscreen_wanted: None,
            pending: HashMap::new(),
            pending_creates: HashMap::new(),
            address_edit: TextEdit::default(),
            address_focused: false,
            suggestions_open: false,
            selected_suggestion: 0,
            menu: None,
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
            page_pointer_canceled: false,
            page_buttons: MouseButtons::default(),
            held_page_keys: Vec::new(),
            wheel_gesture_active: false,
            next_config_check: 0.0,
            viewport: initial_viewport,
            extensions: ExtensionsUi::default(),
            dialogs: DialogsState::default(),
            surfaces: HashMap::new(),
            plain_pictures: HashMap::new(),
            software: std::cell::Cell::new(false),
            buffer_recycler,
            plane_recycler,
            render_waker: None,
            view_visible: HashMap::new(),
            view_focus: HashMap::new(),
            focus_waits: None,
            view_viewports: HashMap::new(),
            view_cursors: HashMap::new(),
            view_ime: HashMap::new(),
            clipboard_primed: false,
            pending_addresses: Vec::new(),
            defer_session_restore: false,
            always_restore: false,
            startup_gpu_wait_ticks: 0,
            popup_allowlist: HashSet::new(),
            user_action_at: HashMap::new(),
            private_window: false,
            session: SessionUi::default(),
            downloads: DownloadsState::default(),
            find_zoom: FindZoomState::default(),
            settings: SettingsUi::default(),
            frame_callbacks: Arc::new(FrameCallbackQueue::default()),
            gpu: GpuDiagnostics::default(),
            shutdown_requested: false,
            engine_drain_pending: false,
        };
        if defer_session_restore {
            state.defer_session_restore = true;
        } else {
            state.restore_session_on_start();
        }
        state.sync_address_text_now();
        state
    }

    pub(crate) fn set_private_window(&mut self, private: bool) {
        self.private_window = private;
        for tab in &mut self.browser.tabs {
            tab.private = private;
        }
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

    pub(crate) fn active_view(&self) -> Option<ViewId> {
        self.browser.active_tab().and_then(TabState::shown_view)
    }

    pub(crate) fn view_is_visible(&self, view_id: ViewId) -> bool {
        self.window_visible
            && (self.visible_views().contains(&view_id) || self.extensions.is_aux_view(view_id))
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

    pub(crate) fn want_window_full(&mut self, full: bool) {
        self.window_fullscreen_wanted = Some(full);
    }

    pub(crate) fn sync_view_state(&mut self) {
        self.settle_split();
        self.settle_fullscreen();
        let visible = self.visible_views();
        let views = self.views_in_tabs();
        let aux_views = self.extensions.aux_view_ids();
        let mut current: BTreeSet<ViewId> = views.iter().copied().collect();
        current.extend(aux_views.iter().copied());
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
        self.surfaces.retain(|view_id, _| current.contains(view_id));
        self.forget_page_layouts(|view_id| current.contains(view_id));

        for view_id in views {
            let want_visible = self.window_visible && visible.contains(&view_id);
            let previous_visible = self.view_visible.get(&view_id).copied();
            let visibility_changed = previous_visible != Some(want_visible);
            if visibility_changed {
                if !want_visible && let Some(surface) = self.surfaces.get(&view_id) {
                    surface.clear();
                }
                self.send_set_visible(view_id, want_visible);
                self.view_visible.insert(view_id, want_visible);
            }

            let want_focus = want_visible
                && self.window_focused
                && self.page_focused
                && active_view == Some(view_id);
            let had_focus = self.view_focus.get(&view_id).copied().unwrap_or(false);
            let want_focus = want_focus && (had_focus || self.focus_waits != Some(view_id));
            if had_focus != want_focus {
                self.send_set_focus(view_id, want_focus);
            }
            self.view_focus.insert(view_id, want_focus);

            let size = self
                .tab_for_view(view_id)
                .map_or(Some(self.viewport), |tab| self.page_size(tab));
            if want_visible
                && let Some(size) = size
                && (self.view_viewports.get(&view_id) != Some(&size)
                    || previous_visible == Some(false))
            {
                self.push_resize_to_view(view_id, size);
            }
        }
        self.sync_extension_aux_focus();
    }

    /// The start page is in front, with its own search field.
    pub(crate) fn shows_start_page(&self) -> bool {
        let tab = self.browser.active_tab();
        tab.is_none_or(|tab| tab.navigation.load == LoadState::NewTab)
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
            .is_some_and(|tab| self.store.bookmarks().is_bookmarked(&tab.url))
    }

    pub(crate) fn can_bookmark(&self) -> bool {
        self.browser
            .active_tab()
            .is_some_and(|tab| !tab.is_new_tab() && !is_solene_scheme(&tab.url))
    }

    pub(crate) fn shortcut_label(&self, action: &str) -> Option<String> {
        solene_core::keys::shortcut(&self.config, action)
    }

    pub(crate) fn motion(&self) -> crate::theme::Motion {
        crate::theme::Motion::from_setting(&self.config.text("appearance.motion"))
    }

    pub(crate) fn toggle_popover(&mut self, key: &str, tx: &mut Tx) {
        self.popover = match self.popover.take() {
            Some(open) if open == key => None,
            _ => Some(key.to_string()),
        };
        tx.motion(self.motion().standard());
    }

    pub(crate) fn close_popover(&mut self, tx: &mut Tx) {
        if self.popover.take().is_some() {
            tx.motion(self.motion().standard());
        }
    }

    pub(crate) fn next_request(&mut self) -> RequestId {
        let window = u64::from(self.window_id) << crate::shell::WINDOW_SHIFT;
        let id = RequestId::new(window | self.next_request_id);
        self.next_request_id =
            ((self.next_request_id + 1) & ((1 << crate::shell::WINDOW_SHIFT) - 1)).max(1);
        id
    }

    fn peek_request(&self) -> u64 {
        u64::from(self.window_id) << crate::shell::WINDOW_SHIFT | self.next_request_id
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
        #[cfg(windows)]
        let command = self.with_paths_of_windows(command);
        let _ = self.engine.send(command);
    }

    /// The engine knows only paths with a drive letter on Windows. Without this it
    /// would refuse the whole answer, and the page would wait for one forever.
    #[cfg(windows)]
    fn with_paths_of_windows(&mut self, mut command: EngineCommand) -> EngineCommand {
        let given = match &command {
            EngineCommand::AnswerFilePicker { paths, .. } => paths.len(),
            EngineCommand::AnswerDownloadPath { path, .. } => usize::from(path.is_some()),
            _ => return command,
        };
        let kept = match &mut command {
            EngineCommand::AnswerFilePicker { paths, .. } => {
                *paths = paths.iter().filter_map(|path| drive_path(path)).collect();
                paths.len()
            }
            EngineCommand::AnswerDownloadPath { path, .. } => {
                *path = path.as_deref().and_then(drive_path);
                usize::from(path.is_some())
            }
            _ => given,
        };
        if kept < given {
            self.notify(Notice::new(
                "Solene can't use a network folder yet. Give it a drive letter first.",
            ));
        }
        command
    }

    fn command_failed(&mut self, tab: TabId, kind: PendingKind, error: EngineError) {
        if kind == PendingKind::CreateView {
            self.drop_waiting_for_view(tab);
        }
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
        let event = match self.take_answer(event) {
            Ok(()) => return true,
            Err(event) => event,
        };
        if crate::parts::privacy::intercept(self, &event) {
            return true;
        }
        crate::parts::event(self, &event) | self.handle_event(event)
    }

    fn handle_event(&mut self, event: EngineEvent) -> bool {
        match event {
            EngineEvent::Reply { request_id, reply } => self.handle_reply(request_id, reply),
            EngineEvent::LoadStarted { view_id, url } => {
                if is_solene_scheme(&url) {
                    return false;
                }
                let prompts_changed = self.prune_view_prompts(view_id);
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return prompts_changed;
                };
                self.user_action_at.remove(&tab_id);
                let page = self.page_mut(view_id);
                page.icon = None;
                page.icon_color = None;
                page.theme_color = None;
                page.hovered_link = None;
                page.picker = None;
                page.login_field = None;
                let load = if is_new_tab_url(&url) {
                    LoadState::NewTab
                } else {
                    LoadState::Loading { progress: None }
                };
                self.on_page_moved(tab_id, view_id, Some(url), Some(load));
                true
            }
            EngineEvent::UrlChanged { view_id, url } => {
                if is_solene_scheme(&url) {
                    return false;
                }
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                self.on_page_moved(tab_id, view_id, Some(url), None)
            }
            EngineEvent::TitleChanged { view_id, title } => {
                // A page without a title has its address for one.
                self.on_page_title(view_id, extension_url::shown_in(&title))
            }
            EngineEvent::LoadProgress { view_id, progress } => {
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                let loading = self
                    .browser
                    .tab(tab_id)
                    .is_some_and(|tab| tab.trail.shows_web());
                if !loading {
                    return false;
                }
                let load = |s: &Self| s.browser.tab(tab_id).map(|tab| tab.navigation.load.clone());
                let before = load(self);
                self.browser.set_progress(tab_id, progress) && load(self) != before
            }
            EngineEvent::HistoryChanged {
                view_id,
                position,
                length,
                ..
            } => {
                let Some(tab) = self
                    .tab_for_view(view_id)
                    .and_then(|tab| self.browser.tab_mut(tab))
                else {
                    return false;
                };
                tab.trail.moved(position, length);
                let before = tab.navigation.clone();
                tab.sync_history_flags();
                let changed = before != tab.navigation;
                self.session.snapshots_due.insert(view_id);
                changed
            }
            EngineEvent::LoadFinished { view_id, url } => {
                if is_solene_scheme(&url) {
                    return false;
                }
                let Some(tab_id) = self.tab_for_view(view_id) else {
                    return false;
                };
                self.session.snapshots_due.insert(view_id);
                self.run_waiting_for_view(tab_id, view_id);
                self.record_visit(tab_id, &url);
                if let Some(tab) = self.browser.tab_mut(tab_id) {
                    tab.trail.arrived(&url);
                }
                self.on_page_moved(tab_id, view_id, Some(url), Some(LoadState::Loaded))
            }
            EngineEvent::LoadFailed {
                view_id,
                url,
                message,
            } => self.on_load_failed(view_id, url, message),
            EngineEvent::Crashed { view_id, reason } => {
                let pruned = self.prune_view_dialogs(view_id);
                let prompts = self.prune_view_prompts(view_id);
                self.pages.remove(&view_id);
                self.surfaces.remove(&view_id);
                self.gpu.fallback_views.remove(&view_id);
                self.find_zoom.zoom_by_view.remove(&view_id);
                self.view_ime.remove(&view_id);
                self.view_cursors.remove(&view_id);
                pruned | prompts | self.on_crashed(view_id, reason)
            }
            EngineEvent::ViewClosed { view_id } => {
                let pruned = self.prune_view_dialogs(view_id);
                let prompts = self.prune_view_prompts(view_id);
                let had_pointer = self.page_pointer_view == Some(view_id);
                if self.page_pointer_view == Some(view_id) {
                    if self.page_buttons.bits() != 0 {
                        self.page_pointer_canceled = true;
                    }
                    self.page_buttons = MouseButtons::default();
                    self.page_pointer_view = None;
                }
                self.pages.remove(&view_id);
                self.surfaces.remove(&view_id);
                self.gpu.fallback_views.remove(&view_id);
                self.find_zoom.zoom_by_view.remove(&view_id);
                self.view_visible.remove(&view_id);
                self.view_focus.remove(&view_id);
                self.view_viewports.remove(&view_id);
                self.view_cursors.remove(&view_id);
                self.view_ime.remove(&view_id);
                self.held_page_keys.retain(|key| key.view_id != view_id);
                self.extensions.aux_input.remove(&view_id);
                if self.extensions.focused_aux_view == Some(view_id) {
                    self.extensions.focused_aux_view = None;
                }
                let changed = if let Some(tab_id) = self.tab_for_view(view_id) {
                    self.popup_page_closed(tab_id);
                    let changed = self.browser.set_view(tab_id, None);
                    self.sync_view_state();
                    self.maybe_send_extension_window_report();
                    changed
                } else {
                    false
                };
                pruned | prompts | had_pointer | changed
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
                trusted,
            } => self.on_popup_requested(popup_id, opener, url, activate, is_popup, trusted),
            EngineEvent::TabActivationRequested { view_id } => match self.tab_for_view(view_id) {
                Some(tab) => {
                    self.select_tab(tab);
                    true
                }
                None => false,
            },
            EngineEvent::CursorChanged { view_id, cursor } => {
                let mapped = input_map::cursor_from_engine(cursor);
                let active = self.visible_views().contains(&view_id)
                    || self.extensions.focused_aux_view == Some(view_id);
                let changed = active && self.view_cursors.get(&view_id) != Some(&mapped);
                self.view_cursors.insert(view_id, mapped);
                changed
            }
            EngineEvent::InputMethodStateChanged { view_id, state } => {
                let next = PageImeState {
                    enabled: state.enabled,
                    caret_rect: state.caret_rect,
                };
                let active = self.active_view() == Some(view_id)
                    || self.extensions.focused_aux_view == Some(view_id);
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
            EngineEvent::DialogWithdrawn { view_id } => self.prune_view_dialogs(view_id),
            EngineEvent::FilePickerWithdrawn { view_id } => {
                crate::parts::downloads::forget_files(self, view_id)
            }
            EngineEvent::ClipboardReadRequested { read_id, view_id } => {
                self.on_clipboard_read_requested(read_id, view_id)
            }
            // `parts::tools` has seen these.
            EngineEvent::FindInPageResult { .. } | EngineEvent::ContextMenuRequested(_) => false,
            EngineEvent::ZoomChanged { view_id, zoom } => self.on_zoom_changed(view_id, zoom),
            EngineEvent::PermissionRequested(request) => self.on_permission_requested(request),
            EngineEvent::PermissionCanceled {
                permission_id,
                view_id,
            } => self.on_permission_canceled(permission_id, view_id),
            EngineEvent::AuthenticationRequested(request) => {
                self.on_authentication_requested(request)
            }
            EngineEvent::AuthenticationCanceled { auth_id, view_id } => {
                self.on_authentication_canceled(auth_id, view_id)
            }
            EngineEvent::FilePickerRequested(request) => {
                crate::parts::downloads::ask_files(self, request)
            }
            EngineEvent::DownloadPathRequested {
                path_id,
                suggested_path,
            } => crate::parts::downloads::ask_path(self, path_id, suggested_path),
            EngineEvent::DownloadChanged { change, download } => {
                self.on_download_changed(change, download)
            }
            // The history on screen comes from Solene's own store.
            EngineEvent::HistoryListResult { .. } => false,
            EngineEvent::AutocompleteResults {
                request_id,
                entries,
            } => self.on_autocomplete_results(request_id, entries),
            EngineEvent::ExtensionsChanged { .. } => self.on_extensions_changed(),
            EngineEvent::ExtensionsState { request_id, json } => {
                self.on_extensions_state(request_id, json)
            }
            EngineEvent::ExtensionInstallPrompt { prompt_id, json } => {
                self.on_extension_install_prompt(prompt_id, json)
            }
            EngineEvent::ExtensionPermissionPrompt { prompt_id, json } => {
                self.on_extension_permission_prompt(prompt_id, json)
            }
            EngineEvent::ExtensionPermissionClosed { prompt_id } => {
                self.on_extension_permission_closed(prompt_id)
            }
            EngineEvent::ExtensionNotice { title, text } => self.on_extension_notice(title, text),
            EngineEvent::ExtensionWindowRequest { request_id, json } => {
                self.on_extension_window_request(request_id, json)
            }
            other @ (EngineEvent::VideoWindowOpened { .. }
            | EngineEvent::VideoWindowResized { .. }) => self.on_video_event(other),
            other @ (EngineEvent::FaviconChanged { .. }
            | EngineEvent::IndicatorsChanged { .. }
            | EngineEvent::MediaChanged(_)
            | EngineEvent::LinkHovered { .. }
            | EngineEvent::TooltipChanged { .. }
            | EngineEvent::ThemeColorChanged { .. }
            | EngineEvent::FullscreenChanged { .. }
            | EngineEvent::SelectRequested(_)
            | EngineEvent::ColorRequested { .. }
            | EngineEvent::DateRequested(_)
            | EngineEvent::PickerClosed { .. }
            | EngineEvent::PrintRequested { .. }
            | EngineEvent::LocationRequested
            | EngineEvent::NotificationShown(_)
            | EngineEvent::NotificationClosed { .. }
            | EngineEvent::ExternalLinkRequested { .. }
            | EngineEvent::LoginFieldFocused(_)
            | EngineEvent::LoginFieldBlurred { .. }
            | EngineEvent::LoginSubmitted(_)
            | EngineEvent::PageBlockedChanged { .. }
            | EngineEvent::RequestsBlocked { .. }) => self.on_page_event(other),
            // Answers that nobody waits for any more.
            EngineEvent::ScreenshotReady { .. }
            | EngineEvent::ThumbnailReady { .. }
            | EngineEvent::PageSource { .. }
            | EngineEvent::ScriptResult { .. }
            | EngineEvent::ViewHistory { .. }
            | EngineEvent::ViewSnapshot { .. }
            | EngineEvent::SiteInfoResult { .. }
            | EngineEvent::SiteDataResult { .. }
            | EngineEvent::Fetched { .. }
            | EngineEvent::Processes { .. }
            | EngineEvent::DevTools { .. } => false,
            EngineEvent::ShutdownRequested => {
                self.send_closing_extension_window_report();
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
                    entry.map(|create| (create.viewport, create.traverse))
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
                let blank = self.is_blank_view_for(pending.tab);
                let changed = match self.browser.tab_mut(pending.tab) {
                    // It stays behind the page of Solene that the tab shows.
                    Some(tab) if blank => {
                        tab.view = Some(view_id);
                        true
                    }
                    _ => self.browser.set_view(pending.tab, Some(view_id)),
                };
                if let Some((viewport, delta)) = created_viewport {
                    self.view_viewports.insert(view_id, viewport);
                    if delta != 0 {
                        self.tell(|request_id| EngineCommand::Traverse {
                            request_id,
                            view_id,
                            delta,
                        });
                    }
                }
                self.on_view_created(pending.tab, view_id);
                self.sync_view_state();
                self.maybe_send_extension_window_report();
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
                        // Earlier frames in the same batch belong to a view that
                        // closed or crashed later in the batch; mark them
                        // superseded so they are released immediately without
                        // uploading to Rune.
                        seen_later_frame.insert(*view_id);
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
        changed |= self.extensions_refresh_after_events();
        self.end_focus_wait();
        changed
    }

    fn end_focus_wait(&mut self) {
        let Some(view_id) = self.focus_waits else {
            return;
        };
        let tab = self.tab_for_view(view_id);
        let load = tab.and_then(|tab| Some(&self.browser.tab(tab)?.navigation.load));
        let is_on_its_way = matches!(load, Some(LoadState::Loading { progress })
            if progress.unwrap_or(0.0) < PAGE_IS_THERE);
        if !is_on_its_way {
            self.focus_waits = None;
            self.sync_view_state();
        }
    }

    pub(crate) fn tab_for_view(&self, view_id: ViewId) -> Option<TabId> {
        self.browser
            .tabs
            .iter()
            .find(|tab| tab.view == Some(view_id))
            .map(|tab| tab.id)
    }

    pub(crate) fn sync_focus(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        let observed = tx.focused().map(str::to_owned);
        match observed {
            Some(key) => {
                if self.focused_key.as_deref() != Some(key.as_str()) {
                    self.focused_key = Some(key);
                    changed = true;
                }
            }
            None => changed = self.focused_key.take().is_some(),
        }
        if changed {
            self.on_address_focus(self.focused_key.as_deref() == Some("address-input"), tx);
        }
        let page_focused = self.focused_key.as_deref() == Some("page-surface");
        if self.set_page_focused(page_focused) {
            changed = true;
        }
        if self.sync_extension_aux_focus() {
            changed = true;
        }
        changed
    }

    pub(crate) fn finish_poll(&mut self, t: f64, tx: &mut Tx) -> bool {
        let mut changed = self.sync_focus(tx);
        changed |= self.sync_presentation_gpu();
        changed |= self.drain_frame_callbacks();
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
        let scheme = self.desired_color_scheme();
        if scheme != self.applied_scheme {
            self.applied_scheme = scheme;
            tx.set_color_scheme(scheme);
            changed = true;
        }
        if t >= self.next_config_check {
            self.next_config_check = t + CONFIG_POLL_INTERVAL;
            let result = self.config_store.reload_if_changed();
            changed |= self.apply_config_reload(result);
            // A hidden window looks again when it comes back.
            if self.window_visible {
                tx.wake_after(Duration::from_secs_f64(CONFIG_POLL_INTERVAL));
            }
        }
        if let Some(full) = self.window_fullscreen_wanted.take() {
            tx.set_full_screen(self.window_full_for_page(full));
        }
        changed |= self.sync_transparency(tx);
        changed |= self.session_tick(t);
        changed |= self.poll_notices(t, tx);
        changed |= crate::parts::poll(self, t, tx);
        changed |= self.extensions_poll();
        changed
    }

    pub(crate) fn effective_sidebar_width(&self) -> f32 {
        if self.config.layout.collapsed {
            SIDEBAR_COLLAPSED
        } else {
            self.sidebar_width_override
                .unwrap_or(clamp_sidebar_width(self.config.layout.sidebar_width as f32))
        }
    }

    /// What the sidebar looks like now. The layout keeps
    /// [`State::effective_sidebar_width`] until the grip is let go.
    pub(crate) fn drawn_sidebar_width(&self) -> f32 {
        let live = self.parts.tabs.live_width;
        live.unwrap_or_else(|| self.effective_sidebar_width())
    }
}
