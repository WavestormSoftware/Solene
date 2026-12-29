//! Bringing bookmarks and history along from another browser.

use std::path::PathBuf;

use rune::{El, Tx, col, row};
use solene_store::ROOT_FOLDER;
use solene_store::import::{BrowserKind, BrowserProfile, ImportReport, detect};

use super::count;
use crate::icons;
use crate::shell::{answer, on};
use crate::state::{Notice, State, read_regular_file_limited};
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, REGULAR, Tone, size, sp};

const MOST_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Ui {
    open: bool,
    /// `None` while Solene still looks.
    found: Option<Vec<BrowserProfile>>,
    chosen: usize,
    no_marks: bool,
    no_history: bool,
    busy: bool,
}

pub(super) fn open(s: &mut State, tx: &mut Tx) {
    if s.private_window {
        s.notify(Notice::new("Bookmarks aren't kept in a private window").icon(&icons::INFO));
        return;
    }
    s.parts.library.import = Ui {
        open: true,
        ..Ui::default()
    };
    tx.motion(s.motion().standard());
    // Only looks whether the profiles are there. Nothing is read yet.
    if !cfg!(test) {
        s.background(
            || match std::env::var_os("HOME") {
                Some(home) => detect(&PathBuf::from(home)),
                None => Vec::new(),
            },
            |s, found| s.parts.library.import.found = Some(found),
        );
    }
}

fn close(s: &mut State, tx: &mut Tx) {
    s.parts.library.import.open = false;
    tx.motion(s.motion().standard());
}

fn told(report: ImportReport) -> String {
    let marks = count(report.bookmarks, "bookmark", "bookmarks");
    let visits = count(report.visits, "visit", "visits");
    match (report.bookmarks, report.visits) {
        (0, 0) => "There was nothing new to import".into(),
        (_, 0) => format!("Imported {marks}"),
        (0, _) => format!("Imported {visits}"),
        _ => format!("Imported {marks} and {visits}"),
    }
}

fn start(s: &mut State, _: &mut Tx) {
    let ui = &mut s.parts.library.import;
    let Some(profile) = ui
        .found
        .as_ref()
        .and_then(|all| all.get(ui.chosen))
        .cloned()
    else {
        return;
    };
    ui.busy = true;
    let (marks, history) = (!ui.no_marks, !ui.no_history);
    let store = s.store.clone();
    s.background(
        move || {
            store
                .import_profile(&profile, marks, history)
                .map_err(|error| error.to_string())
        },
        |s, result| {
            s.parts.library.import.busy = false;
            let notice = match result {
                Ok(report) => {
                    s.parts.library.import.open = false;
                    Notice::new(told(report)).icon(&icons::CIRCLE_CHECK)
                }
                Err(why) => {
                    Notice::new(format!("The import failed: {why}")).icon(&icons::CIRCLE_ALERT)
                }
            };
            s.notify(notice);
        },
    );
}

pub(crate) fn from_file(s: &mut State, path: PathBuf) {
    // Also for a file window that was opened before.
    if s.private_window {
        return;
    }
    let store = s.store.clone();
    s.background(
        move || {
            let html = read_regular_file_limited(&path, MOST_BYTES)?;
            Ok(store.bookmarks().import_html(ROOT_FOLDER, &html))
        },
        |s, result: Result<usize, String>| {
            let notice = match result {
                Ok(bookmarks) => {
                    s.parts.library.import.open = false;
                    Notice::new(told(ImportReport {
                        bookmarks,
                        visits: 0,
                    }))
                    .icon(&icons::CIRCLE_CHECK)
                }
                Err(why) => Notice::new(format!("The file could not be read: {why}"))
                    .icon(&icons::CIRCLE_ALERT),
            };
            s.notify(notice);
        },
    );
}

fn choose_file(_: &mut State, tx: &mut Tx) {
    let options = rune::FileDialogOptions {
        title: "Choose a bookmarks file".into(),
        ..Default::default()
    }
    .filter("Bookmarks", &["html", "htm"]);
    tx.open_file(
        options,
        answer(
            |s: &mut State, chosen: rune::FileDialogResult, _: &mut Tx| match chosen {
                Ok(Some(path)) => from_file(s, path),
                Ok(None) => {}
                Err(_) => s.notify(Notice::new("The file window could not be opened")),
            },
        ),
    );
}

