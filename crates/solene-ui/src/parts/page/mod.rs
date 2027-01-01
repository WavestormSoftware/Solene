//! The page area: cards, split view, full screen, loading, errors and the
//! small things that float over a page.

mod autoscroll;
mod card;
pub(crate) mod colors;
mod frameless;
mod fullscreen;
mod layout;
mod link;
mod loading;
pub(crate) mod popup;
mod problems;
mod scenes;
mod split;
#[cfg(test)]
mod tests;
pub(crate) mod video;

use rune::{Cx, El, Tx};
use solene_core::{TabId, Value, ViewId};
use solene_engine::EngineEvent;

use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;

pub(crate) use card::{area, insets};
pub(crate) use frameless::chrome;
#[cfg(test)]
pub(crate) use layout::viewport_of;
pub(crate) use problems::{Problem, classify};

#[derive(Default)]
pub(crate) struct Ui {
    layout: layout::Layout,
    colors: colors::Colors,
    split: split::Split,
    lines: loading::Lines,
    problems: problems::Problems,
    fullscreen: fullscreen::Fullscreen,
    texts: link::Texts,
    scroller: Option<autoscroll::Scroller>,
    frameless: frameless::Frameless,
    /// The page under the pointer. Keys go to the active one.
    pub(crate) pointed: Option<TabId>,
}

impl Ui {
    /// The user pressed something in this page, which can change its colors.
    pub(crate) fn clicked(&mut self, view: ViewId) {
        self.colors.clicked(view);
    }

    pub(crate) fn forget_colors(&mut self) {
        self.colors.forget();
    }
}

pub(crate) const SCENES: &[SceneEntry] = scenes::SCENES;

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    match action {
        "split.toggle" => s.toggle_split(tx),
        "split.swap" => s.swap_split(tx),
        "split.focus" => {
            s.focus_other_half();
        }
        "layout.frameless" => {
            let on = s.config.layout.frameless;
            crate::parts::settings::set(s, "layout.frameless", Value::Bool(!on), tx);
        }
        "window.fullscreen" => {
            // F11 first leaves the page's own full screen.
            if !s.leave_page_fullscreen() {
                return false;
            }
            tx.motion(s.motion().gentle());
        }
        _ => return false,
    }
    true
}

pub(crate) fn event(s: &mut State, event: &EngineEvent) -> bool {
    problems::event(s, event);
    colors::event(s, event);
    false
}

pub(crate) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    problems::forget_closed(s);
    let mut changed = s.apply_sizes(t, tx);
    let mut shown = loading::poll(s, t, tx);
    shown |= fullscreen::poll(s, t, tx);
    shown |= autoscroll::poll(s, t, tx);
    shown |= link::poll(s, t, tx);
    if shown {
        // No input caused this, and Rune applies such changes at once.
        tx.animated();
    }
    changed |= shown;
    changed |= frameless::poll(s, t, tx);
    changed |= colors::poll(s, t, tx);
    changed
}

pub(crate) fn page(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>, _path: &str) -> Option<El> {
    None
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    let mut all = link::overlays(s, t);
    all.extend(autoscroll::mark(s, t));
    all.extend(fullscreen::hint(s, t));
    all
}
