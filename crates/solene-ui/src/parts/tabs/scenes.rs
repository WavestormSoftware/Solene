//! The states of the tab list for snapshots.

use solene_core::{LoadState, SidebarSide, TabId, TabsLayout};

use super::menu;
use crate::shell::Shell;
use crate::state::{SceneEntry, State};

pub(crate) const SCENES: &[SceneEntry] = &[
    ("tabs", |shell| tabs(shell)),
    ("tabs-top", |shell| {
        tabs(shell);
        shell.config.layout.tabs = TabsLayout::Horizontal;
    }),
    ("tabs-rail", |shell| {
        tabs(shell);
        shell.config.layout.collapsed = true;
    }),
    ("tabs-right", |shell| {
        tabs(shell);
        shell.config.layout.sidebar_side = SidebarSide::Right;
    }),
    ("tabs-collapsed-group", |shell| {
        tabs(shell);
        let group = shell.groups_here()[0].id;
        shell.toggle_group(group);
    }),
    ("tabs-picked", |shell| {
        tabs(shell);
        let ids: Vec<TabId> = shell.browser.tabs[4..7].iter().map(|tab| tab.id).collect();
        shell.select_tab(ids[0]);
        shell.parts.tabs.picked.extend(ids);
    }),
    ("tabs-menu", |shell| {
        tabs(shell);
        let id = shell.browser.tabs[4].id;
        show_menu(shell, menu::About::Tab(id), [90.0, 150.0]);
    }),
    ("tabs-group-menu", |shell| {
        tabs(shell);
        let group = shell.groups_here()[0].id;
        show_menu(shell, menu::About::Group(group), [90.0, 260.0]);
    }),
    ("tabs-space-menu", |shell| {
        tabs(shell);
        show_menu(shell, menu::About::Space, [90.0, 560.0]);
    }),
    ("tabs-question", |shell| {
        tabs(shell);
        shell.parts.tabs.question = Some(super::Question::Window);
    }),
    ("tabs-preview", |shell| {
        tabs(shell);
        pictures(shell);
        shell.parts.tabs.preview = Some(shell.browser.tabs[4].id);
    }),
    ("tabs-switcher", |shell| {
        tabs(shell);
        pictures(shell);
        let mut tx = rune::Tx::default();
        shell.begin_switch(&mut tx);
        shell.parts.tabs.switching.as_mut().unwrap().shown = true;
    }),
    ("tabs-split", |shell| {
        tabs(shell);
        let ids: Vec<TabId> = shell.browser.tabs[3..5].iter().map(|tab| tab.id).collect();
        shell.split_with(ids[0], ids[1]);
    }),
    ("tabs-rename", |shell| {
        tabs(shell);
        let group = shell.groups_here()[0].id;
        shell.rename_group(group, &mut rune::Tx::default());
    }),
    ("tabs-60", |shell| {
        tabs(shell);
        for n in 1..=50 {
            shell
                .browser
                .new_tab(format!("https://site{n}.example/"), format!("Page {n}"));
        }
        let id = shell.browser.tabs[40].id;
        shell.select_tab(id);
    }),
    ("tabs-private", |shell| {
        shell.set_private_window(true);
        shell.new_tab();
    }),
];

fn show_menu(s: &mut State, about: menu::About, at: [f32; 2]) {
    s.parts.tabs.menu = Some(menu::Open { about, at });
}

/// Drawn stand-ins for pages, for some of the tabs.
fn pictures(s: &mut State) {
    for (index, tab) in s.browser.tabs.iter().enumerate().step_by(2) {
        let tint = [(index * 37 % 90) as u8, 60, 110];
        let rgba = (0..200usize).flat_map(|y| {
            (0..320usize).flat_map(move |x| {
                let text = x > 24 && x < 250 + (y / 12 * 53) % 60 && y > 60 && y % 12 < 5;
                match (y < 40, text) {
                    (true, _) => [tint[0], tint[1], tint[2], 255],
                    (_, true) => [170, 170, 176, 255],
                    _ => [250, 250, 250, 255],
                }
            })
        });
        let picture = rune::Pixels::from_rgba(320, 200, rgba.collect());
        s.parts.tabs.pictures.insert(tab.id, picture);
    }
}

/// Pinned, loading, asleep, playing and grouped tabs next to each other.
pub(super) fn tabs(s: &mut Shell) {
    s.browser.tabs.clear();
    let pages = [
        ("https://mail.example/", "Inbox"),
        ("https://calendar.example/", "Calendar"),
        ("https://music.example/", "Evening playlist"),
        (
            "https://en.wikipedia.org/wiki/Horizon",
            "Horizon - Wikipedia",
        ),
        (
            "https://news.example/today",
            "A very long headline that never fits in a tab",
        ),
        ("https://github.com/", "GitHub"),
        ("https://docs.rs/", "Docs.rs"),
        ("https://crates.io/", "crates.io: Rust Package Registry"),
        ("https://weather.example/", "Weather"),
        ("https://maps.example/", "Maps"),
    ];
    for (url, title) in pages {
        s.browser.new_tab(url, title);
    }
    let group = s.store.groups().add("Rust", "teal");
    let ids: Vec<TabId> = s.browser.tabs.iter().map(|tab| tab.id).collect();
    for (index, tab) in s.browser.tabs.iter_mut().enumerate() {
        tab.pinned = index < 3;
        tab.group = (5..8).contains(&index).then_some(group);
        tab.view = Some(solene_core::ViewId::new(900 + index as u64));
    }
    s.browser.tabs[2].muted = true;
    s.browser.tabs[8].view = None;
    s.browser.tabs[9].navigation.load = LoadState::Loading { progress: None };
    let playing = s.browser.tabs[4].view;
    if let Some(view) = playing {
        s.page_mut(view).indicators.playing_audio = true;
    }
    s.browser.select_tab(ids[3]);
}
