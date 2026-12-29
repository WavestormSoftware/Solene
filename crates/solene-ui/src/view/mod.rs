//! Root view composition.

mod basics;
mod context_menu;
mod diagnostics;
pub(crate) use context_menu::menu_item_keys;
mod downloads;
mod extension_popup;
mod extensions;
mod find;
mod history;
mod menus;
mod page;
mod palette;
mod prompts;
mod settings;
mod sidebar;
mod tab_bar;
mod toolbar;
mod widgets;

use rune::{Color, Cx, El, PointerEvent, Tx, col, el, icon, row, text};
use solene_core::{SidebarSide, TabsLayout};

use crate::icons::TRIANGLE_ALERT;
use crate::shell::Shell;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::view::widgets::{radius_for, ui_font};

pub(crate) fn view(s: &State, cx: &mut Cx<Shell>) -> El {
    let t = s.tokens(cx.system_dark());
    cx.caption_color(if t.dark { Color::WHITE } else { Color::BLACK });
    cx.press_on_return();
    // Rune shows its focus ring only for keyboard focus, never after a mouse
    // press. Use the theme accent so the outline is visible in every look.
    cx.focus_ring(2.0, 2.0, t.accent);
    let (win_w, _win_h) = cx.window_size();
    let show_chrome = !s.config.layout.frameless || s.frameless_revealed;

    let mut root = col()
        .key("window")
        .role("window")
        .label("Solene")
        .w_full()
        .h_full()
        .fill(t.window_bg)
        .radius(radius_for(&t, t.radius_window))
        .clip_rounded(radius_for(&t, t.radius_window))
        .on_pointer_move_local(crate::shell::on1(
            |s: &mut State, event: PointerEvent, tx: &mut Tx| {
                s.on_pointer_move(event, tx);
            },
        ));

    if show_chrome {
        root = root.child(toolbar::toolbar(s, &t, cx, win_w));
        if let Some(error) = &s.config_error {
            root = root.child(config_banner(&t, error));
        }
        if let Some(error) = &s.theme_error {
            root = root.child(theme_banner(&t, error));
        }
        root = root.child(main_content(s, &t, cx));
        if s.suggestions_open {
            root = root.child(toolbar::suggestions_panel(s, &t, cx, win_w));
        }
        if s.menu.is_some() {
            root = root.child(menus::menu_scrim(&t));
            root = root.child(menus::menu_panel(s, &t));
        }
    } else {
        root = root.child(page::page_area(s, &t, cx));
    }
    if let Some(find_bar) = find::find_bar(s, &t, cx, win_w) {
        root = root.child(find_bar);
    }
    if let Some(menu) = context_menu::overlay(s, &t, cx) {
        root = root.child(menu);
    }
    if let Some(scrim) = extension_popup::popup_scrim(s, &t) {
        root = root.child(scrim);
    }
    if let Some(panel) = extension_popup::popup_panel(s, &t) {
        root = root.child(panel);
    }
    if let Some(notice) = extensions::notice(s, &t, win_w) {
        root = root.child(notice);
    }
    if let Some(overlay) = palette::overlay(s, &t, cx) {
        root = root.child(overlay);
    }
    if let Some(notice) = prompts::notices(s, &t, cx) {
        root = root.child(notice);
    }
    if let Some(overlay) = basics::overlay(s, &t, cx) {
        root = root.child(overlay);
    }
    // The shared prompt overlay is above page chrome so no page can cover it.
    if let Some(overlay) = prompts::overlay(s, &t, cx) {
        root = root.child(overlay);
    }
    // Extension install and permission prompts are the topmost layer.
    if let Some(overlay) = extensions::modals(s, &t, cx) {
        root = root.child(overlay);
    }
    root
}

fn main_content(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let page_el = page::page_area(s, t, cx);
    if s.config.layout.tabs == TabsLayout::Horizontal {
        return col()
            .key("main-content")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(tab_bar::tab_bar(s, t, cx))
            .child(el().w_full().grow(1.0).min_h(0.0).child(page_el));
    }
    let sidebar_el = sidebar::sidebar(s, t, cx);
    match s.config.layout.sidebar_side {
        SidebarSide::Left => row()
            .key("main-content")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(sidebar_el)
            .child(page_el),
        SidebarSide::Right => row()
            .key("main-content")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(page_el)
            .child(sidebar_el),
    }
}

fn config_banner(t: &ThemeTokens, error: &solene_core::ConfigError) -> El {
    let message = format!("Settings error — {error}. Keeping the last good settings.");
    row()
        .key("config-banner")
        .role("alert")
        .label(message.clone())
        .w_full()
        .h(30.0)
        .fill(t.page_card_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.danger)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(icon(&TRIANGLE_ALERT, 14.0).color(t.danger).a11y_hidden())
        .child(
            text(message)
                .font(ui_font(t, 12.0, 500.0))
                .color(t.danger)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .a11y_hidden(),
        )
}

