//! Splits absolute URLs into parts without changing them.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Parts<'a> {
    pub scheme: &'a str,
    pub userinfo: Option<&'a str>,
    /// Without port. IPv6 addresses keep their brackets.
    pub host: &'a str,
    pub port: Option<&'a str>,
    /// Path, query and fragment, starting at `/`, `?` or `#`, or empty.
    pub rest: &'a str,
}

impl Parts<'_> {
    pub fn is_web(&self) -> bool {
        self.scheme.eq_ignore_ascii_case("http") || self.scheme.eq_ignore_ascii_case("https")
    }
}

pub(crate) fn scheme(text: &str) -> Option<&str> {
    let (scheme, _) = text.split_once(':')?;
    let mut bytes = scheme.bytes();
    let valid = bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
    valid.then_some(scheme)
}

/// Splits `host:port`, leaving IPv6 brackets on the host.
pub(crate) fn split_port(authority: &str) -> (&str, Option<&str>) {
    let after_brackets = authority.rfind(']').map_or(0, |at| at + 1);
    match authority[after_brackets..].rfind(':') {
        Some(at) => {
            let at = after_brackets + at;
            (&authority[..at], Some(&authority[at + 1..]))
        }
        None => (authority, None),
    }
}

/// Parts of a `scheme://authority...` URL. Web URLs treat a backslash as a
/// slash, as engines do, so the host shown is the host that is contacted.
pub(crate) fn split(url: &str) -> Option<Parts<'_>> {
    let scheme = scheme(url)?;
    let after = url[scheme.len()..].strip_prefix("://")?;
    let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    let end = after
        .find(|c| matches!(c, '/' | '?' | '#') || (web && c == '\\'))
        .unwrap_or(after.len());
    let (authority, rest) = after.split_at(end);
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, authority),
    };
    let (host, port) = split_port(host_port);
    Some(Parts {
        scheme,
        userinfo,
        host,
        port: port.filter(|port| !port.is_empty()),
        rest,
    })
}

pub(crate) fn strip_www(host: &str) -> &str {
    match host.get(..4) {
        Some(www) if www.eq_ignore_ascii_case("www.") && host[4..].contains('.') => &host[4..],
        _ => host,
    }
}

/// Two URLs with the same key are the same page to the user: scheme, `www.`,
/// default port and a trailing slash do not count.
pub(crate) fn page_key(url: &str) -> String {
    let url = url.trim();
    let Some(parts) = split(url) else {
        return url.trim_end_matches('/').to_string();
    };
    let rest = parts.rest.trim_end_matches('#').trim_end_matches('/');
    if !parts.is_web() {
        return format!(
            "{}://{}{rest}",
            parts.scheme.to_ascii_lowercase(),
            parts.host.to_ascii_lowercase()
        );
    }
    let mut key = strip_www(parts.host).trim_end_matches('.').to_lowercase();
    if let Some(port) = parts.port.filter(|port| !matches!(*port, "80" | "443")) {
        key.push(':');
        key.push_str(port);
    }
    key.push_str(rest);
    key
}

pub(crate) fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            push_percent(&mut out, byte);
        }
    }
    out
}

pub(crate) fn push_percent(out: &mut String, byte: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out.push('%');
    out.push(HEX[usize::from(byte >> 4)] as char);
    out.push(HEX[usize::from(byte & 15)] as char);
}

pub(crate) fn percent_decode(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|b| (*b as char).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%'
            && let (Some(high), Some(low)) = (hex(at + 1), hex(at + 2))
        {
            out.push((high * 16 + low) as u8);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    out
}

/// Characters that can reorder or hide text around them.
pub(crate) fn is_deceptive(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}'
            | '\u{17b5}' | '\u{180b}'..='\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e0fff}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    #[test]
    fn splits_authority() {
        let parts = split("https://me:pw@Example.com:8443/a?b#c").unwrap();
        assert_eq!(parts.userinfo, Some("me:pw"));
        assert_eq!((parts.host, parts.port), ("Example.com", Some("8443")));
        assert_eq!(parts.rest, "/a?b#c");
        let v6 = split("http://[::1]:80/").unwrap();
        assert_eq!((v6.host, v6.port), ("[::1]", Some("80")));
        assert_eq!(split("http://[::1]").unwrap().port, None);
        assert_eq!(
            split("https://good.com\\@evil.com/").unwrap().host,
            "good.com"
        );
        assert!(split("mailto:a@b.c").is_none());
    }

    #[test]
    fn page_key_ignores_what_users_ignore() {
        let key = page_key("https://www.Example.com/a/");
        assert_eq!(key, "example.com/a");
        assert_eq!(page_key("http://example.com:80/a#"), key);
        assert_ne!(page_key("https://example.com/A"), key);
        assert_ne!(page_key("https://example.com:8080/a"), key);
        assert_eq!(page_key("solene://newtab/"), page_key("SOLENE://newtab"));
    }

    #[test]
    fn percent_round_trips_and_survives_junk() {
        let mut g = Gen::new(1);
        for _ in 0..3000 {
            let text = g.text(
                &["%", "%2", "%41", "a", "é", "//", ":", "@", "[", "]", "\\"],
                12,
            );
            assert_eq!(percent_decode(&percent_encode(&text)), text.as_bytes());
            percent_decode(&text);
            page_key(&text);
            split(&format!("http://{text}"));
        }
    }
}
