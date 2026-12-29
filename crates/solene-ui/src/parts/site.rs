//! The site panel, permission questions, page dialogs and web notifications.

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

/// What opens under the lock: a surface from `ui::`, without a place of its
/// own. The toolbar hangs it under the lock and closes it again. `None` shows
/// what the address alone can tell.
pub(crate) fn panel(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Option<El> {
    None
}
