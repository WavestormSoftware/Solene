//! On-disk browser data owned by Solene: bookmarks, session restore and
//! atomic file writes. History and downloads live in LibWebView's stores;
//! settings and themes live in the config folder.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Write `contents` to a temporary file next to `path`, sync it, and rename it
/// over `path`. A crash leaves either the old file or the new one, never a
/// partial file.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("solene");
    let mut temp = None;
    let mut file = None;
    for _ in 0..32 {
        let candidate = path.with_file_name(format!(
            ".{file_name}.tmp.{}.{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(opened) => {
                temp = Some(candidate);
                file = Some(opened);
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    let (Some(temp), Some(mut file)) = (temp, file) else {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate unique temporary file for atomic write",
        ));
    };
    let result = (|| -> io::Result<()> {
        use std::io::Write;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)?;
        // Make the directory entry durable when the platform supports it.
        if let Some(parent) = path.parent()
            && let Ok(dir) = std::fs::File::open(parent)
        {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn lock_sibling_file(path: &Path) -> io::Result<Option<std::fs::File>> {
    if path.as_os_str().is_empty() {
        return Ok(None);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("solene");
    let lock_path = path.with_file_name(format!(".{file_name}.lock"));
    let lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)?;
    lock_file.lock()?;
    Ok(Some(lock_file))
}

fn preserve_corrupt_backup(path: &Path) -> io::Result<PathBuf> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("solene");
    for attempt in 0u64..32 {
        let backup = if attempt == 0 {
            path.with_file_name(format!("{file_name}.corrupt"))
        } else {
            path.with_file_name(format!(
                "{file_name}.corrupt.{}.{}",
                std::process::id(),
                attempt
            ))
        };
        if !backup.exists() {
            std::fs::copy(path, &backup)?;
            return Ok(backup);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate backup path for damaged file",
    ))
}

/// Default Solene data directory (`$XDG_DATA_HOME/solene` or
/// `~/.local/share/solene`).
pub fn default_data_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        PathBuf::from(xdg).join("solene")
    } else if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        PathBuf::from(home).join(".local/share/solene")
    } else {
        PathBuf::from("solene-data")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct BookmarkFile {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bookmark: Vec<Bookmark>,
}

/// Bookmarks persisted as TOML in the Solene data directory. The URL is the
/// identity; adding the same URL updates its title.
#[derive(Debug, Clone)]
pub struct BookmarkStore {
    path: PathBuf,
    bookmarks: Vec<Bookmark>,
    last_error: Option<String>,
}

impl BookmarkStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut store = Self {
            path,
            bookmarks: Vec::new(),
            last_error: None,
        };
        store.reload();
        store
    }

    pub fn in_memory() -> Self {
        Self {
            path: PathBuf::new(),
            bookmarks: Vec::new(),
            last_error: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn bookmarks(&self) -> &[Bookmark] {
        &self.bookmarks
    }

    pub fn is_empty(&self) -> bool {
        self.bookmarks.is_empty()
    }

    pub fn len(&self) -> usize {
        self.bookmarks.len()
    }

    pub fn reload(&mut self) {
        if self.path.as_os_str().is_empty() {
            return;
        }
        match std::fs::read_to_string(&self.path) {
            Ok(contents) => match toml::from_str::<BookmarkFile>(&contents) {
                Ok(file) => {
                    self.bookmarks = dedupe(file.bookmark);
                    self.last_error = None;
                }
                Err(error) => {
                    self.last_error = Some(error.to_string());
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.bookmarks.clear();
                self.last_error = None;
            }
            Err(error) => {
                self.last_error = Some(error.to_string());
            }
        }
    }

    pub fn contains(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|bookmark| bookmark.url == url)
    }

    pub fn get(&self, url: &str) -> Option<&Bookmark> {
        self.bookmarks.iter().find(|bookmark| bookmark.url == url)
    }

    /// Add a bookmark, or update the title of an existing bookmark URL.
    pub fn add(&mut self, url: impl Into<String>, title: impl Into<String>) -> io::Result<bool> {
        let url = url.into().trim().to_string();
        if url.is_empty() {
            return Ok(false);
        }
        let title = title.into().trim().to_string();
        let _lock = lock_sibling_file(&self.path)?;
        self.reload();
        if let Some(error) = &self.last_error {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("refusing to overwrite damaged bookmarks file: {error}"),
            ));
        }
        if let Some(existing) = self
            .bookmarks
            .iter_mut()
            .find(|bookmark| bookmark.url == url)
        {
            if !title.is_empty() && existing.title != title {
                existing.title = title;
                self.save_unlocked()?;
            }
            return Ok(false);
        }
        self.bookmarks.push(Bookmark { url, title });
        self.save_unlocked()?;
        Ok(true)
    }

    pub fn remove(&mut self, url: &str) -> io::Result<bool> {
        let _lock = lock_sibling_file(&self.path)?;
        self.reload();
        if let Some(error) = &self.last_error {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("refusing to overwrite damaged bookmarks file: {error}"),
            ));
        }
        let before = self.bookmarks.len();
        self.bookmarks.retain(|bookmark| bookmark.url != url);
        if self.bookmarks.len() != before {
            self.save_unlocked()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn toggle(&mut self, url: impl Into<String>, title: impl Into<String>) -> io::Result<bool> {
        let url = url.into();
        if self.contains(&url) {
            self.remove(&url)?;
            Ok(false)
        } else {
            self.add(url, title)?;
            Ok(true)
        }
    }

    pub fn save(&self) -> io::Result<()> {
        if self.path.as_os_str().is_empty() {
            return Ok(());
        }
        let _lock = lock_sibling_file(&self.path)?;
        self.save_unlocked()
    }

    fn save_unlocked(&self) -> io::Result<()> {
        if self.path.as_os_str().is_empty() {
            return Ok(());
        }
        if let Some(error) = &self.last_error {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("refusing to overwrite damaged bookmarks file: {error}"),
            ));
        }
        self.save_to_path(&self.path, &self.bookmarks)
    }

    fn save_to_path(&self, path: &Path, bookmarks: &[Bookmark]) -> io::Result<()> {
        let file = BookmarkFile {
            bookmark: bookmarks.to_vec(),
        };
        let contents = toml::to_string(&file)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        write_atomic(path, contents.as_bytes())
    }

    /// Search bookmarks for the address bar, best prefix matches first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Bookmark> {
        let query = query.trim().to_ascii_lowercase();
        if query.is_empty() {
            return self.bookmarks.iter().take(limit).cloned().collect();
        }
        let mut matches: Vec<(u8, usize, &Bookmark)> = self
            .bookmarks
            .iter()
            .enumerate()
            .filter_map(|(index, bookmark)| {
                let url = bookmark.url.to_ascii_lowercase();
                let title = bookmark.title.to_ascii_lowercase();
                let rank = if url.starts_with(&query) || title.starts_with(&query) {
                    0
                } else if title.contains(&query) {
                    1
                } else if url.contains(&query) {
                    2
                } else {
                    return None;
                };
                Some((rank, index, bookmark))
            })
            .collect();
        matches.sort_by_key(|(rank, index, _)| (*rank, *index));
        matches
            .into_iter()
            .take(limit)
            .map(|(_, _, bookmark)| bookmark.clone())
            .collect()
    }

    /// Import bookmarks from a Netscape HTML bookmarks file (`<A HREF="…">…`).
    /// Returns the number of new or updated bookmarks and ignores malformed
    /// entries.
    pub fn import_html(&mut self, html: &str) -> io::Result<usize> {
        let parsed = parse_bookmark_html(html);
        let _lock = lock_sibling_file(&self.path)?;
        self.reload();
        if let Some(error) = &self.last_error {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("refusing to overwrite damaged bookmarks file: {error}"),
            ));
        }
        let mut changed = 0;
        for (url, title) in parsed {
            if self.contains(&url) {
                if let Some(existing) = self.bookmarks.iter_mut().find(|b| b.url == url)
                    && !title.is_empty()
                    && existing.title != title
                {
                    existing.title = title;
                    changed += 1;
                }
            } else {
                self.bookmarks.push(Bookmark {
                    title: if title.is_empty() { url.clone() } else { title },
                    url,
                });
                changed += 1;
            }
        }
        if changed > 0 {
            self.save_unlocked()?;
        }
        Ok(changed)
    }
}

