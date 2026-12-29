use super::*;

#[test]
fn sidebar_width_clamps_drags_and_snaps() {
    assert_eq!(clamp_sidebar_width(100.0), SIDEBAR_MIN);
    assert_eq!(clamp_sidebar_width(500.0), SIDEBAR_MAX);
    assert_eq!(clamp_sidebar_width(f32::NAN), SIDEBAR_DEFAULT);
    assert_eq!(clamp_sidebar_width(f32::INFINITY), SIDEBAR_DEFAULT);

    assert_eq!(snap_sidebar_width(192.0), 200.0);
    assert_eq!(snap_sidebar_width(208.0), 200.0);
    assert_eq!(snap_sidebar_width(209.0), 209.0);
    assert_eq!(snap_sidebar_width(191.0), 191.0);
    assert_eq!(snap_sidebar_width(100.0), 160.0);
    assert_eq!(snap_sidebar_width(500.0), 360.0);

    let mut state = simple_state();
    assert_eq!(state.effective_sidebar_width(), 200.0);
    state.config.layout.sidebar_width = 400;
    assert_eq!(state.effective_sidebar_width(), 360.0);
    state.config.layout.sidebar_width = 10;
    assert_eq!(state.effective_sidebar_width(), 160.0);

    state.config.layout.sidebar_width = 200;
    state.config.layout.collapsed = true;
    assert_eq!(state.effective_sidebar_width(), SIDEBAR_COLLAPSED);
    state.toggle_sidebar();
    assert_eq!(state.effective_sidebar_width(), 200.0);

    // The layout, and with it the page, changes once: when the grip is let go.
    let drag = |state: &mut State, dx: f32, cancelled: bool| {
        let before = state.effective_sidebar_width();
        state.sidebar_drag_start();
        state.sidebar_drag_to(dx);
        assert_eq!(state.effective_sidebar_width(), before);
        state.sidebar_drag_end(cancelled, &mut Tx::default());
        state.effective_sidebar_width()
    };
    assert_eq!(drag(&mut state, 100.0, false), 300.0);
    assert_eq!(drag(&mut state, 40.0, true), 300.0);
    assert_eq!(drag(&mut state, -103.0, false), 200.0);
    assert_eq!(drag(&mut state, -120.0, false), SIDEBAR_COLLAPSED);
    assert_eq!(drag(&mut state, 160.0, false), 200.0);

    state.config.layout.sidebar_side = SidebarSide::Right;
    assert_eq!(drag(&mut state, -60.0, false), 260.0);

    state.resize_sidebar_by(15.0);
    assert_eq!(state.effective_sidebar_width(), 275.0);
}

#[test]
fn tab_and_bookmark_actions_update_state() {
    let mut state = simple_state();
    assert_eq!(state.browser.tabs.len(), 1);
    let first = state.browser.active_tab_id().unwrap();
    state.toggle_pins(&[first]);
    assert!(state.browser.tab(first).unwrap().pinned);

    state.new_tab();
    assert_eq!(state.browser.tabs.len(), 2);
    let second = state.browser.active_tab_id().unwrap();
    assert_ne!(second, first);

    state.select_tab(first);
    assert_eq!(state.browser.active_tab_id(), Some(first));
    state.browser.set_pinned(second, false);
    assert!(!state.browser.tab(second).unwrap().pinned);

    state.step_tab(1);
    assert_eq!(state.browser.active_tab_id(), Some(second));
    state.close_tab(second);
    assert_eq!(state.browser.tabs.len(), 1);
    assert_eq!(state.browser.active_tab_id(), Some(first));

    state.navigate_active("https://example.com/");
    assert!(state.can_bookmark());
    assert!(!state.bookmarked_active());
    crate::parts::library::toggle_active(&mut state);
    assert!(state.bookmarked_active());
    crate::parts::library::toggle_active(&mut state);
    assert!(!state.bookmarked_active());
}

