//! The settings that live in the engine.

use solene_engine::{AutoplayMode, DnsMode, EngineCommand, PageScheme, Preferences};
use solene_services::adblock::system_locales;

use super::blocking;
use crate::state::{Notice, State};
use crate::theme::Motion;

const MAX_LANGUAGES: usize = 20;

/// `en, nl` as typed, or the languages of the desktop. Sites get to see them.
fn languages(typed: &str) -> Vec<String> {
    let system;
    let mut names: Vec<&str> = typed.split([',', ';', ' ']).collect();
    if typed.trim().is_empty() {
        system = system_locales();
        names = system.iter().map(String::as_str).collect();
    }
    let mut out: Vec<String> = Vec::new();
    for name in names {
        // `nl_NL.UTF-8` is `nl-NL` to a site, and `C` is no language.
        let end = name.find(['.', '@']).unwrap_or(name.len());
        let tag = name[..end].replace('_', "-");
        let mut parts = tag.split('-');
        let language = parts.next().unwrap_or_default();
        let valid = matches!(language.len(), 2 | 3)
            && language.bytes().all(|byte| byte.is_ascii_alphabetic())
            && parts.all(|part| {
                (1..=8).contains(&part.len())
                    && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
            });
        if valid && !out.contains(&tag) && out.len() < MAX_LANGUAGES {
            out.push(tag);
        }
    }
    if out.is_empty() {
        out.push("en".into());
    }
    out
}

/// `None` when the user's own server can't be one.
fn dns(choice: &str, server: &str) -> Option<(DnsMode, String)> {
    let over_https = |url: &str| Some((DnsMode::OverHttps, url.to_string()));
    match choice {
        "quad9" => over_https("https://dns.quad9.net/dns-query"),
        "cloudflare" => over_https("https://cloudflare-dns.com/dns-query"),
        "custom" => {
            let server = server.trim();
            if server.contains(char::is_whitespace) {
                return None;
            }
            if let Some(rest) = server.strip_prefix("https://") {
                return rest
                    .starts_with(|c: char| c.is_alphanumeric() || c == '[')
                    .then(|| (DnsMode::OverHttps, server.to_string()));
            }
            let name = server.strip_prefix("tls://").unwrap_or(server);
            let valid = name.starts_with(|c: char| c.is_alphanumeric() || c == '[')
                && !name.contains(['/', '?', '#', '@']);
            valid.then(|| (DnsMode::OverTls, name.to_string()))
        }
        _ => Some((DnsMode::System, String::new())),
    }
}

pub(super) fn is_dns_server(typed: &str) -> bool {
    dns("custom", typed).is_some()
}

/// The zoom of pages without one of their own.
pub(crate) fn default_zoom(s: &State) -> f64 {
    s.config.int("pages.zoom") as f64 / 100.0
}

pub(super) fn wanted(s: &State) -> Preferences {
    let text = |key: &str| s.config.text(key);
    let (dns_mode, dns_server) =
        dns(&text("privacy.dns"), &text("privacy.dns_server")).unwrap_or_default();
    Preferences {
        languages: languages(&text("pages.languages")),
        page_scheme: match s.parts.privacy.dark.get() {
            Some(true) => PageScheme::Dark,
            Some(false) => PageScheme::Light,
            // Nothing is drawn yet.
            None => PageScheme::Auto,
        },
        reduced_motion: s.motion() != Motion::Full,
        autoplay: match text("privacy.autoplay").as_str() {
            "allow" => AutoplayMode::Allow,
            "block" => AutoplayMode::BlockAll,
            _ => AutoplayMode::BlockAudio,
        },
        block_popups: text("privacy.popups") != "allow",
        global_privacy_control: s.config.on("privacy.gpc"),
        dns_mode,
        dns_server,
        autoscroll: s.config.on("pages.autoscroll"),
        // Per site it is a filter rule, see `blocking`.
        javascript: true,
        default_zoom: default_zoom(s),
        report_logins: s.config.on("passwords.save") || s.config.on("passwords.fill"),
        content_blocking: blocking::is_needed(s),
    }
}

/// Tell the engine what changed. Only the leading window does this: the others
/// read the config file at other moments and would send the old values.
pub(super) fn sync(s: &mut State) {
    let wanted = wanted(s);
    let old = s.parts.privacy.shared.borrow().preferences.clone();
    if old.as_ref() == Some(&wanted) {
        return;
    }
    let dns_failed = "Can't use your DNS server. Using this computer's.";
    if s.config.text("privacy.dns") == "custom"
        && wanted.dns_mode == DnsMode::System
        && !s.config.text("privacy.dns_server").trim().is_empty()
        && old.is_none_or(|old| old.dns_mode != DnsMode::System)
    {
        s.notify(Notice::new(dns_failed));
    }
    let encrypted = wanted.dns_mode != DnsMode::System;
    s.parts.privacy.shared.borrow_mut().preferences = Some(wanted.clone());
    s.request(
        |request_id| EngineCommand::SetPreferences {
            request_id,
            preferences: wanted,
        },
        move |s, result| {
            if result.is_err() && encrypted {
                s.notify(Notice::new(dns_failed));
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_tags_that_sites_understand() {
        assert_eq!(languages("nl, en-GB; nl"), ["nl", "en-GB"]);
        assert_eq!(languages("nl_NL.UTF-8 C POSIX"), ["nl-NL"]);
        assert_eq!(languages("<script>"), ["en"]);
    }

    #[test]
    fn own_dns_servers_are_encrypted_or_refused() {
        let own = |server| dns("custom", server);
        let https = "https://dns.example/dns-query";
        assert_eq!(own(https), Some((DnsMode::OverHttps, https.into())));
        let tls = Some((DnsMode::OverTls, "dns.example".to_string()));
        assert_eq!(own("tls://dns.example"), tls);
        assert_eq!(own(" dns.example "), tls);
        for bad in ["", "http://dns.example", "https://", "a b", "x@y"] {
            assert_eq!(own(bad), None, "{bad}");
        }
    }
}
