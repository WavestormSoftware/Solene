use super::*;

#[test]
fn tab_switch_releases_held_pointer_buttons_to_the_press_view() {
    let (mut state, commands, _events) = state_with_active_view(ViewId::new(7), true);
    let second = state.browser.new_tab("https://second.example/", "Second");
    if let Some(tab) = state.browser.tab_mut(second) {
        tab.navigation.load = LoadState::Loaded;
    }
    state.browser.set_view(second, Some(ViewId::new(8)));
    state.sync_view_state();
    let _ = take_commands(&commands);

    state.page_pointer_view = Some(ViewId::new(7));
    state.page_buttons.primary = true;
    state.select_tab(second);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::MouseInput { view_id, event, .. }
            if *view_id == ViewId::new(7) && event.event_type == MouseEventType::Cancel
    )));
    assert!(!sent.iter().any(|command| matches!(
        command,
        EngineCommand::MouseInput { view_id, event, .. }
            if *view_id == ViewId::new(8) && event.event_type == MouseEventType::Cancel
    )));
    assert_eq!(state.page_buttons.bits(), 0);
    assert!(state.page_pointer_cancelled);

    // The rest of the same drag must not deliver Move/Up to the new tab.
    let mut tx = Tx {
        button: rune::PointerButton::Primary,
        ..Tx::default()
    };
    let mut move_drag = test_drag(Phase::Move);
    state.on_page_pointer_drag(&mut move_drag, &mut tx);
    assert!(take_commands(&commands).is_empty());
    let mut up_drag = test_drag(Phase::Up);
    state.on_page_pointer_drag(&mut up_drag, &mut tx);
    assert!(take_commands(&commands).is_empty());
    assert!(!state.page_pointer_cancelled);
    assert_eq!(state.page_buttons.bits(), 0);
}

/// The Chrome Web Store steps back in its history when it gets the focus, and
/// that ended the load of the page somebody had just asked for.
#[test]
fn the_page_that_is_left_does_not_get_the_focus_again() {
    let view_id = ViewId::new(4);
    let focused = |commands: &[EngineCommand]| {
        commands
            .iter()
            .any(|command| matches!(command, EngineCommand::SetFocus { focused: true, .. }))
    };
    let (mut state, commands, events) = state_with_active_view(view_id, true);
    state.navigate_active("https://b.example/");
    state.on_page_focus_change(true);
    let progress = |progress| EngineEvent::LoadProgress { view_id, progress };
    queue(&events, progress(0.0));
    state.drain_engine();
    assert!(!focused(&take_commands(&commands)));
    queue(&events, progress(0.5));
    state.drain_engine();
    assert!(focused(&take_commands(&commands)));

    // A click in the old page gives it the focus after all.
    state.on_page_focus_change(false);
    state.navigate_active("https://c.example/");
    state.on_page_focus_change(true);
    assert!(!focused(&take_commands(&commands)));
    state.update_page_button(MouseButton::Primary, true);
    assert!(focused(&take_commands(&commands)));
}

#[test]
fn visibility_and_focus_follow_window_and_tab_state() {
    let (mut state, commands, _events) = state_with_active_view(ViewId::new(4), true);

    state.on_page_focus_change(true);
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::SetFocus { view_id, focused: true, .. }] if *view_id == ViewId::new(4)
    ));

    // Window focus loss drops page focus without forgetting that the page is focused.
    state.on_window_focus(false);
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::SetFocus { view_id, focused: false, .. }] if *view_id == ViewId::new(4)
    ));
    assert!(state.page_focused());
    state.on_window_focus(true);
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::SetFocus { view_id, focused: true, .. }] if *view_id == ViewId::new(4)
    ));

    // Hiding the window hides and unfocuses every view; showing refreshes the active one.
    state.on_window_visibility(false);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetVisible { view_id, visible: false, .. } if *view_id == ViewId::new(4)
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetFocus { view_id, focused: false, .. } if *view_id == ViewId::new(4)
    )));
    state.on_window_visibility(true);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetVisible { view_id, visible: true, .. } if *view_id == ViewId::new(4)
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetFocus { view_id, focused: true, .. } if *view_id == ViewId::new(4)
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::Resize { view_id, .. } if *view_id == ViewId::new(4)
    )));

    // Leaving page focus clears SetFocus, for example when the address bar or a control
    // takes keyboard focus.
    state.on_page_focus_change(false);
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::SetFocus { view_id, focused: false, .. }] if *view_id == ViewId::new(4)
    ));
    state.on_page_focus_change(true);
    let _ = take_commands(&commands);
    // A focus change observed from Rune's Tx path moves focus to the address bar.
    state.focused_key = Some("page-surface".to_string());
    let mut tx = Tx {
        focused: Some("address-input".into()),
        ..Tx::default()
    };
    assert!(state.sync_focus(&mut tx));
    assert_eq!(state.focused_key.as_deref(), Some("address-input"));
    assert!(state.address_focused);
    assert!(!state.page_focused());
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetFocus { view_id, focused: false, .. } if *view_id == ViewId::new(4)
    )));
}

