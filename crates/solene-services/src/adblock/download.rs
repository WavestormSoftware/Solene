//! Reading list headers, refusing files that are not lists, planning updates.

use super::rules::check_line;
use serde::{Deserialize, Serialize};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
const DEFAULT_EXPIRY: i64 = 4 * DAY;
const MAX_BYTES: usize = 32 * 1024 * 1024;

/// What the engine should fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: String,
    pub url: String,
    /// Conditional headers, so that an unchanged list costs almost nothing.
    pub headers: Vec<(&'static str, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Status(u16),
    Empty,
    TooLarge,
    NotText,
    /// A web page, often a login screen of a public network.
    WebPage,
    NotAFilterList,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(status) => write!(f, "The server answered with status {status}."),
            Self::Empty => f.write_str("The file is empty."),
            Self::TooLarge => f.write_str("The file is larger than 32 MB."),
            Self::NotText => f.write_str("The file is not text."),
            Self::WebPage => f.write_str("The address leads to a web page, not a filter list."),
            Self::NotAFilterList => f.write_str("The file does not look like a filter list."),
        }
    }
}

/// The `! Key: value` lines at the top of a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListHeader {
    pub title: Option<String>,
    pub homepage: Option<String>,
    pub license: Option<String>,
    pub version: Option<String>,
    /// Seconds between updates that the list asks for.
    pub expires: Option<i64>,
}

pub fn parse_header(text: &str) -> ListHeader {
    let mut header = ListHeader::default();
    let lines = text.trim_start_matches('\u{feff}').lines().take(60);
    for line in lines {
        let Some(comment) = line.strip_prefix(['!', '#']) else {
            continue;
        };
        let Some((key, value)) = comment.split_once(':') else {
            continue;
        };
        let value = value.trim();
        let slot = match key.trim().to_ascii_lowercase().as_str() {
            "title" => &mut header.title,
            "homepage" => &mut header.homepage,
            "licence" | "license" => &mut header.license,
            "version" => &mut header.version,
            "expires" => {
                header.expires = header.expires.or_else(|| parse_expiry(value));
                continue;
            }
            _ => continue,
        };
        if slot.is_none() && !value.is_empty() {
            *slot = Some(
                value
                    .chars()
                    .filter(|c| !crate::url::is_deceptive(*c))
                    .take(200)
                    .collect(),
            );
        }
    }
    header
}

/// `4 days (update frequency)`, `12 hours`, `5`. Kept between an hour and two
/// weeks.
fn parse_expiry(value: &str) -> Option<i64> {
    let digits = value.bytes().take_while(u8::is_ascii_digit).count();
    let amount: i64 = value[..digits].parse().ok().filter(|n| *n > 0)?;
    let unit = value[digits..].trim_start().to_ascii_lowercase();
    let size = if unit.starts_with('h') { HOUR } else { DAY };
    Some(amount.saturating_mul(size).clamp(HOUR, 14 * DAY))
}

/// Accepts a downloaded body as list text.
pub fn validate(body: &[u8]) -> Result<&str, Refusal> {
    if body.len() > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    let text = std::str::from_utf8(body).map_err(|_| Refusal::NotText)?;
    let text = text.trim_start_matches('\u{feff}');
    if text.contains('\0') {
        return Err(Refusal::NotText);
    }
    let start = text.trim_start();
    if start.is_empty() {
        return Err(Refusal::Empty);
    }
    let head: String = start
        .chars()
        .take(512)
        .collect::<String>()
        .to_ascii_lowercase();
    if ["<!doctype", "<html", "<head", "<?xml", "<script", "<body"]
        .iter()
        .any(|tag| head.contains(tag))
    {
        return Err(Refusal::WebPage);
    }
    let (mut good, mut bad) = (0, 0);
    for line in text.lines().map(str::trim) {
        if line.is_empty()
            || line.starts_with(['!', '['])
            || (line.starts_with('#') && !line.starts_with("##"))
        {
            continue;
        }
        match check_line(line) {
            Ok(()) => good += 1,
            Err(_) => bad += 1,
        }
        if good + bad == 500 {
            break;
        }
    }
    // Lists use extensions this check does not know, prose fails nearly always.
    if good == 0 || bad > good {
        return Err(Refusal::NotAFilterList);
    }
    Ok(text)
}

