//! Merges everything the address bar can offer into one short, calm list.

use super::bangs::search_engine;
use super::classify::{Intent, classify};
use super::display::{display_host, display_url};
use crate::url::{self, page_key};
use solene_core::SearchConfig;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// A page the user knows: an open tab, a bookmark or a history entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub visits: u32,
    /// Visits that came from typing the address.
    pub typed: u32,
    /// Unix seconds, 0 when unknown.
    pub last_visit: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenTab {
    pub id: u64,
    pub page: Page,
}

/// A command or a setting that can be found by typing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    pub title: String,
    /// Extra words to find it by.
    pub keywords: String,
}

#[derive(Debug, Clone, Copy)]
pub struct Sources<'a> {
    pub search: &'a SearchConfig,
    /// Leave out the active tab.
    pub tabs: &'a [OpenTab],
    pub bookmarks: &'a [Page],
    pub history: &'a [Page],
    pub commands: &'a [Command],
    /// Suggestions received from the search engine so far.
    pub searches: &'a [String],
    /// Unix seconds.
    pub now: i64,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Url(String),
    SwitchToTab(u64),
    Command(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    Address,
    Search,
    Answer,
    Tab,
    Bookmark,
    History,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub kind: SuggestionKind,
    pub title: String,
    pub subtitle: String,
    pub target: Target,
}

struct Known<'a> {
    page: &'a Page,
    kind: SuggestionKind,
    target: Target,
    visits: u32,
    typed: u32,
    last_visit: i64,
}

/// The first row is always what Enter does. Pages and commands follow, search
/// engine suggestions come last so that their late arrival moves nothing above
/// them.
pub fn rank(input: &str, sources: &Sources) -> Vec<Suggestion> {
    let input = input.trim();
    let mut out: Vec<Suggestion> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if !input.is_empty() {
        let first = verbatim(input, sources.search);
        if let Target::Url(url) = &first.target {
            seen.insert(page_key(url));
        }
        out.push(first);
    }

    let words = query_words(input);
    let known = merge_known(sources);
    let mut scored: Vec<(Reverse<u64>, String, Suggestion)> = known
        .into_iter()
        .filter_map(|(key, known)| {
            let quality = page_quality(&words, known.page)?;
            let score = quality * 1_000_000 + frecency(&known, sources.now);
            Some((Reverse(score), key, page_suggestion(&known)))
        })
        .collect();
    if !words.is_empty() {
        scored.extend(sources.commands.iter().filter_map(|command| {
            let quality = command_quality(&words, command)?;
            let suggestion = Suggestion {
                kind: SuggestionKind::Command,
                title: command.title.clone(),
                subtitle: String::new(),
                target: Target::Command(command.id.clone()),
            };
            Some((
                Reverse(quality * 1_000_000),
                format!("command:{}", command.id),
                suggestion,
            ))
        }));
    }
    scored.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));

    // Room for searches is kept free from the start, not taken away later.
    let reserved = if sources.search.suggestions && !input.is_empty() {
        sources.limit / 3
    } else {
        0
    };
    let local_limit = sources.limit.saturating_sub(reserved);
    for (_, key, suggestion) in scored {
        if out.len() >= local_limit {
            break;
        }
        if seen.insert(key) {
            out.push(suggestion);
        }
    }

    let engine = search_engine(&sources.search.default);
    let mut queries = HashSet::from([input.to_lowercase()]);
    for query in sources.searches {
        if out.len() >= sources.limit {
            break;
        }
        let query = query.trim();
        if !query.is_empty() && queries.insert(query.to_lowercase()) {
            out.push(Suggestion {
                kind: SuggestionKind::Search,
                title: query.to_string(),
                subtitle: engine.name.to_string(),
                target: Target::Url(engine.search_url(query)),
            });
        }
    }
    out.truncate(sources.limit);
    out
}

fn verbatim(input: &str, search: &SearchConfig) -> Suggestion {
    let intent = classify(input, search);
    let target = Target::Url(intent.url(search));
    let engine = search_engine(&search.default).name;
    let (kind, title, subtitle) = match intent {
        Intent::Navigate(url) => (
            SuggestionKind::Address,
            display_url(&url).text(),
            "Open address".to_string(),
        ),
        Intent::Search(query) => (
            SuggestionKind::Search,
            query,
            format!("Search with {engine}"),
        ),
        Intent::Bang { title, query, .. } => {
            (SuggestionKind::Search, query, format!("Search {title}"))
        }
        Intent::Calc { query, answer } => (SuggestionKind::Answer, answer, query),
    };
    Suggestion {
        kind,
        title,
        subtitle,
        target,
    }
}

