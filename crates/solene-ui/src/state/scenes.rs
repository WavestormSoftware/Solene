//! Headless snapshot scenes.

use super::*;

pub(crate) type SceneEntry = (&'static str, fn(&mut crate::shell::Shell));

/// All scenes, those of the parts included.
pub(crate) fn scenes() -> &'static [SceneEntry] {
    static ALL: std::sync::OnceLock<Vec<SceneEntry>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let own = SCENES.iter().copied();
        let parts: Vec<_> = crate::parts::scenes().copied().collect();
        // A part replaces an older scene of the same name.
        own.filter(|(name, _)| parts.iter().all(|(other, _)| other != name))
            .chain(parts.iter().copied())
            .collect()
    })
}

static SCENES: &[SceneEntry] = &[
    ("wavestorm", |s| scene_wavestorm(s)),
    ("horizontal-tabs", |s| scene_horizontal_tabs(s)),
    ("layout-wide", |s| scene_layout_wide(s)),
    ("palette", |s| scene_palette(s)),
    ("settings", |s| scene_settings(s)),
    ("theme-error", |s| scene_theme_error(s)),
    ("sidebar-collapsed", |s| scene_sidebar_collapsed(s)),
    ("sidebar-right", |s| scene_sidebar_right(s)),
    ("sidebar-narrow", |s| scene_sidebar_narrow(s)),
    ("sidebar-wide", |s| scene_sidebar_wide(s)),
    ("tabs-one", |s| scene_tabs_one(s)),
    ("tabs-many", |s| scene_tabs_many(s)),
    ("tabs-pinned", |s| scene_tabs_pinned(s)),
    ("address-focused", |s| scene_address_focused(s)),
    ("address-suggestions", |s| scene_address_suggestions(s)),
    ("frameless", |s| scene_frameless_hidden(s)),
    ("frameless-revealed", |s| scene_frameless_revealed(s)),
    ("page-loaded", |s| scene_tabs_one(s)),
    ("page-github", |s| scene_page_loaded_github(s)),
    ("page-loading", |s| scene_page_loading(s)),
    ("page-error", |s| scene_page_error(s)),
    ("page-crashed", |s| scene_page_crashed(s)),
    ("no-page-card", |s| scene_no_page_card(s)),
    ("config-error", |s| scene_config_error(s)),
    ("dense", |s| scene_dense(s)),
    ("menu-main", |s| scene_menu_main(s)),
    ("menu-profile", |s| scene_menu_profile(s)),
    ("menu-extensions", |s| scene_menu_extensions(s)),
    ("site-menu", |s| scene_site_menu(s)),
    ("extensions", |s| scene_extensions(s)),
    ("extensions-manager", |s| scene_extensions_manager(s)),
    ("extensions-install-prompt", |s| {
        scene_extensions_install_prompt(s)
    }),
    ("extensions-permission-prompt", |s| {
        scene_extensions_permission_prompt(s)
    }),
    ("extensions-toolbar-popup", |s| {
        scene_extensions_toolbar_popup(s)
    }),
    ("extensions-sidebar", |s| scene_extensions_sidebar(s)),
    ("history", |s| scene_history_page(s)),
    ("bookmarks", |s| scene_bookmarks_page(s)),
    ("bookmarks-import", |s| scene_bookmarks_import(s)),
    ("downloads", |s| scene_downloads_page(s)),
    ("find", |s| scene_find_bar(s)),
    ("context-menu", |s| scene_context_menu(s)),
    ("popup-blocked", |s| scene_popup_blocked(s)),
    ("prompt-permission", |s| scene_prompt_permission(s)),
    ("prompt-auth", |s| scene_prompt_auth(s)),
    ("prompt-file-picker", |s| scene_prompt_file_picker(s)),
    ("prompt-download-path", |s| scene_prompt_download_path(s)),
    ("diagnostics-gpu", |s| scene_diagnostics_gpu(s)),
    ("diagnostics-cpu", |s| scene_diagnostics_cpu(s)),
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
) -> solene_core::TabId {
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
    apply_sample_extensions_state(state, false, false);
    state.menu = Some(MenuKind::Extensions);
}

