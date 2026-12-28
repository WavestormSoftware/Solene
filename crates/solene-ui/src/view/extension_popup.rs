//! Extension popup overlay and side panel surfaces.

#![allow(unused_imports)]

use rune::{
    Align, Color, Drag, El, KeyEvent, PointerButton, PointerEvent, Side, SurfaceFit, Tx,
    WheelEvent, col, el, icon, row, text,
};
use solene_core::ViewId;

use crate::icons::{PUZZLE, X};
use crate::state::{EXTENSION_POPUP_SURFACE_KEY, EXTENSION_SIDEBAR_SURFACE_KEY, State};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, radius_for, ui_text};

const SIDEBAR_PANEL_WIDTH: f32 = 360.0;

pub(crate) fn sidebar_on_left(s: &State) -> bool {
    use solene_core::{SidebarSide, TabsLayout};
    match s.config.layout.tabs {
        TabsLayout::Vertical => s.config.layout.sidebar_side == SidebarSide::Right,
        TabsLayout::Horizontal => false,
    }
}

fn aux_surface_el(key: &'static str, label: &'static str, view_id: ViewId, s: &State) -> El {
    let mut surface_el = el()
        .key(key)
        .role("document")
        .label(label)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .hit()
        .focusable(true)
        .no_focus_ring()
        .cursor(s.aux_cursor(view_id))
        .on_focus_change(move |s: &mut State, focused: bool, _tx: &mut Tx| {
            s.on_aux_focus_change(view_id, focused);
        })
        .on_pointer_move_local(move |s: &mut State, ev: PointerEvent, tx: &mut Tx| {
            s.on_aux_pointer_move(view_id, ev, tx);
        })
        .on_hover_change(move |s: &mut State, inside: bool, tx: &mut Tx| {
            s.on_aux_hover_change(view_id, inside, tx);
        })
        .pointer_buttons([
            PointerButton::Middle,
            PointerButton::Secondary,
            PointerButton::Back,
            PointerButton::Forward,
        ])
        .on_drag(move |s: &mut State, drag: &mut Drag, tx: &mut Tx| {
            s.on_aux_pointer_drag(view_id, drag, tx);
        })
        .on_wheel(move |s: &mut State, ev: WheelEvent, tx: &mut Tx| s.on_aux_wheel(view_id, ev, tx))
        .on_key(move |s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
            tx.focused() == Some(key) && s.on_aux_key_down(view_id, ev, tx)
        })
        .on_key_up(move |s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
            tx.focused() == Some(key) && s.on_aux_key_up(view_id, ev, tx)
        });
    if let Some(surface) = s.extension_aux_surface(view_id) {
        surface_el = surface_el.native_surface(surface, SurfaceFit::Stretch);
    }
    if let Some([x, y, w, h]) = s.aux_ime_cursor_for(view_id) {
        surface_el = surface_el.child(
            el().key(format!("{key}-ime-cursor"))
                .absolute(x, y)
                .size(w, h)
                .ime_cursor()
                .a11y_hidden(),
        );
    }
    surface_el
}

fn has_frame(s: &State, view_id: ViewId) -> bool {
    s.extension_aux_has_frame(view_id)
}

pub(crate) fn popup_scrim(s: &State, t: &ThemeTokens) -> Option<El> {
    if !s.extensions.popup_is_open() {
        return None;
    }
    Some(
        el().key("extension-popup-scrim")
            .role("presentation")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .hit()
            .fill(Color::BLACK.alpha(if t.dark { 0.16 } else { 0.08 }))
            .on_background_press(|s: &mut State, _tx: &mut Tx| {
                s.close_extension_popup();
            })
            .a11y_hidden(),
    )
}