#[test]
fn page_keys_route_shortcuts_clipboard_and_page_keys() {
    let (mut state, commands, _events) = state_with_active_view(ViewId::new(6), true);
    state.on_page_focus_change(true);
    let _ = take_commands(&commands);
    let mut tx = Tx::default();

    // A printable key goes to the page with key down and a matching key up.
    assert!(state.on_page_key_down(&key_event(Key::Text("a".into()), Mods::NONE), &mut tx));
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        &sent[0],
        EngineCommand::KeyInput { view_id, event, .. }
            if *view_id == ViewId::new(6)
                && event.event_type == KeyEventType::Down
                && event.key_code == 0x41
                && event.code_point == u32::from('a')
                && event.should_insert_text
    ));
    assert!(state.on_page_key_up(&key_event(Key::Text("a".into()), Mods::NONE), &mut tx));
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        &sent[0],
        EngineCommand::KeyInput { view_id, event, .. }
            if *view_id == ViewId::new(6)
                && event.event_type == KeyEventType::Up
                && !event.should_insert_text
    ));
    assert!(!state.on_page_key_up(&key_event(Key::Text("a".into()), Mods::NONE), &mut tx));
    assert!(take_commands(&commands).is_empty());

    // Tab goes to the page, not Solene focus navigation.
    assert!(state.on_page_key_down(&key_event(Key::Tab, Mods::NONE), &mut tx));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::KeyInput { event, .. }]
            if event.event_type == KeyEventType::Down && event.key_code == 0x09
    ));
    assert!(state.on_page_key_up(&key_event(Key::Tab, Mods::NONE), &mut tx));
    let _ = take_commands(&commands);

    // Solene shortcuts win over the page and are not sent as KeyInput.
    let tabs_before = state.browser.tabs.len();
    assert!(state.on_page_key_down(&ctrl_key(Key::Command('t')), &mut tx));
    assert_eq!(state.browser.tabs.len(), tabs_before + 1);
    let sent = take_commands(&commands);
    assert!(
        sent.iter()
            .all(|command| !matches!(command, EngineCommand::KeyInput { .. }))
    );
    assert!(sent.iter().all(|command| !matches!(
        command,
        EngineCommand::Navigate { .. } | EngineCommand::CreateView { .. }
    )));

    // Go back to the view tab for the remaining key checks.
    let view_tab = state
        .browser
        .tabs
        .iter()
        .find(|tab| tab.view == Some(ViewId::new(6)))
        .unwrap()
        .id;
    state.select_tab(view_tab);
    let _ = take_commands(&commands);
    state.on_page_focus_change(true);
    let _ = take_commands(&commands);

    // F5 reloads through Solene.
    assert!(state.on_page_key_down(&key_event(Key::Function(5), Mods::NONE), &mut tx));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::Reload { view_id, .. }] if *view_id == ViewId::new(6)
    ));

    // Escape closes an open Solene menu instead of going to the page.
    state.menu = Some(MenuKind::Main);
    assert!(state.on_page_key_down(&key_event(Key::Escape, Mods::NONE), &mut tx));
    assert!(state.menu.is_none());
    assert!(take_commands(&commands).is_empty());

    // Clipboard shortcuts call the browser-basics hooks and are not sent as KeyInput.
    assert!(state.on_page_key_down(&ctrl_key(Key::Command('c')), &mut tx));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::CopySelection { view_id, .. }] if *view_id == ViewId::new(6)
    ));
    assert!(state.on_page_key_down(&ctrl_key(Key::Command('x')), &mut tx));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::CutSelection { view_id, .. }] if *view_id == ViewId::new(6)
    ));

    // Ctrl+V queues an asynchronous system-clipboard read for the page.
    use rune::{Env, Runtime};
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.on_key = Some(crate::shell::key);
    rt.update(|s, tx| {
        assert!(s.on_page_key_down(&ctrl_key(Key::Command('v')), tx));
    });
    let reads = rt.take_clipboard_read_requests();
    assert_eq!(reads.len(), 1, "Ctrl+V must read the system clipboard");
    assert!(take_commands(&commands).is_empty());
    assert!(rt.complete_clipboard_read(reads[0].id, rune::ClipboardContent::new("clip")));
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [
            EngineCommand::SetClipboardText { text, .. },
            EngineCommand::PasteFromClipboard { view_id, .. }
        ] if text == "clip" && *view_id == ViewId::new(6)
    ));
}

