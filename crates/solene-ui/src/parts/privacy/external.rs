//! Links that belong to another app, such as `mailto:`.
//!
//! A page can start one without a click, so the user is asked first, once at
//! a time, and only for the page in front.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use rune::{El, Tx, col};
use solene_core::ViewId;
use solene_engine::EngineEvent;
use solene_store::SiteKey;

use crate::state::{Notice, State, host_of_url, url_scheme_lower};
use crate::theme::ThemeTokens;
use crate::ui::{self, Tone, sp};

/// Schemes a site may open without asking, with spaces between them.
const EXTERNAL: SiteKey<String> = SiteKey::new("external_apps");
const AFTER_OPEN: Duration = Duration::from_secs(3);
const AFTER_CANCEL: Duration = Duration::from_secs(30);
const MAX_LINK: usize = 8192;
/// These run in or belong to the browser, or reach files. No answer of the
/// user makes them safe to hand out.
const NEVER: &[&str] = &[
    "about",
    "blob",
    "chrome",
    "chrome-extension",
    "data",
    "file",
    "filesystem",
    "ftp",
    "http",
    "https",
    "jar",
    "javascript",
    "moz-extension",
    "resource",
    "solene",
    "vbscript",
    "view-source",
    "ws",
    "wss",
];

#[derive(Default)]
pub(super) struct External {
    ask: Option<Question>,
    /// Sites that have to wait before they can ask or open again.
    quiet: HashMap<String, Instant>,
    /// For the next poll, which can reach the desktop.
    open: Vec<String>,
    #[cfg(test)]
    pub(super) opened: Vec<String>,
}

#[cfg(test)]
impl External {
    pub(super) fn forget_waits(&mut self) {
        self.quiet.clear();
    }
}

struct Question {
    view: ViewId,
    /// The page that asks.
    page: String,
    url: String,
    scheme: String,
}

fn scheme_of(url: &str) -> Option<String> {
    let scheme = url_scheme_lower(url)?;
    let fits = url.len() <= MAX_LINK && !url.chars().any(char::is_control);
    (fits && !NEVER.contains(&scheme.as_str())).then_some(scheme)
}

fn always(s: &State, page: &str) -> Vec<String> {
    let known = s.store.sites().get(page, &EXTERNAL).unwrap_or_default();
    known.split(' ').map(String::from).collect()
}

pub(super) fn event(s: &mut State, event: &EngineEvent) -> bool {
    match event {
        EngineEvent::ExternalLinkRequested { view_id, url } => request(s, *view_id, url),
        // The page that asked is gone.
        EngineEvent::LoadStarted { view_id, .. }
        | EngineEvent::Crashed { view_id, .. }
        | EngineEvent::ViewClosed { view_id } => s
            .parts
            .privacy
            .external
            .ask
            .take_if(|ask| ask.view == *view_id)
            .is_some(),
        _ => false,
    }
}

fn request(s: &mut State, view: ViewId, url: &str) -> bool {
    let url = url.trim();
    let Some(scheme) = scheme_of(url) else {
        return false;
    };
    // A page in the background gets no question, and opens nothing either.
    if s.active_view() != Some(view) || s.parts.privacy.external.ask.is_some() {
        return false;
    }
    let Some(page) = s.browser.active_tab().map(|tab| tab.url.clone()) else {
        return false;
    };
    let external = &mut s.parts.privacy.external;
    let now = Instant::now();
    external.quiet.retain(|_, until| *until > now);
    if external.quiet.contains_key(&host_of_url(&page)) {
        return false;
    }
    if always(s, &page).contains(&scheme) {
        open(s, &page, url.to_string());
        return true;
    }
    s.parts.privacy.external.ask = Some(Question {
        view,
        page,
        url: url.to_string(),
        scheme,
    });
    s.pending_focus = Some("external-cancel".into());
    true
}

fn open(s: &mut State, page: &str, url: String) {
    let external = &mut s.parts.privacy.external;
    external
        .quiet
        .insert(host_of_url(page), Instant::now() + AFTER_OPEN);
    external.open.push(url);
}

