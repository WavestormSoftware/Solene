//! What you do with a page: menus, pickers, find, screenshot, print, source, reader.

mod article;
mod calendar;
mod color;
mod date;
mod extras;
mod files;
mod find;
mod jobs;
mod menu;
mod menu_extensions;
mod picker;
mod print;
mod printer;
mod reader;
mod select;
mod shot;
mod source;
mod syntax;
#[cfg(test)]
mod testing;
mod zoom;

pub(crate) use extras::{darken, darkens};
pub(crate) use files::downloads as downloads_folder;

use std::collections::HashMap;

use rune::{Cx, El, TextEdit, Tx};
use solene_core::ViewId;
use solene_engine::{DateInputKind, EngineEvent};

use crate::icons;
use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;
use crate::ui;

#[derive(Default)]
pub(crate) struct Ui {
    find: find::Find,
    menu: Option<solene_engine::ContextMenuRequested>,
    zoom: zoom::Zoom,
    shot: shot::Shot,
    print: print::Print,
    jobs: jobs::Jobs,
    sources: source::Sources,
    reader: reader::Reader,
    devtools: extras::DevTools,
    /// Solene itself is dark.
    dark: std::cell::Cell<bool>,
    /// Open pickers, with where the pointer was on the page.
    pickers: HashMap<ViewId, ((f32, f32), picker::Open)>,
    /// Colors chosen since the start.
    colors: Vec<u32>,
    /// Takes an edit that arrives after its field closed.
    spare: TextEdit,
    /// Gets the keyboard once it is on screen.
    focus: Option<&'static str>,
    /// Bring the choice of a new picker in sight.
    reveal: bool,
    /// The extension whose entries the page menu shows, by its place.
    menu_group: Option<usize>,
    /// An engine event opened or closed a layer; the next poll animates it.
    moved: bool,
}

pub(crate) const SCENES: &[SceneEntry] = &[
    ("find", |s| find::scene(s, "browser", Some((2, 17)))),
    ("find-none", |s| find::scene(s, "sunsett", Some((0, 0)))),
    ("find-empty", |s| find::scene(s, "", None)),
    ("context-menu", |s| menu::scene(s, menu::Example::Link)),
    ("menu-page", |s| menu::scene(s, menu::Example::Page)),
    ("menu-image", |s| menu::scene(s, menu::Example::Image)),
    ("menu-text", |s| menu::scene(s, menu::Example::Text)),
    ("menu-edit", |s| menu::scene(s, menu::Example::Edit)),
    ("menu-media", |s| menu::scene(s, menu::Example::Media)),
    ("zoom", |s| zoom::scene(s)),
    ("print", |s| print::scene(s, &["Office_Laser", "Home"])),
    ("print-pdf", |s| print::scene(s, &[])),
    ("devtools", |s| extras::scene(s, true)),
    ("reader", |s| reader::scene(s)),
    ("reader-look", |s| {
        reader::scene(s);
        reader::scene_look(s);
    }),
    ("source", |s| source::scene(s, "")),
    ("source-find", |s| source::scene(s, "browser")),
    ("screenshot", |s| shot::scene(s, None)),
    ("screenshot-drag", |s| {
        shot::scene(s, Some([160.0, 60.0, 420.0, 240.0]))
    }),
    ("screenshot-card", |s| shot::scene_card(s, 1200, 760)),
    ("screenshot-page", |s| shot::scene_card(s, 900, 4200)),
    ("picker-select", |s| select::scene(s, false)),
    ("picker-select-long", |s| select::scene(s, true)),
    ("picker-color", |s| color::scene(s)),
    ("picker-date", |s| date::scene(s, DateInputKind::Date)),
    ("picker-month", |s| date::scene(s, DateInputKind::Month)),
    ("picker-week", |s| date::scene(s, DateInputKind::Week)),
    ("picker-time", |s| date::scene(s, DateInputKind::Time)),
    ("picker-datetime", |s| {
        date::scene(s, DateInputKind::DateTime)
    }),
];

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    match action {
        "find.open" => find::open(s, tx),
        "find.next" => find::step(s, true, tx),
        "find.prev" => find::step(s, false, tx),
        "zoom.in" => zoom::change(s, zoom::Change::In),
        "zoom.out" => zoom::change(s, zoom::Change::Out),
        "zoom.reset" => zoom::change(s, zoom::Change::Reset),
        "page.print" => print::start(s, tx),
        "page.reader" => reader::toggle(s, tx),
        "page.save" => extras::save(s, tx),
        "page.pip" => extras::picture_in_picture(s),
        "page.dark" => extras::darken(s),
        "page.devtools" => extras::open_devtools(s, tx),
        "page.source" => source::open(s, tx),
        "page.screenshot" => shot::start(s, tx),
        "page.open_in_other_browser" => s.open_in_other_browser(),
        _ => return false,
    }
    true
}

