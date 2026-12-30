//! What Enter does with the text in the address bar.

use super::bangs::{find_bang, search_engine};
use super::punycode::host_to_ascii;
use super::{calc, tld, units};
use crate::{extension_url, url};
use solene_core::SearchConfig;
use std::net::{Ipv4Addr, Ipv6Addr};

pub const NEW_TAB_URL: &str = "solene://newtab";

#[derive(Debug, Clone, PartialEq)]
pub enum Intent {
    Navigate(String),
    Search(String),
    Bang {
        /// The shortcut as typed, without `!`.
        name: &'static str,
        title: &'static str,
        query: String,
        url: String,
    },
    /// A sum or conversion. Enter still searches for `query`.
    Calc {
        query: String,
        answer: String,
    },
}

impl Intent {
    /// The page that Enter opens.
    pub fn url(&self, search: &SearchConfig) -> String {
        match self {
            Self::Navigate(url) | Self::Bang { url, .. } => url.clone(),
            Self::Search(query) | Self::Calc { query, .. } => {
                search_engine(&search.default).search_url(query)
            }
        }
    }
}

/// Decides without looking anything up, so the answer is the same offline.
pub fn classify(input: &str, search: &SearchConfig) -> Intent {
    let text = unwrap_pasted(input);
    if text.is_empty() {
        return Intent::Navigate(NEW_TAB_URL.to_string());
    }
    if let Some(url) = with_scheme(&text) {
        return Intent::Navigate(url);
    }
    if search.bangs
        && let Some((name, bang, query)) = find_bang(&text)
    {
        return Intent::Bang {
            name,
            title: bang.title,
            query: query.to_string(),
            url: bang.url(query),
        };
    }
    let answer = calc::evaluate(&text)
        .map(|value| calc::format_number(value, 12))
        .or_else(|| units::convert(&text).map(|conversion| conversion.text()));
    if let Some(answer) = answer {
        return Intent::Calc {
            query: text,
            answer,
        };
    }
    match without_scheme(&text) {
        Some(url) => Intent::Navigate(url),
        None => Intent::Search(text),
    }
}

/// Tidies pasted text: angle brackets, line breaks inside a long address, and
/// only the first of several addresses.
fn unwrap_pasted(input: &str) -> String {
    let trimmed = input
        .trim()
        .trim_matches(['\u{feff}', '\u{200b}', '\u{2060}']);
    let trimmed = trimmed
        .strip_prefix('<')
        .and_then(|t| t.strip_suffix('>'))
        .filter(|t| t.contains("://"))
        .unwrap_or(trimmed);
    if !trimmed.contains(['\n', '\r', '\t']) {
        return trimmed.to_string();
    }
    let mut pieces = trimmed
        .split(['\n', '\r', '\t'])
        .map(str::trim)
        .filter(|piece| !piece.is_empty());
    let first = pieces.next().unwrap_or_default();
    let rest: Vec<&str> = pieces.collect();
    let is_address = !first.contains(' ')
        && (url::split(first).is_some_and(|p| !p.host.is_empty())
            || without_scheme(first).is_some());
    if !is_address {
        return std::iter::once(first)
            .chain(rest)
            .collect::<Vec<_>>()
            .join(" ");
    }
    // Gluing on to a bare host would change where the address leads.
    let has_path = first
        .split_once("://")
        .map_or(first, |(_, r)| r)
        .contains('/');
    let mut out = first.to_string();
    if has_path {
        for piece in rest {
            if piece.contains(' ') || piece.contains("://") {
                break;
            }
            out.push_str(piece);
        }
    }
    out
}

fn with_scheme(text: &str) -> Option<String> {
    if let Some(path) = local_path(text) {
        return Some(format!("file://{}", escape(path)));
    }
    let scheme = url::scheme(text)?.to_ascii_lowercase();
    let after = &text[scheme.len() + 1..];
    match scheme.as_str() {
        "http" | "https" => {
            // `https:/example.com` and `https:example.com` are typing slips.
            let address = after.trim_start_matches(['/', '\\']);
            web_address(&scheme, address)
        }
        "file" => (after.starts_with('/')).then(|| {
            let path = after.trim_start_matches('/');
            format!("file:///{}", escape(path))
        }),
        // Pasting a script into the address bar is an attack, not a visit.
        "javascript" | "vbscript" => None,
        "about" | "data" | "blob" | "view-source" | "mailto" | "tel" | "magnet" => {
            let one_word = !after.contains(char::is_whitespace) || scheme == "data";
            (!after.is_empty() && one_word).then(|| format!("{scheme}:{after}"))
        }
        _ => {
            let rest = after.strip_prefix("//")?;
            (!rest.is_empty() && !rest.contains(char::is_whitespace))
                .then(|| extension_url::inner(&format!("{scheme}://{rest}")).into_owned())
        }
    }
}

