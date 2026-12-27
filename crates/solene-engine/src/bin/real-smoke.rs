//! Headless smoke test for the real LibWebView engine trait path.

use solene_core::{FrameId, RequestId, ViewId};
use solene_engine::real::{RealEngine, RealEngineMode, RealEngineOptions};
use solene_engine::{
    CreateViewOptions, Engine, EngineCommand, EngineError, EngineEvent, EngineReply, FrameData,
    ViewportSize,
};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct WakeState {
    generation: Mutex<u64>,
    condition: Condvar,
}

impl WakeState {
    fn new() -> Self {
        Self {
            generation: Mutex::new(0),
            condition: Condvar::new(),
        }
    }

    fn wake(&self) {
        let mut generation = self
            .generation
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        *generation += 1;
        self.condition.notify_all();
    }

    fn wait_for_change(&self, seen: &mut u64, timeout: Duration) {
        let generation = self
            .generation
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if *generation != *seen {
            *seen = *generation;
            return;
        }
        let (generation, _) = self
            .condition
            .wait_timeout_while(generation, timeout, |value| *value == *seen)
            .unwrap_or_else(|error| error.into_inner());
        *seen = *generation;
    }
}

struct SlowServer {
    port: u16,
    stopped: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl SlowServer {
    fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stopped = Arc::new(AtomicBool::new(false));
        let thread_stopped = stopped.clone();
        let thread = thread::spawn(move || {
            while !thread_stopped.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                        );
                        let chunk = b"<p>still loading</p>\n";
                        while !thread_stopped.load(Ordering::SeqCst) {
                            let header = format!("{:x}\r\n", chunk.len());
                            if stream.write_all(header.as_bytes()).is_err()
                                || stream.write_all(chunk).is_err()
                                || stream.write_all(b"\r\n").is_err()
                            {
                                break;
                            }
                            thread::sleep(Duration::from_millis(50));
                        }
                        let _ = stream.flush();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            port,
            stopped,
            thread: Some(thread),
        })
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/slow", self.port)
    }
}

impl Drop for SlowServer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
struct ViewTracker {
    loaded: bool,
    load_failed: bool,
    closed: bool,
    started_urls: Vec<String>,
    finished_url: String,
    frame_count: usize,
    latest_dimensions: Option<(u32, u32)>,
    latest_frame_id: Option<FrameId>,
}

struct SmokeContext {
    next_request: u64,
    create_requests: HashSet<RequestId>,
    created_view_ids: HashMap<RequestId, ViewId>,
    expected_ok_replies: HashSet<RequestId>,
    expected_error_replies: HashMap<RequestId, EngineError>,
    completed_requests: HashSet<RequestId>,
    views: HashMap<ViewId, ViewTracker>,
}

impl SmokeContext {
    fn new() -> Self {
        Self {
            next_request: 1,
            create_requests: HashSet::new(),
            created_view_ids: HashMap::new(),
            expected_ok_replies: HashSet::new(),
            expected_error_replies: HashMap::new(),
            completed_requests: HashSet::new(),
            views: HashMap::new(),
        }
    }

    fn request_id(&mut self) -> RequestId {
        let id = RequestId::new(self.next_request);
        self.next_request += 1;
        id
    }

    fn view(&mut self, id: ViewId) -> &mut ViewTracker {
        self.views.entry(id).or_default()
    }

    fn process_event(&mut self, event: EngineEvent) -> Result<(), String> {
        match event {
            EngineEvent::Reply { request_id, reply } => {
                self.completed_requests.insert(request_id);

                if let Some(expected) = self.expected_error_replies.remove(&request_id) {
                    match reply {
                        Err(error) if error == expected => return Ok(()),
                        other => {
                            return Err(format!(
                                "reply for {request_id} was {other:?}, expected {expected:?}"
                            ));
                        }
                    }
                }

                if self.create_requests.remove(&request_id) {
                    return match reply {
                        Ok(EngineReply::ViewCreated { view_id }) => {
                            self.created_view_ids.insert(request_id, view_id);
                            Ok(())
                        }
                        other => Err(format!(
                            "create reply for {request_id} did not carry a view: {other:?}"
                        )),
                    };
                }

                if self.expected_ok_replies.remove(&request_id) && reply.is_err() {
                    return Err(format!("command {request_id} failed: {:?}", reply));
                }
                if reply.is_err() {
                    return Err(format!("command {request_id} failed: {:?}", reply));
                }
            }
            EngineEvent::LoadStarted { view_id, url } => {
                self.view(view_id).started_urls.push(url);
            }
            EngineEvent::LoadFinished { view_id, url } => {
                let view = self.view(view_id);
                view.loaded = true;
                view.finished_url = url;
            }
            EngineEvent::LoadFailed {
                view_id, message, ..
            } => {
                self.view(view_id).load_failed = true;
                return Err(format!("view {view_id} failed to load: {message}"));
            }
            EngineEvent::FrameReady {
                view_id,
                frame_id,
                frame,
            } => {
                let dimensions = frame.dimensions();
                let view = self.view(view_id);
                view.frame_count += 1;
                view.latest_dimensions = Some(dimensions);
                view.latest_frame_id = Some(frame_id);
                if let FrameData::Cpu(cpu) = &frame {
                    if cpu.pixels.len() < cpu.stride as usize * cpu.height as usize {
                        return Err(format!(
                            "frame {frame_id} pixel buffer is smaller than stride * height"
                        ));
                    }
                    if cpu.width == 0 || cpu.height == 0 || cpu.stride < cpu.width * 4 {
                        return Err(format!("frame {frame_id} has invalid geometry"));
                    }
                }
            }
            EngineEvent::Crashed { view_id, reason } => {
                return Err(format!("view {view_id} crashed: {reason}"));
            }
            EngineEvent::ViewClosed { view_id } => {
                self.view(view_id).closed = true;
            }
            _ => {}
        }
        Ok(())
    }
}

