use super::*;
use crate::CreateViewOptions;
use std::sync::atomic::AtomicUsize;

const VIEWPORT: ViewportSize = ViewportSize::new(640, 400, 1.0);

fn instant_engine() -> MockEngine {
    MockEngine::with_timing(MockTiming::instant())
}

fn create_command(request_id: u64, url: &str) -> EngineCommand {
    EngineCommand::CreateView {
        request_id: RequestId::new(request_id),
        options: CreateViewOptions {
            url: url.to_string(),
            viewport: VIEWPORT,
            private: false,
            opener: None,
            state: None,
        },
    }
}

fn drain(engine: &MockEngine) -> Vec<EngineEvent> {
    let mut events = Vec::new();
    while let Some(event) = engine.poll_event() {
        events.push(event);
        assert!(events.len() < 10_000, "mock event queue did not settle");
    }
    events
}

fn create_view_with_events(
    engine: &MockEngine,
    url: &str,
    request_id: u64,
) -> (ViewId, Vec<EngineEvent>) {
    engine.send(create_command(request_id, url)).unwrap();
    let events = drain(engine);
    let view_id = match events.first() {
        Some(EngineEvent::Reply {
            request_id: reply_id,
            reply: Ok(EngineReply::ViewCreated { view_id }),
        }) if *reply_id == RequestId::new(request_id) => *view_id,
        other => panic!("expected ViewCreated reply, got {other:?}"),
    };
    (view_id, events)
}

fn create_view(engine: &MockEngine, url: &str, request_id: u64) -> ViewId {
    create_view_with_events(engine, url, request_id).0
}

fn collect_until_event(
    engine: &MockEngine,
    timeout: Duration,
    mut done: impl FnMut(&EngineEvent) -> bool,
) -> Vec<EngineEvent> {
    let deadline = Instant::now() + timeout;
    let mut events = Vec::new();
    loop {
        while let Some(event) = engine.poll_event() {
            let finished = done(&event);
            events.push(event);
            if finished {
                return events;
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for event; got {events:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

fn navigate(engine: &MockEngine, request_id: u64, view_id: ViewId, url: &str) {
    engine
        .send(EngineCommand::Navigate {
            request_id: RequestId::new(request_id),
            view_id,
            url: url.to_string(),
        })
        .unwrap();
}

fn find_history_flags(events: &[EngineEvent]) -> Vec<(bool, bool)> {
    events
        .iter()
        .filter_map(|event| match event {
            EngineEvent::HistoryChanged {
                can_go_back,
                can_go_forward,
                ..
            } => Some((*can_go_back, *can_go_forward)),
            _ => None,
        })
        .collect()
}

#[test]
fn traverse_reports_position_and_length() {
    let engine = instant_engine();
    let view_id = create_view(&engine, "https://start.test/", 1);
    for (request, url) in [(2, "https://a.test/"), (3, "https://b.test/")] {
        navigate(&engine, request, view_id, url);
    }
    engine.drain_events(usize::MAX);
    // A step past either end stays put.
    for (request, delta, expected) in [(4, -2, 0), (5, -1, 0), (6, 2, 2), (7, 1, 2)] {
        engine
            .send(EngineCommand::Traverse {
                request_id: RequestId::new(request),
                view_id,
                delta,
            })
            .unwrap();
        let events = engine.drain_events(usize::MAX);
        let reported = events.iter().find_map(|event| match event {
            EngineEvent::HistoryChanged {
                position, length, ..
            } => Some((*position, *length)),
            _ => None,
        });
        assert_eq!(reported, Some((expected, 3)), "delta {delta}: {events:?}");
    }
}

#[test]
fn capabilities_match_mock_contract() {
    let engine = instant_engine();
    assert_eq!(
        engine.capabilities(),
        EngineCapabilities {
            cpu_frames: true,
            dmabuf_frames: false,
            popups: true,
            crash_events: true,
        }
    );
}

#[test]
fn create_view_replies_view_created_then_loads_new_tab() {
    let engine = instant_engine();
    engine
        .send(EngineCommand::CreateView {
            request_id: RequestId::new(7),
            options: CreateViewOptions {
                url: String::new(),
                viewport: VIEWPORT,
                private: true,
                opener: None,
                state: None,
            },
        })
        .unwrap();
    let events = drain(&engine);
    assert_eq!(events.len(), 5);
    assert!(matches!(
        &events[0],
        EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::ViewCreated { view_id }),
        } if *request_id == RequestId::new(7) && *view_id == ViewId::new(1)
    ));
    assert!(matches!(
        &events[1],
        EngineEvent::UrlChanged { view_id, url } if *view_id == ViewId::new(1) && url == "solene://newtab"
    ));
    assert!(matches!(
        &events[2],
        EngineEvent::HistoryChanged {
            can_go_back: false,
            can_go_forward: false,
            ..
        }
    ));
    assert!(matches!(
        &events[3],
        EngineEvent::TitleChanged { title, .. } if title == "New Tab"
    ));
    assert!(matches!(
        &events[4],
        EngineEvent::LoadFinished { url, .. } if url == "solene://newtab"
    ));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadStarted { .. }))
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, EngineEvent::FrameReady { .. }))
    );

    let second = create_view(&engine, "solene://newtab", 8);
    assert_eq!(second, ViewId::new(2));
}

