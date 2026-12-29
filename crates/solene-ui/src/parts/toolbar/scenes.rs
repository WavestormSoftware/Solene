//! States of the top bar for snapshots.

use solene_core::{ConfigError, LoadState};
use solene_store::{ROOT_FOLDER, Transition};

use super::SITE;
use crate::state::{
    MenuKind, SceneEntry, State, apply_sample_extensions_state, push_tab, scene_single_page,
    scene_tabs_many, scene_tabs_one,
};

pub(crate) const SCENES: &[SceneEntry] = &[
    ("address-focused", |s| focused(s)),
    ("address-suggestions", |s| suggestions(s, "wiki")),
    ("address-completion", |s| suggestions(s, "gith")),
    ("address-sum", |s| suggestions(s, "12 * 7")),
    ("address-bang", |s| suggestions(s, "!w sunset")),
    ("address-menu", |s| field_menu(s)),
    ("address-not-secure", |s| insecure(s)),
    ("address-long", |s| long(s)),
    ("menu-main", |s| menu(s, MenuKind::Main)),
    ("menu-more", |s| {
        menu(s, MenuKind::Main);
        s.parts.toolbar.more = true;
    }),
    ("menu-profile", |s| {
        s.config.toolbar.right.insert(0, "profile".to_string());
        menu(s, MenuKind::Profile);
    }),
    ("menu-extensions", |s| {
        menu(s, MenuKind::Extensions);
        apply_sample_extensions_state(s, false, false);
    }),
    ("menu-back", |s| back(s)),
    ("site-menu", |s| {
        scene_tabs_one(s);
        s.popover = Some(SITE.to_string());
    }),
    ("toolbar-full", |s| full(s)),
    ("private", |s| {
        scene_tabs_one(s);
        s.set_private_window(true);
    }),
    ("config-error", |s| {
        scene_tabs_one(s);
        s.config_error = Some(ConfigError::new(
            Some(4),
            "sidebar_width must be between 160 and 360",
        ));
    }),
    ("theme-error", |s| {
        scene_tabs_one(s);
        s.config.appearance.theme = "aurora".to_string();
        let _ = s.refresh_theme();
    }),
];

fn focused(s: &mut State) {
    scene_tabs_one(s);
    s.enter_address();
    s.pending_focus = Some("address-input".to_string());
}

/// Pages that the list can offer.
pub(super) fn some_history(s: &State) {
    let history = s.store.history();
    for (url, title, visits) in [
        (
            "https://en.wikipedia.org/wiki/Sunset",
            "Sunset — Wikipedia",
            6,
        ),
        (
            "https://en.wikipedia.org/wiki/Twilight",
            "Twilight — Wikipedia",
            3,
        ),
        ("https://github.com/", "GitHub", 9),
        (
            "https://github.com/rust-lang/rust/pulls",
            "Pull requests · rust-lang/rust",
            4,
        ),
        ("https://doc.rust-lang.org/std/", "std — Rust", 2),
    ] {
        for _ in 0..visits {
            history.record_visit(url, title, Transition::Typed);
        }
    }
    s.store.bookmarks().add(
        ROOT_FOLDER,
        None,
        "Wiktionary, the free dictionary with a rather long name for a bookmark",
        "https://en.wiktionary.org/wiki/Main_Page",
    );
}

fn suggestions(s: &mut State, text: &str) {
    scene_tabs_many(s);
    push_tab(
        s,
        "Wikivoyage",
        "https://en.wikivoyage.org/",
        false,
        LoadState::Loaded,
        false,
        false,
    );
    some_history(s);
    s.enter_address();
    s.address_edit.replace_text(text);
    s.address_edit.set_caret(text.len());
    s.on_address_typed();
    s.pending_focus = Some("address-input".to_string());
}

fn field_menu(s: &mut State) {
    focused(s);
    s.popover = Some(super::ADDRESS_MENU.to_string());
    s.parts.toolbar.menu_at = (620.0, 28.0);
}

fn insecure(s: &mut State) {
    scene_single_page(
        s,
        "Old weather station",
        "http://weather.example.org/today",
        LoadState::Loading {
            progress: Some(0.6),
        },
    );
}

fn long(s: &mut State) {
    scene_single_page(
        s,
        "A long address",
        "https://a-rather-long-subdomain.with-more-parts.some-organisation.example.co.uk/articles/2026/12/the-colour-of-evening?page=2#comments",
        LoadState::Loaded,
    );
    s.config.set("toolbar.address_shows", "full");
}

fn menu(s: &mut State, kind: MenuKind) {
    scene_tabs_one(s);
    s.toggle_menu(kind, None);
}

fn back(s: &mut State) {
    scene_tabs_one(s);
    s.parts.toolbar.places = sample_places();
    s.popover = Some("tb-back".to_string());
}

fn sample_places() -> Vec<solene_core::Place> {
    let mut trail = solene_core::Trail::internal("solene://newtab", "New Tab");
    trail.open_web("https://almanac.example/", "Almanac: sun and moon times");
    trail.moved(0, 1);
    trail.open_internal("solene://settings", "Settings");
    trail.open_web("https://almanac.example/twilight", "How twilight works");
    trail.moved(1, 2);
    trail.open_internal("solene://history", "History");
    trail.behind()
}

/// Every button there is, and extensions.
fn full(s: &mut State) {
    scene_tabs_one(s);
    apply_sample_extensions_state(s, false, false);
    let left = ["sidebar", "back", "forward", "reload", "home", "newtab"];
    let right = [
        "bookmarks",
        "history",
        "palette",
        "extensions",
        "downloads",
        "profile",
        "menu",
    ];
    s.config.toolbar.left = left.map(str::to_string).to_vec();
    s.config.toolbar.right = right.map(str::to_string).to_vec();
}
