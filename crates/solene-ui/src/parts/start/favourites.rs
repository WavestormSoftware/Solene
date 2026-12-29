//! What can be done with the favourites. How they look is in `tiles`.

use std::path::Path;

use rune::{Drag, FileDialogOptions, FileDialogResult, Key, KeyEvent, Phase, TextEdit, Tx};
use solene_services::omnibox::{Intent, classify, display_url};
use solene_store::Favourite;

use crate::icons;
use crate::shell::answer;
use crate::state::{Notice, State, host_of_url, is_http_or_https};

/// How far the pointer moves before a press becomes a drag.
const SLOP: f32 = 5.0;
const MOST_VISITED: usize = 4;

#[derive(Default)]
pub(crate) struct Tiles {
    /// With the point it opened at, or below what it belongs to.
    pub menu: Option<(Menu, Option<[f32; 2]>)>,
    pub form: Option<Form>,
    pub drag: Option<Held>,
    /// From the history, while there are no favourites. Name and address.
    pub offered: Vec<(String, String)>,
    /// Takes what a field still sends after its form closed.
    pub nowhere: TextEdit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Menu {
    Tile(i64),
    Page,
}

pub(crate) struct Form {
    /// `None` adds a new one.
    pub id: Option<i64>,
    pub name: TextEdit,
    pub address: TextEdit,
    pub wrong: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Held {
    pub id: i64,
    pub from: usize,
    pub to: usize,
    /// Where the pointer went down in the window. The tile moves along, so its
    /// own points say nothing.
    pub start: [f32; 2],
    pub by: [f32; 2],
    pub moving: bool,
}

fn tiles(s: &mut State) -> &mut Tiles {
    &mut s.parts.start.tiles
}

/// A short name: the title when it is one, else the host.
fn short_name(title: &str, url: &str) -> String {
    let title = title.trim();
    if !title.is_empty() && title.chars().count() <= 16 {
        return title.to_string();
    }
    let host = host_of_url(url);
    host.strip_prefix("www.").unwrap_or(&host).to_string()
}

/// Look once when the page opens; the history can be long.
pub(super) fn opened(s: &mut State) {
    let none_yet = s.store.favourites().list().is_empty();
    let offered = if none_yet && !s.private_window && s.config.on("start.favourites") {
        let sites = s.store.history().top_sites(MOST_VISITED);
        sites
            .iter()
            .filter(|site| site.visits > 1 && is_http_or_https(&site.url))
            .map(|site| (short_name(&site.title, &site.url), site.url.to_string()))
            .collect()
    } else {
        Vec::new()
    };
    *tiles(s) = Tiles {
        offered,
        ..Tiles::default()
    };
}

pub(super) fn add_offered(s: &mut State, at: usize, tx: &mut Tx) {
    if at >= tiles(s).offered.len() {
        return;
    }
    let (name, url) = tiles(s).offered.remove(at);
    s.store.favourites().add(&name, &url, None);
    tx.motion(s.motion().standard());
}

pub(super) fn open(s: &mut State, id: i64, tx: &mut Tx) {
    if let Some(entry) = find(s, id) {
        let mods = tx.mods();
        if mods.ctrl || mods.cmd {
            s.open_url_in_new_tab(&entry.url);
        } else {
            visit(s, &entry.url, tx);
        }
    }
}

pub(super) fn visit(s: &mut State, url: &str, tx: &mut Tx) {
    s.navigate_active(url);
    tx.focus("page-surface", false);
}

fn find(s: &State, id: i64) -> Option<Favourite> {
    let mut list = s.store.favourites().list().into_iter();
    list.find(|entry| entry.id == id)
}

pub(super) fn open_in_tab(s: &mut State, id: i64) {
    if let Some(entry) = find(s, id) {
        s.open_url_in_new_tab(&entry.url);
    }
}

pub(super) fn show_menu(s: &mut State, menu: Menu, at: Option<[f32; 2]>, tx: &mut Tx) {
    tiles(s).menu = Some((menu, at));
    super::search::close(s, tx);
    tx.motion(s.motion().standard());
}

pub(super) fn close_menu(s: &mut State, tx: &mut Tx) {
    if tiles(s).menu.take().is_some() {
        tx.motion(s.motion().quick());
    }
}

pub(super) fn show_form(s: &mut State, id: Option<i64>, tx: &mut Tx) {
    let entry = id.and_then(|id| find(s, id));
    let text = |value: &str| {
        let mut edit = TextEdit::default();
        edit.replace_text(value);
        edit.set_selection(0, value.len());
        edit
    };
    tiles(s).form = Some(Form {
        id: entry.as_ref().map(|entry| entry.id),
        name: text(entry.as_ref().map_or("", |entry| &entry.title)),
        address: text(entry.as_ref().map_or("", |entry| &entry.url)),
        wrong: false,
    });
    tx.focus(
        if id.is_some() {
            "favourite-name"
        } else {
            "favourite-address"
        },
        false,
    );
    tx.motion(s.motion().standard());
}

pub(super) fn close_form(s: &mut State, tx: &mut Tx) {
    if tiles(s).form.take().is_some() {
        tx.motion(s.motion().quick());
    }
}

/// The page behind typed text, when it is an address at all.
fn address(s: &State, text: &str) -> Option<String> {
    match classify(text, &s.config.search) {
        Intent::Navigate(url) if is_http_or_https(&url) => Some(url),
        _ => None,
    }
}

pub(super) fn save_form(s: &mut State, tx: &mut Tx) {
    let Some(form) = &s.parts.start.tiles.form else {
        return;
    };
    let id = form.id;
    let name = form.name.text.trim().to_string();
    let Some(url) = address(s, &form.address.text) else {
        if let Some(form) = &mut tiles(s).form {
            form.wrong = true;
        }
        tx.focus("favourite-address", false);
        return;
    };
    let title = if name.is_empty() {
        short_name("", &url)
    } else {
        name
    };
    match id.and_then(|id| find(s, id)) {
        Some(old) => {
            s.store.favourites().edit(Favourite { title, url, ..old });
        }
        None => {
            s.store.favourites().add(&title, &url, None);
        }
    }
    close_form(s, tx);
}

/// A link dropped on the page from another app.
pub(super) fn dropped(s: &mut State, text: &str, tx: &mut Tx) {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.starts_with('#'));
    let Some(url) = line.and_then(|line| address(s, line)) else {
        s.notify(Notice::new("Only links can become favourites").icon(&icons::INFO));
        return;
    };
    let title = s
        .store
        .history()
        .page(&url)
        .map(|page| page.title.to_string());
    let name = short_name(title.as_deref().unwrap_or(""), &url);
    s.store.favourites().add(&name, &url, None);
    tx.motion(s.motion().standard());
}

pub(super) fn remove(s: &mut State, id: i64, tx: &mut Tx) {
    let list = s.store.favourites().list();
    let Some(at) = list.iter().position(|entry| entry.id == id) else {
        return;
    };
    let entry = list[at].clone();
    s.store.favourites().remove(id);
    // The keyboard stays in the row.
    match list
        .get(at + 1)
        .or_else(|| at.checked_sub(1).map(|at| &list[at]))
    {
        Some(next) if tx.by_keys() => tx.focus(super::tiles::key(next.id), true),
        _ => {}
    }
    let name = if entry.title.is_empty() {
        display_url(&entry.url).text()
    } else {
        entry.title.clone()
    };
    s.notify(
        Notice::new(format!("Removed {name}"))
            .icon(&icons::TRASH_2)
            .action("Undo", move |s, tx| {
                let store = s.store.favourites();
                let id = store.add(&entry.title, &entry.url, entry.colour.as_deref());
                store.move_to(id, at);
                tx.motion(s.motion().standard());
            }),
    );
    tx.motion(s.motion().standard());
}

pub(super) fn shift(s: &mut State, id: i64, by: isize, tx: &mut Tx) {
    let list = s.store.favourites().list();
    let Some(at) = list.iter().position(|entry| entry.id == id) else {
        return;
    };
    if let Some(to) = at.checked_add_signed(by).filter(|to| *to < list.len()) {
        s.store.favourites().move_to(id, to);
        tx.motion(s.motion().standard());
    }
}

/// Change a setting of this page and keep it.
pub(super) fn set(
    s: &mut State,
    key: &str,
    value: impl Into<solene_core::settings::Value>,
    tx: &mut Tx,
) {
    let mut next = s.config.clone();
    if next.set(key, value) && !s.commit_config(next) {
        s.notify(Notice::new("The setting could not be saved").icon(&icons::INFO));
    }
    if key == "start.favourites" {
        opened_keeps_menu(s);
    }
    tx.motion(s.motion().standard());
}

/// The offers may have to appear while the menu is still open.
fn opened_keeps_menu(s: &mut State) {
    let menu = tiles(s).menu;
    opened(s);
    tiles(s).menu = menu;
}

pub(crate) fn choose_image(s: &mut State, tx: &mut Tx) {
    let old = s.config.text("start.image");
    let old = Path::new(&old);
    let options = FileDialogOptions {
        title: "Choose a background".to_string(),
        directory: old
            .parent()
            .filter(|dir| dir.is_dir())
            .map(Path::to_path_buf),
        filters: vec![(
            "Pictures".to_string(),
            ["png", "jpg", "jpeg", "webp", "gif", "avif"]
                .map(str::to_string)
                .to_vec(),
        )],
        ..FileDialogOptions::default()
    };
    tx.open_file(
        options,
        answer(
            |s: &mut State, chosen: FileDialogResult, tx: &mut Tx| match chosen {
                Ok(Some(path)) => {
                    set(s, "start.image", path.to_string_lossy().as_ref(), tx);
                    set(s, "start.background", "image", tx);
                }
                Ok(None) => {}
                Err(_) => {
                    s.notify(Notice::new("The file window could not be opened").icon(&icons::INFO));
                }
            },
        ),
    );
}

/// Keys on a focused favourite.
pub(super) fn key(s: &mut State, id: i64, event: &KeyEvent, tx: &mut Tx) -> bool {
    match event.key {
        Key::Delete | Key::Backspace => remove(s, id, tx),
        Key::Left if event.mods.shift => shift(s, id, -1, tx),
        Key::Right if event.mods.shift => shift(s, id, 1, tx),
        Key::Function(10) if event.mods.shift => {
            show_menu(s, Menu::Tile(id), None, tx);
            tx.focus("favourite-open", true);
        }
        _ => return false,
    }
    true
}

/// Move a tile by hand. `columns` and `cell` describe the grid it lies in.
pub(super) fn drag(
    s: &mut State,
    id: i64,
    (columns, cell): (usize, [f32; 2]),
    drag: &mut Drag,
    tx: &mut Tx,
) {
    let count = s.store.favourites().list().len();
    match drag.phase {
        Phase::Down => {
            let list = s.store.favourites().list();
            if let Some(from) = list.iter().position(|entry| entry.id == id) {
                tiles(s).drag = Some(Held {
                    id,
                    from,
                    to: from,
                    start: drag.window,
                    by: [0.0; 2],
                    moving: false,
                });
            }
        }
        Phase::Up => {
            let Some(held) = tiles(s).drag.take() else {
                return;
            };
            if held.moving && !drag.cancelled {
                s.store.favourites().move_to(id, held.to);
            } else if !held.moving && !drag.cancelled {
                open(s, id, tx);
            }
            tx.motion(s.motion().standard());
        }
        _ => {
            let motion = s.motion().standard();
            let Some(held) = &mut tiles(s).drag else {
                return;
            };
            held.by = [
                drag.window[0] - held.start[0],
                drag.window[1] - held.start[1],
            ];
            held.moving |= held.by[0].hypot(held.by[1]) > SLOP;
            if !held.moving {
                return;
            }
            let start = [(held.from % columns) as f32, (held.from / columns) as f32];
            let column = (start[0] + held.by[0] / cell[0]).round();
            let row = (start[1] + held.by[1] / cell[1]).round().max(0.0);
            let column = column.clamp(0.0, columns as f32 - 1.0);
            let to = (row as usize * columns + column as usize).min(count.saturating_sub(1));
            if to != held.to {
                held.to = to;
                // The others make room; the held one follows the hand.
                tx.motion(motion);
            }
        }
    }
}
