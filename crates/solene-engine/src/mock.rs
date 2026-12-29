//! Deterministic mock engine for UI work and headless tests.
//!
//! The mock keeps no network, no GPU and no helper processes. Every command
//! is handled in memory and produces [`EngineEvent`]s in a queue. Events with
//! a delay are scheduled with [`Instant`]; a lightweight timer thread wakes the
//! UI callback when a scheduled event becomes due. The thread is stopped and
//! joined by [`Engine::shutdown`] and by dropping the engine.
//!
//! # Fake page behaviour
//!
//! * `solene://newtab` (and an empty URL) resolves immediately to the new tab
//!   state: `UrlChanged` with `solene://newtab`, `HistoryChanged`,
//!   `TitleChanged` with `"New Tab"` and `LoadFinished`. No frame is sent.
//! * `https://…` and any other ordinary URL emit `LoadStarted`, `UrlChanged`
//!   and `HistoryChanged` immediately, then three `LoadProgress` steps, a
//!   `TitleChanged` (host name, or `"Example Domain"` for `example.com`), one
//!   CPU `FrameReady` and `LoadFinished`. By default the steps take about
//!   400 ms in total.
//! * Any URL containing `error` (including `solene://error`) loads through
//!   progress and then emits `LoadFailed` with a message.
//! * `solene://crash` loads through progress and then emits `Crashed`.
//! * `solene://slow` follows the normal success path, using a slower step
//!   (about 3 s total by default) so closing or stopping mid-load can be
//!   tested.
//! * `solene://popup` follows the normal success path and emits
//!   `PopupRequested` with a fresh popup `RequestId`, `opener` set to the view
//!   and the URL `https://example.com/popup`.
//!
//! Frames are generated BGRA8888 premultiplied buffers with an opaque
//! background, a coloured header and a few content blocks. Their dimensions
//! follow the view's viewport (640×400 when the viewport is zero), capped at
//! 1280×800. `Resize` updates the viewport and regenerates any frame that is
//! still queued.
//!
//! Commands for an unknown view reply with
//! `Err(EngineError::InvalidView(view_id))`. Commands sent after `shutdown`
//! return `Err(EngineError::Closed)`. Closing a view drops all queued events
//! for it; stopping or starting a new navigation drops the old load's queued
//! events for that view.

mod downloads;
mod features;
mod find_zoom;
mod frame;
mod library;
mod pages;

use crate::{
    AutocompleteEntry, AutocompleteSource, CpuFrame, DownloadChange, DownloadEntry, DownloadStatus,
    Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, EngineReply, FrameData,
    HistoryEntry, PixelFormat, ViewportSize, WakeCallback,
};
use frame::*;
use pages::*;
use solene_core::{FrameId, RequestId, ViewId};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const DEFAULT_FRAME_WIDTH: u32 = 640;
const DEFAULT_FRAME_HEIGHT: u32 = 400;
const MAX_FRAME_WIDTH: u32 = 1280;
const MAX_FRAME_HEIGHT: u32 = 800;
const POPUP_URL: &str = "https://example.com/popup";

type WakeFn = Arc<dyn Fn() + Send + Sync>;

/// Delays used by the mock's fake page loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MockTiming {
    /// Time between consecutive load events for ordinary pages.
    pub step: Duration,
    /// Time between consecutive load events for `solene://slow`.
    pub slow_step: Duration,
}

impl MockTiming {
    pub const fn new(step: Duration, slow_step: Duration) -> Self {
        Self { step, slow_step }
    }

    /// Every load event becomes ready immediately.
    pub const fn instant() -> Self {
        Self {
            step: Duration::ZERO,
            slow_step: Duration::ZERO,
        }
    }
}

impl Default for MockTiming {
    /// Approximately 400 ms for ordinary pages (five 80 ms steps) and 3 s for
    /// `solene://slow` (five 600 ms steps).
    fn default() -> Self {
        Self {
            step: Duration::from_millis(80),
            slow_step: Duration::from_millis(600),
        }
    }
}

