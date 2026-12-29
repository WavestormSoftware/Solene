//! Bookmarks in folders. Rows lie at computed places, so that one can be
//! dragged to a new place or into a folder while the others make room.

use rune::{Drag, El, Key, KeyEvent, Phase, TextEdit, Tx, col, el, row};
use solene_store::{Bookmark, BookmarkNode, ROOT_FOLDER};

use super::{
    copy_item, count, edit, find_field, frame, import, new_tab_item, open_new, site_mark, with_menu,
};
use crate::icons;
use crate::shell::{answer, on, on_drag, on_key};
use crate::state::{Notice, State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, Item, MEDIUM, Menu, REGULAR, Tone, size, sp};

const TALL: f32 = 44.0;
const SLOP: f32 = 4.0;
const FOUND: usize = 200;

#[derive(Default)]
pub(super) struct Ui {
    find: TextEdit,
    held: Option<Held>,
}

struct Held {
    id: i64,
    from: usize,
    to: usize,
    /// The folder under the pointer.
    into: Option<i64>,
    start: f32,
    by: f32,
    moving: bool,
}

/// The folder that `solene://bookmarks/12` shows.
fn folder_of(s: &State, path: &str) -> i64 {
    path.split('/')
        .nth(1)
        .and_then(|id| id.parse().ok())
        .filter(|&id| s.store.bookmarks().get(id).is_some_and(|b| b.is_folder()))
        .unwrap_or(ROOT_FOLDER)
}

pub(super) fn current(s: &State) -> i64 {
    super::path_in_front(s).map_or(ROOT_FOLDER, |path| folder_of(s, path))
}

fn may_change(s: &mut State) -> bool {
    if s.private_window {
        s.notify(Notice::new("Bookmarks aren't kept in a private window").icon(&icons::INFO));
    }
    !s.private_window
}

pub(crate) fn toggle_active(s: &mut State) {
    let Some(tab) = s.browser.active_tab().filter(|_| s.can_bookmark()) else {
        return;
    };
    let (title, url) = (tab.title.clone(), tab.url.clone());
    if !may_change(s) {
        return;
    }
    if let Some(old) = s.store.bookmarks().find(&url) {
        remove(s, old.id);
        return;
    }
    let id = s.store.bookmarks().add(ROOT_FOLDER, None, &title, &url);
    s.notify(
        Notice::new("Bookmark added")
            .icon(&icons::STAR)
            .action("Edit", move |s, tx| edit::open(s, id, tx)),
    );
}

pub(super) fn keep_all(s: &mut State) {
    if !may_change(s) {
        return;
    }
    let tabs: Vec<(String, String)> = s
        .browser
        .tabs
        .iter()
        .filter(|tab| !tab.url.starts_with("solene://"))
        .map(|tab| (tab.title.clone(), tab.url.clone()))
        .collect();
    if tabs.is_empty() {
        s.notify(Notice::new("There is no page to bookmark").icon(&icons::INFO));
        return;
    }
    let now = solene_store::now() / 1000;
    let zone = solene_services::sun::Zone::system();
    let name = format!(
        "Tabs of {}",
        solene_services::sun::date_text(now, now, &zone)
    );
    let marks = s.store.bookmarks();
    let folder = marks.add_folder(ROOT_FOLDER, None, &name);
    for (title, url) in &tabs {
        marks.add(folder, None, title, url);
    }
    let text = format!("{} saved in a folder", count(tabs.len(), "tab", "tabs"));
    s.notify(
        Notice::new(text)
            .icon(&icons::STAR)
            .action("Rename", move |s, tx| edit::open(s, folder, tx)),
    );
}

fn find_node(nodes: Vec<BookmarkNode>, id: i64) -> Option<BookmarkNode> {
    for node in nodes {
        if node.bookmark.id == id {
            return Some(node);
        }
        if let Some(found) = find_node(node.children, id) {
            return Some(found);
        }
    }
    None
}

