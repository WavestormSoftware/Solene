//! The start page: the sky, the search field and favourites.

mod backdrop;
mod favourites;
mod field;
mod frame;
mod light;
mod moment;
mod search;
mod sky;
#[cfg(test)]
mod tests;
mod tiles;
mod wave;

pub(crate) use favourites::choose_image;

use rune::{Cx, El, Tx, WakeKey};
use solene_core::TabId;
use solene_engine::EngineEvent;
use solene_services::sun;

use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;
use light::{Light, Place};
use moment::{Moment, Watch};

/// The one timer of the page: the next minute.
const MINUTE: WakeKey = WakeKey::new(0x5354_4152_5430);

#[derive(Default)]
pub(crate) struct Ui {
    watch: Watch,
    pub(crate) search: search::Search,
    pub(crate) tiles: favourites::Tiles,
    image: backdrop::Image,
    /// The tab whose field got the keyboard when it opened.
    greeted: Option<TabId>,
    /// What the page showed when it was last drawn.
    shown: Option<Shown>,
}

/// Everything on the page that the clock changes, as coarse as the eye.
#[derive(PartialEq)]
struct Shown {
    texts: [String; 3],
    light: [u32; 5],
    discs: [i32; 4],
}

impl Shown {
    fn new(s: &State, moment: &Moment) -> Self {
        let on = |key: &str, text: String| {
            if s.config.on(key) {
                text
            } else {
                String::new()
            }
        };
        let plain = s.private_window || backdrop::kind(s) != backdrop::Kind::Sky;
        let light = Light::new(&moment.sky, false);
        let place = Place::new(1920.0, 1080.0, &moment.sky);
        let still = |value: f32| if plain { 0 } else { value.round() as i32 };
        Self {
            texts: [
                on("start.clock", format!("{} {}", moment.time, moment.date)),
                on(
                    "start.daylight",
                    moment.daylight.clone().unwrap_or_default(),
                ),
                on("start.greeting", moment.greeting.to_string()),
            ],
            light: [
                light.top,
                light.middle,
                light.low,
                light.sun[0],
                light.sun[1],
            ]
            .map(|color| {
                let packed = [color.r, color.g, color.b].iter().fold(0, |sum, part| {
                    sum << 8 | (rune::color::srgb_encode(*part) * 255.0).round() as u32
                });
                if plain { 0 } else { packed }
            }),
            discs: [place.sun[0], place.sun[1], place.moon[0], place.moon[1]].map(still),
        }
    }
}

pub(crate) const SCENES: &[SceneEntry] = &[
    ("start", |s| scene(s)),
    ("new-tab", |s| scene(s)),
    ("start-favourites", |s| {
        scene(s);
        let count = std::env::var("COUNT").ok().and_then(|n| n.parse().ok());
        for (name, url) in NAMES.iter().cycle().take(count.unwrap_or(6)) {
            s.store.favourites().add(name, url, None);
        }
        s.parts.start.tiles.offered.clear();
    }),
    ("start-form", |s| {
        scene(s);
        s.parts.start.tiles.form = Some(favourites::Form {
            id: None,
            name: Default::default(),
            address: Default::default(),
            wrong: std::env::var("WRONG").is_ok(),
        });
    }),
    ("start-image", |s| {
        scene(s);
        backdrop::load_now(s);
    }),
    ("start-private", |s| {
        scene(s);
        s.set_private_window(true);
        favourites::opened(s);
    }),
    ("start-menu", |s| {
        scene(s);
        s.parts.start.tiles.menu = Some((favourites::Menu::Page, None));
    }),
    ("start-search", |s| {
        scene(s);
        let text = std::env::var("TEXT").unwrap_or_else(|_| "al".to_string());
        s.parts.start.search.edit.text = text.clone();
        s.parts.start.search.edit.set_caret(text.len());
        search::typed(s);
    }),
];

const NAMES: [(&str, &str); 6] = [
    ("Almanac", "https://almanac.example/"),
    ("Forge", "https://forge.example/"),
    ("Northern News", "https://northern.example/"),
    ("Tideline", "https://tideline.example/"),
    ("Train times and tickets", "https://rail.example/"),
    ("Kelp", "https://kelp.example/"),
];

