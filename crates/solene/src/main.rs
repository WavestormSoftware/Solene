//! Solene browser binary: wires the engine into the Rune UI.
//!
//! `cargo xtask dev` builds with the `real` feature and runs LibWebView.
//! `cargo xtask dev --mock` (and a default `cargo build`) uses the mock engine.

#![forbid(unsafe_code)]
// No console window next to a released Solene.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(feature = "real")]
use std::collections::VecDeque;
use std::path::PathBuf;
#[cfg(feature = "real")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "real")]
use std::sync::{Arc, Mutex};

#[cfg(feature = "real")]
use solene_core::default_profile_dir;
use solene_core::{ConfigStore, default_config_path};
use solene_engine::Engine;
#[cfg(feature = "real")]
use solene_engine::{
    BufferRecycler, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
};
use solene_update::Installed;

#[cfg(any(feature = "mock", not(feature = "real")))]
use solene_engine::mock::MockEngine;
#[cfg(feature = "real")]
use solene_engine::real::{RealEngine, RealEngineMode, RealEngineOptions};

fn config_path_from_args(mut args: impl Iterator<Item = String>) -> Option<PathBuf> {
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--config=") {
            if !value.trim().is_empty() {
                return Some(PathBuf::from(value));
            }
            continue;
        }
        if arg == "--config"
            && let Some(value) = args.next()
            && !value.trim().is_empty()
        {
            return Some(PathBuf::from(value));
        }
    }
    None
}

fn config_path() -> PathBuf {
    if let Ok(path) = std::env::var("SOLENE_CONFIG")
        && !path.trim().is_empty()
    {
        return PathBuf::from(path);
    }
    config_path_from_args(std::env::args().skip(1)).unwrap_or_else(default_config_path)
}

fn theme_name_from_args(mut args: impl Iterator<Item = String>) -> Option<String> {
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--theme-name=") {
            if !value.trim().is_empty() {
                return Some(value.trim().to_string());
            }
            continue;
        }
        if arg == "--theme-name"
            && let Some(value) = args.next()
            && !value.trim().is_empty()
        {
            return Some(value.trim().to_string());
        }
    }
    None
}

fn theme_name() -> Option<String> {
    if let Ok(theme) = std::env::var("SOLENE_THEME")
        && !theme.trim().is_empty()
    {
        return Some(theme.trim().to_string());
    }
    theme_name_from_args(std::env::args().skip(1))
}

fn addresses() -> Vec<String> {
    if let Ok(url) = std::env::var("SOLENE_URL")
        && !url.trim().is_empty()
    {
        return vec![url.trim().to_string()];
    }
    let folder = std::env::current_dir().ok();
    solene_ui::addresses_from_args(std::env::args().skip(1), folder.as_deref())
}

fn mock_requested() -> bool {
    std::env::args().skip(1).any(|arg| arg == "--mock")
}

fn private_requested_from_args(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--private")
}

fn private_requested() -> bool {
    private_requested_from_args(std::env::args().skip(1))
}

const PRIVATE_LIVE_LOCK_FILE: &str = ".solene-live.lock";

fn private_profile_path_in(base: &std::path::Path, pid: u32, nanos: u128) -> PathBuf {
    base.join(format!("solene-private-{pid}-{nanos}"))
}

fn acquire_private_dir_lock(dir: &std::path::Path) -> std::io::Result<std::fs::File> {
    let lock_path = dir.join(PRIVATE_LIVE_LOCK_FILE);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)?;
    file.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => {
            std::io::Error::new(std::io::ErrorKind::WouldBlock, "private dir is locked")
        }
        std::fs::TryLockError::Error(io_err) => io_err,
    })?;
    Ok(file)
}

fn create_private_directory(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        builder.create(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(path)
    }
}