#[test]
fn navigation_creates_views_and_maps_engine_events() {
    let (mut state, commands, events) = fake_state();
    state.viewport = ViewportSize::new(900, 600, 2.0);
    state.navigate_active("example.com");
    let tab_id = state.browser.active_tab_id().unwrap();
    assert!(state.browser.tab(tab_id).unwrap().is_loading());

    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    match &sent[0] {
        EngineCommand::CreateView {
            request_id,
            options,
        } => {
            assert_eq!(*request_id, RequestId::new(1));
            assert_eq!(options.url, "https://example.com");
            assert_eq!(options.viewport, ViewportSize::new(900, 600, 2.0));
            assert!(!options.private);
            assert!(options.opener.is_none());
        }
        other => panic!("expected CreateView, got {other:?}"),
    }

    queue(
        &events,
        EngineEvent::Reply {
            request_id: RequestId::new(1),
            reply: Ok(EngineReply::ViewCreated {
                view_id: ViewId::new(7),
            }),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(
        state.browser.tab(tab_id).unwrap().view,
        Some(ViewId::new(7))
    );
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        &sent[0],
        EngineCommand::SetVisible {
            request_id,
            view_id,
            visible: true,
        } if *request_id == RequestId::new(2) && *view_id == ViewId::new(7)
    ));

    queue(
        &events,
        EngineEvent::LoadStarted {
            view_id: ViewId::new(7),
            url: "https://example.com".to_string(),
        },
    );
    queue(
        &events,
        EngineEvent::TitleChanged {
            view_id: ViewId::new(7),
            title: "Example Domain".to_string(),
        },
    );
    queue(
        &events,
        EngineEvent::LoadProgress {
            view_id: ViewId::new(7),
            progress: 0.5,
        },
    );
    queue(
        &events,
        EngineEvent::HistoryChanged {
            view_id: ViewId::new(7),
            can_go_back: false,
            can_go_forward: true,
            position: 1,
            length: 3,
        },
    );
    queue(
        &events,
        EngineEvent::LoadFinished {
            view_id: ViewId::new(7),
            url: "https://example.com".to_string(),
        },
    );
    assert!(state.drain_engine());
    let tab = state.browser.tab(tab_id).unwrap();
    assert_eq!(tab.url, "https://example.com");
    assert_eq!(tab.title, "Example Domain");
    assert_eq!(tab.navigation.load, LoadState::Loaded);
    assert!(tab.navigation.can_go_back, "the start page comes before it");
    assert!(tab.navigation.can_go_forward);
    assert_eq!(state.address_edit.text, "https://example.com");

    queue(
        &events,
        EngineEvent::FrameReady {
            view_id: ViewId::new(7),
            frame_id: FrameId::new(3),
            frame: FrameData::Cpu(CpuFrame {
                width: 1,
                height: 1,
                stride: 4,
                format: PixelFormat::Bgra8888Premultiplied,
                pixels: vec![0, 0, 0, 255],
            }),
        },
    );
    assert!(state.drain_engine());
    assert!(state.surface_of(ViewId::new(7)).is_some());
    let mut sent = take_commands(&commands);
    // The site panel asks about every page that arrived.
    sent.retain(|command| !matches!(command, EngineCommand::GetSiteInfo { .. }));
    assert_eq!(sent.len(), 1);
    match &sent[0] {
        EngineCommand::ReleaseFrame {
            view_id, frame_id, ..
        } => {
            assert_eq!(*view_id, ViewId::new(7));
            assert_eq!(*frame_id, FrameId::new(3));
        }
        other => panic!("expected ReleaseFrame, got {other:?}"),
    }

    state.navigate_active("https://github.com/");
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    match &sent[0] {
        EngineCommand::Navigate {
            request_id,
            view_id,
            url,
        } => {
            assert!(*request_id > RequestId::new(2));
            assert_eq!(*view_id, ViewId::new(7));
            assert_eq!(url, "https://github.com/");
        }
        other => panic!("expected Navigate, got {other:?}"),
    }
    assert_eq!(state.browser.tab(tab_id).unwrap().title, "github.com");
}

