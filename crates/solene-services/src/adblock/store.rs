//! Choices, downloaded lists and own rules on disk.

use super::catalogue::{default_selection, find_list};
use super::download::{ListState, Refusal, Request, Response, count_rules, parse_header, validate};
use super::rules::{RuleError, check_rules};
use crate::url;
use serde::{Deserialize, Serialize};
use solene_core::write_atomic;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

const STATE_FILE: &str = "filters.toml";
const RULES_FILE: &str = "my-rules.txt";

/// A list the user added by address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomList {
    pub id: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    enabled: BTreeSet<String>,
    /// Sites where nothing is blocked.
    exceptions: BTreeSet<String>,
    custom: Vec<CustomList>,
    lists: BTreeMap<String, ListState>,
}

/// One row for the settings page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub rules: usize,
    /// Unix seconds, `None` before the first download.
    pub updated: Option<i64>,
    pub failing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    /// Give the engine the new text.
    Changed,
    Unchanged,
}

#[derive(Debug)]
pub struct Store {
    dir: PathBuf,
    state: State,
}

pub fn default_filter_dir() -> PathBuf {
    solene_core::default_data_dir().join("filters")
}

impl Store {
    /// Opens the folder, or starts with the defaults for `locales`. A damaged
    /// settings file is set aside, not overwritten.
    pub fn open(dir: impl Into<PathBuf>, locales: &[&str]) -> io::Result<Self> {
        let dir = dir.into();
        let path = dir.join(STATE_FILE);
        let defaults = || State {
            enabled: default_selection(locales)
                .into_iter()
                .map(String::from)
                .collect(),
            ..State::default()
        };
        let state = match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str(&text) {
                Ok(state) => state,
                Err(_) => {
                    std::fs::rename(&path, path.with_extension("toml.damaged"))?;
                    defaults()
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => defaults(),
            Err(error) => return Err(error),
        };
        Ok(Self { dir, state })
    }

    fn save(&self) -> io::Result<()> {
        let text = toml::to_string(&self.state)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_atomic(&self.dir.join(STATE_FILE), text.as_bytes())
    }

    /// Ids are catalogue names or hashes, so they are safe as file names.
    fn list_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.txt"))
    }

    fn list_url(&self, id: &str) -> Option<&str> {
        find_list(id).map(|list| list.url).or_else(|| {
            let custom = self.state.custom.iter().find(|list| list.id == id)?;
            Some(&custom.url)
        })
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.state.enabled.contains(id)
    }

