use super::*;

#[test]
fn frames_accept_rgba_and_strided_pixel_layouts() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(12), true);
    let rgba = CpuFrame {
        width: 2,
        height: 2,
        stride: 12,
        format: PixelFormat::Rgba8888Premultiplied,
        pixels: vec![
            10, 20, 30, 255, 40, 50, 60, 255, 1, 2, 3, 4, 70, 80, 90, 255, 100, 110, 120, 255, 5,
            6, 7, 8,
        ],
    };
    let (converted, stride) = cpu_frame_to_byte_frame(rgba.clone());
    assert_eq!(stride, 12);
    assert!(matches!(converted.format, Format::Bgra));
    // Row 0: RGBA -> BGRA, then padding; row 1 starts after the 12-byte stride.
    assert_eq!(
        &converted.planes[0][0..8],
        &[30, 20, 10, 255, 60, 50, 40, 255]
    );
    assert_eq!(
        &converted.planes[0][12..20],
        &[90, 80, 70, 255, 120, 110, 100, 255]
    );

    queue(
        &events,
        EngineEvent::FrameReady {
            view_id: ViewId::new(12),
            frame_id: FrameId::new(1),
            frame: FrameData::Cpu(rgba),
        },
    );
    assert!(state.drain_engine());
    {
        let surface = state.surfaces.get(&ViewId::new(12)).expect("surface");
        let frame = surface.latest().expect("latest frame");
        assert_eq!(frame.size, [2, 2]);
        assert!(matches!(frame.format, Format::Bgra));
    }
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::ReleaseFrame { frame_id, .. }] if *frame_id == FrameId::new(1)
    ));

    let bgra = CpuFrame {
        width: 2,
        height: 2,
        stride: 8,
        format: PixelFormat::Bgra8888Premultiplied,
        pixels: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
    };
    let (converted, stride) = cpu_frame_to_byte_frame(bgra.clone());
    assert_eq!(stride, 8);
    assert!(matches!(converted.format, Format::Bgra));
    assert_eq!(
        &converted.planes[0],
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
    );

    // Padded RGBA rows must be swizzled at each row's real stride offset.
    let rgba_padded = CpuFrame {
        width: 2,
        height: 2,
        stride: 10,
        format: PixelFormat::Rgba8888Premultiplied,
        pixels: vec![
            1, 2, 3, 255, 4, 5, 6, 255, 90, 91, 10, 20, 30, 255, 40, 50, 60, 255, 80, 81,
        ],
    };
    let (converted, stride) = cpu_frame_to_byte_frame(rgba_padded);
    assert_eq!(stride, 10);
    assert_eq!(&converted.planes[0][0..8], &[3, 2, 1, 255, 6, 5, 4, 255]);
    assert_eq!(
        &converted.planes[0][10..18],
        &[30, 20, 10, 255, 60, 50, 40, 255]
    );

    // Opaque BGRx/RGBx formats keep their channel order and report opaque formats.
    let bgrx = CpuFrame {
        width: 1,
        height: 1,
        stride: 4,
        format: PixelFormat::Bgrx8888,
        pixels: vec![1, 2, 3, 0],
    };
    let (converted, _) = cpu_frame_to_byte_frame(bgrx);
    assert!(matches!(converted.format, Format::Bgrx));
    assert_eq!(converted.planes[0], [1, 2, 3, 0]);
    let rgbx = CpuFrame {
        width: 1,
        height: 1,
        stride: 4,
        format: PixelFormat::Rgbx8888,
        pixels: vec![1, 2, 3, 0],
    };
    let (converted, _) = cpu_frame_to_byte_frame(rgbx);
    assert!(matches!(converted.format, Format::Rgbx));
    assert_eq!(converted.planes[0], [1, 2, 3, 0]);
    queue(
        &events,
        EngineEvent::FrameReady {
            view_id: ViewId::new(12),
            frame_id: FrameId::new(2),
            frame: FrameData::Cpu(bgra),
        },
    );
    assert!(state.drain_engine());
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::ReleaseFrame { frame_id, .. }] if *frame_id == FrameId::new(2)
    ));
}

