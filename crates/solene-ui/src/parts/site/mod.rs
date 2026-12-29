//! The site panel under the lock, permission questions and blocked pop-ups.

mod facts;
mod location;
mod names;
mod notify;
mod panel;
mod popups;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use rune::{Cx, El, Tx};
use solene_core::{TabId, ViewId};
use solene_engine::{ConnectionInfo, ConnectionState, EngineEvent, PermissionKind, SiteInfo};

pub(crate) use facts::{Connection, connection};
pub(crate) use names::{clean_site, origin_name, server_name, site_name};
pub(crate) use panel::panel;
pub(crate) use popups::{MARK_WIDTH, mark};

use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;

#[derive(Default)]
pub(crate) struct Ui {
    facts: HashMap<ViewId, facts::Facts>,
    popups: HashMap<TabId, Vec<popups::Blocked>>,
    shown: notify::Shown,
    /// The panel shows the certificate.
    certificate: bool,
    /// The panel shows every permission, not only the ones in use.
    all_permissions: bool,
}

pub(crate) const SCENES: &[SceneEntry] = &[
    ("site-panel", |s| {
        scene(s, "https://en.wikipedia.org/wiki/Sun", secure());
    }),
    ("site-certificate", |s| {
        scene(s, "https://en.wikipedia.org/wiki/Sun", secure());
        s.parts.site.certificate = true;
        s.parts.site.all_permissions = true;
    }),
    ("site-insecure", |s| {
        scene(s, "http://weather.example/today", SiteInfo::default());
    }),
];

/// The toolbar opens the panel: start small, with fresh facts.
pub(crate) fn opened(s: &mut State) {
    s.parts.site.certificate = false;
    s.parts.site.all_permissions = false;
    if let Some(view) = s.active_view() {
        s.site_facts_mut(view).clearing = facts::Clearing::No;
        s.ask_about_site(view);
    }
}

pub(crate) fn action(_s: &mut State, _action: &str, _tx: &mut Tx) -> bool {
    false
}

pub(crate) fn event(s: &mut State, event: &EngineEvent) -> bool {
    match event {
        EngineEvent::LoadStarted { view_id, url } => {
            s.site_load_started(*view_id, url);
            if let Some(tab) = s.tab_for_view(*view_id) {
                s.forget_blocked_popups(tab);
            }
        }
        EngineEvent::LoadFinished { view_id, url } => s.site_loaded(*view_id, url),
        EngineEvent::PermissionRequested(request) => {
            let facts = s.site_facts_mut(request.view_id);
            if !facts.asked.contains(&request.permission) {
                facts.asked.push(request.permission);
            }
        }
        EngineEvent::LocationRequested => location::look_up(s),
        EngineEvent::NotificationShown(note) => notify::show(s, note),
        EngineEvent::NotificationClosed { notification_id } => notify::close(s, *notification_id),
        EngineEvent::ViewClosed { view_id } => {
            s.parts.site.facts.remove(view_id);
        }
        _ => {}
    }
    false
}

pub(crate) fn poll(s: &mut State, _t: f64, _tx: &mut Tx) -> bool {
    let browser = &s.browser;
    s.parts
        .site
        .popups
        .retain(|tab, _| browser.tab(*tab).is_some());
    false
}

pub(crate) fn page(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>, _path: &str) -> Option<El> {
    None
}

pub(crate) fn overlays(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    Vec::new()
}

fn secure() -> SiteInfo {
    SiteInfo {
        connection: ConnectionInfo {
            state: ConnectionState::Secure,
            protocol: "TLS 1.3".into(),
            subject: "*.wikipedia.org".into(),
            issuer: "Let's Encrypt".into(),
            valid_from_unix: 1_790_000_000,
            valid_until_unix: 1_797_000_000,
            ..ConnectionInfo::default()
        },
        cookies: 7,
        stored_bytes: 1_840_000,
        ..SiteInfo::default()
    }
}

fn scene(s: &mut State, url: &str, info: SiteInfo) {
    crate::state::reset_browser(s);
    let view = ViewId::new(31);
    let id = s.browser.new_tab(url, "The Sun");
    s.browser.active_tab = Some(id);
    s.browser.set_view(id, Some(view));
    s.browser.finish_load(id, None, None);
    s.address_focused = false;
    s.page_mut(view).blocked = 14;
    let facts = s.site_facts_mut(view);
    facts.origin = names::origin_key(url);
    facts.info = Some(info);
    facts.asked = vec![PermissionKind::Geolocation];
    s.popover = Some(crate::parts::toolbar::SITE.into());
}
