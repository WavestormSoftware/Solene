//! "Clear browsing data": what, and how far back.

use rune::{El, Tx, col};
use solene_store::ClearRange;

use crate::icons;
use crate::parts::privacy::{Forget, clear_data};
use crate::state::{Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, REGULAR, Tone, size, sp};

const RANGES: [(&str, &str, ClearRange); 5] = [
    ("hour", "The last hour", ClearRange::LastHour),
    ("day", "The last day", ClearRange::LastDay),
    ("week", "The last week", ClearRange::LastWeek),
    ("month", "The last 30 days", ClearRange::LastMonth),
    ("all", "Everything", ClearRange::All),
];

#[derive(Default)]
pub(super) struct Ui {
    open: bool,
    range: usize,
    what: Vec<Forget>,
    busy: bool,
}

pub(super) fn open(s: &mut State, tx: &mut Tx) {
    if s.private_window {
        s.notify(Notice::new("A private window clears itself when it closes").icon(&icons::INFO));
        return;
    }
    s.parts.library.clear = Ui {
        open: true,
        range: 0,
        // Settings per site were made by hand, so they stay unless asked.
        what: vec![Forget::History, Forget::Cookies, Forget::Cache],
        busy: false,
    };
    tx.motion(s.motion().standard());
}

fn close(s: &mut State, tx: &mut Tx) {
    s.close_popover(tx);
    s.parts.library.clear.open = false;
    tx.motion(s.motion().standard());
}

fn start(s: &mut State, _: &mut Tx) {
    let ui = &mut s.parts.library.clear;
    ui.busy = true;
    let what = ui.what.clone();
    let (_, _, range) = RANGES[ui.range];
    clear_data(s, &what, range, |s, result| {
        s.parts.library.clear.busy = false;
        s.parts.library.clear.open = false;
        super::history::load(s);
        s.notify(match result {
            Ok(()) => Notice::new("Browsing data cleared").icon(&icons::CIRCLE_CHECK),
            Err(error) => Notice::new(format!("Not everything was cleared: {error}"))
                .icon(&icons::CIRCLE_ALERT),
        });
    });
}

pub(super) fn dialog(s: &State, t: &ThemeTokens) -> Option<El> {
    let ui_state = &s.parts.library.clear;
    if !ui_state.open {
        return None;
    }
    let ranges = RANGES
        .iter()
        .map(|(id, name, _)| (id.to_string(), name.to_string()))
        .collect();
    let open = s.popover.as_deref() == Some("clear-range");
    let range = ui::select(
        t,
        "clear-range",
        "How far back",
        ranges,
        RANGES[ui_state.range].0,
        open,
        |s, id, _| {
            let at = RANGES.iter().position(|(one, ..)| *one == id);
            s.parts.library.clear.range = at.unwrap_or(0);
        },
    );
    let mut rows = vec![ui::setting_row(t, "How far back", "", range)];
    for kind in Forget::ALL {
        let on = ui_state.what.contains(&kind);
        let control = ui::switch(
            t,
            format!("clear-{}", kind.id()),
            kind.label(),
            on,
            move |s, on, _| {
                let what = &mut s.parts.library.clear.what;
                what.retain(|one| *one != kind);
                if on {
                    what.push(kind);
                }
            },
        );
        rows.push(ui::setting_row(t, kind.label(), "", control));
    }
    let cookies = ui_state.what.contains(&Forget::Cookies);
    let body = col()
        .w_full()
        .gap(sp(t, 12.0))
        .child(ui::group(t, rows))
        .children(cookies.then(|| {
            ui::words(
                t,
                "Clearing cookies signs you out of most sites.",
                size::SMALL,
                REGULAR,
                t.text_muted,
            )
            .wrap()
        }));
    let ready = !ui_state.what.is_empty() && !ui_state.busy;
    let cancel = ui::button(t, "clear-cancel", "Cancel", Tone::Quiet, close);
    let name = if ui_state.busy { "Clearing" } else { "Clear" };
    let go = ui::button_if(t, "clear-start", name, Tone::Danger, ready, start);
    Some(ui::dialog(
        t,
        "clear-data",
        "Clear browsing data",
        440.0,
        body,
        [cancel, go],
        close,
    ))
}

pub(super) fn scene(s: &mut State) {
    open(s, &mut Tx::default());
}
