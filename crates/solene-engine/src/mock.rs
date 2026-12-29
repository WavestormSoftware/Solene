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

use crate::{
    AutocompleteEntry, AutocompleteSource, CpuFrame, DownloadChange, DownloadEntry, DownloadStatus,
    Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, EngineReply, FrameData,
    HistoryEntry, PixelFormat, ViewportSize, WakeCallback,
};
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

fn normalize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "solene://newtab".to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoadKind {
    NewTab,
    Normal,
    Slow,
    Error,
    Crash,
    Popup,
}

fn classify_url(url: &str) -> LoadKind {
    let lower = url.to_ascii_lowercase();
    let path = lower.split(['?', '#']).next().unwrap_or(lower.as_str());
    let path = path.trim_end_matches('/');
    if lower.is_empty() || path == "solene://newtab" {
        LoadKind::NewTab
    } else if path == "solene://crash" {
        LoadKind::Crash
    } else if path == "solene://slow" || path.starts_with("solene://slow/") {
        LoadKind::Slow
    } else if path == "solene://popup" || path.starts_with("solene://popup/") {
        LoadKind::Popup
    } else if path == "solene://error" || lower.contains("error") {
        LoadKind::Error
    } else {
        LoadKind::Normal
    }
}

fn host_of_url(url: &str) -> Option<&str> {
    let authority_start = url.find("://").map_or(0, |index| index + 3);
    let rest = &url[authority_start..];
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next()?
    } else {
        authority.split(':').next()?
    };
    if host.is_empty() { None } else { Some(host) }
}

fn title_for_url(url: &str) -> String {
    if let Some(host) = host_of_url(url) {
        if host.eq_ignore_ascii_case("example.com") || host.eq_ignore_ascii_case("www.example.com")
        {
            return "Example Domain".to_string();
        }
        return host.to_string();
    }
    url.to_string()
}

fn frame_dimensions(viewport: ViewportSize) -> (u32, u32) {
    let width = if viewport.width == 0 {
        DEFAULT_FRAME_WIDTH
    } else {
        viewport.width.clamp(1, MAX_FRAME_WIDTH)
    };
    let height = if viewport.height == 0 {
        DEFAULT_FRAME_HEIGHT
    } else {
        viewport.height.clamp(1, MAX_FRAME_HEIGHT)
    };
    (width, height)
}

fn fill_rect(
    pixels: &mut [u8],
    stride: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    bgr: [u8; 3],
) {
    let row_stride = stride as usize;
    if row_stride == 0 {
        return;
    }
    let image_width = (row_stride / 4) as u32;
    let image_height = (pixels.len() / row_stride) as u32;
    let x_end = x.saturating_add(width).min(image_width);
    let y_end = y.saturating_add(height).min(image_height);
    for py in y..y_end {
        let row = py as usize * row_stride;
        for px in x..x_end {
            let index = row + px as usize * 4;
            pixels[index] = bgr[0];
            pixels[index + 1] = bgr[1];
            pixels[index + 2] = bgr[2];
            pixels[index + 3] = 255;
        }
    }
}