/// Mock [`Engine`] backed by an in-memory event queue.
pub struct MockEngine {
    shared: Arc<MockShared>,
    timer: Mutex<Option<JoinHandle<()>>>,
}

struct MockShared {
    state: Mutex<MockState>,
    signal: Condvar,
    shutdown: AtomicBool,
}

struct MockState {
    closed: bool,
    timing: MockTiming,
    next_view_id: u64,
    next_popup_id: u64,
    next_frame_id: u64,
    next_download_id: u64,
    views: BTreeMap<ViewId, MockView>,
    history: Vec<HistoryEntry>,
    downloads: Vec<DownloadEntry>,
    suggestions_enabled: bool,
    search_engine: String,
    queue: VecDeque<QueuedEvent>,
    wake: Option<WakeFn>,
}

struct MockView {
    url: String,
    viewport: ViewportSize,
    private: bool,
    history: Vec<String>,
    history_index: usize,
    zoom: f64,
    muted: bool,
    find_query: String,
    find_match: u32,
    find_total: u32,
}

struct QueuedEvent {
    due: Instant,
    view: Option<ViewId>,
    event: EngineEvent,
}

impl MockEngine {
    pub fn new() -> Self {
        Self::with_timing(MockTiming::default())
    }

    /// Creates a mock engine with explicit step delays.
    pub fn with_timing(timing: MockTiming) -> Self {
        let shared = Arc::new(MockShared {
            state: Mutex::new(MockState {
                closed: false,
                timing,
                next_view_id: 1,
                next_popup_id: 1,
                next_frame_id: 1,
                next_download_id: 1,
                views: BTreeMap::new(),
                history: Vec::new(),
                downloads: Vec::new(),
                suggestions_enabled: false,
                search_engine: "duckduckgo".to_string(),
                queue: VecDeque::new(),
                wake: None,
            }),
            signal: Condvar::new(),
            shutdown: AtomicBool::new(false),
        });
        let timer_shared = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("solene-mock-timer".to_string())
            .spawn(move || timer_loop(timer_shared))
            .expect("failed to spawn mock engine timer thread");
        Self {
            shared,
            timer: Mutex::new(Some(handle)),
        }
    }

    /// Creates a mock engine using `delay` as the step for both ordinary and
    /// slow loads. `Duration::ZERO` makes every event ready immediately.
    pub fn with_load_delay(delay: Duration) -> Self {
        Self::with_timing(MockTiming {
            step: delay,
            slow_step: delay,
        })
    }

    fn lock_state(&self) -> MutexGuard<'_, MockState> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn stop_timer(&self) {
        let first = !self.shared.shutdown.swap(true, Ordering::SeqCst);
        if first {
            {
                let mut state = self.lock_state();
                state.closed = true;
                state.views.clear();
                state.queue.clear();
                state.wake = None;
            }
            self.shared.signal.notify_all();
        }
        let handle = self
            .timer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(handle) = handle
            && handle.thread().id() != thread::current().id()
        {
            let _ = handle.join();
        }
    }
}

impl Default for MockEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for MockEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockEngine").finish_non_exhaustive()
    }
}

impl Drop for MockEngine {
    fn drop(&mut self) {
        self.stop_timer();
    }
}

impl Engine for MockEngine {
    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            cpu_frames: true,
            dmabuf_frames: false,
            popups: true,
            crash_events: true,
        }
    }

    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
        let wake = {
            let mut state = self.lock_state();
            if state.closed {
                return Err(EngineError::Closed);
            }
            dispatch(&mut state, command);
            self.shared.signal.notify_all();
            let has_ready = state
                .queue
                .iter()
                .any(|queued| queued.due <= Instant::now());
            if has_ready { state.wake.clone() } else { None }
        };
        if let Some(wake) = wake {
            wake();
        }
        Ok(())
    }

    fn poll_event(&self) -> Option<EngineEvent> {
        let mut state = self.lock_state();
        if state.closed {
            return None;
        }
        let now = Instant::now();
        let index = state.queue.iter().position(|queued| queued.due <= now)?;
        state.queue.remove(index).map(|queued| queued.event)
    }

    fn set_wake_callback(&self, callback: Option<WakeCallback>) {
        let mut state = self.lock_state();
        if state.closed {
            return;
        }
        state.wake = callback.map(WakeFn::from);
    }

    fn shutdown(&self) -> Result<(), EngineError> {
        self.stop_timer();
        Ok(())
    }
}