fn pump_until<F>(
    engine: &RealEngine,
    wake: &WakeState,
    context: &mut SmokeContext,
    seen_wake: &mut u64,
    deadline: Instant,
    what: &str,
    mut condition: F,
) -> Result<(), String>
where
    F: FnMut(&SmokeContext) -> bool,
{
    loop {
        while let Some(event) = engine.poll_event() {
            context.process_event(event)?;
        }
        if condition(context) {
            return Ok(());
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(format!("timed out waiting for {what}"));
        }
        let remaining = deadline.saturating_duration_since(now);
        wake.wait_for_change(seen_wake, remaining.min(Duration::from_millis(100)));
    }
}

fn create_view(
    engine: &RealEngine,
    wake: &WakeState,
    context: &mut SmokeContext,
    seen_wake: &mut u64,
    url: String,
    viewport: ViewportSize,
) -> Result<ViewId, String> {
    let request_id = context.request_id();
    context.create_requests.insert(request_id);
    engine
        .send(EngineCommand::CreateView {
            request_id,
            options: CreateViewOptions {
                url,
                viewport,
                private: false,
                opener: None,
            },
        })
        .map_err(|error| format!("CreateView send failed: {error}"))?;

    pump_until(
        engine,
        wake,
        context,
        seen_wake,
        Instant::now() + Duration::from_secs(30),
        "CreateView reply",
        |context| context.created_view_ids.contains_key(&request_id),
    )?;
    context
        .created_view_ids
        .get(&request_id)
        .copied()
        .ok_or_else(|| "CreateView reply was not recorded".to_string())
}

