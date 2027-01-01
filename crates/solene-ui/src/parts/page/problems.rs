//! Pages for what went wrong: what happened, what to try, and the engine's own
//! words behind a button.

use std::collections::{HashMap, HashSet};

use rune::{El, Icon, ScrollSpec, TextStyle, col, el, row};
use solene_core::{TabId, TabState};
use solene_engine::EngineEvent;
use solene_services::extension_url;

use crate::icons;
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, REGULAR, STRONG, Tone, size, sp};

/// This many crashes of one site in one tab are no accident.
const REPEATED: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    NoInternet,
    NameNotFound,
    Refused,
    TimedOut,
    Proxy,
    Certificate,
    Blocked,
    HttpsOnly,
    FileNotFound,
    /// The engine only says that it can't reach the site.
    Unreachable,
    Other,
}

#[derive(Default)]
pub(crate) struct Problems {
    /// Tabs that failed while the computer had no connection at all.
    offline: HashSet<TabId>,
    /// Pages with their details unfolded.
    open: HashSet<TabId>,
    crashes: HashMap<TabId, (String, u32)>,
}

/// Name the problem from the engine's message. The texts are those of
/// `LibRequests/NetworkError.h`, the titles of the engine's error page, and
/// what Solene itself writes when it stops a page.
pub(crate) fn classify(url: &str, message: &str) -> Problem {
    let message = message.to_ascii_lowercase().replace('’', "'");
    // The host can hold any of the words below.
    let host = host_of_url(url).to_ascii_lowercase();
    let message = if host.is_empty() {
        message
    } else {
        message.replace(&host, "")
    };
    let says = |words: &[&str]| words.iter().any(|word| message.contains(word));
    let unreachable = says(&["can't reach"]);
    if url.starts_with("file:") {
        return Problem::FileNotFound;
    }
    if says(&["content blocker", "ad blocker", "filter list"]) {
        return Problem::Blocked;
    }
    if says(&["https-only", "https only", "no secure version"]) {
        return Problem::HttpsOnly;
    }
    if !unreachable && is_security_error(&message) {
        return Problem::Certificate;
    }
    if says(&["proxy"]) {
        return Problem::Proxy;
    }
    if says(&[
        "no internet",
        "network is unreachable",
        "network unreachable",
    ]) {
        return Problem::NoInternet;
    }
    if says(&[
        "resolve host",
        "name_not_resolved",
        "name not resolved",
        "nxdomain",
    ]) {
        return Problem::NameNotFound;
    }
    if says(&["timeout", "timed out"]) {
        return Problem::TimedOut;
    }
    if says(&["refused", "unable to connect"]) {
        return Problem::Refused;
    }
    if unreachable {
        return Problem::Unreachable;
    }
    Problem::Other
}

/// Whether a load failure is about a certificate or the secure connection
/// rather than an ordinary network failure.
pub(crate) fn is_security_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase().replace('’', "'");
    const PHRASES: &[&str] = &[
        "connect securely",
        "secure connection",
        "certificate",
        "self-signed",
        "self signed",
        "ssl handshake",
        "ssl verification",
        "ssl error",
        "tls handshake",
        "tls verification",
        "tls error",
    ];
    if PHRASES.iter().any(|needle| lower.contains(needle)) {
        return true;
    }
    // The engine's ordinary title is "Can't reach <host>", also when the host
    // happens to contain "ssl" or "tls".
    if lower.contains("can't reach") {
        return false;
    }
    lower
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|word| matches!(word, "ssl" | "tls"))
}

struct Words {
    icon: &'static Icon,
    title: &'static str,
    what: String,
    tries: &'static [&'static str],
}

