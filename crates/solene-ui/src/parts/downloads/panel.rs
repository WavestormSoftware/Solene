//! The button in the toolbar and the panel under it.

use std::time::Duration;

use rune::{Align, El, HasPopup, Side, Tx, col, el, row};

use super::list::{self, Stage, item_row, items};
use super::{BUTTON, SHOWS};
use crate::icons;
use crate::shell::{on, on1};
use crate::state::{State, run_action};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, STRONG, Tone, size, sp};

const ROWS: usize = 5;

/// Only there when something was downloaded since the start: `None` leaves its
/// place in the toolbar empty.
pub(crate) fn button(s: &State, t: &ThemeTokens) -> Option<El> {
    let mine = |private: bool| private == s.private_window;
    let mut running = s
        .downloads
        .entries
        .values()
        .filter(|entry| mine(entry.is_private) && super::is_running(entry))
        .peekable();
    let open = s.popover.as_deref() == Some(BUTTON);
    let busy = running.peek().is_some();
    if !busy && !open && !s.downloads.entries.values().any(|e| mine(e.is_private)) {
        return None;
    }
    let (mut have, mut total, mut known, mut count) = (0, 0, true, 0);
    for entry in running {
        count += 1;
        have += entry.downloaded_size;
        total += entry.total_size.unwrap_or(0);
        known &= entry.total_size.is_some_and(|size| size > 0);
    }
    let done = (known && total > 0).then(|| (have as f64 / total as f64) as f32);
    let name = match (count, done) {
        (0, _) => "Downloads".to_string(),
        (1, Some(done)) => format!("Downloading, {:.0}%", done * 100.0),
        (1, None) => "Downloading".to_string(),
        (many, _) => format!("Downloading {many} files"),
    };
    let mut icon = IconButton::new(BUTTON, name, &icons::ARROW_DOWN)
        .on_shell(true)
        .action(s, "downloads.open")
        .active(open);
    if !busy {
        icon.icon = &icons::DOWNLOAD;
    }
    let mut button = icon
        .build(t, |s, tx| {
            s.parts.downloads.leaves = None;
            s.parts.downloads.news = false;
            list::look_for_files(s);
            s.toggle_popover(BUTTON, tx);
        })
        .has_popup(HasPopup::Dialog)
        .expanded(open);
    if busy {
        let ring = ui::progress_ring(t, 24.0, done);
        button = button.child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center()
                .child(ring),
        );
    } else if s.parts.downloads.news {
        button = button.child(
            el().absolute(ui::CONTROL - 11.0, 5.0)
                .size(6.0, 6.0)
                .radius(ui::radius(t, 3.0))
                .fill(t.accent),
        );
    }
    if open {
        let panel = panel(s, t).anchored_fit(BUTTON.to_string(), Side::Bottom, Align::End, 6.0);
        let panel = panel.origin(0.92, 0.0);
        // It must not take the keyboard when it opens by itself.
        let panel = if s.parts.downloads.leaves.is_some() {
            panel
        } else {
            panel.modal_tx(true, on(|s: &mut State, tx: &mut Tx| s.close_popover(tx)))
        };
        button = button.portal(ui::ROOT, panel);
    }
    Some(button)
}

fn panel(s: &State, t: &ThemeTokens) -> El {
    let all = items(s);
    let head = row()
        .w_full()
        .pl(sp(t, 10.0))
        .pr(sp(t, 4.0))
        .h(sp(t, 36.0))
        .center_y()
        .child(
            ui::words(t, "Downloads", size::BODY, STRONG, t.text)
                .role("heading")
                .grow(1.0),
        )
        .child(
            IconButton::new("downloads-panel-folder", "Open folder", &icons::FOLDER_OPEN)
                .small()
                .build(t, list::open_folder),
        );
    let mut body = col()
        .w(sp(t, 372.0))
        .padding(sp(t, ui::POPOVER_PAD))
        .child(head)
        .children(all.iter().take(ROWS).map(|item| item_row(t, "panel", item)));
    if all.is_empty() {
        body = body.child(row().w_full().h(sp(t, 72.0)).center().child(ui::words(
            t,
            "Files you save show up here.",
            size::BODY,
            ui::REGULAR,
            t.text_muted,
        )));
    }
    let body = body.child(
        row().w_full().pt(sp(t, 6.0)).child(
            ui::button(
                t,
                "downloads-all",
                "All downloads",
                Tone::Normal,
                |s, tx| {
                    run_action(s, "downloads.open", None, tx);
                },
            )
            .grow(1.0),
        ),
    );
    ui::popover(t, "downloads-panel", body)
        .role("dialog")
        .label("Downloads")
        .on_hover_change(on1(|s: &mut State, over: bool, _: &mut Tx| {
            s.parts.downloads.hovered = over;
        }))
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let motion = s.motion().standard();
    let ui = &mut s.parts.downloads;
    if std::mem::take(&mut ui.announce) {
        // Never over something that is already open.
        if s.popover.is_none() && s.menu.is_none() && s.window_has_focus() {
            s.popover = Some(BUTTON.to_string());
            s.parts.downloads.leaves = Some(t + SHOWS);
            tx.wake_after(Duration::from_secs_f64(SHOWS));
            tx.motion(motion);
            return true;
        }
        return false;
    }
    let Some(until) = ui.leaves else {
        return false;
    };
    if s.popover.as_deref() != Some(BUTTON) {
        s.parts.downloads.leaves = None;
        return false;
    }
    let left = if ui.hovered { 1.0 } else { until - t };
    if left > 0.0 {
        tx.wake_after(Duration::from_secs_f64(left.max(0.05)));
        return false;
    }
    ui.leaves = None;
    s.popover = None;
    tx.motion(motion);
    true
}

pub(super) fn scene(s: &mut State) {
    list::samples(s);
    s.parts.downloads.gone.clear();
    debug_assert!(items(s).iter().any(|item| item.stage == Stage::Running));
    s.popover = Some(BUTTON.to_string());
}
