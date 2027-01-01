//! Find in page, per-site zoom, context menus, search suggestions and private windows.
//! Owned by the phase 3 find/zoom/menus/windows builder.

use super::*;

use std::process::Command;

use solene_engine::AutocompleteSource;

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
    pub(crate) zoom_by_view: HashMap<ViewId, f64>,
    pub(crate) autocomplete_request: Option<RequestId>,
    pub(crate) autocomplete_entries: Vec<solene_engine::AutocompleteEntry>,
    pub(crate) last_search_config: Option<(String, bool)>,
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
        program: crate::launch::OPENER.0.to_string(),
        args: crate::launch::OPENER
            .1
            .iter()
            .map(ToString::to_string)
            .collect(),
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
        match crate::launch::start(Command::new(program).args(args)) {
            Ok(()) => return true,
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

impl State {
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
        self.open_private_window_at(None);
    }

    /// `url` goes through the environment: a command line is public.
    pub(crate) fn open_private_window_at(&mut self, url: Option<&str>) {
        let Ok(executable) = std::env::current_exe() else {
            eprintln!("solene: failed to locate the Solene executable for a private window");
            return;
        };
        let current_args: Vec<String> = std::env::args().skip(1).collect();
        let args = private_window_args(&current_args);
        let mut command = Command::new(executable);
        command.args(args).env_remove("SOLENE_URL");
        if let Some(url) = url.filter(|url| is_http_or_https(url)) {
            command.env("SOLENE_URL", url);
        }
        if let Err(error) = crate::launch::start(&mut command) {
            eprintln!("solene: failed to open a private window: {error}");
        }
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

    /// What another app asked for. Only an empty tab makes room for it.
    pub(crate) fn open_from_outside(&mut self, address: &str) {
        let tab = self.browser.active_tab();
        if tab.is_none_or(|tab| !is_new_tab_url(&tab.url)) {
            self.new_tab();
        }
        self.navigate_active(address);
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
        if changed {
            self.refresh_suggestions();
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

        // The list itself is tested with the toolbar, which draws it.
        assert_eq!(
            crate::parts::toolbar::omnibox::searches(&state),
            [search.title]
        );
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
    fn nothing_that_is_typed_leaves_before_the_user_asks_for_suggestions() {
        let (mut state, commands, _events) = fake_state();
        state.address_edit.text = "rust".to_string();
        state.on_address_typed();
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ConfigureSearch {
                engine,
                suggestions: false,
                ..
            }] if engine == "duckduckgo"
        ));

        state.config.search.suggestions = true;
        state.on_address_typed();
        assert!(matches!(
            take_commands(&commands).as_slice(),
            [
                EngineCommand::ConfigureSearch {
                    suggestions: true,
                    ..
                },
                EngineCommand::AutocompleteQuery { query, limit: 8, .. },
            ] if query == "rust"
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
            "midnight",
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
                "midnight",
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
            false,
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
