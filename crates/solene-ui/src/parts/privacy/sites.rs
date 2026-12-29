//! What a site remembers for itself: zoom, mute, pop-ups.

use std::collections::HashMap;

use solene_core::ViewId;
use solene_engine::{EngineCommand, EngineEvent};
use solene_store::sites;

use super::default_zoom;
use crate::state::{State, is_http_or_https};

#[derive(Default)]
pub(super) struct Views {
    /// The site each view was set up for.
    shown: HashMap<ViewId, Shown>,
}

#[derive(Default)]
struct Shown {
    origin: String,
    /// We muted the tab for this site, so we give the sound back after it.
    muted: bool,
    /// The user changes the zoom here. The engine reports other changes too,
    /// and those are not the user's choice.
    zooming: bool,
}

fn origin(url: &str) -> Option<String> {
    is_http_or_https(url)
        .then(|| solene_store::address::origin_of(url))
        .flatten()
}

fn page_url(s: &State, view: ViewId) -> Option<String> {
    let tab = s.browser.tab(s.tab_for_view(view)?)?;
    tab.trail.page().map(|(url, _)| url.to_string())
}

/// The user zooms this page: what the engine makes of it is for the site.
pub(crate) fn zooming(s: &mut State, view: ViewId) {
    let Some(origin) = page_url(s, view).and_then(|url| origin(&url)) else {
        return;
    };
    let shown = s.parts.privacy.views.shown.entry(view).or_default();
    if shown.origin.is_empty() {
        shown.origin = origin;
    }
    shown.zooming = true;
}

pub(super) fn event(s: &mut State, event: &EngineEvent) {
    match event {
        // The commit. Before it the view still shows the old site, and the
        // engine would give the zoom to that one.
        EngineEvent::UrlChanged { view_id, url } | EngineEvent::LoadFinished { view_id, url } => {
            visit(s, *view_id, url);
        }
        EngineEvent::ZoomChanged { view_id, zoom } => keep_zoom(s, *view_id, *zoom),
        EngineEvent::ViewClosed { view_id } | EngineEvent::Crashed { view_id, .. } => {
            s.parts.privacy.views.shown.remove(view_id);
        }
        _ => {}
    }
}

fn visit(s: &mut State, view: ViewId, url: &str) {
    let Some(origin) = origin(url) else { return };
    if s.tab_for_view(view).is_none() {
        return;
    }
    let shown = s.parts.privacy.views.shown.entry(view).or_default();
    if shown.origin == origin {
        return;
    }
    let was_muted = shown.muted;
    *shown = Shown {
        origin,
        ..Shown::default()
    };
    set_up(s, view, url, was_muted);
}

fn set_up(s: &mut State, view: ViewId, url: &str, was_muted: bool) {
    let stored = s.store.sites().get(url, &sites::ZOOM);
    let zoom = stored
        .filter(|zoom: &f64| zoom.is_finite() && (0.1..=10.0).contains(zoom))
        .unwrap_or_else(|| default_zoom(s));
    let now = s.find_zoom.zoom_by_view.get(&view).copied();
    if (now.unwrap_or_else(|| default_zoom(s)) - zoom).abs() > 0.001 {
        s.tell(|request_id| EngineCommand::SetZoom {
            request_id,
            view_id: view,
            zoom,
        });
    }
    let Some(tab) = s.tab_for_view(view) else {
        return;
    };
    let is_muted = s.browser.tab(tab).is_some_and(|tab| tab.muted);
    let mute = s.store.sites().get(url, &sites::MUTED) == Some(true);
    if mute && !is_muted {
        s.set_tab_muted(tab, true);
    } else if was_muted && !mute && is_muted {
        s.set_tab_muted(tab, false);
    }
    if let Some(shown) = s.parts.privacy.views.shown.get_mut(&view) {
        shown.muted = mute && (!is_muted || was_muted);
    }
}

/// Use the stored values again on the open pages of a site, after its panel
/// changed one.
#[allow(unused)]
pub(crate) fn refresh_site(s: &mut State, url: &str) {
    let Some(origin) = origin(url) else { return };
    let views: Vec<_> = s
        .parts
        .privacy
        .views
        .shown
        .iter()
        .filter(|(_, shown)| shown.origin == origin)
        .map(|(view, shown)| (*view, shown.muted))
        .collect();
    for (view, was_muted) in views {
        set_up(s, view, url, was_muted);
    }
}

fn keep_zoom(s: &mut State, view: ViewId, zoom: f64) {
    let private = s
        .tab_for_view(view)
        .and_then(|tab| s.browser.tab(tab))
        .is_none_or(|tab| tab.private);
    let Some(shown) = s.parts.privacy.views.shown.get(&view) else {
        return;
    };
    if !shown.zooming || private || s.private_window || !zoom.is_finite() {
        return;
    }
    let own = (zoom - default_zoom(s)).abs() > 0.001;
    s.store
        .sites()
        .set(&shown.origin, &sites::ZOOM, own.then_some(zoom));
}

/// Whether a page may open windows without a click.
pub(crate) fn popups_allowed(s: &State, opener: &str) -> bool {
    s.store
        .sites()
        .get(opener, &sites::POPUPS)
        .unwrap_or_else(|| s.config.text("privacy.popups") == "allow")
}