fn timer_loop(shared: Arc<MockShared>) {
    loop {
        let state = shared
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if shared.shutdown.load(Ordering::SeqCst) {
            break;
        }
        let now = Instant::now();
        let next_due = state
            .queue
            .iter()
            .map(|queued| queued.due)
            .filter(|due| *due > now)
            .min();
        match next_due {
            Some(due) => {
                let wait = due.saturating_duration_since(now);
                let (guard, _) = shared
                    .signal
                    .wait_timeout(state, wait)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                drop(guard);
                if shared.shutdown.load(Ordering::SeqCst) {
                    break;
                }
                if Instant::now() >= due {
                    let wake = shared
                        .state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .wake
                        .clone();
                    if let Some(wake) = wake {
                        wake();
                    }
                }
            }
            None => {
                let guard = shared
                    .signal
                    .wait(state)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                drop(guard);
            }
        }
    }
}

fn enqueue(state: &mut MockState, due: Instant, view: Option<ViewId>, event: EngineEvent) {
    state.queue.push_back(QueuedEvent { due, view, event });
}

fn enqueue_reply(
    state: &mut MockState,
    request_id: RequestId,
    reply: Result<EngineReply, EngineError>,
) {
    enqueue(
        state,
        Instant::now(),
        None,
        EngineEvent::Reply { request_id, reply },
    );
}