pub(crate) fn scene_site_menu(state: &mut State) {
    scene_tabs_one(state);
    state.menu = Some(MenuKind::SiteControls);
}

fn sample_extensions_state_json(popup: bool, sidebar: bool) -> String {
    let sidebars = if sidebar {
        r#"[{"view_id":22,"owner_view_id":11,"extension_id":"reader@solene.example","window_id":1,"tab_id":101,"visible":true,"presented":true,"follows_active_tab":true,"url":"moz-extension://reader/panel.html"}]"#
    } else {
        "[]"
    };
    let sidebar_root = if sidebar {
        r#"{"view_id":22,"owner_view_id":11,"extension_id":"reader@solene.example","window_id":1,"tab_id":101,"visible":true,"presented":true,"follows_active_tab":true,"url":"moz-extension://reader/panel.html"}"#
    } else {
        "null"
    };
    let popup = if popup {
        r#"{"view_id":21,"owner_view_id":11,"extension_id":"uBlock0@raymondhill.net","width":360,"height":240,"shown":true,"title":"uBlock Origin","url":"moz-extension://ublock/popup.html"}"#
    } else {
        "null"
    };
    format!(
        r#"{{
            "allow_unsigned": false,
            "active_view": 11,
            "extensions": [
                {{
                    "id": "uBlock0@raymondhill.net",
                    "name": "uBlock Origin",
                    "version": "1.60.0",
                    "enabled": true,
                    "loaded": true,
                    "blocked": false,
                    "load_error": null,
                    "pinned": true,
                    "has_options": true,
                    "has_sidebar": false,
                    "opens_sidebar": false,
                    "private_allowed": true,
                    "private_refused": false,
                    "is_update_pending": false,
                    "permissions": [
                        {{"heading": "Permissions", "lines": ["Access your data for all websites", "Block content on any page"]}}
                    ],
                    "action": {{"title": "uBlock Origin", "badge_text": "3", "badge_background_color": [194, 77, 40, 255], "badge_text_color": [255, 255, 255, 255], "enabled": true, "opens_sidebar": false, "has_popup": true, "has_icon": true}}
                }},
                {{
                    "id": "reader@solene.example",
                    "name": "Reader Mode",
                    "version": "0.3.1",
                    "enabled": false,
                    "loaded": false,
                    "blocked": true,
                    "load_error": "Manifest V3 background service workers are not supported yet.",
                    "pinned": false,
                    "has_options": false,
                    "has_sidebar": true,
                    "opens_sidebar": true,
                    "private_allowed": false,
                    "private_refused": true,
                    "is_update_pending": false,
                    "permissions": [{{"heading": "Permissions", "lines": ["Read page content"]}}]
                }}
            ],
            "toolbar": [
                {{"extension_id": "uBlock0@raymondhill.net", "name": "uBlock Origin", "title": "uBlock Origin", "badge_text": "3", "badge_background_color": [194, 77, 40, 255], "badge_text_color": [255, 255, 255, 255], "enabled": true, "opens_sidebar": false, "has_popup": true, "has_icon": true, "pinned": true}},
                {{"extension_id": "reader@solene.example", "name": "Reader Mode", "title": "Reader Mode", "badge_text": "", "badge_background_color": null, "badge_text_color": null, "enabled": true, "opens_sidebar": true, "has_popup": false, "has_icon": false, "pinned": true}}
            ],
            "shortcuts": [{{"shortcut": "Alt+Shift+U", "extension_id": "uBlock0@raymondhill.net", "command": "toggle"}}],
            "sidebars": {sidebars},
            "sidebar": {sidebar_root},
            "popup": {popup}
        }}"#
    )
}

fn apply_sample_extensions_state(state: &mut State, popup: bool, sidebar: bool) {
    let json = sample_extensions_state_json(popup, sidebar);
    let _ = state.apply_extensions_state_json(&json);
    // Headless snapshot scenes freeze the sample state so the mock engine's
    // empty extension list response cannot replace it during --settle.
    state.extensions.started = false;
    state.extensions.refresh_dirty = false;
    state.extensions.list_request = None;
    state.extensions.frozen_for_scene = true;
}

pub(crate) fn scene_extensions(state: &mut State) {
    scene_tabs_one(state);
    apply_sample_extensions_state(state, false, false);
}

