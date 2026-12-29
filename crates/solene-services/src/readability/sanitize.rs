//! An allowlist for HTML from a page. Always returns balanced markup.

use crate::url::{self, is_deceptive};

const ALLOWED: &[&str] = &[
    "a",
    "abbr",
    "blockquote",
    "br",
    "cite",
    "code",
    "dd",
    "del",
    "dfn",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "img",
    "ins",
    "kbd",
    "li",
    "mark",
    "ol",
    "p",
    "pre",
    "q",
    "rp",
    "rt",
    "ruby",
    "samp",
    "strong",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "th",
    "thead",
    "tr",
    "ul",
    "var",
];
const EMPTY: &[&str] = &["br", "hr", "img"];
/// Removed together with everything inside.
const REMOVED: &[&str] = &[
    "iframe",
    "math",
    "noembed",
    "noframes",
    "noscript",
    "object",
    "plaintext",
    "script",
    "select",
    "style",
    "svg",
    "template",
    "textarea",
    "title",
    "xmp",
];
const MAX_DEPTH: usize = 60;

pub(super) fn plain_text(text: &str, limit: usize) -> String {
    let visible: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !is_deceptive(*c))
        .collect();
    let words: Vec<&str> = visible.split_whitespace().collect();
    words.join(" ").chars().take(limit).collect()
}

/// The address when it is an absolute web address without odd characters.
pub(super) fn web_url(address: &str) -> Option<String> {
    let address = address.trim();
    let parts = url::split(address)?;
    let clean = !address.contains(|c: char| c.is_control() || c.is_whitespace());
    (parts.is_web() && !parts.host.is_empty() && clean).then(|| address.to_string())
}

pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Decodes the references that matter for checking an address. Anything else
/// stays literal and is escaped again on output.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end + 1))
        });
        let (c, length) = decoded.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[length..];
    }
    out.push_str(rest);
    out
}

struct Tag<'a> {
    name: String,
    closing: bool,
    attributes: Vec<(String, &'a str)>,
    /// Text behind the tag.
    rest: &'a str,
}

/// Reads a tag at the start of `text`, which begins with `<`.
fn read_tag(text: &str) -> Option<Tag<'_>> {
    let inner = &text[1..];
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(inner) => (true, inner),
        None => (false, inner),
    };
    if !inner.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let ends_name = |c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>');
    let end = inner.find(ends_name)?;
    let name = inner[..end].to_ascii_lowercase();
    let mut attributes = Vec::new();
    let mut rest = &inner[end..];
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if let Some(rest) = rest.strip_prefix('>') {
            return Some(Tag {
                name,
                closing,
                attributes,
                rest,
            });
        }
        // The first character always belongs to the name, even a stray `=`.
        let first = rest.chars().next()?.len_utf8();
        let end = first + rest[first..].find(|c: char| ends_name(c) || c == '=')?;
        let key = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start_matches(|c: char| c.is_ascii_whitespace());
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            if let Some(quote) = quote {
                let end = after[1..].find(quote)?;
                value = &after[1..=end];
                rest = &after[end + 2..];
            } else {
                let end = after.find(|c: char| c.is_ascii_whitespace() || c == '>')?;
                value = &after[..end];
                rest = &after[end..];
            }
        }
        attributes.push((key, value));
    }
}

fn write_open_tag(out: &mut String, tag: &Tag) -> bool {
    let get = |name: &str| {
        let value = tag.attributes.iter().find(|(key, _)| key == name)?;
        Some(decode_entities(value.1))
    };
    let mut attributes = String::new();
    let mut add = |name: &str, value: &str| {
        attributes.push_str(&format!(" {name}=\"{}\"", escape(value)));
    };
    match tag.name.as_str() {
        "a" => {
            let href = get("href").unwrap_or_default();
            let mail = href
                .get(..7)
                .is_some_and(|s| s.eq_ignore_ascii_case("mailto:"));
            let mail = mail && !href.contains(|c: char| c.is_control() || c.is_whitespace());
            if let Some(href) = web_url(&href).or_else(|| mail.then(|| href.clone())) {
                add("href", &href);
                add("rel", "noreferrer noopener");
            }
        }
        "img" => {
            let src = get("src").unwrap_or_default();
            let inline = ["png", "jpeg", "gif", "webp", "avif"]
                .iter()
                .any(|kind| src.starts_with(&format!("data:image/{kind};base64,")));
            let Some(src) = web_url(&src).or_else(|| inline.then(|| src.clone())) else {
                return false;
            };
            add("src", &src);
            add("alt", &plain_text(&get("alt").unwrap_or_default(), 500));
            add("loading", "lazy");
        }
        "ol" | "td" | "th" => {
            let names: &[&str] = if tag.name == "ol" {
                &["start"]
            } else {
                &["colspan", "rowspan"]
            };
            for name in names {
                if let Some(value) = get(name)
                    .and_then(|v| v.parse::<u16>().ok())
                    .filter(|v| *v < 1000)
                {
                    add(name, &value.to_string());
                }
            }
        }
        _ => {}
    }
    out.push('<');
    out.push_str(&tag.name);
    out.push_str(&attributes);
    out.push('>');
    true
}

