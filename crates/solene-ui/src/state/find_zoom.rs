//! Find in page, per-site zoom, context menus, search suggestions and private windows.
//! Owned by the phase 3 find/zoom/menus/windows builder.

use super::*;

use std::process::Command;

use rune::TextEdit;
use solene_engine::{AutocompleteSource, ContextMenuAction};

const OTHER_BROWSER_PROGRAMS: &[&str] = &[
    "firefox",
    "chromium",
    "chromium-browser",
    "google-chrome",
    "brave-browser",
    "vivaldi",
    "epiphany",
];

const PRIVATE_WINDOW_SKIP_VALUE_FLAGS: &[&str] = &[
    "--url",
    "--snap",
    "--scene",
    "--script",
    "--tree",
    "--inspect-socket",
];

const PRIVATE_WINDOW_SKIP_FLAGS: &[&str] = &["--private", "--settle"];

#[derive(Default)]
pub(crate) struct FindZoomState {
    pub(crate) find_open: bool,
    pub(crate) find_query: String,
    pub(crate) find_current: u32,
    pub(crate) find_total: Option<u32>,
    pub(crate) find_edit: TextEdit,
    pub(crate) zoom_by_view: HashMap<ViewId, f64>,
    pub(crate) context_menu: Option<solene_engine::ContextMenuRequested>,
    pub(crate) autocomplete_request: Option<RequestId>,
    pub(crate) autocomplete_entries: Vec<solene_engine::AutocompleteEntry>,
    pub(crate) last_search_config: Option<(String, bool)>,
}

/// The count shown at the right of the find bar.
pub(crate) fn find_count_text(state: &FindZoomState) -> String {
    if !state.find_open || state.find_query.trim().is_empty() {
        return String::new();
    }
    match state.find_total {
        Some(total) if total > 0 => {
            let current = (state.find_current + 1).min(total).max(1);
            format!("{current} of {total}")
        }
        _ => "No results".to_string(),
    }
}

pub(crate) fn zoom_percent_label(zoom: f64) -> Option<u32> {
    if zoom.is_finite() && (zoom - 1.0).abs() > 1e-6 {
        Some((zoom * 100.0).round().max(1.0) as u32)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OtherBrowserCommand {
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
}

/// Candidate browser launches, in order. An explicit environment override is
/// parsed as executable plus arguments (never passed through a shell).
pub(crate) fn other_browser_candidates(env_override: Option<&str>) -> Vec<OtherBrowserCommand> {
    if let Some(spec) = env_override.map(str::trim).filter(|spec| !spec.is_empty()) {
        let mut parts = spec.split_whitespace();
        if let Some(program) = parts.next() {
            return vec![OtherBrowserCommand {
                program: program.to_string(),
                args: parts.map(str::to_string).collect(),
            }];
        }
    }
    let mut candidates: Vec<OtherBrowserCommand> = OTHER_BROWSER_PROGRAMS
        .iter()
        .map(|program| OtherBrowserCommand {
            program: (*program).to_string(),
            args: Vec::new(),
        })
        .collect();
    candidates.push(OtherBrowserCommand {
        program: "xdg-open".to_string(),
        args: Vec::new(),
    });
    candidates
}

/// The exact argv for one candidate: program, its configured arguments, then
/// the URL as one argument so shell metacharacters in the URL stay literal.
pub(crate) fn other_browser_argv(candidate: &OtherBrowserCommand, url: &str) -> Vec<String> {
    let mut argv = Vec::with_capacity(candidate.args.len() + 2);
    argv.push(candidate.program.clone());
    argv.extend(candidate.args.iter().cloned());
    argv.push(url.to_string());
    argv
}

/// Arguments for a newly spawned private Solene window. Tooling flags, URLs
/// and the old `--private` are dropped so the child starts one normal private
/// window and never recurses through a snapshot or inspect flag.
pub(crate) fn private_window_args(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--private" || PRIVATE_WINDOW_SKIP_FLAGS.contains(&arg.as_str()) {
            continue;
        }
        if PRIVATE_WINDOW_SKIP_VALUE_FLAGS.contains(&arg.as_str()) {
            skip_next = true;
            continue;
        }
        if PRIVATE_WINDOW_SKIP_VALUE_FLAGS
            .iter()
            .any(|flag| arg.starts_with(&format!("{flag}=")))
            || arg.starts_with("--settle=")
        {
            continue;
        }
        if arg.starts_with("http://")
            || arg.starts_with("https://")
            || arg.starts_with("about:")
            || arg.starts_with("data:")
            || arg.starts_with("file://")
        {
            continue;
        }
        out.push(arg.clone());
    }
    out.push("--private".to_string());
    out
}