    /// Catalogue lists in their fixed order, then the user's own.
    pub fn entries(&self) -> Vec<Entry> {
        let known = super::CATALOGUE.iter().map(|list| (list.id, list.name));
        let custom = self
            .state
            .custom
            .iter()
            .map(|list| (list.id.as_str(), list.url.as_str()));
        known
            .chain(custom)
            .map(|(id, name)| {
                let state = self.state.lists.get(id).cloned().unwrap_or_default();
                let is_custom = find_list(id).is_none();
                Entry {
                    id: id.to_string(),
                    name: state
                        .title
                        .filter(|_| is_custom)
                        .unwrap_or_else(|| name.to_string()),
                    enabled: self.is_enabled(id),
                    rules: state.rules,
                    updated: (state.checked > 0).then_some(state.checked),
                    failing: state.failures > 0,
                }
            })
            .collect()
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> io::Result<()> {
        if self.list_url(id).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "unknown filter list",
            ));
        }
        if enabled {
            self.state.enabled.insert(id.to_string());
        } else {
            self.state.enabled.remove(id);
        }
        self.save()
    }

    pub fn custom_lists(&self) -> &[CustomList] {
        &self.state.custom
    }

    /// Adds and enables a list by HTTPS address and returns its id.
    pub fn add_custom(&mut self, address: &str) -> io::Result<String> {
        let address = address.trim();
        let valid = url::split(address).is_some_and(|parts| {
            parts.scheme.eq_ignore_ascii_case("https")
                && !parts.host.is_empty()
                && parts.userinfo.is_none()
        }) && !address.contains(char::is_whitespace);
        if !valid {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "The address of a filter list must start with https://.",
            ));
        }
        if let Some(known) = super::CATALOGUE.iter().find(|list| list.url == address) {
            self.set_enabled(known.id, true)?;
            return Ok(known.id.to_string());
        }
        let id = format!("custom-{:016x}", fnv1a(address.as_bytes()));
        if !self.state.custom.iter().any(|list| list.id == id) {
            self.state.custom.push(CustomList {
                id: id.clone(),
                url: address.to_string(),
            });
        }
        self.set_enabled(&id, true)?;
        Ok(id)
    }

    pub fn remove_custom(&mut self, id: &str) -> io::Result<()> {
        if !self.state.custom.iter().any(|list| list.id == id) {
            return Ok(());
        }
        self.state.custom.retain(|list| list.id != id);
        self.state.enabled.remove(id);
        self.state.lists.remove(id);
        remove_if_present(&self.list_path(id))?;
        self.save()
    }

    /// Enabled lists that should be fetched now.
    pub fn due(&self, now: i64) -> Vec<Request> {
        self.requests(|state| state.is_due(now))
    }

    /// Every enabled list, for an update the user asked for.
    pub fn update_all(&self) -> Vec<Request> {
        self.requests(|_| true)
    }

    fn requests(&self, wanted: impl Fn(&ListState) -> bool) -> Vec<Request> {
        self.state
            .enabled
            .iter()
            .filter_map(|id| {
                let state = self.state.lists.get(id).cloned().unwrap_or_default();
                let cached = self.list_path(id).is_file();
                if cached && !wanted(&state) {
                    return None;
                }
                // Without a cached file a failed list still waits its turn.
                if !cached && state.failures > 0 && !wanted(&state) {
                    return None;
                }
                Some(Request {
                    id: id.clone(),
                    url: self.list_url(id)?.to_string(),
                    headers: if cached { state.headers() } else { Vec::new() },
                })
            })
            .collect()
    }

    /// Takes the answer to a [`Request`]. A refused answer keeps the old list.
    pub fn accept(
        &mut self,
        id: &str,
        response: Response,
        now: i64,
    ) -> io::Result<Result<Update, Refusal>> {
        if self.list_url(id).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "unknown filter list",
            ));
        }
        let path = self.list_path(id);
        let outcome = match response.status {
            304 if path.is_file() => Ok(None),
            200 => validate(&response.body).map(Some),
            status => Err(Refusal::Status(status)),
        };
        let text = match outcome {
            Ok(text) => text,
            Err(refusal) => {
                self.failed(id, now)?;
                return Ok(Err(refusal));
            }
        };
        let mut state = self.state.lists.get(id).cloned().unwrap_or_default();
        (state.checked, state.tried, state.failures) = (now, now, 0);
        state.etag = response.etag.or(state.etag.filter(|_| text.is_none()));
        state.last_modified = response
            .last_modified
            .or(state.last_modified.filter(|_| text.is_none()));
        let mut update = Update::Unchanged;
        if let Some(text) = text {
            let header = parse_header(text);
            state.expires = header.expires.unwrap_or(0);
            state.title = header.title;
            state.rules = count_rules(text);
            if std::fs::read(&path).ok().as_deref() != Some(text.as_bytes()) {
                write_atomic(&path, text.as_bytes())?;
                update = Update::Changed;
            }
        }
        self.state.lists.insert(id.to_string(), state);
        self.save()?;
        Ok(Ok(update))
    }

    /// Notes a failed download, so the next attempt waits longer each time.
    pub fn failed(&mut self, id: &str, now: i64) -> io::Result<()> {
        let state = self.state.lists.entry(id.to_string()).or_default();
        state.failures = state.failures.saturating_add(1);
        state.tried = now;
        self.save()
    }

    /// Everything the engine should filter with: enabled lists that are on
    /// disk, own rules without faulty lines, and the exceptions.
    pub fn active_texts(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .state
            .enabled
            .iter()
            .filter_map(|id| std::fs::read_to_string(self.list_path(id)).ok())
            .collect();
        let rules = self.my_rules().unwrap_or_default();
        let bad: BTreeSet<usize> = check_rules(&rules).iter().map(|error| error.line).collect();
        let good: Vec<&str> = rules
            .lines()
            .enumerate()
            .filter(|(index, _)| !bad.contains(&(index + 1)))
            .map(|(_, line)| line)
            .collect();
        out.push(good.join("\n"));
        out.push(
            self.state
                .exceptions
                .iter()
                .map(|site| format!("@@||{site}^$document\n"))
                .collect(),
        );
        out.retain(|text| !text.trim().is_empty());
        out
    }

    pub fn my_rules(&self) -> io::Result<String> {
        match std::fs::read_to_string(self.dir.join(RULES_FILE)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            result => result,
        }
    }

    /// Saves the text as typed and reports the lines that will be skipped.
    pub fn set_my_rules(&self, text: &str) -> io::Result<Vec<RuleError>> {
        write_atomic(&self.dir.join(RULES_FILE), text.as_bytes())?;
        Ok(check_rules(text))
    }

    pub fn exceptions(&self) -> impl Iterator<Item = &str> {
        self.state.exceptions.iter().map(String::as_str)
    }

    /// Turns blocking off or on for a site, given as a URL or a host.
    pub fn set_exception(&mut self, site: &str, excepted: bool) -> io::Result<()> {
        let site = normalize_site(site)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a site"))?;
        if excepted {
            self.state.exceptions.insert(site);
        } else {
            // Also lift an exception for a parent, or the switch would not work.
            self.state.exceptions.retain(|known| !covers(known, &site));
        }
        self.save()
    }

    pub fn is_excepted(&self, site: &str) -> bool {
        normalize_site(site).is_some_and(|site| {
            self.state
                .exceptions
                .iter()
                .any(|known| covers(known, &site))
        })
    }
}

