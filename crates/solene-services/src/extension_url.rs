//! The addresses of extension pages, as people see them.
//!
//! Inside, they start with the name that extensions themselves check for.
//! Solene shows its own name and understands it when someone types it.

use std::borrow::Cow;

const INNER: &str = "moz-extension://";
const SHOWN: &str = "solene-extension://";

fn swap<'a>(url: &'a str, from: &str, to: &str) -> Cow<'a, str> {
    match url.get(..from.len()) {
        Some(start) if start.eq_ignore_ascii_case(from) => {
            Cow::Owned(format!("{to}{}", &url[from.len()..]))
        }
        _ => Cow::Borrowed(url),
    }
}

/// The address to show or copy.
pub fn shown(url: &str) -> Cow<'_, str> {
    swap(url, INNER, SHOWN)
}

/// A text with such an address in it.
pub fn shown_in(text: &str) -> String {
    text.replace(INNER, SHOWN)
}

/// The address to open.
pub fn inner(url: &str) -> Cow<'_, str> {
    swap(url, SHOWN, INNER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_scheme_of_extension_pages_changes() {
        assert_eq!(shown("moz-extension://ab/c?d"), "solene-extension://ab/c?d");
        assert_eq!(inner("Solene-Extension://ab/c"), "moz-extension://ab/c");
        let title = "Can't reach moz-extension://ab/c";
        assert_eq!(shown_in(title), "Can't reach solene-extension://ab/c");
        for url in [
            "https://a.example/moz-extension://b",
            "moz-extension:",
            "é",
            "",
        ] {
            assert_eq!(shown(url), url);
            assert_eq!(inner(url), url);
        }
    }
}