#[test]
fn page_wheel_is_consumed_and_mapped_for_the_active_view() {
    let (mut state, commands, _events) = state_with_active_view(ViewId::new(12), true);
    state.on_page_focus_change(true);
    let _ = take_commands(&commands);
    let mut tx = Tx::default();
    let event = WheelEvent::new(0.0, 120.0).at(25.0, 35.0).mods(Mods {
        shift: true,
        ..Mods::NONE
    });
    assert!(state.on_page_wheel(event, &mut tx));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::MouseInput { view_id, event, .. }]
            if *view_id == ViewId::new(12)
                && event.event_type == MouseEventType::Wheel
                && event.x == 25.0
                && event.y == 35.0
                && event.wheel_delta_y == -120.0
                && event.wheel_precision == solene_engine::WheelPrecision::Discrete
                && event.scroll_phase == ScrollGesturePhase::None
                && event.modifiers.shift
    ));

    // While the window is hidden the page has no visible view: drop the
    // wheel event but keep consuming it over the page surface.
    state.on_window_visibility(false);
    let _ = take_commands(&commands);
    assert!(state.on_page_wheel(event, &mut tx));
    assert!(take_commands(&commands).is_empty());
}

#[test]
fn ime_and_cursor_events_track_the_active_view() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(9), true);
    queue(
        &events,
        EngineEvent::CursorChanged {
            view_id: ViewId::new(9),
            cursor: solene_engine::CursorShape::IBeam,
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.aux_cursor(ViewId::new(9)), Cursor::Text);
    queue(
        &events,
        EngineEvent::InputMethodStateChanged {
            view_id: ViewId::new(9),
            state: solene_engine::InputMethodState {
                enabled: true,
                sensitive: true,
                cursor_position: 0,
                anchor_position: 0,
                caret_rect: Some((10.0, 12.0, 2.0, 18.0)),
                input_mode: solene_engine::InputMode::Text,
            },
        },
    );
    assert!(state.drain_engine());
    state.on_page_focus_change(true);
    let _ = take_commands(&commands);
    assert_eq!(state.page_ime_cursor(), Some([10.0, 12.0, 2.0, 18.0]));
    let mut tx = Tx::default();
    assert!(state.on_app_ime(
        &Ime::Preedit("か".into(), Some((0, 3)), Vec::new()),
        &mut tx
    ));
    assert!(state.on_app_ime(&Ime::Commit("家".into()), &mut tx));
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 2);
    assert!(matches!(
        &sent[0],
        EngineCommand::TextInput {
            view_id,
            event: TextInputEvent::SetMarked(text),
            ..
        } if *view_id == ViewId::new(9) && text == "か"
    ));
    assert!(matches!(
        &sent[1],
        EngineCommand::TextInput {
            view_id,
            event: TextInputEvent::Commit { text, .. },
            ..
        } if *view_id == ViewId::new(9) && text == "家"
    ));
}

