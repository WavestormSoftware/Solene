#![allow(unused_imports)]
//! Address bar, URL/search normalization and suggestions.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AddressSig {
    tab: Option<TabId>,
    url: String,
    title: String,
    new_tab: bool,
    shows: AddressShows,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Suggestion {
    pub url: String,
    pub title: String,
    pub subtitle: String,
    pub search: bool,
}

pub(crate) const RECENTS: &[(&str, &str, &str)] = &[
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

pub(crate) fn url_scheme_lower(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let colon = trimmed.find(':')?;
    let scheme = &trimmed[..colon];
    let mut bytes = scheme.bytes();
    let first = bytes.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if !bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')) {
        return None;
    }
    Some(scheme.to_ascii_lowercase())
}

pub(crate) fn is_solene_scheme(url: &str) -> bool {
    url_scheme_lower(url).as_deref() == Some("solene")
}

pub(crate) fn is_http_or_https(url: &str) -> bool {
    matches!(
        url_scheme_lower(url).as_deref(),
        Some("http") | Some("https")
    )
}

pub(crate) fn is_page_context_navigable(url: &str) -> bool {
    let trimmed = url.trim();
    match url_scheme_lower(trimmed).as_deref() {
        Some("http" | "https" | "blob" | "data") => true,
        Some("about") => trimmed.eq_ignore_ascii_case("about:blank"),
        _ => false,
    }
}

pub(crate) fn is_popup_url_allowed(url: &str, opener_url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return true;
    }
    match url_scheme_lower(trimmed).as_deref() {
        Some("http" | "https" | "blob" | "data" | "moz-extension" | "chrome-extension") => true,
        Some("about") => trimmed.eq_ignore_ascii_case("about:blank"),
        Some("file") => url_scheme_lower(opener_url).as_deref() == Some("file"),
        _ => false,
    }
}