fn put_back(s: &State, node: &BookmarkNode, parent: i64, index: Option<usize>) {
    let marks = s.store.bookmarks();
    match &node.bookmark.url {
        Some(url) => {
            marks.add(parent, index, &node.bookmark.title, url);
        }
        None => {
            let id = marks.add_folder(parent, index, &node.bookmark.title);
            for child in &node.children {
                put_back(s, child, id, None);
            }
        }
    }
}

/// Gone at once, with a way back for the whole folder.
pub(super) fn remove(s: &mut State, id: i64) {
    let marks = s.store.bookmarks();
    let Some(old) = marks.get(id) else { return };
    let index = marks
        .children(old.parent)
        .iter()
        .position(|one| one.id == id);
    let Some(node) = find_node(marks.tree(), id) else {
        return;
    };
    let gone = marks.remove(id);
    let text = if old.is_folder() && gone > 1 {
        format!(
            "Folder with {} removed",
            count(gone - 1, "bookmark", "bookmarks")
        )
    } else if old.is_folder() {
        "Folder removed".to_string()
    } else {
        "Bookmark removed".to_string()
    };
    s.notify(
        Notice::new(text)
            .icon(&icons::TRASH_2)
            .action("Undo", move |s, _| {
                put_back(s, &node, old.parent, index);
            }),
    );
}

fn go(s: &mut State, mark: &Bookmark) {
    match &mark.url {
        Some(url) => s.navigate_active(url),
        None => {
            s.parts.library.marks.find.clear();
            s.navigate_active(&format!("solene://bookmarks/{}", mark.id));
        }
    }
}

fn open_all(s: &mut State, folder: i64, tx: &mut Tx) {
    s.close_popover(tx);
    for mark in s.store.bookmarks().children(folder) {
        if let Some(url) = &mark.url {
            s.open_url_in_new_tab(url);
        }
    }
}

fn step(s: &mut State, id: i64, by: isize, tx: &mut Tx) {
    let marks = s.store.bookmarks();
    let Some(mark) = marks.get(id) else { return };
    let all = marks.children(mark.parent);
    let Some(at) = all.iter().position(|one| one.id == id) else {
        return;
    };
    let to = at.saturating_add_signed(by).min(all.len() - 1);
    marks.move_to(id, mark.parent, to);
    tx.motion(s.motion().standard());
}

fn drag(s: &mut State, id: i64, tall: f32, drag: &mut Drag, tx: &mut Tx) {
    let motion = s.motion().standard();
    match drag.phase {
        Phase::Down => {
            let all = s.store.bookmarks().children(current(s));
            s.parts.library.marks.held = all.iter().position(|one| one.id == id).map(|from| Held {
                id,
                from,
                to: from,
                into: None,
                start: drag.window[1],
                by: 0.0,
                moving: false,
            });
        }
        Phase::Up => {
            let Some(held) = s.parts.library.marks.held.take() else {
                return;
            };
            tx.motion(motion);
            if drag.cancelled {
                return;
            }
            let marks = s.store.bookmarks();
            let Some(mark) = marks.get(id) else { return };
            match held.into {
                _ if !held.moving => go(s, &mark),
                Some(folder) => {
                    marks.move_to(id, folder, usize::MAX);
                }
                None => {
                    marks.move_to(id, mark.parent, held.to);
                }
            }
        }
        _ => {
            let all = s.store.bookmarks().children(current(s));
            let Some(held) = &mut s.parts.library.marks.held else {
                return;
            };
            held.by = drag.window[1] - held.start;
            held.moving |= held.by.abs() > SLOP;
            if !held.moving {
                return;
            }
            let middle = held.from as f32 + held.by / tall;
            let near = middle
                .round()
                .clamp(0.0, all.len().saturating_sub(1) as f32) as usize;
            // Halfway over a folder means into it, near its edge beside it.
            let order = order(&all, held);
            let target = order.get(near).filter(|one| {
                one.is_folder() && one.id != id && (middle - near as f32).abs() < 0.3
            });
            let into = target.map(|one| one.id);
            let to = if into.is_some() { held.to } else { near };
            if (into, to) != (held.into, held.to) {
                (held.into, held.to) = (into, to);
                tx.motion(motion);
            }
        }
    }
}

