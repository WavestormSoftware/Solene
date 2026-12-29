use crate::state::*;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rune::Mods;
use solene_core::FrameId;
use solene_engine::{CpuFrame, EngineCapabilities, FrameData, PixelFormat, WakeCallback};

pub(crate) type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
pub(crate) type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

pub(crate) struct FakeEngine {
    commands: CommandLog,
    events: EventQueue,
}

impl FakeEngine {
    pub(crate) fn new() -> (Self, CommandLog, EventQueue) {
        let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
        let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
        (
            Self {
                commands: Arc::clone(&commands),
                events: Arc::clone(&events),
            },
            commands,
            events,
        )
    }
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

pub(crate) fn fake_state() -> (State, CommandLog, EventQueue) {
    let (engine, commands, events) = FakeEngine::new();
    (State::for_test(Box::new(engine)), commands, events)
}

fn simple_state() -> State {
    fake_state().0
}

pub(crate) fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
    std::mem::take(&mut *commands.lock().unwrap())
}

pub(crate) fn queue(events: &EventQueue, event: EngineEvent) {
    events.lock().unwrap().push_back(event);
}

fn key_event(key: Key, mods: Mods) -> KeyEvent {
    KeyEvent { key, mods }
}

fn test_drag(phase: Phase) -> Drag {
    Drag {
        phase,
        x: 10.0,
        y: 10.0,
        w: 100.0,
        h: 100.0,
        start_x: 10.0,
        start_y: 10.0,
        dx: 0.0,
        dy: 0.0,
        data: 0.0,
        data_xy: [0.0; 2],
        data_rect: [0.0; 4],
        clicks: 1,
        cancelled: false,
        escaped: false,
        rtl: false,
        touch: false,
        window: [10.0, 10.0],
        screen: None,
        edge: None,
        press_mods: Mods::NONE,
        velocity: [0.0; 2],
        time: 0.0,
        frame_id: 0,
        telemetry: rune::el::PointerTelemetry::mouse(),
    }
}

pub(crate) fn ctrl_key(key: Key) -> KeyEvent {
    key_event(
        key,
        Mods {
            cmd: true,
            ctrl: true,
            ..Mods::NONE
        },
    )
}

struct TempConfig {
    path: PathBuf,
}

impl TempConfig {
    fn new(contents: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "solene-ui-config-test-{}-{}.toml",
            std::process::id(),
            next_test_id()
        ));
        std::fs::write(&path, contents).unwrap();
        Self { path }
    }

    fn write(&self, contents: &str) {
        std::fs::write(&self.path, contents).unwrap();
    }
}

impl Drop for TempConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
pub(crate) fn state_with_active_view(
    view_id: ViewId,
    loaded: bool,
) -> (State, CommandLog, EventQueue) {
    let (mut state, commands, events) = fake_state();
    let tab = state.browser.active_tab_id().unwrap();
    if let Some(tab) = state.browser.tab_mut(tab) {
        tab.url = "https://example.com/".to_string();
        tab.navigation.load = if loaded {
            LoadState::Loaded
        } else {
            LoadState::Loading { progress: None }
        };
    }
    state.browser.set_view(tab, Some(view_id));
    state.sync_view_state();
    let _ = take_commands(&commands);
    (state, commands, events)
}

pub(crate) fn frame_event(view_id: ViewId, frame_id: u64, pixel: u8) -> EngineEvent {
    EngineEvent::FrameReady {
        view_id,
        frame_id: FrameId::new(frame_id),
        frame: FrameData::Cpu(CpuFrame {
            width: 1,
            height: 1,
            stride: 4,
            format: PixelFormat::Bgra8888Premultiplied,
            pixels: vec![pixel, pixel, pixel, 255],
        }),
    }
}

mod actions;
mod address;
mod config;
mod core;
mod dialogs;
mod frames;
mod input;
mod tabs;
