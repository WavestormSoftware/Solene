//! Ad blocking, proxy, DNS and the other choices the engine has to know.
//!
//! Every window shares one engine, so what concerns the whole browser lives in
//! [`Shared`] and is sent by one window, the one that is open the longest.
//! When it closes, the next one takes over.
//!
//! The protocol has no way to set these for one site, so nothing here does:
//! autoplay, darkening light pages.

mod blocking;
mod clear;
mod external;
mod https;
mod jobs;
mod preferences;
mod proxy;
mod section;
mod sites;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use rune::{Cx, El, Tx};
use solene_engine::{EngineEvent, Preferences};

use crate::keyring::{Keyring, Memory};
use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;

pub(crate) use blocking::{
    blocking_for_site, is_on as blocks_ads, scripts_for_site, set_blocking_for_site,
    set_scripts_for_site,
};
#[cfg(test)]
pub(crate) use blocking::{set_my_rules, status, update_now};
#[allow(unused)]
pub(crate) use clear::{Forget, clear_data, on_exit};
pub(crate) use https::{before_load, continue_to_site, is_held, retry, typed, typed_address};
#[cfg(test)]
pub(crate) use jobs::finish as finish_jobs;
pub(crate) use preferences::default_zoom;
#[allow(unused)]
pub(crate) use proxy::{proxy_password, set_proxy_password};
#[allow(unused)]
pub(crate) use section::{proxy_section, settings_section};
#[allow(unused)]
pub(crate) use sites::{popups_allowed, refresh_site, zooming};

/// The same for every window.
struct Shared {
    /// Windows by age. The first one speaks for all.
    seats: BTreeSet<u32>,
    next_seat: u32,
    /// Set by [`start`]. Before it, and in most tests, nothing is sent.
    started: bool,
    left: bool,
    keyring: Arc<dyn Keyring>,
    preferences: Option<Preferences>,
    proxy: proxy::Proxy,
    blocking: blocking::Blocking,
    hosts: https::Hosts,
}

/// A window's place in line. Dropping it hands the work over.
struct Seat {
    id: u32,
    shared: Rc<RefCell<Shared>>,
}

impl Seat {
    fn take(shared: &Rc<RefCell<Shared>>) -> Self {
        let id = {
            let mut shared = shared.borrow_mut();
            shared.next_seat += 1;
            let id = shared.next_seat;
            shared.seats.insert(id);
            id
        };
        Self {
            id,
            shared: Rc::clone(shared),
        }
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        if let Ok(mut shared) = self.shared.try_borrow_mut() {
            shared.seats.remove(&self.id);
            shared.blocking.release(self.id);
        }
    }
}

pub(crate) struct Ui {
    shared: Rc<RefCell<Shared>>,
    seat: Seat,
    jobs: jobs::Jobs,
    /// Whether the theme is dark. Known once it is drawn.
    dark: Cell<Option<bool>>,
    https: https::Tabs,
    views: sites::Views,
    external: external::External,
    form: section::Form,
}

impl Default for Ui {
    fn default() -> Self {
        Self::on(Rc::new(RefCell::new(Shared {
            seats: BTreeSet::new(),
            next_seat: 0,
            started: false,
            left: false,
            keyring: Arc::new(Memory::default()),
            preferences: None,
            proxy: proxy::Proxy::default(),
            blocking: blocking::Blocking::default(),
            hosts: https::Hosts::default(),
        })))
    }
}

impl Ui {
    fn on(shared: Rc<RefCell<Shared>>) -> Self {
        Self {
            seat: Seat::take(&shared),
            shared,
            jobs: jobs::Jobs::default(),
            dark: Cell::new(None),
            https: https::Tabs::default(),
            views: sites::Views::default(),
            external: external::External::default(),
            form: section::Form::default(),
        }
    }

    /// For another window of the same browser.
    pub(crate) fn sibling(&self) -> Self {
        let new = Self::on(Rc::clone(&self.shared));
        new.dark.set(self.dark.get());
        new
    }

    /// Use the folder with filter lists and the keyring of this computer.
    /// Without this call neither is touched.
    pub(crate) fn use_computer(&mut self, filter_dir: PathBuf) {
        let mut shared = self.shared.borrow_mut();
        shared.blocking.open(filter_dir);
        shared.keyring = crate::keyring::desktop();
    }

    /// Called while drawing.
    pub(crate) fn drawn(&self, dark: bool) {
        self.dark.set(Some(dark));
    }

    /// Whether the theme is dark, whatever colors a site lends to the window.
    pub(crate) fn is_dark(&self) -> Option<bool> {
        self.dark.get()
    }

    /// Whether this window speaks for the browser.
    pub(crate) fn leads(&self) -> bool {
        self.shared.borrow().seats.first() == Some(&self.seat.id)
    }
}

pub(crate) fn keyring(s: &State) -> Arc<dyn Keyring> {
    Arc::clone(&s.parts.privacy.shared.borrow().keyring)
}

/// Runs once, before the first page loads.
pub(crate) fn start(s: &mut State) {
    s.parts.privacy.shared.borrow_mut().started = true;
    clear::at_start(s);
    sync(s);
}

/// Forget everything a site has set for itself, also on its open pages.
pub(crate) fn forget_site(s: &mut State, origin: &str) {
    s.store.sites().reset(origin);
    blocking::sync_sites(s);
    sites::refresh_site(s, origin);
}

/// Pages wait for this, so that none goes around the proxy.
pub(crate) fn is_ready(s: &State) -> bool {
    !s.parts.privacy.shared.borrow().started || proxy::is_ready(s)
}

fn sync(s: &mut State) {
    blocking::sync(s);
    preferences::sync(s);
    proxy::sync(s);
}

pub(crate) const SCENES: &[SceneEntry] = &[("external-link", external::scene)];

pub(crate) fn action(_s: &mut State, _action: &str, _tx: &mut Tx) -> bool {
    false
}

/// Runs before everything else sees the event. True ends its journey.
pub(crate) fn intercept(s: &mut State, event: &EngineEvent) -> bool {
    https::intercept(s, event)
}

pub(crate) fn event(s: &mut State, event: &EngineEvent) -> bool {
    sites::event(s, event);
    external::event(s, event)
}

pub(crate) fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    let changed = jobs::finish(s);
    https::forget_closed(s);
    section::poll(s);
    if s.parts.privacy.shared.borrow().started && s.parts.privacy.leads() {
        sync(s);
    }
    external::launch(s, tx);
    changed
}

pub(crate) fn page(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>, _path: &str) -> Option<El> {
    None
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    external::dialog(s, t).into_iter().collect()
}