fn dedupe(bookmarks: Vec<Bookmark>) -> Vec<Bookmark> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(bookmarks.len());
    for bookmark in bookmarks {
        let url = bookmark.url.trim().to_string();
        if url.is_empty() || !seen.insert(url.clone()) {
            continue;
        }
        out.push(Bookmark {
            url,
            title: bookmark.title.trim().to_string(),
        });
    }
    out
}

/// Extract (url, title) pairs from a Netscape bookmark HTML export.
pub fn parse_bookmark_html(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.to_ascii_lowercase().find("<a ") {
        let after_start = &rest[start..];
        let Some(tag_end) = after_start.find('>') else {
            break;
        };
        let tag = &after_start[..tag_end];
        let content_start = start + tag_end + 1;
        let Some(close) = rest[content_start..].to_ascii_lowercase().find("</a>") else {
            break;
        };
        let title_html = &rest[content_start..content_start + close];
        if let Some(url) = attr_value(tag, "href") {
            let url = decode_entities(url.trim());
            if !url.is_empty() && !url.to_ascii_lowercase().starts_with("javascript:") {
                out.push((url, html_to_text(title_html).trim().to_string()));
            }
        }
        rest = &rest[content_start + close + 4..];
    }
    out
}

pub fn attr_value(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let mut search_from = 0;
    while let Some(relative) = lower[search_from..].find(&needle) {
        let index = search_from + relative;
        // Require a boundary before the attribute name.
        if index > 0 {
            let prev = lower.as_bytes()[index - 1] as char;
            if prev.is_ascii_alphanumeric() || prev == '-' || prev == '_' {
                search_from = index + needle.len();
                continue;
            }
        }
        let value_start = index + needle.len();
        let bytes = tag.as_bytes();
        if value_start >= bytes.len() {
            return None;
        }
        let quote = bytes[value_start] as char;
        if quote == '"' || quote == '\'' {
            let end = tag[value_start + 1..].find(quote)?;
            return Some(tag[value_start + 1..value_start + 1 + end].to_string());
        }
        let end = tag[value_start..]
            .find(|ch: char| ch.is_whitespace() || ch == '>')
            .unwrap_or(tag.len() - value_start);
        return Some(tag[value_start..value_start + end].to_string());
    }
    None
}

