//! Downloads: where a file goes, the button with its panel, and the page.

mod dialogs;
mod list;
mod panel;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::path::Path;

use rune::{Cx, El, Tx};
use solene_engine::{DownloadChange, DownloadEntry, DownloadStatus, EngineCommand, EngineEvent};
use solene_store::DownloadState;

pub(crate) use dialogs::{ask_files, ask_path, forget_files};
pub(crate) use panel::button;

use crate::icons;
use crate::shell::Shell;
use crate::state::{Notice, SceneEntry, State};
use crate::theme::ThemeTokens;

/// The button and its panel, by their key in `State::popover`.
pub(crate) const BUTTON: &str = "tb-downloads";
/// How long the panel stays when it opened by itself.
const SHOWS: f64 = 4.0;

#[derive(Default)]
pub(crate) struct Ui {
    /// Dialogs of the desktop that wait for their turn.
    asks: VecDeque<dialogs::Ask>,
    asking: bool,
    /// Something ended since the panel was last opened.
    news: bool,
    /// A download started; the panel opens with the next poll.
    announce: bool,
    /// The panel opened by itself and goes away again.
    leaves: Option<f64>,
    hovered: bool,
    /// Finished files that are no longer on the disk.
    gone: Vec<String>,
    find: rune::TextEdit,
}

pub(crate) const SCENES: &[SceneEntry] = &[
    ("downloads", |s| list::scene(s)),
    ("downloads-empty", |s| list::scene_empty(s)),
    ("downloads-panel", |s| panel::scene(s)),
];

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    if action != "downloads.open" {
        return false;
    }
    s.close_popover(tx);
    if let Some(tab) = s.browser.active_tab_id() {
        s.navigate_tab(tab, "solene://downloads".to_string());
    }
    true
}

pub(crate) fn event(s: &mut State, event: &EngineEvent) -> bool {
    let EngineEvent::DownloadChanged { change, download } = event else {
        return false;
    };
    if *change == DownloadChange::Removed || download.is_private != s.private_window {
        return false;
    }
    if crate::parts::extras::is_taken(s, download.id) {
        return false;
    }
    let before = s.downloads.entries.get(&download.id).map(|old| old.status);
    if before.is_none() && is_running(download) && *change == DownloadChange::Added {
        let is_file = !crate::parts::extras::take_download(s, *change, download);
        s.parts.downloads.announce = is_file && s.config.on("downloads.panel");
        s.leave_page_of_download(&download.url);
    }
    let ended = matches!(
        download.status,
        DownloadStatus::Completed | DownloadStatus::Failed
    );
    // What the engine lists at the start is not news.
    if ended && before.is_some_and(|before| before != download.status) {
        finished(s, download);
    }
    false
}

fn finished(s: &mut State, download: &DownloadEntry) {
    let done = download.status == DownloadStatus::Completed;
    if !download.is_private {
        let state = if done {
            DownloadState::Finished
        } else {
            DownloadState::Interrupted
        };
        s.store.downloads().add(
            Path::new(&download.destination),
            &download.url,
            download.downloaded_size,
            state,
        );
    }
    if s.popover.as_deref() == Some(BUTTON) {
        return;
    }
    s.parts.downloads.news = true;
    let name = list::file_name(&download.destination);
    let id = download.id;
    s.notify(if done {
        let path = download.destination.clone();
        Notice::new(format!("{name} is ready"))
            .icon(&icons::CIRCLE_CHECK)
            .action("Open", move |s, tx| list::open(s, &path, tx))
    } else {
        Notice::new(format!("{name} did not download"))
            .icon(&icons::CIRCLE_ALERT)
            .action("Try again", move |s, _| {
                s.download_action(id, solene_engine::DownloadAction::Retry);
            })
    });
}

fn is_running(download: &DownloadEntry) -> bool {
    matches!(
        download.status,
        DownloadStatus::InProgress | DownloadStatus::Paused
    )
}

pub(crate) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    dialogs::poll(s, tx);
    panel::poll(s, t, tx)
}

pub(crate) fn page(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, path: &str) -> Option<El> {
    (path.split(['/', '?', '#']).next() == Some("downloads")).then(|| list::page(s, t, cx))
}

/// The page comes in front: ask the engine what it has.
pub(crate) fn shown(s: &mut State) {
    s.parts.downloads.news = false;
    list::look_for_files(s);
    s.tell(|request_id| EngineCommand::SyncDownloads { request_id });
}

pub(crate) fn overlays(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    Vec::new()
}
