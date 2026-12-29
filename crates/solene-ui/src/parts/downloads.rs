//! The downloads panel, the downloads page and the file dialogs.

use rune::{Cx, El, Tx};
use solene_engine::EngineEvent;

use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;

#[derive(Default)]
pub(crate) struct Ui {}

pub(crate) const SCENES: &[SceneEntry] = &[];

pub(crate) fn action(_s: &mut State, _action: &str, _tx: &mut Tx) -> bool {
    false
}

pub(crate) fn event(_s: &mut State, _event: &EngineEvent) -> bool {
    false
}

pub(crate) fn poll(_s: &mut State, _t: f64, _tx: &mut Tx) -> bool {
    false
}

pub(crate) fn page(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>, _path: &str) -> Option<El> {
    None
}

pub(crate) fn overlays(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    Vec::new()
}

/// The toolbar button. `None` leaves its place empty.
pub(crate) fn button(_s: &State, _t: &ThemeTokens) -> Option<El> {
    None
}