fn merge_known<'a>(sources: &Sources<'a>) -> HashMap<String, Known<'a>> {
    let tabs = sources
        .tabs
        .iter()
        .map(|tab| (&tab.page, SuggestionKind::Tab, Some(tab.id)));
    let bookmarks = sources
        .bookmarks
        .iter()
        .map(|page| (page, SuggestionKind::Bookmark, None));
    let history = sources
        .history
        .iter()
        .map(|page| (page, SuggestionKind::History, None));
    let mut known: HashMap<String, Known> = HashMap::new();
    for (page, kind, tab) in tabs.chain(bookmarks).chain(history) {
        let entry = known.entry(page_key(&page.url)).or_insert_with(|| Known {
            page,
            kind,
            target: tab.map_or_else(|| Target::Url(page.url.clone()), Target::SwitchToTab),
            visits: 0,
            typed: 0,
            last_visit: 0,
        });
        entry.visits = entry.visits.max(page.visits);
        entry.typed = entry.typed.max(page.typed);
        entry.last_visit = entry.last_visit.max(page.last_visit);
    }
    known
}

fn page_suggestion(known: &Known) -> Suggestion {
    let address = display_url(&known.page.url).text();
    let title = known.page.title.trim();
    Suggestion {
        kind: known.kind,
        title: if title.is_empty() {
            address.clone()
        } else {
            title.to_string()
        },
        subtitle: address,
        target: known.target.clone(),
    }
}

/// Lowercase words, without the scheme and `www.` that addresses hide.
fn query_words(input: &str) -> Vec<String> {
    let lower = input.to_lowercase();
    let bare = strip_web_prefix(&lower);
    bare.split_whitespace().map(str::to_string).collect()
}

fn strip_web_prefix(text: &str) -> &str {
    let text = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .unwrap_or(text);
    text.strip_prefix("www.").unwrap_or(text)
}

fn starts_a_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        at == 0
            || text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| !c.is_alphanumeric())
    })
}

/// Every word must occur. 4: starts the address, 3: starts a part of the host,
/// 2: starts a word elsewhere, 1: occurs inside a word.
fn page_quality(words: &[String], page: &Page) -> Option<u64> {
    if words.is_empty() {
        return Some(1);
    }
    let address = page_key(&page.url);
    let host = address.split('/').next().unwrap_or_default();
    let title = page.title.to_lowercase();
    let lower = address.to_lowercase();
    words
        .iter()
        .map(|word| {
            let word = word.as_str();
            if lower.starts_with(word) {
                Some(4)
            } else if starts_a_word(host, word) {
                Some(3)
            } else if starts_a_word(&title, word) || starts_a_word(&lower, word) {
                Some(2)
            } else {
                (title.contains(word) || lower.contains(word)).then_some(1)
            }
        })
        .try_fold(4, |worst: u64, quality| Some(worst.min(quality?)))
}

fn command_quality(words: &[String], command: &Command) -> Option<u64> {
    let title = command.title.to_lowercase();
    let keywords = command.keywords.to_lowercase();
    let typed: usize = words.iter().map(String::len).sum();
    if typed < 2
        || !words
            .iter()
            .all(|w| starts_a_word(&title, w) || starts_a_word(&keywords, w))
    {
        return None;
    }
    Some(if title.starts_with(&words.join(" ")) {
        3
    } else {
        1
    })
}

/// Often and recently used pages first. Always below one million.
fn frecency(known: &Known, now: i64) -> u64 {
    let days = (now - known.last_visit).max(0) / 86_400;
    let recency = match days {
        0 => 100,
        1..=3 => 80,
        4..=14 => 60,
        15..=60 => 35,
        61..=180 => 20,
        _ => 10,
    };
    let visits = u64::from(known.visits.min(200)) + 4 * u64::from(known.typed.min(200));
    let kind = match known.kind {
        SuggestionKind::Tab => 3_000,
        SuggestionKind::Bookmark => 2_000,
        _ => 0,
    };
    recency * (1 + visits) + kind
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edit<'a> {
    pub text: &'a str,
    pub cursor_at_end: bool,
    /// The last change removed text. Completing again would undo it.
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// What the field shows. Starts with the text as typed.
    pub text: String,
    /// Select from this byte offset, so that typing on replaces the rest.
    pub selected_from: usize,
    pub url: String,
}

