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
    ("history", scene_history_page),
    ("bookmarks", scene_bookmarks_page),
    ("bookmarks-import", scene_bookmarks_import),
    ("downloads", scene_downloads_page),
    ("find", scene_find_bar),
    ("context-menu", scene_context_menu),
    ("popup-blocked", scene_popup_blocked),
    ("prompt-permission", scene_prompt_permission),
    ("prompt-auth", scene_prompt_auth),
    ("prompt-file-picker", scene_prompt_file_picker),
    ("prompt-download-path", scene_prompt_download_path),
    ("diagnostics-gpu", scene_diagnostics_gpu),
    ("diagnostics-cpu", scene_diagnostics_cpu),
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
    let _ = state.bookmarks.add(
        "https://en.wikipedia.org/wiki/Web_browser",
        "Web browser — Wikipedia",
    );
    let _ = state.bookmarks.add(
        "https://github.com/anomalyco/solene",
        "anomalyco/solene — GitHub",
    );
    let _ = state
        .bookmarks
        .add("https://docs.rs/rune", "rune — docs.rs");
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