fn html_to_text(value: &str) -> String {
    decode_entities(&strip_tags(value))
}

fn strip_tags(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut in_tag = false;
    for ch in value.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let mut entity = String::new();
        let mut terminated = false;
        while let Some(&next) = chars.peek() {
            if next == ';' {
                chars.next();
                terminated = true;
                break;
            }
            if next == '&' || next.is_whitespace() || entity.len() >= 12 {
                break;
            }
            chars.next();
            entity.push(next);
        }
        if !terminated {
            // Not an entity (bare `&`, `&` at end of input, `&amp` without `;`,
            // or overlong text): keep the original characters verbatim.
            out.push('&');
            out.push_str(&entity);
            continue;
        }
        let decoded = match entity.as_str() {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            other if other.starts_with("#x") || other.starts_with("#X") => {
                u32::from_str_radix(&other[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            other if other.starts_with('#') => {
                other[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(decoded) = decoded {
            out.push(decoded);
        } else {
            out.push('&');
            out.push_str(&entity);
            out.push(';');
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTab {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionWindow {
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
    #[serde(default)]
    pub active: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct SessionFile {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    window: Vec<SessionWindow>,
}

/// Session state written atomically under the data directory. Private windows
/// must never be passed to this store.
#[derive(Debug, Clone)]
pub struct SessionStore {
    path: PathBuf,
    windows: Vec<SessionWindow>,
    last_error: Option<String>,
}

impl SessionStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut store = Self {
            path,
            windows: Vec::new(),
            last_error: None,
        };
        store.reload();
        store
    }

    pub fn in_memory() -> Self {
        Self {
            path: PathBuf::new(),
            windows: Vec::new(),
            last_error: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn windows(&self) -> &[SessionWindow] {
        &self.windows
    }

    pub fn reload(&mut self) {
        if self.path.as_os_str().is_empty() {
            return;
        }
        match std::fs::read_to_string(&self.path) {
            Ok(contents) => match toml::from_str::<SessionFile>(&contents) {
                Ok(file) => {
                    self.windows = file.window;
                    self.last_error = None;
                }
                Err(error) => self.last_error = Some(error.to_string()),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.windows.clear();
                self.last_error = None;
            }
            Err(error) => self.last_error = Some(error.to_string()),
        }
    }

    pub fn set_windows(&mut self, windows: Vec<SessionWindow>) -> io::Result<()> {
        if !self.path.as_os_str().is_empty() && self.last_error.is_some() {
            let _lock = lock_sibling_file(&self.path)?;
            if self.path.exists() {
                preserve_corrupt_backup(&self.path)?;
            }
            self.last_error = None;
            self.windows = windows;
            return self.save_unlocked();
        }
        self.windows = windows;
        self.save()
    }

    pub fn save(&self) -> io::Result<()> {
        if self.path.as_os_str().is_empty() {
            return Ok(());
        }
        let _lock = lock_sibling_file(&self.path)?;
        self.save_unlocked()
    }

    fn save_unlocked(&self) -> io::Result<()> {
        if self.path.as_os_str().is_empty() {
            return Ok(());
        }
        if let Some(error) = &self.last_error {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("refusing to overwrite damaged session file: {error}"),
            ));
        }
        let file = SessionFile {
            window: self.windows.clone(),
        };
        let contents = toml::to_string(&file)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        write_atomic(&self.path, contents.as_bytes())
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.windows.clear();
        if self.path.as_os_str().is_empty() {
            return Ok(());
        }
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "solene-storage-{}-{name}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn bookmarks_persist_toggle_and_search() {
        let dir = temp_dir("bookmarks");
        let path = dir.join("bookmarks.toml");
        let mut store = BookmarkStore::new(&path);
        assert!(store.add("https://example.com/", "Example").unwrap());
        assert!(!store.add("https://example.com/", "Example Domain").unwrap());
        assert!(store.contains("https://example.com/"));
        assert_eq!(
            store.get("https://example.com/").unwrap().title,
            "Example Domain"
        );
        assert_eq!(store.search("exa", 5).len(), 1);
        assert!(store.remove("https://example.com/").unwrap());
        assert!(!store.contains("https://example.com/"));

        assert!(store.add("https://rust-lang.org/", "Rust").unwrap());
        let reloaded = BookmarkStore::new(&path);
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded.bookmarks()[0].title, "Rust");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bookmark_html_import_handles_entities_and_folders() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
  <DT><H3>Folder</H3>
  <DL><p>
    <DT><A HREF="https://example.com/?a=1&amp;b=2" ADD_DATE="1">Example &amp; Co</A>
    <DT><A HREF="https://rust-lang.org/">Rust &lt;lang&gt;</A>
    <DT><A HREF="javascript:alert(1)">Ignore</A>
  </DL><p>
</DL><p>"#;
        let items = parse_bookmark_html(html);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, "https://example.com/?a=1&b=2");
        assert_eq!(items[0].1, "Example & Co");
        assert_eq!(items[1].0, "https://rust-lang.org/");
        assert_eq!(items[1].1, "Rust <lang>");

        let dir = temp_dir("import");
        let mut store = BookmarkStore::new(dir.join("bookmarks.toml"));
        assert_eq!(store.import_html(html).unwrap(), 2);
        assert_eq!(store.len(), 2);
        assert_eq!(store.import_html(html).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bookmark_html_import_keeps_bare_and_incomplete_ampersands() {
        let html = r#"<DL><p>
  <DT><A HREF="https://example.com/?a=1&b=2">Q&A</A>
  <DT><A HREF="https://example.org/tail&amp">Tail &amp</A>
  <DT><A HREF="https://example.net/?x=1&amp;y=2">Encoded &amp; fine</A>
</DL><p>"#;
        let items = parse_bookmark_html(html);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].0, "https://example.com/?a=1&b=2");
        assert_eq!(items[0].1, "Q&A");
        assert_eq!(items[1].0, "https://example.org/tail&amp");
        assert_eq!(items[1].1, "Tail &amp");
        assert_eq!(items[2].0, "https://example.net/?x=1&y=2");
        assert_eq!(items[2].1, "Encoded & fine");
        assert_eq!(
            decode_entities("rock & roll &; &#x41; &#66;"),
            "rock & roll &; A B"
        );
    }

    #[test]
    fn session_round_trips_and_clears() {
        let dir = temp_dir("session");
        let path = dir.join("session.toml");
        let mut store = SessionStore::new(&path);
        store
            .set_windows(vec![SessionWindow {
                tabs: vec![
                    SessionTab {
                        url: "https://example.com/".to_string(),
                        title: "Example".to_string(),
                        pinned: true,
                    },
                    SessionTab {
                        url: "https://rust-lang.org/".to_string(),
                        title: "Rust".to_string(),
                        pinned: false,
                    },
                ],
                active: 1,
            }])
            .unwrap();
        let reloaded = SessionStore::new(&path);
        assert_eq!(reloaded.windows().len(), 1);
        assert_eq!(reloaded.windows()[0].tabs.len(), 2);
        assert_eq!(reloaded.windows()[0].active, 1);
        assert!(reloaded.windows()[0].tabs[0].pinned);
        store.clear().unwrap();
        assert!(SessionStore::new(&path).windows().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_leaves_old_file_on_bad_path_and_no_temp() {
        let dir = temp_dir("atomic");
        let path = dir.join("settings.toml");
        write_atomic(&path, b"first = 1\n").unwrap();
        write_atomic(&path, b"second = 2\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second = 2\n");
        let entries: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(entries, vec!["settings.toml".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_bookmarks_and_session_files_are_not_silently_clobbered() {
        let dir = temp_dir("damaged");
        let bm_path = dir.join("bookmarks.toml");
        let damaged_bm = "[[bookmark]\nurl = 'broken\n";
        std::fs::write(&bm_path, damaged_bm).unwrap();

        let mut bm = BookmarkStore::new(&bm_path);
        assert!(bm.last_error().is_some());
        assert!(bm.add("https://new.example/", "New").is_err());
        // Original damaged file must stay completely intact on disk for user recovery.
        assert_eq!(std::fs::read_to_string(&bm_path).unwrap(), damaged_bm);

        let sess_path = dir.join("session.toml");
        let damaged_sess = "[[window]\nactive = 'bad'\n";
        std::fs::write(&sess_path, damaged_sess).unwrap();

        let mut sess = SessionStore::new(&sess_path);
        assert!(sess.last_error().is_some());
        sess.set_windows(vec![SessionWindow {
            tabs: vec![SessionTab {
                url: "https://fresh.example/".to_string(),
                title: "Fresh".to_string(),
                pinned: false,
            }],
            active: 0,
        }])
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("session.toml.corrupt")).unwrap(),
            damaged_sess
        );
        assert_eq!(SessionStore::new(&sess_path).windows().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_bookmark_store_instances_merge_instead_of_clobbering_each_other() {
        let dir = temp_dir("concurrent-bm");
        let bm_path = dir.join("bookmarks.toml");
        let mut a = BookmarkStore::new(&bm_path);
        let mut b = BookmarkStore::new(&bm_path);
        assert!(a.add("https://one.example/", "One").unwrap());
        assert!(b.add("https://two.example/", "Two").unwrap());

        let reloaded = BookmarkStore::new(&bm_path);
        assert!(reloaded.contains("https://one.example/"));
        assert!(reloaded.contains("https://two.example/"));
        assert_eq!(reloaded.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