fn words(problem: Problem, host: &str) -> Words {
    let (site, start) = if host.is_empty() {
        ("the site", "The site")
    } else {
        (host, host)
    };
    let (icon, title, what, tries): (_, _, String, &[&str]) = match problem {
        Problem::NoInternet => (
            &icons::WIFI,
            "You are offline",
            "This computer has no connection to a network.".into(),
            &["Check the cable or turn on Wi-Fi", "Restart your router"],
        ),
        Problem::NameNotFound => (
            &icons::SEARCH,
            "This site can't be found",
            format!("There is no address for {site}."),
            &[
                "Check the address for typing mistakes",
                "Check your DNS setting under Privacy",
            ],
        ),
        Problem::Refused => (
            &icons::CIRCLE_ALERT,
            "The site refused to connect",
            format!("{start} was found, but it doesn't accept connections."),
            &["Try again in a minute", "Check the address and the port"],
        ),
        Problem::TimedOut => (
            &icons::CLOCK,
            "The site took too long",
            format!("{start} didn't answer in time."),
            &[
                "Try again in a minute, the site can be busy",
                "Check your connection with another site",
            ],
        ),
        Problem::Proxy => (
            &icons::ARROW_LEFT_RIGHT,
            "The proxy doesn't answer",
            "Solene is set to use a proxy and can't connect to it.".into(),
            &[
                "Check the proxy address under Settings, Network",
                "Check that the proxy or VPN is running",
                "Fill in your user name and password there, if it asks for them",
            ],
        ),
        Problem::Certificate => (
            &icons::SHIELD_ALERT,
            "This site can't provide a secure connection",
            format!("{start} couldn't prove that it is the real site, so Solene didn't open it."),
            &[
                "Check that the date and time of this computer are right",
                "On hotel or train Wi-Fi, sign in to the network first",
                "Try again later, the owner of the site has to repair this",
            ],
        ),
        Problem::Blocked => (
            &icons::SHIELD,
            "Blocked by the ad blocker",
            format!("{start} is on one of your filter lists."),
            &["If you trust this site, turn off blocking for it in the site panel"],
        ),
        Problem::HttpsOnly => (
            &icons::LOCK_OPEN,
            "No secure version of this site",
            format!("You only allow secure connections, and {site} doesn't offer one."),
            &["Change this under Settings, Privacy, Secure connections"],
        ),
        Problem::FileNotFound => (
            &icons::FILE,
            "This file can't be opened",
            "It isn't there, or you have no permission to read it.".into(),
            &["Check the name and the folder", "It may have been moved"],
        ),
        Problem::Unreachable => (
            &icons::GLOBE,
            "The site can't be reached",
            format!("Solene got no answer from {site}."),
            &[
                "Check the address for typing mistakes",
                "Check your connection with another site",
            ],
        ),
        Problem::Other => (
            &icons::TRIANGLE_ALERT,
            "This page couldn't be loaded",
            format!("Something went wrong while loading {site}."),
            &["Try again", "Check your connection with another site"],
        ),
    };
    Words {
        icon,
        title,
        what,
        tries,
    }
}

pub(super) fn event(s: &mut State, event: &EngineEvent) {
    match event {
        EngineEvent::LoadFailed { view_id, .. } => {
            if let Some(tab) = s.tab_for_view(*view_id) {
                let problems = &mut s.parts.page.problems;
                problems.open.remove(&tab);
                if is_offline() {
                    problems.offline.insert(tab);
                } else {
                    problems.offline.remove(&tab);
                }
            }
        }
        EngineEvent::Crashed { view_id, .. } => {
            if let Some(tab) = s.tab_for_view(*view_id) {
                let host = s
                    .browser
                    .tab(tab)
                    .map(|tab| host_of_url(&tab.url))
                    .unwrap_or_default();
                let problems = &mut s.parts.page.problems;
                problems.open.remove(&tab);
                let entry = problems.crashes.entry(tab).or_default();
                if entry.0 != host {
                    *entry = (host, 0);
                }
                entry.1 += 1;
            }
        }
        _ => {}
    }
}

pub(super) fn forget_closed(s: &mut State) {
    let browser = &s.browser;
    let open = |id: &TabId| browser.tab(*id).is_some();
    let problems = &mut s.parts.page.problems;
    problems.offline.retain(open);
    problems.open.retain(open);
    problems.crashes.retain(|id, _| open(id));
}

/// No network card is up. Only then is "offline" certain; every other case is
/// left to the engine's message.
fn is_offline() -> bool {
    if cfg!(test) {
        return false;
    }
    let Ok(cards) = std::fs::read_dir("/sys/class/net") else {
        return false;
    };
    let mut any = false;
    for card in cards.flatten().filter(|card| card.file_name() != "lo") {
        any = true;
        let state = std::fs::read_to_string(card.path().join("operstate"));
        // Tunnels and some drivers report "unknown" while they work.
        if !matches!(
            state.as_deref().map(str::trim),
            Ok("down" | "notpresent" | "lowerlayerdown")
        ) {
            return false;
        }
    }
    any
}

fn problem_of(s: &State, tab: &TabState, message: &str) -> Problem {
    let problem = classify(&tab.url, message);
    let network = matches!(
        problem,
        Problem::NameNotFound | Problem::Unreachable | Problem::Refused | Problem::Other
    );
    if network && s.parts.page.problems.offline.contains(&tab.id) {
        Problem::NoInternet
    } else {
        problem
    }
}

pub(super) fn failed(s: &State, t: &ThemeTokens, tab: &TabState, message: &str) -> El {
    let words = words(problem_of(s, tab, message), &host_of_url(&tab.url));
    let keys = Keys {
        page: "error-page",
        heading: "error-heading",
        detail: "error-detail",
        button: "page-retry",
    };
    problem_page(s, t, tab, keys, words, "Try again", message)
}

