//! A URL as people should read it, without room for look-alikes.

use super::clean::is_local_host;
use super::punycode;
use super::tld::registrable_domain;
use crate::url::{self, is_deceptive};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlWarning {
    /// Plain HTTP to a public site.
    NotSecure,
    /// The name mixes alphabets or imitates another one, so it is shown in its
    /// `xn--` form.
    Lookalike,
    /// The address carries a user name, often used to fake a host.
    UserInfo,
}

/// Show `prefix` and `rest` quietly and `host` strongly.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplayUrl {
    /// Scheme when it is unusual, then subdomains: `en.`.
    pub prefix: String,
    /// The registered name, or the whole host when there is none.
    pub host: String,
    /// Port, path, query and fragment.
    pub rest: String,
    pub warning: Option<UrlWarning>,
}

impl DisplayUrl {
    pub fn text(&self) -> String {
        format!("{}{}{}", self.prefix, self.host, self.rest)
    }
}

pub fn display_url(link: &str) -> DisplayUrl {
    let link = crate::extension_url::shown(link.trim());
    let link = link.as_ref();
    let Some(parts) = url::split(link) else {
        return DisplayUrl {
            rest: readable(link),
            ..DisplayUrl::default()
        };
    };
    if !parts.is_web() {
        return DisplayUrl {
            prefix: format!("{}://", parts.scheme.to_ascii_lowercase()),
            host: readable(parts.host),
            rest: readable(parts.rest),
            warning: None,
        };
    }
    let (host, safe) = display_host(url::strip_www(parts.host));
    let start = registrable_domain(&host).map_or(0, |name| {
        host.strip_suffix('.').unwrap_or(&host).len() - name.len()
    });
    let port = parts
        .port
        .map(|port| format!(":{port}"))
        .unwrap_or_default();
    let rest = if parts.rest == "/" { "" } else { parts.rest };
    let warning = if !safe {
        Some(UrlWarning::Lookalike)
    } else if parts.userinfo.is_some() {
        Some(UrlWarning::UserInfo)
    } else if parts.scheme.eq_ignore_ascii_case("http") && !is_local_host(parts.host) {
        Some(UrlWarning::NotSecure)
    } else {
        None
    };
    DisplayUrl {
        prefix: host[..start].to_string(),
        host: host[start..].to_string(),
        rest: readable(&format!("{port}{rest}")),
        warning,
    }
}

/// Lowercase host with safe `xn--` labels in their own script, and whether all
/// of them were safe.
pub(super) fn display_host(host: &str) -> (String, bool) {
    let ascii = punycode::host_to_ascii(host).unwrap_or_else(|| host.to_ascii_lowercase());
    let tld = ascii
        .trim_end_matches('.')
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_string();
    let mut safe = true;
    let labels: Vec<String> = ascii
        .split('.')
        .map(|label| {
            let Some(encoded) = label.strip_prefix("xn--") else {
                let mut visible = String::new();
                push_visible(&mut visible, label);
                safe &= visible == label;
                return visible;
            };
            let decoded = punycode::decode(encoded)
                .filter(|text| punycode::encode(text).as_deref() == Some(encoded))
                .filter(|text| is_safe_label(text, &tld));
            decoded.unwrap_or_else(|| {
                safe = false;
                let mut visible = String::new();
                push_visible(&mut visible, label);
                visible
            })
        })
        .collect();
    (labels.join("."), safe)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Common,
    Latin,
    Greek,
    Cyrillic,
    Armenian,
    Hebrew,
    Arabic,
    /// One of the Indic blocks, by block number.
    Indic(u8),
    Thai,
    Georgian,
    Han,
    Kana,
    Bopomofo,
    Hangul,
}

fn script(c: char) -> Option<Script> {
    Some(match c {
        '0'..='9' | '-' => Script::Common,
        'a'..='z'
        | 'ß'..='ö'
        | 'ø'..='ÿ'
        | 'ā'..='ı'
        | 'ĳ'..='ķ'
        | 'ĺ'..='ň'
        | 'ŋ'..='ž'
        | 'ș'
        | 'ț'
        | 'ạ'..='ỹ' => Script::Latin,
        'ά'..='ώ' => Script::Greek,
        'а'..='џ' | 'ґ'..='ӿ' => Script::Cyrillic,
        'ա'..='և' => Script::Armenian,
        'א'..='ת' => Script::Hebrew,
        'ؠ'..='ي' | 'ٱ'..='ۓ' => Script::Arabic,
        '\u{900}'..='\u{dff}' => Script::Indic(((c as u32 - 0x900) / 0x80) as u8),
        'ก'..='\u{e4e}' => Script::Thai,
        'ა'..='ჺ' => Script::Georgian,
        '々' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' => Script::Han,
        'ぁ'..='ゖ' | 'ァ'..='ヺ' | 'ー' => Script::Kana,
        'ㄅ'..='ㄯ' => Script::Bopomofo,
        '가'..='힣' => Script::Hangul,
        _ => return None,
    })
}

/// Letters that pass for a Latin letter at a glance.
const LATIN_TWINS: &str = "асԁеһіјӏорԛѕԝхуъьвгпткмнαοιυνρωκτηγχ";

/// Strokes that pass for punctuation next to Latin text.
const STROKES: &str = "一丨丶丿乀乁ノーㄧㄱ工口ロ二ニハ八";

