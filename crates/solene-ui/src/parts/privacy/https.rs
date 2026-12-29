//! Secure connections: try https first, or insist on it.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use solene_core::TabId;
use solene_engine::{EngineCommand, EngineEvent};
use solene_services::omnibox::{Intent, classify as classify_input, upgrade_https};

use crate::parts::page::{Problem, classify};
use crate::state::{State, host_of_url, is_http_or_https, normalize_address_input};

/// What the error page of the page part recognises.
const NO_SECURE_VERSION: &str = "HTTPS-only: no secure version of this site was found.";
/// A site that sends an https page back to http this soon would go round in
/// circles.
const CIRCLE: Duration = Duration::from_secs(10);

/// For every window, until Solene closes.
#[derive(Default)]
pub(super) struct Hosts {
    /// No https there, as far as we saw.
    plain: HashSet<String>,
    /// The user chose "Continue to the site".
    allowed: HashSet<String>,
}

struct Attempt {
    host: String,
    /// Where to go when https fails.
    plain: String,
    at: Instant,
    finished: bool,
}

#[derive(Default)]
pub(super) struct Tabs {
    typed: Option<String>,
    attempts: HashMap<TabId, Attempt>,
    /// Tabs that show the warning, with the address behind it.
    held: HashMap<TabId, String>,
}

fn host(url: &str) -> String {
    host_of_url(url).to_ascii_lowercase()
}

fn mode(s: &State) -> String {
    s.config.text("privacy.https")
}

fn is_plain(url: &str) -> bool {
    is_http_or_https(url) && !url.trim_start()[..5].eq_ignore_ascii_case("https")
}

/// On this computer or network, where certificates are rare.
fn is_local(url: &str) -> bool {
    let host = host(url);
    let after_brackets = host.rfind(']').map_or(0, |at| at + 1);
    let name = match host[after_brackets..].find(':') {
        Some(at) => &host[..after_brackets + at],
        None => &host,
    };
    upgrade_https(&format!("http://{name}/")).is_none()
}

/// Whether "always" forbids this address.
fn is_refused(s: &State, url: &str) -> bool {
    mode(s) == "always"
        && is_plain(url)
        && !is_local(url)
        && !s
            .parts
            .privacy
            .shared
            .borrow()
            .hosts
            .allowed
            .contains(&host(url))
}

/// Remember how to go back. The secure address has the same host.
fn attempt(s: &mut State, tab: TabId, plain: String) {
    let attempt = Attempt {
        host: host(&plain),
        plain,
        at: Instant::now(),
        finished: false,
    };
    s.parts.privacy.https.attempts.insert(tab, attempt);
}

/// The address bar is about to open what this text leads to.
pub(crate) fn typed(s: &mut State, text: String) {
    s.parts.privacy.https.typed = Some(text);
}

/// The address to open for what the user typed. `url` is what the address bar
/// made of it. Without `http://` or `https://` in the text the choice is ours.
pub(crate) fn typed_address(s: &mut State, tab: TabId, input: &str, url: String) -> String {
    let typed = s.parts.privacy.https.typed.take();
    let text = typed
        .filter(|text| normalize_address_input(text, &s.config) == url)
        .unwrap_or_else(|| input.to_string());
    let bare = is_http_or_https(&url)
        && !is_http_or_https(&text)
        && matches!(classify_input(&text, &s.config.search), Intent::Navigate(_));
    let (secure, plain) = match url.strip_prefix("https:") {
        Some(rest) if bare => {
            let plain = format!("http:{rest}");
            if is_local(&plain) {
                return url;
            }
            (url, plain)
        }
        _ => match upgrade_https(&url) {
            Some(secure) => (secure, url),
            None => return url,
        },
    };
    let original = |secure: String, plain: String| if bare { secure } else { plain };
    match mode(s).as_str() {
        "always" => {
            if !bare && !is_refused(s, &plain) {
                return plain;
            }
        }
        "prefer" => {
            let hosts = &s.parts.privacy.shared.borrow().hosts;
            if hosts.plain.contains(&host(&plain)) {
                return plain;
            }
        }
        _ => return original(secure, plain),
    }
    attempt(s, tab, plain);
    secure
}

/// Runs before Solene itself opens an address. `None` when the warning is
/// shown instead.
pub(crate) fn before_load(s: &mut State, tab: TabId, url: String) -> Option<String> {
    s.parts.privacy.https.held.remove(&tab);
    if !is_refused(s, &url) {
        return Some(url);
    }
    match upgrade_https(&url) {
        Some(secure) => {
            attempt(s, tab, url);
            Some(secure)
        }
        None => {
            hold(s, tab, url);
            None
        }
    }
}