#[test]
fn a_window_without_a_graphics_chip_gets_plain_pictures() {
    let view_id = ViewId::new(30);
    let (mut state, _, _) = state_with_active_view(view_id, true);
    state.software.set(true);
    let frame = CpuFrame {
        width: 1,
        height: 2,
        stride: 8,
        format: PixelFormat::Bgra8888Premultiplied,
        pixels: vec![1, 2, 3, 255, 0, 0, 0, 0, 4, 5, 6, 255, 0, 0, 0, 0],
    };
    let frame = FrameData::Cpu(frame);
    state.handle_frame_ready(view_id, FrameId::new(1), frame, false);
    let picture = &state.plain_pictures[&view_id];
    assert_eq!(picture.size(), (1, 2));
    let rgba = picture.rgba();
    assert_eq!(rgba, [3, 2, 1, 255, 6, 5, 4, 255]);
}

#[test]
fn draining_releases_every_queued_frame_beyond_256_events() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(30), true);
    for frame_id in 1..=300u64 {
        queue(&events, frame_event(ViewId::new(30), frame_id, 7));
    }
    assert!(state.drain_engine());
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 300);
    let mut released = Vec::new();
    for command in sent {
        match command {
            EngineCommand::ReleaseFrame {
                view_id, frame_id, ..
            } => {
                assert_eq!(view_id, ViewId::new(30));
                released.push(frame_id.get());
            }
            other => panic!("expected ReleaseFrame, got {other:?}"),
        }
    }
    assert_eq!(released, (1..=300u64).collect::<Vec<_>>());
}

#[test]
fn drain_budget_bounds_work_and_marks_more_events_pending() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(33), true);
    for frame_id in 1..=1100u64 {
        queue(&events, frame_event(ViewId::new(33), frame_id, 7));
    }
    assert!(state.drain_engine());
    assert!(state.engine_drain_pending);
    let first: Vec<u64> = take_commands(&commands)
        .into_iter()
        .filter_map(|command| match command {
            EngineCommand::ReleaseFrame { frame_id, .. } => Some(frame_id.get()),
            _ => None,
        })
        .collect();
    assert_eq!(first.len(), DRAIN_EVENT_BUDGET);
    assert!(state.drain_engine());
    assert!(!state.engine_drain_pending);
    let rest: Vec<u64> = take_commands(&commands)
        .into_iter()
        .filter_map(|command| match command {
            EngineCommand::ReleaseFrame { frame_id, .. } => Some(frame_id.get()),
            _ => None,
        })
        .collect();
    assert_eq!(rest.len(), 1100 - DRAIN_EVENT_BUDGET);
    assert_eq!(
        first.into_iter().chain(rest).collect::<Vec<_>>(),
        (1..=1100u64).collect::<Vec<_>>()
    );
}

#[test]
fn viewport_measures_the_page_surface_shell_not_the_card() {
    use rune::{Env, Runtime};

    // Even on New Tab before any engine view or frame exists, the page-surface
    // shell measures its exact rect and monitor scale from frame 0.
    let (state, _commands, _events) = fake_state();
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.5),
    );
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(rt.state.viewport, ViewportSize::new(1074, 748, 1.5));

    // Loading (with the overlay loading-line visible) and Loaded keep the exact
    // same 1074x748 page-surface height with no 3 px layout shift.
    let (mut state, _commands, events) = state_with_active_view(ViewId::new(32), false);
    queue(&events, frame_event(ViewId::new(32), 1, 7));
    assert!(state.drain_engine());
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(rt.state.viewport, ViewportSize::new(1074, 748, 1.0));

    queue(
        &events,
        EngineEvent::LoadFinished {
            view_id: ViewId::new(32),
            url: "https://example.com/".to_string(),
        },
    );
    rt.update(|s, _| {
        assert!(s.drain_engine());
    });
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(rt.state.viewport, ViewportSize::new(1074, 748, 1.0));
}

