//! Session restore, reopen closed tab, history and bookmark pages.
//! Owned by the phase 3 session/history/bookmarks builder.

#![allow(unused_imports)]
use super::*;
use solene_core::{SessionStore, SessionTab, SessionWindow};
use solene_engine::HistoryEntry;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

pub(crate) const MAX_CLOSED_TABS: usize = 20;

enum SessionWriteCommand {
    Write(Vec<SessionWindow>),
    Flush(mpsc::Sender<()>),
}

pub(crate) struct SessionWriter {
    tx: mpsc::Sender<SessionWriteCommand>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl SessionWriter {
    fn spawn(path: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<SessionWriteCommand>();
        let handle = std::thread::Builder::new()
            .name("solene-session-io".to_string())
            .spawn(move || {
                let mut store = SessionStore::new(path);
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        SessionWriteCommand::Write(mut latest) => {
                            let mut flush_waiters = Vec::new();
                            while let Ok(next) = rx.try_recv() {
                                match next {
                                    SessionWriteCommand::Write(newer) => latest = newer,
                                    SessionWriteCommand::Flush(ack) => flush_waiters.push(ack),
                                }
                            }
                            let _ = store.set_windows(latest);
                            for ack in flush_waiters {
                                let _ = ack.send(());
                            }
                        }
                        SessionWriteCommand::Flush(ack) => {
                            let _ = ack.send(());
                        }
                    }
                }
            })
            .ok();
        Self { tx, handle }
    }

    fn enqueue(&self, windows: Vec<SessionWindow>) -> bool {
        self.tx.send(SessionWriteCommand::Write(windows)).is_ok()
    }

    fn flush(&self) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.tx.send(SessionWriteCommand::Flush(ack_tx)).is_ok() {
            let _ = ack_rx.recv();
        }
    }
}

impl Drop for SessionWriter {
    fn drop(&mut self) {
        // Channel closes when `self.tx` drops; join after flushing so exit does
        // not leave an in-flight write running during process teardown.
        self.flush();
        if let Some(handle) = self.handle.take() {
            drop(handle);
        }
    }
}

#[derive(Default)]
pub(crate) struct SessionUi {
    pub(crate) session_store: Option<SessionStore>,
    pub(crate) session_writer: Option<SessionWriter>,
    pub(crate) closed_tabs: VecDeque<ClosedTab>,
    pub(crate) lazy_tabs: HashMap<TabId, String>,
    pub(crate) last_session_windows: Option<Vec<SessionWindow>>,
    pub(crate) session_dirty: bool,
    pub(crate) session_save_at: Option<f64>,
    pub(crate) history_entries: Vec<HistoryEntry>,
    pub(crate) history_loaded: bool,
    pub(crate) history_query: String,
    pub(crate) history_query_edit: TextEdit,
    pub(crate) history_pending: Option<RequestId>,
    pub(crate) history_page_open: bool,
    pub(crate) bookmarks_page_open: bool,
    pub(crate) bookmarks_import_open: bool,
    pub(crate) bookmarks_import_edit: TextEdit,
    pub(crate) import_error: Option<String>,
    pub(crate) import_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClosedTab {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) pinned: bool,
}

impl SessionUi {
    pub(crate) fn new(session_store: SessionStore) -> Self {
        Self {
            session_store: Some(session_store),
            ..Self::default()
        }
    }

