//! Several windows, one engine.
//!
//! Every window is a full [`State`]. They share the engine through [`Hub`],
//! which hands each window the events of its own pages. Rune sees one app state,
//! [`Shell`], and [`on`], [`on1`] and [`edit`] take a handler to the window it
//! ran in.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rune::{ClipboardContent, Cx, Drag, El, Ime, KeyEvent, TextEdit, Tx, Waker};
use solene_core::{TabId, ViewId};
use solene_engine::{
    BufferRecycler, Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent,
    WakeCallback,
};
use solene_store::SessionWindow;

use crate::state::{ExtensionWindowRequestData, State, window_of_key};

pub(crate) const MAIN: &str = "main";

/// Request ids carry their window in the top bits, so a reply finds its way
/// back without a table.
pub(crate) const WINDOW_SHIFT: u32 = 40;
/// The same for the windows that extensions see. Their numbers fit in 32 bits.
pub(crate) const EXTENSION_WINDOW_SHIFT: u32 = 20;

pub(crate) struct Shell {
    windows: Vec<(String, State)>,
    focused: usize,
    opened: u32,
    waker: Option<Waker>,
}

impl From<State> for Shell {
    fn from(state: State) -> Self {
        Self {
            windows: vec![(MAIN.to_string(), state)],
            focused: 0,
            opened: 0,
            waker: None,
        }
    }
}

/// The window that has the keyboard.
impl Deref for Shell {
    type Target = State;
    fn deref(&self) -> &State {
        &self.windows[self.focused].1
    }
}

impl DerefMut for Shell {
    fn deref_mut(&mut self) -> &mut State {
        &mut self.windows[self.focused].1
    }
}

impl Shell {
    fn index(&self, key: Option<&str>) -> usize {
        key.and_then(|key| self.windows.iter().position(|(name, _)| name == key))
            .unwrap_or(self.focused)
    }

    pub(crate) fn window(&self, key: Option<&str>) -> &State {
        &self.windows[self.index(key)].1
    }

    pub(crate) fn window_mut(&mut self, key: Option<&str>) -> &mut State {
        let index = self.index(key);
        &mut self.windows[index].1
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.windows.len()
    }

    #[cfg(test)]
    pub(crate) fn states(&mut self) -> impl Iterator<Item = (&str, &mut State)> {
        self.windows
            .iter_mut()
            .map(|(key, state)| (key.as_str(), state))
    }

    pub(crate) fn add(&mut self, key: String, state: State) {
        let takes_over = state.has_tab_strip();
        self.windows.push((key, state));
        if takes_over {
            self.focused = self.windows.len() - 1;
        }
    }

    fn has_tabs(&self, at: usize) -> bool {
        self.windows[at].1.has_tab_strip()
    }

    /// The window for links from other apps, by its key.
    pub(crate) fn front_with_tabs(&mut self) -> (&str, &mut State) {
        let with_tabs = (0..self.windows.len()).find(|at| self.has_tabs(*at));
        let front = Some(self.focused).filter(|at| self.has_tabs(*at));
        let (key, state) = &mut self.windows[front.or(with_tabs).unwrap_or(0)];
        (key, state)
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<State> {
        if self.windows.len() == 1 {
            return None;
        }
        let at = self.windows.iter().position(|(name, _)| name == key)?;
        let (_, state) = self.windows.remove(at);
        if self.focused >= at && self.focused > 0 {
            self.focused -= 1;
        }
        if !self.has_tabs(self.focused)
            && let Some(at) = (0..self.windows.len()).find(|at| self.has_tabs(*at))
        {
            self.focused = at;
        }
        Some(state)
    }

    pub(crate) fn focus(&mut self, key: Option<&str>) {
        let at = self.index(key);
        // A popup has text fields, for its questions and the search in its page.
        if !self.windows[at].1.is_video_window() {
            self.focused = at;
        }
    }

    pub(crate) fn move_tab(&mut self, from: &str, to: &str, tab: TabId) -> Option<TabId> {
        let find = |key: &str| self.windows.iter().position(|(name, _)| name == key);
        let (Some(from), Some(to)) = (find(from), find(to)) else {
            return None;
        };
        if from == to {
            return None;
        }
        let moved = self.windows[from].1.detach_tab(tab)?;
        let hub = self.windows[to].1.hub.clone();
        Some(self.windows[to].1.attach_tab(moved, hub.as_deref()))
    }
}

/// A handler for the window it ran in.
pub(crate) fn on<R: 'static>(
    f: impl Fn(&mut State, &mut Tx) -> R + 'static,
) -> impl Fn(&mut Shell, &mut Tx) -> R + 'static {
    move |shell, tx| {
        let index = shell.index(tx.window_key());
        f(&mut shell.windows[index].1, tx)
    }
}