pub(crate) fn scene_extensions_manager(state: &mut State) {
    scene_single_page(
        state,
        "Extensions",
        "solene://extensions",
        LoadState::Loaded,
    );
    apply_sample_extensions_state(state, false, false);
}

pub(crate) fn scene_extensions_install_prompt(state: &mut State) {
    scene_extensions_manager(state);
    state.on_extension_install_prompt(
        7,
        r#"{
            "is_update": false,
            "title": "uBlock Origin",
            "version_line": "Version 1.60.0",
            "intro": "This extension can read and change all your data on all websites.",
            "groups": [{"heading": "Permissions", "lines": ["Access your data for all websites", "Block content on any page"]}],
            "kept_groups": [],
            "notice": "",
            "is_signed": false,
            "is_reapproval": false,
            "replaces_folder_copy": false
        }"#
        .to_string(),
    );
}

pub(crate) fn scene_extensions_permission_prompt(state: &mut State) {
    scene_extensions_manager(state);
    state.on_extension_permission_prompt(
        8,
        r#"{
            "title": "Reader Mode wants new permissions",
            "intro": "The extension needs these permissions to continue working.",
            "groups": [{"heading": "New permissions", "lines": ["Read page content", "Store unlimited data"]}]
        }"#
        .to_string(),
    );
}

pub(crate) fn scene_extensions_toolbar_popup(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
    let _ = scene_set_view(state, ViewId::new(11));
    apply_sample_extensions_state(state, true, false);
}

pub(crate) fn scene_extensions_sidebar(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
    let _ = scene_set_view(state, ViewId::new(11));
    apply_sample_extensions_state(state, false, true);
}

pub(crate) fn scene_horizontal_tabs(state: &mut State) {
    scene_tabs_many(state);
    state.config.layout.tabs = solene_core::TabsLayout::Horizontal;
}

pub(crate) fn scene_layout_wide(state: &mut State) {
    scene_tabs_many(state);
    state.config.layout.tabs = solene_core::TabsLayout::Horizontal;
    state.config.layout.sidebar_side = SidebarSide::Right;
    state.config.layout.sidebar_width = 320;
    state.config.toolbar.address_bar = solene_core::AddressBarLayout::Fill;
    state.config.appearance.theme = "wavestorm".to_string();
}

pub(crate) fn scene_palette(state: &mut State) {
    scene_tabs_one(state);
    let _ = state.palette_open();
}

pub(crate) fn scene_settings(state: &mut State) {
    scene_single_page(state, "Settings", "solene://settings", LoadState::Loaded);
}

pub(crate) fn scene_theme_error(state: &mut State) {
    scene_tabs_one(state);
    // Missing custom theme: no temp files are written for snapshot scenes.
    state.config.appearance.theme = "aurora".to_string();
    let _ = state.refresh_theme();
}

fn scene_set_view(state: &mut State, view_id: ViewId) -> solene_core::TabId {
    let tab_id = state
        .browser
        .active_tab_id()
        .unwrap_or_else(|| state.browser.tabs[0].id);
    state.browser.set_view(tab_id, Some(view_id));
    state.sync_view_state();
    tab_id
}

pub(crate) fn scene_history_page(state: &mut State) {
    scene_single_page(state, "History", "solene://history", LoadState::Loaded);
    state.session.history_page_open = true;
    state.session.history_loaded = true;
    state.session.history_pending = None;
    state.session.history_query.clear();
    state.session.history_query_edit.text.clear();
    state.session.history_entries = vec![
        solene_engine::HistoryEntry {
            url: "https://en.wikipedia.org/wiki/Web_browser".to_string(),
            title: "Web browser — Wikipedia".to_string(),
            visit_count: 12,
            last_visited_unix: 1_767_225_600,
        },
        solene_engine::HistoryEntry {
            url: "https://example.com/".to_string(),
            title: "Example Domain".to_string(),
            visit_count: 3,
            last_visited_unix: 1_767_216_000,
        },
        solene_engine::HistoryEntry {
            url: "https://rust-lang.org/".to_string(),
            title: "Rust Programming Language".to_string(),
            visit_count: 1,
            last_visited_unix: 1_767_130_000,
        },
    ];
}

