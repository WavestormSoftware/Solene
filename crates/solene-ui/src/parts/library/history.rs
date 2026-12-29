//! Where you have been, by day.

use rune::{Color, El, TextEdit, Tx, col, row};
use solene_engine::EngineCommand;
use solene_services::sun::{Clock, Zone, day_label};
use solene_store::HistoryDays;

use super::{copy_item, find_field, frame, new_tab_item, open_new, site_mark, with_menu};
use crate::icons;
use crate::shell::on;
use crate::state::{State, host_of_url, run_action};
use crate::theme::ThemeTokens;
use crate::ui::{self, Item, MEDIUM, REGULAR, Tone, size, sp};

const STEP: usize = 100;

#[derive(Default)]
pub(super) struct Ui {
    pub(super) find: TextEdit,
    pub(super) shown: HistoryDays,
    limit: usize,
}

pub(super) fn load(s: &mut State) {
    s.parts.library.history.limit = STEP;
    reload(s);
}

fn reload(s: &mut State) {
    let ui = &s.parts.library.history;
    let shown = s
        .store
        .history()
        .days(ui.find.text.trim(), None, ui.limit.max(STEP));
    s.parts.library.history.shown = shown;
}

fn forget_page(s: &mut State, url: &str) {
    s.store.history().delete_url(url);
    tell_engine(s, url);
}

/// The engine colours visited links from a list of its own.
fn tell_engine(s: &mut State, url: &str) {
    let url = url.to_string();
    s.tell(|request_id| EngineCommand::HistoryRemove { request_id, url });
}

fn forget_site(s: &mut State, host: &str) {
    let urls: Vec<String> = s
        .store
        .history()
        .search(host, usize::MAX)
        .into_iter()
        .map(|page| page.url.to_string())
        .filter(|url| host_of_url(url) == host)
        .collect();
    s.store.history().delete_host(host);
    for url in urls {
        tell_engine(s, &url);
    }
}

fn line(
    s: &State,
    t: &ThemeTokens,
    clock: (Clock, &Zone),
    visit: &solene_store::HistoryVisit,
    sites: bool,
) -> El {
    let url = visit.url.to_string();
    let host = host_of_url(&url);
    let title = if visit.title.trim().is_empty() {
        url.clone()
    } else {
        visit.title.to_string()
    };
    let key = format!("visit-{}-{url}", visit.time);
    let time = clock.0.time_text(visit.time / 1000, clock.1);
    let (here, middle) = (url.clone(), url.clone());
    let base = row()
        .key(key.clone())
        .role("link")
        .label(format!("{title}, {host}, {time}"))
        .w_full()
        .h(sp(t, 40.0))
        .px(sp(t, 10.0))
        .gap(sp(t, 12.0))
        .center_y()
        .on_middle_press(on(move |s: &mut State, tx: &mut Tx| {
            open_new(s, &middle, tx)
        }))
        .on_press(on(move |s: &mut State, _: &mut Tx| {
            s.navigate_active(&here)
        }));
    let base = ui::pressable(
        t,
        ui::rounded(t, base, t.radius_button),
        Color::TRANSPARENT,
        true,
    );
    let base = base
        .child(
            ui::number(t, time, size::SMALL, REGULAR, t.text_muted)
                .min_w(sp(t, 40.0))
                .a11y_hidden(),
        )
        .child(site_mark(s, t, &title, &url))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(sp(t, 10.0))
                .center_y()
                .child(
                    ui::plain(t, title.clone(), size::BODY, MEDIUM, t.text)
                        .truncate()
                        .shrink()
                        .min_w(0.0)
                        .a11y_hidden(),
                )
                .children(sites.then(|| {
                    ui::plain(t, host.clone(), size::SMALL, REGULAR, t.text_muted)
                        .truncate()
                        .max_w(200.0)
                        .a11y_hidden()
                })),
        );
    let time = visit.time;
    with_menu(s, t, base, &key.clone(), &title, move |menu| {
        let menu = copy_item(new_tab_item(menu, &key, &url), &key, &url).line();
        let (one, all, site) = (url.clone(), url.clone(), host.clone());
        let menu = menu
            .item(
                Item::new(format!("{key}-remove"), "Remove this visit").icon(&icons::X),
                move |s, tx| {
                    s.store.history().delete_visit(&one, time);
                    if s.store.history().page(&one).is_none() {
                        tell_engine(s, &one);
                    }
                    done(s, tx);
                },
            )
            .item(
                Item::new(format!("{key}-page"), "Forget this page").icon(&icons::TRASH_2),
                move |s, tx| {
                    forget_page(s, &all);
                    done(s, tx);
                },
            );
        if host.is_empty() {
            return menu;
        }
        menu.item(
            Item::new(format!("{key}-site"), format!("Forget all of {host}"))
                .icon(&icons::TRASH_2)
                .plain()
                .danger(),
            move |s, tx| {
                forget_site(s, &site);
                done(s, tx);
            },
        )
    })
}