/// An absolute path below a usual Linux top-level folder.
fn local_path(text: &str) -> Option<&str> {
    const ROOTS: &[&str] = &[
        "boot", "etc", "home", "media", "mnt", "nix", "opt", "root", "run", "srv", "tmp", "usr",
        "var",
    ];
    let (root, rest) = text.strip_prefix('/')?.split_once('/')?;
    (ROOTS.contains(&root) && !rest.is_empty()).then_some(text)
}

/// An address with an explicit web scheme: any well-formed host will do.
fn web_address(scheme: &str, address: &str) -> Option<String> {
    let end = address.find(['/', '?', '#', '\\']).unwrap_or(address.len());
    let (authority, rest) = address.split_at(end);
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, authority),
    };
    let (host, port) = url::split_port(host_port);
    if port.is_some_and(|port| !port.is_empty() && parse_port(port).is_none())
        || userinfo.is_some_and(|user| user.contains(char::is_whitespace))
    {
        return None;
    }
    let host = if host.starts_with('[') {
        ipv6(host)?
    } else {
        ascii_host(host)?
    };
    let user = userinfo.map(|user| format!("{user}@")).unwrap_or_default();
    let port = port
        .filter(|port| !port.is_empty())
        .map(|port| format!(":{port}"))
        .unwrap_or_default();
    Some(format!("{scheme}://{user}{host}{port}{}", escape(rest)))
}

/// Text without a scheme that is still clearly an address.
fn without_scheme(text: &str) -> Option<String> {
    if text.contains(char::is_whitespace) {
        return None;
    }
    if let Ok(address) = text.parse::<Ipv6Addr>() {
        return Some(format!("http://[{address}]"));
    }
    let end = text.find(['/', '?', '#']).unwrap_or(text.len());
    let (authority, rest) = text.split_at(end);
    let (user, host_port) = match authority.rsplit_once('@') {
        // Without a password it is a mail address.
        Some((user, _)) if !user.contains(':') => return None,
        Some((user, host)) => (format!("{user}@"), host),
        None => (String::new(), authority),
    };
    let (host, port) = url::split_port(host_port);
    let port_number = match port {
        Some(port) => Some(parse_port(port)?),
        None => None,
    };
    let (scheme, host) = if host.starts_with('[') {
        ("http", ipv6(host)?)
    } else if ipv4(host).is_some() {
        ("http", host.to_string())
    } else {
        let host = ascii_host(host)?;
        let name = host.trim_end_matches('.');
        let last = name.rsplit('.').next().unwrap_or_default();
        if last.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let dotted = name.contains('.');
        if dotted && tld::is_tld(last) {
            ("https", host)
        } else if name == "localhost" || (dotted && tld::is_private_tld(last)) {
            ("http", host)
        } else {
            // `intranet/` and `nas:8080` are explicit; `and/or` and `note:12`
            // are not.
            let explicit_port = port_number.is_some_and(|port| port >= 1024 || !rest.is_empty());
            if host.ends_with('.') || !(rest == "/" || explicit_port) {
                return None;
            }
            ("http", host)
        }
    };
    let port = port.map(|port| format!(":{port}")).unwrap_or_default();
    Some(format!("{scheme}://{user}{host}{port}{}", escape(rest)))
}

fn parse_port(port: &str) -> Option<u16> {
    if !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    port.parse().ok().filter(|port| *port > 0)
}

pub(super) fn ipv4(host: &str) -> Option<Ipv4Addr> {
    host.parse().ok()
}

fn ipv6(host: &str) -> Option<String> {
    let inner = host.strip_prefix('[')?.strip_suffix(']')?;
    inner.parse::<Ipv6Addr>().ok().map(|ip| format!("[{ip}]"))
}

fn ascii_host(host: &str) -> Option<String> {
    let valid_label = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || c == '-'
                    || c == '_'
                    || (!c.is_ascii() && c.is_alphanumeric())
                    || is_mark(c)
            })
    };
    let bare = host.strip_suffix('.').unwrap_or(host);
    if !bare.split('.').all(valid_label) {
        return None;
    }
    let ascii = host_to_ascii(host)?;
    let fits = ascii.len() <= 254 && ascii.split('.').all(|label| label.len() <= 63);
    fits.then_some(ascii)
}

/// Combining marks that belong to words in Indic, Thai, Arabic and similar
/// scripts, plus the joiners between them.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}'
        | '\u{900}'..='\u{dff}' | '\u{e31}'..='\u{e4e}' | '\u{30fb}' | '\u{b7}')
}

