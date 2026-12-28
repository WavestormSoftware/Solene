//! Downloads page and state. Owned by the phase 3 downloads/prompts builder.

#![allow(unused_imports)]
use super::*;
use std::collections::BTreeMap;
use std::path::Path;

use solene_core::{DownloadPathId, TabState};
use solene_engine::{DownloadAction, DownloadChange, DownloadEntry, DownloadStatus, EngineCommand};

#[derive(Default)]
pub(crate) struct DownloadsState {
    pub(crate) entries: BTreeMap<u64, DownloadEntry>,
    pub(crate) open: bool,
    pub(crate) open_error: Option<String>,
}

impl State {
    pub(crate) fn open_downloads_page(&mut self) {
        if let Some(tab_id) = self.browser.active_tab_id() {
            self.navigate_tab(tab_id, "solene://downloads".to_string());
        }
        self.downloads.open = true;
        self.downloads.open_error = None;
        // `navigate_tab` -> `prepare_internal_page` sends SyncDownloads for the
        // downloads page; only send it here if there was no active tab to navigate.
        if self.browser.active_tab_id().is_none() {
            let request_id = self.next_request();
            self.send_untracked(EngineCommand::SyncDownloads { request_id });
        }
    }

    pub(crate) fn close_downloads_page(&mut self) {
        self.downloads.open = false;
        if let Some(tab_id) = self.browser.active_tab_id()
            && self
                .browser
                .tab(tab_id)
                .is_some_and(|tab| tab.url.starts_with("solene://downloads"))
        {
            self.navigate_tab(tab_id, TabState::NEW_TAB_URL.to_string());
        }
    }

    pub(crate) fn on_download_path_requested(
        &mut self,
        path_id: DownloadPathId,
        suggested_path: String,
    ) -> bool {
        self.show_download_path_prompt(path_id, suggested_path)
    }

    pub(crate) fn on_download_changed(
        &mut self,
        change: DownloadChange,
        download: DownloadEntry,
    ) -> bool {
        match change {
            DownloadChange::Added | DownloadChange::Updated => {
                let changed = self.downloads.entries.get(&download.id) != Some(&download);
                self.downloads.entries.insert(download.id, download);
                changed
            }
            DownloadChange::Removed => self.downloads.entries.remove(&download.id).is_some(),
        }
    }

