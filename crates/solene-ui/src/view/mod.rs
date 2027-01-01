//! Root view composition.

mod basics;
mod prompts;

use rune::{Color, Cx, El, PointerEvent, Tx, col, el, row};
use solene_core::{SidebarSide, TabsLayout};

use crate::parts::{page, tabs, toolbar};
use crate::shell::Shell;
use crate::state::State;
use crate::theme::{Motion, ThemeTokens};

pub(crate) fn view(s: &State, cx: &mut Cx<Shell>) -> El {
    let t = s.tokens(cx.system_dark());
    // A window of a test never has a graphics chip.
    s.software
        .set(!cfg!(test) && cx.gpu_adapter_info().is_none());
    cx.caption_color(if t.dark { Color::WHITE } else { Color::BLACK });
    cx.press_on_return();
    // Rune shows its focus ring only for keyboard focus, never after a mouse
    // press. Use the theme accent so the outline is visible in every look.
    cx.focus_ring(2.0, 2.0, t.accent);
    match t.motion {
        Motion::Full => {}
        Motion::Reduced => cx.reduced_motion(true),
        Motion::Off => {
            cx.reduced_motion(true);
            cx.time_scale(8.0);
            cx.default_transition(rune::Transition::none());
        }
    }

    if s.is_video_window() {
        // A picture would show the corners that X11 can't cut off.
        let square = window_is_square(cx) || crate::state::is_x11();
        return page::video::view(s, &t, cx, square);
    }

    // Rune rounds a solid window itself. A second, rounder corner inside that one
    // would leave a bright edge when a dialog dims the window.
    let corner = if window_is_square(cx) || s.is_page_fullscreen() || !s.see_through {
        0.0
    } else {
        t.radius_window
    };
    let root = col()
        .key("window")
        .role("window")
        .label("Solene")
        .w_full()
        .h_full()
        .fill(t.shell())
        .on_pointer_move_local(crate::shell::on1(
            |s: &mut State, event: PointerEvent, tx: &mut Tx| {
                s.on_pointer_move(event, tx);
            },
        ))
        .on_hover_change(crate::shell::on1(
            |s: &mut State, inside: bool, tx: &mut Tx| {
                s.frameless_hover(inside, tx);
            },
        ));
    let full_screen = cx.is_full_screen();
    let root = root.on_layout_tx(crate::shell::on1(
        move |s: &mut State, [_, _, width, height]: [f32; 4], tx: &mut Tx| {
            s.window_is_full(full_screen);
            if !full_screen {
                s.window_resized(width, height, tx);
            }
        },
    ));
    let root =
        crate::ui::rounded(&t, root, corner).clip_corners([crate::ui::radius(&t, corner); 4]);
    let root = if s.is_page_fullscreen() {
        root.child(page::area(s, &t, cx))
    } else {
        chrome(s, &t, cx, root)
    };
    root.child(overlays(s, &t, cx))
}

/// A window that touches the screen edges or its neighbors has no corners.
fn window_is_square(cx: &Cx<Shell>) -> bool {
    cx.is_maximized() || cx.is_full_screen() || cx.tiled_edges().is_some_and(|edges| edges.any())
}

fn chrome(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, mut root: El) -> El {
    if s.is_popup_window() {
        let area = el().w_full().grow(1.0).min_h(0.0);
        return root
            .child(page::popup::bar(s, t, cx))
            .child(area.child(page::area(s, t, cx)));
    }
    if !s.config.layout.frameless {
        let bar = toolbar::view(s, t, cx);
        return root.child(bar).child(main_content(s, t, cx));
    }
    root = root.child(page::area(s, t, cx));
    if s.frameless_revealed {
        let bar = toolbar::view(s, t, cx);
        let strip = if s.config.layout.tabs == TabsLayout::Horizontal {
            tabs::tab_bar(s, t, cx)
        } else {
            tabs::sidebar(s, t, cx)
        };
        root = root.children(page::chrome(s, t, bar, strip));
    }
    root
}

/// Everything above the window, lowest layer first. Popovers that belong to a
/// control mount here through `portal(ui::ROOT, ..)`.
fn overlays(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let mut layer = el()
        .key(crate::ui::ROOT)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .overlay_target(crate::ui::ROOT);
    let old = [
        basics::overlay(s, t, cx),
        // Questions come after page chrome so no page can cover them.
        prompts::overlay(s, t, cx),
    ];
    for element in old.into_iter().flatten() {
        layer = layer.child(element);
    }
    layer = layer.children(crate::parts::overlays(s, t, cx));
    let offer = crate::parts::extras::store_offer(s, t);
    if offer.is_some() || !s.notices.is_empty() {
        layer = layer.child(crate::ui::notices(s, t, offer));
    }
    layer
}

fn main_content(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let page_el = page::area(s, t, cx);
    if s.config.layout.tabs == TabsLayout::Horizontal {
        return col()
            .key("main-content")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(crate::parts::tabs::tab_bar(s, t, cx))
            .child(el().w_full().grow(1.0).min_h(0.0).child(page_el));
    }
    let sidebar_el = crate::parts::tabs::sidebar(s, t, cx);
    // While the grip is held the page moves along but keeps its size.
    let shift = s.drawn_sidebar_width() - s.effective_sidebar_width();
    let shift = match s.config.layout.sidebar_side {
        SidebarSide::Left => shift,
        SidebarSide::Right => -shift,
    };
    let page_el = page_el
        .offset(shift, 0.0)
        .offset_motion(rune::Anim::INSTANT);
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

#[cfg(test)]
mod tests {
    use crate::shell::Shell;
    use crate::state::{State, scenes};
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
        for (name, scene) in scenes() {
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
                &["ext-install", "ext-install-cancel", "ext-install-accept"],
            ),
            (
                "extensions-permission-prompt",
                &["ext-perm", "ext-perm-deny", "ext-perm-allow"],
            ),
            (
                "extensions-toolbar-popup",
                &[
                    "tb-ext-action-0",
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
            let (_, scene) = scenes()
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
    fn default_view_exposes_labeled_controls() {
        let mut state = test_state();
        // The site button and the star belong to a page.
        let tab = state.browser.active_tab_mut().unwrap();
        tab.url = "https://example.com/".to_string();
        tab.navigation.load = solene_core::LoadState::Loaded;
        let mut rt = test_runtime(state);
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
            let labeled = tree.nodes.iter().any(|(_, node)| {
                node.author_id() == Some(key) && node.label().is_some_and(|label| !label.is_empty())
            });
            assert!(labeled, "missing accessibility label for {key}");
        }
    }
    #[test]
    fn horizontal_pinned_tabs_stay_reachable() {
        let mut state = test_state();
        state.config.layout.tabs = solene_core::TabsLayout::Horizontal;
        crate::state::scene_tabs_pinned(&mut state);
        let pinned = state.browser.tabs[0].id;
        assert!(state.browser.tabs[0].pinned);
        let mut rt = test_runtime(state);
        rt.frame(0.0);
        assert!(rt.find("tab-bar").is_some(), "horizontal tab bar missing");
        // A pinned tab is only an icon. Its menu unpins and closes it.
        let (x, y) = rt.find(&format!("tab-{}", pinned.get())).unwrap();
        rt.button_down(x, y, rune::PointerButton::Secondary);
        rt.button_up(x, y, rune::PointerButton::Secondary);
        rt.frame(0.5);
        for key in ["menu-tab.pin", "menu-tab.close"] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
    }
}
