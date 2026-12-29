//! Session restore, reopen closed tab, history and bookmark pages.
//! Owned by the phase 3 session/history/bookmarks builder.

use super::*;
use solene_core::Trail;
use solene_engine::HistoryEntry;
use solene_store::{SessionTab, SessionWindow};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct SessionUi {
    saved: Option<SessionWindow>,
    save_at: Option<f64>,
    /// Views whose kept state is older than the page.
    pub(super) snapshots_due: HashSet<ViewId>,
    snapshots_at: Option<f64>,
    /// The tab whose next page came from the address bar.
    pub(super) typed: Option<(TabId, String)>,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Read a UTF-8 regular file up to `max_bytes`, rejecting special files (like
/// `/dev/zero` or FIFOs) and oversized files before loading them into memory.
pub(crate) fn read_regular_file_limited(path: &Path, max_bytes: u64) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let meta = file.metadata().map_err(|error| error.to_string())?;
    if !meta.file_type().is_file() {
        return Err("not a regular file".to_string());
    }
    if meta.len() > max_bytes {
        return Err(format!("file exceeds the {max_bytes}-byte limit"));
    }
    let mut bytes = Vec::with_capacity(meta.len().min(64 * 1024) as usize);
    file.take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > max_bytes {
        return Err(format!("file exceeds the {max_bytes}-byte limit"));
    }
    String::from_utf8(bytes).map_err(|_| "file is not valid UTF-8".to_string())
}

/// Expand a leading `~/` (or bare `~`) against `$HOME`.
pub(crate) fn expand_user_path(input: &str) -> PathBuf {
    let trimmed = input.trim();
    if trimmed == "~" {
        if let Some(home) = home_dir() {
            return home;
        }
    } else if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

/// A tab's trail and the engine's state of its page in one piece.
fn pack(trail: &Trail, snapshot: Option<&[u8]>) -> Option<Arc<[u8]>> {
    let mut trail = serde_json::to_vec(trail).ok()?;
    let mut bytes = u32::try_from(trail.len()).ok()?.to_le_bytes().to_vec();
    bytes.append(&mut trail);
    bytes.extend_from_slice(snapshot.unwrap_or_default());
    Some(bytes.into())
}

fn unpack(bytes: &[u8]) -> Option<(Trail, Option<Arc<[u8]>>)> {
    let (length, rest) = bytes.split_first_chunk::<4>()?;
    let (trail, snapshot) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    let trail: Trail = serde_json::from_slice(trail).ok()?;
    let snapshot = (!snapshot.is_empty()).then(|| snapshot.into());
    trail.is_valid().then_some((trail, snapshot))
}

impl State {
    fn session_tab(&self, tab: &TabState) -> SessionTab {
        SessionTab {
            id: tab.id.get(),
            url: tab.url.clone(),
            title: tab.title.clone(),
            pinned: tab.pinned,
            group: tab.group,
            last_active: tab.last_active,
            muted: tab.muted,
            scroll: (0.0, 0.0),
            history: pack(&tab.trail, tab.snapshot.as_deref()),
        }
    }

    pub(crate) fn session_window(&self) -> SessionWindow {
        let tabs: Vec<_> = self
            .browser
            .tabs
            .iter()
            // The source of a page is only kept in memory.
            .filter(|tab| !tab.private && !tab.url.starts_with("solene://source"))
            .collect();
        SessionWindow {
            id: u64::from(self.window_id),
            geometry: self.geometry,
            active: tabs
                .iter()
                .position(|tab| Some(tab.id) == self.browser.active_tab_id())
                .unwrap_or(0),
            splits: self
                .splits()
                .filter(|split| {
                    let kept = |id: &u64| tabs.iter().any(|tab| tab.id.get() == *id);
                    split.tabs.iter().all(kept)
                })
                .collect(),
            tabs: tabs.into_iter().map(|tab| self.session_tab(tab)).collect(),
        }
    }

    pub(crate) fn restored_tab(&mut self, saved: SessionTab) -> TabId {
        let id = self.browser.new_tab(saved.url, saved.title);
        let private = self.private_window;
        if let Some(tab) = self.browser.tab_mut(id) {
            tab.private = private;
            tab.pinned = saved.pinned;
            tab.group = saved.group.filter(|_| !saved.pinned);
            tab.muted = saved.muted;
            tab.last_active = saved.last_active;
            if let Some((trail, snapshot)) = saved.history.as_deref().and_then(unpack) {
                tab.trail = trail;
                tab.snapshot = snapshot;
                if tab.snapshot.is_none() {
                    tab.trail.forget_engine_entries();
                }
            }
            tab.sync_history_flags();
        }
        id
    }

    /// Open what was open last time. The other windows come back through
    /// [`crate::shell::Ask`].
    pub(crate) fn restore_session_on_start(&mut self) {
        if self.private_window || self.config.text("general.startup") != "restore" {
            return;
        }
        let mut windows = self.store.session().previous().to_vec();
        windows.retain(|window| !window.tabs.is_empty());
        let mut windows = windows.into_iter();
        if let Some(first) = windows.next() {
            self.restore_window(first);
        }
        for window in windows {
            self.ask(crate::shell::Ask::Window(crate::shell::Open::Session(
                window,
            )));
        }
    }

    pub(crate) fn restore_window(&mut self, window: SessionWindow) {
        self.geometry = window.geometry.or(self.geometry);
        self.browser.tabs.clear();
        self.browser.active_tab = None;
        let active = window.active.min(window.tabs.len().saturating_sub(1));
        let saved_ids: Vec<_> = window.tabs.iter().map(|tab| tab.id).collect();
        let ids: Vec<_> = window
            .tabs
            .into_iter()
            .map(|tab| self.restored_tab(tab))
            .collect();
        for split in window.splits {
            let now = |id| saved_ids.iter().position(|saved| *saved == id);
            if let [Some(left), Some(right)] = split.tabs.map(now) {
                self.restore_split([ids[left], ids[right]], split.share);
            }
        }
        if let Some(id) = ids.get(active) {
            self.select_tab(*id);
            if let Some(tab) = self
                .browser
                .active_tab()
                .filter(|tab| !tab.trail.shows_web())
            {
                let url = tab.url.clone();
                self.prepare_internal_page(&url);
            }
        }
    }

    pub(crate) fn save_session_on_exit(&mut self) {
        if self.private_window {
            return;
        }
        self.save_session(self.session_window());
        self.store.flush();
    }

    fn save_session(&mut self, window: SessionWindow) {
        self.session.saved = Some(window.clone());
        self.session.save_at = None;
        let windows = match &self.hub {
            Some(hub) => hub.session(self.window_id, Some(window)),
            None => vec![window],
        };
        self.store.session().save(windows);
    }

    pub(crate) fn session_tick(&mut self, t: f64) -> bool {
        if self.private_window {
            return false;
        }
        self.refresh_snapshots(t);
        match self.session.save_at {
            None => {
                let window = self.session_window();
                if self.session.saved.as_ref() != Some(&window) {
                    self.session.save_at = Some(t + 1.0);
                }
            }
            Some(at) if t >= at => self.save_session(self.session_window()),
            Some(_) => {}
        }
        false
    }

    /// Ask the engine for the state of pages that moved, a little later so
    /// that a chain of redirects costs one question.
    fn refresh_snapshots(&mut self, t: f64) {
        if self.session.snapshots_due.is_empty() {
            return;
        }
        if t < *self.session.snapshots_at.get_or_insert(t + 1.5) {
            return;
        }
        self.session.snapshots_at = None;
        for view_id in std::mem::take(&mut self.session.snapshots_due) {
            if self.tab_for_view(view_id).is_some() {
                self.take_snapshot(view_id, |_, _| {});
            }
        }
    }

    /// Keep the state of a page in its tab, then go on.
    pub(crate) fn take_snapshot(
        &mut self,
        view_id: ViewId,
        then: impl FnOnce(&mut State, bool) + 'static,
    ) {
        self.query(
            |request_id| EngineCommand::SnapshotView {
                request_id,
                view_id,
            },
            move |s, event| {
                let state = match event {
                    EngineEvent::ViewSnapshot { state, .. } if !state.is_empty() => state,
                    _ => return then(s, false),
                };
                if let Some(id) = s.tab_for_view(view_id)
                    && let Some(tab) = s.browser.tab_mut(id)
                {
                    tab.snapshot = Some(state.into());
                }
                then(s, true);
            },
        );
    }

    /// Free the memory of a tab in the background. It loads again, where it
    /// was, when it is selected.
    ///
    /// Without `unsaved` it stays awake when its state can't be saved, so
    /// nothing typed is lost.
    pub(crate) fn put_to_sleep(&mut self, id: TabId, unsaved: bool) {
        let Some(view_id) = self
            .browser
            .tab(id)
            .filter(|_| !self.visible_tabs().contains(&id))
            .and_then(|tab| tab.view)
        else {
            return;
        };
        self.take_snapshot(view_id, move |s, saved| {
            if !saved && !unsaved {
                return;
            }
            // The user can have come back to it, or closed it, by now.
            if s.visible_tabs().contains(&id) || s.tab_for_view(view_id) != Some(id) {
                return;
            }
            s.browser.set_view(id, None);
            if let Some(tab) = s.browser.tab_mut(id) {
                if tab.snapshot.is_none() {
                    tab.trail.forget_engine_entries();
                }
                tab.navigation.load = LoadState::Loaded;
                tab.sync_history_flags();
            }
            s.forget_view(view_id);
            s.tell(|request_id| EngineCommand::CloseView {
                request_id,
                view_id,
            });
            s.maybe_send_extension_window_report();
        });
    }

    pub(super) fn remember_closed_tab(&mut self, id: TabId) {
        let Some(index) = self.browser.index_of(id) else {
            return;
        };
        let tab = &self.browser.tabs[index];
        if tab.is_new_tab() && !tab.trail.has_web() {
            return;
        }
        let item = solene_store::ClosedItem::Tab {
            tab: self.session_tab(tab),
            window: u64::from(self.window_id),
            index,
        };
        self.store.closed().push(item);
    }

    pub(super) fn remember_closed_window(&mut self) {
        let window = self.session_window();
        if !self.private_window && window.tabs.iter().any(|tab| !is_new_tab_url(&tab.url)) {
            self.store
                .closed()
                .push(solene_store::ClosedItem::Window(window));
        }
        if let Some(hub) = &self.hub {
            let rest = hub.session(self.window_id, None);
            self.store.session().save(rest);
        }
    }

    /// Bring back one closed tab or window, the last one without an id.
    pub(crate) fn reopen_closed(&mut self, id: Option<i64>) {
        match self.store.closed().take(id).map(|entry| entry.item) {
            None => {}
            Some(solene_store::ClosedItem::Window(window)) => {
                self.ask(crate::shell::Ask::Window(crate::shell::Open::Session(
                    window,
                )));
            }
            Some(solene_store::ClosedItem::Tab { tab, window, index }) => {
                self.release_page_input();
                let id = self.restored_tab(tab);
                if window == u64::from(self.window_id) {
                    self.browser.move_tab(id, index);
                }
                self.select_tab(id);
            }
        }
    }

    /// Prepare state and kick off engine work when an internal `solene://`
    /// page becomes the active tab, whether via menu action or address bar.
    pub(crate) fn prepare_internal_page(&mut self, url: &str) {
        if url.starts_with("solene://downloads") {
            crate::parts::downloads::shown(self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::next_test_id;
    use solene_core::ConfigStore;
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };
    use std::collections::VecDeque;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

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

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "solene-session-test-{}-{name}-{}",
                std::process::id(),
                next_test_id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn state_in(dir: &Path) -> (State, CommandLog, EventQueue) {
        let (engine, commands, events) = FakeEngine::new();
        let state = State::new_with_data_dir(
            Box::new(engine),
            ConfigStore::new(dir.join("config.toml")),
            Some(dir.to_path_buf()),
        );
        (state, commands, events)
    }

    fn saved_session(dir: &Path, tabs: Vec<SessionTab>, active: usize) {
        let store = Store::open(dir);
        store.session().save(vec![SessionWindow {
            tabs,
            active,
            ..SessionWindow::default()
        }]);
        store.flush();
    }

    fn saved_tab(id: u64, url: &str, title: &str) -> SessionTab {
        SessionTab {
            id,
            url: url.to_string(),
            title: title.to_string(),
            ..SessionTab::default()
        }
    }

    fn created(commands: &CommandLog) -> Vec<String> {
        take_commands(commands)
            .into_iter()
            .filter_map(|command| match command {
                EngineCommand::CreateView { options, .. } => Some(options.url),
                _ => None,
            })
            .collect()
    }

    fn history_entry(url: &str, title: &str) -> HistoryEntry {
        HistoryEntry {
            url: url.to_string(),
            title: title.to_string(),
            visit_count: 2,
            last_visited_unix: 1_700_000_000,
        }
    }

    #[test]
    fn restore_loads_only_the_active_tab_and_the_rest_when_selected() {
        let dir = TempDir::new("lazy");
        saved_session(
            dir.path(),
            vec![
                saved_tab(1, "https://rust-lang.org/", "Rust"),
                saved_tab(2, "https://example.com/", "Example"),
                saved_tab(3, "solene://history", "History"),
            ],
            1,
        );
        let (mut state, commands, _events) = state_in(dir.path());
        let titles: Vec<_> = state
            .browser
            .tabs
            .iter()
            .map(|tab| tab.title.as_str())
            .collect();
        assert_eq!(titles, ["Rust", "Example", "History"]);
        assert_eq!(state.browser.active_tab().unwrap().title, "Example");
        assert_eq!(created(&commands), ["https://example.com/"]);

        let rust = state.browser.tabs[0].id;
        let history = state.browser.tabs[2].id;
        assert!(state.browser.tab(rust).unwrap().is_asleep());
        assert!(!state.browser.tab(history).unwrap().is_asleep());
        state.select_tab(history);
        assert_eq!(created(&commands), [""; 0]);
        state.select_tab(rust);
        assert_eq!(created(&commands), ["https://rust-lang.org/"]);
        assert_eq!(state.browser.tab(rust).unwrap().title, "Rust");
    }

    #[test]
    fn a_session_comes_back_with_pins_history_and_page_state() {
        let dir = TempDir::new("roundtrip");
        {
            let (mut state, commands, _events) = state_in(dir.path());
            let tab = state.browser.active_tab_id().unwrap();
            state.navigate_tab(tab, "https://example.com/".into());
            state.browser.set_view(tab, Some(ViewId::new(7)));
            state.handle_engine_event(EngineEvent::HistoryChanged {
                view_id: ViewId::new(7),
                can_go_back: true,
                can_go_forward: false,
                position: 2,
                length: 3,
            });
            state.navigate_active("solene://history");
            let other = state.browser.new_tab("https://rust-lang.org/", "Rust");
            state.browser.set_pinned(other, true);
            // The kept state arrives a moment later.
            state.session_tick(0.0);
            state.session_tick(2.0);
            let ask =
                take_commands(&commands)
                    .into_iter()
                    .rev()
                    .find_map(|command| match command {
                        EngineCommand::SnapshotView { request_id, .. } => Some(request_id),
                        _ => None,
                    });
            state.handle_engine_event(EngineEvent::ViewSnapshot {
                request_id: ask.expect("a question for the page state"),
                view_id: ViewId::new(7),
                state: vec![1, 2, 3],
            });
            state.save_session_on_exit();
        }
        let (mut state, commands, _events) = state_in(dir.path());
        assert!(state.browser.tabs[0].pinned);
        assert_eq!(state.browser.tabs[0].title, "Rust");
        assert_eq!(state.browser.active_tab().unwrap().url, "solene://history");
        assert_eq!(created(&commands), [""; 0]);

        state.go_back();
        let sent = take_commands(&commands);
        assert!(
            sent.iter().any(|command| matches!(
                command,
                EngineCommand::CreateView { options, .. }
                    if options.url == "https://example.com/"
                        && options.state.as_deref() == Some(&[1, 2, 3][..])
            )),
            "{sent:?}"
        );
        // The page had entries of its own before it.
        assert!(state.browser.active_tab().unwrap().navigation.can_go_back);
    }

    #[test]
    fn a_split_comes_back_with_both_pages_loaded() {
        let dir = TempDir::new("split");
        {
            let (mut state, _commands, _events) = state_in(dir.path());
            let left = state.browser.active_tab_id().unwrap();
            state.navigate_tab(left, "https://left.example/".into());
            let right = state.browser.new_tab("https://right.example/", "Right");
            state.browser.new_tab("https://other.example/", "Other");
            state.restore_split([right, left], 0.375);
            state.select_tab(left);
            state.save_session_on_exit();
        }
        let (state, commands, _events) = state_in(dir.path());
        let tabs = &state.browser.tabs;
        assert_eq!(state.visible_tabs(), [tabs[1].id, tabs[0].id]);
        assert_eq!(state.splits().next().unwrap().share, 0.375);
        let mut loaded = created(&commands);
        loaded.sort();
        assert_eq!(loaded, ["https://left.example/", "https://right.example/"]);
    }

    #[test]
    fn a_change_is_saved_once_after_a_short_wait() {
        let dir = TempDir::new("debounce");
        let (mut state, _commands, _events) = state_in(dir.path());
        state.session_tick(0.0);
        state.session_tick(1.0);
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_url(tab, "https://example.com/");
        let saved = |state: &State| state.session.saved.clone().unwrap().tabs[0].url.clone();
        state.session_tick(2.0);
        state.session_tick(2.9);
        assert_eq!(saved(&state), TabState::NEW_TAB_URL);
        state.session_tick(3.0);
        assert_eq!(saved(&state), "https://example.com/");
    }

    #[test]
    fn a_closed_tab_comes_back_in_its_place() {
        let dir = TempDir::new("reopen");
        let (mut state, commands, _events) = state_in(dir.path());
        let first = state.browser.active_tab_id().unwrap();
        state.navigate_tab(first, "https://example.com/".into());
        state.browser.set_title(first, "Example");
        state.new_tab();
        state.close_tab(first);
        assert_eq!(state.browser.tabs.len(), 1);
        take_commands(&commands);

        state.reopen_closed(None);
        assert_eq!(state.browser.tabs.len(), 2);
        assert_eq!(state.browser.tabs[0].title, "Example");
        assert_eq!(
            state.browser.active_tab_id(),
            Some(state.browser.tabs[0].id)
        );
        assert_eq!(created(&commands), ["https://example.com/"]);
        state.reopen_closed(None);
        assert_eq!(state.browser.tabs.len(), 2, "nothing left to reopen");
    }

    #[test]
    fn a_sleeping_tab_gives_up_its_page_and_wakes_with_its_state() {
        let dir = TempDir::new("sleep");
        let (mut state, commands, _events) = state_in(dir.path());
        let tab = state.browser.active_tab_id().unwrap();
        state.navigate_tab(tab, "https://example.com/".into());
        state.browser.set_view(tab, Some(ViewId::new(7)));
        state.new_tab();
        take_commands(&commands);
        state.put_to_sleep(tab, true);
        let sent = take_commands(&commands);
        let [EngineCommand::SnapshotView { request_id, .. }] = sent.as_slice() else {
            panic!("{sent:?}");
        };
        state.handle_engine_event(EngineEvent::ViewSnapshot {
            request_id: *request_id,
            view_id: ViewId::new(7),
            state: vec![9],
        });
        assert!(state.browser.tab(tab).unwrap().is_asleep());
        assert!(
            take_commands(&commands)
                .iter()
                .any(|command| matches!(command, EngineCommand::CloseView { .. }))
        );
        state.select_tab(tab);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::CreateView { options, .. } if options.state.as_deref() == Some(&[9][..])
        )));
    }

    #[test]
    fn private_window_restores_nothing_and_writes_nothing() {
        let dir = TempDir::new("private");
        saved_session(
            dir.path(),
            vec![saved_tab(1, "https://saved.example/", "Saved")],
            0,
        );
        let (engine, commands, _events) = FakeEngine::new();
        let mut state = State::with_store(
            Box::new(engine),
            ConfigStore::new(dir.path().join("config.toml")),
            Store::open(dir.path()),
            true,
        );
        state.set_private_window(true);
        state.restore_session_on_start();
        assert_eq!(state.browser.tabs.len(), 1);
        assert_eq!(state.browser.tabs[0].url, TabState::NEW_TAB_URL);

        let html_path = dir.path().join("bookmarks.html");
        std::fs::write(
            &html_path,
            r#"<DL><DT><A HREF="https://private.example/">Private</A></DL>"#,
        )
        .unwrap();
        crate::parts::library::from_file(&mut state, html_path);
        let tab = state.browser.active_tab_id().unwrap();
        state.navigate_tab(tab, "https://private.example/page".into());
        state.browser.set_view(tab, Some(ViewId::new(7)));
        state.handle_engine_event(EngineEvent::LoadFinished {
            view_id: ViewId::new(7),
            url: "https://private.example/page".into(),
        });
        crate::parts::library::toggle_active(&mut state);
        assert!(state.store.bookmarks().tree().is_empty());
        assert!(state.store.history().is_empty());
        state.save_session_on_exit();
        drop(state);
        assert_eq!(created(&commands), ["https://private.example/page"]);

        let (state, ..) = state_in(dir.path());
        assert_eq!(
            state.browser.active_tab().unwrap().url,
            "https://saved.example/",
            "the private window must not change the session"
        );
    }

    #[test]
    fn a_solene_page_leaves_the_web_page_alive_behind_it() {
        let dir = TempDir::new("internal-view");
        let (mut state, commands, _events) = state_in(dir.path());
        let view_id = ViewId::new(7);
        let tab = state.browser.active_tab_id().unwrap();
        state.navigate_tab(tab, "https://example.com/".into());
        state.browser.set_view(tab, Some(view_id));
        state.handle_engine_event(EngineEvent::HistoryChanged {
            view_id,
            can_go_back: false,
            can_go_forward: false,
            position: 0,
            length: 1,
        });
        state.handle_engine_event(EngineEvent::LoadFinished {
            view_id,
            url: "https://example.com/".into(),
        });
        take_commands(&commands);
        state.navigate_active("solene://history");
        assert_eq!(state.active_view(), None);
        assert_eq!(state.browser.tab(tab).unwrap().view, Some(view_id));
        // The page behind may still change its title.
        state.handle_engine_event(EngineEvent::TitleChanged {
            view_id,
            title: "News".into(),
        });
        assert_eq!(state.browser.tab(tab).unwrap().title, "History");

        state.go_back();
        assert_eq!(state.active_view(), Some(view_id));
        let shown = state.browser.active_tab().unwrap();
        assert_eq!(
            (shown.url.as_str(), shown.title.as_str()),
            ("https://example.com/", "News")
        );
        assert!(shown.navigation.can_go_forward);
        let sent = take_commands(&commands);
        assert!(
            !sent.iter().any(|command| matches!(
                command,
                EngineCommand::CloseView { .. }
                    | EngineCommand::CreateView { .. }
                    | EngineCommand::Navigate { .. }
            )),
            "going back must show the page as it was: {sent:?}"
        );
        state.go_back();
        assert_eq!(
            state.browser.active_tab().unwrap().url,
            TabState::NEW_TAB_URL
        );
    }
}