/// A history to look at, on names that nobody owns.
fn furnish(s: &mut State) {
    use solene_store::{ImportedVisit, Transition};
    let now = solene_store::now();
    let visits = [
        (
            "https://almanac.example/evening",
            "The colour of evening",
            9,
        ),
        ("https://almanac.example/", "Almanac", 12),
        ("https://forge.example/rune", "Rune: layout and springs", 7),
        ("https://northern.example/", "Northern News", 5),
        ("https://tideline.example/", "Tideline", 4),
        ("https://maps.example/", "Maps", 3),
        (
            "https://kelp.example/alga",
            "Kelp forests and their algae",
            2,
        ),
    ];
    let visits = visits.into_iter().flat_map(|(url, title, times)| {
        (0..times).map(move |day| ImportedVisit {
            url: url.to_string(),
            title: title.to_string(),
            time: now - (day * 86_400 + 600) * 1000,
            transition: Transition::Typed,
        })
    });
    s.store.history().import(visits.collect());
}

/// `HOUR` and `DAY` (of the year) move the time of a snapshot.
fn scene(s: &mut State) {
    let read = |name: &str, or: f64| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(or)
    };
    crate::state::reset_browser(s);
    furnish(s);
    s.new_tab();
    s.address_focused = false;
    s.parts.start.greeted = s.browser.active_tab_id();
    favourites::opened(s);
    let midnight = 1_798_502_400 - 363 * 86_400 + (read("DAY", 95.0) * 86_400.0) as i64;
    s.parts.start.watch.stop_with(
        midnight + (read("HOUR", 18.9) * 3600.0) as i64 - 7200,
        sun::Place {
            latitude: 52.37,
            longitude: 4.9,
        },
        sun::Zone::fixed(7200),
        sun::Clock::H24,
    );
}

pub(crate) fn action(_s: &mut State, _action: &str, _tx: &mut Tx) -> bool {
    false
}

pub(crate) fn event(_s: &mut State, _event: &EngineEvent) -> bool {
    false
}

/// The start page is in front of the user.
fn in_front(s: &State, tx: &Tx) -> bool {
    tx.window_visible() && s.browser.active_tab().is_none_or(|tab| tab.is_new_tab())
}

/// Typing on this page always lands in a field: this one, unless the user is
/// in the address bar or in something that lies on top.
fn keep_focus(s: &mut State, tx: &mut Tx) {
    let tab = s.browser.active_tab_id();
    if s.parts.start.greeted != tab {
        s.parts.start.greeted = tab;
        s.parts.start.search.clear();
        favourites::opened(s);
    }
    let free = match tx.focused() {
        None => true,
        Some(key) => key == "page-surface",
    };
    let covered = s.menu.is_some()
        || s.popover.is_some()
        || s.parts.start.tiles.menu.is_some()
        || s.parts.start.tiles.form.is_some()
        || crate::parts::extras::palette_is_open(s)
        || s.pending_focus.is_some()
        || s.address_focused
        || crate::parts::tools::menu_is_open(s)
        || s.current_prompt().is_some()
        || s.dialogs.current_dialog().is_some();
    if free && !covered {
        tx.focus(search::FIELD, false);
    }
}

pub(crate) fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    if !in_front(s, tx) {
        s.parts.start.shown = None;
        s.parts.start.greeted = None;
        tx.cancel_wake(MINUTE);
        return false;
    }
    let opened = s.parts.start.shown.is_none();
    keep_focus(s, tx);
    let image = backdrop::tend(s, opened);
    let moment = s.parts.start.watch.moment();
    let shown = Some(Shown::new(s, &moment));
    let changed = image || !opened && s.parts.start.shown != shown;
    s.parts.start.shown = shown;
    let wait = 60 - moment.now.rem_euclid(60);
    // Keyed, so that one wake is set however often the window polls.
    tx.wake_after_key(MINUTE, std::time::Duration::from_secs(wait as u64));
    changed
}

pub(crate) fn page(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>, _path: &str) -> Option<El> {
    None
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    tiles::overlays(s, t)
}

pub(crate) use frame::view;