fn spawn_in_other_browser(url: &str, env_override: Option<&str>) -> bool {
    let explicit = env_override
        .map(str::trim)
        .is_some_and(|spec| !spec.is_empty());
    let candidates = other_browser_candidates(env_override);
    for candidate in candidates {
        let argv = other_browser_argv(&candidate, url);
        let Some((program, args)) = argv.split_first() else {
            continue;
        };
        match Command::new(program).args(args).spawn() {
            Ok(child) => {
                reap_child(child);
                return true;
            }
            Err(error) => {
                if explicit {
                    eprintln!("solene: failed to launch {program}: {error}");
                    return false;
                }
            }
        }
    }
    false
}

fn reap_child(mut child: std::process::Child) {
    let _ = std::thread::Builder::new()
        .name("solene-child-reaper".to_string())
        .spawn(move || {
            let _ = child.wait();
        });
}

impl State {
    pub(crate) fn open_find_bar(&mut self) {
        self.find_zoom.find_open = true;
        self.find_zoom.find_query = self.find_zoom.find_edit.text.clone();
        self.pending_focus = Some("find-input".to_string());
    }

    pub(crate) fn on_find_input_changed(&mut self) {
        let query = self.find_zoom.find_edit.text.clone();
        self.find_zoom.find_query = query.clone();
        self.find_zoom.find_current = 0;
        self.find_zoom.find_total = None;
        let Some(view_id) = self.active_view() else {
            self.find_zoom.find_total = if query.trim().is_empty() {
                None
            } else {
                Some(0)
            };
            return;
        };
        let request_id = self.next_request();
        if query.trim().is_empty() {
            self.send_untracked(EngineCommand::FindEnd {
                request_id,
                view_id,
            });
        } else {
            self.send_untracked(EngineCommand::FindInPage {
                request_id,
                view_id,
                query,
            });
        }
    }

    fn find_step(&mut self, forward: bool) {
        if !self.find_zoom.find_open {
            self.open_find_bar();
            return;
        }
        if self.find_zoom.find_query.trim().is_empty() {
            return;
        }
        let Some(view_id) = self.active_view() else {
            return;
        };
        let request_id = self.next_request();
        let command = if forward {
            EngineCommand::FindNext {
                request_id,
                view_id,
            }
        } else {
            EngineCommand::FindPrevious {
                request_id,
                view_id,
            }
        };
        self.send_untracked(command);
    }

    pub(crate) fn find_next(&mut self) {
        self.find_step(true);
    }

    pub(crate) fn find_previous(&mut self) {
        self.find_step(false);
    }

    pub(crate) fn close_find(&mut self) {
        if !self.find_zoom.find_open {
            return;
        }
        if let Some(view_id) = self.active_view() {
            let request_id = self.next_request();
            self.send_untracked(EngineCommand::FindEnd {
                request_id,
                view_id,
            });
        }
        self.find_zoom.find_open = false;
        self.find_zoom.find_query.clear();
        self.find_zoom.find_current = 0;
        self.find_zoom.find_total = None;
        self.find_zoom.find_edit = TextEdit::default();
        let focus_was_in_find = self
            .focused_key
            .as_deref()
            .is_some_and(|key| key.starts_with("find-"))
            || self.pending_focus.as_deref() == Some("find-input");
        if focus_was_in_find {
            self.pending_focus = Some("page-surface".to_string());
        }
    }

    fn send_zoom(&mut self, command: fn(RequestId, ViewId) -> EngineCommand) {
        let Some(view_id) = self.active_view() else {
            return;
        };
        let request_id = self.next_request();
        self.send_untracked(command(request_id, view_id));
    }

    pub(crate) fn zoom_in(&mut self) {
        self.send_zoom(|request_id, view_id| EngineCommand::ZoomIn {
            request_id,
            view_id,
        });
    }

    pub(crate) fn zoom_out(&mut self) {
        self.send_zoom(|request_id, view_id| EngineCommand::ZoomOut {
            request_id,
            view_id,
        });
    }

    pub(crate) fn zoom_reset(&mut self) {
        self.send_zoom(|request_id, view_id| EngineCommand::ZoomReset {
            request_id,
            view_id,
        });
    }

