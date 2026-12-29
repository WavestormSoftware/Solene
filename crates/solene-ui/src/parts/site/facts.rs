//! What is known about the site in each view, and changing it. Nothing here
//! guesses: until the engine answers for this very page, a fact is missing.

use rune::Tx;
use solene_core::{LoadState, TabState, ViewId};
use solene_engine::{
    ConnectionState, EngineCommand, EngineEvent, PermissionKind, PermissionSetting, SiteInfo,
};
use solene_services::omnibox::{UrlWarning, display_url};
use solene_store::{AD_BLOCKING_OFF, MUTED, POPUPS};

use super::names::{domain, is_web, origin_key};
use crate::icons;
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
    /// Solene muted this tab for the site, so it also lets it speak again.
    muted_here: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum Clearing {
    #[default]
    No,
    /// "Clear" was pressed once.
    Sure,
    Busy,
    Done,
    Failed(String),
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
        let moved = facts.origin != origin;
        *facts = Facts {
            turn: facts.turn.wrapping_add(1),
            origin,
            muted_here: facts.muted_here,
            ..Facts::default()
        };
        if moved {
            self.mute_for_site(view, url);
        }
    }

    /// The page can say something about itself now.
    pub(super) fn site_loaded(&mut self, view: ViewId, url: &str) {
        let origin = origin_key(url);
        if self.site_facts_mut(view).origin != origin {
            // A redirect to another site.
            self.site_facts_mut(view).origin = origin;
            self.mute_for_site(view, url);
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
                    Err(error) => facts.clearing = Clearing::Failed(error.to_string()),
                }
                s.ask_about_site(view);
            },
        );
    }

    // ---------------------------------------------------------- blocking

    pub(super) fn blocker_is_on(&self) -> bool {
        self.config.text("privacy.adblock") != "off"
    }

    pub(super) fn blocks_on(&self, url: &str) -> bool {
        !self
            .parts
            .site
            .unblocked
            .contains(&domain(url).unwrap_or_default())
            && self.store.sites().get(url, &AD_BLOCKING_OFF) != Some(true)
    }

    pub(super) fn set_site_blocking(&mut self, view: ViewId, enabled: bool) {
        let Some(url) = self.view_url(view).map(str::to_string) else {
            return;
        };
        let Some(site) = domain(&url) else { return };
        if self.is_private_view(view) {
            // Leaves no trace on disk.
            if enabled {
                self.parts.site.unblocked.remove(&site);
            } else {
                self.parts.site.unblocked.insert(site.clone());
            }
        }
        if enabled || !self.is_private_view(view) {
            let off = (!enabled).then_some(true);
            self.store.sites().set(&url, &AD_BLOCKING_OFF, off);
        }
        self.site_facts_mut(view).reload = true;
        self.tell(|request_id| EngineCommand::SetBlockingForSite {
            request_id,
            site,
            enabled,
        });
    }

    /// The engine forgets these between runs.
    pub(super) fn send_unblocked_sites(&mut self) {
        let off = |(key, value): &(String, String)| key == AD_BLOCKING_OFF.name() && value == "true";
        let sites: Vec<String> = self
            .store
            .sites()
            .list()
            .into_iter()
            .filter(|site| site.values.iter().any(off))
            .filter_map(|site| domain(&site.origin))
            .collect();
        for site in sites {
            self.tell(|request_id| EngineCommand::SetBlockingForSite {
                request_id,
                site,
                enabled: false,
            });
        }
    }

    // ------------------------------------------------- pop-ups and sound

    pub(crate) fn popups_allowed(&self, url: &str, private: bool) -> bool {
        self.popup_allowlist.contains(&super::popups::key(url, private))
            || (!private && self.store.sites().get(url, &POPUPS) == Some(true))
            || (self.config.text("privacy.popups") == "allow"
                && self.store.sites().get(url, &POPUPS) != Some(false))
    }

    pub(super) fn set_popups_allowed(&mut self, url: &str, private: bool, allowed: bool) {
        let key = super::popups::key(url, private);
        if allowed {
            self.popup_allowlist.insert(key);
        } else {
            self.popup_allowlist.remove(&key);
        }
        if !private {
            let usual = self.config.text("privacy.popups") == "allow";
            let own = (allowed != usual).then_some(allowed);
            self.store.sites().set(url, &POPUPS, own);
        }
    }

    /// Sound off and on for every tab of the site, and for its next visits.
    pub(super) fn set_site_sound(&mut self, view: ViewId, sound: bool) {
        let Some(url) = self.view_url(view).map(str::to_string) else {
            return;
        };
        let private = self.is_private_view(view);
        if !private {
            let muted = (!sound).then_some(true);
            self.store.sites().set(&url, &MUTED, muted);
        }
        let site = origin_key(&url);
        let same = |tab: &&TabState| tab.private == private && origin_key(&tab.url) == site;
        let tabs: Vec<_> = self.browser.tabs.iter().filter(same).map(|tab| tab.id).collect();
        for tab in tabs {
            self.set_tab_muted(tab, !sound);
            if let Some(view) = self.browser.tab(tab).and_then(|tab| tab.view) {
                self.site_facts_mut(view).muted_here = !sound;
            }
        }
    }

    fn mute_for_site(&mut self, view: ViewId, url: &str) {
        let Some(tab) = self.tab_for_view(view) else {
            return;
        };
        let muted = self.store.sites().get(url, &MUTED) == Some(true);
        let facts = self.site_facts_mut(view);
        if muted != facts.muted_here {
            facts.muted_here = muted;
            self.set_tab_muted(tab, muted);
        }
    }

    pub(super) fn page_is_loading(&self, view: ViewId) -> bool {
        self.tab_for_view(view)
            .and_then(|tab| self.browser.tab(tab))
            .is_some_and(|tab| matches!(tab.navigation.load, LoadState::Loading { .. }))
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
