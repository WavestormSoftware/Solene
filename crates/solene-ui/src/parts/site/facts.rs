//! What is known about the site in each view, and changing it. Nothing here
//! guesses: until the engine answers for this very page, a fact is missing.

use rune::Tx;
use solene_core::ViewId;
use solene_engine::{
    ConnectionState, EngineCommand, EngineEvent, PermissionKind, PermissionSetting, SiteInfo,
};
use solene_services::omnibox::{UrlWarning, display_url};
use solene_store::SiteKey;
use solene_store::sites::{MUTED, POPUPS};

use super::names::{domain, is_web, origin_key};
use crate::icons;
use crate::parts::privacy;
use crate::state::{Notice, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Connection {
    /// Not from a site on the internet: Solene's own pages, files, and servers
    /// on this computer or network.
    Internal,
    /// The engine checked the certificate of this page.
    Secure,
    NotSecure,
    Unknown,
}

#[derive(Default)]
pub(crate) struct Facts {
    /// Goes up with every load, so that a late answer can't tell about the
    /// page before.
    turn: u32,
    pub(super) origin: String,
    pub(super) info: Option<SiteInfo>,
    /// Permissions this page asked for since it loaded.
    pub(super) asked: Vec<PermissionKind>,
    /// Something changed that this page only notices after a reload.
    pub(super) reload: bool,
    pub(super) clearing: Clearing,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum Clearing {
    #[default]
    No,
    /// "Clear" was pressed once.
    Sure,
    Busy,
    Done,
    Failed,
}

/// The state of the lock.
pub(crate) fn connection(s: &State) -> Connection {
    let Some(tab) = s.browser.active_tab() else {
        return Connection::Internal;
    };
    if tab.is_new_tab() {
        return Connection::Internal;
    }
    let facts = tab.shown_view().and_then(|view| s.site_facts(view));
    judge(&tab.url, facts.and_then(|facts| facts.info.as_ref()))
}

fn judge(url: &str, info: Option<&SiteInfo>) -> Connection {
    let said = info.map(|info| info.connection.state);
    if !is_web(url) {
        return Connection::Internal;
    }
    if url.trim_start().to_ascii_lowercase().starts_with("http:") {
        // Whatever the engine says: there is no certificate to be sure of.
        let shown = display_url(url);
        let near = shown.warning.is_none();
        return if near {
            Connection::Internal
        } else {
            Connection::NotSecure
        };
    }
    match said {
        Some(ConnectionState::Secure) => Connection::Secure,
        Some(ConnectionState::NotSecure | ConnectionState::BadCertificate) => Connection::NotSecure,
        _ => Connection::Unknown,
    }
}

/// The address itself is a reason to be careful.
pub(crate) fn warning(url: &str) -> Option<UrlWarning> {
    is_web(url).then(|| display_url(url).warning).flatten()
}

impl State {
    pub(super) fn site_facts(&self, view: ViewId) -> Option<&Facts> {
        self.parts.site.facts.get(&view)
    }

    pub(super) fn site_facts_mut(&mut self, view: ViewId) -> &mut Facts {
        self.parts.site.facts.entry(view).or_default()
    }

    pub(super) fn view_url(&self, view: ViewId) -> Option<&str> {
        let tab = self.tab_for_view(view)?;
        self.browser.tab(tab).map(|tab| tab.url.as_str())
    }

    pub(super) fn is_private_view(&self, view: ViewId) -> bool {
        self.tab_for_view(view)
            .and_then(|tab| self.browser.tab(tab))
            .is_some_and(|tab| tab.private)
    }

    pub(super) fn site_load_started(&mut self, view: ViewId, url: &str) {
        let origin = origin_key(url);
        let facts = self.site_facts_mut(view);
        *facts = Facts {
            turn: facts.turn.wrapping_add(1),
            origin,
            ..Facts::default()
        };
    }

    /// The page can say something about itself now.
    pub(super) fn site_loaded(&mut self, view: ViewId, url: &str) {
        let origin = origin_key(url);
        if self.site_facts_mut(view).origin != origin {
            // A redirect to another site.
            self.site_facts_mut(view).origin = origin;
        }
        // The tab itself only hears about this after the parts.
        if is_web(url) {
            self.query_site(view);
        }
    }

    pub(super) fn ask_about_site(&mut self, view: ViewId) {
        let loaded = self
            .tab_for_view(view)
            .and_then(|tab| self.browser.tab(tab))
            .is_some_and(|tab| is_web(&tab.url) && !tab.is_loading());
        if loaded {
            self.query_site(view);
        }
    }

    fn query_site(&mut self, view: ViewId) {
        let turn = self.site_facts_mut(view).turn;
        self.query(
            |request_id| EngineCommand::GetSiteInfo {
                request_id,
                view_id: view,
            },
            move |s, event| {
                let Some(facts) = s.parts.site.facts.get_mut(&view) else {
                    return;
                };
                if facts.turn == turn {
                    facts.info = match event {
                        EngineEvent::SiteInfoResult { info, .. } => Some(info),
                        _ => None,
                    };
                }
            },
        );
    }

    // ------------------------------------------------------- permissions

    /// What applies when the site has no choice of its own.
    pub(super) fn permission_default(&self, kind: PermissionKind) -> PermissionSetting {
        let key = match kind {
            PermissionKind::Camera => "privacy.camera",
            PermissionKind::Microphone => "privacy.microphone",
            PermissionKind::Geolocation => "privacy.location",
            PermissionKind::Notifications => "privacy.notifications",
        };
        if self.config.text(key) == "block" {
            PermissionSetting::Block
        } else {
            PermissionSetting::Ask
        }
    }

    pub(super) fn set_site_permission(
        &mut self,
        view: ViewId,
        kind: PermissionKind,
        setting: PermissionSetting,
    ) {
        let Some(url) = self.view_url(view) else {
            return;
        };
        let origin = origin_key(url);
        let facts = self.site_facts_mut(view);
        if !facts.asked.contains(&kind) {
            // It keeps its row, also when it goes back to the default.
            facts.asked.push(kind);
        }
        if let Some(info) = &mut facts.info {
            for row in &mut info.permissions {
                if row.permission == kind {
                    row.setting = setting;
                }
            }
        }
        self.request(
            |request_id| EngineCommand::SetSitePermission {
                request_id,
                origin,
                permission: kind,
                setting,
            },
            move |s, result| {
                match result {
                    Ok(()) => s.site_facts_mut(view).reload = true,
                    Err(_) => s.notify(
                        Notice::new("The permission could not be changed")
                            .icon(&icons::CIRCLE_ALERT),
                    ),
                }
                // The switch shows what the engine kept.
                s.ask_about_site(view);
            },
        );
    }

    // -------------------------------------------------------------- data

    pub(super) fn clear_site(&mut self, view: ViewId, tx: &mut Tx) {
        let Some(site) = self.view_url(view).and_then(domain) else {
            return;
        };
        tx.motion(self.motion().standard());
        let facts = self.site_facts_mut(view);
        if !matches!(facts.clearing, Clearing::Sure) {
            facts.clearing = Clearing::Sure;
            return;
        }
        facts.clearing = Clearing::Busy;
        let turn = facts.turn;
        self.request(
            |request_id| EngineCommand::ClearSite { request_id, site },
            move |s, result| {
                let facts = s.site_facts_mut(view);
                if facts.turn != turn {
                    return;
                }
                match result {
                    Ok(()) => {
                        facts.clearing = Clearing::Done;
                        facts.reload = true;
                    }
                    Err(_) => facts.clearing = Clearing::Failed,
                }
                s.ask_about_site(view);
            },
        );
    }

    // ------------------------------------------------- pop-ups and sound

    /// Write down what is unusual about the site, and use it on its open pages.
    fn set_for_site(&mut self, view: ViewId, key: &SiteKey<bool>, value: Option<bool>) {
        if let Some(url) = self.view_url(view).map(str::to_string) {
            self.store.sites().set(&url, key, value);
            privacy::refresh_site(self, &url);
        }
    }

    pub(super) fn set_popups_allowed(&mut self, view: ViewId, allowed: bool) {
        let usual = self.config.text("privacy.popups") == "allow";
        self.set_for_site(view, &POPUPS, (allowed != usual).then_some(allowed));
    }

    /// Sound off or on for every tab of the site, and for its next visits.
    pub(super) fn set_site_sound(&mut self, view: ViewId, sound: bool) {
        self.set_for_site(view, &MUTED, (!sound).then_some(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solene_engine::ConnectionInfo;

    #[test]
    fn only_a_checked_certificate_is_called_secure() {
        let said = |state| {
            Some(SiteInfo {
                connection: ConnectionInfo {
                    state,
                    ..ConnectionInfo::default()
                },
                ..SiteInfo::default()
            })
        };
        let https = "https://a.example/";
        let judge = |url, info: Option<SiteInfo>| judge(url, info.as_ref());
        assert_eq!(judge(https, None), Connection::Unknown);
        for (state, expected) in [
            (ConnectionState::Secure, Connection::Secure),
            (ConnectionState::NotSecure, Connection::NotSecure),
            (ConnectionState::BadCertificate, Connection::NotSecure),
            (ConnectionState::Unknown, Connection::Unknown),
            (ConnectionState::Internal, Connection::Unknown),
        ] {
            assert_eq!(judge(https, said(state)), expected, "{state:?}");
        }
        // An answer about another page can't make plain HTTP safe.
        for url in ["http://a.example/", "HTTP://a.example/"] {
            assert_eq!(
                judge(url, said(ConnectionState::Secure)),
                Connection::NotSecure
            );
        }
        assert_eq!(judge("http://localhost:80/", None), Connection::Internal);
        assert_eq!(judge("file:///a", None), Connection::Internal);
    }
}