/// Spaces and control characters cannot appear in a URL.
fn escape(rest: &str) -> String {
    let mut out = String::with_capacity(rest.len());
    for c in rest.chars() {
        if c == ' ' || c.is_control() {
            for byte in c.to_string().bytes() {
                url::push_percent(&mut out, byte);
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    fn go(input: &str) -> Option<String> {
        match classify(input, &SearchConfig::default()) {
            Intent::Navigate(url) => Some(url),
            _ => None,
        }
    }

    #[test]
    fn addresses_navigate() {
        for (input, expected) in [
            ("", "solene://newtab"),
            ("example.com", "https://example.com"),
            (" Example.COM ", "https://example.com"),
            ("www.example.com/a?b=c#d", "https://www.example.com/a?b=c#d"),
            ("example.com:8443/x", "https://example.com:8443/x"),
            ("example.com?q=a", "https://example.com?q=a"),
            ("docs.rs", "https://docs.rs"),
            ("bbc.co.uk", "https://bbc.co.uk"),
            ("localhost", "http://localhost"),
            ("localhost:3000", "http://localhost:3000"),
            ("localhost:3000/api", "http://localhost:3000/api"),
            ("127.0.0.1:8080", "http://127.0.0.1:8080"),
            ("192.168.1.1", "http://192.168.1.1"),
            ("::1", "http://[::1]"),
            ("[::1]:3000/x", "http://[::1]:3000/x"),
            ("2001:db8::1", "http://[2001:db8::1]"),
            ("printer.local", "http://printer.local"),
            ("intranet/", "http://intranet/"),
            ("nas:8080", "http://nas:8080"),
            ("nas:80/files", "http://nas:80/files"),
            ("solene://settings", "solene://settings"),
            ("about:blank", "about:blank"),
            ("file:///etc/hosts", "file:///etc/hosts"),
            ("/home/me/My page.html", "file:///home/me/My%20page.html"),
            ("https://example.com/a b", "https://example.com/a%20b"),
            ("https:/example.com", "https://example.com"),
            ("HTTPS://Example.com/Path", "https://example.com/Path"),
            ("http://intranet", "http://intranet"),
            ("https://me@example.com/", "https://me@example.com/"),
            ("<https://example.com/x>", "https://example.com/x"),
            ("bücher.de", "https://xn--bcher-kva.de"),
            ("пример.рф", "https://xn--e1afmkfd.xn--p1ai"),
            (
                "view-source:https://example.com",
                "view-source:https://example.com",
            ),
            (
                "https://example.com/long/\n  path/to",
                "https://example.com/long/path/to",
            ),
            ("https://a.com/x\nhttps://b.com/y", "https://a.com/x"),
            ("https://example.com\nThanks", "https://example.com"),
        ] {
            assert_eq!(go(input).as_deref(), Some(expected), "{input}");
        }
    }

    #[test]
    fn words_search() {
        for input in [
            "rust",
            "rust browser",
            "node.js",
            "vue.js/guide",
            "package.json",
            "index.html",
            "e.g.",
            "etc.",
            "and/or",
            "tcp/ip",
            "3.14",
            "v1.2.3",
            "1.2.3.4.5",
            "10:30",
            "note:12",
            "me@example.com",
            "hello world.com",
            "what is example.com?",
            "C++",
            "c#",
            "a..com",
            ".com",
            "-x.com",
            "about: the author",
            "javascript:alert(1)",
            "https://",
            "http://a b.com/",
            "example.com:99999",
            "site:example.com rust",
            "word",
            "!zzz keep",
            "256.1.1.1",
            "https://exa mple.com",
            "?",
            "/r/rust",
        ] {
            let intent = classify(input, &SearchConfig::default());
            assert_eq!(intent, Intent::Search(input.to_string()), "{input}");
        }
    }

    #[test]
    fn bangs_and_sums() {
        let mut config = SearchConfig::default();
        let intent = classify("!w Rust", &config);
        assert!(matches!(&intent, Intent::Bang { name: "w", query, .. } if query == "Rust"));
        assert_eq!(
            intent.url(&config),
            "https://en.wikipedia.org/w/index.php?search=Rust"
        );
        let sum = classify("2 + 2", &config);
        assert_eq!(
            sum,
            Intent::Calc {
                query: "2 + 2".into(),
                answer: "4".into()
            }
        );
        assert_eq!(sum.url(&config), "https://duckduckgo.com/?q=2%20%2B%202");
        assert!(
            matches!(classify("10 km in miles", &config), Intent::Calc { answer, .. } if answer == "6.21371 mi")
        );
        config.bangs = false;
        assert_eq!(
            classify("!w Rust", &config),
            Intent::Search("!w Rust".into())
        );
    }

    #[test]
    fn navigation_is_always_a_clean_absolute_url() {
        let config = SearchConfig::default();
        let mut g = Gen::new(5);
        let parts = [
            "http",
            "https",
            "://",
            ":",
            "/",
            "//",
            "example",
            ".com",
            ".",
            "@",
            "[",
            "]",
            "::1",
            "127.0.0.1",
            "\n",
            " ",
            "?",
            "#",
            "é",
            "xn--",
            "-",
            "!w ",
            "\\",
            "%",
            "localhost",
            "3000",
            "javascript:",
            "\u{202e}",
        ];
        for _ in 0..30_000 {
            let input = g.text(&parts, 9);
            if let Intent::Navigate(target) = classify(&input, &config) {
                assert!(url::scheme(&target).is_some(), "{input:?} -> {target:?}");
                assert!(
                    !target.contains(['\n', '\r', '\t', ' ']),
                    "{input:?} -> {target:?}"
                );
                assert!(!target.starts_with("javascript"), "{input:?} -> {target:?}");
            }
        }
    }
}