fn create_private_profile_dir() -> std::io::Result<(PathBuf, std::fs::File)> {
    let base_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    for attempt in 0u128..16 {
        let path = private_profile_path_in(
            &std::env::temp_dir(),
            std::process::id(),
            base_nanos.wrapping_add(attempt),
        );
        match create_private_directory(&path) {
            Ok(()) => match acquire_private_dir_lock(&path) {
                Ok(lock) => return Ok((path, lock)),
                Err(error) => {
                    let _ = std::fs::remove_dir_all(&path);
                    return Err(error);
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create a unique private profile directory",
    ))
}

fn cleanup_private_profile_dir(path: &std::path::Path) {
    let _ = std::fs::remove_dir_all(path);
}

fn parse_legacy_private_dir_pid(name: &str) -> Option<u32> {
    let rest = name
        .strip_prefix("solene-private-data-")
        .or_else(|| name.strip_prefix("solene-private-"))?;
    let (pid_str, nanos_str) = rest.split_once('-')?;
    if pid_str.is_empty()
        || nanos_str.is_empty()
        || !pid_str.bytes().all(|b| b.is_ascii_digit())
        || !nanos_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    pid_str.parse::<u32>().ok()
}

fn pid_is_live_solene(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    if !proc_dir.exists() {
        return false;
    }
    match std::fs::read(proc_dir.join("cmdline")) {
        Ok(bytes) => {
            let cmdline = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
            cmdline.contains("solene")
        }
        // If /proc/<pid>/cmdline cannot be read (permissions or race), err on
        // the safe side and do not delete the directory.
        Err(_) => true,
    }
}

fn current_uid() -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata("/proc/self").ok().map(|meta| meta.uid())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Remove leftover temporary private profile/data directories from crashed
/// Solene processes without touching any directory belonging to a live window
/// or another user.
fn cleanup_stale_private_dirs_in(base: &std::path::Path) -> usize {
    let Ok(entries) = std::fs::read_dir(base) else {
        return 0;
    };
    #[cfg_attr(not(unix), allow(unused_variables))]
    let my_uid = current_uid();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(legacy_pid) = parse_legacy_private_dir_pid(name_str) else {
            continue;
        };
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_dir() {
            continue;
        }
        #[cfg(unix)]
        if let Some(uid) = my_uid {
            use std::os::unix::fs::MetadataExt;
            if meta.uid() != uid {
                continue;
            }
        }
        let lock_path = path.join(PRIVATE_LIVE_LOCK_FILE);
        if lock_path.is_file() {
            let Ok(lock_file) = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&lock_path)
            else {
                continue;
            };
            // An exclusive non-blocking flock succeeds only if the owning
            // process has exited (or been SIGKILLed).
            if lock_file.try_lock().is_err() {
                continue;
            }
            if std::fs::remove_dir_all(&path).is_ok() {
                removed += 1;
            }
            drop(lock_file);
        } else if !pid_is_live_solene(legacy_pid) && std::fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(any(feature = "real", test))]
fn is_safe_uuid_filename(uuid: &str) -> bool {
    !uuid.is_empty()
        && uuid.len() <= 128
        && !uuid.contains('/')
        && !uuid.contains('\\')
        && !uuid.contains('\0')
        && uuid != "."
        && uuid != ".."
        && !uuid.contains("..")
}

#[cfg(any(feature = "real", test))]
fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Prepare extensions for an ephemeral private profile.
///
/// Copies only extensions that are enabled, not removed, and explicitly marked
/// `privateBrowsingAllowed: true` in `InstalledExtensions.json`, together with
/// their immutable `.xpi` package files. Never copies extension storage,
/// SQLite databases, lock files, disallowed extensions, or normal-profile
/// browser settings (except `extensions.allow_unsigned` when required by an
/// allowed unsigned extension).
#[cfg(any(feature = "real", test))]
fn copy_private_profile_extensions(
    source_profile: &std::path::Path,
    private_profile: &std::path::Path,
) -> std::io::Result<()> {
    let source_extensions = source_profile.join("data").join("Extensions");
    let installed_json_path = source_extensions.join("InstalledExtensions.json");
    if !installed_json_path.is_file() {
        return Ok(());
    }
    let installed_text = std::fs::read_to_string(&installed_json_path)?;
    let Ok(mut root) = serde_json::from_str::<serde_json::Value>(&installed_text) else {
        return Ok(());
    };
    let Some(entries) = root
        .get("extensionsV2")
        .and_then(serde_json::Value::as_array)
        .cloned()
    else {
        return Ok(());
    };

    let source_installed_dir = source_extensions.join("Installed");
    let mut allowed_entries = Vec::new();
    let mut allowed_ids = std::collections::HashSet::new();
    let mut allowed_uuids = Vec::new();
    let mut needs_allow_unsigned = false;

    for entry in entries {
        let enabled = entry
            .get("enabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let removed = entry
            .get("removed")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let private_allowed = entry
            .get("privateBrowsingAllowed")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let Some(id) = entry
            .get("id")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let Some(uuid) = entry
            .get("uuid")
            .and_then(serde_json::Value::as_str)
            .filter(|uuid| is_safe_uuid_filename(uuid))
        else {
            continue;
        };
        if !enabled || removed || !private_allowed {
            continue;
        }
        let xpi_name = format!("{uuid}.xpi");
        let source_xpi = source_installed_dir.join(&xpi_name);
        let Ok(meta) = std::fs::symlink_metadata(&source_xpi) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        if entry
            .get("verifiedId")
            .is_none_or(serde_json::Value::is_null)
        {
            needs_allow_unsigned = true;
        }
        allowed_ids.insert(id.to_string());
        allowed_uuids.push(xpi_name);
        allowed_entries.push(entry);
    }

    if allowed_entries.is_empty() {
        return Ok(());
    }

    let dest_extensions = private_profile.join("data").join("Extensions");
    let dest_installed_dir = dest_extensions.join("Installed");
    std::fs::create_dir_all(&dest_installed_dir)?;

    for xpi_name in &allowed_uuids {
        std::fs::copy(
            source_installed_dir.join(xpi_name),
            dest_installed_dir.join(xpi_name),
        )?;
    }

    if let Some(obj) = root.as_object_mut() {
        obj.insert(
            "extensionsV2".to_string(),
            serde_json::Value::Array(allowed_entries),
        );
        if let Some(unpinned) = obj
            .get("unpinned")
            .and_then(serde_json::Value::as_array)
            .cloned()
        {
            let filtered: Vec<serde_json::Value> = unpinned
                .into_iter()
                .filter(|item| item.as_str().is_some_and(|id| allowed_ids.contains(id)))
                .collect();
            obj.insert("unpinned".to_string(), serde_json::Value::Array(filtered));
        }
    }
    let filtered_installed = serde_json::to_string_pretty(&root)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    std::fs::write(
        dest_extensions.join("InstalledExtensions.json"),
        filtered_installed,
    )?;

    // Copy and rewrite ExtensionUUIDs.json entries only for allowed extensions.
    let source_uuids_path = source_extensions.join("ExtensionUUIDs.json");
    if let Ok(text) = std::fs::read_to_string(&source_uuids_path)
        && let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let source_root =
            std::fs::canonicalize(source_profile).unwrap_or_else(|_| source_profile.to_path_buf());
        let dest_root = std::fs::canonicalize(private_profile)
            .unwrap_or_else(|_| private_profile.to_path_buf());
        let source_str = source_root.to_string_lossy().into_owned();
        let dest_str = dest_root.to_string_lossy().into_owned();
        let mut filtered_map = serde_json::Map::new();
        for (ext_id, mut val) in map {
            if !allowed_ids.contains(&ext_id) {
                continue;
            }
            if let Some(obj) = val.as_object_mut()
                && let Some(dir_str) = obj
                    .get("directory")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            {
                let rewritten_dir = dir_str.replace(&source_str, &dest_str);
                obj.insert(
                    "directoryBytes".to_string(),
                    serde_json::Value::String(hex_encode(rewritten_dir.as_bytes())),
                );
                obj.insert(
                    "directory".to_string(),
                    serde_json::Value::String(rewritten_dir),
                );
            }
            filtered_map.insert(ext_id, val);
        }
        if !filtered_map.is_empty()
            && let Ok(serialized) =
                serde_json::to_string_pretty(&serde_json::Value::Object(filtered_map))
        {
            std::fs::write(dest_extensions.join("ExtensionUUIDs.json"), serialized)?;
        }
    }

    // Never copy the full Settings.json from the normal profile. Carry over
    // only `extensions.allow_unsigned` when needed by an allowed unsigned
    // extension and enabled in the source profile.
    if needs_allow_unsigned {
        let source_settings = source_profile.join("config").join("Settings.json");
        if let Ok(text) = std::fs::read_to_string(&source_settings)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
            && val
                .get("configVariables")
                .and_then(|v| v.get("extensions.allow_unsigned"))
                .and_then(serde_json::Value::as_bool)
                == Some(true)
        {
            let dest_settings = private_profile.join("config").join("Settings.json");
            if let Some(parent) = dest_settings.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let minimal = serde_json::json!({
                "configVariables": {
                    "extensions.allow_unsigned": true
                }
            });
            std::fs::write(dest_settings, minimal.to_string())?;
        }
    }
    Ok(())
}

#[cfg(any(feature = "real", test))]
fn profile_dir_from_args(mut args: impl Iterator<Item = String>) -> Option<PathBuf> {
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--profile-dir=") {
            if !value.trim().is_empty() {
                return Some(PathBuf::from(value));
            }
            continue;
        }
        if arg == "--profile-dir"
            && let Some(value) = args.next()
            && !value.trim().is_empty()
        {
            return Some(PathBuf::from(value));
        }
    }
    None
}