/// What is remembered about a downloaded list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct ListState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
    /// Last time the server confirmed the content, unix seconds.
    pub checked: i64,
    /// Last attempt, successful or not.
    pub tried: i64,
    pub failures: u32,
    pub expires: i64,
    pub rules: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl ListState {
    /// When to ask again.
    pub fn next_check(&self) -> i64 {
        if self.failures > 0 {
            let wait = (HOUR << (self.failures - 1).min(5)).min(DAY);
            return self.tried.saturating_add(wait);
        }
        if self.checked == 0 {
            return 0;
        }
        let expiry = if self.expires > 0 {
            self.expires
        } else {
            DEFAULT_EXPIRY
        };
        self.checked.saturating_add(expiry)
    }

    /// A clock that was set back must not stop updates.
    pub fn is_due(&self, now: i64) -> bool {
        now >= self.next_check() || now < self.tried
    }

    pub fn headers(&self) -> Vec<(&'static str, String)> {
        let etag = self.etag.clone().map(|value| ("If-None-Match", value));
        let date = self
            .last_modified
            .clone()
            .map(|value| ("If-Modified-Since", value));
        etag.into_iter().chain(date).collect()
    }
}

pub(super) fn count_rules(text: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(['!', '[']))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    #[test]
    fn headers() {
        let text = "\u{feff}[Adblock Plus 2.0]\n! Title: My list\n!Homepage:   https://a.example/\n! License: CC0\n! Expires: 12 hours (update frequency)\n||ads.example^\n";
        let header = parse_header(text);
        assert_eq!(header.title.as_deref(), Some("My list"));
        assert_eq!(header.homepage.as_deref(), Some("https://a.example/"));
        assert_eq!(header.expires, Some(12 * HOUR));
        for (value, expected) in [
            ("4 days", Some(4 * DAY)),
            ("1 day", Some(DAY)),
            ("5", Some(5 * DAY)),
            ("900 days", Some(14 * DAY)),
            ("0 days", None),
            ("soon", None),
            ("99999999999999999999 days", None),
        ] {
            assert_eq!(parse_expiry(value), expected, "{value}");
        }
    }

    #[test]
    fn only_filter_lists_pass() {
        assert!(validate(b"! Title: x\n||ads.example^$third-party\nexample.com##.ad\n").is_ok());
        assert!(validate(b"127.0.0.1 ads.example\n0.0.0.0 b.example\n").is_ok());
        for (body, refusal) in [
            (&b""[..], Refusal::Empty),
            (b"  \n", Refusal::Empty),
            (b"\n<!DOCTYPE html><html>Sign in", Refusal::WebPage),
            (b"\xff\xfe\x00", Refusal::NotText),
            (b"! Title: only comments\n", Refusal::NotAFilterList),
            (
                b"Not found, please try again later\nReally, this is prose\n",
                Refusal::NotAFilterList,
            ),
        ] {
            assert_eq!(validate(body), Err(refusal));
        }
        assert_eq!(validate(&vec![b'a'; MAX_BYTES + 1]), Err(Refusal::TooLarge));
    }

    #[test]
    fn schedule() {
        let mut state = ListState::default();
        assert!(state.is_due(1_000_000));
        state = ListState {
            checked: 1_000_000,
            tried: 1_000_000,
            expires: DAY,
            ..state
        };
        assert!(!state.is_due(1_000_000 + DAY - 1) && state.is_due(1_000_000 + DAY));
        assert!(state.is_due(999_999), "clock set back");
        state.failures = 2;
        assert_eq!(state.next_check(), 1_000_000 + 2 * HOUR);
        state.failures = 40;
        assert_eq!(state.next_check(), 1_000_000 + DAY);
    }

    #[test]
    fn junk_is_safe() {
        let mut g = Gen::new(13);
        for _ in 0..3000 {
            validate(&g.bytes(200)).ok();
            parse_header(&g.text(&["! ", "Expires", ":", " 4", "é", "\n", "days", "#"], 12));
        }
    }
}
