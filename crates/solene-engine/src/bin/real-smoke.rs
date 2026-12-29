//! Headless smoke test for the real LibWebView engine trait path.

use solene_core::{ClipboardReadId, DownloadPathId, FrameId, RequestId, ViewId};
use solene_engine::real::{RealEngine, RealEngineMode, RealEngineOptions};
use solene_engine::{
    AuthenticationRequest, AutocompleteEntry, ContextMenuRequested, CreateViewOptions, DialogKind,
    DownloadChange, DownloadEntry, Engine, EngineCommand, EngineError, EngineEvent, EngineReply,
    FilePickerRequest, FrameData, HistoryEntry, KeyEventType, KeyInput, KeyModifiers, MouseButton,
    MouseButtons, MouseEventType, MouseInput, PermissionOutcome, PermissionRequest, PointerType,
    ScrollGesturePhase, TextInputEvent, ViewportSize, WheelPrecision,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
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

struct FeatureServer {
    port: u16,
    stopped: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl FeatureServer {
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
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut request = Vec::new();
                        let mut buffer = [0u8; 1024];
                        while !request.windows(4).any(|window| window == b"\r\n\r\n")
                            && request.len() < 16_384
                        {
                            match stream.read(&mut buffer) {
                                Ok(0) => break,
                                Ok(read) => request.extend_from_slice(&buffer[..read]),
                                Err(error)
                                    if error.kind() == std::io::ErrorKind::WouldBlock
                                        || error.kind() == std::io::ErrorKind::Interrupted =>
                                {
                                    continue;
                                }
                                Err(_) => break,
                            }
                        }
                        let first_line = request
                            .split(|byte| *byte == b'\n')
                            .next()
                            .unwrap_or_default();
                        let path = std::str::from_utf8(first_line)
                            .ok()
                            .and_then(|line| line.split_whitespace().nth(1))
                            .unwrap_or("/");
                        if path == "/media.wav" {
                            let wav = silence_wav();
                            let header = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                wav.len()
                            );
                            let _ = stream.write_all(header.as_bytes());
                            let _ = stream.write_all(&wav);
                            let _ = stream.flush();
                            continue;
                        }
                        if path == "/download" {
                            let body = b"smoke download payload\n";
                            let header = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Disposition: attachment; filename=\"solene-smoke-download.txt\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = stream.write_all(header.as_bytes());
                            let _ = stream.write_all(body);
                            let _ = stream.flush();
                            continue;
                        }
                        if path == "/auth" {
                            let request_head =
                                String::from_utf8_lossy(&request).to_ascii_lowercase();
                            let authorized =
                                request_head.contains("authorization: basic qwrholnly3jlda==");
                            if authorized {
                                let body =
                                    "<!doctype html><title>Feature Auth</title><p>authorized</p>";
                                let header = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = stream.write_all(header.as_bytes());
                                let _ = stream.write_all(body.as_bytes());
                            } else {
                                let body = "<!doctype html><title>Auth Required</title>";
                                let header = format!(
                                    "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"Solene Smoke\"\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = stream.write_all(header.as_bytes());
                                let _ = stream.write_all(body.as_bytes());
                            }
                            let _ = stream.flush();
                            continue;
                        }
                        let body = match path {
                            "/text" => {
                                "<!doctype html><title>Feature Text</title><body style=\"margin:0\"><p>alpha needle omega needle</p></body>"
                            }
                            "/picker" => {
                                "<!doctype html><title>Feature Picker</title><body style=\"margin:0\"><button id=\"b\" style=\"position:fixed;left:0;top:0;width:220px;height:80px\" onclick=\"document.getElementById('f').click()\">Choose files</button><input id=\"f\" type=\"file\" multiple style=\"display:none\" onchange=\"document.title='picker:'+this.files.length+':'+Array.from(this.files).map(x=>x.name).join(',')\"></body>"
                            }
                            "/permission" => {
                                "<!doctype html><title>Feature Permission</title><script>navigator.geolocation.getCurrentPosition(()=>{document.title='geo:ok';},e=>{document.title='geo:'+e.code;});</script>"
                            }
                            "/input" => {
                                "<!doctype html><title>Feature Input</title><style>html,body{margin:0;padding:0}#f{position:fixed;left:0;top:0;width:240px;height:40px;box-sizing:border-box;border:0;margin:0;padding:2px;font:16px monospace}</style><input id=\"f\"><script>const f=document.getElementById('f');f.addEventListener('input',()=>{document.title='value:'+f.value;});document.addEventListener('visibilitychange',()=>{document.title='value:'+f.value+':vis:'+document.visibilityState;});</script>"
                            }
                            "/dialog" => {
                                "<!doctype html><title>Feature Dialog</title><script>const v=prompt('real prompt','Ada');document.title='dialog:'+(v===null?'none':v);</script>"
                            }
                            "/alert" => {
                                "<!doctype html><title>Alert Crash</title><script>alert('pending crash alert');</script>"
                            }
                            "/blank" => "<!doctype html><title>Blank Tab</title><p>blank</p>",
                            "/media" => {
                                "<!doctype html><title>Feature Media</title><audio id=\"a\" src=\"/media.wav\" autoplay></audio><video id=\"v\" src=\"/media.wav\"></video><script>try{const a=document.getElementById('a');a.play().then(()=>{document.title='media:playing';}).catch(()=>{document.title='media:blocked';});}catch(e){document.title='media:error';}try{const ctx=new (window.AudioContext||window.webkitAudioContext)();const osc=ctx.createOscillator();osc.connect(ctx.destination);osc.start();ctx.resume();}catch(e){}</script>"
                            }
                            "/clipboard" => {
                                "<!doctype html><title>Feature Clipboard</title><style>html,body{margin:0;padding:0;width:100%;height:100%}#own,#read{position:fixed;top:0;width:200px;height:300px}#own{left:0}#read{left:200px}</style><body><div id=\"own\"></div><div id=\"read\"></div><script>const finish=(p,ok,bad)=>{p.then(t=>{document.title=ok+t;}).catch(e=>{document.title=bad+e.name;});};document.getElementById('own').addEventListener('click',()=>{finish(navigator.clipboard.writeText('page clip').then(()=>navigator.clipboard.readText()),'own:','own-error:');});document.getElementById('read').addEventListener('click',()=>{finish(navigator.clipboard.readText(),'clip:','clip-error:');});</script></body>"
                            }
                            _ => "<!doctype html><title>Not Found</title>",
                        };
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(body.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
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

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.port, path)
    }
}

fn silence_wav() -> Vec<u8> {
    const SAMPLE_RATE: u32 = 8000;
    let samples = SAMPLE_RATE / 10;
    let data_len = samples * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.resize(44 + data_len as usize, 0);
    wav
}

impl Drop for FeatureServer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Clone)]
struct DialogInfo {
    dialog_id: RequestId,
    view_id: ViewId,
    kind: DialogKind,
    message: String,
    default_text: String,
}

#[derive(Default)]
struct ViewTracker {
    loaded: bool,
    load_failed: bool,
    closed: bool,
    started_urls: Vec<String>,
    finished_url: String,
    finished_count: usize,
    frame_count: usize,
    crash_count: usize,
    latest_dimensions: Option<(u32, u32)>,
    seen_dimensions: Vec<(u32, u32)>,
    latest_frame_id: Option<FrameId>,
    title: String,
    ime_events: usize,
    ime_enabled: bool,
}