#[cfg(any(feature = "real", test))]
fn absolute_profile_path(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .join(path)
    }
}

/// Makes this the only Solene for its profile, for as long as the file lives.
/// `None` when another one runs: that one got the arguments and opens the page.
#[cfg(feature = "real")]
fn claim_profile() -> Option<std::fs::File> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let profile = profile_dir();
    let mut hasher = DefaultHasher::new();
    profile.hash(&mut hasher);
    solene_core::default_data_dir().hash(&mut hasher);
    if !rune::single_instance(&format!("solene-{:016x}", hasher.finish())) {
        return None;
    }
    // The name alone is not enough: Rune gives it away when the other one is
    // too slow to answer. That one may also be on its way out.
    let lock = std::fs::create_dir_all(&profile)
        .and_then(|()| std::fs::File::create(profile.join("solene.lock")));
    let lock = match lock {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("solene: can't use {}: {error}", profile.display());
            std::process::exit(1);
        }
    };
    for _ in 0..100 {
        match lock.try_lock() {
            Err(std::fs::TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            // Some network folders know no locks.
            _ => return Some(lock),
        }
    }
    eprintln!("solene: another Solene uses this profile and doesn't answer");
    std::process::exit(1);
}

#[cfg(feature = "real")]
fn profile_dir() -> PathBuf {
    if let Ok(path) = std::env::var("SOLENE_PROFILE")
        && !path.trim().is_empty()
    {
        return absolute_profile_path(PathBuf::from(path));
    }
    absolute_profile_path(
        profile_dir_from_args(std::env::args().skip(1)).unwrap_or_else(default_profile_dir),
    )
}