#[test]
fn ime_cursor_element_routes_rune_ime_to_the_page() {
    use rune::{Env, Runtime};

    let (mut state, commands, events) = state_with_active_view(ViewId::new(10), true);
    queue(&events, frame_event(ViewId::new(10), 1, 10));
    assert!(state.drain_engine());
    queue(
        &events,
        EngineEvent::InputMethodStateChanged {
            view_id: ViewId::new(10),
            state: solene_engine::InputMethodState {
                enabled: true,
                sensitive: true,
                cursor_position: 0,
                anchor_position: 0,
                caret_rect: Some((20.0, 24.0, 2.0, 18.0)),
                input_mode: solene_engine::InputMode::Text,
            },
        },
    );
    assert!(state.drain_engine());
    let _ = take_commands(&commands);

    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(crate::shell::poll);
    rt.on_key = Some(crate::shell::key);
    rt.hooks.on_ime = Some(crate::shell::ime);
    rt.frame(0.0);
    let (px, py) = rt.find("page-surface").expect("page-surface missing");
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    rt.frame(0.0);
    rt.frame(0.0);
    assert!(
        rt.ime_area.is_some(),
        "the page caret should publish an IME area"
    );
    let _ = take_commands(&commands);

    rt.ime(Ime::Preedit("か".into(), Some((0, 3)), Vec::new()));
    rt.frame(0.0);
    rt.ime(Ime::Commit("家".into()));
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::TextInput {
            view_id,
            event: TextInputEvent::SetMarked(text),
            ..
        } if *view_id == ViewId::new(10) && text == "か"
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::TextInput {
            view_id,
            event: TextInputEvent::Commit { text, .. },
            ..
        } if *view_id == ViewId::new(10) && text == "家"
    )));
}

#[test]
fn page_surface_click_focus_and_key_routing_in_rune() {
    use rune::{Env, KeyEvent as RuneKeyEvent, Mods as RuneMods, Runtime};

    let (state, commands, _events) = state_with_active_view(ViewId::new(11), true);
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(crate::shell::poll);
    rt.on_key = Some(crate::shell::key);
    rt.frame(0.0);
    let _ = take_commands(&commands);
    assert!(!rt.state.page_focused());

    let (px, py) = rt.find("page-surface").expect("page-surface missing");
    rt.pointer_down(px, py);
    rt.pointer_up(px, py);
    rt.frame(0.0);
    assert!(rt.state.page_focused(), "clicking the page focuses it");
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetFocus {
            view_id,
            focused: true,
            ..
        } if *view_id == ViewId::new(11)
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::MouseInput { event, .. }
            if event.event_type == MouseEventType::Down
                && event.button == MouseButton::Primary
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::MouseInput { event, .. }
            if event.event_type == MouseEventType::Up
                && event.button == MouseButton::Primary
    )));

    rt.key(RuneKeyEvent {
        key: Key::Text("a".into()),
        mods: RuneMods::NONE,
    });
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::KeyInput { event, .. }
            if event.event_type == KeyEventType::Down
                && event.code_point == u32::from('a')
    )));
    rt.key_up(RuneKeyEvent {
        key: Key::Text("a".into()),
        mods: RuneMods::NONE,
    });
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::KeyInput { event, .. }
            if event.event_type == KeyEventType::Up
    )));

    // Tab goes to the page while it has focus.
    rt.key(RuneKeyEvent {
        key: Key::Tab,
        mods: RuneMods::NONE,
    });
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::KeyInput { event, .. }
            if event.event_type == KeyEventType::Down && event.key_code == 0x09
    )));
    rt.key_up(RuneKeyEvent {
        key: Key::Tab,
        mods: RuneMods::NONE,
    });
    rt.frame(0.0);
    let _ = take_commands(&commands);

    // Clicking the address bar moves focus and stops page key delivery.
    let (ax, ay) = rt.find("address-input").expect("address-input missing");
    rt.pointer_down(ax, ay);
    rt.pointer_up(ax, ay);
    rt.frame(0.0);
    assert!(!rt.state.page_focused());
    assert_eq!(rt.state.focused_key.as_deref(), Some("address-input"));
    let sent = take_commands(&commands);
    assert!(
        sent.iter()
            .any(|command| matches!(command, EngineCommand::SetFocus { focused: false, .. }))
    );
    rt.key(RuneKeyEvent {
        key: Key::Text("b".into()),
        mods: RuneMods::NONE,
    });
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(
        sent.iter()
            .all(|command| !matches!(command, EngineCommand::KeyInput { .. })),
        "typing in the address bar must not reach the page"
    );
    assert!(rt.state.address_edit.text.contains('b'));
}