struct SmokeContext {
    next_request: u64,
    create_requests: HashSet<RequestId>,
    created_view_ids: HashMap<RequestId, ViewId>,
    expected_ok_replies: HashSet<RequestId>,
    expected_error_replies: HashMap<RequestId, EngineError>,
    completed_requests: HashSet<RequestId>,
    views: HashMap<ViewId, ViewTracker>,
    expected_crashes: HashSet<ViewId>,
    dialogs: Vec<DialogInfo>,
    clipboard_changes: Vec<(ViewId, String)>,
    clipboard_read_requests: Vec<(ClipboardReadId, ViewId)>,
    find_results: Vec<(ViewId, u32, Option<u32>)>,
    zoom_changes: Vec<(ViewId, f64)>,
    context_requests: Vec<ContextMenuRequested>,
    permission_requests: Vec<PermissionRequest>,
    permission_cancellations: Vec<(solene_core::PermissionId, ViewId)>,
    authentication_requests: Vec<AuthenticationRequest>,
    authentication_cancellations: Vec<(solene_core::AuthId, ViewId)>,
    file_picker_requests: Vec<FilePickerRequest>,
    download_path_requests: Vec<(DownloadPathId, String)>,
    downloads: HashMap<u64, DownloadEntry>,
    download_changes: Vec<(DownloadChange, u64)>,
    history_results: Vec<(RequestId, Vec<HistoryEntry>)>,
    autocomplete_results: Vec<(RequestId, Vec<AutocompleteEntry>)>,
    shutdown_requested: bool,
    pending_frame_releases: HashMap<RequestId, (ViewId, FrameId)>,
    released_frames: usize,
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
            expected_crashes: HashSet::new(),
            dialogs: Vec::new(),
            clipboard_changes: Vec::new(),
            clipboard_read_requests: Vec::new(),
            find_results: Vec::new(),
            zoom_changes: Vec::new(),
            context_requests: Vec::new(),
            permission_requests: Vec::new(),
            permission_cancellations: Vec::new(),
            authentication_requests: Vec::new(),
            authentication_cancellations: Vec::new(),
            file_picker_requests: Vec::new(),
            download_path_requests: Vec::new(),
            downloads: HashMap::new(),
            download_changes: Vec::new(),
            history_results: Vec::new(),
            autocomplete_results: Vec::new(),
            shutdown_requested: false,
            pending_frame_releases: HashMap::new(),
            released_frames: 0,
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

                if let Some((view_id, frame_id)) = self.pending_frame_releases.remove(&request_id) {
                    match reply {
                        Ok(_) => {
                            self.released_frames += 1;
                            return Ok(());
                        }
                        Err(EngineError::InvalidView(_))
                            if self.views.get(&view_id).is_some_and(|view| view.closed) =>
                        {
                            // The view closed while the release command was in flight;
                            // destroying the view discarded its outstanding frame IDs.
                            self.released_frames += 1;
                            return Ok(());
                        }
                        other => {
                            return Err(format!(
                                "ReleaseFrame for view {view_id} frame {frame_id} failed: {other:?}"
                            ));
                        }
                    }
                }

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
                view.finished_count += 1;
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
                view.seen_dimensions.push(dimensions);
                view.latest_frame_id = Some(frame_id);
                if let FrameData::Cpu(cpu) = &frame {
                    if cpu.pixels.len() < cpu.stride as usize * cpu.height as usize {
                        return Err(format!(
                            "frame {frame_id} pixel buffer is smaller than stride * height"
                        ));
                    }
                    if cpu.width == 0 || cpu.height == 0 || cpu.stride != cpu.width * 4 {
                        return Err(format!(
                            "frame {frame_id} expected tightly packed stride {}x{} (got stride {})",
                            cpu.width, cpu.height, cpu.stride
                        ));
                    }
                }
            }
            EngineEvent::Crashed { view_id, reason } => {
                self.view(view_id).crash_count += 1;
                if self.expected_crashes.remove(&view_id) {
                    return Ok(());
                }
                return Err(format!("view {view_id} crashed: {reason}"));
            }
            EngineEvent::ViewClosed { view_id } => {
                self.view(view_id).closed = true;
            }
            EngineEvent::TitleChanged { view_id, title } => {
                self.view(view_id).title = title;
            }
            EngineEvent::InputMethodStateChanged { view_id, state } => {
                let view = self.view(view_id);
                view.ime_events += 1;
                view.ime_enabled = state.enabled;
            }
            EngineEvent::ClipboardChanged { view_id, text } => {
                self.clipboard_changes.push((view_id, text));
            }
            EngineEvent::ClipboardReadRequested { read_id, view_id } => {
                self.clipboard_read_requests.push((read_id, view_id));
            }
            EngineEvent::ShutdownRequested => {
                self.shutdown_requested = true;
            }
            EngineEvent::FindInPageResult {
                view_id,
                current_match,
                total_matches,
            } => {
                self.find_results
                    .push((view_id, current_match, total_matches));
            }
            EngineEvent::ZoomChanged { view_id, zoom } => {
                self.zoom_changes.push((view_id, zoom));
            }
            EngineEvent::ContextMenuRequested(request) => {
                self.context_requests.push(request);
            }
            EngineEvent::PermissionRequested(request) => {
                self.permission_requests.push(request);
            }
            EngineEvent::PermissionCancelled {
                permission_id,
                view_id,
            } => {
                self.permission_cancellations.push((permission_id, view_id));
            }
            EngineEvent::AuthenticationRequested(request) => {
                self.authentication_requests.push(request);
            }
            EngineEvent::AuthenticationCancelled { auth_id, view_id } => {
                self.authentication_cancellations.push((auth_id, view_id));
            }
            EngineEvent::FilePickerRequested(request) => {
                self.file_picker_requests.push(request);
            }
            EngineEvent::DownloadPathRequested {
                path_id,
                suggested_path,
            } => {
                self.download_path_requests.push((path_id, suggested_path));
            }
            EngineEvent::DownloadChanged { change, download } => {
                let id = download.id;
                match change {
                    DownloadChange::Removed => {
                        self.downloads.remove(&id);
                    }
                    _ => {
                        self.downloads.insert(id, download);
                    }
                }
                self.download_changes.push((change, id));
            }
            EngineEvent::HistoryListResult {
                request_id,
                entries,
            } => {
                self.history_results.push((request_id, entries));
            }
            EngineEvent::AutocompleteResults {
                request_id,
                entries,
            } => {
                self.autocomplete_results.push((request_id, entries));
            }
            EngineEvent::DialogRequested {
                dialog_id,
                view_id,
                kind,
                message,
                default_text,
            } => {
                self.dialogs.push(DialogInfo {
                    dialog_id,
                    view_id,
                    kind,
                    message,
                    default_text,
                });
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
        drain_bridge_events(engine, context)?;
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

fn process_bridge_event(
    engine: &RealEngine,
    context: &mut SmokeContext,
    event: EngineEvent,
) -> Result<(), String> {
    let frame = match &event {
        EngineEvent::FrameReady {
            view_id, frame_id, ..
        } => Some((*view_id, *frame_id)),
        _ => None,
    };
    context.process_event(event)?;
    if let Some((view_id, frame_id)) = frame {
        if context.views.get(&view_id).is_some_and(|view| view.closed) {
            return Ok(());
        }
        let request_id = context.request_id();
        context
            .pending_frame_releases
            .insert(request_id, (view_id, frame_id));
        match engine.send(EngineCommand::ReleaseFrame {
            request_id,
            view_id,
            frame_id,
        }) {
            Ok(()) => {}
            Err(EngineError::Closed) => {
                // Shutdown already destroyed views and their outstanding frames.
                context.pending_frame_releases.remove(&request_id);
            }
            Err(error) => {
                context.pending_frame_releases.remove(&request_id);
                return Err(format!(
                    "ReleaseFrame send failed for view {view_id} frame {frame_id}: {error}"
                ));
            }
        }
    }
    Ok(())
}

fn drain_bridge_events(engine: &RealEngine, context: &mut SmokeContext) -> Result<(), String> {
    while let Some(event) = engine.poll_event() {
        process_bridge_event(engine, context, event)?;
    }
    Ok(())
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
                state: None,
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

fn send_ok<F>(
    engine: &RealEngine,
    wake: &WakeState,
    context: &mut SmokeContext,
    seen_wake: &mut u64,
    what: &str,
    make_command: F,
) -> Result<(), String>
where
    F: FnOnce(RequestId) -> EngineCommand,
{
    let request_id = context.request_id();
    context.expected_ok_replies.insert(request_id);
    engine
        .send(make_command(request_id))
        .map_err(|error| format!("{what} send failed: {error}"))?;
    pump_until(
        engine,
        wake,
        context,
        seen_wake,
        Instant::now() + Duration::from_secs(15),
        what,
        |context| context.completed_requests.contains(&request_id),
    )
}

fn default_modifiers() -> KeyModifiers {
    KeyModifiers {
        alt: false,
        ctrl: false,
        shift: false,
        super_key: false,
        keypad: false,
    }
}

#[derive(Debug, Clone)]
struct ProcStat {
    pid: u32,
    comm: String,
    state: char,
    ppid: u32,
}

fn read_proc_stat(pid: u32) -> Option<ProcStat> {
    let raw = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open = raw.find('(')?;
    let close = raw.rfind(')')?;
    let comm = raw[open + 1..close].to_string();
    let rest: Vec<&str> = raw[close + 1..].split_whitespace().collect();
    if rest.len() < 2 {
        return None;
    }
    Some(ProcStat {
        pid,
        comm,
        state: rest[0].chars().next()?,
        ppid: rest[1].parse().ok()?,
    })
}

fn read_proc_sandbox(pid: u32) -> (bool, u32) {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let mut no_new_privs = false;
    let mut seccomp = 0;
    for line in status.lines() {
        if let Some(value) = line.strip_prefix("NoNewPrivs:") {
            no_new_privs = value.trim() == "1";
        } else if let Some(value) = line.strip_prefix("Seccomp:") {
            seccomp = value.trim().parse().unwrap_or(0);
        }
    }
    (no_new_privs, seccomp)
}

fn all_processes() -> Vec<ProcStat> {
    let mut processes = Vec::new();
    if let Ok(entries) = fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Ok(pid) = name.parse::<u32>() else {
                continue;
            };
            if let Some(stat) = read_proc_stat(pid) {
                processes.push(stat);
            }
        }
    }
    processes
}