fn theme_banner(t: &ThemeTokens, error: &str) -> El {
    let message = format!("Theme error — {error}. Keeping the last good theme.");
    row()
        .key("theme-banner")
        .role("alert")
        .label(message.clone())
        .w_full()
        .h(30.0)
        .fill(t.page_card_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.danger)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(icon(&TRIANGLE_ALERT, 14.0).color(t.danger).a11y_hidden())
        .child(
            text(message)
                .font(ui_font(t, 12.0, 500.0))
                .color(t.danger)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .a11y_hidden(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Shell;
    use crate::state::{SCENES, State};
    use rune::{Env, Runtime};
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };

    struct NullEngine;

    impl Engine for NullEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }

        fn send(&self, _command: EngineCommand) -> Result<(), EngineError> {
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            None
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    fn test_state() -> State {
        State::for_test(Box::new(NullEngine))
    }

    fn test_runtime(state: impl Into<Shell>) -> Runtime<Shell> {
        Runtime::new(
            state.into(),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        )
    }

    #[test]
    fn every_scene_builds_a_rendered_tree() {
        for (name, scene) in SCENES {
            let state = test_state();
            let mut state = Shell::from(state);
            scene(&mut state);
            let mut rt = test_runtime(state);
            rt.frame(0.0);
            assert!(rt.find("window").is_some(), "scene {name} missing window");
            assert!(
                rt.find("page-card").is_some(),
                "scene {name} missing page-card"
            );
        }
    }

    #[test]
    fn extension_scenes_render_expected_surfaces() {
        let expectations: &[(&str, &[&str])] = &[
            (
                "extensions-manager",
                &["extensions-page", "extensions-limits", "extensions-card-0"],
            ),
            ("extensions", &["tb-ext-action-0", "tb-ext-badge-0"]),
            (
                "menu-extensions",
                &["menu-extensions", "extensions-item-ext-0"],
            ),
            (
                "extensions-install-prompt",
                &[
                    "ext-install-card",
                    "ext-install-cancel",
                    "ext-install-accept",
                ],
            ),
            (
                "extensions-permission-prompt",
                &["ext-perm-card", "ext-perm-deny", "ext-perm-allow"],
            ),
            (
                "extensions-toolbar-popup",
                &[
                    "tb-ext-action-0",
                    "extension-popup-scrim",
                    "extension-popup-panel",
                    "extension-popup-surface",
                ],
            ),
            (
                "extensions-sidebar",
                &[
                    "extension-sidebar-panel",
                    "extension-sidebar-surface",
                    "extension-sidebar-close",
                ],
            ),
        ];
        for (name, keys) in expectations {
            let (_, scene) = SCENES
                .iter()
                .find(|(scene_name, _)| scene_name == name)
                .unwrap_or_else(|| panic!("missing scene {name}"));
            let state = test_state();
            let mut state = Shell::from(state);
            scene(&mut state);
            let mut rt = test_runtime(state);
            rt.frame(0.0);
            for key in *keys {
                assert!(
                    rt.find(key).is_some(),
                    "scene {name} missing keyed element {key}"
                );
            }
            assert!(
                rt.find("page-card").is_some(),
                "scene {name} lost the page card"
            );
        }
    }

    #[test]
    fn default_view_exposes_labelled_controls() {
        let mut rt = test_runtime(test_state());
        rt.frame(0.0);
        for key in [
            "window",
            "toolbar",
            "tb-sidebar",
            "tb-back",
            "tb-forward",
            "tb-reload",
            "address-input",
            "site-controls",
            "bookmark-star",
            "tb-extensions",
            "tb-profile",
            "tb-main-menu",
            "tb-minimize",
            "tb-maximize",
            "tb-close",
            "sidebar",
            "tab-1",
            "new-tab",
            "sidebar-grip",
            "page-card",
        ] {
            assert!(rt.find(key).is_some(), "missing keyed element {key}");
        }
        let tree = rt.accessibility_tree();
        for key in [
            "window",
            "toolbar",
            "tb-sidebar",
            "tb-back",
            "address-input",
            "site-controls",
            "bookmark-star",
            "tb-main-menu",
            "sidebar",
            "tab-1",
            "new-tab",
            "sidebar-grip",
            "page-card",
        ] {
            let labelled = tree.nodes.iter().any(|(_, node)| {
                node.author_id() == Some(key) && node.label().is_some_and(|label| !label.is_empty())
            });
            assert!(labelled, "missing accessibility label for {key}");
        }
    }
    #[test]
    fn horizontal_pinned_tabs_expose_unpin_and_close_controls() {
        let mut state = test_state();
        state.config.layout.tabs = solene_core::TabsLayout::Horizontal;
        crate::state::scene_tabs_pinned(&mut state);
        let mut rt = test_runtime(state);
        rt.frame(0.0);
        let tree = rt.accessibility_tree();
        let keys: Vec<&str> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.author_id())
            .collect();
        assert!(keys.contains(&"tab-bar"), "horizontal tab bar missing");
        assert!(
            keys.iter().any(|key| key.starts_with("pin-tab-")),
            "pinned horizontal tab lacks unpin control"
        );
        assert!(
            keys.iter().any(|key| key.starts_with("close-tab-")),
            "pinned horizontal tab lacks close control"
        );
    }
}