    pub(crate) fn active_zoom(&self) -> f64 {
        self.active_view()
            .and_then(|view_id| self.find_zoom.zoom_by_view.get(&view_id).copied())
            .unwrap_or(1.0)
    }

    pub(crate) fn active_zoom_percent(&self) -> Option<u32> {
        zoom_percent_label(self.active_zoom())
    }

    pub(crate) fn external_page_url(&self) -> Option<String> {
        let tab = self.browser.active_tab()?;
        let url = tab.url.trim();
        if !is_http_or_https(url) {
            return None;
        }
        Some(url.to_string())
    }

    pub(crate) fn open_in_other_browser(&mut self) {
        let Some(url) = self.external_page_url() else {
            return;
        };
        let solene_override = std::env::var("SOLENE_OTHER_BROWSER")
            .ok()
            .filter(|value| !value.trim().is_empty());
        let browser_override = if solene_override.is_none() {
            std::env::var("BROWSER")
                .ok()
                .filter(|value| !value.trim().is_empty())
        } else {
            None
        };
        let env_override = solene_override.as_deref().or(browser_override.as_deref());
        if !spawn_in_other_browser(&url, env_override) {
            eprintln!("solene: could not open the current page in another browser");
        }
    }

    pub(crate) fn open_private_window(&mut self) {
        let Ok(executable) = std::env::current_exe() else {
            eprintln!("solene: failed to locate the Solene executable for a private window");
            return;
        };
        let current_args: Vec<String> = std::env::args().skip(1).collect();
        let args = private_window_args(&current_args);
        match Command::new(executable).args(args).spawn() {
            Ok(child) => reap_child(child),
            Err(error) => eprintln!("solene: failed to open a private window: {error}"),
        }
    }

    pub(crate) fn on_find_in_page_result(
        &mut self,
        view_id: ViewId,
        current_match: u32,
        total_matches: Option<u32>,
    ) -> bool {
        if self.active_view() != Some(view_id) {
            return false;
        }
        let changed = self.find_zoom.find_current != current_match
            || self.find_zoom.find_total != total_matches;
        self.find_zoom.find_current = current_match;
        self.find_zoom.find_total = total_matches;
        changed
    }

    pub(crate) fn on_zoom_changed(&mut self, view_id: ViewId, zoom: f64) -> bool {
        if !zoom.is_finite() {
            return false;
        }
        let changed = self
            .find_zoom
            .zoom_by_view
            .get(&view_id)
            .is_none_or(|previous| (previous - zoom).abs() > 1e-9);
        if changed {
            self.find_zoom.zoom_by_view.insert(view_id, zoom);
        }
        changed
    }

    pub(crate) fn on_context_menu_requested(
        &mut self,
        request: solene_engine::ContextMenuRequested,
    ) -> bool {
        self.menu = None;
        self.close_suggestions();
        let keys = crate::view::menu_item_keys(self, &request);
        self.find_zoom.context_menu = Some(request);
        if let Some(first) = keys.first() {
            self.pending_focus = Some(first.clone());
        }
        true
    }

    pub(crate) fn move_context_menu_focus(&mut self, delta: isize) -> bool {
        let Some(request) = self.find_zoom.context_menu.as_ref() else {
            return false;
        };
        let keys = crate::view::menu_item_keys(self, request);
        if keys.is_empty() {
            return false;
        }
        let current = self
            .focused_key
            .as_deref()
            .or(self.pending_focus.as_deref())
            .and_then(|key| keys.iter().position(|candidate| candidate == key));
        let next = match current {
            Some(index) => ((index as isize + delta).rem_euclid(keys.len() as isize)) as usize,
            None if delta < 0 => keys.len() - 1,
            None => 0,
        };
        self.pending_focus = Some(keys[next].clone());
        true
    }

    pub(crate) fn close_context_menu(&mut self) {
        let was_open = self.find_zoom.context_menu.take().is_some();
        let focus_was_in_menu = self
            .focused_key
            .as_deref()
            .is_some_and(|key| key.starts_with("ctx-"));
        if was_open || focus_was_in_menu {
            self.pending_focus = Some("page-surface".to_string());
        }
    }

