//! The few URL operations the store needs. The engine hands over URLs that
//! are already parsed and normalized, so these only split text.

/// Split into scheme, authority and the rest (path, query, fragment).
fn split(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    if scheme.is_empty() || !scheme.chars().all(valid) {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some((scheme, &rest[..end], &rest[end..]))
}

fn without_login(authority: &str) -> &str {
    authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host)
}

/// Host of a web URL, with the port when it has one: two servers on one
/// machine are two sites.
pub fn host_of(url: &str) -> Option<&str> {
    let (scheme, authority, _) = split(url)?;
    let host = without_login(authority);
    let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    (web && !host.is_empty()).then_some(host)
}

/// `scheme://host[:port]` in lower case.
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, authority, _) = split(url.trim())?;
    Some(format!("{scheme}://{}", without_login(authority)).to_lowercase())
}

/// Lower-case host without `www.`, the key under which a site is grouped.
pub(crate) fn site_key(host: &str) -> String {
    let host = host.trim().to_lowercase();
    match host.strip_prefix("www.") {
        Some(rest) if !rest.is_empty() => rest.to_owned(),
        _ => host,
    }
}

/// Everything after the host.
pub(crate) fn rest_of(url: &str) -> &str {
    split(url).map_or("", |(_, _, rest)| rest)
}

/// Path without query and fragment.
pub(crate) fn path_of(url: &str) -> &str {
    let rest = rest_of(url);
    &rest[..rest.find(['?', '#']).unwrap_or(rest.len())]
}

/// The URL as it may be stored in history: a page the user can go back to,
/// without a password. `None` for internal and inline pages.
pub(crate) fn storable(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, authority, rest) = split(url)?;
    let known = ["http", "https", "file", "ftp"]
        .iter()
        .any(|name| scheme.eq_ignore_ascii_case(name));
    (known && url.len() <= 8192).then(|| format!("{scheme}://{}{rest}", without_login(authority)))
}

/// At most `max` bytes of `text`, cut at a character.
pub(crate) fn clip(text: &str, max: usize) -> &str {
    &text[..text.floor_char_boundary(max)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_hosts_origins_and_paths() {
        assert_eq!(host_of("https://a.b:80/x@y"), Some("a.b:80"));
        assert_eq!(host_of("http://u:p@[::1]:8?q"), Some("[::1]:8"));
        assert_eq!(host_of("file:///etc"), None);
        assert_eq!(host_of("about:blank"), None);
        assert_eq!(
            origin_of("HTTPS://u@Ex.org:1/P").unwrap(),
            "https://ex.org:1"
        );
        assert_eq!(path_of("https://a/b/c?d#e"), "/b/c");
        assert_eq!(site_key("WWW.Example.com"), "example.com");
    }

    #[test]
    fn history_never_stores_passwords_or_inline_pages() {
        assert_eq!(
            storable("https://me:pw@a.b/c").as_deref(),
            Some("https://a.b/c")
        );
        for url in [
            "about:blank",
            "data:text/html,x",
            "solene://newtab",
            "javascript://x",
        ] {
            assert_eq!(storable(url), None, "{url}");
        }
    }
}