/// [`on`] for handlers that also get a value by copy.
pub(crate) fn on1<A: 'static, R: 'static>(
    f: impl Fn(&mut State, A, &mut Tx) -> R + 'static,
) -> impl Fn(&mut Shell, A, &mut Tx) -> R + 'static {
    move |shell, value, tx| {
        let index = shell.index(tx.window_key());
        f(&mut shell.windows[index].1, value, tx)
    }
}

/// [`on`] for key handlers.
pub(crate) fn on_key<R: 'static>(
    f: impl Fn(&mut State, &KeyEvent, &mut Tx) -> R + 'static,
) -> impl Fn(&mut Shell, &KeyEvent, &mut Tx) -> R + 'static {
    move |shell, event, tx| {
        let index = shell.index(tx.window_key());
        f(&mut shell.windows[index].1, event, tx)
    }
}

/// [`on_key`] for a text field. The tab switcher, while it is up, comes first.
pub(crate) fn on_field_key(
    f: impl Fn(&mut State, &KeyEvent, &mut Tx) -> bool + 'static,
) -> impl Fn(&mut Shell, &KeyEvent, &mut Tx) -> bool + 'static {
    on_key(move |s, event, tx| crate::parts::tabs::switch_key(s, event, tx) || f(s, event, tx))
}

/// [`on`] for answers from the clipboard.
pub(crate) fn on_clipboard(
    f: impl Fn(&mut State, &ClipboardContent, &mut Tx) + 'static,
) -> impl Fn(&mut Shell, &ClipboardContent, &mut Tx) + 'static {
    move |shell, content, tx| {
        let index = shell.index(tx.window_key());
        f(&mut shell.windows[index].1, content, tx)
    }
}

/// [`on`] for one answer, such as that of a file dialog.
pub(crate) fn answer<T>(
    f: impl FnOnce(&mut State, T, &mut Tx) + 'static,
) -> impl FnOnce(&mut Shell, T, &mut Tx) + 'static {
    move |shell, value, tx| {
        let index = shell.index(tx.window_key());
        f(&mut shell.windows[index].1, value, tx)
    }
}

/// [`on`] for text from another app.
pub(crate) fn on_text(
    f: impl Fn(&mut State, &str, &mut Tx) + 'static,
) -> impl Fn(&mut Shell, &str, &mut Tx) + 'static {
    move |shell, text, tx| {
        let index = shell.index(tx.window_key());
        f(&mut shell.windows[index].1, text, tx)
    }
}

/// [`on`] for drags.
pub(crate) fn on_drag(
    f: impl Fn(&mut State, &mut Drag, &mut Tx) + 'static,
) -> impl Fn(&mut Shell, &mut Drag, &mut Tx) + 'static {
    move |shell, drag, tx| {
        let index = shell.index(tx.window_key());
        f(&mut shell.windows[index].1, drag, tx)
    }
}

/// The text a field edits. Typing always happens in the focused window.
pub(crate) fn edit(
    f: impl Fn(&mut State) -> &mut TextEdit + 'static,
) -> impl Fn(&mut Shell) -> &mut TextEdit + 'static {
    move |shell| f(shell)
}

// ---------------------------------------------------------------- hooks

pub(crate) fn setup(shell: &mut Shell, waker: Waker) {
    crate::state::setup_state(shell, waker.clone());
    shell.waker = Some(waker);
}