#[test]
fn navigate_emits_ordered_load_events_and_cpu_frame() {
    let engine = instant_engine();
    let view = create_view(&engine, "solene://newtab", 1);
    navigate(&engine, 2, view, "https://example.com/");
    let events = drain(&engine);
    assert_eq!(events.len(), 10, "{events:?}");
    assert!(matches!(
        &events[0],
        EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::Empty),
        } if *request_id == RequestId::new(2)
    ));
    assert!(matches!(
        &events[1],
        EngineEvent::LoadStarted { view_id, url } if *view_id == view && url == "https://example.com/"
    ));
    assert!(matches!(
        &events[2],
        EngineEvent::UrlChanged { view_id, url } if *view_id == view && url == "https://example.com/"
    ));
    assert!(matches!(
        &events[3],
        EngineEvent::HistoryChanged {
            can_go_back: true,
            can_go_forward: false,
            ..
        }
    ));
    let progress: Vec<f32> = events[4..7]
        .iter()
        .map(|event| match event {
            EngineEvent::LoadProgress { progress, .. } => *progress,
            other => panic!("expected LoadProgress, got {other:?}"),
        })
        .collect();
    assert_eq!(progress, vec![0.3, 0.6, 0.85]);
    assert!(matches!(
        &events[7],
        EngineEvent::TitleChanged { title, .. } if title == "Example Domain"
    ));
    match &events[8] {
        EngineEvent::FrameReady {
            view_id,
            frame_id,
            frame: FrameData::Cpu(frame),
        } => {
            assert_eq!(*view_id, view);
            assert_eq!(*frame_id, FrameId::new(1));
            assert_eq!(frame.width, 640);
            assert_eq!(frame.height, 400);
            assert_eq!(frame.stride, 640 * 4);
            assert_eq!(frame.format, PixelFormat::Bgra8888Premultiplied);
            assert_eq!(frame.pixels.len(), (frame.stride * frame.height) as usize);
            assert!(
                frame
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[3] == 255)
            );
            assert!(frame.pixels.iter().any(|&byte| byte != frame.pixels[0]));
        }
        other => panic!("expected CPU FrameReady, got {other:?}"),
    }
    assert!(matches!(
        &events[9],
        EngineEvent::LoadFinished { view_id: finished, url } if *finished == view && url == "https://example.com/"
    ));
}

#[test]
fn title_uses_host_name_for_other_sites() {
    let engine = instant_engine();
    let view = create_view(&engine, "solene://newtab", 1);
    navigate(&engine, 2, view, "https://wikipedia.org/wiki/Solene");
    let events = drain(&engine);
    assert!(events.iter().any(
        |event| matches!(event, EngineEvent::TitleChanged { title, .. } if title == "wikipedia.org")
    ));
}

#[test]
fn error_url_emits_load_failed_after_progress() {
    let engine = instant_engine();
    let view = create_view(&engine, "solene://newtab", 1);

    navigate(&engine, 2, view, "solene://error");
    let events = drain(&engine);
    let progress_count = events
        .iter()
        .filter(|event| matches!(event, EngineEvent::LoadProgress { .. }))
        .count();
    assert_eq!(progress_count, 3);
    let failed = events
        .iter()
        .find_map(|event| match event {
            EngineEvent::LoadFailed {
                view_id,
                url,
                message,
            } => Some((*view_id, url.clone(), message.clone())),
            _ => None,
        })
        .expect("LoadFailed emitted");
    assert_eq!(failed.0, view);
    assert_eq!(failed.1, "solene://error");
    assert!(failed.2.contains("error"), "{}", failed.2);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadFinished { .. }))
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, EngineEvent::FrameReady { .. }))
    );

    navigate(&engine, 3, view, "https://error.example.com/");
    let events = drain(&engine);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadFailed { .. }))
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadFinished { .. }))
    );
}

