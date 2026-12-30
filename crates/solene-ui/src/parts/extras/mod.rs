//! Command palette, task manager and diagnostics.

mod diagnostics;
mod extensions;
mod palette;
mod tasks;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use rune::{Cx, El, Tx};
use solene_engine::EngineEvent;

use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;

pub(crate) use extensions::{
    badge_colors, declined as extension_declined, end_quiet, forget as forget_extension, has_strip,
    is_quiet, is_taken, sidebar_on_left, sidebar_panel, strip, take_download,
};
pub(crate) use palette::is_open as palette_is_open;

#[derive(Default)]
pub(crate) struct Ui {
    extensions: extensions::Ui,
    palette: palette::Ui,
    tasks: tasks::Ui,
}

impl Ui {
    pub(crate) fn use_computer(&mut self, addon_dir: PathBuf) {
        self.extensions.use_folder(addon_dir);
    }

    /// For another window of the same browser.
    pub(crate) fn sibling(&self) -> Self {
        Self {
            extensions: self.extensions.sibling(),
            ..Self::default()
        }
    }
}

/// Runs once, before the engine is asked for its extensions.
pub(crate) fn start(s: &mut State) {
    extensions::at_start(s);
}

pub(crate) const SCENES: &[SceneEntry] = &[
    ("palette", |s| palette::scene(s, "")),
    ("palette-search", |s| palette::scene(s, "dark")),
    ("palette-empty", |s| palette::scene(s, "xyzzy")),
    ("tasks", |s| tasks::scene(s)),
    ("diagnostics", |s| s.navigate_active("solene://diagnostics")),
];

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    match action {
        "palette.open" => palette::open(s, false, tx),
        "tab.search" => palette::open(s, true, tx),
        "extensions.manage" => s.open_extensions_page(),
        "extensions.install" => extensions::install(s, tx),
        "tasks.open" => {
            s.close_popover(tx);
            s.navigate_active("solene://tasks");
        }
        _ => return false,
    }
    true
}

pub(crate) fn event(s: &mut State, event: &EngineEvent) -> bool {
    match event {
        EngineEvent::Processes { processes, .. } => tasks::arrived(s, processes),
        _ => false,
    }
}

pub(crate) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    tasks::poll(s, t, tx);
    extensions::poll(s);
    false
}

pub(crate) fn page(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>, path: &str) -> Option<El> {
    match path.split(['/', '?', '#']).next()? {
        "tasks" => Some(tasks::page(s, t)),
        "extensions" => Some(extensions::page(s, t)),
        "diagnostics" => Some(diagnostics::page(s, t)),
        _ => None,
    }
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    let mut all = extensions::overlays(s, t);
    all.extend(palette::view(s, t));
    all
}