#[test]
fn create_view_resizes_on_reply_only_if_viewport_changed_in_flight() {
    let (mut state, commands, events) = fake_state();
    state.viewport = ViewportSize::new(900, 600, 1.0);
    state.navigate_active("example.com");
    let create_req = match take_commands(&commands).as_slice() {
        [EngineCommand::CreateView { request_id, .. }] => *request_id,
        other => panic!("expected CreateView, got {other:?}"),
    };

    // Window resizes before CreateView finishes.
    state.update_viewport([0.0, 40.0, 1074.0, 748.0], 1.5);
    assert!(take_commands(&commands).is_empty());

    queue(
        &events,
        EngineEvent::Reply {
            request_id: create_req,
            reply: Ok(EngineReply::ViewCreated {
                view_id: ViewId::new(9),
            }),
        },
    );
    assert!(state.drain_engine());
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::Resize { view_id, viewport, .. }
            if *view_id == ViewId::new(9) && *viewport == ViewportSize::new(1074, 748, 1.5)
    )));
}

#[test]
fn update_viewport_resizes_only_active_tab_and_ignores_degenerate_rects() {
    let (mut state, commands, _events) = state_with_active_view(ViewId::new(1), true);
    let second = state.browser.new_tab("https://second.example/", "Second");
    state.browser.set_view(second, Some(ViewId::new(2)));
    state.sync_view_state();
    let _ = take_commands(&commands);

    // Degenerate / minimized rects must be ignored.
    let before = state.viewport;
    state.update_viewport([0.0, 0.0, 0.0, 0.0], 1.0);
    state.update_viewport([0.0, 0.0, f32::NAN, 700.0], 1.0);
    assert_eq!(state.viewport, before);
    assert!(take_commands(&commands).is_empty());

    // Real resize updates only the active tab's view immediately.
    state.update_viewport([201.0, 41.0, 1200.0, 820.0], 1.25);
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::Resize { view_id, viewport, .. }]
            if *view_id == ViewId::new(1) && *viewport == ViewportSize::new(1200, 820, 1.25)
    ));

    // Switching to the hidden tab catches it up to the new viewport.
    state.select_tab(second);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::Resize { view_id, viewport, .. }
            if *view_id == ViewId::new(2) && *viewport == ViewportSize::new(1200, 820, 1.25)
    )));
}

#[test]
fn frame_coalescing_releases_every_frame_and_recycles_superseded_buffers() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct RecyclingEngine {
        commands: CommandLog,
        events: EventQueue,
        recycled: Arc<AtomicUsize>,
    }

    impl Engine for RecyclingEngine {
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

        fn cpu_buffer_recycler(&self) -> Option<BufferRecycler> {
            let recycled = Arc::clone(&self.recycled);
            Some(Arc::new(move |buf| {
                assert!(buf.capacity() > 0);
                recycled.fetch_add(1, Ordering::SeqCst);
            }))
        }

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
    let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
    let recycled = Arc::new(AtomicUsize::new(0));
    let engine = RecyclingEngine {
        commands: Arc::clone(&commands),
        events: Arc::clone(&events),
        recycled: Arc::clone(&recycled),
    };
    let mut state = State::for_test(Box::new(engine));
    let tab = state.browser.active_tab_id().unwrap();
    if let Some(tab) = state.browser.tab_mut(tab) {
        tab.url = "https://example.com/".to_string();
        tab.navigation.load = LoadState::Loaded;
    }
    state.browser.set_view(tab, Some(ViewId::new(5)));
    state.sync_view_state();
    let _ = take_commands(&commands);

    for id in 1..=5u64 {
        queue(&events, frame_event(ViewId::new(5), id, id as u8));
    }
    assert!(state.drain_engine());

    // All 5 frames must be acknowledged with ReleaseFrame in order.
    let released: Vec<u64> = take_commands(&commands)
        .into_iter()
        .filter_map(|cmd| match cmd {
            EngineCommand::ReleaseFrame {
                view_id, frame_id, ..
            } if view_id == ViewId::new(5) => Some(frame_id.get()),
            _ => None,
        })
        .collect();
    assert_eq!(released, vec![1, 2, 3, 4, 5]);

    // The 4 superseded frames were recycled immediately without uploading,
    // and the surface holds the newest frame (5).
    assert_eq!(recycled.load(Ordering::SeqCst), 4);
    let latest = state
        .surfaces
        .get(&ViewId::new(5))
        .and_then(|surface| surface.latest_video_frame())
        .expect("latest frame uploaded");
    assert_eq!(latest.id(), 5);
    assert_eq!(latest.as_bytes().expect("packed bytes").planes[0][0], 5);

    // Dropping the surface recycles the 5th buffer too.
    drop(latest);
    state.surfaces.remove(&ViewId::new(5));
    assert_eq!(recycled.load(Ordering::SeqCst), 5);
}