fn ladybird_descendant_stats() -> Vec<ProcStat> {
    let processes = all_processes();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut by_pid = HashMap::new();
    for process in processes {
        children.entry(process.ppid).or_default().push(process.pid);
        by_pid.insert(process.pid, process);
    }
    let mut descendants = Vec::new();
    let mut stack = vec![std::process::id()];
    while let Some(pid) = stack.pop() {
        if let Some(kids) = children.get(&pid) {
            for &kid in kids {
                if let Some(info) = by_pid.get(&kid) {
                    if info.comm.starts_with("ladybird-") {
                        descendants.push(info.clone());
                    }
                    stack.push(kid);
                }
            }
        }
    }
    descendants
}

fn ladybird_helpers() -> Vec<ProcStat> {
    ladybird_descendant_stats()
}

fn ladybird_descendants() -> Vec<(u32, String)> {
    ladybird_descendant_stats()
        .into_iter()
        .map(|proc_stat| (proc_stat.pid, proc_stat.comm))
        .collect()
}

fn sandboxed_renderers() -> Vec<u32> {
    let mut renderers = Vec::new();
    for helper in ladybird_helpers() {
        if helper.comm != "ladybird-render" || helper.state == 'Z' {
            continue;
        }
        let (no_new_privs, seccomp) = read_proc_sandbox(helper.pid);
        if no_new_privs && seccomp == 2 {
            renderers.push(helper.pid);
        }
    }
    renderers
}

fn find_sandboxed_renderer() -> Result<u32, String> {
    sandboxed_renderers()
        .into_iter()
        .next()
        .ok_or_else(|| "no sandboxed ladybird-render helper found".to_string())
}

fn verify_normal_sandbox() -> Result<(), String> {
    let helpers = ladybird_helpers();
    let mut net = 0usize;
    let mut gpu = 0usize;
    let mut image = 0usize;
    let mut media = 0usize;
    let mut render = 0usize;
    let mut zygote = 0usize;
    for helper in &helpers {
        if helper.state == 'Z' {
            continue;
        }
        let (no_new_privs, seccomp) = read_proc_sandbox(helper.pid);
        let sandboxed = no_new_privs && seccomp == 2;
        match helper.comm.as_str() {
            "ladybird-render" => {
                // Exactly one unsandboxed render process is the not-yet-forked zygote.
                if sandboxed {
                    render += 1;
                } else {
                    zygote += 1;
                }
            }
            "ladybird-net" => {
                if !sandboxed {
                    return Err(format!(
                        "net helper {} is not sandboxed (NoNewPrivs={no_new_privs}, Seccomp={seccomp})",
                        helper.pid
                    ));
                }
                net += 1;
            }
            "ladybird-gpu" => {
                if !sandboxed {
                    return Err(format!(
                        "GPU helper {} is not sandboxed (NoNewPrivs={no_new_privs}, Seccomp={seccomp})",
                        helper.pid
                    ));
                }
                gpu += 1;
            }
            "ladybird-image" => {
                if !sandboxed {
                    return Err(format!(
                        "image helper {} is not sandboxed (NoNewPrivs={no_new_privs}, Seccomp={seccomp})",
                        helper.pid
                    ));
                }
                image += 1;
            }
            "ladybird-media" => {
                if !sandboxed {
                    return Err(format!(
                        "media helper {} is not sandboxed (NoNewPrivs={no_new_privs}, Seccomp={seccomp})",
                        helper.pid
                    ));
                }
                media += 1;
            }
            other => {
                if !sandboxed {
                    return Err(format!(
                        "helper {other} {} is not sandboxed (NoNewPrivs={no_new_privs}, Seccomp={seccomp})",
                        helper.pid
                    ));
                }
            }
        }
    }
    if net == 0 || gpu == 0 || render == 0 || image == 0 || media == 0 {
        return Err(format!(
            "missing sandboxed helpers: net={net} gpu={gpu} render={render} image={image} media={media}"
        ));
    }
    if zygote != 1 {
        return Err(format!(
            "normal mode must keep exactly one unsandboxed render zygote, found {zygote}"
        ));
    }
    eprintln!(
        "real-smoke: normal helpers sandboxed: net={net} gpu={gpu} render={render} zygote={zygote} image={image} media={media}"
    );
    Ok(())
}

fn verify_normal_profile(profile: &Path) -> Result<(), String> {
    let database = profile.join("data/Ladybird.db");
    let metadata = fs::metadata(&database)
        .map_err(|error| format!("normal profile missing {}: {error}", database.display()))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(format!(
            "normal profile database {} is empty",
            database.display()
        ));
    }
    let settings_path = profile.join("config/Settings.json");
    let settings = fs::read_to_string(&settings_path).map_err(|error| {
        format!(
            "normal profile missing {}: {error}",
            settings_path.display()
        )
    })?;
    let compact: String = settings.chars().filter(|c| !c.is_whitespace()).collect();
    if !compact.contains("\"crashReportSending\":\"never\"") {
        return Err("Settings.json does not disable crash reporting".to_string());
    }
    if !compact.contains("\"backgroundNetworking\":{\"enabled\":false")
        || !compact.contains("\"contentBlockerSubscriptionUpdates\":false")
    {
        return Err(
            "Settings.json does not disable background networking/filter updates".to_string(),
        );
    }
    let mut stack = vec![profile.to_path_buf()];
    while let Some(directory) = stack.pop() {
        for entry in fs::read_dir(&directory)
            .map_err(|error| format!("cannot read {}: {error}", directory.display()))?
            .flatten()
        {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.contains("crash") || name.contains("update") || name.contains("report") {
                return Err(format!(
                    "unexpected telemetry file in normal profile: {}",
                    path.display()
                ));
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                stack.push(path);
            }
        }
    }
    Ok(())
}

