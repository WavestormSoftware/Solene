#![allow(unused_imports)]
//! Headless snapshot scenes.

use super::*;

pub(crate) type SceneEntry = (&'static str, fn(&mut State));

pub(crate) static SCENES: &[SceneEntry] = &[
    ("wavestorm", scene_wavestorm),
    ("sidebar-collapsed", scene_sidebar_collapsed),
    ("sidebar-right", scene_sidebar_right),
    ("sidebar-narrow", scene_sidebar_narrow),
    ("sidebar-wide", scene_sidebar_wide),
    ("tabs-one", scene_tabs_one),
    ("tabs-many", scene_tabs_many),
    ("tabs-pinned", scene_tabs_pinned),
    ("address-focused", scene_address_focused),
    ("address-suggestions", scene_address_suggestions),
    ("frameless", scene_frameless_hidden),
    ("frameless-revealed", scene_frameless_revealed),
    ("page-loaded", scene_tabs_one),
    ("page-github", scene_page_loaded_github),
    ("page-loading", scene_page_loading),
    ("page-error", scene_page_error),
    ("page-crashed", scene_page_crashed),
    ("no-page-card", scene_no_page_card),
    ("config-error", scene_config_error),
    ("dense", scene_dense),
    ("menu-main", scene_menu_main),
    ("menu-profile", scene_menu_profile),
    ("menu-extensions", scene_menu_extensions),
    ("site-menu", scene_site_menu),
    ("extensions", scene_extensions),
];

pub(crate) fn reset_browser(state: &mut State) {
    state.browser.tabs.clear();
    state.browser.active_tab = None;
    state.surfaces.clear();
    state.view_visible.clear();
    state.view_focus.clear();
    state.view_viewports.clear();
    state.view_cursors.clear();
    state.view_ime.clear();
    state.page_focused = false;
    state.page_buttons = MouseButtons::default();
    state.page_pointer_view = None;
    state.page_pointer_cancelled = false;
    state.held_page_keys.clear();
    state.shutdown_requested = false;
    state.engine_drain_pending = false;
    state.wheel_gesture_active = false;
    state.user_action_at.clear();
    state.prune_all_prompts();
}

pub(crate) fn push_tab(
    state: &mut State,
    title: &str,
    url: &str,
    pinned: bool,
    load: LoadState,
    can_back: bool,
    can_forward: bool,
) -> TabId {
    let id = state.browser.new_tab(url, title);
    if let Some(tab) = state.browser.tab_mut(id) {
        tab.title = title.to_string();
        tab.url = url.to_string();
        tab.pinned = pinned;
        tab.navigation.load = load;
        tab.navigation.can_go_back = can_back;
        tab.navigation.can_go_forward = can_forward;
    }
    id
}

pub(crate) fn scene_single_page(state: &mut State, title: &str, url: &str, load: LoadState) {
    reset_browser(state);
    let id = push_tab(state, title, url, false, load, true, false);
    state.browser.select_tab(id);
    state.menu = None;
    state.hovered_tab = None;
    state.suggestions_open = false;
    state.address_focused = false;
    state.pending_focus = None;
    state.focused_key = None;
    state.sync_address_text_now();
}

pub(crate) fn scene_wavestorm(state: &mut State) {
    state.config.appearance.theme = "wavestorm".to_string();
}

pub(crate) fn scene_sidebar_collapsed(state: &mut State) {
    state.config.layout.collapsed = true;
}

pub(crate) fn scene_sidebar_right(state: &mut State) {
    state.config.layout.sidebar_side = SidebarSide::Right;
}

pub(crate) fn scene_sidebar_narrow(state: &mut State) {
    state.config.layout.sidebar_width = 160;
}

pub(crate) fn scene_sidebar_wide(state: &mut State) {
    state.config.layout.sidebar_width = 360;
}

pub(crate) fn scene_tabs_one(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
}

pub(crate) fn scene_tabs_many(state: &mut State) {
    reset_browser(state);
    let entries: &[(&str, &str)] = &[
        (
            "Web browser — Wikipedia",
            "https://en.wikipedia.org/wiki/Web_browser",
        ),
        (
            "anomalyco/solene: A calmer browser built on Rune and Ladybird",
            "https://github.com/anomalyco/solene",
        ),
        (
            "A very long page title that keeps going and going and going — Example Domain",
            "https://example.com/articles/a-very-long-title",
        ),
        ("Hacker News", "https://news.ycombinator.com/"),
        ("docs.rs — rune 0.0.1 documentation", "https://docs.rs/rune"),
        (
            "CSS grid layout — MDN Web Docs",
            "https://developer.mozilla.org/en-US/docs/Web/CSS/CSS_grid_layout",
        ),
        ("Example Domain", "https://example.com/"),
        ("Rust Programming Language", "https://www.rust-lang.org/"),
        ("Wavestorm Software", "https://wavestorm.example/"),
        (
            "A second very long title to check that titles fade out cleanly at the edge",
            "https://example.org/a-second-very-long-title",
        ),
    ];
    let mut active = None;
    for (index, (title, url)) in entries.iter().enumerate() {
        let id = push_tab(
            state,
            title,
            url,
            false,
            LoadState::Loaded,
            index > 0,
            false,
        );
        if index == 0 {
            active = Some(id);
        }
    }
    state.browser.active_tab = active;
    state.menu = None;
    state.hovered_tab = None;
    state.suggestions_open = false;
    state.address_focused = false;
    state.sync_address_text_now();
}

pub(crate) fn scene_tabs_pinned(state: &mut State) {
    reset_browser(state);
    let wiki = push_tab(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        true,
        LoadState::Loaded,
        true,
        false,
    );
    push_tab(
        state,
        "anomalyco/solene — GitHub",
        "https://github.com/anomalyco/solene",
        true,
        LoadState::Loaded,
        true,
        false,
    );
    push_tab(
        state,
        "Example Domain",
        "https://example.com/",
        false,
        LoadState::Loaded,
        true,
        false,
    );
    push_tab(
        state,
        "MDN Web Docs",
        "https://developer.mozilla.org/",
        false,
        LoadState::Loaded,
        true,
        false,
    );
    state.browser.active_tab = Some(wiki);
    state.menu = None;
    state.hovered_tab = None;
    state.suggestions_open = false;
    state.address_focused = false;
    state.sync_address_text_now();
}

pub(crate) fn scene_address_focused(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
    state.address_focused = true;
    state.suggestions_open = false;
    state.address_edit.text = "https://en.wikipedia.org/wiki/Web_browser".to_string();
    let len = state.address_edit.text.len();
    state.address_edit.set_selection(0, len);
    state.pending_focus = Some("address-input".to_string());
    state.focused_key = None;
    let sig = state.current_address_sig();
    state.last_address_sig = Some(sig);
}

pub(crate) fn scene_address_suggestions(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
    state.address_focused = true;
    state.suggestions_open = true;
    state.selected_suggestion = 0;
    state.address_edit.text = "wiki".to_string();
    let len = state.address_edit.text.len();
    state.address_edit.set_caret(len);
    state.pending_focus = Some("address-input".to_string());
    state.focused_key = None;
}

pub(crate) fn scene_frameless_hidden(state: &mut State) {
    state.config.layout.frameless = true;
    state.frameless_revealed = false;
    state.frameless_hide_at = None;
}

pub(crate) fn scene_frameless_revealed(state: &mut State) {
    state.config.layout.frameless = true;
    state.frameless_revealed = true;
    state.frameless_hide_at = None;
}

pub(crate) fn scene_page_loading(state: &mut State) {
    scene_single_page(
        state,
        "en.wikipedia.org",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loading {
            progress: Some(0.55),
        },
    );
}

pub(crate) fn scene_page_error(state: &mut State) {
    scene_single_page(
        state,
        "unreachable.example",
        "https://unreachable.example/",
        LoadState::Failed {
            message: "ERR_NAME_NOT_RESOLVED — the host could not be reached.".to_string(),
        },
    );
}

pub(crate) fn scene_page_crashed(state: &mut State) {
    scene_single_page(
        state,
        "Example Domain",
        "https://example.com/",
        LoadState::Crashed {
            message: "The renderer process stopped unexpectedly.".to_string(),
        },
    );
}

pub(crate) fn scene_page_loaded_github(state: &mut State) {
    scene_single_page(
        state,
        "anomalyco/solene — GitHub",
        "https://github.com/anomalyco/solene",
        LoadState::Loaded,
    );
}

pub(crate) fn scene_no_page_card(state: &mut State) {
    state.config.layout.page_card = false;
}

pub(crate) fn scene_config_error(state: &mut State) {
    state.config_error = Some(ConfigError::new(
        Some(4),
        "sidebar_width must be between 160 and 360",
    ));
}

pub(crate) fn scene_dense(state: &mut State) {
    state.config.appearance.density = solene_core::Density::Compact;
}

pub(crate) fn scene_menu_main(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::Main);
}

pub(crate) fn scene_menu_profile(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::Profile);
}

pub(crate) fn scene_menu_extensions(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::Extensions);
}

pub(crate) fn scene_site_menu(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::SiteControls);
}

pub(crate) fn scene_extensions(state: &mut State) {
    scene_tabs_one(state);
    state.extensions = vec!["Shield", "Reader"];
}