pub(crate) fn poll(shell: &mut Shell, t: f64, tx: &mut Tx) -> bool {
    let key = tx.window_key().map(str::to_string);
    let index = shell.index(key.as_deref());
    let mut changed = crate::state::poll_state(&mut shell.windows[index].1, t, tx);
    crate::parts::page::video::poll(&mut shell.windows[index].1, tx);
    shell.windows[index].1.poll_popup(tx);
    for ask in std::mem::take(&mut shell.windows[index].1.asks) {
        shell.answer(index, ask, tx);
        changed = true;
    }
    if shell.windows.len() > 1 || !shell.windows[index].1.other_windows.is_empty() {
        let others = shell.windows.iter().enumerate();
        shell.windows[index].1.other_windows = others
            .filter(|(at, (_, state))| *at != index && state.has_tab_strip())
            .map(|(_, (key, state))| {
                let tab = state.browser.active_tab();
                let title = tab.map_or_else(String::new, |tab| tab.title.clone());
                (key.clone(), title)
            })
            .collect();
    }
    changed
}

pub(crate) fn key(shell: &mut Shell, event: &KeyEvent, tx: &mut Tx) -> bool {
    on_key(crate::state::on_app_key)(shell, event, tx)
}

pub(crate) fn modifiers(shell: &mut Shell, mods: rune::Mods, tx: &mut Tx) {
    on1(crate::parts::tabs::modifiers)(shell, mods, tx);
}

pub(crate) fn focus(shell: &mut Shell, focused: bool, tx: &mut Tx) {
    if focused {
        let key = tx.window_key().map(str::to_string);
        shell.focus(key.as_deref());
    }
    on1(crate::state::window_focus_hook)(shell, focused, tx);
}

pub(crate) fn visibility(shell: &mut Shell, visible: bool, tx: &mut Tx) {
    on1(crate::state::window_visibility_hook)(shell, visible, tx);
}

pub(crate) fn ime(shell: &mut Shell, ime: &Ime, tx: &mut Tx) -> bool {
    let index = shell.index(tx.window_key());
    crate::state::app_ime_hook(&mut shell.windows[index].1, ime, tx)
}

pub(crate) fn clipboard(shell: &mut Shell, tx: &mut Tx) {
    on(crate::state::app_clipboard_change_hook)(shell, tx);
}

/// Only the first window hears this.
pub(crate) fn placement(shell: &mut Shell, at: rune::WindowPlacement, _tx: &mut Tx) -> bool {
    if !at.maximized && !at.full_screen && !at.minimized {
        let (x, y) = at.logical_position();
        shell
            .window_mut(Some(MAIN))
            .window_moved(x.round() as i32, y.round() as i32);
    }
    false
}

pub(crate) fn closed(shell: &mut Shell, tx: &mut Tx) {
    let key = tx.window_key().unwrap_or(MAIN).to_string();
    let at = shell.index(Some(&key));
    let others = (0..shell.windows.len()).any(|other| other != at && shell.has_tabs(other));
    // A video doesn't keep the browser open.
    if !others && (shell.has_tabs(at) || shell.windows.len() == 1) {
        shell.leave();
        tx.quit();
        return;
    }
    if let Some(mut state) = shell.remove(&key) {
        state.window_closed();
    }
}

pub(crate) fn quit(shell: &mut Shell, _tx: &mut Tx) {
    shell.leave();
    // The engine has stopped, and nothing uses the profile any more.
    rune::release_instance();
    solene_update::finish();
}

/// What a window asks of the app, because it needs more than itself.
pub(crate) enum Ask {
    Window(Open),
    /// To a window that is open, by its key.
    MoveTabs {
        tabs: Vec<TabId>,
        window: String,
    },
    /// Come to the front.
    Raise,
    /// Show the tab with this page, in whichever window it is.
    ShowPage(ViewId),
    /// What an extension wants of the window, or of tabs in several.
    Extension(Box<ExtensionWindowRequestData>),
}

/// What a new window starts with.
pub(crate) enum Open {
    Empty,
    /// From the window that asks, in this order.
    Tabs(Vec<TabId>),
    Url(String),
    Session(SessionWindow),
    /// Only the video of a page.
    Video {
        view: ViewId,
        owner: ViewId,
        size: (f32, f32),
    },
    /// As an extension asked for.
    Extension(Box<ExtensionWindowRequestData>),
}

/// The name of a window by its number.
pub(crate) fn window_name(id: u32) -> String {
    match id {
        0 => MAIN.to_string(),
        id => format!("window-{id}"),
    }
}