fn covers(known: &str, site: &str) -> bool {
    site.strip_suffix(known)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// `https://www.Example.com/page` and `example.com` are both `example.com`.
pub fn normalize_site(site: &str) -> Option<String> {
    let site = site.trim();
    let host = match url::split(site) {
        Some(parts) if parts.is_web() => parts.host,
        Some(_) => return None,
        None => url::split_port(site.split('/').next()?).0,
    };
    let host = url::strip_www(host).trim_end_matches('.').to_lowercase();
    let valid = !host.is_empty()
        && !host.starts_with('.')
        && !host.contains("..")
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '[' | ']' | ':'));
    valid.then_some(host)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::TempDir;

    const NOW: i64 = 1_798_545_600;

    fn list(text: &str) -> Response {
        Response {
            status: 200,
            etag: Some("\"v1\"".into()),
            body: text.into(),
            ..Response::default()
        }
    }

    #[test]
    fn downloads_are_cached_and_checked_again_later() {
        let dir = TempDir::new("filters");
        let mut store = Store::open(dir.path(), &["nl_NL"]).unwrap();
        let due = store.due(NOW);
        assert!(
            due.iter().any(|r| r.id == "easylist-dutch")
                && due.iter().all(|r| r.headers.is_empty())
        );

        let body = "! Title: T\n! Expires: 1 day\n||ads.example^\n";
        assert_eq!(
            store.accept("easylist", list(body), NOW).unwrap(),
            Ok(Update::Changed)
        );
        assert!(!store.due(NOW + 100).iter().any(|r| r.id == "easylist"));

        let mut store = Store::open(dir.path(), &[]).unwrap();
        assert!(
            store.is_enabled("easylist-dutch"),
            "the first choice is kept"
        );
        assert_eq!(store.active_texts(), [body]);
        let later = NOW + 86_400;
        let request = store
            .due(later)
            .into_iter()
            .find(|r| r.id == "easylist")
            .unwrap();
        assert_eq!(request.headers, [("If-None-Match", "\"v1\"".to_string())]);
        let unchanged = Response {
            status: 304,
            ..Response::default()
        };
        assert_eq!(
            store.accept("easylist", unchanged, later).unwrap(),
            Ok(Update::Unchanged)
        );
        assert_eq!(
            store.accept("easylist", list(body), later).unwrap(),
            Ok(Update::Unchanged)
        );
        assert!(!store.due(later + 100).iter().any(|r| r.id == "easylist"));
        let entry = store
            .entries()
            .into_iter()
            .find(|e| e.id == "easylist")
            .unwrap();
        assert_eq!(
            (entry.rules, entry.updated, entry.name.as_str()),
            (1, Some(later), "EasyList")
        );
    }

    #[test]
    fn a_bad_answer_keeps_the_old_list() {
        let dir = TempDir::new("filters");
        let mut store = Store::open(dir.path(), &[]).unwrap();
        store
            .accept("easylist", list("||ads.example^\n"), NOW)
            .unwrap()
            .unwrap();
        let page = list("<html>Sign in</html>");
        assert_eq!(
            store.accept("easylist", page, NOW + 1).unwrap(),
            Err(Refusal::WebPage)
        );
        let gone = Response {
            status: 404,
            ..Response::default()
        };
        assert_eq!(
            store.accept("easylist", gone, NOW + 2).unwrap(),
            Err(Refusal::Status(404))
        );
        assert_eq!(store.active_texts(), ["||ads.example^\n"]);
        assert!(store.accept("../evil", list("||a.example^"), NOW).is_err());
        let missing = Response {
            status: 304,
            ..Response::default()
        };
        assert_eq!(
            store.accept("easyprivacy", missing, NOW).unwrap(),
            Err(Refusal::Status(304))
        );
        assert!(
            !store.due(NOW + 60).iter().any(|r| r.id == "easyprivacy"),
            "waits after a failure"
        );
        assert!(store.due(NOW + 3600).iter().any(|r| r.id == "easyprivacy"));
    }

    #[test]
    fn custom_lists_and_rules() {
        let dir = TempDir::new("filters");
        let mut store = Store::open(dir.path(), &[]).unwrap();
        for bad in [
            "http://a.example/l.txt",
            "file:///etc/passwd",
            "https://",
            "nonsense",
            "https://a.example/a b",
        ] {
            assert!(store.add_custom(bad).is_err(), "{bad}");
        }
        let id = store.add_custom("https://lists.example/ads.txt").unwrap();
        assert_eq!(
            store.add_custom("https://lists.example/ads.txt").unwrap(),
            id
        );
        assert_eq!(store.custom_lists().len(), 1);
        assert_eq!(
            store
                .add_custom("https://easylist.to/easylist/fanboy-social.txt")
                .unwrap(),
            "fanboy-social"
        );
        store
            .accept(&id, list("! Title: Mine\n||c.example^\n"), NOW)
            .unwrap()
            .unwrap();
        assert_eq!(store.entries().last().unwrap().name, "Mine");
        store.remove_custom(&id).unwrap();
        assert!(store.active_texts().is_empty());

        let errors = store.set_my_rules("||mine.example^\n||\n").unwrap();
        assert_eq!(errors.len(), 1);
        assert_eq!(store.my_rules().unwrap(), "||mine.example^\n||\n");
        assert_eq!(store.active_texts(), ["||mine.example^"]);
    }

    #[test]
    fn exceptions_cover_subdomains() {
        let dir = TempDir::new("filters");
        let mut store = Store::open(dir.path(), &[]).unwrap();
        store
            .set_exception("https://www.News.example/today", true)
            .unwrap();
        assert!(store.is_excepted("news.example") && store.is_excepted("https://m.news.example/x"));
        assert!(!store.is_excepted("fakenews.example") && !store.is_excepted("solene://settings"));
        assert_eq!(store.active_texts(), ["@@||news.example^$document\n"]);
        store.set_exception("m.news.example", false).unwrap();
        assert!(!store.is_excepted("news.example"));
        assert!(store.set_exception("a^b", true).is_err());
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let dir = TempDir::new("filters");
        std::fs::write(dir.path().join(STATE_FILE), "enabled = 3").unwrap();
        let store = Store::open(dir.path(), &[]).unwrap();
        assert!(store.is_enabled("easylist"));
        assert!(dir.path().join("filters.toml.damaged").exists());
    }
}