fn make_cpu_frame(view_id: ViewId, frame_id: FrameId, viewport: ViewportSize) -> CpuFrame {
    let (width, height) = frame_dimensions(viewport);
    let stride = width * 4;
    let mut pixels = vec![0u8; (stride * height) as usize];
    fill_rect(&mut pixels, stride, 0, 0, width, height, [240, 242, 244]);

    const ACCENTS: [[u8; 3]; 3] = [
        [96, 128, 240],  // warm orange
        [180, 120, 230], // pink
        [150, 190, 110], // green
    ];
    let seed = view_id.get().wrapping_add(frame_id.get());
    let accent = ACCENTS[(seed % ACCENTS.len() as u64) as usize];

    let header_height = (height / 8).max(12).min(height);
    fill_rect(&mut pixels, stride, 0, 0, width, header_height, accent);

    let margin = (width / 16).max(4);
    let card_x = margin;
    let card_y = header_height.saturating_add(margin).min(height);
    let card_w = width.saturating_sub(margin.saturating_mul(2)).max(1);
    let card_h = height.saturating_sub(card_y.saturating_add(margin)).max(1);
    fill_rect(
        &mut pixels,
        stride,
        card_x,
        card_y,
        card_w,
        card_h,
        [252, 250, 248],
    );

    let line_height = (card_h / 24).clamp(2, 16);
    let line_width_max = card_w.saturating_mul(3) / 4;
    let line_gap = line_height.saturating_mul(2);
    let line_x = card_x.saturating_add(margin);
    let mut line_y = card_y.saturating_add(margin);
    let card_bottom = card_y.saturating_add(card_h);
    for line in 0..4u32 {
        let line_width = (line_width_max / 4)
            .saturating_mul(4 - line)
            .min(card_w.saturating_sub(margin.saturating_mul(2)));
        if line_width == 0 || line_y.saturating_add(line_height) > card_bottom {
            break;
        }
        fill_rect(
            &mut pixels,
            stride,
            line_x,
            line_y,
            line_width,
            line_height,
            [214, 214, 214],
        );
        line_y = line_y.saturating_add(line_gap);
    }

    let button_w = (card_w / 6).max(8).min(card_w);
    let button_h = (card_h / 8).max(6).min(card_h);
    let button_x = card_x.saturating_add(card_w.saturating_sub(button_w.saturating_add(margin)));
    let button_y = card_y.saturating_add(card_h.saturating_sub(button_h.saturating_add(margin)));
    fill_rect(
        &mut pixels,
        stride,
        button_x,
        button_y,
        button_w,
        button_h,
        accent,
    );

    CpuFrame {
        width,
        height,
        stride,
        format: PixelFormat::Bgra8888Premultiplied,
        pixels,
    }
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
        } => {
            let moved = match state.views.get_mut(&view_id) {
                Some(view) if view.history_index > 0 => {
                    view.history_index -= 1;
                    Some(view.history[view.history_index].clone())
                }
                Some(_) => None,
                None => {
                    enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
                    return;
                }
            };
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            if let Some(url) = moved {
                start_load(state, view_id, url, false);
            } else {
                let (position, length) = history_place(state, view_id);
                let (can_go_back, can_go_forward) = (position > 0, position + 1 < length);
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::HistoryChanged {
                        view_id,
                        can_go_back,
                        can_go_forward,
                        position,
                        length,
                    },
                );
            }
        }
        EngineCommand::GoForward {
            request_id,
            view_id,
        } => {
            let moved = match state.views.get_mut(&view_id) {
                Some(view) if view.history_index + 1 < view.history.len() => {
                    view.history_index += 1;
                    Some(view.history[view.history_index].clone())
                }
                Some(_) => None,
                None => {
                    enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
                    return;
                }
            };
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            if let Some(url) = moved {
                start_load(state, view_id, url, false);
            } else {
                let (position, length) = history_place(state, view_id);
                let (can_go_back, can_go_forward) = (position > 0, position + 1 < length);
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::HistoryChanged {
                        view_id,
                        can_go_back,
                        can_go_forward,
                        position,
                        length,
                    },
                );
            }
        }
        EngineCommand::Traverse {
            request_id,
            view_id,
            delta,
        } => {
            let Some(view) = state.views.get_mut(&view_id) else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
                return;
            };
            let target = view.history_index as i64 + i64::from(delta);
            let url = usize::try_from(target)
                .ok()
                .and_then(|index| Some((index, view.history.get(index)?.clone())));
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            if let Some((index, url)) = url {
                if let Some(view) = state.views.get_mut(&view_id) {
                    view.history_index = index;
                }
                start_load(state, view_id, url, false);
            }
        }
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
        EngineCommand::FindInPage {
            request_id,
            view_id,
            query,
        } => {
            if let Some(view) = state.views.get_mut(&view_id) {
                view.find_query = query.trim().to_string();
                view.find_match = 0;
                view.find_total = if view.find_query.is_empty() {
                    0
                } else {
                    (view.find_query.chars().count() as u32 % 5) + 1
                };
                let current = view.find_match;
                let total = (view.find_total > 0).then_some(view.find_total);
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::FindInPageResult {
                        view_id,
                        current_match: current,
                        total_matches: total,
                    },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::FindNext {
            request_id,
            view_id,
        }
        | EngineCommand::FindPrevious {
            request_id,
            view_id,
        } => {
            let forward = matches!(command, EngineCommand::FindNext { .. });
            if let Some(view) = state.views.get_mut(&view_id) {
                if view.find_total > 0 {
                    view.find_match = if forward {
                        (view.find_match + 1) % view.find_total
                    } else {
                        (view.find_match + view.find_total - 1) % view.find_total
                    };
                }
                let current = view.find_match;
                let total = (view.find_total > 0).then_some(view.find_total);
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::FindInPageResult {
                        view_id,
                        current_match: current,
                        total_matches: total,
                    },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::FindEnd {
            request_id,
            view_id,
        } => {
            if let Some(view) = state.views.get_mut(&view_id) {
                view.find_query.clear();
                view.find_match = 0;
                view.find_total = 0;
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::FindInPageResult {
                        view_id,
                        current_match: 0,
                        total_matches: None,
                    },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::ZoomIn {
            request_id,
            view_id,
        }
        | EngineCommand::ZoomOut {
            request_id,
            view_id,
        }
        | EngineCommand::ZoomReset {
            request_id,
            view_id,
        } => {
            if let Some(view) = state.views.get_mut(&view_id) {
                match command {
                    EngineCommand::ZoomIn { .. } => view.zoom = (view.zoom + 0.1).min(5.0),
                    EngineCommand::ZoomOut { .. } => view.zoom = (view.zoom - 0.1).max(0.25),
                    _ => view.zoom = 1.0,
                }
                let zoom = (view.zoom * 100.0).round() / 100.0;
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::ZoomChanged { view_id, zoom },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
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
        EngineCommand::DownloadUrl {
            request_id,
            view_id,
            url,
            ..
        } => {
            if !state.views.contains_key(&view_id) {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            } else {
                let download_id = state.next_download_id;
                state.next_download_id += 1;
                let private = state.views.get(&view_id).is_some_and(|view| view.private);
                let entry = DownloadEntry {
                    id: download_id,
                    url,
                    destination: format!("/tmp/solene-download-{download_id}"),
                    status: DownloadStatus::Completed,
                    is_private: private,
                    downloaded_size: 1024,
                    total_size: Some(1024),
                    can_resume: false,
                    can_retry: false,
                    waiting_to_retry: false,
                    error: None,
                };
                state.downloads.push(entry.clone());
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    None,
                    EngineEvent::DownloadChanged {
                        change: DownloadChange::Added,
                        download: entry,
                    },
                );
            }
        }
        EngineCommand::DownloadAction {
            request_id,
            download_id,
            action,
        } => {
            use crate::DownloadAction;
            if let Some(download) = state.downloads.iter_mut().find(|d| d.id == download_id) {
                let mut removed = false;
                match action {
                    DownloadAction::Cancel => {
                        download.status = DownloadStatus::Canceled;
                    }
                    DownloadAction::Pause => download.status = DownloadStatus::Paused,
                    DownloadAction::Resume => download.status = DownloadStatus::InProgress,
                    DownloadAction::Retry => download.status = DownloadStatus::InProgress,
                    DownloadAction::Remove => {
                        removed = true;
                    }
                }
                let entry = download.clone();
                if removed {
                    state.downloads.retain(|d| d.id != download_id);
                }
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    None,
                    EngineEvent::DownloadChanged {
                        change: if removed {
                            DownloadChange::Removed
                        } else {
                            DownloadChange::Updated
                        },
                        download: entry,
                    },
                );
            } else {
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            }
        }
        EngineCommand::SyncDownloads { request_id } => {
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            for download in state.downloads.clone() {
                enqueue(
                    state,
                    Instant::now(),
                    None,
                    EngineEvent::DownloadChanged {
                        change: DownloadChange::Updated,
                        download,
                    },
                );
            }
        }
        EngineCommand::AnswerPermission { request_id, .. }
        | EngineCommand::AnswerAuthentication { request_id, .. }
        | EngineCommand::AnswerFilePicker { request_id, .. }
        | EngineCommand::AnswerDownloadPath { request_id, .. } => {
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        EngineCommand::HistoryList {
            request_id,
            query,
            offset,
            limit,
        } => {
            let query = query.trim().to_ascii_lowercase();
            let entries: Vec<HistoryEntry> = state
                .history
                .iter()
                .filter(|entry| {
                    query.is_empty()
                        || entry.url.to_ascii_lowercase().contains(&query)
                        || entry.title.to_ascii_lowercase().contains(&query)
                })
                .skip(offset as usize)
                .take(limit.min(1000) as usize)
                .cloned()
                .collect();
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            enqueue(
                state,
                Instant::now(),
                None,
                EngineEvent::HistoryListResult {
                    request_id,
                    entries,
                },
            );
        }
        EngineCommand::HistoryRemove { request_id, url } => {
            state.history.retain(|entry| entry.url != url);
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        EngineCommand::ConfigureSearch {
            request_id,
            engine,
            suggestions,
        } => {
            state.search_engine = engine;
            state.suggestions_enabled = suggestions;
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
        }
        EngineCommand::AutocompleteQuery {
            request_id,
            query,
            limit,
        } => {
            let q = query.trim().to_ascii_lowercase();
            let mut entries: Vec<AutocompleteEntry> = state
                .history
                .iter()
                .filter(|entry| {
                    q.is_empty()
                        || entry.url.to_ascii_lowercase().contains(&q)
                        || entry.title.to_ascii_lowercase().contains(&q)
                })
                .take(limit.min(20) as usize)
                .map(|entry| AutocompleteEntry {
                    url: entry.url.clone(),
                    title: entry.title.clone(),
                    subtitle: host_of_url(&entry.url).unwrap_or("History").to_string(),
                    source: AutocompleteSource::History,
                })
                .collect();
            if state.suggestions_enabled && !q.is_empty() {
                entries.push(AutocompleteEntry {
                    url: format!("https://www.duckduckgo.com/?q={}", q.replace(' ', "%20")),
                    title: format!("Search {} for “{q}”", state.search_engine),
                    subtitle: "Search suggestion".to_string(),
                    source: AutocompleteSource::Search,
                });
            }
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            enqueue(
                state,
                Instant::now(),
                None,
                EngineEvent::AutocompleteResults {
                    request_id,
                    entries,
                },
            );
        }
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
    }
}

fn history_place(state: &MockState, view_id: ViewId) -> (u32, u32) {
    state.views.get(&view_id).map_or((0, 0), |view| {
        (view.history_index as u32, view.history.len() as u32)
    })
}

fn start_load(state: &mut MockState, view_id: ViewId, url: String, push_history: bool) {
    let timing = state.timing;
    let Some(view) = state.views.get_mut(&view_id) else {
        return;
    };
    if push_history && view.history.get(view.history_index) != Some(&url) {
        view.history.truncate(view.history_index + 1);
        view.history.push(url.clone());
        view.history_index = view.history.len() - 1;
    }
    view.url = url.clone();
    let viewport = view.viewport;
    let private = view.private;
    let (position, length) = (view.history_index as u32, view.history.len() as u32);
    let (can_go_back, can_go_forward) = (position > 0, position + 1 < length);
    if !private && !url.starts_with("solene://") {
        let title = title_for_url(&url);
        if let Some(entry) = state.history.iter_mut().find(|entry| entry.url == url) {
            entry.visit_count += 1;
            if !title.is_empty() {
                entry.title = title;
            }
            entry.last_visited_unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
        } else {
            state.history.push(HistoryEntry {
                url: url.clone(),
                title,
                visit_count: 1,
                last_visited_unix: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0),
            });
        }
    }

    state.queue.retain(|queued| queued.view != Some(view_id));
    let kind = classify_url(&url);
    let now = Instant::now();

    if kind == LoadKind::NewTab {
        enqueue(
            state,
            now,
            Some(view_id),
            EngineEvent::UrlChanged {
                view_id,
                url: url.clone(),
            },
        );
        enqueue(
            state,
            now,
            Some(view_id),
            EngineEvent::HistoryChanged {
                view_id,
                can_go_back,
                can_go_forward,
                position,
                length,
            },
        );
        enqueue(
            state,
            now,
            Some(view_id),
            EngineEvent::TitleChanged {
                view_id,
                title: "New Tab".to_string(),
            },
        );
        enqueue(
            state,
            now,
            Some(view_id),
            EngineEvent::LoadFinished { view_id, url },
        );
        return;
    }

    let step = match kind {
        LoadKind::Slow => timing.slow_step,
        _ => timing.step,
    };
    let at = |slots: u32| now + step.saturating_mul(slots);

    enqueue(
        state,
        now,
        Some(view_id),
        EngineEvent::LoadStarted {
            view_id,
            url: url.clone(),
        },
    );
    enqueue(
        state,
        now,
        Some(view_id),
        EngineEvent::UrlChanged {
            view_id,
            url: url.clone(),
        },
    );
    enqueue(
        state,
        now,
        Some(view_id),
        EngineEvent::HistoryChanged {
            view_id,
            can_go_back,
            can_go_forward,
            position,
            length,
        },
    );
    for (slots, progress) in [(1, 0.3_f32), (2, 0.6_f32), (3, 0.85_f32)] {
        enqueue(
            state,
            at(slots),
            Some(view_id),
            EngineEvent::LoadProgress { view_id, progress },
        );
    }

    match kind {
        LoadKind::Error => {
            let message = format!("Mock load failed: simulated network error while loading {url}");
            enqueue(
                state,
                at(4),
                Some(view_id),
                EngineEvent::LoadFailed {
                    view_id,
                    url,
                    message,
                },
            );
        }
        LoadKind::Crash => {
            enqueue(
                state,
                at(4),
                Some(view_id),
                EngineEvent::Crashed {
                    view_id,
                    reason: "Mock renderer process crashed".to_string(),
                },
            );
        }
        _ => {
            let title = title_for_url(&url);
            enqueue(
                state,
                at(3),
                Some(view_id),
                EngineEvent::TitleChanged { view_id, title },
            );
            let frame_id = FrameId::new(state.next_frame_id);
            state.next_frame_id += 1;
            let frame = make_cpu_frame(view_id, frame_id, viewport);
            enqueue(
                state,
                at(4),
                Some(view_id),
                EngineEvent::FrameReady {
                    view_id,
                    frame_id,
                    frame: FrameData::Cpu(frame),
                },
            );
            if kind == LoadKind::Popup {
                let popup_id = RequestId::new(state.next_popup_id);
                state.next_popup_id += 1;
                enqueue(
                    state,
                    at(4),
                    Some(view_id),
                    EngineEvent::PopupRequested {
                        popup_id,
                        opener: Some(view_id),
                        url: POPUP_URL.to_string(),
                        activate: true,
                        is_popup: false,
                    },
                );
            }
            enqueue(
                state,
                at(5),
                Some(view_id),
                EngineEvent::LoadFinished { view_id, url },
            );
        }
    }
}

#[cfg(test)]
mod tests {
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
}