/// Show the warning in place of the page.
fn hold(s: &mut State, tab: TabId, url: String) {
    s.parts.privacy.https.attempts.remove(&tab);
    if let Some(view_id) = s.browser.tab(tab).and_then(|tab| tab.view) {
        s.tell(|request_id| EngineCommand::Stop {
            request_id,
            view_id,
        });
    }
    s.browser.begin_navigation(tab, url.clone());
    s.browser.set_title(tab, crate::state::fallback_title(&url));
    s.browser.fail_load(tab, NO_SECURE_VERSION.to_string());
    s.parts.privacy.https.held.insert(tab, url);
    s.refresh_address_if_idle();
}

pub(crate) fn is_held(s: &State, tab: TabId) -> bool {
    s.parts.privacy.https.held.contains_key(&tab)
}

/// "Continue to the site": this host may use http until Solene closes.
pub(crate) fn continue_to_site(s: &mut State, tab: TabId) {
    let Some(url) = s.parts.privacy.https.held.remove(&tab) else {
        return;
    };
    let host = host(&url);
    s.parts
        .privacy
        .shared
        .borrow_mut()
        .hosts
        .allowed
        .insert(host);
    s.navigate_tab(tab, url);
}

/// "Try again" on the warning. False when the tab shows something else.
pub(crate) fn retry(s: &mut State, tab: TabId) -> bool {
    let Some(url) = s.parts.privacy.https.held.remove(&tab) else {
        return false;
    };
    s.navigate_tab(tab, url);
    true
}

/// Whether another try without encryption can help. A proxy that refuses a
/// tunnel to a site without HTTPS looks like one that is down, so it counts.
fn can_fall_back(url: &str, message: &str) -> bool {
    !matches!(
        classify(url, message),
        Problem::NameNotFound | Problem::NoInternet | Problem::Blocked
    )
}

/// Runs before everything else sees the event. True keeps it to itself.
pub(super) fn intercept(s: &mut State, event: &EngineEvent) -> bool {
    let Some(tab) = event.view_id().and_then(|view| s.tab_for_view(view)) else {
        return false;
    };
    match event {
        EngineEvent::LoadStarted { url, .. } | EngineEvent::UrlChanged { url, .. } => {
            let started = matches!(event, EngineEvent::LoadStarted { .. });
            if is_refused(s, url) {
                if s.parts.privacy.https.held.get(&tab) == Some(url) {
                    return true;
                }
                let circle = s
                    .parts
                    .privacy
                    .https
                    .attempts
                    .get(&tab)
                    .is_some_and(|last| last.host == host(url) && last.at.elapsed() < CIRCLE);
                if circle {
                    hold(s, tab, url.clone());
                } else {
                    s.navigate_tab(tab, url.clone());
                }
                return true;
            }
            if started {
                let https = &mut s.parts.privacy.https;
                https.held.remove(&tab);
                if https
                    .attempts
                    .get(&tab)
                    .is_some_and(|last| last.host != host(url))
                {
                    https.attempts.remove(&tab);
                }
            }
            is_held(s, tab)
        }
        EngineEvent::LoadFailed { url, message, .. } => {
            let failed = s
                .parts
                .privacy
                .https
                .attempts
                .get(&tab)
                .is_some_and(|last| !last.finished && !is_plain(url) && last.host == host(url));
            if failed && can_fall_back(url, message) {
                let Some(last) = s.parts.privacy.https.attempts.remove(&tab) else {
                    return false;
                };
                if mode(s) == "always" {
                    hold(s, tab, last.plain);
                } else {
                    s.parts
                        .privacy
                        .shared
                        .borrow_mut()
                        .hosts
                        .plain
                        .insert(last.host);
                    s.navigate_tab(tab, last.plain);
                }
                return true;
            }
            is_held(s, tab)
        }
        EngineEvent::LoadFinished { .. } => {
            if let Some(last) = s.parts.privacy.https.attempts.get_mut(&tab) {
                last.finished = true;
            }
            is_held(s, tab)
        }
        EngineEvent::TitleChanged { .. } | EngineEvent::LoadProgress { .. } => is_held(s, tab),
        _ => false,
    }
}

pub(super) fn forget_closed(s: &mut State) {
    let browser = &s.browser;
    let https = &mut s.parts.privacy.https;
    https.attempts.retain(|tab, _| browser.tab(*tab).is_some());
    https.held.retain(|tab, _| browser.tab(*tab).is_some());
}