/// The rows as they lie now, with the held one at its new place.
fn order(all: &[Bookmark], held: &Held) -> Vec<Bookmark> {
    let mut order = all.to_vec();
    if let Some(from) = order.iter().position(|one| one.id == held.id) {
        let one = order.remove(from);
        order.insert(held.to.min(order.len()), one);
    }
    order
}

fn line(s: &State, t: &ThemeTokens, mark: &Bookmark, tall: f32, movable: bool) -> El {
    let id = mark.id;
    let key = format!("bookmark-{id}");
    let held = s
        .parts
        .library
        .marks
        .held
        .as_ref()
        .filter(|held| held.moving);
    let in_hand = held.is_some_and(|held| held.id == id);
    let target = held.is_some_and(|held| held.into == Some(id));
    let title = if mark.title.trim().is_empty() {
        mark.url.clone().unwrap_or_default()
    } else {
        mark.title.clone()
    };
    let note = match &mark.url {
        Some(url) => host_of_url(url),
        None => {
            let inside = s.store.bookmarks().children(id).len();
            count(inside, "item", "items")
        }
    };
    let fill = if in_hand {
        t.raised
    } else if target {
        t.accent_soft
    } else {
        rune::Color::TRANSPARENT
    };
    let pressed = mark.clone();
    let base = row()
        .key(key.clone())
        .role(if mark.is_folder() { "button" } else { "link" })
        .label(format!("{title}, {note}"))
        .w_full()
        .h(tall)
        .px(sp(t, 10.0))
        .gap(sp(t, 12.0))
        .center_y();
    let mut base = ui::pressable(t, ui::rounded(t, base, t.radius_button), fill, true);
    if movable {
        base = base
            .focusable(true)
            .on_drag(on_drag(move |s, d, tx| drag(s, id, tall, d, tx)));
    } else {
        base = base.on_press(on(move |s: &mut State, _: &mut Tx| go(s, &pressed)));
    }
    if in_hand {
        base = base.box_shadow(ui::shadow(6.0, 16.0, -2.0, 0.3));
    }
    if let Some(url) = mark.url.clone() {
        base = base.on_middle_press(on(move |s: &mut State, tx: &mut Tx| open_new(s, &url, tx)));
    }
    let entered = mark.clone();
    let base = base.on_key(on_key(move |s, event: &KeyEvent, tx| {
        match event.key {
            Key::Enter if movable => go(s, &entered),
            Key::Up if event.mods.alt && movable => step(s, id, -1, tx),
            Key::Down if event.mods.alt && movable => step(s, id, 1, tx),
            Key::Delete => {
                remove(s, id);
                tx.motion(s.motion().standard());
            }
            _ => return false,
        }
        true
    }));
    let picture = match &mark.url {
        Some(url) => site_mark(s, t, &title, url),
        None => row().size(18.0, 18.0).center().child(ui::glyph(
            &icons::FOLDER,
            ui::ICON,
            t.text_secondary,
        )),
    };
    let base = base.child(picture).child(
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
            .child(
                ui::plain(t, note, size::SMALL, REGULAR, t.text_muted)
                    .truncate()
                    .max_w(220.0)
                    .a11y_hidden(),
            ),
    );
    let mark = mark.clone();
    with_menu(s, t, base, &key.clone(), &title, move |menu| {
        row_menu(menu, &key, &mark, movable)
    })
}