pub(super) fn dialog(s: &State, t: &ThemeTokens) -> Option<El> {
    let ui_state = &s.parts.library.import;
    if !ui_state.open {
        return None;
    }
    let note = |text: &str| ui::words(t, text, size::BODY, REGULAR, t.text_secondary).wrap();
    let mut body = col().w_full().gap(sp(t, 16.0));
    let found = ui_state.found.as_deref().unwrap_or_default();
    if ui_state.found.is_none() {
        body = body.child(note("Looking for other browsers."));
    } else if found.is_empty() {
        body = body.child(note(
            "No other browser was found. You can still choose a bookmarks file that a browser has exported.",
        ));
    } else {
        let mut list = col()
            .role("radiogroup")
            .label("Browser")
            .focus_group()
            .w_full()
            .gap(2.0);
        for (at, profile) in found.iter().enumerate() {
            let on_it = at == ui_state.chosen;
            let line = row()
                .key(format!("import-from-{at}"))
                .role("radio")
                .label(format!("{}, {}", profile.browser, profile.name))
                .checked(on_it)
                .w_full()
                .h(sp(t, 40.0))
                .px(sp(t, 12.0))
                .gap(sp(t, 12.0))
                .center_y()
                .press_on_return()
                .on_press(on(move |s: &mut State, _: &mut Tx| {
                    s.parts.library.import.chosen = at;
                }));
            let rest = if on_it {
                t.control_pressed
            } else {
                rune::Color::TRANSPARENT
            };
            let line = ui::pressable(t, ui::rounded(t, line, t.radius_button), rest, true)
                .child(ui::glyph(&icons::GLOBE, ui::ICON, t.text_secondary))
                .child(
                    ui::plain(t, profile.browser.clone(), size::BODY, MEDIUM, t.text).a11y_hidden(),
                )
                .child(
                    ui::plain(t, profile.name.clone(), size::BODY, REGULAR, t.text_muted)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0)
                        .a11y_hidden(),
                )
                .children(on_it.then(|| ui::glyph(&icons::CHECK, ui::ICON, t.accent)));
            list = list.child(line);
        }
        let marks = ui::switch(
            t,
            "import-bookmarks",
            "Bookmarks",
            !ui_state.no_marks,
            |s, on, _| {
                s.parts.library.import.no_marks = !on;
            },
        );
        let history = ui::switch(
            t,
            "import-history",
            "History",
            !ui_state.no_history,
            |s, on, _| {
                s.parts.library.import.no_history = !on;
            },
        );
        body = body.child(list).child(ui::group(
            t,
            [
                ui::setting_row(t, "Bookmarks", "", marks),
                ui::setting_row(t, "History", "", history),
            ],
        ));
    }
    let ready = !found.is_empty() && !ui_state.busy && !(ui_state.no_marks && ui_state.no_history);
    let file = ui::button(t, "import-file", "Choose a file", Tone::Quiet, choose_file);
    let cancel = ui::button(t, "import-cancel", "Cancel", Tone::Quiet, close);
    let name = if ui_state.busy { "Importing" } else { "Import" };
    let go = ui::button_if(t, "import-start", name, Tone::Primary, ready, start);
    Some(ui::dialog(
        t,
        "import",
        "Import from another browser",
        440.0,
        body,
        [file, cancel, go],
        close,
    ))
}

pub(super) fn scene(s: &mut State) {
    let profile = |kind, browser: &str, name: &str| BrowserProfile {
        kind,
        browser: browser.into(),
        name: name.into(),
        path: PathBuf::new(),
    };
    s.parts.library.import = Ui {
        open: true,
        found: Some(vec![
            profile(BrowserKind::Firefox, "Firefox", "default-release"),
            profile(BrowserKind::Chromium, "Chromium", "Person 1"),
        ]),
        ..Ui::default()
    };
}
