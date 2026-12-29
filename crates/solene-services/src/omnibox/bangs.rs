//! Search engines and `!bang` shortcuts.

use crate::url::percent_encode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchEngine {
    pub id: &'static str,
    pub name: &'static str,
    prefix: &'static str,
}

impl SearchEngine {
    pub fn search_url(&self, query: &str) -> String {
        format!("{}{}", self.prefix, percent_encode(query.trim()))
    }
}

const fn engine(id: &'static str, name: &'static str, prefix: &'static str) -> SearchEngine {
    SearchEngine { id, name, prefix }
}

/// The first one is used when the configured name is unknown.
pub const SEARCH_ENGINES: &[SearchEngine] = &[
    engine("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="),
    engine("google", "Google", "https://www.google.com/search?q="),
    engine("bing", "Bing", "https://www.bing.com/search?q="),
    engine(
        "brave",
        "Brave Search",
        "https://search.brave.com/search?q=",
    ),
    engine("startpage", "Startpage", "https://startpage.com/search?q="),
    engine("kagi", "Kagi", "https://kagi.com/search?q="),
    engine("ecosia", "Ecosia", "https://ecosia.org/search?q="),
    engine("mojeek", "Mojeek", "https://www.mojeek.com/search?q="),
    engine("qwant", "Qwant", "https://www.qwant.com/?q="),
    engine("yahoo", "Yahoo", "https://search.yahoo.com/search?p="),
    engine("yandex", "Yandex", "https://yandex.com/search/?text="),
];

/// Looks up `[search] default` from the config.
pub fn search_engine(name: &str) -> &'static SearchEngine {
    let name = name.trim();
    SEARCH_ENGINES
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(name) || e.name.eq_ignore_ascii_case(name))
        .unwrap_or(&SEARCH_ENGINES[0])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bang {
    /// Shortcuts without the exclamation mark, lowercase.
    pub names: &'static [&'static str],
    pub title: &'static str,
    prefix: &'static str,
}

impl Bang {
    pub fn url(&self, query: &str) -> String {
        format!("{}{}", self.prefix, percent_encode(query.trim()))
    }
}

const fn bang(names: &'static [&'static str], title: &'static str, prefix: &'static str) -> Bang {
    Bang {
        names,
        title,
        prefix,
    }
}

pub const BANGS: &[Bang] = &[
    bang(
        &["w", "wiki", "wikipedia"],
        "Wikipedia",
        "https://en.wikipedia.org/w/index.php?search=",
    ),
    bang(&["gh", "github"], "GitHub", "https://github.com/search?q="),
    bang(
        &["mdn"],
        "MDN Web Docs",
        "https://developer.mozilla.org/en-US/search?q=",
    ),
    bang(
        &["ddg", "duckduckgo"],
        "DuckDuckGo",
        "https://duckduckgo.com/?q=",
    ),
    bang(
        &["g", "google"],
        "Google",
        "https://www.google.com/search?q=",
    ),
    bang(&["bing", "b"], "Bing", "https://www.bing.com/search?q="),
    bang(
        &["yt", "youtube"],
        "YouTube",
        "https://www.youtube.com/results?search_query=",
    ),
    bang(
        &["maps"],
        "Google Maps",
        "https://www.google.com/maps/search/",
    ),
    bang(
        &["osm"],
        "OpenStreetMap",
        "https://www.openstreetmap.org/search?query=",
    ),
    bang(&["npm"], "npm", "https://www.npmjs.com/search?q="),
    bang(
        &["crates", "cratesio"],
        "crates.io",
        "https://crates.io/search?q=",
    ),
    bang(
        &["docs", "docsrs"],
        "Docs.rs",
        "https://docs.rs/releases/search?query=",
    ),
    bang(
        &["so", "stackoverflow"],
        "Stack Overflow",
        "https://stackoverflow.com/search?q=",
    ),
    bang(
        &["r", "reddit"],
        "Reddit",
        "https://www.reddit.com/search/?q=",
    ),
    bang(
        &["arch", "archwiki"],
        "ArchWiki",
        "https://wiki.archlinux.org/index.php?search=",
    ),
    bang(
        &["rust"],
        "Rust std",
        "https://doc.rust-lang.org/std/index.html?search=",
    ),
];

/// Finds a known bang as the first or last word, with the words around it.
pub fn find_bang(input: &str) -> Option<(&'static str, &'static Bang, &str)> {
    let input = input.trim();
    let lookup = |word: &str| {
        let name = word.strip_prefix('!')?.to_ascii_lowercase();
        BANGS
            .iter()
            .find_map(|bang| Some((*bang.names.iter().find(|n| **n == name)?, bang)))
    };
    if let Some((first, rest)) = input.split_once(char::is_whitespace)
        && let Some((name, bang)) = lookup(first)
    {
        return Some((name, bang, rest.trim()));
    }
    let (rest, last) = input.rsplit_once(char::is_whitespace)?;
    lookup(last).map(|(name, bang)| (name, bang, rest.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_match_the_config_names() {
        assert_eq!(search_engine("Google").id, "google");
        assert_eq!(search_engine("brave search").id, "brave");
        assert_eq!(search_engine("nonsense").id, "duckduckgo");
        assert_eq!(
            search_engine("kagi").search_url(" a&b c "),
            "https://kagi.com/search?q=a%26b%20c"
        );
    }

    #[test]
    fn bangs_work_at_either_end() {
        let (name, bang, rest) = find_bang("!W web browser").unwrap();
        assert_eq!((name, rest), ("w", "web browser"));
        assert_eq!(
            bang.url(rest),
            "https://en.wikipedia.org/w/index.php?search=web%20browser"
        );
        assert_eq!(find_bang("web browser !gh").unwrap().0, "gh");
        assert!(find_bang("!zzz keep").is_none());
        assert!(find_bang("!w").is_none());
        assert!(find_bang("wow! great").is_none());
    }

    #[test]
    fn bang_names_are_unique() {
        let mut names: Vec<_> = BANGS.iter().flat_map(|b| b.names).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
    }
}
