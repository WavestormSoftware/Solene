//! What an address is: host, title, scheme, and which ones may open from where.

use super::*;
use solene_services::omnibox;

pub(crate) fn host_of_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        if let Some(rest) = url.strip_prefix("about:") {
            return rest.to_string();
        }
        return String::new();
    };
    if scheme.eq_ignore_ascii_case("solene") || scheme.eq_ignore_ascii_case("about") {
        return String::new();
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or(authority);
    host.trim().to_string()
}

pub(crate) fn is_new_tab_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case(TabState::NEW_TAB_URL)
}

pub(crate) fn fallback_title(url: &str) -> String {
    let trimmed = url.trim();
    if is_new_tab_url(trimmed) {
        return "New Tab".to_string();
    }
    if let Some(rest) = trimmed.strip_prefix("solene://") {
        let path = rest.split(['/', '?', '#']).next().unwrap_or("");
        return match path.to_ascii_lowercase().as_str() {
            "newtab" => "New Tab".to_string(),
            "error" => "Error".to_string(),
            "crash" => "Crashed".to_string(),
            "slow" => "Slow page".to_string(),
            "popup" => "Popup".to_string(),
            "" => "Solene".to_string(),
            other => format!("solene://{other}"),
        };
    }
    let host = host_of_url(trimmed);
    if host.is_empty() {
        trimmed.to_string()
    } else {
        host
    }
}

pub(crate) fn url_scheme_lower(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let colon = trimmed.find(':')?;
    let scheme = &trimmed[..colon];
    let mut bytes = scheme.bytes();
    let first = bytes.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if !bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')) {
        return None;
    }
    Some(scheme.to_ascii_lowercase())
}

pub(crate) fn is_solene_scheme(url: &str) -> bool {
    url_scheme_lower(url).as_deref() == Some("solene")
}

pub(crate) fn is_http_or_https(url: &str) -> bool {
    matches!(
        url_scheme_lower(url).as_deref(),
        Some("http") | Some("https")
    )
}

pub(crate) fn is_page_context_navigable(url: &str) -> bool {
    let trimmed = url.trim();
    match url_scheme_lower(trimmed).as_deref() {
        Some("http" | "https" | "blob" | "data") => true,
        Some("about") => trimmed.eq_ignore_ascii_case("about:blank"),
        _ => false,
    }
}

pub(crate) fn is_popup_url_allowed(url: &str, opener_url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return true;
    }
    match url_scheme_lower(trimmed).as_deref() {
        Some("http" | "https" | "blob" | "data" | "moz-extension" | "chrome-extension") => true,
        Some("about") => trimmed.eq_ignore_ascii_case("about:blank"),
        Some("file") => url_scheme_lower(opener_url).as_deref() == Some("file"),
        _ => false,
    }
}

pub(crate) fn is_extension_window_url_allowed(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || is_new_tab_url(trimmed) {
        return true;
    }
    match url_scheme_lower(trimmed).as_deref() {
        Some("http" | "https" | "moz-extension" | "chrome-extension") => true,
        Some("about") => trimmed.eq_ignore_ascii_case("about:blank"),
        _ => false,
    }
}

/// The page that a text leads to: an address, a bang or a search.
pub(crate) fn normalize_address_input(input: &str, config: &Config) -> String {
    omnibox::classify(input, &config.search).url(&config.search)
}

pub(crate) fn search_url(config: &Config, query: &str) -> String {
    match omnibox::classify(query, &config.search) {
        omnibox::Intent::Bang { url, .. } => url,
        _ => omnibox::search_engine(&config.search.default).search_url(query),
    }
}
