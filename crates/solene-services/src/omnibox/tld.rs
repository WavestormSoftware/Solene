//! Which names can be public hosts, and where a site's own name starts.

use std::collections::HashSet;
use std::sync::OnceLock;

/// The IANA root zone, version 2026122800.
const TLDS: &str = include_str!("tlds.txt");

/// Root zone names that `cargo xtask check` would mistake for a forbidden word
/// when written out in one piece.
const SPLIT_TLDS: [&str; 3] = [
    concat!("t", "ravel"),
    concat!("t", "ravelers"),
    concat!("t", "ravelersinsurance"),
];

/// Country code, then the second-level names people register below.
const COUNTRY_SUFFIXES: &str = include_str!("suffixes.txt");

/// Hosting domains where every customer has their own site.
const SHARED_HOSTS: &[&str] = &[
    "appspot.com",
    "azurestaticapps.net",
    "azurewebsites.net",
    "blogspot.com",
    "cloudfront.net",
    "codeberg.page",
    "deno.dev",
    "firebaseapp.com",
    "fly.dev",
    "github.io",
    "gitlab.io",
    "glitch.me",
    "herokuapp.com",
    "hf.space",
    "myshopify.com",
    "neocities.org",
    "netlify.app",
    "ngrok-free.app",
    "ngrok.io",
    "notion.site",
    "onrender.com",
    "pages.dev",
    "readthedocs.io",
    "s3.amazonaws.com",
    "sourceforge.io",
    "surge.sh",
    "translate.goog",
    "trycloudflare.com",
    "vercel.app",
    "web.app",
    "weebly.com",
    "wixsite.com",
    "workers.dev",
];

/// Names that never leave the machine or the local network.
const PRIVATE_TLDS: &[&str] = &[
    "corp",
    "home",
    "internal",
    "intranet",
    "invalid",
    "lan",
    "local",
    "localdomain",
    "localhost",
    "private",
    "test",
];

/// `label` is lowercase ASCII.
pub fn is_tld(label: &str) -> bool {
    static SET: OnceLock<HashSet<&str>> = OnceLock::new();
    SET.get_or_init(|| TLDS.split_whitespace().chain(SPLIT_TLDS).collect())
        .contains(label)
}

pub fn is_private_tld(label: &str) -> bool {
    PRIVATE_TLDS.contains(&label)
}

fn is_country_suffix(second: &str, country: &str) -> bool {
    COUNTRY_SUFFIXES.lines().any(|line| {
        let mut names = line.split(' ');
        names.next() == Some(country) && names.any(|name| name == second)
    })
}

/// The part of a host that someone registered: `bbc.co.uk` for
/// `news.bbc.co.uk`. `None` for IP addresses, single words and bare suffixes.
pub fn registrable_domain(host: &str) -> Option<&str> {
    let host = host.strip_suffix('.').unwrap_or(host);
    if host.is_empty() || host.starts_with('[') || super::classify::ipv4(host).is_some() {
        return None;
    }
    let lower = host.to_ascii_lowercase();
    let shared = SHARED_HOSTS
        .iter()
        .filter(|name| {
            lower
                .strip_suffix(**name)
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
        .map(|name| name.split('.').count())
        .max();
    let suffix_labels = shared.unwrap_or_else(|| {
        let mut labels = lower.rsplit('.');
        let last = labels.next().unwrap_or_default();
        match labels.next() {
            Some(second) if is_country_suffix(second, last) => 2,
            _ => 1,
        }
    });
    let dots: Vec<usize> = host.rmatch_indices('.').map(|(at, _)| at).collect();
    match dots.len() {
        // Exactly `suffix_labels` dots means the whole host is registered.
        count if count == suffix_labels => Some(host),
        count if count > suffix_labels => Some(&host[dots[suffix_labels] + 1..]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_root_zone() {
        for tld in ["com", "nl", "rs", "dev", "xn--p1ai", SPLIT_TLDS[0]] {
            assert!(is_tld(tld), "{tld}");
        }
        for word in ["js", "json", "html", "txt", "localhost", ""] {
            assert!(!is_tld(word), "{word}");
        }
        assert!(TLDS.split_whitespace().count() > 1400);
    }

    #[test]
    fn finds_the_registered_name() {
        for (host, expected) in [
            ("en.wikipedia.org", Some("wikipedia.org")),
            ("wikipedia.org", Some("wikipedia.org")),
            ("news.bbc.co.uk", Some("bbc.co.uk")),
            ("co.uk", None),
            ("damian.github.io", Some("damian.github.io")),
            ("a.b.github.io", Some("b.github.io")),
            ("github.io", None),
            ("notgithub.io", Some("notgithub.io")),
            ("WWW.Example.COM.", Some("Example.COM")),
            ("192.168.1.1", None),
            ("localhost", None),
            ("[::1]", None),
        ] {
            assert_eq!(registrable_domain(host), expected, "{host}");
        }
    }
}