fn run(options: RealEngineOptions) -> Result<(), String> {
    let result = (|| -> Result<(), String> {
        let engine = RealEngine::with_options(options)
            .map_err(|error| format!("RealEngine::with_options failed: {error}"))?;

        let capabilities = engine.capabilities();
        if !capabilities.cpu_frames || capabilities.dmabuf_frames {
            return Err(format!("unexpected capabilities: {capabilities:?}"));
        }

        let wake = Arc::new(WakeState::new());
        let wake_callback = wake.clone();
        let saw_wake = Arc::new(AtomicBool::new(false));
        let saw_wake_callback = saw_wake.clone();
        engine.set_wake_callback(Some(Box::new(move || {
            saw_wake_callback.store(true, Ordering::SeqCst);
            wake_callback.wake();
        })));

        let mut context = SmokeContext::new();
        let mut seen_wake = 0u64;

        let view_id = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "https://example.com".to_string(),
            ViewportSize::new(800, 600, 1.0),
        )?;

        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(60),
            "example.com load and frame",
            |context| {
                context
                    .views
                    .get(&view_id)
                    .is_some_and(|view| view.loaded && view.frame_count > 0)
            },
        )?;
        let (loaded_url, initial_dimensions) = {
            let view = context
                .views
                .get(&view_id)
                .ok_or_else(|| "missing view state".to_string())?;
            (view.finished_url.clone(), view.latest_dimensions)
        };
        if !loaded_url.contains("example.com") {
            return Err(format!("unexpected loaded URL: {loaded_url}"));
        }
        if initial_dimensions != Some((800, 600)) {
            return Err(format!(
                "unexpected initial frame dimensions: {initial_dimensions:?}"
            ));
        }
        let initial_frame_id = context
            .views
            .get(&view_id)
            .and_then(|view| view.latest_frame_id)
            .ok_or_else(|| "missing frame id".to_string())?;
        let release_request = context.request_id();
        context.expected_ok_replies.insert(release_request);
        engine
            .send(EngineCommand::ReleaseFrame {
                request_id: release_request,
                view_id,
                frame_id: initial_frame_id,
            })
            .map_err(|error| format!("ReleaseFrame send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "release reply",
            |context| context.completed_requests.contains(&release_request),
        )?;

        // Resize and wait for a frame at the new device size.
        let resize_request = context.request_id();
        context.expected_ok_replies.insert(resize_request);
        engine
            .send(EngineCommand::Resize {
                request_id: resize_request,
                view_id,
                viewport: ViewportSize::new(900, 700, 1.0),
            })
            .map_err(|error| format!("Resize send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(30),
            "resized frame",
            |context| {
                context.completed_requests.contains(&resize_request)
                    && context
                        .views
                        .get(&view_id)
                        .is_some_and(|view| view.latest_dimensions == Some((900, 700)))
            },
        )?;

        let resized_frame_id = context
            .views
            .get(&view_id)
            .and_then(|view| view.latest_frame_id)
            .ok_or_else(|| "missing resized frame id".to_string())?;
        let release_request = context.request_id();
        context.expected_ok_replies.insert(release_request);
        engine
            .send(EngineCommand::ReleaseFrame {
                request_id: release_request,
                view_id,
                frame_id: resized_frame_id,
            })
            .map_err(|error| format!("ReleaseFrame resize send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "release resized frame reply",
            |context| context.completed_requests.contains(&release_request),
        )?;

        // Close a view while it is loading a slow page.
        let server = SlowServer::start().map_err(|error| format!("slow server failed: {error}"))?;
        let slow_url = server.url();
        let slow_view_id = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            slow_url.clone(),
            ViewportSize::new(640, 480, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "slow page load start",
            |context| {
                context
                    .views
                    .get(&slow_view_id)
                    .is_some_and(|view| !view.started_urls.is_empty())
            },
        )?;
        // Keep draining events while the slow page is loading; it must not finish or fail before CloseView.
        let observe_until = Instant::now() + Duration::from_millis(300);
        loop {
            while let Some(event) = engine.poll_event() {
                context.process_event(event)?;
            }
            let view = context
                .views
                .get(&slow_view_id)
                .ok_or_else(|| "missing slow view state".to_string())?;
            if view.loaded || view.load_failed {
                return Err(format!(
                    "slow page finished before close (loaded={}, load_failed={})",
                    view.loaded, view.load_failed
                ));
            }
            let now = Instant::now();
            if now >= observe_until {
                break;
            }
            wake.wait_for_change(
                &mut seen_wake,
                (observe_until - now).min(Duration::from_millis(50)),
            );
        }
        let close_request = context.request_id();
        context.expected_ok_replies.insert(close_request);
        engine
            .send(EngineCommand::CloseView {
                request_id: close_request,
                view_id: slow_view_id,
            })
            .map_err(|error| format!("CloseView send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "close loading view",
            |context| {
                context.completed_requests.contains(&close_request)
                    && context
                        .views
                        .get(&slow_view_id)
                        .is_some_and(|view| view.closed)
            },
        )?;
        drop(server);

        // Unknown views fail with an error reply for the request ID.
        let unknown_request = context.request_id();
        context
            .expected_error_replies
            .insert(unknown_request, EngineError::InvalidView(ViewId::new(4242)));
        engine
            .send(EngineCommand::CloseView {
                request_id: unknown_request,
                view_id: ViewId::new(4242),
            })
            .map_err(|error| format!("CloseView unknown view send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "unknown view error reply",
            |context| context.completed_requests.contains(&unknown_request),
        )?;

        if !saw_wake.load(Ordering::SeqCst) {
            return Err("wake callback was never invoked".to_string());
        }

        engine
            .shutdown()
            .map_err(|error| format!("shutdown failed: {error}"))?;
        match engine.send(EngineCommand::Stop {
            request_id: RequestId::new(1_000_000),
            view_id,
        }) {
            Err(EngineError::Closed) => {}
            other => return Err(format!("command after shutdown returned {other:?}")),
        }
        drop(engine);
        Ok(())
    })();

    result
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match args.as_slice() {
        [] => RealEngineOptions {
            sdk_directory: None,
            profile_directory: None,
            mode: RealEngineMode::SmokeTest,
        },
        [flag, profile] if flag == "--normal" => RealEngineOptions {
            sdk_directory: None,
            profile_directory: Some(profile.into()),
            mode: RealEngineMode::Normal,
        },
        _ => {
            eprintln!("usage: real-smoke [--normal <absolute-profile-dir>]");
            std::process::exit(2);
        }
    };
    match run(options) {
        Ok(()) => println!("real engine smoke test passed"),
        Err(error) => {
            eprintln!("real engine smoke test failed: {error}");
            std::process::exit(1);
        }
    }
}