#[test]
fn crash_url_emits_crashed() {
    let engine = instant_engine();
    let view = create_view(&engine, "solene://newtab", 1);
    navigate(&engine, 2, view, "solene://crash");
    let events = drain(&engine);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, EngineEvent::LoadProgress { .. }))
            .count(),
        3
    );
    let crashed = events
        .iter()
        .find_map(|event| match event {
            EngineEvent::Crashed { view_id, reason } => Some((*view_id, reason.clone())),
            _ => None,
        })
        .expect("Crashed emitted");
    assert_eq!(crashed.0, view);
    assert!(!crashed.1.is_empty());
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadFinished { .. }))
    );
}

#[test]
fn slow_load_does_not_finish_synchronously() {
    let engine = MockEngine::with_timing(MockTiming::new(
        Duration::from_millis(5),
        Duration::from_millis(30),
    ));
    let (view, initial) = create_view_with_events(&engine, "solene://slow", 1);
    assert!(
        initial
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadStarted { .. }))
    );
    assert!(
        !initial
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadFinished { .. }))
    );

    let rest = collect_until_event(&engine, Duration::from_millis(800), |event| {
        matches!(event, EngineEvent::LoadFinished { .. })
    });
    assert!(
        rest.iter()
            .any(|event| matches!(event, EngineEvent::FrameReady { .. }))
    );
    assert_eq!(view, ViewId::new(1));
}

#[test]
fn close_view_emits_view_closed_and_drops_pending_events() {
    let engine = MockEngine::with_timing(MockTiming::new(
        Duration::from_millis(15),
        Duration::from_millis(15),
    ));
    let (view, initial) = create_view_with_events(&engine, "https://example.com", 1);
    assert!(
        initial
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadStarted { .. }))
    );
    assert!(
        !initial
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadFinished { .. }))
    );

    engine
        .send(EngineCommand::CloseView {
            request_id: RequestId::new(2),
            view_id: view,
        })
        .unwrap();
    let closed = drain(&engine);
    assert_eq!(closed.len(), 2, "{closed:?}");
    assert!(matches!(
        &closed[0],
        EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::Empty),
        } if *request_id == RequestId::new(2)
    ));
    assert!(matches!(
        &closed[1],
        EngineEvent::ViewClosed { view_id } if *view_id == view
    ));

    thread::sleep(Duration::from_millis(120));
    assert!(drain(&engine).is_empty());

    engine
        .send(EngineCommand::Navigate {
            request_id: RequestId::new(3),
            view_id: view,
            url: "https://example.com".to_string(),
        })
        .unwrap();
    let after_close = drain(&engine);
    assert!(matches!(
        &after_close[0],
        EngineEvent::Reply {
            request_id,
            reply: Err(EngineError::InvalidView(unknown)),
        } if *request_id == RequestId::new(3) && *unknown == view
    ));
}

#[test]
fn unknown_view_commands_reply_with_invalid_view() {
    let engine = instant_engine();
    let missing = ViewId::new(99);
    let request_id = RequestId::new(1);
    let commands = [
        EngineCommand::Navigate {
            request_id,
            view_id: missing,
            url: "https://example.com".to_string(),
        },
        EngineCommand::Reload {
            request_id,
            view_id: missing,
        },
        EngineCommand::Stop {
            request_id,
            view_id: missing,
        },
        EngineCommand::GoBack {
            request_id,
            view_id: missing,
        },
        EngineCommand::GoForward {
            request_id,
            view_id: missing,
        },
        EngineCommand::Resize {
            request_id,
            view_id: missing,
            viewport: VIEWPORT,
        },
        EngineCommand::CloseView {
            request_id,
            view_id: missing,
        },
    ];
    for command in commands {
        engine.send(command).unwrap();
        let events = drain(&engine);
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(matches!(
            &events[0],
            EngineEvent::Reply {
                request_id: id,
                reply: Err(EngineError::InvalidView(view_id)),
            } if *id == request_id && *view_id == missing
        ));
    }
    engine
        .send(EngineCommand::ReleaseFrame {
            request_id: RequestId::new(2),
            view_id: missing,
            frame_id: FrameId::new(1),
        })
        .unwrap();
    assert!(matches!(
        drain(&engine).as_slice(),
        [EngineEvent::Reply {
            reply: Ok(EngineReply::Empty),
            ..
        }]
    ));
}