/// Starts `RealEngine` lazily once Rune's GPU device publishes its DRM render
/// node and `ARGB8888` format modifiers via `ConfigurePresentationGpu` (or on
/// the first `CreateView` when running without GPU presentation). This ensures
/// `WebView::Application` sees the exact modifiers before spawning `ladybird-gpu`
/// instead of racing with post-startup configuration.
#[cfg(feature = "real")]
struct DeferredRealEngine {
    state: Arc<Mutex<DeferredRealState>>,
    starter_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    recycler_target: Arc<Mutex<Option<BufferRecycler>>>,
    start_failed: Arc<AtomicBool>,
}

#[cfg(feature = "real")]
struct DeferredRealState {
    options: Option<RealEngineOptions>,
    starting: bool,
    inner: Option<Arc<RealEngine>>,
    closed: bool,
    failed: Option<String>,
    wake: Option<Arc<dyn Fn() + Send + Sync + 'static>>,
    pending: Vec<EngineCommand>,
    fallback_events: VecDeque<EngineEvent>,
}

#[cfg(feature = "real")]
struct InitialGpuConfig {
    enabled: bool,
    render_node: Option<(u32, u32)>,
    modifiers: Vec<u64>,
}

#[cfg(feature = "real")]
impl DeferredRealEngine {
    fn new(options: RealEngineOptions, start_failed: Arc<AtomicBool>) -> Self {
        Self {
            state: Arc::new(Mutex::new(DeferredRealState {
                options: Some(options),
                starting: false,
                inner: None,
                closed: false,
                failed: None,
                wake: None,
                pending: Vec::new(),
                fallback_events: VecDeque::new(),
            })),
            starter_thread: Mutex::new(None),
            recycler_target: Arc::new(Mutex::new(None)),
            start_failed,
        }
    }

    fn spawn_start_locked(
        &self,
        guard: &mut DeferredRealState,
        gpu_config: Option<InitialGpuConfig>,
    ) {
        if guard.starting || guard.inner.is_some() || guard.closed || guard.failed.is_some() {
            return;
        }
        guard.starting = true;
        let mut options = guard.options.take().unwrap_or_default();
        if let Some(gpu) = gpu_config {
            options.presentation_gpu_enabled = gpu.enabled;
            options.presentation_render_node = gpu.render_node;
            options.presentation_modifiers = gpu.modifiers;
        }
        let state = Arc::clone(&self.state);
        let recycler_target = Arc::clone(&self.recycler_target);
        let start_failed = Arc::clone(&self.start_failed);
        if let Ok(handle) = std::thread::Builder::new()
            .name("solene-engine-start".to_string())
            .spawn(move || match RealEngine::with_options(options) {
                Ok(engine) => {
                    let engine = Arc::new(engine);
                    loop {
                        let batch = {
                            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                            if guard.closed {
                                guard.starting = false;
                                guard.pending.clear();
                                break;
                            }
                            if guard.pending.is_empty() {
                                let wake = guard.wake.clone();
                                if let Some(cb) = &wake {
                                    let cb = Arc::clone(cb);
                                    engine.set_wake_callback(Some(Box::new(move || cb())));
                                }
                                if let Some(recycler) = engine.cpu_buffer_recycler() {
                                    *recycler_target.lock().unwrap_or_else(|e| e.into_inner()) =
                                        Some(recycler);
                                }
                                guard.inner = Some(Arc::clone(&engine));
                                guard.starting = false;
                                drop(guard);
                                if let Some(cb) = wake {
                                    cb();
                                }
                                return;
                            }
                            std::mem::take(&mut guard.pending)
                        };
                        for queued in batch {
                            let _ = engine.send(queued);
                        }
                    }
                    let _ = engine.shutdown();
                }
                Err(error) => {
                    let message = format!("failed to start the real engine: {error}");
                    eprintln!("solene: {message}");
                    start_failed.store(true, Ordering::SeqCst);
                    let wake = {
                        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.starting = false;
                        guard.failed = Some(message);
                        guard.pending.clear();
                        guard
                            .fallback_events
                            .push_back(EngineEvent::ShutdownRequested);
                        guard.wake.clone()
                    };
                    if let Some(cb) = wake {
                        cb();
                    }
                }
            })
        {
            *self
                .starter_thread
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(handle);
        }
    }
}