#[test]
fn frame_for_a_missing_tab_is_still_released_once() {
    let (mut state, commands, events) = fake_state();
    queue(&events, frame_event(ViewId::new(90), 7, 1));
    assert!(!state.drain_engine());
    assert!(!state.surfaces.contains_key(&ViewId::new(90)));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
            if *view_id == ViewId::new(90) && *frame_id == FrameId::new(7)
    ));
}

#[test]
fn frames_only_push_for_the_visible_tab_and_release_once() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(7), true);
    let second_tab = state.browser.new_tab("https://second.example/", "Second");
    if let Some(tab) = state.browser.tab_mut(second_tab) {
        tab.navigation.load = LoadState::Loaded;
    }
    state.browser.set_view(second_tab, Some(ViewId::new(8)));
    state.sync_view_state();
    let _ = take_commands(&commands);

    // Active view: push the frame and release it exactly once.
    queue(&events, frame_event(ViewId::new(7), 1, 10));
    assert!(state.drain_engine());
    assert!(state.surfaces.contains_key(&ViewId::new(7)));
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        &sent[0],
        EngineCommand::ReleaseFrame { view_id, frame_id, .. }
            if *view_id == ViewId::new(7) && *frame_id == FrameId::new(1)
    ));

    // Hidden view: drop the frame without creating a surface, release it once.
    queue(&events, frame_event(ViewId::new(8), 2, 20));
    assert!(!state.drain_engine());
    assert!(!state.surfaces.contains_key(&ViewId::new(8)));
    let sent = take_commands(&commands);
    assert_eq!(sent.len(), 1);
    assert!(matches!(
        &sent[0],
        EngineCommand::ReleaseFrame { view_id, frame_id, .. }
            if *view_id == ViewId::new(8) && *frame_id == FrameId::new(2)
    ));

    // Switching tabs makes the new view visible (and refreshes it), hides the old one.
    let first_tab = state
        .browser
        .tabs
        .iter()
        .find(|tab| tab.view == Some(ViewId::new(7)))
        .unwrap()
        .id;
    state.select_tab(second_tab);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetVisible {
            view_id,
            visible: false,
            ..
        } if *view_id == ViewId::new(7)
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetVisible {
            view_id,
            visible: true,
            ..
        } if *view_id == ViewId::new(8)
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::Resize { view_id, .. } if *view_id == ViewId::new(8)
    )));

    // Now view 8 is pushed; view 7's late frame is dropped and released once.
    queue(&events, frame_event(ViewId::new(8), 3, 30));
    assert!(state.drain_engine());
    assert!(state.surfaces.contains_key(&ViewId::new(8)));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
            if *view_id == ViewId::new(8) && *frame_id == FrameId::new(3)
    ));
    queue(&events, frame_event(ViewId::new(7), 4, 40));
    assert!(!state.drain_engine());
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
            if *view_id == ViewId::new(7) && *frame_id == FrameId::new(4)
    ));

    // Hiding the window drops visible frames too, still releasing once.
    state.on_window_visibility(false);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetVisible {
            view_id,
            visible: false,
            ..
        } if *view_id == ViewId::new(8)
    )));
    queue(&events, frame_event(ViewId::new(8), 5, 50));
    assert!(!state.drain_engine());
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
            if *view_id == ViewId::new(8) && *frame_id == FrameId::new(5)
    ));
    state.select_tab(first_tab);
    // Not visible while window is hidden, so frames for the active tab stay dropped.
    queue(&events, frame_event(ViewId::new(7), 6, 60));
    assert!(!state.drain_engine());
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
            if *view_id == ViewId::new(7) && *frame_id == FrameId::new(6)
    ));
}