pub(crate) fn scene_bookmarks_page(state: &mut State) {
    scene_single_page(state, "Bookmarks", "solene://bookmarks", LoadState::Loaded);
    state.store.bookmarks().add(
        solene_store::ROOT_FOLDER,
        None,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
    );
    state.store.bookmarks().add(
        solene_store::ROOT_FOLDER,
        None,
        "anomalyco/solene — GitHub",
        "https://github.com/anomalyco/solene",
    );
    state.store.bookmarks().add(
        solene_store::ROOT_FOLDER,
        None,
        "rune — docs.rs",
        "https://docs.rs/rune",
    );
    state.session.bookmarks_page_open = true;
}

pub(crate) fn scene_bookmarks_import(state: &mut State) {
    scene_bookmarks_page(state);
    state.session.bookmarks_import_open = true;
    state.session.bookmarks_import_edit.text = "/home/user/bookmarks.html".to_string();
    let len = state.session.bookmarks_import_edit.text.len();
    state.session.bookmarks_import_edit.set_selection(0, len);
    state.pending_focus = Some("bookmarks-import-path".to_string());
}

pub(crate) fn scene_downloads_page(state: &mut State) {
    scene_single_page(state, "Downloads", "solene://downloads", LoadState::Loaded);
    state.downloads.open = true;
    let entries = [
        solene_engine::DownloadEntry {
            id: 1,
            url: "https://example.com/report.pdf".to_string(),
            destination: "/home/user/Downloads/report.pdf".to_string(),
            status: solene_engine::DownloadStatus::InProgress,
            is_private: false,
            downloaded_size: 1_572_864,
            total_size: Some(4_294_967),
            can_resume: false,
            can_retry: false,
            waiting_to_retry: false,
            bytes_per_second: 0,
            error: None,
        },
        solene_engine::DownloadEntry {
            id: 2,
            url: "https://example.com/archive.tar.gz".to_string(),
            destination: "/home/user/Downloads/archive.tar.gz".to_string(),
            status: solene_engine::DownloadStatus::Paused,
            is_private: false,
            downloaded_size: 812_000,
            total_size: Some(2_000_000),
            can_resume: true,
            can_retry: false,
            waiting_to_retry: false,
            bytes_per_second: 0,
            error: None,
        },
        solene_engine::DownloadEntry {
            id: 3,
            url: "https://example.com/notes.txt".to_string(),
            destination: "/home/user/Downloads/notes.txt".to_string(),
            status: solene_engine::DownloadStatus::Completed,
            is_private: false,
            downloaded_size: 4_096,
            total_size: Some(4_096),
            can_resume: false,
            can_retry: false,
            waiting_to_retry: false,
            bytes_per_second: 0,
            error: None,
        },
        solene_engine::DownloadEntry {
            id: 4,
            url: "https://example.com/failed.zip".to_string(),
            destination: "/home/user/Downloads/failed.zip".to_string(),
            status: solene_engine::DownloadStatus::Failed,
            is_private: false,
            downloaded_size: 0,
            total_size: None,
            can_resume: false,
            can_retry: true,
            waiting_to_retry: false,
            bytes_per_second: 0,
            error: Some("Network error".to_string()),
        },
    ];
    for entry in entries {
        state.downloads.entries.insert(entry.id, entry);
    }
}

pub(crate) fn scene_find_bar(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
    let _ = scene_set_view(state, solene_core::ViewId::new(11));
    state.find_zoom.find_open = true;
    state.find_zoom.find_query = "browser".to_string();
    state.find_zoom.find_edit = TextEdit::new("browser");
    state.find_zoom.find_current = 0;
    state.find_zoom.find_total = Some(3);
    state
        .find_zoom
        .zoom_by_view
        .insert(solene_core::ViewId::new(11), 1.1);
}

