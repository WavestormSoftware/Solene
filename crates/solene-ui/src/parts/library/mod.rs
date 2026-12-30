//! History, bookmarks, import and clearing data.

mod bookmarks;
mod clear;
mod edit;
mod history;
mod import;
#[cfg(test)]
mod tests;

use rune::{Align, ClipboardContent, Cx, El, HasPopup, Key, ScrollSpec, Side, Tx, col, row};
use solene_engine::EngineEvent;

use crate::icons;
use crate::shell::{Shell, on, on1};
use crate::state::{Notice, SceneEntry, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, IconButton, Item, Mark, Menu, STRONG, size, sp};

pub(crate) use bookmarks::toggle_active;
#[cfg(test)]
pub(crate) use import::from_file;

#[derive(Default)]
pub(crate) struct Ui {
    history: history::Ui,
    marks: bookmarks::Ui,
    form: edit::Form,
    import: import::Ui,
    clear: clear::Ui,
    open: bool,
}

pub(crate) const SCENES: &[SceneEntry] = &[
    ("history", |s| history::scene(s)),
    ("history-empty", |s| scene_page(s, "history", "History")),
    ("bookmarks", |s| bookmarks::scene(s)),
    ("bookmarks-empty", |s| {
        scene_page(s, "bookmarks", "Bookmarks")
    }),
    ("bookmark-edit", |s| {
        bookmarks::scene(s);
        edit::scene(s);
    }),
    ("import", |s| {
        bookmarks::scene(s);
        import::scene(s);
    }),
    ("clear-data", |s| {
        history::scene(s);
        clear::scene(s);
    }),
];

fn scene_page(s: &mut State, path: &str, title: &str) {
    crate::state::reset_browser(s);
    let tab = s.browser.new_tab(format!("solene://{path}"), title);
    s.browser.active_tab = Some(tab);
    s.browser.finish_load(tab, None, None);
    s.address_focused = false;
}

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    match action {
        "history.open" => s.navigate_active("solene://history"),
        "bookmarks.open" => s.navigate_active("solene://bookmarks"),
        "bookmarks.import" => import::open(s, tx),
        "bookmark.toggle" => toggle_active(s),
        "bookmark.all" => bookmarks::keep_all(s),
        "data.clear" => clear::open(s, tx),
        _ => return false,
    }
    s.close_popover(tx);
    true
}

pub(crate) fn event(_s: &mut State, _event: &EngineEvent) -> bool {
    false
}

fn path_in_front(s: &State) -> Option<&str> {
    s.browser.active_tab()?.url.strip_prefix("solene://")
}

fn first(path: &str) -> &str {
    path.split(['/', '?', '#']).next().unwrap_or_default()
}

pub(crate) fn poll(s: &mut State, _t: f64, _tx: &mut Tx) -> bool {
    let open = path_in_front(s).is_some_and(|path| first(path) == "history");
    let was = std::mem::replace(&mut s.parts.library.open, open);
    // Once when it comes in front; after that the user's own steps change it.
    if open && !was {
        history::load(s);
    }
    open != was
}

pub(crate) fn page(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, path: &str) -> Option<El> {
    match first(path) {
        "history" => Some(history::page(s, t, cx.window_size().0 > 720.0)),
        "bookmarks" => Some(bookmarks::page(s, t, path)),
        _ => None,
    }
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    [
        edit::dialog(s, t),
        import::dialog(s, t),
        clear::dialog(s, t),
    ]
    .into_iter()
    .flatten()
    .collect()
}

// Shared by both lists

/// A page of ours: a title with buttons beside it, a search field and a list.
fn frame(t: &ThemeTokens, key: &str, title: &str, buttons: Vec<El>, find: El, list: El) -> El {
    let head = row()
        .w_full()
        .min_h(sp(t, 32.0))
        .gap(sp(t, 8.0))
        .center_y()
        .child(
            ui::words(t, title, size::TITLE, STRONG, t.text)
                .role("heading")
                .grow(1.0),
        )
        .children(buttons);
    let body = col()
        .w_full()
        .max_w(sp(t, 720.0))
        .px(sp(t, 24.0))
        .py(sp(t, 32.0))
        .gap(sp(t, 16.0))
        .child(head)
        .child(find)
        .child(list);
    col()
        .key(key.to_string())
        .role("main")
        .label(title.to_string())
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body)
}

fn find_field(
    t: &ThemeTokens,
    key: &'static str,
    name: &'static str,
    value: &rune::TextEdit,
    slot: fn(&mut State) -> &mut rune::TextEdit,
    changed: fn(&mut State),
) -> El {
    ui::search_field(
        t,
        Field::new(key, name, value).hint(name),
        slot,
        move |s, _| changed(s),
        move |s, event, _| {
            let clear = event.key == Key::Escape && !slot(s).text.is_empty();
            if clear {
                slot(s).clear();
                changed(s);
            }
            clear
        },
    )
}

fn site_mark(s: &State, t: &ThemeTokens, title: &str, url: &str) -> El {
    let host = crate::state::host_of_url(url);
    match s.site_icon(url) {
        Some(icon) => ui::favicon(t, Mark::Picture(&icon), 18.0),
        None => ui::favicon(t, Mark::Letter { title, host: &host }, 18.0),
    }
}

fn open_new(s: &mut State, url: &str, tx: &mut Tx) {
    s.close_popover(tx);
    s.open_url_in_new_tab(url);
}

/// The dots at the end of a row, with a menu that a right click opens too.
fn with_menu(
    s: &State,
    t: &ThemeTokens,
    line: El,
    key: &str,
    name: &str,
    menu: impl for<'t> Fn(Menu<'t>) -> Menu<'t>,
) -> El {
    let id = format!("{key}-menu");
    let open = s.popover.as_deref() == Some(id.as_str());
    let toggle = id.clone();
    let mut dots = IconButton::new(id.clone(), format!("More for {name}"), &icons::ELLIPSIS)
        .small()
        .color(t.text_secondary)
        .active(open)
        .build(t, move |s, tx| s.toggle_popover(&toggle, tx))
        .has_popup(HasPopup::Menu)
        .expanded(open);
    if open {
        let list = menu(Menu::new(t, format!("{id}-list")).width(232.0));
        dots = dots.portal(
            ui::ROOT,
            list.build()
                .anchored_fit(id.clone(), Side::Bottom, Align::End, 4.0)
                .origin(1.0, 0.0)
                .modal_tx(true, on(|s: &mut State, tx: &mut Tx| s.close_popover(tx))),
        );
    }
    line.child(dots).on_secondary_press(on1(
        move |s: &mut State, _: rune::PointerPress, tx: &mut Tx| {
            s.toggle_popover(&id, tx);
        },
    ))
}

fn copy_item<'t>(menu: Menu<'t>, key: &str, url: &str) -> Menu<'t> {
    let url = solene_services::extension_url::shown(url).into_owned();
    menu.item(
        Item::new(format!("{key}-copy"), "Copy address").icon(&icons::LINK),
        move |s, tx| {
            s.close_popover(tx);
            tx.copy_rich(ClipboardContent::new(url.clone()));
            s.notify(Notice::new("Address copied").icon(&icons::COPY));
        },
    )
}

fn new_tab_item<'t>(menu: Menu<'t>, key: &str, url: &str) -> Menu<'t> {
    let url = url.to_string();
    menu.item(
        Item::new(format!("{key}-tab"), "Open in new tab").icon(&icons::PLUS),
        move |s, tx| open_new(s, &url, tx),
    )
}

fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}