pub(super) fn crashed(s: &State, t: &ThemeTokens, tab: &TabState, message: &str) -> El {
    let times = s
        .parts
        .page
        .problems
        .crashes
        .get(&tab.id)
        .map_or(1, |crash| crash.1);
    let words = Words {
        icon: &icons::SERVER_CRASH,
        title: "This page crashed",
        what: if message.contains("memory limit") {
            "It used more memory than it may. Your other tabs are fine.".into()
        } else {
            "It stopped working. Your other tabs are fine.".into()
        },
        tries: if times >= REPEATED {
            &["It keeps crashing. Try it later, or in another browser."]
        } else {
            &["Text you typed on this page may be lost"]
        },
    };
    let keys = Keys {
        page: "crash-page",
        heading: "crash-heading",
        detail: "crash-detail",
        button: "page-reload",
    };
    problem_page(s, t, tab, keys, words, "Reload page", message)
}

struct Keys {
    page: &'static str,
    heading: &'static str,
    detail: &'static str,
    button: &'static str,
}

fn problem_page(
    s: &State,
    t: &ThemeTokens,
    tab: &TabState,
    keys: Keys,
    words: Words,
    action: &str,
    message: &str,
) -> El {
    let id = tab.id;
    let open = s.parts.page.problems.open.contains(&id);
    let bullet = |tip: &&'static str| {
        row()
            .w_full()
            .gap(sp(t, 10.0))
            .child(
                row().h(20.0).center_y().child(
                    el().size(4.0, 4.0)
                        .radius(ui::radius(t, 2.0))
                        .fill(t.text_muted),
                ),
            )
            .child(
                ui::words(t, *tip, size::BODY, REGULAR, t.text_secondary)
                    .font(reading(t))
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            )
    };
    let retry = ui::button(t, keys.button, action, Tone::Primary, move |s, _tx| {
        s.focus_page(id);
        s.retry_active_tab();
    });
    let details = ui::button(
        t,
        "error-details",
        if open { "Hide details" } else { "Details" },
        Tone::Quiet,
        move |s, tx| {
            let open = &mut s.parts.page.problems.open;
            if !open.remove(&id) {
                open.insert(id);
            }
            tx.motion(s.motion().standard());
        },
    )
    .expanded(open);
    let mut page = col()
        .key("problem")
        .w_full()
        .max_w(440.0)
        .gap(sp(t, 8.0))
        .child(ui::glyph(words.icon, 28.0, t.text_muted))
        .child(el().h(sp(t, 8.0)))
        .child(
            ui::words(t, words.title, size::TITLE, STRONG, t.text)
                .key(keys.heading)
                .wrap()
                .role("heading"),
        )
        .child(
            ui::plain(t, words.what, size::BODY, REGULAR, t.text_secondary)
                .key(keys.detail)
                .font(reading(t))
                .wrap(),
        )
        .child(el().h(sp(t, 4.0)))
        .children(words.tries.iter().map(bullet))
        .child(el().h(sp(t, 8.0)))
        .child(
            row()
                .gap(sp(t, 8.0))
                .child(retry)
                .children(crate::parts::privacy::is_held(s, id).then(|| {
                    ui::button(
                        t,
                        "page-continue",
                        "Continue to the site",
                        Tone::Normal,
                        move |s, _tx| crate::parts::privacy::continue_to_site(s, id),
                    )
                }))
                .child(details),
        );
    if open {
        page = page.child(facts(t, tab, message));
    }
    // Centered when it fits, from the top when it doesn't.
    col()
        .key(keys.page)
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .min_h_frac(1.0)
                .center()
                .px(sp(t, 24.0))
                .py(sp(t, 32.0))
                .child(page),
        )
}

fn reading(t: &ThemeTokens) -> TextStyle {
    ui::font(t, size::BODY, REGULAR).lh(20.0)
}

/// What to send along with a question for help.
fn facts(t: &ThemeTokens, tab: &TabState, message: &str) -> El {
    let fact = |name: &str, value: &str| {
        row()
            .w_full()
            .gap(sp(t, 12.0))
            .child(ui::words(t, name, size::SMALL, MEDIUM, t.text_muted).w(64.0))
            .child(
                ui::plain(t, value, size::SMALL, REGULAR, t.text_secondary)
                    .wrap()
                    .selectable(true)
                    .grow(1.0)
                    .min_w(0.0),
            )
    };
    let said = if message.trim().is_empty() {
        "The engine gave no reason"
    } else {
        message
    };
    let card = col()
        .key("error-facts")
        .w_full()
        .mt(sp(t, 8.0))
        .padding(sp(t, 12.0))
        .gap(sp(t, 6.0))
        .fill(t.address_bg)
        .child(fact("Address", &extension_url::shown(&tab.url)))
        .child(fact("Engine", said));
    ui::rounded(t, card, t.radius_button)
}

pub(super) fn unfold(s: &mut State, id: TabId, crashes: u32) {
    s.parts.page.problems.open.insert(id);
    if crashes > 0 {
        let host = s.browser.tab(id).map(|tab| host_of_url(&tab.url));
        let entry = (host.unwrap_or_default(), crashes);
        s.parts.page.problems.crashes.insert(id, entry);
    }
}