fn row_menu<'t>(menu: Menu<'t>, key: &str, mark: &Bookmark, movable: bool) -> Menu<'t> {
    let id = mark.id;
    let item = |part: &str, name: &str, icon| Item::new(format!("{key}-{part}"), name).icon(icon);
    let menu = match &mark.url {
        Some(url) => copy_item(new_tab_item(menu, key, url), key, url),
        None => menu.item(
            item("all", "Open all in tabs", &icons::PLUS),
            move |s, tx| open_all(s, id, tx),
        ),
    };
    let mut menu = menu
        .line()
        .item(item("edit", "Edit", &icons::PENCIL), move |s, tx| {
            s.close_popover(tx);
            edit::open(s, id, tx);
        });
    if movable {
        for (part, name, icon, by) in [
            ("up", "Move up", &icons::ARROW_UP, -1),
            ("down", "Move down", &icons::ARROW_DOWN, 1),
        ] {
            menu = menu.item(item(part, name, icon), move |s, tx| {
                s.close_popover(tx);
                step(s, id, by, tx);
            });
        }
    }
    menu.line().item(
        item("remove", "Remove", &icons::TRASH_2).danger(),
        move |s, tx| {
            s.close_popover(tx);
            remove(s, id);
        },
    )
}

/// The way from the top to here.
fn trail(s: &State, t: &ThemeTokens, folder: i64) -> Option<El> {
    let marks = s.store.bookmarks();
    let mut way = Vec::new();
    let mut at = folder;
    while at != ROOT_FOLDER && way.len() < 64 {
        let Some(one) = marks.get(at) else { break };
        at = one.parent;
        way.push(one);
    }
    if way.is_empty() {
        return None;
    }
    way.reverse();
    let mut all = row().w_full().gap(2.0).center_y().child(ui::button(
        t,
        "bookmarks-top",
        "All bookmarks",
        Tone::Quiet,
        |s, _| s.navigate_active("solene://bookmarks"),
    ));
    let last = way.len() - 1;
    for (at, one) in way.into_iter().enumerate() {
        all = all.child(ui::glyph(&icons::CHEVRON_RIGHT, 14.0, t.text_muted));
        all = all.child(if at == last {
            row()
                .px(sp(t, 10.0))
                .min_w(0.0)
                .child(ui::plain(t, one.title.clone(), size::BODY, MEDIUM, t.text).truncate())
        } else {
            ui::button(
                t,
                format!("bookmarks-in-{}", one.id),
                one.title.clone(),
                Tone::Quiet,
                move |s, _| go(s, &one),
            )
        });
    }
    Some(all)
}

pub(super) fn page(s: &State, t: &ThemeTokens, path: &str) -> El {
    let folder = folder_of(s, path);
    let query = s.parts.library.marks.find.text.trim().to_string();
    let searching = !query.is_empty();
    let marks = s.store.bookmarks();
    let all = if searching {
        marks.search(&query, FOUND)
    } else {
        marks.children(folder)
    };
    let list = if all.is_empty() {
        let (title, note) = if searching {
            ("Nothing found", "Try a part of the name or the address.")
        } else if s.private_window {
            (
                "Not in a private window",
                "Open a normal window to see your bookmarks.",
            )
        } else if folder != ROOT_FOLDER {
            ("This folder is empty", "Drag bookmarks onto it to fill it.")
        } else {
            (
                "No bookmarks yet",
                "Press the star in the address bar to keep a page.",
            )
        };
        let bring = !searching && folder == ROOT_FOLDER && !s.private_window;
        let bring = bring.then(|| {
            ui::button(
                t,
                "bookmarks-bring",
                "Import from another browser",
                Tone::Normal,
                import::open,
            )
        });
        ui::empty_state(t, &icons::STAR, title, note, bring)
    } else if searching {
        let rows = all.iter().map(|one| line(s, t, one, sp(t, TALL), false));
        col().w_full().children(rows)
    } else {
        board(s, t, &all)
    };
    let mut buttons = Vec::new();
    if !s.private_window {
        buttons.push(ui::button(
            t,
            "bookmarks-folder",
            "New folder",
            Tone::Quiet,
            |s, tx| edit::new_folder(s, current(s), tx),
        ));
        buttons.push(more(s, t));
    }
    let find = find_field(
        t,
        "bookmarks-find",
        "Search bookmarks",
        &s.parts.library.marks.find,
        |s| &mut s.parts.library.marks.find,
        |_| {},
    );
    let list = col()
        .w_full()
        .gap(sp(t, 8.0))
        .children(trail(s, t, folder).filter(|_| !searching))
        .child(list);
    frame(t, "bookmarks-page", "Bookmarks", buttons, find, list)
}