pub(crate) fn scene_context_menu(state: &mut State) {
    scene_single_page(
        state,
        "Web browser — Wikipedia",
        "https://en.wikipedia.org/wiki/Web_browser",
        LoadState::Loaded,
    );
    let view_id = solene_core::ViewId::new(12);
    let _ = scene_set_view(state, view_id);
    state.find_zoom.context_menu = Some(solene_engine::ContextMenuRequested {
        view_id,
        kind: solene_engine::ContextMenuKind::Link,
        x: 420,
        y: 260,
        is_editable: false,
        link_url: Some("https://en.wikipedia.org/wiki/Web_browser".to_string()),
        page_url: Some("https://en.wikipedia.org/wiki/Web_browser".to_string()),
        selected_text: None,
        image_can_be_copied: false,
        image_mime_type: None,
        has_media: false,
        extension_menus_json: None,
    });
}

pub(crate) fn scene_popup_blocked(state: &mut State) {
    scene_single_page(
        state,
        "Example Domain",
        "https://example.com/",
        LoadState::Loaded,
    );
    let view_id = solene_core::ViewId::new(13);
    let _ = scene_set_view(state, view_id);
    state.on_popup_requested(
        solene_core::RequestId::new(1),
        Some(view_id),
        "https://popup.example/window".to_string(),
        true,
        true,
    );
}

pub(crate) fn scene_prompt_permission(state: &mut State) {
    scene_single_page(
        state,
        "Example Domain",
        "https://example.com/",
        LoadState::Loaded,
    );
    let view_id = solene_core::ViewId::new(14);
    let _ = scene_set_view(state, view_id);
    state.on_permission_requested(solene_engine::PermissionRequest {
        permission_id: solene_core::PermissionId::new(1),
        view_id,
        permission: solene_engine::PermissionKind::Camera,
        kind: solene_engine::PermissionPromptKind::Question,
        is_file: false,
        show_os_hint: false,
        origin: "https://example.com".to_string(),
    });
}

pub(crate) fn scene_prompt_auth(state: &mut State) {
    scene_single_page(
        state,
        "Example Domain",
        "https://example.com/",
        LoadState::Loaded,
    );
    let view_id = solene_core::ViewId::new(15);
    let _ = scene_set_view(state, view_id);
    state.on_authentication_requested(solene_engine::AuthenticationRequest {
        auth_id: solene_core::AuthId::new(1),
        view_id,
        url: "https://example.com/private/".to_string(),
        navigates_top_level: true,
    });
}

pub(crate) fn scene_prompt_file_picker(state: &mut State) {
    scene_single_page(
        state,
        "Example Domain",
        "https://example.com/upload",
        LoadState::Loaded,
    );
    let view_id = solene_core::ViewId::new(16);
    let _ = scene_set_view(state, view_id);
    state.on_file_picker_requested(solene_engine::FilePickerRequest {
        picker_id: solene_core::FilePickerId::new(1),
        view_id,
        allow_multiple: true,
        accepted_types: "image/*,.png,.jpg".to_string(),
    });
}

pub(crate) fn scene_prompt_download_path(state: &mut State) {
    scene_single_page(
        state,
        "Example Domain",
        "https://example.com/report.pdf",
        LoadState::Loaded,
    );
    state.on_download_path_requested(
        solene_core::DownloadPathId::new(1),
        "/home/user/Downloads/report.pdf".to_string(),
    );
}

pub(crate) fn scene_diagnostics_gpu(state: &mut State) {
    scene_single_page(
        state,
        "Diagnostics",
        "solene://diagnostics",
        LoadState::Loaded,
    );
    state.gpu.enabled = true;
    state.gpu.configured = true;
    state.gpu.render_node = Some((226, 128));
    state.gpu.modifiers = vec![0, 1, 2];
    state.gpu.frames_dmabuf = 1284;
    state.gpu.frames_cpu = 1;
}

pub(crate) fn scene_diagnostics_cpu(state: &mut State) {
    scene_single_page(
        state,
        "Diagnostics",
        "solene://diagnostics",
        LoadState::Loaded,
    );
    state.gpu.enabled = true;
    state.gpu.configured = true;
    state.gpu.render_node = Some((226, 128));
    state.gpu.modifiers = vec![0, 1, 2];
    state.gpu.frames_dmabuf = 1284;
    state.gpu.frames_cpu = 42;
    state
        .gpu
        .fallback_views
        .insert(solene_core::ViewId::new(21));
    state.gpu.last_error = Some("Dma-buf import failed for modifier 0".to_string());
}