impl Shell {
    fn answer(&mut self, from: usize, ask: Ask, tx: &mut Tx) {
        match ask {
            Ask::Window(open) => {
                let Some(hub) = self.windows[from].1.hub.clone() else {
                    return;
                };
                self.opened += 1;
                let id = self.opened;
                let mut state = self.windows[from].1.sibling(hub.port(id), id);
                let mut video = None;
                let mut asked = None;
                match open {
                    Open::Empty => {}
                    Open::Tabs(tabs) => {
                        let from = &mut self.windows[from].1;
                        let front = from.browser.active_tab_id();
                        let mut moved = tabs
                            .into_iter()
                            .filter_map(|tab| Some((Some(tab) == front, from.detach_tab(tab)?)));
                        let Some((_, first)) = moved.next() else {
                            hub.close(id);
                            return;
                        };
                        state.adopt_only_tab(first, &hub);
                        for (was_front, tab) in moved {
                            let id = state.attach_tab(tab, Some(&hub));
                            if was_front {
                                state.select_tab(id);
                            }
                        }
                    }
                    Open::Url(url) => state.navigate_active(&url),
                    Open::Session(window) => {
                        state.extensions.comes_back = true;
                        // Nothing else may ever tell it to report to extensions.
                        state.start_extensions();
                        state.restore_window(window);
                    }
                    Open::Video { view, owner, size } => {
                        if !hub.has_view(view) {
                            // It ended before it had a window.
                            hub.close(id);
                            return;
                        }
                        state.adopt_video(view, owner, &hub);
                        video = Some(size);
                    }
                    Open::Extension(request) => {
                        let from = &mut self.windows[from].1;
                        let tab = request.tab.and_then(|view| from.tab_for_view(view));
                        let was_last = from.browser.tabs.len() == 1;
                        let moved = tab.and_then(|tab| from.detach_tab(tab));
                        if request.tab.is_some() && moved.is_none() {
                            from.reply_extension_window_request(request.id, "Unknown tab", None);
                            hub.close(id);
                            return;
                        }
                        if moved.is_some() && was_last {
                            tx.close_window();
                        }
                        state.open_for_extension(&request, moved, &hub);
                        asked = Some(request);
                    }
                }
                if let Some(waker) = &self.waker {
                    state.install_render_waker(waker.clone());
                }
                let key = window_name(id);
                let front = self.focused;
                self.add(key.clone(), state);
                if let Some(size) = video {
                    tx.open_shared_window(crate::app::video_spec(key, size));
                    return;
                }
                if let Some(request) = asked {
                    self.focused = front;
                    let state = &self.windows[self.windows.len() - 1].1;
                    tx.open_shared_window(crate::app::extension_spec(key, state, &request));
                    return;
                }
                let geometry = self.windows[self.focused].1.geometry;
                tx.open_shared_window(crate::app::window_spec(key, geometry));
            }
            Ask::Extension(request) if request.kind == "move" => {
                self.move_for_extension(from, &request, tx);
            }
            Ask::Extension(request) => self.windows[from].1.change_for_extension(&request, tx),
            Ask::Raise => tx.focus_window(self.windows[from].0.clone()),
            Ask::ShowPage(view) => {
                for (key, state) in &mut self.windows {
                    if let Some(tab) = state.tab_for_view(view) {
                        state.select_tab(tab);
                        tx.focus_window(key.clone());
                        return;
                    }
                }
            }
            Ask::MoveTabs { tabs, window } => {
                let all = self.windows[from].1.browser.tabs.len();
                let from = self.windows[from].0.clone();
                let moved: Vec<_> = tabs
                    .into_iter()
                    .filter_map(|tab| self.move_tab(&from, &window, tab))
                    .collect();
                if let Some(id) = moved.last() {
                    self.window_mut(Some(&window)).select_tab(*id);
                    tx.focus_window(window);
                }
                if moved.len() == all {
                    tx.close_window();
                }
            }
        }
    }

    /// Move tabs to other windows, each to its place there.
    fn move_for_extension(
        &mut self,
        from: usize,
        request: &ExtensionWindowRequestData,
        tx: &mut Tx,
    ) {
        let name = self.windows[from].0.clone();
        let mut left = self.windows[from].1.browser.tabs.len();
        let mut problem = "";
        for step in &request.moves {
            let to = window_name(window_of_key(step.window));
            let is_target = |(key, state): &(String, State)| *key == to && state.has_tab_strip();
            if !self.windows.iter().any(is_target) {
                problem = "Tabs can only be moved between normal windows";
                continue;
            }
            let source = &self.windows[from].1;
            let tab = step.tab.and_then(|view| source.tab_for_view(view));
            let moved = tab.and_then(|tab| self.move_tab(&name, &to, tab));
            let Some(tab) = moved else {
                problem = "Unknown tab";
                continue;
            };
            left -= 1;
            let target = self.window_mut(Some(&to));
            target.browser.move_tab(tab, step.index);
            target.extensions.pending_moved_view = step.tab;
            target.force_extension_window_report();
        }
        let source = &mut self.windows[from].1;
        source.reply_extension_window_request(request.id, problem, None);
        if left == 0 {
            tx.close_window();
        }
    }