fn run(options: RealEngineOptions) -> Result<(), String> {
    let normal_mode = options.mode == RealEngineMode::Normal;
    let normal_profile = options.profile_directory.clone();
    (|| -> Result<(), String> {
        let engine = Arc::new(
            RealEngine::with_options(options)
                .map_err(|error| format!("RealEngine::with_options failed: {error}"))?,
        );

        let capabilities = engine.capabilities();
        if !capabilities.cpu_frames || !capabilities.dmabuf_frames {
            return Err(format!("unexpected capabilities: {capabilities:?}"));
        }

        let wake = Arc::new(WakeState::new());
        let wake_callback = wake.clone();
        let saw_wake = Arc::new(AtomicBool::new(false));
        let saw_wake_callback = saw_wake.clone();
        let weak_engine = Arc::downgrade(&engine);
        let self_shutdown_probe = Arc::new(AtomicBool::new(false));
        let self_shutdown_probe_callback = self_shutdown_probe.clone();
        let self_shutdown_rejected = Arc::new(AtomicBool::new(false));
        let self_shutdown_rejected_callback = self_shutdown_rejected.clone();
        engine.set_wake_callback(Some(Box::new(move || {
            // Prove shutdown from the engine thread fails instead of
            // self-joining/deadlocking the callback thread.
            if !self_shutdown_probe_callback.swap(true, Ordering::SeqCst)
                && let Some(engine) = weak_engine.upgrade()
                && matches!(engine.shutdown(), Err(EngineError::InvalidRequest(_)))
            {
                self_shutdown_rejected_callback.store(true, Ordering::SeqCst);
            }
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
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "initial frame release reply",
            |context| context.pending_frame_releases.is_empty() && context.released_frames > 0,
        )?;

        // Kill the active sandboxed renderer; the view must report Crashed and
        // recover when the host reloads it.
        let renderer_pid = find_sandboxed_renderer()?;
        let kill_status = std::process::Command::new("kill")
            .args(["-9", &renderer_pid.to_string()])
            .status()
            .map_err(|error| format!("failed to run kill: {error}"))?;
        if !kill_status.success() {
            return Err(format!("kill -9 {renderer_pid} failed"));
        }
        context.expected_crashes.insert(view_id);
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "renderer crash event",
            |context| {
                context
                    .views
                    .get(&view_id)
                    .is_some_and(|view| view.crash_count > 0)
            },
        )?;
        let finished_before = context
            .views
            .get(&view_id)
            .map(|view| view.finished_count)
            .unwrap_or_default();
        let frames_before = context
            .views
            .get(&view_id)
            .map(|view| view.frame_count)
            .unwrap_or_default();
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "reload after renderer crash",
            |request_id| EngineCommand::Reload {
                request_id,
                view_id,
            },
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(60),
            "reloaded page and frame after renderer crash",
            |context| {
                context.views.get(&view_id).is_some_and(|view| {
                    view.finished_count > finished_before && view.frame_count > frames_before
                })
            },
        )?;

        // Resize and wait for a frame at the new device size.
        let frames_before_resize = context
            .views
            .get(&view_id)
            .map(|view| view.seen_dimensions.len())
            .unwrap_or_default();
        let released_before_resize = context.released_frames;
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
        if let Some(view) = context.views.get(&view_id) {
            for &(w, h) in &view.seen_dimensions[frames_before_resize..] {
                if !((w == 800 && h == 600) || (w == 900 && h == 700)) {
                    return Err(format!(
                        "resize emitted unexpected over-allocated frame dimensions {w}x{h}"
                    ));
                }
            }
        }

        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "resized frame release reply",
            |context| {
                context.pending_frame_releases.is_empty()
                    && context.released_frames > released_before_resize
            },
        )?;

        // Unknown frames are rejected as command-level errors.
        let unknown_frame_request = context.request_id();
        context.expected_error_replies.insert(
            unknown_frame_request,
            EngineError::InvalidRequest(unknown_frame_request),
        );
        engine
            .send(EngineCommand::ReleaseFrame {
                request_id: unknown_frame_request,
                view_id,
                frame_id: FrameId::new(0xdead_beef),
            })
            .map_err(|error| format!("ReleaseFrame unknown send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "unknown frame release rejected",
            |context| context.completed_requests.contains(&unknown_frame_request),
        )?;

        // Input, clipboard and dialog commands through the real bridge.
        let features =
            FeatureServer::start().map_err(|error| format!("feature server failed: {error}"))?;
        let input_url = features.url("/input");
        let input_view = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            input_url,
            ViewportSize::new(400, 300, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "feature input load",
            |context| {
                context
                    .views
                    .get(&input_view)
                    .is_some_and(|view| view.loaded || view.load_failed)
            },
        )?;
        if context
            .views
            .get(&input_view)
            .is_some_and(|view| view.load_failed)
        {
            return Err("feature input page failed to load".to_string());
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "set input view focus",
            |request_id| EngineCommand::SetFocus {
                request_id,
                view_id: input_view,
                focused: true,
            },
        )?;
        let click_buttons = MouseButtons {
            primary: true,
            ..Default::default()
        };
        for event_type in [MouseEventType::Down, MouseEventType::Up] {
            send_ok(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                "click feature input",
                |request_id| EngineCommand::MouseInput {
                    request_id,
                    view_id: input_view,
                    event: MouseInput {
                        event_type,
                        x: 20.0,
                        y: 20.0,
                        button: MouseButton::Primary,
                        buttons: if event_type == MouseEventType::Down {
                            click_buttons
                        } else {
                            MouseButtons::default()
                        },
                        modifiers: default_modifiers(),
                        click_count: 1,
                        wheel_delta_x: 0.0,
                        wheel_delta_y: 0.0,
                        wheel_precision: WheelPrecision::Discrete,
                        scroll_phase: ScrollGesturePhase::None,
                        pointer_type: PointerType::Mouse,
                    },
                },
            )?;
        }
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "focused input method state",
            |context| {
                context
                    .views
                    .get(&input_view)
                    .is_some_and(|view| view.ime_events > 0 && view.ime_enabled)
            },
        )?;
        for event_type in [KeyEventType::Down, KeyEventType::Up] {
            send_ok(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                "send key input",
                |request_id| EngineCommand::KeyInput {
                    request_id,
                    view_id: input_view,
                    event: KeyInput {
                        event_type,
                        modifiers: default_modifiers(),
                        key_code: 0x41,
                        physical_key: 0x41,
                        unmodified_key: 0x41,
                        code_point: u32::from('a'),
                        repeat: false,
                        should_insert_text: event_type == KeyEventType::Down,
                    },
                },
            )?;
        }
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "key input title",
            |context| {
                context
                    .views
                    .get(&input_view)
                    .is_some_and(|view| view.title == "value:a")
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "send committed text",
            |request_id| EngineCommand::TextInput {
                request_id,
                view_id: input_view,
                event: TextInputEvent::Commit {
                    text: "b".to_string(),
                    replacement_start: 0,
                    replacement_length: 0,
                },
            },
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "text input title",
            |context| {
                context
                    .views
                    .get(&input_view)
                    .is_some_and(|view| view.title == "value:ab")
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "set clipboard text",
            |request_id| EngineCommand::SetClipboardText {
                request_id,
                text: " clip".to_string(),
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "paste from clipboard",
            |request_id| EngineCommand::PasteFromClipboard {
                request_id,
                view_id: input_view,
            },
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "pasted clipboard title",
            |context| {
                context
                    .views
                    .get(&input_view)
                    .is_some_and(|view| view.title == "value:ab clip")
            },
        )?;
        for (visible, expected_title) in [
            (false, "value:ab clip:vis:hidden"),
            (true, "value:ab clip:vis:visible"),
        ] {
            send_ok(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                "set view visibility",
                |request_id| EngineCommand::SetVisible {
                    request_id,
                    view_id: input_view,
                    visible,
                },
            )?;
            pump_until(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                Instant::now() + Duration::from_secs(15),
                "visibility title",
                |context| {
                    context
                        .views
                        .get(&input_view)
                        .is_some_and(|view| view.title == expected_title)
                },
            )?;
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "close feature input view",
            |request_id| EngineCommand::CloseView {
                request_id,
                view_id: input_view,
            },
        )?;

        let dialog_url = features.url("/dialog");
        let dialog_view = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            dialog_url,
            ViewportSize::new(400, 300, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "prompt dialog request",
            |context| {
                context
                    .dialogs
                    .iter()
                    .any(|dialog| dialog.view_id == dialog_view)
            },
        )?;
        let dialog = context
            .dialogs
            .iter()
            .find(|dialog| dialog.view_id == dialog_view)
            .cloned()
            .ok_or_else(|| "missing prompt dialog".to_string())?;
        if dialog.kind != DialogKind::Prompt
            || dialog.message != "real prompt"
            || dialog.default_text != "Ada"
        {
            return Err(format!(
                "unexpected prompt dialog: kind={:?} message={:?} default={:?}",
                dialog.kind, dialog.message, dialog.default_text
            ));
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "answer prompt dialog",
            |request_id| EngineCommand::AnswerDialog {
                request_id,
                dialog_id: dialog.dialog_id,
                accept: true,
                text: Some("Grace".to_string()),
            },
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "prompt result title",
            |context| {
                context
                    .views
                    .get(&dialog_view)
                    .is_some_and(|view| view.title == "dialog:Grace")
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "close prompt view",
            |request_id| EngineCommand::CloseView {
                request_id,
                view_id: dialog_view,
            },
        )?;

        // Page clipboard round trip: a page write updates the host clipboard,
        // and a page read observes external clipboard text. In normal mode the
        // external read goes through the paste-confirmation callback; the smoke
        // harness runs LibWebView in test mode, which auto-denies that prompt.
        let clipboard_url = features.url("/clipboard");
        let clipboard_view = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            clipboard_url,
            ViewportSize::new(400, 300, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "clipboard feature load",
            |context| {
                context
                    .views
                    .get(&clipboard_view)
                    .is_some_and(|view| view.loaded || view.load_failed)
            },
        )?;
        if context
            .views
            .get(&clipboard_view)
            .is_some_and(|view| view.load_failed)
        {
            return Err("clipboard feature page failed to load".to_string());
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "focus clipboard view",
            |request_id| EngineCommand::SetFocus {
                request_id,
                view_id: clipboard_view,
                focused: true,
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "set initial clipboard text",
            |request_id| EngineCommand::SetClipboardText {
                request_id,
                text: "external clip".to_string(),
            },
        )?;
        let click_clipboard_page = |x: f32,
                                    engine: &RealEngine,
                                    wake: &WakeState,
                                    context: &mut SmokeContext,
                                    seen_wake: &mut u64,
                                    what: &str|
         -> Result<(), String> {
            for event_type in [MouseEventType::Down, MouseEventType::Up] {
                send_ok(engine, wake, context, seen_wake, what, |request_id| {
                    EngineCommand::MouseInput {
                        request_id,
                        view_id: clipboard_view,
                        event: MouseInput {
                            event_type,
                            x,
                            y: 150.0,
                            button: MouseButton::Primary,
                            buttons: if event_type == MouseEventType::Down {
                                click_buttons
                            } else {
                                MouseButtons::default()
                            },
                            modifiers: default_modifiers(),
                            click_count: 1,
                            wheel_delta_x: 0.0,
                            wheel_delta_y: 0.0,
                            wheel_precision: WheelPrecision::Discrete,
                            scroll_phase: ScrollGesturePhase::None,
                            pointer_type: PointerType::Mouse,
                        },
                    }
                })?;
            }
            Ok(())
        };
        // Left half: writeText then readText of the page's own data.
        click_clipboard_page(
            50.0,
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "click page-clipboard write/read",
        )?;
        if let Err(error) = pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "page clipboard write and read",
            |context| {
                context
                    .views
                    .get(&clipboard_view)
                    .is_some_and(|view| view.title == "own:page clip")
                    && context
                        .clipboard_changes
                        .contains(&(clipboard_view, "page clip".to_string()))
            },
        ) {
            let title = context
                .views
                .get(&clipboard_view)
                .map(|view| view.title.clone())
                .unwrap_or_default();
            return Err(format!(
                "{error} (clipboard page title {title:?}, clipboard events {:?})",
                context.clipboard_changes
            ));
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "set external clipboard text",
            |request_id| EngineCommand::SetClipboardText {
                request_id,
                text: "external clip".to_string(),
            },
        )?;
        // Right half: readText of the host-supplied external clipboard data.
        click_clipboard_page(
            300.0,
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "click external-clipboard read",
        )?;
        if normal_mode {
            // No page may read the clipboard without an explicit answer: wait
            // for the prompt event, then allow this one read.
            pump_until(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                Instant::now() + Duration::from_secs(15),
                "clipboard read confirmation request",
                |context| {
                    context
                        .clipboard_read_requests
                        .iter()
                        .any(|(_, view)| *view == clipboard_view)
                },
            )?;
            let read_id = context
                .clipboard_read_requests
                .iter()
                .rev()
                .find(|(_, view)| *view == clipboard_view)
                .map(|(id, _)| *id)
                .expect("clipboard read request id");
            send_ok(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                "allow external clipboard read",
                |request_id| EngineCommand::AnswerClipboardRead {
                    request_id,
                    read_id,
                    accept: true,
                },
            )?;
        }
        let expected_clipboard_title = if normal_mode {
            "clip:external clip"
        } else {
            "clip-error:NotAllowedError"
        };
        if let Err(error) = pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "external clipboard readText result",
            |context| {
                context
                    .views
                    .get(&clipboard_view)
                    .is_some_and(|view| view.title == expected_clipboard_title)
            },
        ) {
            let title = context
                .views
                .get(&clipboard_view)
                .map(|view| view.title.clone())
                .unwrap_or_default();
            return Err(format!("{error} (clipboard page title {title:?})"));
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "close clipboard view",
            |request_id| EngineCommand::CloseView {
                request_id,
                view_id: clipboard_view,
            },
        )?;

        // ---- Phase 3: find, zoom, history, search, context menu, downloads ----
        let text_url = features.url("/text");
        let text_view = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            text_url.clone(),
            ViewportSize::new(600, 400, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "text feature load",
            |context| {
                context
                    .views
                    .get(&text_view)
                    .is_some_and(|view| view.loaded || view.load_failed)
            },
        )?;
        if context
            .views
            .get(&text_view)
            .is_some_and(|view| view.load_failed)
        {
            return Err("text feature page failed to load".to_string());
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "find in page",
            |request_id| EngineCommand::FindInPage {
                request_id,
                view_id: text_view,
                query: "needle".to_string(),
            },
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "find in page result",
            |context| {
                context
                    .find_results
                    .iter()
                    .any(|(view_id, _, total)| *view_id == text_view && *total == Some(2))
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "find next match",
            |request_id| EngineCommand::FindNext {
                request_id,
                view_id: text_view,
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "find end",
            |request_id| EngineCommand::FindEnd {
                request_id,
                view_id: text_view,
            },
        )?;

        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "zoom in",
            |request_id| EngineCommand::ZoomIn {
                request_id,
                view_id: text_view,
            },
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "zoom in event",
            |context| {
                context
                    .zoom_changes
                    .iter()
                    .any(|(view_id, zoom)| *view_id == text_view && *zoom > 1.0)
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "zoom reset",
            |request_id| EngineCommand::ZoomReset {
                request_id,
                view_id: text_view,
            },
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "zoom reset event",
            |context| {
                context
                    .zoom_changes
                    .iter()
                    .rev()
                    .any(|(view_id, zoom)| *view_id == text_view && (*zoom - 1.0).abs() < 1e-6)
            },
        )?;

        // History: the loaded local page is recorded, can be listed, and removed.
        let history_request = context.request_id();
        context.expected_ok_replies.insert(history_request);
        engine
            .send(EngineCommand::HistoryList {
                request_id: history_request,
                query: "Feature Text".to_string(),
                offset: 0,
                limit: 50,
            })
            .map_err(|error| format!("HistoryList send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "history list result",
            |context| {
                context.history_results.iter().any(|(request_id, entries)| {
                    *request_id == history_request
                        && entries.iter().any(|entry| {
                            entry.url == text_url && entry.title.contains("Feature Text")
                        })
                })
            },
        )?;
        let recorded_history = context
            .history_results
            .iter()
            .find(|(request_id, _)| *request_id == history_request)
            .and_then(|(_, entries)| entries.iter().find(|entry| entry.url == text_url))
            .cloned()
            .ok_or_else(|| "history entry for /text was not listed".to_string())?;
        if recorded_history.visit_count < 1 || recorded_history.last_visited_unix <= 0 {
            return Err(format!(
                "unexpected history entry counters: {:?}",
                recorded_history
            ));
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "remove history entry",
            |request_id| EngineCommand::HistoryRemove {
                request_id,
                url: text_url.clone(),
            },
        )?;
        let history_request_after_remove = context.request_id();
        context
            .expected_ok_replies
            .insert(history_request_after_remove);
        engine
            .send(EngineCommand::HistoryList {
                request_id: history_request_after_remove,
                query: "Feature Text".to_string(),
                offset: 0,
                limit: 50,
            })
            .map_err(|error| format!("HistoryList after remove send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "history entry removed",
            |context| {
                context.history_results.iter().any(|(request_id, entries)| {
                    *request_id == history_request_after_remove
                        && entries.iter().all(|entry| entry.url != text_url)
                })
            },
        )?;

        // Search configuration and local autocomplete. Remote suggestions stay off.
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "configure search",
            |request_id| EngineCommand::ConfigureSearch {
                request_id,
                engine: "duckduckgo".to_string(),
                suggestions: false,
            },
        )?;
        let autocomplete_request = context.request_id();
        context.expected_ok_replies.insert(autocomplete_request);
        engine
            .send(EngineCommand::AutocompleteQuery {
                request_id: autocomplete_request,
                query: "127.0.0.1".to_string(),
                limit: 8,
            })
            .map_err(|error| format!("AutocompleteQuery send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "autocomplete history results",
            |context| {
                context
                    .autocomplete_results
                    .iter()
                    .any(|(request_id, entries)| {
                        *request_id == autocomplete_request
                            && entries.iter().any(|entry| {
                                entry.url.contains("127.0.0.1")
                                    && entry.source == solene_engine::AutocompleteSource::History
                            })
                    })
            },
        )?;
        if let Some((_, entries)) = context
            .autocomplete_results
            .iter()
            .find(|(request_id, _)| *request_id == autocomplete_request)
            && entries
                .iter()
                .any(|entry| entry.source == solene_engine::AutocompleteSource::Search)
        {
            return Err(
                "search suggestions were returned while the settings disabled them".to_string(),
            );
        }

        // Context menu request on the local page.
        for (event_type, buttons) in [
            (
                MouseEventType::Down,
                MouseButtons {
                    secondary: true,
                    ..Default::default()
                },
            ),
            (MouseEventType::Up, MouseButtons::default()),
        ] {
            send_ok(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                "right click page",
                |request_id| EngineCommand::MouseInput {
                    request_id,
                    view_id: text_view,
                    event: MouseInput {
                        event_type,
                        x: 60.0,
                        y: 80.0,
                        button: MouseButton::Secondary,
                        buttons,
                        modifiers: default_modifiers(),
                        click_count: 1,
                        wheel_delta_x: 0.0,
                        wheel_delta_y: 0.0,
                        wheel_precision: WheelPrecision::Discrete,
                        scroll_phase: ScrollGesturePhase::None,
                        pointer_type: PointerType::Mouse,
                    },
                },
            )?;
        }
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "context menu request",
            |context| {
                context
                    .context_requests
                    .iter()
                    .any(|request| request.view_id == text_view)
            },
        )?;

        // Download with path prompt answered by the host.
        let download_target =
            std::env::temp_dir().join(format!("solene-smoke-download-{}.txt", std::process::id()));
        let _ = fs::remove_file(&download_target);
        let download_url = features.url("/download");
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "download url with path prompt",
            |request_id| EngineCommand::DownloadUrl {
                request_id,
                view_id: text_view,
                url: download_url.clone(),
                prompt_for_path: true,
            },
        )?;
        if normal_mode {
            pump_until(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                Instant::now() + Duration::from_secs(15),
                "download path prompt",
                |context| !context.download_path_requests.is_empty(),
            )?;
            let path_id = context
                .download_path_requests
                .last()
                .map(|(id, _)| *id)
                .ok_or_else(|| "missing download path id".to_string())?;
            send_ok(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                "answer download path",
                |request_id| EngineCommand::AnswerDownloadPath {
                    request_id,
                    path_id,
                    path: Some(download_target.to_string_lossy().into_owned()),
                },
            )?;
        }
        if let Err(error) = pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "download completed",
            |context| {
                context.downloads.values().any(|download| {
                    download.status == solene_engine::DownloadStatus::Completed
                        && download.url == download_url
                })
            },
        ) {
            return Err(format!(
                "{error} (downloads: {:?}, changes: {:?})",
                context.downloads, context.download_changes
            ));
        }
        let completed = context
            .downloads
            .values()
            .find(|download| download.url == download_url)
            .cloned()
            .ok_or_else(|| "missing completed download entry".to_string())?;
        if normal_mode && completed.destination != download_target.to_string_lossy() {
            return Err(format!(
                "download went to unexpected destination {}",
                completed.destination
            ));
        }
        let contents = fs::read_to_string(&completed.destination)
            .map_err(|error| format!("downloaded file missing: {error}"))?;
        if contents != "smoke download payload\n" {
            return Err(format!("unexpected downloaded contents: {contents:?}"));
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "remove download entry",
            |request_id| EngineCommand::DownloadAction {
                request_id,
                download_id: completed.id,
                action: solene_engine::DownloadAction::Remove,
            },
        )?;
        let _ = fs::remove_file(&completed.destination);
        let _ = fs::remove_file(&download_target);
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "close text feature view",
            |request_id| EngineCommand::CloseView {
                request_id,
                view_id: text_view,
            },
        )?;

        // HTTP basic authentication prompt and credentials answer.
        let auth_url = features.url("/auth");
        let auth_view = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            auth_url,
            ViewportSize::new(400, 300, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "authentication request",
            |context| {
                context
                    .authentication_requests
                    .iter()
                    .any(|request| request.view_id == auth_view)
            },
        )?;
        let auth_id = context
            .authentication_requests
            .iter()
            .find(|request| request.view_id == auth_view)
            .map(|request| request.auth_id)
            .ok_or_else(|| "missing auth id".to_string())?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "answer authentication",
            |request_id| EngineCommand::AnswerAuthentication {
                request_id,
                auth_id,
                accept: true,
                username: "Ada".to_string(),
                password: "Secret".to_string(),
            },
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "authenticated page title",
            |context| {
                context
                    .views
                    .get(&auth_view)
                    .is_some_and(|view| view.title == "Feature Auth")
            },
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "close auth measure view",
            |request_id| EngineCommand::CloseView {
                request_id,
                view_id: auth_view,
            },
        )?;

        // File picker prompt: click a button that opens a multiple-file input.
        let picker_a =
            std::env::temp_dir().join(format!("solene-smoke-pick-a-{}.txt", std::process::id()));
        let picker_b =
            std::env::temp_dir().join(format!("solene-smoke-pick-b-{}.txt", std::process::id()));
        fs::write(&picker_a, b"a").map_err(|error| format!("picker file: {error}"))?;
        fs::write(&picker_b, b"b").map_err(|error| format!("picker file: {error}"))?;
        let picker_url = features.url("/picker");
        let picker_view = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            picker_url,
            ViewportSize::new(500, 400, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "picker page load",
            |context| {
                context
                    .views
                    .get(&picker_view)
                    .is_some_and(|view| view.loaded || view.load_failed)
            },
        )?;
        for (event_type, buttons) in [
            (
                MouseEventType::Down,
                MouseButtons {
                    primary: true,
                    ..Default::default()
                },
            ),
            (MouseEventType::Up, MouseButtons::default()),
        ] {
            send_ok(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                "click file picker button",
                |request_id| EngineCommand::MouseInput {
                    request_id,
                    view_id: picker_view,
                    event: MouseInput {
                        event_type,
                        x: 60.0,
                        y: 40.0,
                        button: MouseButton::Primary,
                        buttons,
                        modifiers: default_modifiers(),
                        click_count: 1,
                        wheel_delta_x: 0.0,
                        wheel_delta_y: 0.0,
                        wheel_precision: WheelPrecision::Discrete,
                        scroll_phase: ScrollGesturePhase::None,
                        pointer_type: PointerType::Mouse,
                    },
                },
            )?;
        }
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "file picker request",
            |context| {
                context
                    .file_picker_requests
                    .iter()
                    .any(|request| request.view_id == picker_view)
            },
        )?;
        let picker_request = context
            .file_picker_requests
            .iter()
            .find(|request| request.view_id == picker_view)
            .cloned()
            .ok_or_else(|| "missing file picker request".to_string())?;
        if !picker_request.allow_multiple || !picker_request.accepted_types.is_empty() {
            return Err(format!(
                "unexpected file picker request: {:?}",
                picker_request
            ));
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "answer file picker",
            |request_id| EngineCommand::AnswerFilePicker {
                request_id,
                picker_id: picker_request.picker_id,
                paths: vec![
                    picker_a.to_string_lossy().into_owned(),
                    picker_b.to_string_lossy().into_owned(),
                ],
            },
        )?;
        let picker_a_name = picker_a.file_name().unwrap().to_string_lossy().into_owned();
        let picker_b_name = picker_b.file_name().unwrap().to_string_lossy().into_owned();
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "file picker selection applied",
            |context| {
                context.views.get(&picker_view).is_some_and(|view| {
                    view.title.starts_with("picker:2:")
                        && view.title.contains(&picker_a_name)
                        && view.title.contains(&picker_b_name)
                })
            },
        )?;
        let _ = fs::remove_file(&picker_a);
        let _ = fs::remove_file(&picker_b);
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "close picker view",
            |request_id| EngineCommand::CloseView {
                request_id,
                view_id: picker_view,
            },
        )?;

        // Geolocation permission prompt: block the request and observe the error.
        let permission_url = features.url("/permission");
        let permission_view = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            permission_url,
            ViewportSize::new(500, 400, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(15),
            "permission prompt or denial",
            |context| {
                context
                    .permission_requests
                    .iter()
                    .any(|request| request.view_id == permission_view)
                    || context
                        .views
                        .get(&permission_view)
                        .is_some_and(|view| view.title.starts_with("geo:"))
            },
        )?;
        if let Some(request) = context
            .permission_requests
            .iter()
            .find(|request| request.view_id == permission_view)
            .cloned()
        {
            send_ok(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                "block geolocation permission",
                |request_id| EngineCommand::AnswerPermission {
                    request_id,
                    permission_id: request.permission_id,
                    outcome: PermissionOutcome::Block,
                },
            )?;
            pump_until(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                Instant::now() + Duration::from_secs(15),
                "geolocation blocked",
                |context| {
                    context
                        .views
                        .get(&permission_view)
                        .is_some_and(|view| view.title == "geo:1")
                },
            )?;
        }
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "close permission view",
            |request_id| EngineCommand::CloseView {
                request_id,
                view_id: permission_view,
            },
        )?;

        // A renderer crash while an alert is pending must clear the pending dialog map.
        let alert_server =
            FeatureServer::start().map_err(|error| format!("alert server failed: {error}"))?;
        let renderers_before: HashSet<u32> = sandboxed_renderers().into_iter().collect();
        let alert_url = alert_server.url("/alert");
        let alert_view = create_view(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            alert_url,
            ViewportSize::new(400, 300, 1.0),
        )?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "pending alert dialog for crash",
            |context| {
                context.dialogs.iter().any(|dialog| {
                    dialog.view_id == alert_view
                        && dialog.kind == DialogKind::Alert
                        && dialog.message == "pending crash alert"
                })
            },
        )?;
        let alert_dialog = context
            .dialogs
            .iter()
            .find(|dialog| dialog.view_id == alert_view && dialog.kind == DialogKind::Alert)
            .cloned()
            .ok_or_else(|| "missing pending alert dialog".to_string())?;
        let alert_renderer = sandboxed_renderers()
            .into_iter()
            .find(|pid| !renderers_before.contains(pid))
            .ok_or_else(|| "no new sandboxed renderer for alert view".to_string())?;
        context.expected_crashes.insert(alert_view);
        let kill_status = std::process::Command::new("kill")
            .args(["-9", &alert_renderer.to_string()])
            .status()
            .map_err(|error| format!("failed to run kill: {error}"))?;
        if !kill_status.success() {
            return Err(format!("kill -9 {alert_renderer} failed"));
        }
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(20),
            "crash event for pending alert view",
            |context| {
                context
                    .views
                    .get(&alert_view)
                    .is_some_and(|view| view.crash_count > 0)
            },
        )?;
        let stale_dialog_request = context.request_id();
        context.expected_error_replies.insert(
            stale_dialog_request,
            EngineError::InvalidRequest(stale_dialog_request),
        );
        engine
            .send(EngineCommand::AnswerDialog {
                request_id: stale_dialog_request,
                dialog_id: alert_dialog.dialog_id,
                accept: true,
                text: None,
            })
            .map_err(|error| format!("AnswerDialog after crash send failed: {error}"))?;
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "stale dialog answer rejected after crash",
            |context| context.completed_requests.contains(&stale_dialog_request),
        )?;
        send_ok(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            "close crashed alert view",
            |request_id| EngineCommand::CloseView {
                request_id,
                view_id: alert_view,
            },
        )?;
        drop(alert_server);

        if normal_mode {
            let media_url = features.url("/media");
            let media_view = create_view(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                media_url,
                ViewportSize::new(400, 300, 1.0),
            )?;
            pump_until(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                Instant::now() + Duration::from_secs(20),
                "media feature page load",
                |context| {
                    context
                        .views
                        .get(&media_view)
                        .is_some_and(|view| view.loaded || view.load_failed)
                },
            )?;
            pump_until(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                Instant::now() + Duration::from_secs(10),
                "media helper process",
                |_| {
                    ladybird_helpers()
                        .iter()
                        .any(|helper| helper.comm == "ladybird-media" && helper.state != 'Z')
                },
            )?;

            // SIGTERM must reach the host as ShutdownRequested, not tear
            // down the engine thread behind the UI's back.
            let pid = std::process::id().to_string();
            let kill_status = Command::new("kill")
                .args(["-TERM", &pid])
                .status()
                .map_err(|error| format!("failed to run kill -TERM: {error}"))?;
            if !kill_status.success() {
                return Err(format!("kill -TERM {pid} failed"));
            }
            pump_until(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                Instant::now() + Duration::from_secs(10),
                "ShutdownRequested after SIGTERM",
                |context| context.shutdown_requested,
            )?;
            eprintln!("real-smoke: SIGTERM delivered ShutdownRequested");

            // A second process on the same profile must fail cleanly rather
            // than abort or steal the profile lock.
            if let Some(profile) = normal_profile.as_deref() {
                let current_exe = std::env::current_exe()
                    .map_err(|error| format!("current_exe failed: {error}"))?;
                // The bridge's own process manager may reap unknown children, so
                // let a shell record the child's exit status and stderr to files
                // instead of waiting on the std::process::Child handle.
                let marker = std::env::temp_dir().join(format!(
                    "solene-profile-check-{}.status",
                    std::process::id()
                ));
                let stderr_path = std::env::temp_dir().join(format!(
                    "solene-profile-check-{}.stderr",
                    std::process::id()
                ));
                let _ = fs::remove_file(&marker);
                let _ = fs::remove_file(&stderr_path);
                let mut child = Command::new("/bin/sh")
                    .arg("-c")
                    .arg("out=\"$1\"; err=\"$2\"; shift 2; \"$@\" >/dev/null 2>\"$err\"; printf '%s' \"$?\" > \"$out\"")
                    .arg("sh")
                    .arg(marker.as_os_str())
                    .arg(stderr_path.as_os_str())
                    .arg(&current_exe)
                    .arg("--normal")
                    .arg(profile)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|error| format!("failed to spawn second profile process: {error}"))?;
                let deadline = Instant::now() + Duration::from_secs(15);
                while !marker.exists() {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
                        return Err(format!(
                            "second process on the same profile did not exit (stderr {stderr:?})"
                        ));
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                let status_text = fs::read_to_string(&marker).unwrap_or_default();
                let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
                let _ = fs::remove_file(&marker);
                let _ = fs::remove_file(&stderr_path);
                let _ = child.try_wait();
                if status_text != "1" {
                    return Err(format!(
                        "second process on same profile exited with status {status_text:?}, stderr {stderr:?}"
                    ));
                }
                if !stderr.contains("profile is already in use") {
                    return Err(format!(
                        "second process on same profile did not report profile conflict: {stderr:?}"
                    ));
                }
                eprintln!("real-smoke: second profile process rejected cleanly");
            }

            let mut normal_tabs = Vec::new();
            for _ in 0..20 {
                normal_tabs.push(create_view(
                    &engine,
                    &wake,
                    &mut context,
                    &mut seen_wake,
                    features.url("/blank"),
                    ViewportSize::new(400, 300, 1.0),
                )?);
            }
            pump_until(
                &engine,
                &wake,
                &mut context,
                &mut seen_wake,
                Instant::now() + Duration::from_secs(30),
                "20 normal-mode tabs loaded",
                |context| {
                    normal_tabs
                        .iter()
                        .all(|view_id| context.views.get(view_id).is_some_and(|view| view.loaded))
                },
            )?;
            eprintln!("real-smoke: 20 normal-mode tabs ready for shutdown");
        }
        drop(features);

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
            drain_bridge_events(&engine, &mut context)?;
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
        if !self_shutdown_rejected.load(Ordering::SeqCst) {
            return Err("shutdown from the engine thread was not rejected".to_string());
        }
        pump_until(
            &engine,
            &wake,
            &mut context,
            &mut seen_wake,
            Instant::now() + Duration::from_secs(10),
            "all frame release replies",
            |context| context.pending_frame_releases.is_empty(),
        )?;

        if normal_mode {
            verify_normal_sandbox()?;
        }
        engine
            .shutdown()
            .map_err(|error| format!("shutdown failed: {error}"))?;
        drain_bridge_events(&engine, &mut context)?;
        if !context.pending_frame_releases.is_empty() {
            return Err(format!(
                "{} frame releases still pending after shutdown",
                context.pending_frame_releases.len()
            ));
        }
        if context.released_frames == 0 {
            return Err("no frames were released during the smoke test".to_string());
        }
        if let Some((view_id, _)) = context.views.iter().find(|(_, view)| !view.closed) {
            return Err(format!("shutdown did not close view {view_id}"));
        }
        let leftovers = ladybird_descendants();
        if !leftovers.is_empty() {
            return Err(format!("shutdown left ladybird descendants: {leftovers:?}"));
        }
        match engine.send(EngineCommand::Stop {
            request_id: RequestId::new(1_000_000),
            view_id,
        }) {
            Err(EngineError::Closed) => {}
            other => return Err(format!("command after shutdown returned {other:?}")),
        }
        drop(engine);
        let leftovers = ladybird_descendants();
        if !leftovers.is_empty() {
            return Err(format!(
                "engine drop left ladybird descendants: {leftovers:?}"
            ));
        }
        if normal_mode {
            let profile = normal_profile
                .as_deref()
                .ok_or_else(|| "normal mode profile directory was missing".to_string())?;
            verify_normal_profile(profile)?;
            eprintln!(
                "real-smoke: normal profile checks passed at {}",
                profile.display()
            );
        }
        Ok(())
    })()
}

