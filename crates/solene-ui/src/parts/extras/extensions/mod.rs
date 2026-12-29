//! `solene://extensions`, what an extension asks, and the panels it draws in.

mod ask;
mod manager;
mod panels;
#[cfg(test)]
mod tests;

use rune::{Color, El, Tx};

use crate::state::{ExtensionActionInfo, State};
use crate::theme::ThemeTokens;

pub(super) use manager::page;
pub(crate) use panels::{sidebar_on_left, sidebar_panel};

#[derive(Default)]
pub(super) struct Ui {
    /// The extension whose details show.
    open: Option<String>,
    /// Waits for a yes before it goes.
    removing: Option<String>,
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
        panels::popup_scrim(s),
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