pub(crate) fn is_extension_window_url_allowed(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || is_new_tab_url(trimmed) {
        return true;
    }
    match url_scheme_lower(trimmed).as_deref() {
        Some("http" | "https" | "moz-extension" | "chrome-extension") => true,
        Some("about") => trimmed.eq_ignore_ascii_case("about:blank"),
        _ => false,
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

pub(crate) fn percent_encode(input: &str) -> String {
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

pub(crate) fn engine_search(config: &Config) -> (&'static str, &'static str) {
    match config.search.default.trim().to_ascii_lowercase().as_str() {
        "google" => ("Google", "https://www.google.com/search?q="),
        "bing" => ("Bing", "https://www.bing.com/search?q="),
        "brave" | "brave search" => ("Brave Search", "https://search.brave.com/search?q="),
        "startpage" => ("Startpage", "https://startpage.com/search?q="),
        "kagi" => ("Kagi", "https://kagi.com/search?q="),
        "ecosia" => ("Ecosia", "https://ecosia.org/search?q="),
        "mojeek" => ("Mojeek", "https://www.mojeek.com/search?q="),
        "qwant" => ("Qwant", "https://www.qwant.com/?q="),
        "yahoo" => ("Yahoo", "https://search.yahoo.com/search?p="),
        "yandex" => ("Yandex", "https://yandex.com/search/?text="),
        "duckduckgo" | "ddg" | "" => ("DuckDuckGo", "https://duckduckgo.com/?q="),
        _ => ("DuckDuckGo", "https://duckduckgo.com/?q="),
    }
}

fn bang_url(bang: &str, term: &str) -> Option<String> {
    let encoded = percent_encode(term);
    let url = match bang {
        "w" | "wiki" | "wikipedia" => {
            format!("https://en.wikipedia.org/w/index.php?search={encoded}")
        }
        "gh" | "github" => format!("https://github.com/search?q={encoded}"),
        "mdn" => format!("https://developer.mozilla.org/en-US/search?q={encoded}"),
        "ddg" | "duckduckgo" => format!("https://duckduckgo.com/?q={encoded}"),
        "g" | "google" => format!("https://www.google.com/search?q={encoded}"),
        "bing" | "b" => format!("https://www.bing.com/search?q={encoded}"),
        "yt" | "youtube" => {
            format!("https://www.youtube.com/results?search_query={encoded}")
        }
        "maps" => format!("https://www.google.com/maps/search/{encoded}"),
        "npm" => format!("https://www.npmjs.com/search?q={encoded}"),
        "crates" | "cratesio" => format!("https://crates.io/search?q={encoded}"),
        "docs" | "docsrs" => format!("https://docs.rs/releases/search?query={encoded}"),
        "so" | "stackoverflow" => format!("https://stackoverflow.com/search?q={encoded}"),
        "r" | "reddit" => format!("https://www.reddit.com/search/?q={encoded}"),
        "arch" | "archwiki" => format!("https://wiki.archlinux.org/index.php?search={encoded}"),
        "rust" => format!("https://doc.rust-lang.org/std/index.html?search={encoded}"),
        _ => return None,
    };
    Some(url)
}

pub(crate) fn search_url(config: &Config, query: &str) -> String {
    let trimmed = query.trim();
    if config.search.bangs
        && let Some(rest) = trimmed.strip_prefix('!')
    {
        let mut parts = rest.splitn(2, char::is_whitespace);
        let bang = parts.next().unwrap_or("").to_ascii_lowercase();
        let term = parts.next().unwrap_or("").trim();
        if !term.is_empty()
            && let Some(url) = bang_url(&bang, term)
        {
            return url;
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

#[cfg(test)]
pub(crate) fn suggestions_for(config: &Config, query: &str) -> Vec<Suggestion> {
    suggestions_for_mode(config, query, true)
}

pub(crate) fn suggestions_for_mode(
    config: &Config,
    query: &str,
    include_mock_recents: bool,
) -> Vec<Suggestion> {
    let query = query.trim();
    let mut out = Vec::new();
    if query.is_empty() {
        if include_mock_recents {
            for (url, title, subtitle) in RECENTS.iter().take(5) {
                out.push(Suggestion {
                    url: (*url).to_string(),
                    title: (*title).to_string(),
                    subtitle: (*subtitle).to_string(),
                    search: false,
                });
            }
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
    if include_mock_recents {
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

fn suggestion_dedup_key(url: &str) -> String {
    let trimmed = url.trim().to_ascii_lowercase();
    trimmed.strip_suffix('/').unwrap_or(&trimmed).to_string()
}

fn bookmark_suggestion(bookmark: solene_core::Bookmark) -> Suggestion {
    let subtitle = host_of_url(&bookmark.url);
    let subtitle = if subtitle.is_empty() {
        "Bookmark".to_string()
    } else {
        subtitle
    };
    let title = if bookmark.title.trim().is_empty() {
        bookmark.url.clone()
    } else {
        bookmark.title
    };
    Suggestion {
        url: bookmark.url,
        title,
        subtitle,
        search: false,
    }
}

impl State {
    pub(crate) fn suggestions_combined(&self) -> Vec<Suggestion> {
        const LIMIT: usize = 8;
        let query = self.address_edit.text.trim();
        let include_mock_recents = !self.engine.capabilities().dmabuf_frames;
        let base = if self.suggestions_open {
            self.suggestions()
        } else {
            suggestions_for_mode(&self.config, query, include_mock_recents)
        };
        let mut out: Vec<Suggestion> = Vec::with_capacity(LIMIT);
        let mut seen: std::collections::HashSet<String> =
            std::collections::HashSet::with_capacity(LIMIT + 4);
        let push = |out: &mut Vec<Suggestion>,
                    seen: &mut std::collections::HashSet<String>,
                    item: Suggestion| {
            if out.len() >= LIMIT {
                return;
            }
            let key = suggestion_dedup_key(&item.url);
            if key.is_empty() || !seen.insert(key) {
                return;
            }
            out.push(item);
        };

        if query.is_empty() {
            for bookmark in self.bookmarks.search("", LIMIT) {
                push(&mut out, &mut seen, bookmark_suggestion(bookmark));
            }
            for item in base {
                push(&mut out, &mut seen, item);
            }
            return out;
        }

        let go_to = format!("Go to {query}");
        let mut recents = Vec::new();
        let mut searches = Vec::new();
        for item in base {
            if item.search {
                searches.push(item);
            } else if looks_like_url_input(query) && item.title == go_to {
                push(&mut out, &mut seen, item);
            } else {
                recents.push(item);
            }
        }

        // Bookmarks rank after an explicit "Go to" URL and before generic
        // recents or engine suggestions.
        for bookmark in self.bookmarks.search(query, 4) {
            push(&mut out, &mut seen, bookmark_suggestion(bookmark));
        }

        // Local history and (when enabled) remote search suggestions from the
        // engine. The engine only sends the query to a search engine when the
        // user enabled `search.suggestions`.
        if self.suggestions_open {
            for entry in &self.find_zoom.autocomplete_entries {
                let search = entry.source == solene_engine::AutocompleteSource::Search;
                push(
                    &mut out,
                    &mut seen,
                    Suggestion {
                        url: entry.url.clone(),
                        title: entry.title.clone(),
                        subtitle: entry.subtitle.clone(),
                        search,
                    },
                );
            }
        }

        for item in recents {
            push(&mut out, &mut seen, item);
        }
        for item in searches {
            push(&mut out, &mut seen, item);
        }
        out
    }

    /// Send an engine autocomplete query for the current address text. The
    /// engine handles local history itself; it only contacts the remote
    /// search engine when ConfigureSearch enabled suggestions.
    pub(crate) fn on_address_typed(&mut self) {
        self.suggestions_open = true;
        self.selected_suggestion = 0;
        self.menu = None;
        // Keep ConfigureSearch ahead of the query on the engine queue even if
        // the poll hook has not run yet (or the config reloaded since).
        let _ = self.sync_search_engine();
        self.find_zoom.autocomplete_entries.clear();
        self.find_zoom.autocomplete_request = None;
        let query = self.address_edit.text.trim().to_string();
        if query.is_empty() {
            return;
        }
        let request_id = self.next_request();
        self.find_zoom.autocomplete_request = Some(request_id);
        self.send_untracked(EngineCommand::AutocompleteQuery {
            request_id,
            query,
            limit: 8,
        });
    }

    pub(crate) fn close_suggestions(&mut self) {
        self.suggestions_open = false;
        self.find_zoom.autocomplete_entries.clear();
        self.find_zoom.autocomplete_request = None;
    }

    pub(crate) fn sync_address_after_tab_switch(&mut self) {
        if self.address_focused || self.focused_key.as_deref() == Some("address-input") {
            self.address_focused = true;
            self.close_suggestions();
            self.selected_suggestion = 0;
            self.address_edit.text = self.full_address_for_active();
            let len = self.address_edit.text.len();
            self.address_edit.set_selection(0, len);
            self.last_address_sig = Some(self.current_address_sig());
        } else {
            self.sync_address_text_now();
        }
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
        self.close_suggestions();
        self.address_focused = false;
        self.navigate_active(&url);
        tx.focus("page-surface", false);
        self.sync_address_text_now();
    }

    pub(crate) fn selected_suggestion_url(&self) -> Option<String> {
        let list = self.suggestions_combined();
        let index = self.selected_suggestion.min(list.len().saturating_sub(1));
        list.get(index).map(|item| item.url.clone())
    }

    pub(crate) fn pick_suggestion(&mut self, index: usize, tx: &mut Tx) {
        let url = self
            .suggestions_combined()
            .get(index)
            .map(|item| item.url.clone());
        if let Some(url) = url {
            self.navigate_active(&url);
        }
        self.menu = None;
        self.close_suggestions();
        self.address_focused = false;
        tx.focus("page-surface", false);
        self.sync_address_text_now();
    }

    pub(crate) fn move_suggestion(&mut self, delta: i32) -> bool {
        let list = self.suggestions_combined();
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
        self.close_suggestions();
        self.selected_suggestion = 0;
        self.address_focused = true;
        self.address_edit.text = self.full_address_for_active();
        let len = self.address_edit.text.len();
        self.address_edit.set_selection(0, len);
        self.last_address_sig = Some(self.current_address_sig());
        tx.focus("address-input", true);
    }

    pub(crate) fn current_address_sig(&self) -> AddressSig {
        let tab = self.browser.active_tab();
        AddressSig {
            tab: tab.map(|tab| tab.id),
            url: tab.map(|tab| tab.url.clone()).unwrap_or_default(),
            title: tab.map(|tab| tab.title.clone()).unwrap_or_default(),
            new_tab: tab.is_some_and(|tab| tab.is_new_tab()),
            shows: self.config.toolbar.address_shows,
        }
    }

    pub(crate) fn full_address_for_active(&self) -> String {
        self.browser
            .active_tab()
            .filter(|tab| !tab.is_new_tab())
            .map(|tab| tab.url.clone())
            .unwrap_or_default()
    }

    pub(crate) fn display_address_for_active(&self) -> String {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_engines_cover_named_engines_and_aliases() {
        let mut config = Config::default();
        let cases = [
            ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="),
            ("DuckDuckGo", "DuckDuckGo", "https://duckduckgo.com/?q="),
            ("ddg", "DuckDuckGo", "https://duckduckgo.com/?q="),
            ("google", "Google", "https://www.google.com/search?q="),
            ("bing", "Bing", "https://www.bing.com/search?q="),
            (
                "brave",
                "Brave Search",
                "https://search.brave.com/search?q=",
            ),
            (
                "Brave Search",
                "Brave Search",
                "https://search.brave.com/search?q=",
            ),
            ("startpage", "Startpage", "https://startpage.com/search?q="),
            ("kagi", "Kagi", "https://kagi.com/search?q="),
            ("ecosia", "Ecosia", "https://ecosia.org/search?q="),
            ("mojeek", "Mojeek", "https://www.mojeek.com/search?q="),
            ("qwant", "Qwant", "https://www.qwant.com/?q="),
            ("yahoo", "Yahoo", "https://search.yahoo.com/search?p="),
            ("yandex", "Yandex", "https://yandex.com/search/?text="),
            ("unknown", "DuckDuckGo", "https://duckduckgo.com/?q="),
        ];
        for (name, label, base) in cases {
            config.search.default = name.to_string();
            let (got_label, got_base) = engine_search(&config);
            assert_eq!(got_label, label, "name {name}");
            assert_eq!(got_base, base, "name {name}");
            assert_eq!(search_url(&config, "a b"), format!("{base}a%20b"));
        }
    }

    #[test]
    fn extra_bangs_and_default_search_still_work() {
        let config = Config::default();
        assert_eq!(
            search_url(&config, "!yt rust"),
            "https://www.youtube.com/results?search_query=rust"
        );
        assert_eq!(
            search_url(&config, "!maps new york"),
            "https://www.google.com/maps/search/new%20york"
        );
        assert_eq!(
            search_url(&config, "!npm serde"),
            "https://www.npmjs.com/search?q=serde"
        );
        assert_eq!(
            search_url(&config, "!crates tokio"),
            "https://crates.io/search?q=tokio"
        );
        assert_eq!(
            search_url(&config, "!so lifetime"),
            "https://stackoverflow.com/search?q=lifetime"
        );
        assert_eq!(
            search_url(&config, "!w rust"),
            "https://en.wikipedia.org/w/index.php?search=rust"
        );
        assert_eq!(
            search_url(&config, "!zzz keep"),
            "https://duckduckgo.com/?q=%21zzz%20keep"
        );
        let mut bangs_off = config.clone();
        bangs_off.search.bangs = false;
        assert_eq!(
            search_url(&bangs_off, "!yt rust"),
            "https://duckduckgo.com/?q=%21yt%20rust"
        );
    }

    #[test]
    fn real_engine_capabilities_omit_hardcoded_mock_recents() {
        struct RealCapEngine;
        impl solene_engine::Engine for RealCapEngine {
            fn capabilities(&self) -> solene_engine::EngineCapabilities {
                solene_engine::EngineCapabilities {
                    cpu_frames: true,
                    dmabuf_frames: true,
                    popups: true,
                    crash_events: true,
                }
            }
            fn send(&self, _command: EngineCommand) -> Result<(), solene_engine::EngineError> {
                Ok(())
            }
            fn poll_event(&self) -> Option<solene_engine::EngineEvent> {
                None
            }
            fn set_wake_callback(&self, _callback: Option<solene_engine::WakeCallback>) {}
            fn shutdown(&self) -> Result<(), solene_engine::EngineError> {
                Ok(())
            }
        }

        let mut state = State::for_test(Box::new(RealCapEngine));
        state.suggestions_open = true;
        state.address_edit.text.clear();
        assert!(
            state.suggestions_combined().is_empty(),
            "real engine must not show hardcoded mock recents on empty query"
        );

        state.address_edit.text = "wiki".to_string();
        let list = state.suggestions_combined();
        assert_eq!(list.len(), 1);
        assert!(list[0].search);
        assert!(
            !list.iter().any(|item| item.url.contains("anomalyco/solene")
                || item.url.contains("en.wikipedia.org/wiki/Web_browser"))
        );
    }
}