struct EngineThreadDropProbe {
    slot: Mutex<Option<Arc<RealEngine>>>,
    armed: AtomicBool,
    done: Mutex<bool>,
    condition: Condvar,
    shutdown_rejected: AtomicBool,
}

fn test_drop_on_engine_thread() -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|error| format!("drop-probe listener failed: {error}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("drop-probe nonblocking failed: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("drop-probe local_addr failed: {error}"))?
        .port();
    let accepted = Arc::new(AtomicBool::new(false));
    let ready = Arc::new(AtomicBool::new(false));
    let accepted_server = accepted.clone();
    let ready_server = ready.clone();
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break Some(stream),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        break None;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break None,
            }
        };
        let Some(mut stream) = stream else {
            return;
        };
        accepted_server.store(true, Ordering::SeqCst);
        let mut buffer = [0u8; 1024];
        let _ = stream.read(&mut buffer);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready_server.load(Ordering::SeqCst) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        let body = "<!doctype html><title>Engine Thread Drop</title><p>done</p>";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    });

    let engine = Arc::new(
        RealEngine::with_options(RealEngineOptions {
            sdk_directory: None,
            profile_directory: None,
            mode: RealEngineMode::SmokeTest,
            private_profile: false,
            ..Default::default()
        })
        .map_err(|error| format!("drop-probe engine create failed: {error}"))?,
    );
    let probe = Arc::new(EngineThreadDropProbe {
        slot: Mutex::new(None),
        armed: AtomicBool::new(false),
        done: Mutex::new(false),
        condition: Condvar::new(),
        shutdown_rejected: AtomicBool::new(false),
    });
    let callback_probe = probe.clone();
    engine.set_wake_callback(Some(Box::new(move || {
        if !callback_probe.armed.load(Ordering::SeqCst) {
            return;
        }
        let taken = callback_probe
            .slot
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(engine) = taken {
            if matches!(engine.shutdown(), Err(EngineError::InvalidRequest(_))) {
                callback_probe
                    .shutdown_rejected
                    .store(true, Ordering::SeqCst);
            }
            // Dropping the last Arc on the engine thread must defer bridge
            // destruction to a helper thread rather than self-join.
            drop(engine);
            *callback_probe
                .done
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = true;
            callback_probe.condition.notify_all();
        }
    })));

    let request_id = RequestId::new(1);
    engine
        .send(EngineCommand::CreateView {
            request_id,
            options: CreateViewOptions {
                url: format!("http://127.0.0.1:{port}/"),
                viewport: ViewportSize::new(320, 240, 1.0),
                private: false,
                opener: None,
                state: None,
            },
        })
        .map_err(|error| format!("drop-probe CreateView failed: {error}"))?;

    // Keep the local Arc until the renderer has connected, so early startup
    // events do not race the handoff into the callback slot.
    let accept_deadline = Instant::now() + Duration::from_secs(10);
    while !accepted.load(Ordering::SeqCst) {
        if Instant::now() >= accept_deadline {
            let _ = engine.shutdown();
            return Err("drop-probe renderer never connected".to_string());
        }
        thread::sleep(Duration::from_millis(10));
    }

    // Hand the only strong reference to the wake callback while keeping the
    // callback disarmed until the local Arc is gone.
    *probe.slot.lock().unwrap_or_else(|error| error.into_inner()) = Some(Arc::clone(&engine));
    drop(engine);
    probe.armed.store(true, Ordering::SeqCst);
    ready.store(true, Ordering::SeqCst);

    let done = probe.condition.wait_timeout_while(
        probe.done.lock().unwrap_or_else(|error| error.into_inner()),
        Duration::from_secs(15),
        |done| !*done,
    );
    let (done_guard, _) = done.map_err(|error| format!("drop-probe wait poisoned: {error}"))?;
    if !*done_guard {
        return Err("timed out waiting for engine-thread drop callback".to_string());
    }
    drop(done_guard);
    if !probe.shutdown_rejected.load(Ordering::SeqCst) {
        return Err("engine-thread shutdown was not rejected during drop probe".to_string());
    }

    let deadline = Instant::now() + Duration::from_secs(5);
    while !ladybird_descendants().is_empty() {
        if Instant::now() >= deadline {
            return Err("deferred engine destroy left descendants".to_string());
        }
        thread::sleep(Duration::from_millis(25));
    }
    thread::sleep(Duration::from_millis(200));
    if !ladybird_descendants().is_empty() {
        return Err("deferred engine destroy left descendants".to_string());
    }
    let _ = server.join();
    Ok(())
}