pub(crate) fn popup_panel(s: &State, t: &ThemeTokens) -> Option<El> {
    let popup = s.extensions.popup.as_ref().filter(|popup| popup.shown)?;
    let view_id = popup.view_id;
    let extension_id = popup.extension_id.clone();
    let title = if !popup.title.trim().is_empty() {
        popup.title.clone()
    } else if let Some(name) = s.extensions.extension_name(&extension_id)
        && !name.trim().is_empty()
    {
        name.to_string()
    } else {
        "Extension".to_string()
    };
    let width = if popup.width.is_finite() && popup.width >= 1.0 {
        popup.width.clamp(120.0, 800.0)
    } else {
        360.0
    };
    let height = if popup.height.is_finite() && popup.height >= 1.0 {
        popup.height.clamp(80.0, 600.0)
    } else {
        300.0
    };
    let anchor = s
        .extensions
        .toolbar
        .iter()
        .position(|item| item.extension_id == extension_id)
        .map(|index| format!("tb-ext-action-{index}"))
        .unwrap_or_else(|| "tb-extensions".to_string());

    let close_focused = s.focused_key.as_deref() == Some("extension-popup-close");
    let close_button = row()
        .key("extension-popup-close")
        .role("button")
        .label("Close extension popup")
        .size(26.0, 26.0)
        .center()
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(t.control_hover)
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(|s: &mut State, _tx: &mut Tx| {
            s.close_extension_popup();
        })
        .child(icon(&X, 14.0).color(t.text_secondary).a11y_hidden());
    let close_button = focus_border(close_button, t, close_focused, None);

    let mut body = col()
        .key("extension-popup-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.page_bg);
    if !has_frame(s, view_id) {
        body = body.child(
            col()
                .w_full()
                .h_full()
                .center()
                .gap(6.0)
                .child(icon(&PUZZLE, 22.0).color(t.text_muted).a11y_hidden())
                .child(
                    ui_text("Extension popup", t, 12.0, 500.0, t.text_muted)
                        .role("status")
                        .label("Extension popup"),
                ),
        );
    }
    body = body.child(aux_surface_el(
        EXTENSION_POPUP_SURFACE_KEY,
        "Extension popup content",
        view_id,
        s,
    ));

    Some(
        col()
            .key("extension-popup-panel")
            .role("dialog")
            .label(format!("{title} extension popup"))
            .anchored(anchor, Side::Bottom, Align::End, 6.0)
            .w(width)
            .h(height)
            .fill(t.page_card_bg)
            .border(1.0, t.page_card_border)
            .radius(t.radius_card)
            .clip_rounded(t.radius_card)
            .shadow(
                8.0,
                24.0,
                Color::BLACK.alpha(if t.dark { 0.5 } else { 0.18 }),
            )
            .on_escape(|s: &mut State, _tx: &mut Tx| {
                s.close_extension_popup();
            })
            .child(
                row()
                    .key("extension-popup-header")
                    .w_full()
                    .h(32.0)
                    .px(10.0)
                    .gap(8.0)
                    .center_y()
                    .fill(t.toolbar_bg)
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.divider)
                    .child(
                        ui_text(title, t, 12.0, 600.0, t.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate()
                            .a11y_hidden(),
                    )
                    .child(close_button),
            )
            .child(body),
    )
}

pub(crate) fn sidebar_panel(s: &State, t: &ThemeTokens, scale: f32) -> Option<El> {
    let sidebar = s.extensions.visible_sidebar()?;
    let view_id = sidebar.view_id;
    let extension_id = sidebar.extension_id.clone();
    let name = s
        .extensions
        .extension_name(&extension_id)
        .filter(|name| !name.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if extension_id.trim().is_empty() {
                "Extension".to_string()
            } else {
                extension_id.clone()
            }
        });
    let close_focused = s.focused_key.as_deref() == Some("extension-sidebar-close");
    let close_button = row()
        .key("extension-sidebar-close")
        .role("button")
        .label("Close extension side panel")
        .description(format!("Close {name} side panel"))
        .size(26.0, 26.0)
        .center()
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(t.control_hover)
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(|s: &mut State, _tx: &mut Tx| {
            s.close_extension_sidebar();
        })
        .child(icon(&X, 14.0).color(t.text_secondary).a11y_hidden());
    let close_button = focus_border(close_button, t, close_focused, None);

    let mut body = col()
        .key("extension-sidebar-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.page_bg)
        .on_drawn_layout_tx(move |s: &mut State, rect: [f32; 4], _tx: &mut Tx| {
            s.resize_extension_sidebar_panel(view_id, rect, scale);
        });
    if !has_frame(s, view_id) {
        body = body.child(
            col()
                .w_full()
                .h_full()
                .center()
                .gap(6.0)
                .child(icon(&PUZZLE, 22.0).color(t.text_muted).a11y_hidden())
                .child(
                    ui_text("Extension side panel", t, 12.0, 500.0, t.text_muted)
                        .role("status")
                        .label("Extension side panel"),
                ),
        );
    }
    body = body.child(aux_surface_el(
        EXTENSION_SIDEBAR_SURFACE_KEY,
        "Extension side panel content",
        view_id,
        s,
    ));

    let borders = if sidebar_on_left(s) {
        [0.0, 1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    Some(
        col()
            .key("extension-sidebar-panel")
            .role("region")
            .label(format!("Extension side panel: {name}"))
            .w(SIDEBAR_PANEL_WIDTH)
            .min_w(280.0)
            .max_w(420.0)
            .h_full()
            .fill(t.page_card_bg)
            .border_sides(borders, t.divider)
            .child(
                row()
                    .key("extension-sidebar-header")
                    .w_full()
                    .h(34.0)
                    .px(10.0)
                    .gap(8.0)
                    .center_y()
                    .fill(t.toolbar_bg)
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.divider)
                    .child(
                        ui_text(name, t, 12.0, 600.0, t.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate()
                            .a11y_hidden(),
                    )
                    .child(close_button),
            )
            .child(body),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{on_app_key, poll_state};
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use solene_core::{LoadState, ViewId};
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, MouseEventType,
        WakeCallback,
    };
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
    type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

    struct FakeEngine {
        commands: CommandLog,
        events: EventQueue,
    }

    impl Engine for FakeEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }

        fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            self.events.lock().unwrap().pop_front()
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    fn fake_state() -> (State, CommandLog) {
        let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
        let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
        let engine = FakeEngine {
            commands: Arc::clone(&commands),
            events,
        };
        (State::for_test(Box::new(engine)), commands)
    }

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn sample_json(popup: bool, sidebar: bool) -> String {
        let popup_root = if popup {
            r#"{"view_id":21,"owner_view_id":11,"extension_id":"sample@example","width":320,"height":220,"shown":true,"title":"Sample Extension","url":"moz-extension://sample/popup.html"}"#
        } else {
            "null"
        };
        let sidebars = if sidebar {
            r#"[{"view_id":22,"owner_view_id":11,"extension_id":"sample@example","window_id":1,"tab_id":101,"visible":true,"presented":true,"follows_active_tab":true,"url":"moz-extension://sample/sidebar.html"}]"#
        } else {
            "[]"
        };
        let sidebar_root = if sidebar {
            r#"{"view_id":22,"owner_view_id":11,"extension_id":"sample@example","window_id":1,"tab_id":101,"visible":true,"presented":true,"follows_active_tab":true,"url":"moz-extension://sample/sidebar.html"}"#
        } else {
            "null"
        };
        format!(
            r#"{{
                "allow_unsigned": false,
                "active_view": 11,
                "extensions": [{{
                    "id": "sample@example",
                    "name": "Sample Extension",
                    "version": "1.0",
                    "enabled": true,
                    "loaded": true,
                    "blocked": false,
                    "pinned": true,
                    "has_options": true,
                    "private_allowed": false,
                    "private_refused": false,
                    "permissions": [],
                    "action": {{"title": "Sample", "badge_text": "1", "enabled": true, "has_popup": true, "has_icon": true}}
                }}],
                "toolbar": [{{
                    "extension_id": "sample@example",
                    "name": "Sample Extension",
                    "title": "Sample",
                    "badge_text": "1",
                    "enabled": true,
                    "has_popup": true,
                    "has_icon": true,
                    "pinned": true
                }}],
                "shortcuts": [],
                "sidebars": {sidebars},
                "sidebar": {sidebar_root},
                "popup": {popup_root}
            }}"#
        )
    }

    fn setup(popup: bool, sidebar: bool) -> (Runtime<State>, CommandLog) {
        let (mut state, commands) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "https://example.com/".to_string();
            tab.title = "Example Domain".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(tab, Some(ViewId::new(11)));
        assert!(state.apply_extensions_state_json(&sample_json(popup, sidebar)));
        state.extensions.started = false;
        let _ = take_commands(&commands);
        let mut rt = Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(poll_state);
        rt.on_key = Some(on_app_key);
        (rt, commands)
    }

    fn click_at(rt: &mut Runtime<State>, x: f32, y: f32) {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
    }

    #[test]
    fn popup_renders_placeholder_and_forwards_pointer_and_keys() {
        let (mut rt, commands) = setup(true, false);
        rt.frame(0.0);
        rt.frame(0.0);
        for key in [
            "extension-popup-scrim",
            "extension-popup-panel",
            "extension-popup-surface",
            "extension-popup-close",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        let tree = rt.accessibility_tree();
        let panel = tree
            .nodes
            .iter()
            .find(|(_, node)| node.author_id() == Some("extension-popup-panel"))
            .map(|(_, node)| node)
            .expect("popup panel in a11y tree");
        assert!(
            panel
                .label()
                .is_some_and(|label| label.contains("Sample Extension"))
        );
        // The mock has no frame, so the fallback label is present.
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("Extension popup"))
        }));
        assert_eq!(rt.state.extensions.focused_aux_view, Some(ViewId::new(21)));

        let _ = take_commands(&commands);
        let (sx, sy) = rt.find("extension-popup-surface").expect("popup surface");
        click_at(&mut rt, sx, sy);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::MouseInput { view_id, event, .. }
                if *view_id == ViewId::new(21) && event.event_type == MouseEventType::Down
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::MouseInput { view_id, event, .. }
                if *view_id == ViewId::new(21) && event.event_type == MouseEventType::Up
        )));
        assert_eq!(
            rt.state.focused_key.as_deref(),
            Some(EXTENSION_POPUP_SURFACE_KEY)
        );

        let _ = take_commands(&commands);
        rt.key(KeyEvent {
            key: Key::Text("a".to_string()),
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::KeyInput { view_id, event, .. }
                if *view_id == ViewId::new(21)
                    && event.event_type == solene_engine::KeyEventType::Down
                    && event.code_point == u32::from('a')
        )));

        // Clicking the scrim closes the popup through ExtensionClosePopup.
        let _ = take_commands(&commands);
        click_at(&mut rt, 40.0, 500.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionClosePopup { view_id, .. } if *view_id == ViewId::new(11)
        )));
        assert!(!rt.state.extensions.popup_is_open());
        assert!(rt.find("extension-popup-panel").is_none());
    }

    #[test]
    fn popup_escape_and_close_button_close_popup() {
        let (mut rt, commands) = setup(true, false);
        rt.frame(0.0);
        rt.frame(0.0);
        let (sx, sy) = rt.find("extension-popup-surface").expect("popup surface");
        click_at(&mut rt, sx, sy);
        let _ = take_commands(&commands);
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionClosePopup { view_id, .. } if *view_id == ViewId::new(11)
        )));
        assert!(!rt.state.extensions.popup_is_open());

        // Reopen and close with the header button.
        assert!(
            rt.state
                .apply_extensions_state_json(&sample_json(true, false))
        );
        rt.frame(0.0);
        rt.frame(0.0);
        let _ = take_commands(&commands);
        let (bx, by) = rt.find("extension-popup-close").expect("close button");
        click_at(&mut rt, bx, by);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionClosePopup { view_id, .. } if *view_id == ViewId::new(11)
        )));
        assert!(rt.find("extension-popup-panel").is_none());
    }

    #[test]
    fn sidebar_renders_resizes_forwards_input_and_closes() {
        let (mut rt, commands) = setup(false, true);
        rt.frame(0.0);
        rt.frame(0.0);
        for key in [
            "extension-sidebar-panel",
            "extension-sidebar-surface",
            "extension-sidebar-close",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        let tree = rt.accessibility_tree();
        let panel = tree
            .nodes
            .iter()
            .find(|(_, node)| node.author_id() == Some("extension-sidebar-panel"))
            .map(|(_, node)| node)
            .expect("sidebar panel in a11y tree");
        assert!(
            panel
                .label()
                .is_some_and(|label| label.contains("Sample Extension"))
        );
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("Extension side panel"))
        }));

        // The side panel is on the right (opposite the default left sidebar).
        let (panel_x, _) = rt.find("extension-sidebar-panel").expect("panel rect");
        let (page_x, _) = rt.find("page-card").expect("page rect");
        assert!(
            panel_x > page_x,
            "side panel sits beside the page on the right"
        );

        let sent = take_commands(&commands);
        let resized = sent.iter().any(|command| match command {
            EngineCommand::Resize {
                view_id, viewport, ..
            } => {
                *view_id == ViewId::new(22)
                    && viewport.width >= 280
                    && viewport.width <= 420
                    && viewport.height > 0
            }
            _ => false,
        });
        assert!(
            resized,
            "sidebar viewport is resized to the panel rect: {sent:?}"
        );

        let _ = take_commands(&commands);
        let (sx, sy) = rt
            .find("extension-sidebar-surface")
            .expect("sidebar surface");
        click_at(&mut rt, sx, sy);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::MouseInput { view_id, event, .. }
                if *view_id == ViewId::new(22) && event.event_type == MouseEventType::Down
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetFocus { view_id, focused: true, .. }
                if *view_id == ViewId::new(22)
        )));
        let _ = take_commands(&commands);
        rt.key(KeyEvent {
            key: Key::Text("b".to_string()),
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::KeyInput { view_id, event, .. }
                if *view_id == ViewId::new(22)
                    && event.event_type == solene_engine::KeyEventType::Down
                    && event.code_point == u32::from('b')
        )));

        let _ = take_commands(&commands);
        let (cx, cy) = rt.find("extension-sidebar-close").expect("close button");
        click_at(&mut rt, cx, cy);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionToggleSidebar { view_id, extension_id, .. }
                if *view_id == ViewId::new(11) && extension_id == "sample@example"
        )));
        assert!(rt.state.extensions.visible_sidebar().is_none());
        assert!(rt.find("extension-sidebar-panel").is_none());
    }
}