#[test]
fn viewport_scale_passes_through_high_dpi_and_changes_resize() {
    let (mut state, commands, _events) = state_with_active_view(ViewId::new(5), true);
    state.update_viewport([0.0, 40.0, 800.4, 600.6], 0.5);
    assert_eq!(state.viewport, ViewportSize::new(800, 601, 1.0));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::Resize { view_id, viewport, .. }]
            if *view_id == ViewId::new(5) && *viewport == ViewportSize::new(800, 601, 1.0)
    ));
    state.update_viewport([0.0, 40.0, 800.4, 600.6], 3.0);
    assert_eq!(state.viewport, ViewportSize::new(800, 601, 3.0));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::Resize { view_id, viewport, .. }]
            if *view_id == ViewId::new(5) && *viewport == ViewportSize::new(800, 601, 3.0)
    ));
    // Very high scales clamp at 4.0.
    state.update_viewport([0.0, 40.0, 800.4, 600.6], 4.5);
    assert_eq!(state.viewport, ViewportSize::new(800, 601, 4.0));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::Resize { view_id, viewport, .. }]
            if *view_id == ViewId::new(5) && *viewport == ViewportSize::new(800, 601, 4.0)
    ));
    // Same viewport and scale coalesce into no command.
    state.update_viewport([0.0, 40.0, 800.4, 600.6], 4.0);
    assert_eq!(state.viewport, ViewportSize::new(800, 601, 4.0));
    assert!(take_commands(&commands).is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn invalid_dmabuf_frame_requests_cpu_fallback_and_releases() {
    use solene_engine::{DmaBufFrame, DmaBufPlane};
    use std::os::fd::OwnedFd;

    let (mut state, commands, events) = state_with_active_view(ViewId::new(21), true);
    let _ = take_commands(&commands);
    let file = std::fs::File::open("/dev/null").expect("open /dev/null");
    let fd: OwnedFd = file.into();
    let frame = DmaBufFrame {
        width: 64,
        height: 64,
        painted_width: 64,
        painted_height: 64,
        drm_format: 0x3432_5241,
        modifier: 0,
        objects: vec![fd],
        planes: vec![DmaBufPlane {
            object_index: 0,
            offset: 0,
            pitch: 256,
        }],
    };
    queue(
        &events,
        EngineEvent::FrameReady {
            view_id: ViewId::new(21),
            frame_id: FrameId::new(77),
            frame: FrameData::DmaBuf(frame),
        },
    );
    assert!(state.drain_engine());
    assert!(state.gpu.last_error.is_some());
    assert!(state.gpu.fallback_views.contains(&ViewId::new(21)));
    assert_eq!(state.gpu.frames_dmabuf, 1);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ReleaseFrame { frame_id, .. } if *frame_id == FrameId::new(77)
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetViewCpuFrames { view_id, use_cpu: true, .. }
            if *view_id == ViewId::new(21)
    )));
}

#[cfg(target_os = "linux")]
#[test]
fn dmabuf_overallocated_buffer_imports_at_full_size_and_attaches_clean_crop() {
    use solene_engine::{DmaBufFrame, DmaBufPlane};
    use std::os::fd::OwnedFd;

    // Create a real temp file backed fd large enough for a 1024x768 BGRA linear buffer
    // while painting only a 768x512 viewport region (simulating Ladybird's +256 over-allocation).
    let tmp = std::env::temp_dir().join(format!("solene-dmabuf-crop-{}.bin", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&tmp)
        .expect("create temp backing");
    file.set_len(1024 * 768 * 4).expect("size backing");
    let fd: OwnedFd = file.into();
    let _ = std::fs::remove_file(&tmp);

    let (mut state, commands, events) = state_with_active_view(ViewId::new(22), true);
    let _ = take_commands(&commands);
    let frame = DmaBufFrame {
        width: 1024,
        height: 768,
        painted_width: 768,
        painted_height: 512,
        drm_format: 0x3432_5241, // DRM_FORMAT_ARGB8888
        modifier: 0,             // DRM_FORMAT_MOD_LINEAR
        objects: vec![fd],
        planes: vec![DmaBufPlane {
            object_index: 0,
            offset: 0,
            pitch: 1024 * 4,
        }],
    };
    queue(
        &events,
        EngineEvent::FrameReady {
            view_id: ViewId::new(22),
            frame_id: FrameId::new(88),
            frame: FrameData::DmaBuf(frame),
        },
    );
    assert!(state.drain_engine());
    assert!(state.gpu.last_error.is_none());
    assert!(!state.gpu.fallback_views.contains(&ViewId::new(22)));

    let vf = state
        .surfaces
        .get(&ViewId::new(22))
        .and_then(|s| s.latest_video_frame())
        .expect("video frame latched");
    // Coded buffer size is the full 1024x768 allocation; display size is the cropped 768x512!
    assert_eq!(vf.display().coded_size(), [1024, 768]);
    assert_eq!(vf.display().crop().width, 768);
    assert_eq!(vf.display().crop().height, 512);

    // Dropping the surface releases the VideoFrame and queues ReleaseFrame once.
    drop(vf);
    state.surfaces.remove(&ViewId::new(22));
    assert!(state.drain_frame_callbacks());
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|cmd| matches!(
        cmd,
        EngineCommand::ReleaseFrame { view_id, frame_id, .. }
            if *view_id == ViewId::new(22) && *frame_id == FrameId::new(88)
    )));
}

