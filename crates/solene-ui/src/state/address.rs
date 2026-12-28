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

impl State {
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