#[test]
fn stop_cancels_pending_load_events() {
    let engine = MockEngine::with_timing(MockTiming::new(
        Duration::from_millis(15),
        Duration::from_millis(15),
    ));
    let view = create_view(&engine, "https://example.com", 1);
    let _ = drain(&engine);
    engine
        .send(EngineCommand::Stop {
            request_id: RequestId::new(2),
            view_id: view,
        })
        .unwrap();
    let events = drain(&engine);
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(matches!(
        &events[0],
        EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::Empty),
        } if *request_id == RequestId::new(2)
    ));
    thread::sleep(Duration::from_millis(120));
    assert!(drain(&engine).is_empty());
}

#[test]
fn reload_restarts_current_url() {
    let engine = instant_engine();
    let view = create_view(&engine, "solene://newtab", 1);
    navigate(&engine, 2, view, "https://example.com");
    let _ = drain(&engine);
    engine
        .send(EngineCommand::Reload {
            request_id: RequestId::new(3),
            view_id: view,
        })
        .unwrap();
    let events = drain(&engine);
    assert!(matches!(
        &events[0],
        EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::Empty),
        } if *request_id == RequestId::new(3)
    ));
    assert!(matches!(
        &events[1],
        EngineEvent::LoadStarted { url, .. } if url == "https://example.com"
    ));
    assert!(events
        .iter()
        .any(|event| matches!(event, EngineEvent::LoadFinished { url, .. } if url == "https://example.com")));
    assert_eq!(find_history_flags(&events), vec![(true, false)]);
}

#[test]
fn back_and_forward_use_history_and_report_flags() {
    let engine = instant_engine();
    let view = create_view(&engine, "solene://newtab", 1);
    navigate(&engine, 2, view, "https://example.com");
    assert_eq!(find_history_flags(&drain(&engine)), vec![(true, false)]);
    navigate(&engine, 3, view, "https://wikipedia.org");
    assert_eq!(find_history_flags(&drain(&engine)), vec![(true, false)]);

    engine
        .send(EngineCommand::GoBack {
            request_id: RequestId::new(4),
            view_id: view,
        })
        .unwrap();
    let back = drain(&engine);
    assert!(back
        .iter()
        .any(|event| matches!(event, EngineEvent::LoadFinished { url, .. } if url == "https://example.com")));
    assert_eq!(find_history_flags(&back), vec![(true, true)]);

    engine
        .send(EngineCommand::GoForward {
            request_id: RequestId::new(5),
            view_id: view,
        })
        .unwrap();
    let forward = drain(&engine);
    assert!(forward
        .iter()
        .any(|event| matches!(event, EngineEvent::LoadFinished { url, .. } if url == "https://wikipedia.org")));
    assert_eq!(find_history_flags(&forward), vec![(true, false)]);

    // Forward at the end of history still replies and reports flags.
    engine
        .send(EngineCommand::GoForward {
            request_id: RequestId::new(6),
            view_id: view,
        })
        .unwrap();
    let boundary = drain(&engine);
    assert!(matches!(
        &boundary[0],
        EngineEvent::Reply {
            reply: Ok(EngineReply::Empty),
            ..
        }
    ));
    assert_eq!(find_history_flags(&boundary), vec![(true, false)]);
}

#[test]
fn resize_updates_pending_frame_dimensions_and_replies() {
    let engine = MockEngine::with_timing(MockTiming::new(
        Duration::from_millis(10),
        Duration::from_millis(10),
    ));
    engine
        .send(EngineCommand::CreateView {
            request_id: RequestId::new(1),
            options: CreateViewOptions {
                url: "https://example.com".to_string(),
                viewport: ViewportSize::new(320, 240, 1.0),
                private: false,
                opener: None,
                state: None,
            },
        })
        .unwrap();
    let view = ViewId::new(1);
    let initial = drain(&engine);
    assert!(
        !initial
            .iter()
            .any(|event| matches!(event, EngineEvent::FrameReady { .. }))
    );

    engine
        .send(EngineCommand::Resize {
            request_id: RequestId::new(2),
            view_id: view,
            viewport: ViewportSize::new(480, 300, 1.0),
        })
        .unwrap();
    let reply = drain(&engine);
    assert!(reply.iter().any(|event| matches!(
        event,
        EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::Empty),
        } if *request_id == RequestId::new(2)
    )));

    let rest = collect_until_event(&engine, Duration::from_millis(500), |event| {
        matches!(event, EngineEvent::LoadFinished { .. })
    });
    let frame = rest
        .iter()
        .find_map(|event| match event {
            EngineEvent::FrameReady {
                frame: FrameData::Cpu(frame),
                ..
            } => Some(frame),
            _ => None,
        })
        .expect("frame emitted after resize");
    assert_eq!((frame.width, frame.height), (480, 300));
    assert_eq!(frame.stride, 480 * 4);
    assert_eq!(frame.pixels.len(), (480 * 300 * 4) as usize);
}