fn board(s: &State, t: &ThemeTokens, all: &[Bookmark]) -> El {
    let tall = sp(t, TALL);
    let held = s
        .parts
        .library
        .marks
        .held
        .as_ref()
        .filter(|held| held.moving);
    let order = held.map_or_else(|| all.to_vec(), |held| order(all, held));
    let place = |id: i64| order.iter().position(|one| one.id == id).unwrap_or(0);
    let mut board = el()
        .key("bookmarks-list")
        .role("list")
        .w_full()
        .h(all.len() as f32 * tall);
    // The held row comes last, so that it lies on top.
    let last = held.map(|held| held.id);
    let rows = all.iter().filter(|one| Some(one.id) != last);
    for one in rows.chain(all.iter().filter(|one| Some(one.id) == last)) {
        let y = match held.filter(|held| held.id == one.id) {
            Some(held) => held.from as f32 * tall + held.by,
            None => place(one.id) as f32 * tall,
        };
        board = board.child(
            el().key(format!("bookmark-place-{}", one.id))
                .absolute(0.0, y)
                .w_full()
                .h(tall)
                .child(line(s, t, one, tall, true)),
        );
    }
    board
}

fn more(s: &State, t: &ThemeTokens) -> El {
    with_menu(s, t, row(), "bookmarks", "bookmarks", |menu| {
        menu.item(
            Item::new("bookmarks-import", "Import from another browser").icon(&icons::DOWNLOAD),
            |s, tx| {
                s.close_popover(tx);
                import::open(s, tx);
            },
        )
        .item(
            Item::new("bookmarks-export", "Export to a file").icon(&icons::UPLOAD),
            export,
        )
    })
}

fn export(s: &mut State, tx: &mut Tx) {
    s.close_popover(tx);
    let options = rune::FileDialogOptions {
        title: "Export bookmarks".into(),
        file_name: Some("bookmarks.html".into()),
        ..Default::default()
    };
    tx.save_file(
        options,
        answer(
            |s: &mut State, chosen: rune::FileDialogResult, _: &mut Tx| {
                let path = match chosen {
                    Ok(Some(path)) => path,
                    Ok(None) => return,
                    Err(_) => {
                        s.notify(Notice::new("The file window could not be opened"));
                        return;
                    }
                };
                let html = s.store.bookmarks().export_html();
                s.notify(match std::fs::write(&path, html) {
                    Ok(()) => Notice::new("Bookmarks exported").icon(&icons::CIRCLE_CHECK),
                    Err(error) => Notice::new(format!("The file could not be written: {error}"))
                        .icon(&icons::CIRCLE_ALERT),
                });
            },
        ),
    );
}

pub(super) fn scene(s: &mut State) {
    super::scene_page(s, "bookmarks", "Bookmarks");
    let marks = s.store.bookmarks();
    let trips = marks.add_folder(ROOT_FOLDER, None, "Trips");
    marks.add(
        trips,
        None,
        "Ferry timetable",
        "https://ferry.example/times",
    );
    marks.add(trips, None, "Tide tables", "https://tides.example/north");
    marks.add_folder(ROOT_FOLDER, None, "Recipes");
    for (title, url) in [
        ("Web browser", "https://en.wikipedia.org/wiki/Web_browser"),
        (
            "The Rust Programming Language",
            "https://www.rust-lang.org/",
        ),
        (
            "Bread with less work, and a title that goes on for quite a while longer than fits",
            "https://kitchen.example/bread",
        ),
    ] {
        marks.add(ROOT_FOLDER, None, title, url);
    }
}