#[test]
fn surface_error_fallback_clears_error_once_and_keeps_later_cpu_frames() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(23), true);
    let _ = take_commands(&commands);
    state.gpu.enabled = true;
    let _ = state.surface_for_view(ViewId::new(23));
    state
        .surfaces
        .get(&ViewId::new(23))
        .expect("surface")
        .set_error(Some("bad dma-buf import".to_string()));

    assert!(state.drain_frame_callbacks());
    assert!(state.gpu.fallback_views.contains(&ViewId::new(23)));
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::SetViewCpuFrames { view_id, use_cpu: true, .. }
            if *view_id == ViewId::new(23)
    )));
    {
        let surface = state.surfaces.get(&ViewId::new(23)).expect("surface");
        assert_eq!(surface.last_error(), None);
    }

    queue(&events, frame_event(ViewId::new(23), 90, 9));
    assert!(state.drain_engine());
    let _ = state.drain_frame_callbacks();
    let surface = state.surfaces.get(&ViewId::new(23)).expect("surface");
    assert!(surface.latest().is_some());
}

#[test]
fn crash_tab_switch_and_batch_close_release_frames_and_clear_surfaces() {
    // 1. Crashing a view removes its surface and clears fallback state.
    let (mut state, commands, events) = state_with_active_view(ViewId::new(40), true);
    state.gpu.enabled = true;
    state.gpu.fallback_views.insert(ViewId::new(40));
    queue(&events, frame_event(ViewId::new(40), 1, 5));
    assert!(state.drain_engine());
    assert!(state.surfaces.contains_key(&ViewId::new(40)));
    let _ = take_commands(&commands);

    queue(
        &events,
        EngineEvent::Crashed {
            view_id: ViewId::new(40),
            reason: "boom".to_string(),
        },
    );
    assert!(state.drain_engine());
    assert!(!state.surfaces.contains_key(&ViewId::new(40)));
    assert!(!state.gpu.fallback_views.contains(&ViewId::new(40)));

    // 2. Switching away from a tab clears its held frame immediately.
    let (mut state, commands, events) = state_with_active_view(ViewId::new(41), true);
    queue(&events, frame_event(ViewId::new(41), 10, 7));
    assert!(state.drain_engine());
    assert!(
        state
            .surfaces
            .get(&ViewId::new(41))
            .and_then(|s| s.latest())
            .is_some()
    );
    let second = state.browser.new_tab("https://two.example/", "Two");
    state.browser.set_view(second, Some(ViewId::new(42)));
    state.select_tab(second);
    assert!(
        state
            .surfaces
            .get(&ViewId::new(41))
            .and_then(|s| s.latest())
            .is_none(),
        "hiding a tab must clear its held surface frame"
    );
    let _ = take_commands(&commands);

    // 3. A FrameReady followed by ViewClosed in the same batch skips upload and
    //    still releases the frame once.
    queue(&events, frame_event(ViewId::new(42), 20, 8));
    queue(
        &events,
        EngineEvent::ViewClosed {
            view_id: ViewId::new(42),
        },
    );
    assert!(state.drain_engine());
    assert!(!state.surfaces.contains_key(&ViewId::new(42)));
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|cmd| matches!(
        cmd,
        EngineCommand::ReleaseFrame { view_id, frame_id, .. }
            if *view_id == ViewId::new(42) && *frame_id == FrameId::new(20)
    )));
}