fn is_safe_label(label: &str, tld: &str) -> bool {
    let mut scripts: Vec<Script> = Vec::new();
    for c in label.chars() {
        match script(c) {
            Some(Script::Common) => {}
            Some(found) if scripts.contains(&found) => {}
            Some(found) => scripts.push(found),
            None => return false,
        }
    }
    let only = |allowed: &[Script]| scripts.iter().all(|s| allowed.contains(s));
    let latin = scripts.contains(&Script::Latin);
    if scripts.len() > 1 {
        use Script::{Bopomofo, Han, Hangul, Kana, Latin};
        let east_asian = only(&[Latin, Han, Kana])
            || only(&[Latin, Han, Bopomofo])
            || only(&[Latin, Han, Hangul]);
        return east_asian && !(latin && label.chars().any(|c| STROKES.contains(c)));
    }
    match scripts.first() {
        // A dotless i reads as an i outside Turkish and Azerbaijani.
        Some(Script::Latin) => matches!(tld, "tr" | "az") || !label.contains('ı'),
        Some(Script::Cyrillic | Script::Greek) => {
            let imitates = label
                .chars()
                .all(|c| script(c) == Some(Script::Common) || LATIN_TWINS.contains(c));
            tld.starts_with("xn--") || !imitates
        }
        Some(Script::Han | Script::Kana | Script::Bopomofo) => {
            !label.chars().all(|c| c == '-' || STROKES.contains(c))
        }
        _ => true,
    }
}

/// Decodes percent escapes that stand for visible letters. Everything that could
/// hide or reorder text stays escaped.
fn readable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        push_visible(&mut out, &rest[..at]);
        rest = &rest[at..];
        let mut end = 0;
        while rest.as_bytes().get(end) == Some(&b'%')
            && rest
                .as_bytes()
                .get(end + 1..end + 3)
                .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
        {
            end += 3;
        }
        let run = &rest[..end.max(1)];
        match String::from_utf8(url::percent_decode(run)) {
            Ok(decoded)
                if decoded
                    .chars()
                    .all(|c| !c.is_ascii() && c.is_alphanumeric())
                    && end > 0 =>
            {
                out.push_str(&decoded);
            }
            _ => out.push_str(run),
        }
        rest = &rest[run.len()..];
    }
    push_visible(&mut out, rest);
    out
}

fn push_visible(out: &mut String, text: &str) {
    for c in text.chars() {
        if is_deceptive(c) || (c.is_whitespace() && c != ' ') {
            for byte in c.to_string().bytes() {
                url::push_percent(out, byte);
            }
        } else {
            out.push(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    fn parts(link: &str) -> (String, String, String, Option<UrlWarning>) {
        let shown = display_url(link);
        (shown.prefix, shown.host, shown.rest, shown.warning)
    }

    #[test]
    fn splits_for_display() {
        for (link, prefix, host, rest, warning) in [
            (
                "https://en.wikipedia.org/wiki/Sun",
                "en.",
                "wikipedia.org",
                "/wiki/Sun",
                None,
            ),
            ("https://www.example.com/", "", "example.com", "", None),
            (
                "http://news.bbc.co.uk",
                "news.",
                "bbc.co.uk",
                "",
                Some(UrlWarning::NotSecure),
            ),
            ("http://localhost:3000/a", "", "localhost", ":3000/a", None),
            ("http://192.168.1.1/", "", "192.168.1.1", "", None),
            (
                "https://paypal.com@evil.com/x",
                "",
                "evil.com",
                "/x",
                Some(UrlWarning::UserInfo),
            ),
            ("https://a.example.com./", "a.", "example.com.", "", None),
            ("solene://settings", "solene://", "settings", "", None),
            ("about:blank", "", "", "about:blank", None),
            (
                "https://ja.wikipedia.org/wiki/%E6%97%A5",
                "ja.",
                "wikipedia.org",
                "/wiki/日",
                None,
            ),
            (
                "https://a.com/%2F%20%E2%80%AE",
                "",
                "a.com",
                "/%2F%20%E2%80%AE",
                None,
            ),
            ("https://a.com/\u{202e}x", "", "a.com", "/%E2%80%AEx", None),
        ] {
            let expected = (
                prefix.to_string(),
                host.to_string(),
                rest.to_string(),
                warning,
            );
            assert_eq!(parts(link), expected, "{link}");
        }
    }

    #[test]
    fn honest_names_are_readable_and_imitations_are_not() {
        let shown = |name: &str| {
            let ascii = punycode::host_to_ascii(name).unwrap();
            let display = display_url(&format!("https://{ascii}/"));
            assert!(display.warning.is_some() || display.host == name.to_lowercase());
            display.warning.is_none()
        };
        for name in [
            "münchen.de",
            "пример.рф",
            "почта.com",
            "例え.jp",
            "日本語abc.com",
            "한국.kr",
            "ελλάδα.gr",
            "ışık.tr",
        ] {
            assert!(shown(name), "{name}");
        }
        // Cyrillic for apple and paypal, mixed alphabets, a dotless i, a fake slash.
        for name in [
            "аррӏе.com",
            "раураl.com",
            "gооgle.com",
            "wıkipedia.org",
            "aノb.com",
            "ɑpple.com",
            "a\u{301}.com",
            "xn--a.com",
        ] {
            assert!(!shown(name), "{name}");
        }
    }

    #[test]
    fn output_never_contains_hidden_characters() {
        let mut g = Gen::new(7);
        for _ in 0..10_000 {
            let tail = g.text(
                &[
                    "%E2%80%AE",
                    "\u{200b}",
                    "%",
                    "%C3",
                    "/",
                    "xn--",
                    ".",
                    "a",
                    "@",
                    ":",
                    "\n",
                ],
                10,
            );
            let shown = display_url(&format!("https://{tail}")).text();
            assert!(!shown.chars().any(is_deceptive), "{tail:?}");
        }
    }
}
