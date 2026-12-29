//! How a site is named to the user, and what counts as the same site. A page
//! picks its own address, so everything it can hide in one is taken out.

use solene_services::omnibox::registrable_domain;

use crate::state::{host_of_url, is_new_tab_url};

const MAX_SITE_CHARS: usize = 44;

pub(crate) fn clean_site(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|&ch| is_visible(ch)).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return "Unknown site".to_string();
    }
    let has_punycode = trimmed
        .split('.')
        .any(|label| label.to_ascii_lowercase().starts_with("xn--"));
    let chars: Vec<char> = trimmed.chars().collect();
    let shortened = if chars.len() > MAX_SITE_CHARS {
        // The end says whose site it is.
        let tail: String = chars[chars.len() - (MAX_SITE_CHARS - 1)..].iter().collect();
        format!("…{tail}")
    } else {
        trimmed.to_string()
    };
    if !trimmed.is_ascii() {
        format!("{shortened} [non-ASCII]")
    } else if has_punycode {
        format!("{shortened} [IDN]")
    } else {
        shortened
    }
}

/// Not a control and not one of the marks that turn text around.
fn is_visible(ch: char) -> bool {
    !ch.is_control()
        && !matches!(
            ch,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Words of a page for a place outside it: no controls, not too long.
pub(super) fn clean_text(text: &str, max: usize) -> String {
    let mut clean: String = text
        .chars()
        .filter(|&ch| ch == '\n' || is_visible(ch))
        .take(max)
        .collect();
    if text.chars().nth(max).is_some() {
        clean.push('…');
    }
    clean
}

pub(crate) fn site_name(url: &str) -> String {
    let host = host_of_url(url);
    // An `about:` page has no site, and its name comes from the page.
    if !host.is_empty() && url.contains("://") {
        return clean_site(&host);
    }
    if is_new_tab_url(url) {
        "New Tab".to_string()
    } else if url.starts_with("solene://") {
        "Solene".to_string()
    } else if url.starts_with("file:") {
        "Local file".to_string()
    } else {
        "Unknown site".to_string()
    }
}

/// Who asks for a permission, or the page when the engine doesn't say.
pub(crate) fn origin_name(origin: &str, is_file: bool, page: &str) -> String {
    let origin = origin.trim();
    if is_file || origin.eq_ignore_ascii_case("file") {
        return "Local file".to_string();
    }
    if origin.is_empty() || origin.eq_ignore_ascii_case("null") {
        return site_name(page);
    }
    let host = host_of_url(origin);
    clean_site(if host.is_empty() { origin } else { &host })
}

/// The server that wants a password.
pub(crate) fn server_name(url: &str, page: &str) -> String {
    let host = host_of_url(url);
    if !host.is_empty() {
        return clean_site(&host);
    }
    let rest = url.trim();
    let rest = rest.split_once("://").map_or(rest, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if authority.is_empty() {
        site_name(page)
    } else {
        clean_site(authority)
    }
}

/// Two pages with the same key are one site: scheme, host and port.
pub(crate) fn origin_key(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        let scheme = scheme.to_ascii_lowercase();
        if matches!(scheme.as_str(), "http" | "https") && !authority.is_empty() {
            return format!("{scheme}://{}", authority.to_ascii_lowercase());
        }
    }
    let host = host_of_url(url);
    if host.is_empty() {
        format!("opaque:{}", url.trim().to_ascii_lowercase())
    } else {
        host.to_ascii_lowercase()
    }
}

pub(super) fn is_web(url: &str) -> bool {
    url.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    })
}

/// What the engine clears data for: `bbc.co.uk` of `news.bbc.co.uk`, or the
/// host when nobody registered it.
pub(crate) fn domain(url: &str) -> Option<String> {
    if !is_web(url) {
        return None;
    }
    let host = host_of_url(url).to_ascii_lowercase();
    let host = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name.to_string(),
        _ => host,
    };
    if host.is_empty() {
        return None;
    }
    Some(registrable_domain(&host).unwrap_or(&host).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_its_end_loses_hidden_marks_and_shows_foreign_letters() {
        let long = "accounts.google.com.verify.session.aaaaaaaaaaaaaaaaaaaa.evil.example";
        let formatted = clean_site(long);
        assert!(formatted.starts_with('…'));
        assert!(formatted.ends_with(".evil.example"));

        let cleaned = clean_site("bank\u{202E}moc.live\u{202C}.example");
        assert!(!cleaned.contains('\u{202E}'));
        assert!(!cleaned.contains('\u{202C}'));

        assert!(clean_site("xn--pple-43d.com").contains("[IDN]"));
        assert!(clean_site("p\u{0430}ypal.com").contains("[non-ASCII]"));
    }

    #[test]
    fn text_of_a_page_is_cut_and_cleaned() {
        assert_eq!(clean_text("a\u{202E}b\u{7}c\nd", 10), "abc\nd");
        assert_eq!(clean_text("abcdef", 3), "abc…");
    }

    #[test]
    fn a_domain_is_what_somebody_registered() {
        let of = |url| domain(url).unwrap();
        assert_eq!(of("https://news.bbc.co.uk/a"), "bbc.co.uk");
        assert_eq!(of("http://localhost:8080/"), "localhost");
        assert_eq!(of("http://127.0.0.1:80/"), "127.0.0.1");
        assert_eq!(domain("about:blank"), None);
    }

    #[test]
    fn a_file_or_an_empty_origin_never_looks_like_a_site() {
        assert_eq!(origin_name("https://a.example", true, ""), "Local file");
        assert_eq!(
            origin_name("null", false, "https://b.example/"),
            "b.example"
        );
        assert_eq!(origin_name("https://a.example", false, ""), "a.example");
        assert_eq!(server_name("https://u@c.example/x", ""), "c.example");
    }
}