#[cfg(feature = "real")]
impl Engine for DeferredRealEngine {
    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            cpu_frames: true,
            dmabuf_frames: true,
            popups: true,
            crash_events: true,
        }
    }

    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
        let engine = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(engine) = &guard.inner {
                Some(Arc::clone(engine))
            } else if guard.closed {
                return Err(EngineError::Closed);
            } else if let Some(message) = &guard.failed {
                return Err(EngineError::Backend(message.clone()));
            } else {
                let trigger = match &command {
                    EngineCommand::ConfigurePresentationGpu {
                        render_node,
                        modifiers,
                        enable,
                        ..
                    } => Some(Some(InitialGpuConfig {
                        enabled: *enable,
                        render_node: *render_node,
                        modifiers: modifiers.clone(),
                    })),
                    EngineCommand::CreateView { .. } => Some(None),
                    _ => None,
                };
                guard.pending.push(command);
                if let Some(gpu_config) = trigger {
                    self.spawn_start_locked(&mut guard, gpu_config);
                }
                return Ok(());
            }
        };
        engine.expect("engine started").send(command)
    }

    fn poll_event(&self) -> Option<EngineEvent> {
        let engine = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(event) = guard.fallback_events.pop_front() {
                return Some(event);
            }
            guard.inner.as_ref().map(Arc::clone)
        };
        engine.and_then(|engine| engine.poll_event())
    }

    fn drain_events(&self, max: usize) -> Vec<EngineEvent> {
        let (mut events, engine) = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let count = guard.fallback_events.len().min(max);
            let events: Vec<_> = guard.fallback_events.drain(..count).collect();
            (events, guard.inner.as_ref().map(Arc::clone))
        };
        if let Some(engine) = engine
            && events.len() < max
        {
            events.extend(engine.drain_events(max - events.len()));
        }
        events
    }

    fn set_wake_callback(&self, callback: Option<WakeCallback>) {
        let wrapped: Option<Arc<dyn Fn() + Send + Sync + 'static>> = callback.map(Arc::from);
        let engine = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.wake = wrapped.clone();
            guard.inner.as_ref().map(Arc::clone)
        };
        if let Some(engine) = engine {
            engine.set_wake_callback(wrapped.map(|cb| -> WakeCallback { Box::new(move || cb()) }));
        }
    }

    fn cpu_buffer_recycler(&self) -> Option<BufferRecycler> {
        let target = Arc::clone(&self.recycler_target);
        Some(Arc::new(move |buffer| {
            let recycler = target.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(recycler) = recycler {
                recycler(buffer);
            }
        }))
    }

    fn shutdown(&self) -> Result<(), EngineError> {
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.closed = true;
            guard.pending.clear();
        }
        let starter = self
            .starter_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(handle) = starter {
            let _ = handle.join();
        }
        let engine = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .inner
            .as_ref()
            .map(Arc::clone);
        if let Some(engine) = engine {
            engine.shutdown()
        } else {
            Ok(())
        }
    }
}