enum Choice {
    Cancel,
    Open,
    Always,
}

fn answer(s: &mut State, choice: Choice, tx: &mut Tx) {
    let Some(ask) = s.parts.privacy.external.ask.take() else {
        return;
    };
    if matches!(choice, Choice::Always) {
        let mut known = always(s, &ask.page);
        known.retain(|scheme| !scheme.is_empty() && *scheme != ask.scheme);
        known.push(ask.scheme);
        s.store
            .sites()
            .set(&ask.page, &EXTERNAL, Some(known.join(" ")));
    }
    if matches!(choice, Choice::Cancel) {
        let until = Instant::now() + AFTER_CANCEL;
        let quiet = &mut s.parts.privacy.external.quiet;
        quiet.insert(host_of_url(&ask.page), until);
    } else {
        open(s, &ask.page, ask.url);
        launch(s, tx);
    }
    s.pending_focus = Some("page-surface".into());
    tx.motion(s.motion().standard());
}

/// Hand the links to the desktop.
pub(super) fn launch(s: &mut State, tx: &mut Tx) {
    for url in std::mem::take(&mut s.parts.privacy.external.open) {
        #[cfg(test)]
        s.parts.privacy.external.opened.push(url.clone());
        // Rune knows mail and phone links and refuses the rest.
        if tx.open_url(&url).is_err() && !cfg!(test) && !xdg_open(&url) {
            s.notify(Notice::new("No app on this computer opens this link."));
        }
    }
}

/// The link is one argument and starts with its scheme, so it is neither a
/// shell command nor an option.
fn xdg_open(url: &str) -> bool {
    let child = std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return false };
    let _ = std::thread::Builder::new()
        .name("solene-child-reaper".into())
        .spawn(move || child.wait());
    true
}

fn app(scheme: &str) -> String {
    match scheme {
        "mailto" => "your mail app".into(),
        "tel" | "callto" | "sms" | "facetime" => "your phone app".into(),
        "magnet" => "your torrent app".into(),
        _ => format!("the app for {scheme} links"),
    }
}

pub(super) fn dialog(s: &State, t: &ThemeTokens) -> Option<El> {
    let ask = s.parts.privacy.external.ask.as_ref()?;
    if s.active_view() != Some(ask.view) {
        return None;
    }
    let host = host_of_url(&ask.page);
    let site = if host.is_empty() { "This page" } else { &host };
    let mut link: String = ask.url.chars().take(120).collect();
    if link.len() < ask.url.len() {
        link.push('…');
    }
    let body = col()
        .w_full()
        .gap(sp(t, 8.0))
        .child(ui::dialog_text(
            t,
            format!("{site} wants to open {}.", app(&ask.scheme)),
        ))
        .child(
            ui::plain(t, link, ui::size::SMALL, ui::REGULAR, t.text_muted)
                .wrap()
                .w_full(),
        );
    let actions = [
        ui::button(
            t,
            "external-always",
            "Always for this site",
            Tone::Quiet,
            |s, tx| {
                answer(s, Choice::Always, tx);
            },
        ),
        ui::button(t, "external-cancel", "Cancel", Tone::Normal, |s, tx| {
            answer(s, Choice::Cancel, tx);
        }),
        ui::button(t, "external-open", "Open", Tone::Primary, |s, tx| {
            answer(s, Choice::Open, tx);
        }),
    ];
    Some(ui::dialog(
        t,
        "external-dialog",
        "Open another app?",
        420.0,
        body,
        actions,
        |s, tx| answer(s, Choice::Cancel, tx),
    ))
}

pub(super) fn scene(shell: &mut crate::shell::Shell) {
    let s: &mut State = shell;
    s.navigate_active("https://example.org/contact");
    // The page the mock engine makes for it.
    let _ = s.drain_engine();
    if let Some(view) = s.active_view() {
        s.parts.privacy.external.ask = Some(Question {
            view,
            page: "https://example.org/contact".into(),
            url: "mailto:hello@example.org?subject=Hello".into(),
            scheme: "mailto".into(),
        });
    }
}