/// Text keeps its character references, everything else is escaped.
fn write_text(out: &mut String, text: &str) {
    for (index, piece) in text.split('&').enumerate() {
        if index > 0 {
            let is_reference = piece.find(';').is_some_and(|end| {
                (2..=32).contains(&end)
                    && piece[..end]
                        .bytes()
                        .enumerate()
                        .all(|(i, b)| b.is_ascii_alphanumeric() || (i == 0 && b == b'#'))
            });
            out.push_str(if is_reference { "&" } else { "&amp;" });
        }
        for c in piece.chars() {
            match c {
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '\0' => {}
                c => out.push(c),
            }
        }
    }
}

pub(super) fn sanitize_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut open: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        write_text(&mut out, &rest[..at]);
        rest = &rest[at..];
        if rest.starts_with("<!") || rest.starts_with("<?") {
            let end = if rest.starts_with("<!--") {
                rest.find("-->").map(|end| end + 3)
            } else {
                rest.find('>').map(|end| end + 1)
            };
            rest = end.map_or("", |end| &rest[end..]);
            continue;
        }
        let Some(tag) = read_tag(rest) else {
            // A tag that never ends swallows the rest in every browser.
            if rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') {
                rest = "";
                break;
            }
            out.push_str("&lt;");
            rest = &rest[1..];
            continue;
        };
        rest = tag.rest;
        let name = tag.name.as_str();
        if REMOVED.contains(&name) {
            if !tag.closing {
                rest = skip_element(rest, name);
            }
        } else if !ALLOWED.contains(&name) {
            // The tag goes, its text stays.
        } else if tag.closing {
            if let Some(position) = open.iter().rposition(|known| known == name) {
                for name in open.drain(position..).rev() {
                    out.push_str(&format!("</{name}>"));
                }
            }
        } else if EMPTY.contains(&name) {
            write_open_tag(&mut out, &tag);
        } else if open.len() < MAX_DEPTH && write_open_tag(&mut out, &tag) {
            open.push(tag.name);
        }
    }
    write_text(&mut out, rest);
    for name in open.iter().rev() {
        out.push_str(&format!("</{name}>"));
    }
    out
}

/// The text behind `</name`, or nothing when it never closes.
fn skip_element<'a>(text: &'a str, name: &str) -> &'a str {
    for (at, _) in text.match_indices("</") {
        let after = &text[at + 2..];
        if after
            .get(..name.len())
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            return after.find('>').map_or("", |end| &after[end + 1..]);
        }
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    #[test]
    fn keeps_simple_markup() {
        for html in [
            "<p>Hello <strong>bold</strong> &amp; <em>it</em></p>",
            "<ol start=\"3\"><li>x</li></ol>",
            "<table><tr><td colspan=\"2\">x</td></tr></table>",
            "a &lt; b &eacute; &#233;",
        ] {
            assert_eq!(sanitize_html(html), html);
        }
        assert_eq!(
            sanitize_html("<a href='https://a.com/?x=1&amp;y=2' class=q>l</a>"),
            "<a href=\"https://a.com/?x=1&amp;y=2\" rel=\"noreferrer noopener\">l</a>"
        );
    }

    #[test]
    fn removes_everything_active() {
        for (html, expected) in [
            ("<script>alert(1)</script>x", "x"),
            ("<SCRIPT/x>1</script >x", "x"),
            ("<script>never closed", ""),
            ("<svg><p>in</p></svg>x", "x"),
            ("<p onclick=\"x\" style=a>t</p>", "<p>t</p>"),
            ("<a href=\"javascript:x\">l</a>", "<a>l</a>"),
            ("<a href=\"java&#115;cript:x\">l</a>", "<a>l</a>"),
            ("<a href=\" \tjavascript:x\">l</a>", "<a>l</a>"),
            ("<img src=x onerror=y>", ""),
            ("<img src=\"data:image/svg+xml;base64,AA\">", ""),
            (
                "<img src=https://a.com/i.png alt='\"><script>'>",
                "<img src=\"https://a.com/i.png\" alt=\"&quot;&gt;&lt;script&gt;\" loading=\"lazy\">",
            ),
            ("<div><p>open", "<p>open</p>"),
            ("</p>x</div>", "x"),
            ("<em><strong>x</em>y", "<em><strong>x</strong></em>y"),
            ("a < b & c", "a &lt; b &amp; c"),
            ("<!-- <p> -->x<!DOCTYPE y>z", "xz"),
            ("x<p title=\"unfinished", "x"),
        ] {
            assert_eq!(sanitize_html(html), expected, "{html}");
        }
    }

    #[test]
    fn output_is_always_stable_and_tame() {
        let parts = [
            "<",
            ">",
            "</",
            "p",
            "script",
            "<a href=",
            "\"",
            "'",
            "javascript:",
            "https://a",
            "img src=",
            "<!--",
            "-->",
            " ",
            "=",
            "&",
            "&#x6a;",
            ";",
            "/",
            "é",
            "on",
            "<svg>",
            "<li>",
            "<em>",
            "</em>",
        ];
        let mut g = Gen::new(20);
        for _ in 0..30_000 {
            let html = g.text(&parts, 14);
            let clean = sanitize_html(&html);
            assert_eq!(sanitize_html(&clean), clean, "{html:?}");
            let lower = clean.to_ascii_lowercase();
            assert!(
                !lower.contains("<script")
                    && !lower.contains("<svg")
                    && !lower.contains("href=\"j"),
                "{html:?}"
            );
        }
    }
}