fn run_private_history_check(profile: &str) -> Result<(), String> {
    let profile = std::path::PathBuf::from(profile);
    std::fs::create_dir_all(&profile)
        .map_err(|error| format!("create private history profile: {error}"))?;
    let engine = RealEngine::with_options(RealEngineOptions {
        sdk_directory: None,
        profile_directory: Some(profile.clone()),
        mode: RealEngineMode::Normal,
        private_profile: true,
        ..Default::default()
    })
    .map_err(|error| format!("private history engine create failed: {error}"))?;
    let mut saw_reply = false;
    let request_id = RequestId::new(9_000_001);
    engine
        .send(EngineCommand::ExtensionsList {
            request_id,
            view_id: None,
        })
        .map_err(|error| format!("private history list send failed: {error}"))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && !saw_reply {
        for event in engine.drain_events(128) {
            if matches!(event, EngineEvent::Reply { request_id: id, .. } if id == request_id) {
                saw_reply = true;
            }
        }
        if !saw_reply {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let _ = engine.shutdown();
    fn has_history_file(dir: &std::path::Path) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if has_history_file(&path) {
                    return true;
                }
            } else if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name == "History.db" || name == "History.db-wal" || name == "History.db-shm"
                })
            {
                return true;
            }
        }
        false
    }
    if has_history_file(&profile) {
        return Err("private profile wrote History.db to disk".to_string());
    }
    if !profile.join("data").exists() {
        return Err("private profile was not initialized".to_string());
    }
    println!(
        "private history check passed: no History.db in {}",
        profile.display()
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match args.as_slice() {
        [] => RealEngineOptions {
            sdk_directory: None,
            profile_directory: None,
            mode: RealEngineMode::SmokeTest,
            private_profile: false,
            ..Default::default()
        },
        [flag, profile] if flag == "--normal" => RealEngineOptions {
            sdk_directory: None,
            profile_directory: Some(profile.into()),
            mode: RealEngineMode::Normal,
            private_profile: false,
            ..Default::default()
        },
        [flag, profile] if flag == "--private-history" => {
            match run_private_history_check(profile) {
                Ok(()) => {}
                Err(error) => {
                    eprintln!("private history check failed: {error}");
                    std::process::exit(1);
                }
            }
            return;
        }
        [flag] if flag == "--drop-on-engine-thread" => {
            match test_drop_on_engine_thread() {
                Ok(()) => println!("engine-thread drop probe passed"),
                Err(error) => {
                    eprintln!("engine-thread drop probe failed: {error}");
                    std::process::exit(1);
                }
            }
            return;
        }
        _ => {
            eprintln!(
                "usage: real-smoke [--normal <absolute-profile-dir> | --private-history <absolute-profile-dir> | --drop-on-engine-thread]"
            );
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
