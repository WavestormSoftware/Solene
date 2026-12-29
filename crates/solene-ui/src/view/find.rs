//! Find-in-page bar. Owned by the find/zoom/menus builder.

use rune::{Align, Color, Cx, El, Key, KeyEvent, Tx, icon, row, text_input};

use crate::icons::{ARROW_LEFT, ARROW_RIGHT, SEARCH, X};
use crate::shell::Shell;
use crate::state::{State, TOOLBAR_HEIGHT, find_count_text};
use crate::theme::ThemeTokens;
use crate::view::widgets::{IconButtonSpec, action_button, input_font, ui_label, ui_text};

pub(crate) fn find_bar(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>, win_w: f32) -> Option<El> {
    if !s.find_zoom.find_open {
        return None;
    }
    let width = 360.0;
    let x = (win_w - width - 12.0).max(8.0);
    let y = if s.config_error.is_some() {
        TOOLBAR_HEIGHT + 38.0
    } else {
        TOOLBAR_HEIGHT + 8.0
    };

    let input_focused = s.focused_key.as_deref() == Some("find-input");
    let input = text_input(&s.find_zoom.find_edit, input_font(t, 12.5, 400.0).lh(22.0))
        .key("find-input")
        .role("textbox")
        .label("Find in page")
        .single_line()
        .autofocus()
        .grow(1.0)
        .min_w(0.0)
        .h(26.0)
        .px(4.0)
        .fill(Color::TRANSPARENT)
        .color(t.address_text)
        .placeholder(ui_label("Find in page", t), t.address_placeholder)
        .on_edit(crate::shell::edit(|s: &mut State| {
            &mut s.find_zoom.find_edit
        }))
        .on_input_change(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
            s.on_find_input_changed()
        }))
        .on_input_key(crate::shell::on_key(
            |s: &mut State, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
                Key::Enter => {
                    if ev.mods.shift {
                        s.find_previous();
                    } else {
                        s.find_next();
                    }
                    true
                }
                Key::Escape => {
                    s.close_find();
                    true
                }
                _ => false,
            },
        ))
        .on_submit(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
            s.find_next()
        }));
    let input = crate::view::widgets::focus_border(input, t, input_focused, None);

    let prev_focused = s.focused_key.as_deref() == Some("find-prev");
    let prev = action_button(
        t,
        IconButtonSpec::new("find-prev", "Previous match", &ARROW_LEFT, prev_focused)
            .size(26.0, 14.0),
        |s: &mut State, _tx: &mut Tx| s.find_previous(),
    );
    let next_focused = s.focused_key.as_deref() == Some("find-next");
    let next = action_button(
        t,
        IconButtonSpec::new("find-next", "Next match", &ARROW_RIGHT, next_focused).size(26.0, 14.0),
        |s: &mut State, _tx: &mut Tx| s.find_next(),
    );
    let close_focused = s.focused_key.as_deref() == Some("find-close");
    let close = action_button(
        t,
        IconButtonSpec::new("find-close", "Close find bar", &X, close_focused).size(26.0, 14.0),
        |s: &mut State, _tx: &mut Tx| s.close_find(),
    );

    let count_text = find_count_text(&s.find_zoom);
    let no_results = count_text == "No results";
    let count = ui_text(
        count_text,
        t,
        11.5,
        500.0,
        if no_results {
            t.text_muted
        } else {
            t.text_secondary
        },
    )
    .key("find-count")
    .role("status")
    .w(58.0)
    .align(Align::End);

    Some(
        row()
            .key("find-bar")
            .role("region")
            .label("Find in page")
            .absolute(x, y)
            .w(width)
            .h(36.0)
            .pl(10.0)
            .pr(5.0)
            .gap(4.0)
            .center_y()
            .radius(t.radius_card)
            .fill(t.page_card_bg)
            .border(1.0, t.page_card_border)
            .shadow(
                8.0,
                22.0,
                Color::BLACK.alpha(if t.dark { 0.45 } else { 0.16 }),
            )
            .on_escape(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
                s.close_find()
            }))
            .child(icon(&SEARCH, 14.0).color(t.text_muted).a11y_hidden())
            .child(input)
            .child(count)
            .child(prev)
            .child(next)
            .child(close),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Shell;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use solene_core::ViewId;
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };

    struct FakeEngine {
        commands: Arc<Mutex<Vec<EngineCommand>>>,
        events: Arc<Mutex<VecDeque<EngineEvent>>>,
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

    fn setup() -> (State, Arc<Mutex<Vec<EngineCommand>>>) {
        let commands = Arc::new(Mutex::new(Vec::new()));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let engine = FakeEngine {
            commands: Arc::clone(&commands),
            events,
        };
        let state = State::for_test(Box::new(engine));
        (state, commands)
    }

    fn runtime(state: State) -> Runtime<Shell> {
        Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        )
    }

    fn take_commands(commands: &Arc<Mutex<Vec<EngineCommand>>>) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    #[test]
    fn find_bar_renders_and_counts_results() {
        let (mut state, commands) = setup();
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(7)));
        state.sync_view_state();
        let _ = take_commands(&commands);

        state.open_find_bar();
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("find-bar").is_some());
        assert!(rt.find("find-input").is_some());
        assert!(rt.find("find-count").is_some());
        assert!(rt.find("find-prev").is_some());
        assert!(rt.find("find-next").is_some());
        assert!(rt.find("find-close").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("find-input")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Find in page"))
        }));

        let (x, y) = rt.find("find-input").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Text("x".to_string()),
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(
            sent.iter().any(|command| matches!(
                command,
                EngineCommand::FindInPage { view_id, query, .. }
                    if *view_id == ViewId::new(7) && query == "x"
            )),
            "typing in find input should send FindInPage, got {sent:?}"
        );

        rt.update(|s, _| {
            s.handle_engine_event(EngineEvent::FindInPageResult {
                view_id: ViewId::new(7),
                current_match: 0,
                total_matches: Some(3),
            });
        });
        rt.frame(0.0);
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("find-count")
                && node.label().is_some_and(|label| label.contains("1 of 3"))
        }));

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        assert!(rt.find("find-bar").is_none());
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::FindEnd { view_id, .. } if *view_id == ViewId::new(7)
        )));
    }

    #[test]
    fn find_bar_hidden_when_closed() {
        let (state, _commands) = setup();
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("find-bar").is_none());
    }

    #[test]
    fn zoom_indicator_shows_for_non_default_zoom() {
        let (mut state, _commands) = setup();
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(7)));
        state.sync_view_state();
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("zoom-indicator").is_none());
        rt.update(|s, _| {
            s.on_zoom_changed(ViewId::new(7), 1.1);
        });
        rt.frame(0.0);
        assert!(rt.find("zoom-indicator").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("zoom-indicator")
                && node.label().is_some_and(|label| label.contains("110%"))
        }));
    }
}