    pub(crate) fn context_menu_action(&mut self, view_id: ViewId, action: ContextMenuAction) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ContextMenuAction {
            request_id,
            view_id,
            action,
        });
    }

    pub(crate) fn extension_context_menu_click(&mut self, view_id: ViewId, item_id: u64) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionContextMenuClick {
            request_id,
            view_id,
            item_id,
            modifiers: 0,
        });
    }

    pub(crate) fn context_download(&mut self, view_id: ViewId, url: String, prompt_for_path: bool) {
        let trimmed = url.trim();
        if trimmed.is_empty() || is_solene_scheme(trimmed) {
            return;
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::DownloadUrl {
            request_id,
            view_id,
            url: trimmed.to_string(),
            prompt_for_path,
        });
    }

    pub(crate) fn open_url_in_new_tab(&mut self, url: &str) {
        let trimmed = url.trim();
        if !is_page_context_navigable(trimmed) {
            return;
        }
        self.new_tab();
        self.navigate_active(trimmed);
    }

    pub(crate) fn search_in_new_tab(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let url = search_url(&self.config, query);
        self.open_url_in_new_tab(&url);
    }

    pub(crate) fn on_autocomplete_results(
        &mut self,
        request_id: RequestId,
        entries: Vec<solene_engine::AutocompleteEntry>,
    ) -> bool {
        if self.find_zoom.autocomplete_request != Some(request_id) {
            return false;
        }
        let allow_search = self.config.search.suggestions && !self.private_window;
        let mut changed = false;
        for entry in entries {
            if !allow_search && entry.source == AutocompleteSource::Search {
                continue;
            }
            if entry.url.trim().is_empty() {
                continue;
            }
            if let Some(existing) = self
                .find_zoom
                .autocomplete_entries
                .iter_mut()
                .find(|existing| existing.url == entry.url)
            {
                if existing.source == AutocompleteSource::Search
                    && entry.source == AutocompleteSource::History
                {
                    *existing = entry;
                    changed = true;
                }
            } else {
                self.find_zoom.autocomplete_entries.push(entry);
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn sync_search_engine(&mut self) -> bool {
        let suggestions_enabled = self.config.search.suggestions && !self.private_window;
        let key = (self.config.search.default.clone(), suggestions_enabled);
        if !suggestions_enabled {
            // Turning remote suggestions off also makes any in-flight
            // autocomplete answer stale, so a late remote result cannot land.
            self.find_zoom.autocomplete_request = None;
        }
        if self.find_zoom.last_search_config.as_ref() == Some(&key) {
            return false;
        }
        if self
            .find_zoom
            .last_search_config
            .as_ref()
            .is_some_and(|(_, old)| *old && !suggestions_enabled)
        {
            // Turning remote suggestions off also drops already-fetched search
            // rows; local history rows stay available.
            self.find_zoom
                .autocomplete_entries
                .retain(|entry| entry.source != AutocompleteSource::Search);
        }
        self.find_zoom.last_search_config = Some(key.clone());
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ConfigureSearch {
            request_id,
            engine: key.0,
            suggestions: key.1,
        });
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use solene_engine::{Engine, EngineCapabilities, EngineError, EngineEvent, WakeCallback};

    type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
    type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

    struct FakeEngine {
        commands: CommandLog,
        events: EventQueue,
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
        let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
        let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
        let engine = FakeEngine {
            commands: Arc::clone(&commands),
            events: Arc::clone(&events),
        };
        (State::for_test(Box::new(engine)), commands, events)
    }

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn with_active_view(state: &mut State, view_id: ViewId) {
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "https://example.com/".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(tab, Some(view_id));
        state.sync_view_state();
    }

    #[test]
    fn find_bar_opens_focuses_and_sends_queries() {
        let (mut state, commands, _events) = fake_state();
        with_active_view(&mut state, ViewId::new(5));
        let _ = take_commands(&commands);

        state.open_find_bar();
        assert!(state.find_zoom.find_open);
        assert_eq!(state.pending_focus.as_deref(), Some("find-input"));

        state.find_zoom.find_edit.text = "needle".to_string();
        state.on_find_input_changed();
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::FindInPage { view_id, query, .. }]
                if *view_id == ViewId::new(5) && query == "needle"
        ));
        assert_eq!(state.find_zoom.find_query, "needle");

        state.find_next();
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::FindNext { view_id, .. }] if *view_id == ViewId::new(5)
        ));
        state.find_previous();
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::FindPrevious { view_id, .. }] if *view_id == ViewId::new(5)
        ));

        state.find_zoom.find_edit.text.clear();
        state.on_find_input_changed();
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::FindEnd { view_id, .. }] if *view_id == ViewId::new(5)
        ));

        state.find_zoom.find_edit.text = "again".to_string();
        state.on_find_input_changed();
        let _ = take_commands(&commands);
        state.close_find();
        assert!(!state.find_zoom.find_open);
        assert!(state.find_zoom.find_query.is_empty());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::FindEnd { view_id, .. }] if *view_id == ViewId::new(5)
        ));
    }

    #[test]
    fn find_result_counts_only_for_the_active_view() {
        let (mut state, _commands, _events) = fake_state();
        with_active_view(&mut state, ViewId::new(5));
        state.open_find_bar();
        state.find_zoom.find_edit.text = "wiki".to_string();
        state.on_find_input_changed();
        assert_eq!(find_count_text(&state.find_zoom), "No results");

        assert!(!state.on_find_in_page_result(ViewId::new(9), 1, Some(4)));
        assert_eq!(state.find_zoom.find_total, None);

        assert!(state.on_find_in_page_result(ViewId::new(5), 0, Some(3)));
        assert_eq!(find_count_text(&state.find_zoom), "1 of 3");
        assert!(state.on_find_in_page_result(ViewId::new(5), 2, Some(3)));
        assert_eq!(find_count_text(&state.find_zoom), "3 of 3");
        assert!(state.on_find_in_page_result(ViewId::new(5), 0, None));
        assert_eq!(find_count_text(&state.find_zoom), "No results");
        assert!(!state.on_find_in_page_result(ViewId::new(5), 0, None));
    }

    #[test]
    fn find_next_opens_the_bar_when_closed() {
        let (mut state, commands, _events) = fake_state();
        with_active_view(&mut state, ViewId::new(5));
        let _ = take_commands(&commands);
        state.find_next();
        assert!(state.find_zoom.find_open);
        assert_eq!(state.pending_focus.as_deref(), Some("find-input"));
        assert!(take_commands(&commands).is_empty());
    }

    #[test]
    fn zoom_commands_target_active_view_and_track_changes() {
        let (mut state, commands, _events) = fake_state();
        state.zoom_in();
        assert!(take_commands(&commands).is_empty());

        with_active_view(&mut state, ViewId::new(5));
        let _ = take_commands(&commands);
        state.zoom_in();
        state.zoom_out();
        state.zoom_reset();
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [
                EngineCommand::ZoomIn { view_id: a, .. },
                EngineCommand::ZoomOut { view_id: b, .. },
                EngineCommand::ZoomReset { view_id: c, .. },
            ] if *a == ViewId::new(5) && *b == ViewId::new(5) && *c == ViewId::new(5)
        ));
        assert_eq!(state.active_zoom_percent(), None);
        assert!(state.on_zoom_changed(ViewId::new(5), 1.1));
        assert_eq!(state.active_zoom_percent(), Some(110));
        assert!(!state.on_zoom_changed(ViewId::new(5), 1.1));
        assert!(state.on_zoom_changed(ViewId::new(5), 1.0));
        assert_eq!(state.active_zoom_percent(), None);
    }

    #[test]
    fn context_menu_requests_store_and_close() {
        let (mut state, commands, _events) = fake_state();
        let request = solene_engine::ContextMenuRequested {
            view_id: ViewId::new(4),
            kind: solene_engine::ContextMenuKind::Page,
            x: 10,
            y: 20,
            is_editable: false,
            link_url: None,
            page_url: Some("https://example.com/".to_string()),
            selected_text: None,
            image_can_be_copied: false,
            image_mime_type: None,
            has_media: false,
            extension_menus_json: None,
        };
        assert!(state.on_context_menu_requested(request.clone()));
        assert_eq!(state.find_zoom.context_menu, Some(request));
        state.context_menu_action(ViewId::new(4), ContextMenuAction::SelectAll);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ContextMenuAction {
                view_id,
                action: ContextMenuAction::SelectAll,
                ..
            }] if *view_id == ViewId::new(4)
        ));
        state.context_download(
            ViewId::new(4),
            "https://example.com/a.bin".to_string(),
            true,
        );
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::DownloadUrl {
                view_id,
                url,
                prompt_for_path: true,
                ..
            }] if *view_id == ViewId::new(4) && url == "https://example.com/a.bin"
        ));
        state.close_context_menu();
        assert!(state.find_zoom.context_menu.is_none());
    }

    #[test]
    fn autocomplete_results_ignore_stale_requests_and_merge() {
        let (mut state, commands, _events) = fake_state();
        state.config.search.suggestions = true;
        let _ = state.sync_search_engine();
        let _ = take_commands(&commands);
        state.suggestions_open = true;
        state.address_edit.text = "rust".to_string();
        state.on_address_typed();
        let sent = take_commands(&commands);
        let request_id = match sent.as_slice() {
            [
                EngineCommand::AutocompleteQuery {
                    request_id,
                    query,
                    limit,
                },
            ] => {
                assert_eq!(query, "rust");
                assert_eq!(*limit, 8);
                *request_id
            }
            other => panic!("expected AutocompleteQuery, got {other:?}"),
        };
        assert_eq!(state.find_zoom.autocomplete_request, Some(request_id));

        let history = solene_engine::AutocompleteEntry {
            url: "https://www.rust-lang.org/".to_string(),
            title: "Rust".to_string(),
            subtitle: "rust-lang.org".to_string(),
            source: AutocompleteSource::History,
        };
        let search = solene_engine::AutocompleteEntry {
            url: "https://duckduckgo.com/?q=rust".to_string(),
            title: "Search DuckDuckGo for rust".to_string(),
            subtitle: "Search suggestion".to_string(),
            source: AutocompleteSource::Search,
        };
        assert!(!state.on_autocomplete_results(RequestId::new(999), vec![search.clone()]));
        assert!(state.find_zoom.autocomplete_entries.is_empty());
        assert!(state.on_autocomplete_results(request_id, vec![history.clone()]));
        assert!(state.on_autocomplete_results(request_id, vec![search.clone()]));
        assert_eq!(state.find_zoom.autocomplete_entries.len(), 2);
        // Duplicate updates do not grow the list.
        assert!(!state.on_autocomplete_results(request_id, vec![history.clone(), search.clone()]));
        assert_eq!(state.find_zoom.autocomplete_entries.len(), 2);

        let suggestions = state.suggestions_combined();
        assert!(suggestions.iter().any(|item| item.url == history.url));
        assert!(suggestions.iter().any(|item| item.url == search.url));
        assert_eq!(
            suggestions
                .iter()
                .filter(|item| item.url == history.url)
                .count(),
            1
        );
        assert!(suggestions.len() <= 8);
        assert!(suggestions.last().is_some_and(|item| item.search));
    }

    #[test]
    fn disabled_autocomplete_filters_search_entries_and_drops_outstanding_request() {
        let (mut state, commands, _events) = fake_state();
        // Privacy default: remote search suggestions start disabled.
        assert!(!state.config.search.suggestions);
        assert!(!state.sync_search_engine());
        let _ = take_commands(&commands);

        let request_id = RequestId::new(4242);
        state.find_zoom.autocomplete_request = Some(request_id);
        let history = solene_engine::AutocompleteEntry {
            url: "https://www.rust-lang.org/".to_string(),
            title: "Rust".to_string(),
            subtitle: "rust-lang.org".to_string(),
            source: AutocompleteSource::History,
        };
        let search = solene_engine::AutocompleteEntry {
            url: "https://duckduckgo.com/?q=rust".to_string(),
            title: "Search DuckDuckGo for rust".to_string(),
            subtitle: "Search suggestion".to_string(),
            source: AutocompleteSource::Search,
        };

        // A search-only answer is ignored entirely.
        assert!(!state.on_autocomplete_results(request_id, vec![search.clone()]));
        assert!(state.find_zoom.autocomplete_entries.is_empty());

        // Mixed answers may still add local history, but never Search rows.
        assert!(state.on_autocomplete_results(request_id, vec![search.clone(), history.clone()]));
        assert_eq!(state.find_zoom.autocomplete_entries.len(), 1);
        assert!(
            state
                .find_zoom
                .autocomplete_entries
                .iter()
                .all(|entry| entry.source != AutocompleteSource::Search)
        );
        assert_eq!(state.find_zoom.autocomplete_entries[0].url, history.url);

        // syncing while suggestions are off drops any outstanding request, so
        // a late result with that request id is rejected.
        let late_request = RequestId::new(4243);
        state.find_zoom.autocomplete_request = Some(late_request);
        assert!(!state.sync_search_engine());
        assert_eq!(state.find_zoom.autocomplete_request, None);
        assert!(!state.on_autocomplete_results(late_request, vec![history]));
        assert_eq!(state.find_zoom.autocomplete_entries.len(), 1);
    }

    #[test]
    fn address_suggestions_include_bookmarks_and_dedupe_urls() {
        let (mut state, _commands, _events) = fake_state();
        state.store.bookmarks().add(
            solene_store::ROOT_FOLDER,
            None,
            "Example Bookmark",
            "https://example.com/",
        );
        state.address_edit.text = "example".to_string();
        state.suggestions_open = true;
        let list = state.suggestions_combined();
        assert!(list.iter().any(|item| item.title == "Example Bookmark"));
        assert!(list.iter().any(|item| item.url == "https://example.com/"));
        assert!(list.iter().filter(|item| item.search).count() <= 1);
        assert!(list.last().is_some_and(|item| item.search));
        assert!(list.len() <= 8);
        let mut seen = std::collections::HashSet::new();
        for item in &list {
            let key = item.url.trim_end_matches('/').to_ascii_lowercase();
            assert!(seen.insert(key), "duplicate suggestion URL {}", item.url);
        }

        state.address_edit.text.clear();
        let empty = state.suggestions_combined();
        assert_eq!(empty[0].title, "Example Bookmark");
        assert!(empty.len() <= 8);
    }

    #[test]
    fn first_address_typing_sends_privacy_default_configure_before_query() {
        let (mut state, commands, _events) = fake_state();
        state.address_edit.text = "rust".to_string();
        state.on_address_typed();
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [
                EngineCommand::ConfigureSearch {
                    engine,
                    suggestions: false,
                    ..
                },
                EngineCommand::AutocompleteQuery { query, limit: 8, .. },
            ] if engine == "duckduckgo" && query == "rust"
        ));
    }

    #[test]
    fn search_configuration_is_sent_once_and_privacy_default_is_false() {
        let (mut state, commands, _events) = fake_state();
        assert!(!state.sync_search_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ConfigureSearch {
                engine,
                suggestions: false,
                ..
            }] if engine == "duckduckgo"
        ));
        assert!(!state.sync_search_engine());
        assert!(take_commands(&commands).is_empty());

        state.config.search.default = "kagi".to_string();
        state.config.search.suggestions = true;
        assert!(!state.sync_search_engine());
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ConfigureSearch {
                engine,
                suggestions: true,
                ..
            }] if engine == "kagi"
        ));
    }

    #[test]
    fn private_window_marks_tabs_and_skips_external_urls() {
        let (mut state, _commands, _events) = fake_state();
        assert!(!state.private_window);
        state.set_private_window(true);
        assert!(state.private_window);
        assert!(state.browser.tabs.iter().all(|tab| tab.private));
        state.new_tab();
        assert!(state.browser.active_tab().is_some_and(|tab| tab.private));
        // New Tab has no external URL.
        assert!(state.external_page_url().is_none());
    }

    #[test]
    fn other_browser_candidates_parse_env_and_keep_url_as_one_arg() {
        let explicit = other_browser_candidates(Some("firefox --new-window"));
        assert_eq!(explicit.len(), 1);
        assert_eq!(explicit[0].program, "firefox");
        assert_eq!(explicit[0].args, vec!["--new-window"]);
        let argv = other_browser_argv(&explicit[0], "https://example.com/?a=1&b=two words");
        assert_eq!(
            argv,
            vec![
                "firefox",
                "--new-window",
                "https://example.com/?a=1&b=two words"
            ]
        );

        let defaults = other_browser_candidates(None);
        let programs: Vec<&str> = defaults.iter().map(|c| c.program.as_str()).collect();
        assert_eq!(
            programs,
            vec![
                "firefox",
                "chromium",
                "chromium-browser",
                "google-chrome",
                "brave-browser",
                "vivaldi",
                "epiphany",
                "xdg-open",
            ]
        );
        assert!(other_browser_candidates(Some("   ")).len() == defaults.len());
    }

    #[test]
    fn private_window_args_drop_tooling_and_urls_and_add_private_once() {
        let input: Vec<String> = [
            "--mock",
            "--private",
            "--config",
            "/tmp/solene.toml",
            "--url",
            "https://example.com/",
            "--snap",
            "out.png",
            "--tree",
            "tree.json",
            "--scene",
            "dark",
            "--script",
            "script.json",
            "--settle",
            "--inspect-socket",
            "/tmp/sock",
            "--profile-dir=/tmp/profile",
            "https://other.example/",
            "--theme-name",
            "wavestorm",
        ]
        .iter()
        .map(|value| (*value).to_string())
        .collect();
        let out = private_window_args(&input);
        assert_eq!(
            out,
            vec![
                "--mock",
                "--config",
                "/tmp/solene.toml",
                "--profile-dir=/tmp/profile",
                "--theme-name",
                "wavestorm",
                "--private",
            ]
        );
        // Running the helper again never duplicates --private.
        assert_eq!(private_window_args(&out), out);
    }

    #[test]
    fn external_url_is_none_for_internal_pages() {
        let (mut state, _commands, _events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        for blocked in [
            "solene://history",
            "SOLENE://settings",
            "file:///tmp/evil.desktop",
            "data:text/html,hi",
            "javascript:alert(1)",
            "about:blank",
        ] {
            if let Some(tab) = state.browser.tab_mut(tab) {
                tab.url = blocked.to_string();
            }
            assert!(
                state.external_page_url().is_none(),
                "expected {blocked} to be rejected by external_page_url"
            );
        }
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "https://example.com/path".to_string();
        }
        assert_eq!(
            state.external_page_url().as_deref(),
            Some("https://example.com/path")
        );
    }

    #[test]
    fn untrusted_paths_cannot_reach_solene_or_file_urls() {
        let (mut state, commands, _events) = fake_state();
        let initial_tabs = state.browser.tabs.len();
        state.open_url_in_new_tab("solene://extensions");
        state.open_url_in_new_tab("SOLENE://settings");
        state.open_url_in_new_tab("file:///etc/passwd");
        state.open_url_in_new_tab("javascript:alert(1)");
        assert_eq!(state.browser.tabs.len(), initial_tabs);

        let tab_id = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab_id, Some(ViewId::new(42)));
        if let Some(tab) = state.browser.tab_mut(tab_id) {
            tab.url = "https://evil.example/".to_string();
        }
        // Engine events cannot hijack a live web view into a solene:// internal page.
        assert!(!state.handle_engine_event(EngineEvent::UrlChanged {
            view_id: ViewId::new(42),
            url: "solene://extensions".to_string(),
        }));
        assert_eq!(
            state.browser.tab(tab_id).unwrap().url,
            "https://evil.example/"
        );

        // Popup requests targeting solene:// or file:// from an https opener are rejected.
        state.mark_user_action();
        let changed = state.on_popup_requested(
            RequestId::new(10),
            Some(ViewId::new(42)),
            "solene://extensions".to_string(),
            true,
            true,
        );
        assert!(!changed);
        assert!(state.current_prompt().is_none());
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|cmd| matches!(
            cmd,
            EngineCommand::AnswerPopup {
                popup_id,
                accept: false,
                ..
            } if *popup_id == RequestId::new(10)
        )));

        // Extension windows.create cannot open solene:// or file:// URLs.
        let tabs_before = state.browser.tabs.len();
        state.on_extension_window_request(
            99,
            r#"{"id":99,"kind":"create","urls":["solene://extensions"],"focused":true,"private":false}"#
                .to_string(),
        );
        assert_eq!(state.browser.tabs.len(), tabs_before);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|cmd| matches!(
            cmd,
            EngineCommand::ExtensionWindowRequestDone {
                window_request_id: 99,
                error,
                ..
            } if !error.is_empty()
        )));
    }

    #[test]
    fn zoom_label_formats_percentages() {
        assert_eq!(zoom_percent_label(1.0), None);
        assert_eq!(zoom_percent_label(1.1), Some(110));
        assert_eq!(zoom_percent_label(0.75), Some(75));
        assert_eq!(zoom_percent_label(f64::NAN), None);
    }

    #[test]
    fn private_window_disables_remote_search_suggestions_even_when_configured_on() {
        let (mut state, commands, _events) = fake_state();
        state.private_window = true;
        state.config.search.suggestions = true;
        state.sync_search_engine();
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|cmd| matches!(
            cmd,
            EngineCommand::ConfigureSearch {
                suggestions: false,
                ..
            }
        )));
        let req = RequestId::new(77);
        state.find_zoom.autocomplete_request = Some(req);
        let search = solene_engine::AutocompleteEntry {
            url: "https://duckduckgo.com/?q=secret".to_string(),
            title: "secret".to_string(),
            subtitle: "DuckDuckGo".to_string(),
            source: AutocompleteSource::Search,
        };
        assert!(!state.on_autocomplete_results(req, vec![search]));
        assert!(state.find_zoom.autocomplete_entries.is_empty());
    }
}
