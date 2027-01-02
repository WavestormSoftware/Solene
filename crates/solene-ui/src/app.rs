//! Rune app wiring for Solene.

use rune::{App, AppSpec, ColorScheme, SharedWindowSpec, Titlebar};
use solene_core::ConfigStore;
use solene_engine::Engine;
use solene_store::{Geometry, Store};

use crate::shell::{self, Shell};
use crate::state::{DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, State, TOOLBAR_HEIGHT, scenes};
use crate::state::{ExtensionWindowRequestData, POPUP_MIN_SIZE};

const MIN_SIZE: (f32, f32) = (480.0, 360.0);

/// Optional launch overrides for the UI shell.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// Theme name override (e.g. `midnight`) applied after loading config and before
    /// the first frame; snapshot scenes and app arguments use this.
    pub theme: Option<String>,
    /// Pages to open at startup.
    pub addresses: Vec<String>,
    /// Open this window as a private window (no session/history writes).
    pub private_window: bool,
    /// Which commit this build is, for the About page.
    pub commit: Option<&'static str>,
    /// Where Solene was installed, if it was.
    pub installed: Option<solene_update::Installed>,
    /// Solene closed itself a moment ago, for an update.
    pub restarted: bool,
}

/// Run the Solene UI against `engine`.
///
/// The caller decides which engine implementation is used; `solene-ui` only sees the
/// `Engine` trait.
pub fn run(engine: Box<dyn Engine>, config_store: ConfigStore) {
    run_with_options(engine, config_store, RunOptions::default());
}