fn dispatch(state: &mut MockState, command: EngineCommand) {
    match command {
        EngineCommand::CreateView {
            request_id,
            options,
        } => {
            let view_id = ViewId::new(state.next_view_id);
            state.next_view_id += 1;
            let url = normalize_url(&options.url);
            let view = MockView {
                url: url.clone(),
                viewport: options.viewport,
                private: options.private,
                history: vec![url.clone()],
                history_index: 0,
                zoom: 1.0,
                muted: false,
                find_query: String::new(),
                find_match: 0,
                find_total: 0,
            };
            state.views.insert(view_id, view);
            enqueue_reply(state, request_id, Ok(EngineReply::ViewCreated { view_id }));
            start_load(state, view_id, url, false);
        }
        EngineCommand::CloseView {
            request_id,
            view_id,
        } => {
            if state.views.remove(&view_id).is_some() {
                state.queue.retain(|queued| queued.view != Some(view_id));
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    None,
                    EngineEvent::ViewClosed { view_id },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::Navigate {
            request_id,
            view_id,
            url,
        } => {
            if state.views.contains_key(&view_id) {
                let url = normalize_url(&url);
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                start_load(state, view_id, url, true);
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::Reload {
            request_id,
            view_id,
        } => {
            if let Some(url) = state.views.get(&view_id).map(|view| view.url.clone()) {
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                start_load(state, view_id, url, false);
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::Stop {
            request_id,
            view_id,
        } => {
            if state.views.contains_key(&view_id) {
                state.queue.retain(|queued| queued.view != Some(view_id));
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::GoBack {
            request_id,
            view_id,
        } => traverse(state, request_id, view_id, -1),
        EngineCommand::GoForward {
            request_id,
            view_id,
        } => traverse(state, request_id, view_id, 1),
        EngineCommand::Traverse {
            request_id,
            view_id,
            delta,
        } => traverse(state, request_id, view_id, delta),
        EngineCommand::Resize {
            request_id,
            view_id,
            viewport,
        } => {
            let known = match state.views.get_mut(&view_id) {
                Some(view) => {
                    view.viewport = viewport;
                    true
                }
                None => false,
            };
            if !known {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
                return;
            }
            for queued in state.queue.iter_mut() {
                if queued.view != Some(view_id) {
                    continue;
                }
                if let EngineEvent::FrameReady {
                    view_id: frame_view,
                    frame_id,
                    frame,
                } = &mut queued.event
                    && *frame_view == view_id
                {
                    *frame = FrameData::Cpu(make_cpu_frame(view_id, *frame_id, viewport));
                }
            }
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        EngineCommand::ReleaseFrame { request_id, .. } => {
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        EngineCommand::AnswerPopup { request_id, .. } => {
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        command @ (EngineCommand::FindInPage { .. }
        | EngineCommand::FindNext { .. }
        | EngineCommand::FindPrevious { .. }
        | EngineCommand::FindEnd { .. }
        | EngineCommand::ZoomIn { .. }
        | EngineCommand::ZoomOut { .. }
        | EngineCommand::ZoomReset { .. }) => find_zoom::run(state, command),
        EngineCommand::ContextMenuAction {
            request_id,
            view_id,
            ..
        }
        | EngineCommand::ExtensionContextMenuClick {
            request_id,
            view_id,
            ..
        } => {
            if state.views.contains_key(&view_id) {
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        command @ (EngineCommand::DownloadUrl { .. }
        | EngineCommand::DownloadAction { .. }
        | EngineCommand::SyncDownloads { .. }) => downloads::run(state, command),
        EngineCommand::AnswerPermission { request_id, .. }
        | EngineCommand::AnswerAuthentication { request_id, .. }
        | EngineCommand::AnswerFilePicker { request_id, .. }
        | EngineCommand::AnswerDownloadPath { request_id, .. } => {
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        command @ (EngineCommand::HistoryList { .. }
        | EngineCommand::HistoryRemove { .. }
        | EngineCommand::ConfigureSearch { .. }
        | EngineCommand::AutocompleteQuery { .. }) => library::run(state, command),
        EngineCommand::MouseInput { request_id, .. }
        | EngineCommand::KeyInput { request_id, .. }
        | EngineCommand::TextInput { request_id, .. }
        | EngineCommand::SetFocus { request_id, .. }
        | EngineCommand::SetVisible { request_id, .. }
        | EngineCommand::SetClipboardText { request_id, .. }
        | EngineCommand::CopySelection { request_id, .. }
        | EngineCommand::CutSelection { request_id, .. }
        | EngineCommand::PasteFromClipboard { request_id, .. }
        | EngineCommand::AnswerDialog { request_id, .. }
        | EngineCommand::AnswerClipboardRead { request_id, .. }
        | EngineCommand::ConfigurePresentationGpu { request_id, .. }
        | EngineCommand::SetViewCpuFrames { request_id, .. }
        | EngineCommand::ExtensionInstall { request_id, .. }
        | EngineCommand::AnswerExtensionInstall { request_id, .. }
        | EngineCommand::AnswerExtensionPermission { request_id, .. }
        | EngineCommand::ExtensionSetEnabled { request_id, .. }
        | EngineCommand::ExtensionRemove { request_id, .. }
        | EngineCommand::ExtensionSetPrivateAllowed { request_id, .. }
        | EngineCommand::ExtensionSetPinned { request_id, .. }
        | EngineCommand::ExtensionSetAllowUnsigned { request_id, .. }
        | EngineCommand::ExtensionClickAction { request_id, .. }
        | EngineCommand::ExtensionOpenOptions { request_id, .. }
        | EngineCommand::ExtensionToggleSidebar { request_id, .. }
        | EngineCommand::ExtensionDispatchShortcut { request_id, .. }
        | EngineCommand::ExtensionReserveShortcuts { request_id, .. }
        | EngineCommand::ExtensionClosePopup { request_id, .. }
        | EngineCommand::ExtensionWindowReport { request_id, .. }
        | EngineCommand::ExtensionWindowRequestDone { request_id, .. } => {
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        EngineCommand::ExtensionsList {
            request_id,
            view_id: _,
        } => {
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            enqueue(
                state,
                Instant::now(),
                None,
                EngineEvent::ExtensionsState {
                    request_id,
                    json: r#"{"allow_unsigned":false,"active_view":0,"extensions":[],"toolbar":[],"shortcuts":[],"sidebars":[],"popup":null,"sidebar":null}"#.to_string(),
                },
            );
        }
        other => features::run(state, other),
    }
}

#[cfg(test)]
mod tests;