#[test]
fn history_reload_and_stop_commands_map_to_engine() {
    let (mut state, commands, events) = fake_state();
    let tab_id = state.browser.active_tab_id().unwrap();
    state.browser.set_view(tab_id, Some(ViewId::new(4)));
    state.go_back();
    state.go_forward();
    assert!(take_commands(&commands).is_empty());

    let at = |state: &mut State, position| {
        state.handle_engine_event(EngineEvent::HistoryChanged {
            view_id: ViewId::new(4),
            can_go_back: true,
            can_go_forward: true,
            position,
            length: 3,
        });
    };
    for position in [0, 1, 2] {
        at(&mut state, position);
    }
    state.sync_view_state();
    take_commands(&commands);
    state.go_back();
    at(&mut state, 1);
    state.go_forward();
    at(&mut state, 2);
    let sent = take_commands(&commands);
    let steps: Vec<_> = sent
        .iter()
        .map(|command| match command {
            EngineCommand::Traverse { view_id, delta, .. } => (view_id.get(), *delta),
            other => panic!("expected Traverse, got {other:?}"),
        })
        .collect();
    assert_eq!(steps, [(4, -1), (4, 1)]);

    state.reload_or_stop();
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        &sent[0],
        EngineCommand::Reload { request_id, view_id }
            if request_id.get() > 0 && *view_id == ViewId::new(4)
    ));
    assert!(state.active_is_loading());

    state.reload_or_stop();
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        &sent[0],
        EngineCommand::Stop { request_id, view_id }
            if request_id.get() > 0 && *view_id == ViewId::new(4)
    ));

    queue(
        &events,
        EngineEvent::Reply {
            request_id: sent[0].request_id().unwrap(),
            reply: Ok(EngineReply::Empty),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(
        state.browser.tab(tab_id).unwrap().navigation.load,
        LoadState::Loaded
    );
}

#[test]
fn engine_errors_failures_crashes_and_closed_tabs_are_handled() {
    let (mut state, commands, events) = fake_state();
    let first = state.browser.active_tab_id().unwrap();
    state.navigate_active("https://broken.example/");
    let sent = take_commands(&commands);
    let create_request = match &sent[0] {
        EngineCommand::CreateView { request_id, .. } => *request_id,
        other => panic!("expected CreateView, got {other:?}"),
    };
    queue(
        &events,
        EngineEvent::Reply {
            request_id: create_request,
            reply: Err(EngineError::Backend("boom".to_string())),
        },
    );
    assert!(state.drain_engine());
    match &state.browser.tab(first).unwrap().navigation.load {
        LoadState::Failed { message } => assert!(message.contains("boom")),
        other => panic!("expected Failed, got {other:?}"),
    }

    // A late ViewCreated for a tab that closed meanwhile closes the orphan view.
    let second = state.browser.active_tab_id().unwrap();
    state.close_tab(second);
    let _ = take_commands(&commands);
    state.close_tab(first);
    let _ = take_commands(&commands);
    let fresh = state.browser.active_tab_id().unwrap();
    state.navigate_active("https://example.com/");
    let sent = take_commands(&commands);
    let pending_request = match &sent[0] {
        EngineCommand::CreateView { request_id, .. } => *request_id,
        other => panic!("expected CreateView, got {other:?}"),
    };
    state.close_tab(fresh);
    assert_eq!(state.browser.tabs.len(), 1);
    let _ = take_commands(&commands);
    queue(
        &events,
        EngineEvent::Reply {
            request_id: pending_request,
            reply: Ok(EngineReply::ViewCreated {
                view_id: ViewId::new(9),
            }),
        },
    );
    assert!(!state.drain_engine());
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::CloseView { view_id, .. }] if *view_id == ViewId::new(9)
    ));
    assert!(state.browser.tabs.iter().all(|tab| tab.view.is_none()));

    queue(
        &events,
        EngineEvent::Reply {
            request_id: RequestId::new(9_999),
            reply: Ok(EngineReply::Empty),
        },
    );
    assert!(!state.drain_engine());

    // Error, crash, view close and popup events map to the active view's tab.
    let active = state.browser.active_tab_id().unwrap();
    state.browser.set_view(active, Some(ViewId::new(3)));
    state.mark_user_action();
    queue(
        &events,
        EngineEvent::LoadFailed {
            view_id: ViewId::new(3),
            url: "https://down.example/".to_string(),
            message: "offline".to_string(),
        },
    );
    assert!(state.drain_engine());
    let tab = state.browser.tab(active).unwrap();
    assert_eq!(tab.url, "https://down.example/");
    assert_eq!(tab.title, "down.example");
    assert!(matches!(
        &tab.navigation.load,
        LoadState::Failed { message } if message == "offline"
    ));

    queue(
        &events,
        EngineEvent::Crashed {
            view_id: ViewId::new(3),
            reason: "renderer gone".to_string(),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(
        state.browser.tab(active).unwrap().navigation.load,
        LoadState::Crashed {
            message: "renderer gone".to_string()
        }
    );

    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(12),
            opener: Some(ViewId::new(3)),
            url: "https://example.com/popup".to_string(),
            activate: true,
            is_popup: false,
            trusted: false,
        },
    );
    assert!(!state.drain_engine());
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::AnswerPopup { popup_id, accept: true, .. }]
            if *popup_id == RequestId::new(12)
    ));

    queue(
        &events,
        EngineEvent::ViewClosed {
            view_id: ViewId::new(3),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.browser.tab(active).unwrap().view, None);

    queue(
        &events,
        EngineEvent::LoadStarted {
            view_id: ViewId::new(404),
            url: "https://ignored.example/".to_string(),
        },
    );
    assert!(!state.drain_engine());
}