fn create_private_directory(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        // Atomic creation that fails if the path already exists, with mode 0700
        // before any private data can be written into it.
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

const PRIVATE_LIVE_LOCK_FILE: &str = ".solene-live.lock";

fn create_private_data_dir() -> std::io::Result<(std::path::PathBuf, std::fs::File)> {
    let base_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    for attempt in 0u128..16 {
        let path = std::env::temp_dir().join(format!(
            "solene-private-data-{}-{}",
            std::process::id(),
            base_nanos.wrapping_add(attempt)
        ));
        match create_private_directory(&path) {
            Ok(()) => {
                let lock = std::fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .read(true)
                    .write(true)
                    .open(path.join(PRIVATE_LIVE_LOCK_FILE))?;
                if lock.try_lock().is_err() {
                    let _ = std::fs::remove_dir_all(&path);
                    continue;
                }
                return Ok((path, lock));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create a unique private data directory",
    ))
}

/// Run the Solene UI with launch overrides such as a theme name.
pub(crate) fn build_app(state: State, initial_scheme: ColorScheme) -> App<Shell> {
    let title = if state.private_window {
        "Solene — Private"
    } else {
        "Solene"
    };
    let geometry = state.geometry;
    let mut spec = AppSpec::without_init(title, window_size(geometry), shell::view);
    spec.min_size = Some(MIN_SIZE);
    spec.scenes = scenes();
    spec.setup = Some(shell::setup);
    spec.poll = Some(shell::poll);
    spec.on_key = Some(shell::key);
    let mut app = spec.with_state(Shell::from(state));
    if let Some(geometry) = geometry {
        app = app.maximized(geometry.maximized);
        // Wayland places windows itself and never told us where this one was.
        if (geometry.x, geometry.y) != (0, 0) {
            app = app.logical_position((geometry.x.into(), geometry.y.into()));
        }
    } else if screen_is_small() {
        app = app.maximized(true);
    }
    app.on_placement(shell::placement)
        .titlebar(titlebar())
        .color_scheme(initial_scheme)
        .keep_running()
        .on_close(shell::closed)
        .on_quit(shell::quit)
        .on_open_args(crate::started::again)
        .on_modifiers(shell::modifiers)
        .on_focus(shell::focus)
        .on_visibility(shell::visibility)
        .on_ime(shell::ime)
        .on_clipboard_change(shell::clipboard)
}

/// Windows lets a first window reach past the edges of the screen. Wayland and X11
/// window managers keep it inside.
fn screen_is_small() -> bool {
    #[cfg(windows)]
    return solene_windows::free_screen()
        .is_some_and(|(w, h)| w < DEFAULT_WINDOW_WIDTH + 40.0 || h < DEFAULT_WINDOW_HEIGHT + 40.0);
    #[cfg(not(windows))]
    false
}

/// The size from last time, within sane limits.
fn window_size(geometry: Option<Geometry>) -> (f32, f32) {
    geometry.map_or((DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT), |g| {
        (
            (g.width as f32).clamp(MIN_SIZE.0, 16_000.0),
            (g.height as f32).clamp(MIN_SIZE.1, 16_000.0),
        )
    })
}

fn titlebar() -> Titlebar {
    Titlebar::new(TOOLBAR_HEIGHT)
        .controls(false)
        .own_frame(true)
}

/// Any window after the first.
pub(crate) fn window_spec(key: String, geometry: Option<Geometry>) -> SharedWindowSpec<Shell> {
    SharedWindowSpec::new(key, "Solene", window_size(geometry), shell::view)
        .min_size(MIN_SIZE)
        .poll(shell::poll)
        .on_key(shell::key)
        .on_mods(shell::modifiers)
        .on_focus(shell::focus)
        .on_visibility(shell::visibility)
        .on_ime(shell::ime)
        .on_close(shell::closed)
        .titlebar(titlebar())
}

/// A window that an extension opens, where and as large as it asks.
pub(crate) fn extension_spec(
    key: String,
    state: &State,
    request: &ExtensionWindowRequestData,
) -> SharedWindowSpec<Shell> {
    let mut spec = window_spec(key, state.geometry);
    if state.is_popup_window() {
        let title = state.opened_by().unwrap_or("Solene");
        let size = state
            .geometry
            .map_or(MIN_SIZE, |at| (at.width as f32, at.height as f32));
        spec = SharedWindowSpec {
            title: title.into(),
            size,
            ..spec
        }
        .min_size(POPUP_MIN_SIZE);
    }
    if let Some(at) = state.geometry
        && (request.left.is_some() || request.top.is_some())
    {
        spec = spec.logical_position((at.x.into(), at.y.into()));
    }
    if request.focused == Some(false) {
        spec = spec.open_inactive();
    }
    spec
}

/// A small window for one video, above the others where the desktop allows it.
pub(crate) fn video_spec(key: String, size: (f32, f32)) -> SharedWindowSpec<Shell> {
    SharedWindowSpec::new(key, "Picture in picture", size, shell::view)
        .options(rune::WindowOptions::default().always_on_top(true))
        .min_size(crate::parts::page::video::smallest(size))
        .aspect_ratio(size)
        .poll(shell::poll)
        .on_key(shell::key)
        .on_focus(shell::focus)
        .on_visibility(shell::visibility)
        .on_close(shell::closed)
        .titlebar(titlebar())
}

pub fn run_with_options(engine: Box<dyn Engine>, config_store: ConfigStore, options: RunOptions) {
    // A private window keeps its session, bookmarks and downloads off the
    // normal data folder. The ephemeral folder is removed when the window exits.
    let (ephemeral_data_dir, _ephemeral_data_lock) = if options.private_window {
        match create_private_data_dir() {
            Ok((path, lock)) => (Some(path), Some(lock)),
            Err(error) => {
                eprintln!("solene: failed to create a temporary private data directory: {error}");
                (None, None)
            }
        }
    } else {
        (None, None)
    };
    let data_dir = if options.private_window {
        // Never fall back to the persistent data directory for a private window.
        None
    } else {
        Some(solene_core::default_data_dir())
    };
    let store = data_dir.map_or_else(Store::in_memory, |dir| Store::open(&dir));
    let hub = shell::Hub::new(engine);
    let geometry = store.session().previous().first().and_then(|w| w.geometry);
    let mut state = State::new_for_app(hub.port(0), config_store, store);
    state.hub = Some(hub);
    crate::parts::settings::set_commit(options.commit);
    state.geometry = geometry;
    if let Some(theme) = options
        .theme
        .as_deref()
        .filter(|theme| !theme.trim().is_empty())
    {
        state.set_theme_override(theme);
    }
    if options.private_window {
        state.set_private_window(true);
    }
    state
        .parts
        .privacy
        .use_computer(solene_services::adblock::default_filter_dir());
    if !options.private_window {
        let dir = solene_services::addons::default_addon_dir();
        state.parts.extras.use_computer(dir);
        state.always_restore = options.restarted;
        let cache = solene_core::dirs::cache();
        if let (Some(installed), Some(cache)) = (options.installed, cache) {
            let folder = cache.join("solene/updates");
            state.parts.updates.use_computer(installed, folder);
        }
    }
    state.pending_addresses = options.addresses;
    let initial_scheme = state.desired_color_scheme();
    if options.private_window {
        // Rune's default fast exit skips code after `run()`. Private windows
        // must run their cleanup, so ask for an orderly exit for this process.
        rune::orderly_exit();
    }
    build_app(state, initial_scheme).run();
    if let Some(path) = ephemeral_data_dir {
        drop(_ephemeral_data_lock);
        let _ = std::fs::remove_dir_all(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use solene_engine::{
        EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };

    struct ShutdownEngine {
        shutdowns: Arc<AtomicUsize>,
    }

    impl Engine for ShutdownEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: false,
                dmabuf_frames: false,
                popups: false,
                crash_events: false,
            }
        }

        fn send(&self, _command: EngineCommand) -> Result<(), EngineError> {
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            None
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            self.shutdowns.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[test]
    fn private_window_uses_private_title_and_marks_tabs() {
        {
            let normal = State::for_test(Box::new(ShutdownEngine {
                shutdowns: Arc::new(AtomicUsize::new(0)),
            }));
            let app = build_app(normal, rune::ColorScheme::Light);
            let mut rt = app.headless_runtime((1280.0, 800.0), rune::Env::new(true, 1.0));
            rt.frame(0.0);
            let tree = rt.accessibility_tree();
            assert!(
                !tree
                    .nodes
                    .iter()
                    .any(|(_, node)| node.author_id() == Some("tb-private-badge")),
                "normal window must not show private toolbar badge"
            );
        }
        let state = State::for_test(Box::new(ShutdownEngine {
            shutdowns: Arc::new(AtomicUsize::new(0)),
        }));
        let mut state = state;
        state.set_private_window(true);
        {
            let app = build_app(state, rune::ColorScheme::Light);
            let mut rt = app.headless_runtime((1280.0, 800.0), rune::Env::new(true, 1.0));
            rt.frame(0.0);
            assert_eq!(rt.window_title(), Some("Solene — Private"));
            let tree = rt.accessibility_tree();
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.author_id() == Some("tb-private-badge")),
                "private window must render the private toolbar badge"
            );
        }
        let (dir, lock) = create_private_data_dir().expect("private data dir");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "private data dir must be 0700");
        }
        std::fs::write(dir.join("items.toml"), "test").unwrap();
        drop(lock);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!dir.exists());
    }

    #[test]
    fn close_and_quit_hooks_shut_down_the_engine() {
        let close_shutdowns = Arc::new(AtomicUsize::new(0));
        let state = State::for_test(Box::new(ShutdownEngine {
            shutdowns: Arc::clone(&close_shutdowns),
        }));
        // keep_running keeps the app alive when the last window closes, so only
        // the on_close hook can shut the engine down.
        let app = build_app(state, rune::ColorScheme::Light);
        assert!(app.on_close.is_some());
        assert!(app.on_quit.is_some());
        let mut rt = app
            .keep_running()
            .headless_runtime((1280.0, 800.0), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        assert_eq!(close_shutdowns.load(Ordering::SeqCst), 0);
        assert_eq!(rt.request_close(), rune::CloseResponse::Close);
        assert_eq!(close_shutdowns.load(Ordering::SeqCst), 1);

        // request_quit (the inspect/Ctrl+Q/menu quit path) must run on_quit.
        let quit_shutdowns = Arc::new(AtomicUsize::new(0));
        let state = State::for_test(Box::new(ShutdownEngine {
            shutdowns: Arc::clone(&quit_shutdowns),
        }));
        let app = build_app(state, rune::ColorScheme::Light);
        assert!(app.on_close.is_some());
        assert!(app.on_quit.is_some());
        let mut rt = app.headless_runtime((1280.0, 800.0), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        assert_eq!(
            rt.request_quit(rune::QuitReason::User),
            rune::QuitResponse::Quit
        );
        assert!(quit_shutdowns.load(Ordering::SeqCst) >= 1);
    }
}