#[test]
fn release_frame_and_answer_popup_reply_empty() {
    let engine = instant_engine();
    let view = create_view(&engine, "solene://newtab", 1);
    engine
        .send(EngineCommand::ReleaseFrame {
            request_id: RequestId::new(2),
            view_id: view,
            frame_id: FrameId::new(1),
        })
        .unwrap();
    let released = drain(&engine);
    assert!(matches!(
        released.as_slice(),
        [EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::Empty),
        }] if *request_id == RequestId::new(2)
    ));

    engine
        .send(EngineCommand::AnswerPopup {
            request_id: RequestId::new(3),
            popup_id: RequestId::new(1),
            accept: false,
        })
        .unwrap();
    let answered = drain(&engine);
    assert!(matches!(
        answered.as_slice(),
        [EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::Empty),
        }] if *request_id == RequestId::new(3)
    ));
}

#[test]
fn popup_url_requests_popup_with_fresh_id() {
    let engine = instant_engine();
    let view = create_view(&engine, "solene://newtab", 1);
    navigate(&engine, 2, view, "solene://popup");
    let events = drain(&engine);
    let popup = events
        .iter()
        .find_map(|event| match event {
            EngineEvent::PopupRequested {
                popup_id,
                opener,
                url,
                ..
            } => Some((*popup_id, *opener, url.clone())),
            _ => None,
        })
        .expect("PopupRequested emitted");
    assert_eq!(popup.0, RequestId::new(1));
    assert_eq!(popup.1, Some(view));
    assert!(!popup.2.is_empty());
    assert!(
        events
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadFinished { .. }))
    );

    navigate(&engine, 3, view, "solene://popup");
    let events = drain(&engine);
    assert!(events.iter().any(|event| matches!(
        event,
        EngineEvent::PopupRequested { popup_id, .. } if *popup_id == RequestId::new(2)
    )));
}

#[test]
fn wake_callback_fires_for_immediate_and_scheduled_events() {
    let engine = MockEngine::with_timing(MockTiming::new(
        Duration::from_millis(10),
        Duration::from_millis(10),
    ));
    let fired = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&fired);
    engine.set_wake_callback(Some(Box::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    })));

    engine
        .send(create_command(1, "https://example.com"))
        .unwrap();
    let after_immediate = fired.load(Ordering::SeqCst);
    assert!(after_immediate >= 1, "immediate events should wake the UI");
    let initial = drain(&engine);
    assert!(
        !initial
            .iter()
            .any(|event| matches!(event, EngineEvent::LoadFinished { .. }))
    );

    let rest = collect_until_event(&engine, Duration::from_millis(800), |event| {
        matches!(event, EngineEvent::LoadFinished { .. })
    });
    assert!(
        rest.iter()
            .any(|event| matches!(event, EngineEvent::FrameReady { .. }))
    );
    assert!(
        fired.load(Ordering::SeqCst) > after_immediate,
        "timer should wake the UI for scheduled events"
    );
}

#[test]
fn shutdown_stops_timer_and_rejects_commands() {
    let engine = MockEngine::with_timing(MockTiming::new(
        Duration::from_millis(15),
        Duration::from_millis(15),
    ));
    let fired = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&fired);
    engine.set_wake_callback(Some(Box::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    })));
    engine
        .send(create_command(1, "https://example.com"))
        .unwrap();
    let _ = drain(&engine);

    engine.shutdown().unwrap();
    let after_shutdown = fired.load(Ordering::SeqCst);
    assert_eq!(
        engine.send(create_command(2, "solene://newtab")),
        Err(EngineError::Closed)
    );
    assert!(engine.poll_event().is_none());
    assert_eq!(engine.shutdown(), Ok(()));

    thread::sleep(Duration::from_millis(120));
    assert_eq!(fired.load(Ordering::SeqCst), after_shutdown);
    assert!(engine.poll_event().is_none());
}
