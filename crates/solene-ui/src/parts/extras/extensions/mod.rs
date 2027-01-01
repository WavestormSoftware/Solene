//! `solene://extensions`, what an extension asks, and the panels it draws in.

mod ask;
mod defaults;
mod manager;
mod panels;
mod stores;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use rune::{Color, El, Tx};

use crate::state::{ExtensionActionInfo, State};
use crate::theme::ThemeTokens;

pub(super) use defaults::at_start;
pub(crate) use defaults::{declined, end_quiet, forget, is_quiet};
pub(super) use manager::page;
pub(crate) use panels::{sidebar_on_left, sidebar_panel};
pub(crate) use stores::{card as store_offer, is_taken, take_download};

#[derive(Default)]
pub(super) struct Ui {
    /// The extension whose details show.
    open: Option<String>,
    /// Waits for a yes before it goes.
    removing: Option<String>,
    /// What the store page in front has.
    offer: Option<stores::Offer>,
    /// The same for every window.
    defaults: Rc<RefCell<defaults::Defaults>>,
}

impl Ui {
    /// Use the folder for the extensions that come with Solene. Without this
    /// call none are downloaded.
    pub(super) fn use_folder(&mut self, dir: PathBuf) {
        self.defaults.borrow_mut().open(dir);
    }

    /// For another window of the same browser.
    pub(super) fn sibling(&self) -> Self {
        Self {
            defaults: Rc::clone(&self.defaults),
            ..Self::default()
        }
    }
}

pub(super) fn poll(s: &mut State) {
    defaults::poll(s);
    stores::poll(s);
}

pub(crate) fn badge_colors(action: &ExtensionActionInfo, t: &ThemeTokens) -> (Color, Color) {
    let own = |color: Option<[u8; 4]>| color.map(|[r, g, b, a]| Color::srgba_u8(r, g, b, a));
    (
        own(action.badge_background).unwrap_or(t.accent),
        own(action.badge_text_color).unwrap_or(t.accent_text),
    )
}

pub(super) fn overlays(s: &State, t: &ThemeTokens) -> Vec<El> {
    let layers = [
        panels::popup_panel(s, t),
        manager::removing(s, t),
        ask::view(s, t),
    ];
    layers.into_iter().flatten().collect()
}

pub(super) fn install(s: &mut State, tx: &mut Tx) {
    s.open_extensions_page();
    manager::choose_file(s, tx);
}