#[test]
fn close_tab_sends_close_view_and_viewport_changes_send_resize() {
    let (mut state, commands, _events) = fake_state();
    let tab_id = state.browser.active_tab_id().unwrap();
    state.browser.set_view(tab_id, Some(ViewId::new(6)));
    state.close_tab(tab_id);
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::CloseView { view_id, .. }] if *view_id == ViewId::new(6)
    ));
    assert_eq!(state.browser.tabs.len(), 1);
    assert!(state.browser.active_tab().unwrap().is_new_tab());

    let active = state.browser.active_tab_id().unwrap();
    state.browser.set_view(active, Some(ViewId::new(8)));
    state.update_viewport([12.0, 48.0, 800.4, 600.6], 2.0);
    assert_eq!(state.viewport, ViewportSize::new(800, 601, 2.0));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::Resize { view_id, viewport, .. }]
            if *view_id == ViewId::new(8) && *viewport == ViewportSize::new(800, 601, 2.0)
    ));
    state.update_viewport([12.0, 48.0, 800.4, 600.6], 2.0);
    assert!(take_commands(&commands).is_empty());
}

#[test]
fn superseded_create_view_replies_close_the_old_view() {
    let (mut state, commands, events) = fake_state();
    let tab = state.browser.active_tab_id().unwrap();
    state.navigate_active("https://first.example/");
    let first_request = match take_commands(&commands).as_slice() {
        [EngineCommand::CreateView { request_id, .. }] => *request_id,
        other => panic!("expected first CreateView, got {other:?}"),
    };
    state.navigate_active("https://second.example/");
    let second_request = match take_commands(&commands).as_slice() {
        [EngineCommand::CreateView { request_id, .. }] => *request_id,
        other => panic!("expected second CreateView, got {other:?}"),
    };
    assert_ne!(first_request, second_request);

    queue(
        &events,
        EngineEvent::Reply {
            request_id: first_request,
            reply: Ok(EngineReply::ViewCreated {
                view_id: ViewId::new(101),
            }),
        },
    );
    assert!(!state.drain_engine());
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::CloseView { view_id, .. }] if *view_id == ViewId::new(101)
    ));
    assert_eq!(state.browser.tab(tab).unwrap().view, None);

    queue(
        &events,
        EngineEvent::Reply {
            request_id: second_request,
            reply: Ok(EngineReply::ViewCreated {
                view_id: ViewId::new(102),
            }),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.browser.tab(tab).unwrap().view, Some(ViewId::new(102)));
    assert!(state.pending_creates.is_empty());
}

#[test]
fn view_closed_reports_repaint_when_tab_was_already_detached() {
    let (mut state, _commands, events) = state_with_active_view(ViewId::new(31), true);
    queue(
        &events,
        EngineEvent::DialogRequested {
            dialog_id: RequestId::new(60),
            view_id: ViewId::new(31),
            kind: solene_engine::DialogKind::Prompt,
            message: "Name?".to_string(),
            default_text: String::new(),
        },
    );
    assert!(state.drain_engine());
    let tab = state.tab_for_view(ViewId::new(31)).unwrap();
    state.browser.set_view(tab, None);
    queue(
        &events,
        EngineEvent::ViewClosed {
            view_id: ViewId::new(31),
        },
    );
    assert!(
        state.drain_engine(),
        "pruning a dialog for a detached view must still request a repaint"
    );
    assert_eq!(state.dialogs.dialog_count(), 0);
}

#[test]
fn page_without_a_view_does_not_swallow_tab_navigation() {
    let (mut state, commands, _events) = fake_state();
    let mut tx = Tx::default();
    assert!(!state.on_page_key_down(&key_event(Key::Tab, Mods::NONE), &mut tx));
    assert!(!state.on_page_key_down(&key_event(Key::Text("x".to_string()), Mods::NONE), &mut tx));
    assert!(take_commands(&commands).is_empty());

    // A real page view still consumes the same key for the engine.
    let (mut state, commands, _events) = state_with_active_view(ViewId::new(11), true);
    assert!(state.on_page_key_down(&key_event(Key::Tab, Mods::NONE), &mut tx));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::KeyInput { view_id, event, .. }]
            if *view_id == ViewId::new(11) && event.key_code == 0x09
    ));
}

#[test]
fn tab_key_moves_focus_off_a_failed_page_shell() {
    use rune::{Env, Runtime};

    let (state, _commands, _events) = fake_state();
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(crate::shell::poll);
    rt.on_key = Some(crate::shell::key);
    rt.update(|s, tx| {
        let tab = s.browser.active_tab_id().unwrap();
        if let Some(tab) = s.browser.tab_mut(tab) {
            tab.url = "https://offline.example/".to_string();
            tab.navigation.load = LoadState::Failed {
                message: "offline".to_string(),
            };
        }
        tx.focus("page-surface", true);
    });
    rt.frame(0.0);
    assert_eq!(
        rt.elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key)
            .as_deref(),
        Some("page-surface")
    );
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods::NONE,
    });
    rt.frame(0.0);
    let focused = rt
        .elements()
        .into_iter()
        .find(|element| element.focused)
        .and_then(|element| element.key);
    assert_eq!(focused.as_deref(), Some("page-retry"));
}