fn done(s: &mut State, tx: &mut Tx) {
    s.close_popover(tx);
    reload(s);
    tx.motion(s.motion().standard());
}

/// `sites`: room for the site beside the title.
pub(super) fn page(s: &State, t: &ThemeTokens, sites: bool) -> El {
    let ui_state = &s.parts.library.history;
    let zone = Zone::system();
    let clock = Clock::system();
    let now = solene_store::now() / 1000;
    let mut list = col().w_full().gap(sp(t, 24.0));
    for day in &ui_state.shown.days {
        let Some(newest) = day.visits.first() else {
            continue;
        };
        let title = day_label(newest.time / 1000, now, &zone);
        // The same page a few times in a row is one line.
        let mut lines: Vec<El> = Vec::new();
        let mut last = "";
        for visit in &day.visits {
            if last != visit.url.as_ref() {
                lines.push(line(s, t, (clock, &zone), visit, sites));
            }
            last = visit.url.as_ref();
        }
        list = list.child(
            col()
                .key(format!("history-{}", day.date))
                .w_full()
                .gap(sp(t, 8.0))
                .child(ui::section_title(t, title))
                .child(col().w_full().children(lines)),
        );
    }
    if ui_state.shown.days.is_empty() {
        let (title, note) = if !ui_state.find.text.trim().is_empty() {
            ("Nothing found", "Try a part of the title or the address.")
        } else if s.private_window {
            (
                "Nothing is kept here",
                "A private window forgets where you have been.",
            )
        } else if !s.config.on("privacy.history") {
            (
                "History is off",
                "Turn on “Remember history” under Privacy in Settings.",
            )
        } else {
            ("No history yet", "Pages you visit show up here.")
        };
        list = list.child(ui::empty_state(t, &icons::HISTORY, title, note, None));
    }
    if ui_state.shown.next.is_some() {
        list = list.child(row().w_full().center().child(ui::button(
            t,
            "history-older",
            "Show older",
            Tone::Normal,
            |s, _| {
                s.parts.library.history.limit += STEP * 3;
                reload(s);
            },
        )));
    }
    let clear = ui::button(
        t,
        "history-clear",
        "Clear browsing data",
        Tone::Normal,
        |s, tx| {
            run_action(s, "data.clear", None, tx);
        },
    );
    let find = find_field(
        t,
        "history-find",
        "Search history",
        &ui_state.find,
        |s| &mut s.parts.library.history.find,
        load,
    );
    let buttons = if s.private_window {
        vec![]
    } else {
        vec![clear]
    };
    frame(t, "history-page", "History", buttons, find, list)
}

pub(super) fn scene(s: &mut State) {
    super::scene_page(s, "history", "History");
    let now = solene_store::now();
    let visit = |minutes: i64, title: &str, url: &str| solene_store::ImportedVisit {
        url: url.into(),
        title: title.into(),
        time: now - minutes * 60_000,
        transition: solene_store::Transition::Link,
    };
    s.store.history().import(vec![
        visit(
            4,
            "Web browser",
            "https://en.wikipedia.org/wiki/Web_browser",
        ),
        visit(
            31,
            "The Rust Programming Language",
            "https://www.rust-lang.org/",
        ),
        visit(
            48,
            "Tide tables for the northern coast, week 53",
            "https://tides.example/north",
        ),
        visit(1500, "", "https://files.example/reports/2027/"),
        visit(1560, "Ferry timetable", "https://ferry.example/times"),
        visit(
            4600,
            "Bread with less work",
            "https://kitchen.example/bread",
        ),
    ]);
    load(s);
}
