//! A settings file or theme that can't be read. The last good one stays in use,
//! so one short notice tells it. The settings page shows the details for as long
//! as the mistake is there.

use std::path::Path;

use rune::Tx;

use crate::icons;
use crate::state::{Notice, State};

/// The notice about a problem that was told, by what was wrong.
#[derive(Default)]
pub(super) struct Told {
    config: Option<(String, u64)>,
    theme: Option<(String, u64)>,
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    let config = s.config_error.as_ref().map(ToString::to_string);
    if s.parts.toolbar.told.config.as_ref().map(|told| &told.0) != config.as_ref() {
        let old = s.parts.toolbar.told.config.take();
        s.parts.toolbar.told.config = tell(s, tx, old, config, config_notice);
    }
    let theme = s.theme_error.clone();
    if s.parts.toolbar.told.theme.as_ref().map(|told| &told.0) != theme.as_ref() {
        let old = s.parts.toolbar.told.theme.take();
        s.parts.toolbar.told.theme = tell(s, tx, old, theme, theme_notice);
    }
}

/// The notice about the last problem goes, whether it is solved or replaced.
fn tell(
    s: &mut State,
    tx: &mut Tx,
    old: Option<(String, u64)>,
    now: Option<String>,
    notice: fn(&State) -> Notice,
) -> Option<(String, u64)> {
    if let Some((_, id)) = old {
        s.dismiss_notice(id, tx);
    }
    // The clock of a notice starts at the next poll.
    tx.wake_after(std::time::Duration::ZERO);
    let notice = notice(s).icon(&icons::TRIANGLE_ALERT);
    let id = notice.id;
    now.map(|problem| {
        s.notify(notice);
        (problem, id)
    })
}

fn config_notice(s: &State) -> Notice {
    let line = s.config_error.as_ref().and_then(|error| error.line);
    let place = line.map_or_else(String::new, |line| format!(" on line {line}"));
    let path = s.config_store.path().to_path_buf();
    Notice::new(format!(
        "Your settings file has a mistake{place}. Solene keeps the last good settings."
    ))
    .action("Open file", move |s, _| open_file(s, &path))
}

fn theme_notice(s: &State) -> Notice {
    let name = s.config.appearance.theme.trim();
    let path = s.config_store.themes_dir().join(format!("{name}.toml"));
    if !path.is_file() {
        return Notice::new(format!("The theme \u{201c}{name}\u{201d} can't be found."))
            .action("Choose another", |s, _| {
                s.navigate_active("solene://settings/appearance")
            });
    }
    Notice::new(format!(
        "The theme \u{201c}{name}\u{201d} has a mistake. Solene keeps the last good one."
    ))
    .action("Open file", move |s, _| open_file(s, &path))
}

fn open_file(s: &mut State, path: &Path) {
    if crate::launch::open(path).is_err() {
        s.notify(
            Notice::new(format!("Couldn't open {}", path.display())).icon(&icons::TRIANGLE_ALERT),
        );
    }
}