    pub(crate) fn history_loading(&self) -> bool {
        self.history_pending.is_some() && !self.history_loaded
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Default path offered by the bookmark import panel. Uses the home directory
/// expanded so the field shows the exact file that will be read.
pub(crate) fn default_bookmark_import_path() -> String {
    match home_dir() {
        Some(home) => home.join("bookmarks.html").to_string_lossy().into_owned(),
        None => "~/bookmarks.html".to_string(),
    }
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

impl State {
    fn session_windows_snapshot(&self) -> Vec<SessionWindow> {
        let active_id = self.browser.active_tab_id();
        let mut tabs = Vec::new();
        let mut active = 0usize;
        for tab in &self.browser.tabs {
            if tab.private {
                continue;
            }
            let url = tab.url.trim();
            if url.is_empty() {
                continue;
            }
            if active_id == Some(tab.id) {
                active = tabs.len();
            }
            tabs.push(SessionTab {
                url: tab.url.clone(),
                title: tab.title.clone(),
                pinned: tab.pinned,
            });
        }
        if tabs.is_empty() {
            Vec::new()
        } else {
            vec![SessionWindow { tabs, active }]
        }
    }

    pub(crate) fn restore_session_on_start(&mut self) {
        if self.private_window {
            return;
        }
        let saved = self
            .session
            .session_store
            .as_ref()
            .and_then(|store| store.windows().first().cloned());
        self.session.lazy_tabs.clear();
        self.session.session_dirty = false;
        self.session.session_save_at = None;

        if let Some(window) = saved
            && !window.tabs.is_empty()
        {
            self.browser.tabs.clear();
            self.browser.active_tab = None;
            let active_index = window.active.min(window.tabs.len().saturating_sub(1));
            let mut active_tab: Option<(TabId, String, String, bool)> = None;
            for (index, saved_tab) in window.tabs.iter().enumerate() {
                let url = if saved_tab.url.trim().is_empty() {
                    TabState::NEW_TAB_URL.to_string()
                } else {
                    saved_tab.url.clone()
                };
                let is_new = is_new_tab_url(&url);
                let internal = internal_page_title(&url).is_some();
                let title = if !saved_tab.title.trim().is_empty() {
                    saved_tab.title.clone()
                } else if let Some(title) = internal_page_title(&url) {
                    title.to_string()
                } else {
                    fallback_title(&url)
                };
                let id = self.browser.new_tab(url.clone(), title.clone());
                if saved_tab.pinned {
                    self.browser.set_pinned(id, true);
                }
                if index != active_index && !is_new && !internal {
                    self.session.lazy_tabs.insert(id, url.clone());
                }
                if index == active_index {
                    active_tab = Some((id, url, title, is_new));
                }
            }
            if let Some((id, url, title, is_new)) = active_tab {
                self.browser.select_tab(id);
                if !is_new {
                    self.navigate_tab(id, url.clone());
                    if let Some(tab) = self.browser.tab_mut(id)
                        && !title.trim().is_empty()
                    {
                        tab.title = title;
                    }
                }
                let active_url = self
                    .browser
                    .active_tab()
                    .map(|tab| tab.url.clone())
                    .unwrap_or_default();
                if active_url.starts_with("solene://history") {
                    // `navigate_tab` already prepared the history page and sent
                    // the initial HistoryList request.
                    self.session.history_page_open = true;
                } else if active_url.starts_with("solene://bookmarks") {
                    self.session.bookmarks_page_open = true;
                }
            }
        }

        let current = self.session_windows_snapshot();
        self.session.last_session_windows = Some(current);
    }

    pub(crate) fn save_session_on_exit(&mut self) {
        if self.private_window {
            return;
        }
        if let Some(writer) = &self.session.session_writer {
            writer.flush();
        }
        let windows = self.session_windows_snapshot();
        if let Some(store) = self.session.session_store.as_mut() {
            let _ = store.set_windows(windows.clone());
        }
        self.session.last_session_windows = Some(windows);
        self.session.session_dirty = false;
        self.session.session_save_at = None;
    }

    #[cfg(test)]
    pub(crate) fn flush_session_writer(&self) {
        if let Some(writer) = &self.session.session_writer {
            writer.flush();
        }
    }

    pub(crate) fn session_tick(&mut self, t: f64) -> bool {
        if self.private_window {
            return false;
        }
        let current = self.session_windows_snapshot();
        if self.session.last_session_windows.as_ref() != Some(&current) {
            self.session.last_session_windows = Some(current);
            self.session.session_dirty = true;
            self.session.session_save_at = Some(t + 1.0);
        }
        if self.session.session_dirty
            && self
                .session
                .session_save_at
                .is_some_and(|deadline| t >= deadline)
        {
            let windows = self
                .session
                .last_session_windows
                .clone()
                .unwrap_or_default();
            let path = self
                .session
                .session_store
                .as_ref()
                .map(|store| store.path().to_path_buf())
                .filter(|path| !path.as_os_str().is_empty());
            if let Some(path) = path {
                let writer = self
                    .session
                    .session_writer
                    .get_or_insert_with(|| SessionWriter::spawn(path));
                if !writer.enqueue(windows.clone())
                    && let Some(store) = self.session.session_store.as_mut()
                {
                    let _ = store.set_windows(windows);
                }
            } else if let Some(store) = self.session.session_store.as_mut() {
                let _ = store.set_windows(windows);
            }
            self.session.session_dirty = false;
            self.session.session_save_at = None;
        }
        false
    }

    pub(crate) fn reopen_closed_tab(&mut self) {
        if self.private_window {
            return;
        }
        let Some(closed) = self.session.closed_tabs.pop_back() else {
            return;
        };
        self.release_page_input();
        let url = if closed.url.trim().is_empty() {
            TabState::NEW_TAB_URL.to_string()
        } else {
            closed.url.clone()
        };
        let is_new = is_new_tab_url(&url);
        let title = if !closed.title.trim().is_empty() {
            closed.title.clone()
        } else if let Some(title) = internal_page_title(&url) {
            title.to_string()
        } else {
            fallback_title(&url)
        };
        let id = self.browser.new_tab(url.clone(), title.clone());
        if let Some(tab) = self.browser.tab_mut(id) {
            tab.pinned = closed.pinned;
            if self.private_window {
                tab.private = true;
            }
        }
        self.select_tab(id);
        if !is_new {
            self.navigate_tab(id, url);
            if let Some(tab) = self.browser.tab_mut(id)
                && !title.trim().is_empty()
            {
                tab.title = title;
            }
            self.sync_address_after_tab_switch();
        }
    }

    /// Prepare state and kick off engine work when an internal `solene://`
    /// page becomes the active tab, whether via menu action or address bar.
    pub(crate) fn prepare_internal_page(&mut self, url: &str) {
        if url.starts_with("solene://history") {
            self.session.history_query.clear();
            self.session.history_query_edit.text.clear();
            let len = self.session.history_query_edit.text.len();
            self.session.history_query_edit.set_caret(len);
            self.session.history_entries.clear();
            self.session.history_loaded = false;
            self.session.history_page_open = true;
            self.session.bookmarks_page_open = false;
            self.session.bookmarks_import_open = false;
            self.request_history_list();
        } else if url.starts_with("solene://bookmarks") {
            self.session.bookmarks_page_open = true;
            self.session.history_page_open = false;
            self.session.bookmarks_import_open = false;
            self.session.import_error = None;
            self.session.import_status = None;
        } else if url.starts_with("solene://downloads") {
            self.downloads.open = true;
            self.downloads.open_error = None;
            let request_id = self.next_request();
            self.send_untracked(EngineCommand::SyncDownloads { request_id });
        }
    }

    pub(crate) fn open_history_page(&mut self) {
        self.navigate_active("solene://history");
        if self
            .browser
            .active_tab()
            .is_some_and(|tab| tab.url.starts_with("solene://history"))
            && self.session.history_pending.is_none()
        {
            self.prepare_internal_page("solene://history");
        }
    }

    pub(crate) fn request_history_list(&mut self) {
        let request_id = self.next_request();
        self.session.history_pending = Some(request_id);
        self.session.history_loaded = false;
        let query = self.session.history_query.clone();
        self.send_untracked(EngineCommand::HistoryList {
            request_id,
            query,
            offset: 0,
            limit: 500,
        });
    }

    pub(crate) fn history_query_changed(&mut self) -> bool {
        let query = self.session.history_query_edit.text.trim().to_string();
        if self.session.history_query == query {
            return false;
        }
        self.session.history_query = query;
        self.request_history_list();
        true
    }

    pub(crate) fn submit_history_query(&mut self) -> bool {
        self.session.history_query = self.session.history_query_edit.text.trim().to_string();
        self.request_history_list();
        true
    }

    pub(crate) fn remove_history_entry(&mut self, url: &str) -> bool {
        let before = self.session.history_entries.len();
        self.session
            .history_entries
            .retain(|entry| entry.url != url);
        if self.session.history_entries.len() == before {
            return false;
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::HistoryRemove {
            request_id,
            url: url.to_string(),
        });
        true
    }

    pub(crate) fn on_history_list_result(
        &mut self,
        request_id: RequestId,
        entries: Vec<solene_engine::HistoryEntry>,
    ) -> bool {
        if self.session.history_pending != Some(request_id) {
            return false;
        }
        self.session.history_pending = None;
        let on_history_page = self
            .browser
            .active_tab()
            .is_some_and(|tab| tab.url.starts_with("solene://history"));
        if !on_history_page {
            return false;
        }
        let changed = !self.session.history_loaded || self.session.history_entries != entries;
        self.session.history_entries = entries;
        self.session.history_loaded = true;
        changed
    }

    pub(crate) fn open_bookmarks_page(&mut self) {
        self.navigate_active("solene://bookmarks");
        self.session.bookmarks_page_open = true;
        self.session.history_page_open = false;
        self.session.bookmarks_import_open = false;
        self.session.import_error = None;
        self.session.import_status = None;
    }

    pub(crate) fn open_bookmarks_import_panel(&mut self) {
        self.session.bookmarks_import_open = true;
        self.session.import_error = None;
        self.session.import_status = None;
        self.session.bookmarks_import_edit.text = default_bookmark_import_path();
        let len = self.session.bookmarks_import_edit.text.len();
        self.session.bookmarks_import_edit.set_selection(0, len);
        self.pending_focus = Some("bookmarks-import-path".to_string());
    }

    pub(crate) fn import_bookmarks_dialog(&mut self) {
        self.open_bookmarks_page();
        self.open_bookmarks_import_panel();
    }

    pub(crate) fn cancel_bookmarks_import(&mut self) {
        self.session.bookmarks_import_open = false;
        self.session.import_error = None;
    }

    pub(crate) fn import_bookmarks_from_path(&mut self) -> bool {
        let path = self.session.bookmarks_import_edit.text.clone();
        self.import_bookmarks_from_file(path)
    }

    pub(crate) fn import_bookmarks_from_file(&mut self, path: impl AsRef<Path>) -> bool {
        self.session.import_error = None;
        self.session.import_status = None;
        if self.private_window {
            self.session.import_error =
                Some("Bookmarks are not saved in private windows".to_string());
            return false;
        }
        const MAX_BOOKMARKS_IMPORT_BYTES: u64 = 16 * 1024 * 1024;
        let raw = path.as_ref().to_string_lossy();
        let expanded = expand_user_path(&raw);
        let contents = match read_regular_file_limited(&expanded, MAX_BOOKMARKS_IMPORT_BYTES) {
            Ok(contents) => contents,
            Err(error) => {
                self.session.import_error = Some(format!(
                    "Could not read bookmarks file {}: {error}",
                    expanded.display()
                ));
                return false;
            }
        };
        let result = self.bookmarks.import_html(&contents);
        match result {
            Ok(count) => {
                if count == 1 {
                    self.session.import_status = Some("Imported 1 bookmark".to_string());
                } else if count > 1 {
                    self.session.import_status = Some(format!("Imported {count} bookmarks"));
                } else {
                    self.session.import_status = Some("No new bookmarks found".to_string());
                }
                self.session.bookmarks_import_open = false;
                count > 0
            }
            Err(error) => {
                self.session.import_error = Some(format!("Could not save bookmarks: {error}"));
                false
            }
        }
    }

    pub(crate) fn remove_bookmark(&mut self, url: &str) -> bool {
        self.session.import_error = None;
        self.session.import_status = None;
        if self.private_window {
            self.session.import_error =
                Some("Bookmarks are not saved in private windows".to_string());
            return false;
        }
        match self.bookmarks.remove(url) {
            Ok(changed) => changed,
            Err(error) => {
                self.session.import_error = Some(format!("Could not save bookmarks: {error}"));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{SessionUi, next_test_id};
    use solene_core::{BookmarkStore, ConfigStore, SessionStore, SessionTab, SessionWindow};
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
        let mut store = SessionStore::new(dir.join("session.toml"));
        store
            .set_windows(vec![SessionWindow { tabs, active }])
            .unwrap();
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
    fn lazy_restore_defers_background_views_until_selected() {
        let dir = TempDir::new("lazy");
        saved_session(
            dir.path(),
            vec![
                SessionTab {
                    url: "solene://history".to_string(),
                    title: "History".to_string(),
                    pinned: false,
                },
                SessionTab {
                    url: "https://example.com/".to_string(),
                    title: "Example".to_string(),
                    pinned: false,
                },
                SessionTab {
                    url: "https://rust-lang.org/".to_string(),
                    title: "Rust".to_string(),
                    pinned: true,
                },
            ],
            0,
        );

        let (mut state, commands, _events) = state_in(dir.path());
        assert_eq!(state.browser.tabs.len(), 3);
        assert_eq!(state.browser.active_tab().unwrap().url, "solene://history");
        assert!(state.browser.tabs.iter().all(|tab| tab.view.is_none()));
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .all(|command| !matches!(command, EngineCommand::CreateView { .. })),
            "restore created a view: {sent:?}"
        );

        let example = state
            .browser
            .tabs
            .iter()
            .find(|tab| tab.url == "https://example.com/")
            .unwrap()
            .id;
        let rust = state
            .browser
            .tabs
            .iter()
            .find(|tab| tab.url == "https://rust-lang.org/")
            .unwrap()
            .id;
        assert!(state.browser.tab(rust).unwrap().pinned);
        assert_eq!(state.browser.tab(rust).unwrap().title, "Rust");
        assert!(state.session.lazy_tabs.contains_key(&example));
        assert!(state.session.lazy_tabs.contains_key(&rust));

        state.select_tab(example);
        assert!(!state.session.lazy_tabs.contains_key(&example));
        assert_eq!(state.browser.tab(example).unwrap().title, "Example");
        let sent = take_commands(&commands);
        assert!(
            matches!(
                sent.as_slice(),
                [EngineCommand::CreateView { options, .. }]
                    if options.url == "https://example.com/"
            ),
            "selecting a lazy tab should create exactly one view, got {sent:?}"
        );
        assert_eq!(
            state.browser.tab(example).unwrap().view,
            None,
            "view id arrives with the engine reply"
        );
    }

    #[test]
    fn restore_loads_only_the_saved_active_tab() {
        let dir = TempDir::new("active");
        saved_session(
            dir.path(),
            vec![
                SessionTab {
                    url: "https://rust-lang.org/".to_string(),
                    title: "Rust".to_string(),
                    pinned: false,
                },
                SessionTab {
                    url: "https://example.com/".to_string(),
                    title: "Example".to_string(),
                    pinned: false,
                },
            ],
            1,
        );
        let (state, commands, _events) = state_in(dir.path());
        assert_eq!(
            state.browser.active_tab().unwrap().url,
            "https://example.com/"
        );
        assert_eq!(state.browser.active_tab().unwrap().title, "Example");
        let background = state
            .browser
            .tabs
            .iter()
            .find(|tab| tab.url == "https://rust-lang.org/")
            .unwrap();
        assert!(background.view.is_none());
        assert!(state.session.lazy_tabs.contains_key(&background.id));
        let sent = take_commands(&commands);
        assert!(
            matches!(
                sent.as_slice(),
                [EngineCommand::CreateView { options, .. }]
                    if options.url == "https://example.com/"
            ),
            "saved active tab should be the only created view, got {sent:?}"
        );
    }

    #[test]
    fn session_save_and_restore_round_trips_tabs() {
        let dir = TempDir::new("roundtrip");
        let (mut state, _commands, _events) = state_in(dir.path());
        let first = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(first) {
            tab.url = "https://example.com/".to_string();
            tab.title = "Example Domain".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        let second = state.browser.new_tab("https://rust-lang.org/", "Rust Lang");
        state.browser.set_pinned(second, true);
        state.browser.select_tab(second);
        state.save_session_on_exit();

        let saved = SessionStore::new(dir.path().join("session.toml"));
        assert_eq!(saved.windows().len(), 1);
        let window = &saved.windows()[0];
        assert_eq!(window.tabs.len(), 2);
        assert_eq!(window.active, 1);
        assert_eq!(window.tabs[0].url, "https://example.com/");
        assert_eq!(window.tabs[0].title, "Example Domain");
        assert_eq!(window.tabs[1].url, "https://rust-lang.org/");
        assert!(window.tabs[1].pinned);

        let (restored, commands, _events) = state_in(dir.path());
        assert_eq!(restored.browser.tabs.len(), 2);
        assert_eq!(
            restored.browser.active_tab().unwrap().url,
            "https://rust-lang.org/"
        );
        assert_eq!(restored.browser.tabs[0].url, "https://example.com/");
        assert_eq!(restored.browser.tabs[0].title, "Example Domain");
        assert_eq!(restored.browser.tabs[1].title, "Rust Lang");
        assert!(restored.browser.tabs[1].pinned);
        let sent = take_commands(&commands);
        assert_eq!(
            sent.iter()
                .filter(|command| matches!(command, EngineCommand::CreateView { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn session_tick_debounces_saving_tab_changes() {
        let dir = TempDir::new("debounce");
        let (mut state, _commands, _events) = state_in(dir.path());
        let session_path = dir.path().join("session.toml");
        assert!(!session_path.exists());
        assert!(!state.session_tick(0.0));
        assert!(!session_path.exists());

        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_url(tab, "https://example.com/");
        state.browser.set_title(tab, "Example");
        assert!(!state.session_tick(1.0));
        assert!(!session_path.exists());
        assert!(!state.session_tick(1.5));
        assert!(!session_path.exists());
        assert!(!state.session_tick(2.0));
        state.flush_session_writer();
        assert!(session_path.exists());
        let saved = SessionStore::new(&session_path);
        assert_eq!(saved.windows()[0].tabs[0].url, "https://example.com/");
        assert_eq!(saved.windows()[0].tabs[0].title, "Example");
    }

    #[test]
    fn close_and_reopen_restores_the_closed_tab() {
        let dir = TempDir::new("reopen");
        let (mut state, commands, _events) = state_in(dir.path());
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(entry) = state.browser.tab_mut(tab) {
            entry.url = "https://example.com/".to_string();
            entry.title = "Example".to_string();
            entry.pinned = true;
            entry.navigation.load = LoadState::Loaded;
        }
        state.close_tab(tab);
        assert_eq!(state.browser.tabs.len(), 1);
        assert_eq!(state.session.closed_tabs.len(), 1);
        let _ = take_commands(&commands);

        state.reopen_closed_tab();
        assert_eq!(state.browser.tabs.len(), 2);
        assert_eq!(state.session.closed_tabs.len(), 0);
        let active = state.browser.active_tab().unwrap();
        assert_eq!(active.url, "https://example.com/");
        assert_eq!(active.title, "Example");
        assert!(active.pinned);
        let sent = take_commands(&commands);
        assert!(
            matches!(
                sent.as_slice(),
                [EngineCommand::CreateView { options, .. }]
                    if options.url == "https://example.com/"
            ),
            "reopening should load the tab URL, got {sent:?}"
        );
    }

    #[test]
    fn private_window_restores_nothing_and_writes_nothing() {
        let dir = TempDir::new("private");
        let session_path = dir.path().join("session.toml");
        saved_session(
            dir.path(),
            vec![SessionTab {
                url: "https://saved.example/".to_string(),
                title: "Saved".to_string(),
                pinned: false,
            }],
            0,
        );
        let before = std::fs::read_to_string(&session_path).unwrap();

        let (engine, commands, _events) = FakeEngine::new();
        let mut state = State::new(
            Box::new(engine),
            ConfigStore::new(dir.path().join("config.toml")),
        );
        state.session = SessionUi::new(SessionStore::new(&session_path));
        state.bookmarks = BookmarkStore::new(dir.path().join("bookmarks.toml"));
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
        assert!(!state.import_bookmarks_from_file(&html_path));
        assert_eq!(
            state.session.import_error.as_deref(),
            Some("Bookmarks are not saved in private windows")
        );
        assert_eq!(state.bookmarks.len(), 0);
        assert!(!dir.path().join("bookmarks.toml").exists());

        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_url(tab, "https://private.example/page");
        state.browser.set_title(tab, "Private page");
        state.toggle_bookmark_active();
        assert_eq!(state.bookmarks.len(), 0);
        assert!(!dir.path().join("bookmarks.toml").exists());
        state.save_session_on_exit();
        assert_eq!(
            std::fs::read_to_string(&session_path).unwrap(),
            before,
            "private window must not change the session file"
        );

        let fresh_path = dir.path().join("private-session.toml");
        state.session.session_store = Some(SessionStore::new(&fresh_path));
        state.save_session_on_exit();
        assert!(
            !fresh_path.exists(),
            "private window must not create a session file"
        );
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .all(|command| !matches!(command, EngineCommand::CreateView { .. }))
        );
    }

    #[test]
    fn internal_page_from_a_loaded_view_closes_the_old_view_without_create() {
        let dir = TempDir::new("internal-view");
        let (mut state, commands, _events) = state_in(dir.path());
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(7)));
        state.browser.set_url(tab, "https://example.com/");
        state.browser.set_title(tab, "Example");
        state.open_history_page();
        assert_eq!(state.browser.active_tab().unwrap().view, None);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::CloseView { view_id, .. } if *view_id == ViewId::new(7)
        )));
        assert!(
            sent.iter()
                .any(|command| matches!(command, EngineCommand::HistoryList { .. }))
        );
        assert!(
            sent.iter()
                .all(|command| !matches!(command, EngineCommand::CreateView { .. }))
        );
    }

    #[test]
    fn history_url_navigation_requests_entries() {
        let dir = TempDir::new("history-url");
        let (mut state, commands, _events) = state_in(dir.path());
        state.navigate_active("solene://history");
        let tab = state.browser.active_tab().unwrap();
        assert_eq!(tab.url, "solene://history");
        assert_eq!(tab.title, "History");
        let sent = take_commands(&commands);
        assert!(
            sent.iter().any(|command| matches!(
                command,
                EngineCommand::HistoryList { query, limit: 500, .. } if query.is_empty()
            )),
            "direct navigation to solene://history must request history: {sent:?}"
        );
        assert!(
            sent.iter()
                .all(|command| !matches!(command, EngineCommand::CreateView { .. }))
        );
    }

    #[test]
    fn history_page_lists_filters_and_removes_entries() {
        let dir = TempDir::new("history");
        let (mut state, commands, _events) = state_in(dir.path());
        state.open_history_page();
        assert_eq!(state.browser.active_tab().unwrap().url, "solene://history");
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .all(|command| !matches!(command, EngineCommand::CreateView { .. })),
            "internal page navigation must not create a view: {sent:?}"
        );
        let request_id = match sent.as_slice() {
            [
                EngineCommand::HistoryList {
                    request_id,
                    query,
                    offset,
                    limit,
                },
            ] => {
                assert!(query.is_empty());
                assert_eq!(*offset, 0);
                assert_eq!(*limit, 500);
                *request_id
            }
            other => panic!("expected HistoryList, got {other:?}"),
        };

        let example = history_entry("https://example.com/", "Example");
        let rust = history_entry("https://rust-lang.org/", "Rust");
        assert!(!state.on_history_list_result(RequestId::new(9_999), vec![example.clone()]));
        assert!(state.session.history_entries.is_empty());
        assert!(state.on_history_list_result(request_id, vec![example.clone(), rust.clone()]));
        assert_eq!(
            state.session.history_entries,
            vec![example.clone(), rust.clone()]
        );
        assert!(state.session.history_loaded);
        assert!(!state.on_history_list_result(request_id, vec![]));

        assert!(state.remove_history_entry(&example.url));
        assert_eq!(state.session.history_entries, vec![rust.clone()]);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::HistoryRemove { url, .. }] if url == "https://example.com/"
        ));
        assert!(!state.remove_history_entry(&example.url));

        state.session.history_query_edit.text = "rust".to_string();
        assert!(state.history_query_changed());
        assert_eq!(state.session.history_query, "rust");
        assert!(!state.history_query_changed());
        let sent = take_commands(&commands);
        let query_request = match sent.as_slice() {
            [
                EngineCommand::HistoryList {
                    request_id, query, ..
                },
            ] => {
                assert_eq!(query, "rust");
                *request_id
            }
            other => panic!("expected filtered HistoryList, got {other:?}"),
        };

        // A result that arrives after leaving the history page is ignored.
        state.navigate_active("https://example.com/");
        let _ = take_commands(&commands);
        assert!(!state.on_history_list_result(query_request, vec![rust.clone()]));
        assert_eq!(state.session.history_pending, None);
    }

    #[test]
    fn bookmark_import_persists_html_and_removal() {
        let dir = TempDir::new("bookmarks-store");
        let html_path = dir.path().join("bookmarks.html");
        std::fs::write(
            &html_path,
            r#"<DL>
                <DT><A HREF="https://example.com/">Example &amp; Co</A>
                <DT><A HREF="https://rust-lang.org/">Rust</A>
            </DL>"#,
        )
        .unwrap();
        let (mut state, _commands, _events) = state_in(dir.path());
        assert!(state.import_bookmarks_from_file(&html_path));
        assert_eq!(state.bookmarks.len(), 2);
        assert_eq!(state.session.import_error, None);
        assert_eq!(
            state.session.import_status.as_deref(),
            Some("Imported 2 bookmarks")
        );
        let persisted = BookmarkStore::new(dir.path().join("bookmarks.toml"));
        assert_eq!(persisted.len(), 2);
        assert_eq!(
            persisted.get("https://example.com/").unwrap().title,
            "Example & Co"
        );

        assert!(state.remove_bookmark("https://example.com/"));
        assert!(!state.bookmarks.contains("https://example.com/"));
        assert_eq!(
            BookmarkStore::new(dir.path().join("bookmarks.toml")).len(),
            1
        );
    }
}