fn build_engine(
    use_mock: bool,
    profile_override: &Option<PathBuf>,
    private_profile: bool,
    #[cfg(feature = "real")] start_failed: Arc<AtomicBool>,
) -> Result<Box<dyn Engine>, String> {
    let _ = profile_override;
    let _ = private_profile;
    if !use_mock {
        #[cfg(feature = "real")]
        {
            let profile = profile_override.clone().unwrap_or_else(profile_dir);
            let options = RealEngineOptions {
                sdk_directory: Installed::find().map(|installed| installed.engine()),
                profile_directory: Some(profile),
                mode: RealEngineMode::Normal,
                private_profile,
                ..Default::default()
            };
            return Ok(Box::new(DeferredRealEngine::new(options, start_failed)));
        }
    }
    #[cfg(feature = "mock")]
    {
        Ok(Box::new(MockEngine::new()))
    }
    #[cfg(not(feature = "mock"))]
    {
        Err("this build has no mock engine; rebuild with --features mock".to_string())
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if !solene_ui::are_safe(&arguments) {
        eprintln!("solene: --link takes one address and nothing else");
        std::process::exit(2);
    }
    let installed = Installed::find();
    // Held until the end, so that no update takes the files away.
    let _in_use = installed.as_ref().and_then(Installed::hold);

    // Reclaim any temporary private profile/data folders left behind by
    // previously crashed private windows without touching live ones.
    let _ = cleanup_stale_private_dirs_in(&std::env::temp_dir());

    // The same name as `solene.desktop`, so a taskbar shows the right icon.
    rune::set_app_id("solene");
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    #[cfg(not(windows))]
    let _ =
        rune::set_app_icon(&include_bytes!("../../../solene-logos/icon-sizes/solene-256.png")[..]);

    // Rune owns its own tooling flags (`--snap`, `--tree`, `--scene`, ...);
    // app arguments stay in extra_args().
    let private_window = private_requested();
    #[cfg(feature = "real")]
    let _profile_lock = if private_window || mock_requested() {
        None
    } else {
        let Some(lock) = claim_profile() else {
            return;
        };
        Some(lock)
    };
    let (private_profile, _private_profile_lock) = if private_window {
        match create_private_profile_dir() {
            Ok((path, lock)) => (Some(path), Some(lock)),
            Err(error) => {
                eprintln!("solene: failed to create a temporary private profile: {error}");
                std::process::exit(1);
            }
        }
    } else {
        (None, None)
    };
    #[cfg(feature = "real")]
    if let Some(path) = &private_profile {
        let source = profile_dir();
        if let Err(error) = copy_private_profile_extensions(&source, path) {
            eprintln!("solene: could not prepare extensions for the private window: {error}");
        }
    }
    #[cfg(feature = "real")]
    let start_failed = Arc::new(AtomicBool::new(false));
    let engine = match build_engine(
        mock_requested(),
        &private_profile,
        private_window,
        #[cfg(feature = "real")]
        Arc::clone(&start_failed),
    ) {
        Ok(engine) => engine,
        Err(error) => {
            if let Some(path) = &private_profile {
                cleanup_private_profile_dir(path);
            }
            eprintln!("solene: {error}");
            std::process::exit(1);
        }
    };
    let store = ConfigStore::new(config_path());
    let options = solene_ui::RunOptions {
        theme: theme_name(),
        addresses: addresses(),
        private_window,
        commit: option_env!("SOLENE_COMMIT"),
        installed,
        restarted: std::env::args().any(|arg| arg == "--restarted"),
    };
    solene_ui::run_with_options(engine, store, options);
    if let Some(path) = private_profile {
        drop(_private_profile_lock);
        cleanup_private_profile_dir(&path);
    }
    #[cfg(feature = "real")]
    if start_failed.load(Ordering::SeqCst) {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> impl Iterator<Item = String> {
        items
            .iter()
            .map(|item| (*item).to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn config_argument_accepts_both_forms_and_ignores_mock() {
        assert_eq!(
            config_path_from_args(args(&["--config", "/tmp/solene.toml", "--mock"])),
            Some(PathBuf::from("/tmp/solene.toml"))
        );
        assert_eq!(
            config_path_from_args(args(&["--mock", "--config=/tmp/solene.toml"])),
            Some(PathBuf::from("/tmp/solene.toml"))
        );
        assert_eq!(
            config_path_from_args(args(&["--mock", "--snap", "out.png"])),
            None
        );
        assert_eq!(
            config_path_from_args(args(&["--config", "", "--mock"])),
            None
        );
        assert_eq!(config_path_from_args(args(&["--config"])), None);
    }

    #[test]
    fn profile_argument_accepts_both_forms() {
        assert_eq!(
            profile_dir_from_args(args(&["--profile-dir", "/tmp/solene-profile"])),
            Some(PathBuf::from("/tmp/solene-profile"))
        );
        assert_eq!(
            profile_dir_from_args(args(&["--profile-dir=/tmp/solene-profile", "--mock"])),
            Some(PathBuf::from("/tmp/solene-profile"))
        );
        assert_eq!(profile_dir_from_args(args(&["--profile-dir", ""])), None);
    }

    #[test]
    fn relative_profile_paths_become_absolute() {
        let path = absolute_profile_path(PathBuf::from("./prof"));
        assert!(path.is_absolute());
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("prof")
        );
        let absolute = absolute_profile_path(PathBuf::from("/tmp/prof"));
        assert_eq!(absolute, PathBuf::from("/tmp/prof"));
    }

    #[test]
    fn theme_argument_accepts_both_forms() {
        assert_eq!(
            theme_name_from_args(args(&["--mock", "--theme-name", "midnight"])),
            Some("midnight".to_string())
        );
        assert_eq!(
            theme_name_from_args(args(&["--theme-name=neutral", "--mock"])),
            Some("neutral".to_string())
        );
        assert_eq!(theme_name_from_args(args(&["--theme-name", "  "])), None);
        assert_eq!(theme_name_from_args(args(&["--mock"])), None);
    }

    #[test]
    fn private_flag_is_recognized() {
        assert!(private_requested_from_args(args(&["--mock", "--private"])));
        assert!(!private_requested_from_args(args(&["--mock"])));
        assert!(!private_requested_from_args(args(&["--private-dir"])));
    }

    #[test]
    fn private_profile_dir_is_created_and_removed_with_contents() {
        let base = std::env::temp_dir().join(format!(
            "solene-private-profile-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&base).unwrap();
        let path = private_profile_path_in(&base, 4242, 99);
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("solene-private-4242-99")
        );
        std::fs::create_dir_all(path.join("data")).unwrap();
        std::fs::write(path.join("data/Ladybird.db"), b"test").unwrap();
        assert!(path.exists());
        cleanup_private_profile_dir(&path);
        assert!(!path.exists());
        assert!(base.exists());
        cleanup_private_profile_dir(&base);

        let (created, lock) = create_private_profile_dir().expect("private profile dir");
        assert!(created.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&created).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "private profile dir must be 0700");
        }
        assert_eq!(
            created
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.starts_with("solene-private-")),
            Some(true)
        );
        std::fs::write(created.join("Cookies"), b"private").unwrap();
        drop(lock);
        cleanup_private_profile_dir(&created);
        assert!(!created.exists());
    }

    #[test]
    fn private_profile_copies_only_private_allowed_extensions_without_storage_or_full_settings() {
        let base = std::env::temp_dir().join(format!(
            "solene-private-ext-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        let source = base.join("source");
        let dest = base.join("private");
        std::fs::create_dir_all(source.join("data/Extensions/Installed")).unwrap();
        std::fs::create_dir_all(source.join("data/Extensions/Storage")).unwrap();
        std::fs::create_dir_all(source.join("config")).unwrap();
        std::fs::write(
            source.join("data/Extensions/Storage/secret.sqlite"),
            b"normal-profile-storage",
        )
        .unwrap();
        std::fs::write(
            source.join("data/Extensions/InstalledExtensions.json"),
            r#"{
  "extensionsV2": [
    {
      "id": "allowed@solene.test",
      "verifiedId": null,
      "name": "Allowed Ext",
      "version": "1.0",
      "uuid": "uuid-allowed",
      "enabled": true,
      "removed": false,
      "privateBrowsingAllowed": true
    },
    {
      "id": "disallowed@solene.test",
      "verifiedId": "disallowed@solene.test",
      "name": "Disallowed Ext",
      "version": "1.0",
      "uuid": "uuid-disallowed",
      "enabled": true,
      "removed": false,
      "privateBrowsingAllowed": false
    },
    {
      "id": "disabled@solene.test",
      "verifiedId": "disabled@solene.test",
      "name": "Disabled Ext",
      "version": "1.0",
      "uuid": "uuid-disabled",
      "enabled": false,
      "removed": false,
      "privateBrowsingAllowed": true
    }
  ]
}"#,
        )
        .unwrap();
        std::fs::write(
            source.join("data/Extensions/Installed/uuid-allowed.xpi"),
            b"allowed-xpi",
        )
        .unwrap();
        std::fs::write(
            source.join("data/Extensions/Installed/uuid-disallowed.xpi"),
            b"disallowed-xpi",
        )
        .unwrap();
        std::fs::write(
            source.join("data/Extensions/Installed/uuid-disabled.xpi"),
            b"disabled-xpi",
        )
        .unwrap();
        let source_root = std::fs::canonicalize(&source).unwrap();
        let source_str = source_root.to_string_lossy().into_owned();
        let source_hex = super::hex_encode(source_str.as_bytes());
        std::fs::write(
            source.join("data/Extensions/ExtensionUUIDs.json"),
            format!(
                r#"{{
  "allowed@solene.test":{{"uuid":"u1","directory":"{source_str}/data/Extensions/Installed/uuid-allowed.xpi","directoryBytes":"{}"}},
  "disallowed@solene.test":{{"uuid":"u2","directory":"{source_str}/data/Extensions/Installed/uuid-disallowed.xpi","directoryBytes":"{}"}}
}}"#,
                super::hex_encode(
                    format!("{source_str}/data/Extensions/Installed/uuid-allowed.xpi").as_bytes()
                ),
                super::hex_encode(
                    format!("{source_str}/data/Extensions/Installed/uuid-disallowed.xpi").as_bytes()
                ),
            ),
        )
        .unwrap();
        std::fs::write(
            source.join("data/Extensions/InstalledExtensions.json.lock"),
            b"lock",
        )
        .unwrap();
        std::fs::write(
            source.join("config/Settings.json"),
            r#"{"content":{"zoomPerHost":{"secret.example":1.5}},"configVariables":{"extensions.allow_unsigned":true}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(&dest).unwrap();

        copy_private_profile_extensions(&source, &dest).unwrap();

        // Only the private-allowed, enabled extension package is copied.
        assert_eq!(
            std::fs::read(dest.join("data/Extensions/Installed/uuid-allowed.xpi")).unwrap(),
            b"allowed-xpi"
        );
        assert!(
            !dest
                .join("data/Extensions/Installed/uuid-disallowed.xpi")
                .exists()
        );
        assert!(
            !dest
                .join("data/Extensions/Installed/uuid-disabled.xpi")
                .exists()
        );
        // Storage and locks are NEVER copied.
        assert!(!dest.join("data/Extensions/Storage").exists());
        assert!(
            !dest
                .join("data/Extensions/InstalledExtensions.json.lock")
                .exists()
        );

        let installed =
            std::fs::read_to_string(dest.join("data/Extensions/InstalledExtensions.json")).unwrap();
        assert!(installed.contains("allowed@solene.test"));
        assert!(!installed.contains("disallowed@solene.test"));
        assert!(!installed.contains("disabled@solene.test"));

        let dest_root = std::fs::canonicalize(&dest).unwrap();
        let dest_str = dest_root.to_string_lossy();
        let uuids =
            std::fs::read_to_string(dest.join("data/Extensions/ExtensionUUIDs.json")).unwrap();
        assert!(uuids.contains(&format!(
            "{dest_str}/data/Extensions/Installed/uuid-allowed.xpi"
        )));
        assert!(!uuids.contains("disallowed@solene.test"));
        assert!(!uuids.contains(&source_hex));

        // Settings.json must not leak normal-profile hosts like zoomPerHost.
        let settings = std::fs::read_to_string(dest.join("config/Settings.json")).unwrap();
        assert!(settings.contains("extensions.allow_unsigned"));
        assert!(!settings.contains("secret.example"));
        assert!(!settings.contains("zoomPerHost"));

        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn stale_private_dir_cleanup_removes_crashed_dirs_and_keeps_live_locked_dirs() {
        let base = std::env::temp_dir().join(format!(
            "solene-stale-cleanup-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&base).unwrap();

        // 1. Live private dir with active exclusive flock must NOT be deleted.
        let live_dir = base.join("solene-private-999999-1");
        std::fs::create_dir_all(&live_dir).unwrap();
        let live_lock = acquire_private_dir_lock(&live_dir).unwrap();

        // 2. Crashed private dir whose lock is no longer held MUST be deleted.
        let crashed_dir = base.join("solene-private-999998-2");
        std::fs::create_dir_all(&crashed_dir).unwrap();
        let crashed_lock = acquire_private_dir_lock(&crashed_dir).unwrap();
        drop(crashed_lock);

        // 3. Crashed private-data dir whose lock is no longer held MUST be deleted.
        let crashed_data = base.join("solene-private-data-999997-3");
        std::fs::create_dir_all(&crashed_data).unwrap();
        let crashed_data_lock = acquire_private_dir_lock(&crashed_data).unwrap();
        drop(crashed_data_lock);

        // 4. Unrelated dir must NOT be touched.
        let unrelated = base.join("other-folder");
        std::fs::create_dir_all(&unrelated).unwrap();

        let removed = cleanup_stale_private_dirs_in(&base);
        assert_eq!(removed, 2);
        assert!(live_dir.exists(), "live locked private dir must remain");
        assert!(!crashed_dir.exists(), "crashed private dir must be removed");
        assert!(
            !crashed_data.exists(),
            "crashed private-data dir must be removed"
        );
        assert!(unrelated.exists(), "unrelated dir must remain");

        drop(live_lock);
        let _ = std::fs::remove_dir_all(base);
    }
}