    /// Save everything and stop the engine. Runs on every way out.
    fn leave(&mut self) {
        for (_, state) in &mut self.windows {
            state.send_closing_extension_window_report();
            state.save_session_on_exit();
            state.save_theme();
        }
        if let Some((_, state)) = self.windows.iter_mut().find(|(_, s)| s.has_tab_strip()) {
            crate::parts::privacy::on_exit(state);
        }
        for (_, state) in &mut self.windows {
            let _ = state.engine.shutdown();
        }
    }
}

pub(crate) fn view(shell: &Shell, cx: &mut Cx<Shell>) -> El {
    let key = cx.window_key().map(str::to_string);
    crate::view::view(shell.window(key.as_deref()), cx)
}

// ---------------------------------------------------------------- engine

#[derive(Default)]
struct Routes {
    /// Which window shows a view.
    views: HashMap<ViewId, u32>,
    queues: HashMap<u32, VecDeque<EngineEvent>>,
    /// Windows that don't want what concerns every window.
    quiet: HashSet<u32>,
    /// The window the user was in last.
    front: u32,
}

/// One engine, shared by every window.
pub(crate) struct Hub {
    engine: Box<dyn Engine>,
    routes: Mutex<Routes>,
    /// What each open window would restore.
    sessions: Mutex<BTreeMap<u32, SessionWindow>>,
    /// Windows of the last session that extensions don't know yet.
    coming_back: AtomicUsize,
}

impl Hub {
    pub(crate) fn new(engine: Box<dyn Engine>) -> Arc<Self> {
        Arc::new(Self {
            engine,
            routes: Mutex::default(),
            sessions: Mutex::default(),
            coming_back: AtomicUsize::new(0),
        })
    }

    pub(crate) fn port(self: &Arc<Self>, window: u32) -> Box<dyn Engine> {
        self.routes().queues.entry(window).or_default();
        Box::new(Port {
            hub: Arc::clone(self),
            window,
        })
    }

    /// So many more windows of the last session open now.
    pub(crate) fn expect_windows(&self, count: usize) {
        self.coming_back.fetch_add(count, Ordering::Relaxed);
    }

    pub(crate) fn expected_window_came(&self) {
        let _ = self
            .coming_back
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                count.checked_sub(1)
            });
    }

    pub(crate) fn expects_windows(&self) -> bool {
        self.coming_back.load(Ordering::Relaxed) > 0
    }

    pub(crate) fn close(&self, window: u32) {
        let mut routes = self.routes();
        routes.queues.remove(&window);
        routes.quiet.remove(&window);
        routes.views.retain(|_, owner| *owner != window);
    }

    fn has_view(&self, view: ViewId) -> bool {
        self.routes().views.contains_key(&view)
    }

    /// Leave a window out of what concerns every window.
    pub(crate) fn hear_only_own_views(&self, window: u32) {
        self.routes().quiet.insert(window);
    }

    /// The window with tabs that the user was in last.
    pub(crate) fn front_window(&self) -> Option<u32> {
        self.routes().front()
    }

    pub(crate) fn came_to_front(&self, window: u32) {
        let mut routes = self.routes();
        if !routes.quiet.contains(&window) {
            routes.front = window;
        }
    }

    pub(crate) fn move_view(&self, view: ViewId, window: u32) {
        self.routes().views.insert(view, window);
    }

    /// Update or drop one window and get all of them, to save together.
    pub(crate) fn session(&self, window: u32, now: Option<SessionWindow>) -> Vec<SessionWindow> {
        let mut all = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        match now {
            Some(now) => all.insert(window, now),
            None => all.remove(&window),
        };
        all.values().cloned().collect()
    }

    fn routes(&self) -> MutexGuard<'_, Routes> {
        self.routes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Take everything the engine has and sort it by window.
    fn sort(&self, max: usize) {
        let events = self.engine.drain_events(max);
        if events.is_empty() {
            return;
        }
        let mut routes = self.routes();
        for event in events {
            routes.deliver(event);
        }
    }
}