/// Completes the host first and then one path segment at a time.
pub fn inline_completion(edit: Edit, candidates: &[Page]) -> Option<Completion> {
    let typed = edit.text;
    if !edit.cursor_at_end
        || edit.deleted
        || typed.is_empty()
        || typed.contains(char::is_whitespace)
    {
        return None;
    }
    let scheme_length = ["https://", "http://"]
        .iter()
        .find(|scheme| {
            typed
                .get(..scheme.len())
                .is_some_and(|t| t.eq_ignore_ascii_case(scheme))
        })
        .map_or(0, |scheme| scheme.len());
    let wanted_scheme = typed[..scheme_length]
        .trim_end_matches("://")
        .to_ascii_lowercase();
    let address = &typed[scheme_length..];
    if address.is_empty() || address.starts_with(['!', '/', '?']) || address.contains(['?', '#']) {
        return None;
    }

    struct Best<'a> {
        score: u64,
        scheme: &'a str,
        real_host: String,
    }
    let typing_path = address.contains('/');
    let mut found: HashMap<String, Best> = HashMap::new();
    for page in candidates {
        let Some(parts) = url::split(&page.url).filter(|parts| parts.is_web()) else {
            continue;
        };
        if !wanted_scheme.is_empty() && !parts.scheme.eq_ignore_ascii_case(&wanted_scheme) {
            continue;
        }
        let port = parts
            .port
            .map(|port| format!(":{port}"))
            .unwrap_or_default();
        let (host, _) = display_host(parts.host);
        let host = format!("{host}{port}");
        let shown_host =
            if starts_with_ignore_case(&host, address.split('/').next().unwrap_or_default()) {
                host.as_str()
            } else {
                url::strip_www(&host)
            };
        let path = parts.rest.split(['?', '#']).next().unwrap_or_default();
        let full = format!("{shown_host}{path}");
        // The host counts in any case, the path only as written.
        let host_length = shown_host.len().min(address.len());
        if !starts_with_ignore_case(&full, address)
            || full.get(host_length..address.len()) != address.get(host_length..)
        {
            continue;
        }
        let completed = if typing_path {
            match full[address.len()..].find('/') {
                Some(0) => full[..=address.len()].to_string(),
                Some(slash) => full[..=address.len() + slash].to_string(),
                None => full,
            }
        } else {
            format!("{shown_host}/")
        };
        if completed.len() <= address.len() {
            continue;
        }
        let score = 1 + u64::from(page.visits) + 4 * u64::from(page.typed);
        let best = found.entry(completed).or_insert_with(|| Best {
            score: 0,
            scheme: parts.scheme,
            real_host: format!("{}{port}", parts.host),
        });
        best.score += score;
        if parts.scheme.eq_ignore_ascii_case("https") {
            best.scheme = parts.scheme;
        }
    }
    let (completed, best) = found.into_iter().max_by(|(a_text, a), (b_text, b)| {
        (a.score, Reverse(a_text)).cmp(&(b.score, Reverse(b_text)))
    })?;
    let path = completed.find('/').map_or("", |at| &completed[at..]);
    Some(Completion {
        text: format!("{typed}{}", &completed[address.len()..]),
        selected_from: typed.len(),
        url: format!(
            "{}://{}{path}",
            best.scheme.to_ascii_lowercase(),
            best.real_host
        ),
    })
}

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    const NOW: i64 = 1_798_500_000;

    fn page(url: &str, title: &str, visits: u32, typed: u32) -> Page {
        Page {
            url: url.into(),
            title: title.into(),
            visits,
            typed,
            last_visit: NOW - 86_400,
        }
    }

    fn pages() -> Vec<Page> {
        vec![
            page("https://github.com/", "GitHub", 40, 12),
            page("https://github.com/anomalyco/rune", "Rune", 9, 0),
            page("https://github.com/anomalyco/solene", "Solene", 20, 0),
            page("https://gitlab.com/explore", "GitLab", 2, 1),
            page("https://www.google.com/", "Google", 5, 3),
            page("https://docs.rs/git2", "git2 docs", 3, 0),
            page("http://nas:8080/files/", "Files", 6, 2),
        ]
    }

    fn sources<'a>(search: &'a SearchConfig, history: &'a [Page]) -> Sources<'a> {
        Sources {
            search,
            tabs: &[],
            bookmarks: &[],
            history,
            commands: &[],
            searches: &[],
            now: NOW,
            limit: 8,
        }
    }

    #[test]
    fn first_row_is_what_enter_does() {
        let config = SearchConfig::default();
        let history = pages();
        let rows = rank("git", &sources(&config, &history));
        assert_eq!(rows[0].kind, SuggestionKind::Search);
        assert_eq!(
            rows[0].target,
            Target::Url("https://duckduckgo.com/?q=git".into())
        );
        assert_eq!(rows[1].title, "GitHub");
        assert_eq!(rank("2*21", &sources(&config, &[]))[0].title, "42");
        let address = rank("github.com", &sources(&config, &history));
        assert_eq!(address[0].kind, SuggestionKind::Address);
        assert!(address[1..].iter().all(|row| row.subtitle != "github.com"));
    }

    #[test]
    fn one_row_per_page_and_the_open_tab_wins() {
        let config = SearchConfig::default();
        let history = pages();
        let tabs = [OpenTab {
            id: 7,
            page: page("http://github.com/anomalyco/solene/", "Solene", 0, 0),
        }];
        let bookmarks = [page(
            "https://www.github.com/anomalyco/solene",
            "Solene repo",
            0,
            0,
        )];
        let rows = rank(
            "solene",
            &Sources {
                tabs: &tabs,
                bookmarks: &bookmarks,
                ..sources(&config, &history)
            },
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].target, Target::SwitchToTab(7));
    }

    #[test]
    fn late_searches_do_not_move_rows() {
        let config = SearchConfig {
            suggestions: true,
            ..SearchConfig::default()
        };
        let history = pages();
        let before = rank("g", &sources(&config, &history));
        let words: Vec<String> = ["g", "gmail", "GMail", "games"].map(String::from).into();
        let after = rank(
            "g",
            &Sources {
                searches: &words,
                ..sources(&config, &history)
            },
        );
        assert_eq!(after[..before.len()], before[..]);
        let searches: Vec<_> = after[before.len()..]
            .iter()
            .map(|row| row.title.as_str())
            .collect();
        assert_eq!(searches, ["gmail", "games"]);
    }

    #[test]
    fn order_is_stable_while_typing() {
        let config = SearchConfig::default();
        let history = pages();
        let word = "github";
        let mut previous: Option<Vec<Suggestion>> = None;
        for end in 1..=word.len() {
            let rows = rank(&word[..end], &sources(&config, &history))[1..].to_vec();
            if let Some(previous) = previous {
                let kept: Vec<_> = previous
                    .into_iter()
                    .filter(|row| rows.contains(row))
                    .collect();
                assert_eq!(kept, rows, "after typing {}", &word[..end]);
            }
            previous = Some(rows);
        }
    }

    #[test]
    fn commands_are_found_by_word_starts() {
        let config = SearchConfig::default();
        let commands = [Command {
            id: "tab.new".into(),
            title: "New Tab".into(),
            keywords: "open create".into(),
        }];
        let with = Sources {
            commands: &commands,
            ..sources(&config, &[])
        };
        assert_eq!(
            rank("new t", &with)[1].target,
            Target::Command("tab.new".into())
        );
        assert_eq!(rank("create", &with).len(), 2);
        assert_eq!(rank("ew", &with).len(), 1);
        assert_eq!(rank("", &with).len(), 0);
    }

    fn complete(text: &str) -> Option<(String, String)> {
        let edit = Edit {
            text,
            cursor_at_end: true,
            deleted: false,
        };
        inline_completion(edit, &pages()).map(|c| {
            assert!(c.text.starts_with(text) && c.selected_from == text.len());
            (c.text, c.url)
        })
    }

    #[test]
    fn completes_host_then_path() {
        for (typed, text, url) in [
            ("git", "github.com/", "https://github.com/"),
            ("GitL", "GitLab.com/", "https://gitlab.com/"),
            ("goo", "google.com/", "https://www.google.com/"),
            ("www.g", "www.google.com/", "https://www.google.com/"),
            ("https://gi", "https://github.com/", "https://github.com/"),
            (
                "github.com/a",
                "github.com/anomalyco/",
                "https://github.com/anomalyco/",
            ),
            (
                "github.com/anomalyco/s",
                "github.com/anomalyco/solene",
                "https://github.com/anomalyco/solene",
            ),
            ("na", "nas:8080/", "http://nas:8080/"),
        ] {
            assert_eq!(complete(typed), Some((text.into(), url.into())), "{typed}");
        }
        for typed in [
            "",
            "x",
            "git hub",
            "http://gi",
            "github.com/A",
            "github.com/?",
            "!g",
            "ithub",
        ] {
            assert_eq!(complete(typed), None, "{typed}");
        }
    }

    #[test]
    fn never_completes_after_deleting_or_in_the_middle() {
        let edit = Edit {
            text: "git",
            cursor_at_end: true,
            deleted: true,
        };
        assert_eq!(inline_completion(edit, &pages()), None);
        let edit = Edit {
            text: "git",
            cursor_at_end: false,
            deleted: false,
        };
        assert_eq!(inline_completion(edit, &pages()), None);
    }

    #[test]
    fn junk_is_safe() {
        let config = SearchConfig::default();
        let parts = [
            "https://", "http", "www.", "é", "İ", "xn--", "a", ".", "/", ":", "[", "日本", "?",
            " ", "@",
        ];
        let mut g = Gen::new(8);
        for _ in 0..4000 {
            let history: Vec<Page> = (0..4)
                .map(|_| page(&g.text(&parts, 7), &g.text(&parts, 4), 1, 0))
                .collect();
            let typed = g.text(&parts, 4);
            rank(&typed, &sources(&config, &history));
            let edit = Edit {
                text: &typed,
                cursor_at_end: true,
                deleted: false,
            };
            if let Some(done) = inline_completion(edit, &history) {
                assert!(done.text.starts_with(&typed));
            }
        }
    }
}