    pub(crate) fn download_action(&mut self, download_id: u64, action: DownloadAction) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::DownloadAction {
            request_id,
            download_id,
            action,
        });
    }

    pub(crate) fn open_download(&mut self, destination: &str) {
        self.open_download_location(Path::new(destination));
    }

    pub(crate) fn show_download_in_folder(&mut self, destination: &str) {
        let path = Path::new(destination);
        let folder = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(path);
        self.open_download_location(folder);
    }

    fn open_download_location(&mut self, path: &Path) {
        self.downloads.open_error = None;
        if path.as_os_str().is_empty()
            || !path.is_absolute()
            || path.to_str().is_none_or(str::is_empty)
        {
            self.downloads.open_error =
                Some("This download has no local path to open.".to_string());
            return;
        }
        match std::process::Command::new("xdg-open").arg(path).spawn() {
            Ok(mut child) => {
                let _ = std::thread::Builder::new()
                    .name("solene-child-reaper".to_string())
                    .spawn(move || {
                        let _ = child.wait();
                    });
            }
            Err(_) => {
                self.downloads.open_error =
                    Some("Couldn't open the download location.".to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use rune::{Env, Runtime};
    use solene_core::{LoadState, RequestId, ViewId};
    use solene_engine::{
        DownloadChange, DownloadEntry, DownloadStatus, Engine, EngineCapabilities, EngineCommand,
        EngineError, EngineEvent, WakeCallback,
    };

    type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
    type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

    struct TestEngine {
        commands: CommandLog,
        events: EventQueue,
    }

    impl Engine for TestEngine {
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

    fn test_state() -> (State, CommandLog, EventQueue) {
        let commands = Arc::new(Mutex::new(Vec::new()));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let engine = TestEngine {
            commands: Arc::clone(&commands),
            events: Arc::clone(&events),
        };
        (State::for_test(Box::new(engine)), commands, events)
    }

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn entry(id: u64, status: DownloadStatus) -> DownloadEntry {
        DownloadEntry {
            id,
            url: format!("https://example.com/file-{id}.bin"),
            destination: format!("/tmp/file-{id}.bin"),
            status,
            is_private: false,
            downloaded_size: 512,
            total_size: Some(1024),
            can_resume: true,
            can_retry: true,
            waiting_to_retry: false,
            error: None,
        }
    }

    fn runtime(state: State) -> Runtime<State> {
        Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        )
    }

    #[test]
    fn download_events_update_entries_and_removed_entries_are_dropped() {
        let (mut state, _commands, _events) = test_state();
        let first = entry(1, DownloadStatus::InProgress);
        assert!(state.on_download_changed(DownloadChange::Added, first.clone()));
        assert!(!state.on_download_changed(DownloadChange::Added, first.clone()));
        assert_eq!(state.downloads.entries.len(), 1);

        let mut updated = first.clone();
        updated.status = DownloadStatus::Paused;
        updated.downloaded_size = 768;
        assert!(state.on_download_changed(DownloadChange::Updated, updated.clone()));
        assert_eq!(
            state.downloads.entries.get(&1).unwrap().status,
            DownloadStatus::Paused
        );
        assert!(state.on_download_changed(DownloadChange::Removed, updated));
        assert!(state.downloads.entries.is_empty());
        assert!(
            !state
                .on_download_changed(DownloadChange::Removed, entry(1, DownloadStatus::Completed))
        );
    }

    #[test]
    fn open_downloads_page_navigates_the_active_tab_and_requests_sync() {
        let (mut state, commands, _events) = test_state();
        state.open_downloads_page();
        assert!(state.downloads.open);
        let tab_id = state.browser.active_tab_id().unwrap();
        assert!(
            state
                .browser
                .tab(tab_id)
                .unwrap()
                .url
                .starts_with("solene://downloads")
        );
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .any(|command| matches!(command, EngineCommand::SyncDownloads { .. }))
        );
    }

    #[test]
    fn navigating_to_downloads_url_requests_sync() {
        let (mut state, commands, _events) = test_state();
        state.navigate_active("solene://downloads");
        assert!(state.downloads.open);
        let tab = state.browser.active_tab().unwrap();
        assert!(tab.url.starts_with("solene://downloads"));
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .any(|command| matches!(command, EngineCommand::SyncDownloads { .. })),
            "direct navigation to solene://downloads must sync: {sent:?}"
        );
    }

    #[test]
    fn downloads_page_renders_empty_state() {
        let (mut state, _commands, _events) = test_state();
        state.open_downloads_page();
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("downloads-page").is_some());
        assert!(rt.find("downloads-empty").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("No downloads yet"))
        }));
    }

    #[test]
    fn downloads_page_renders_rows_actions_and_filters_private_entries() {
        let (mut state, commands, events) = test_state();
        state.open_downloads_page();
        let _ = take_commands(&commands);
        let mut completed = entry(1, DownloadStatus::Completed);
        completed.destination = "/tmp/report.pdf".to_string();
        completed.url = "https://example.com/files/report.pdf".to_string();
        completed.downloaded_size = 2048;
        completed.total_size = Some(2048);
        let mut active = entry(2, DownloadStatus::InProgress);
        active.destination = "/tmp/archive.zip".to_string();
        active.url = "https://cdn.example.org/archive.zip".to_string();
        active.downloaded_size = 512;
        active.total_size = Some(2048);
        let mut private = entry(3, DownloadStatus::Failed);
        private.is_private = true;
        private.destination = "/tmp/private.bin".to_string();
        private.error = Some("Network error".to_string());
        for download in [completed, active, private] {
            events
                .lock()
                .unwrap()
                .push_back(EngineEvent::DownloadChanged {
                    change: DownloadChange::Added,
                    download,
                });
        }
        assert!(state.drain_engine());

        let mut rt = runtime(state);
        rt.frame(0.0);
        for key in [
            "downloads-page",
            "downloads-title",
            "download-1",
            "download-name-1",
            "download-url-1",
            "download-status-1",
            "download-progress-1",
            "download-bytes-1",
            "download-percent-1",
            "download-2",
            "download-pause-2",
            "download-cancel-2",
            "download-open-1",
            "download-folder-1",
            "download-remove-1",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        assert!(
            rt.find("download-3").is_none(),
            "private row must be hidden"
        );
        assert!(rt.find("download-resume-2").is_none());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("report.pdf") && label.contains("Completed"))
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("1.0 KB") || label.contains("100%"))
        }));

        // Private window shows only private downloads, with Retry and error text.
        rt.update(|s, _| s.private_window = true);
        rt.frame(0.0);
        assert!(rt.find("download-3").is_some());
        assert!(rt.find("download-retry-3").is_some());
        assert!(rt.find("download-remove-3").is_some());
        assert!(rt.find("download-error-3").is_some());
        assert!(rt.find("download-1").is_none());
        assert!(rt.find("download-2").is_none());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("Network error"))
        }));

        // Action helpers send DownloadAction commands for the target download.
        rt.update(|s, _| {
            s.download_action(1, DownloadAction::Remove);
            s.download_action(2, DownloadAction::Pause);
            s.download_action(2, DownloadAction::Resume);
            s.download_action(2, DownloadAction::Cancel);
            s.download_action(3, DownloadAction::Retry);
        });
        let sent = take_commands(&commands);
        let actions: Vec<(u64, DownloadAction)> = sent
            .iter()
            .filter_map(|command| match command {
                EngineCommand::DownloadAction {
                    download_id,
                    action,
                    ..
                } => Some((*download_id, *action)),
                _ => None,
            })
            .collect();
        assert_eq!(
            actions,
            [
                (1, DownloadAction::Remove),
                (2, DownloadAction::Pause),
                (2, DownloadAction::Resume),
                (2, DownloadAction::Cancel),
                (3, DownloadAction::Retry),
            ]
        );
    }

    #[test]
    fn paused_and_waiting_downloads_render_their_status_and_resume_button() {
        let (mut state, _commands, _events) = test_state();
        state.open_downloads_page();
        let mut paused = entry(4, DownloadStatus::Paused);
        paused.is_private = true;
        paused.waiting_to_retry = true;
        state.private_window = true;
        assert!(state.on_download_changed(DownloadChange::Added, paused));
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("download-4").is_some());
        assert!(rt.find("download-resume-4").is_some());
        assert!(rt.find("download-cancel-4").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("Waiting to retry"))
        }));
    }
}