impl Routes {
    /// The one window that does what an extension asks for.
    fn window_for_request(&self, json: &str) -> Option<u32> {
        let request = crate::state::parse_extension_window_request(json)?;
        let moved = request.moves.iter().find_map(|step| step.tab);
        let tab = request.tab.or(moved);
        let shown_in = tab.and_then(|view| self.views.get(&view).copied());
        let named = (request.window != 0).then_some(window_of_key(request.window));
        shown_in.or(named)
    }

    /// The window the user is in, or any when that one is gone.
    fn front(&self) -> Option<u32> {
        let mut open = self.queues.keys().filter(|id| !self.quiet.contains(id));
        let is_open = self.queues.contains_key(&self.front) && !self.quiet.contains(&self.front);
        is_open
            .then_some(self.front)
            .or_else(|| open.next().copied())
    }

    fn deliver(&mut self, event: EngineEvent) {
        use solene_engine::EngineReply;
        let owner = event
            .request_id()
            .map(|id| (id.get() >> WINDOW_SHIFT) as u32)
            .or_else(|| {
                event
                    .view_id()
                    .and_then(|view| self.views.get(&view).copied())
            });
        let owner = match &event {
            EngineEvent::ExtensionWindowRequest { json, .. } => self
                .window_for_request(json)
                .filter(|window| self.queues.contains_key(window))
                .or_else(|| self.front()),
            // Two windows can't both take it.
            EngineEvent::PopupRequested { .. } => owner.or_else(|| self.front()),
            _ => owner,
        };
        if let EngineEvent::Reply {
            reply: Ok(EngineReply::ViewCreated { view_id }),
            ..
        } = &event
            && let Some(owner) = owner
        {
            self.views.insert(*view_id, owner);
        }
        // Until it has a window, the page it came from takes what it says.
        if let EngineEvent::VideoWindowOpened { video, .. } = &event
            && let Some(owner) = owner
        {
            self.views.insert(*video, owner);
        }
        if let EngineEvent::ViewClosed { view_id } = &event {
            self.views.remove(view_id);
        }
        if let Some(queue) = owner.and_then(|owner| self.queues.get_mut(&owner)) {
            queue.push_back(event);
            return;
        }
        // Nobody's page: downloads, extensions and history concern every window.
        let quiet = &self.quiet;
        let mut others: Vec<_> = self
            .queues
            .iter_mut()
            .filter(|(window, _)| !quiet.contains(window))
            .map(|(_, queue)| queue)
            .collect();
        let Some(last) = others.pop() else { return };
        for queue in others {
            if let Some(copy) = event.try_clone() {
                queue.push_back(copy);
            }
        }
        last.push_back(event);
    }
}

struct Port {
    hub: Arc<Hub>,
    window: u32,
}

impl Engine for Port {
    fn capabilities(&self) -> EngineCapabilities {
        self.hub.engine.capabilities()
    }

    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
        self.hub.engine.send(command)
    }

    fn poll_event(&self) -> Option<EngineEvent> {
        self.drain_events(1).pop()
    }

    fn drain_events(&self, max: usize) -> Vec<EngineEvent> {
        self.hub.sort(max);
        let mut routes = self.hub.routes();
        let Some(queue) = routes.queues.get_mut(&self.window) else {
            return Vec::new();
        };
        let take = queue.len().min(max);
        queue.drain(..take).collect()
    }

    fn set_wake_callback(&self, callback: Option<WakeCallback>) {
        self.hub.engine.set_wake_callback(callback);
    }

    fn cpu_buffer_recycler(&self) -> Option<BufferRecycler> {
        self.hub.engine.cpu_buffer_recycler()
    }

    /// Closing one window leaves the engine to the others; the app shuts it
    /// down when it ends.
    fn shutdown(&self) -> Result<(), EngineError> {
        let mut routes = self.hub.routes();
        routes.queues.remove(&self.window);
        let last = routes.queues.is_empty();
        drop(routes);
        if last {
            self.hub.engine.shutdown()
        } else {
            Ok(())
        }
    }
}