/// Zoom in as the shortcut does, for tests of other parts.
#[cfg(test)]
pub(crate) fn zoom_in(s: &mut State) {
    zoom::change(s, zoom::Change::In);
}

/// The page's own menu is up.
pub(crate) fn menu_is_open(s: &State) -> bool {
    s.parts.tools.menu.is_some()
}

pub(crate) fn event(s: &mut State, event: &EngineEvent) -> bool {
    extras::event(s, event);
    find::event(s, event)
        | menu::event(s, event)
        | zoom::event(s, event)
        | picker::event(s, event)
        | reader::event(s, event)
        | print::event(s, event)
}

pub(crate) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let changed = zoom::poll(s, t, tx);
    let changed = jobs::poll(s, tx) || changed;
    picker::poll(s, tx);
    source::poll(s, tx);
    reader::poll(s);
    print::poll(s, tx);
    if std::mem::take(&mut s.parts.tools.moved) {
        tx.motion(s.motion().standard());
        return true;
    }
    changed
}

pub(crate) fn page(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>, path: &str) -> Option<El> {
    match path.split(['/', '?']).next()? {
        "source" => Some(source::page(s, t)),
        "reader" => Some(reader::page(s, t)),
        _ => None,
    }
}

/// A page of ours whose text went away, with a way back to where it came from.
fn gone(s: &State, t: &ThemeTokens, title: &str) -> El {
    let url = s.browser.active_tab().and_then(|tab| origin(&tab.url));
    let open = url.map(|url| {
        ui::button(
            t,
            "tools-open-page",
            "Open the page",
            ui::Tone::Primary,
            move |s, _| {
                s.navigate_active(&url);
            },
        )
    });
    ui::empty_state(
        t,
        &icons::FILE_TEXT,
        title,
        "Open the page to see it again.",
        open,
    )
}

/// Whether Reader view can show the page in front.
pub(crate) fn reader_is_open(s: &State) -> bool {
    reader::is_open(s)
}

pub(crate) fn reader_available(s: &State) -> bool {
    reader::available(s)
}

/// The page that a page of ours is about.
fn origin(url: &str) -> Option<String> {
    let (_, inner) = url.split_once("?url=")?;
    let inner = unescape(inner)?;
    let web = inner.starts_with("https://") || inner.starts_with("http://");
    web.then_some(inner)
}

fn escape(url: &str) -> String {
    let mut out = String::with_capacity(url.len() + 16);
    for byte in url.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn unescape(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        rest = after;
        if first != b'%' {
            bytes.push(first);
            continue;
        }
        let digits = std::str::from_utf8(rest.get(..2)?).ok()?;
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
        rest = &rest[2..];
    }
    String::from_utf8(bytes).ok()
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    let dark = s.parts.privacy.is_dark().unwrap_or(t.dark);
    s.parts.tools.dark.set(dark);
    [
        find::overlay(s, t),
        zoom::overlay(s, t),
        shot::overlay(s, t),
        print::overlay(s, t),
        extras::overlay(s, t),
        picker::overlay(s, t),
        menu::overlay(s, t),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A layer that has the keyboard for itself: no shortcut may work behind it.
pub(crate) fn has_keyboard(s: &State) -> bool {
    s.parts.tools.menu.is_some()
        || picker::active(s).is_some()
        || shot::choosing(s)
        || print::is_open(s)
        || extras::devtools_open(s)
}

/// Close the topmost layer. `false` when nothing is open.
pub(crate) fn dismiss(s: &mut State, tx: &mut Tx) -> bool {
    if s.parts.tools.menu.is_some() {
        menu::close(s, tx);
        return true;
    }
    if picker::active(s).is_some() {
        picker::cancel(s, tx);
        return true;
    }
    if extras::devtools_open(s) {
        extras::close_devtools(s, tx);
        return true;
    }
    if print::is_open(s) {
        print::close(s, tx);
        return true;
    }
    if shot::choosing(s) {
        shot::cancel(s, tx);
        return true;
    }
    false
}

/// Where the tab in front lies in the window: x, y, width, height.
fn area(s: &State) -> [f32; 4] {
    let tab = s.browser.active_tab_id();
    tab.and_then(|tab| s.tab_rect(tab)).unwrap_or_default()
}

/// The web page in front, if it is one.
fn shown_view(s: &State) -> Option<ViewId> {
    s.browser.active_tab()?.shown_view()
}

/// Say that something didn't work.
fn problem(s: &mut State, text: impl Into<String>) {
    s.notify(crate::state::Notice::new(text).icon(&icons::CIRCLE_ALERT));
}

/// A loaded page for a scene.
pub(crate) fn scene_page(s: &mut State, view: u64) {
    crate::state::scene_single_page(
        s,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        solene_core::LoadState::Loaded,
    );
    if let Some(tab) = s.browser.active_tab_id() {
        s.browser
            .set_view(tab, Some(solene_core::ViewId::new(view)));
        s.sync_view_state();
    }
}
