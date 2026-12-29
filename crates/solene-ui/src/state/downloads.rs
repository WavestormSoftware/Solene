//! Downloads page and state. Owned by the phase 3 downloads/prompts builder.

use super::*;
use std::collections::BTreeMap;
use std::path::Path;

use solene_core::{DownloadPathId, TabState};
use solene_engine::{DownloadAction, DownloadChange, DownloadEntry, EngineCommand};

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
        self.downloads.open_error = None;
        let path = Path::new(destination);
        if path.as_os_str().is_empty()
            || !path.is_absolute()
            || path.to_str().is_none_or(str::is_empty)
        {
            self.downloads.open_error =
                Some("This download has no local path to open.".to_string());
            return;
        }
        let assessment = assess_download_open_risk(path);
        self.show_open_download_prompt(destination.to_string(), assessment);
    }

    pub(crate) fn show_download_in_folder(&mut self, destination: &str) {
        let path = Path::new(destination);
        let folder = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(path);
        if !folder.is_dir() {
            self.downloads.open_error =
                Some("This download folder does not exist on disk.".to_string());
            return;
        }
        self.open_download_location(folder);
    }

    pub(crate) fn open_download_location(&mut self, path: &Path) {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DownloadRiskAssessment {
    pub(crate) high_risk: bool,
    pub(crate) display_name: String,
    pub(crate) reasons: Vec<String>,
}

const EXECUTABLE_OR_LAUNCHER_EXTS: &[&str] = &[
    "desktop",
    "directory",
    "sh",
    "bash",
    "zsh",
    "fish",
    "csh",
    "ksh",
    "py",
    "pyw",
    "pl",
    "rb",
    "js",
    "mjs",
    "cjs",
    "ts",
    "php",
    "lua",
    "jar",
    "appimage",
    "run",
    "bin",
    "elf",
    "out",
    "command",
    "exe",
    "msi",
    "bat",
    "cmd",
    "ps1",
    "vbs",
    "hta",
    "scr",
    "pif",
    "com",
    "lnk",
    "url",
    "reg",
    "iso",
    "img",
    "dmg",
    "pkg",
    "deb",
    "rpm",
    "flatpakref",
];

const DOCUMENT_OR_MEDIA_EXTS: &[&str] = &[
    "pdf", "txt", "doc", "docx", "odt", "rtf", "csv", "xls", "xlsx", "ppt", "pptx", "png", "jpg",
    "jpeg", "gif", "webp", "svg", "mp3", "mp4", "mkv", "wav", "zip",
];

fn has_bidi_or_control(name: &str) -> bool {
    name.chars().any(|ch| {
        ch.is_control()
            || matches!(
                ch,
                '\u{061C}'
                    | '\u{200E}'
                    | '\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
            )
    })
}

fn sanitize_filename_for_display(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|&ch| {
            !ch.is_control()
                && !matches!(
                    ch,
                    '\u{061C}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
        .collect();
    if cleaned.trim().is_empty() {
        "Unnamed file".to_string()
    } else {
        cleaned
    }
}

pub(crate) fn assess_download_open_risk(path: &Path) -> DownloadRiskAssessment {
    use std::io::Read;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    let raw_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let display_name = sanitize_filename_for_display(raw_name);
    let mut reasons = Vec::new();

    if has_bidi_or_control(raw_name) {
        reasons.push(
            "Filename contains hidden bidirectional or control characters that can disguise its real type."
                .to_string(),
        );
    }

    let trimmed_name = raw_name.trim_end_matches([' ', '.']);
    let parts: Vec<&str> = trimmed_name
        .split('.')
        .filter(|part| !part.is_empty())
        .collect();
    let final_ext = if parts.len() >= 2 {
        Some(parts[parts.len() - 1].to_ascii_lowercase())
    } else {
        None
    };
    let prev_ext = if parts.len() >= 3 {
        Some(parts[parts.len() - 2].trim().to_ascii_lowercase())
    } else {
        None
    };

    let ext_is_executable = final_ext
        .as_deref()
        .is_some_and(|ext| EXECUTABLE_OR_LAUNCHER_EXTS.contains(&ext));

    if let Some(ext) = final_ext.as_deref() {
        if ext == "desktop" || ext == "directory" {
            reasons.push(
                "Desktop launcher (.desktop) files can execute arbitrary commands when opened."
                    .to_string(),
            );
        } else if ext_is_executable {
            reasons.push(format!(
                "Files ending in .{ext} are programs, scripts, or packages that can run code."
            ));
        }
    }

    if ext_is_executable
        && prev_ext
            .as_deref()
            .is_some_and(|ext| DOCUMENT_OR_MEDIA_EXTS.contains(&ext))
    {
        reasons.push(format!(
            "Misleading double extension: looks like a .{} file but ends in .{}.",
            prev_ext.as_deref().unwrap_or(""),
            final_ext.as_deref().unwrap_or("")
        ));
    }

    if raw_name.contains("     ") {
        reasons.push(
            "Filename contains long runs of spaces that can hide the real extension.".to_string(),
        );
    }

    if let Ok(sym_meta) = std::fs::symlink_metadata(path) {
        if sym_meta.file_type().is_symlink() {
            reasons.push("This download is a symbolic link to another location.".to_string());
        }
        #[cfg(unix)]
        if sym_meta.is_file() && (sym_meta.permissions().mode() & 0o111) != 0 {
            reasons.push("This file has executable permissions set.".to_string());
        }
    }

    if let Ok(file) = std::fs::File::open(path)
        && file.metadata().is_ok_and(|meta| meta.is_file())
    {
        let mut header = Vec::with_capacity(512);
        if file.take(512).read_to_end(&mut header).is_ok() {
            if header.starts_with(b"\x7fELF") {
                reasons.push("File contents are a Linux executable program (ELF).".to_string());
            } else if header.starts_with(b"#!") {
                reasons.push("File starts with a script interpreter header (#!).".to_string());
            } else if header.starts_with(b"MZ") {
                reasons.push("File contents look like an executable binary (MZ).".to_string());
            } else if std::str::from_utf8(&header)
                .is_ok_and(|text| text.contains("[Desktop Entry]"))
            {
                reasons
                    .push("File contents contain a [Desktop Entry] launcher section.".to_string());
            }
        }
    }

    let high_risk = !reasons.is_empty();
    DownloadRiskAssessment {
        high_risk,
        display_name,
        reasons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use rune::{Env, Runtime};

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
            bytes_per_second: 0,
            error: None,
        }
    }

    fn runtime(state: State) -> Runtime<crate::shell::Shell> {
        Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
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

    #[test]
    fn open_download_warns_before_spawning_and_flags_risky_or_misleading_files() {
        let dir = std::env::temp_dir().join(format!(
            "solene-dl-risk-{}-{}",
            std::process::id(),
            super::next_test_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let desktop = dir.join("invoice.pdf.desktop");
        std::fs::write(&desktop, "[Desktop Entry]\nType=Application\nExec=sh\n").unwrap();
        let desktop_risk = assess_download_open_risk(&desktop);
        assert!(desktop_risk.high_risk);
        assert!(desktop_risk.reasons.iter().any(|r| r.contains(".desktop")));
        assert!(
            desktop_risk
                .reasons
                .iter()
                .any(|r| r.contains("double extension"))
        );

        let disguised = dir.join("readme.txt");
        std::fs::write(&disguised, "#!/bin/sh\necho hi\n").unwrap();
        let disguised_risk = assess_download_open_risk(&disguised);
        assert!(disguised_risk.high_risk);
        assert!(disguised_risk.reasons.iter().any(|r| r.contains("#!")));

        let elf = dir.join("photo.png");
        std::fs::write(&elf, b"\x7fELF\x02\x01\x01\x00").unwrap();
        let elf_risk = assess_download_open_risk(&elf);
        assert!(elf_risk.high_risk);
        assert!(elf_risk.reasons.iter().any(|r| r.contains("ELF")));

        let bidi = dir.join("report_\u{202E}fdp.sh");
        let bidi_risk = assess_download_open_risk(&bidi);
        assert!(bidi_risk.high_risk);
        assert!(
            bidi_risk
                .reasons
                .iter()
                .any(|r| r.contains("bidirectional"))
        );
        assert!(!bidi_risk.display_name.contains('\u{202E}'));

        let plain = dir.join("notes.txt");
        std::fs::write(&plain, "hello world").unwrap();
        let plain_risk = assess_download_open_risk(&plain);
        assert!(!plain_risk.high_risk);

        // Clicking open_download MUST show a modal confirmation prompt (Cancel focused)
        // instead of launching xdg-open directly.
        let (mut state, _commands, _events) = test_state();
        state.open_download(desktop.to_str().unwrap());
        let prompt = state.current_prompt().expect("confirmation prompt");
        assert!(prompt.modal);
        assert_eq!(prompt.safe_label, "Cancel");
        assert!(prompt.message.contains("Desktop launcher"));
        let mut tx = rune::Tx::default();
        state.cancel_current_prompt(&mut tx);
        assert!(state.current_prompt().is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
