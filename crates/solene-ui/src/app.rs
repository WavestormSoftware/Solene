//! Rune app wiring for Solene.

use rune::{AppSpec, Titlebar, Tx};
use solene_core::ConfigStore;
use solene_engine::Engine;

use crate::state::{
    SCENES, State, TOOLBAR_HEIGHT, desired_color_scheme, on_app_key, poll_state, setup_state,
};
use crate::view::view;

fn on_close(state: &mut State, _tx: &mut Tx) {
    let _ = state.engine.shutdown();
}

/// Optional launch overrides for the UI shell.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// Theme name override (e.g. `wavestorm`) applied after loading config and before
    /// the first frame; snapshot scenes and app arguments use this.
    pub theme: Option<String>,
    /// Optional URL to open at startup in the active tab.
    pub initial_url: Option<String>,
}

/// Run the Solene UI against `engine`.
///
/// The caller decides which engine implementation is used; `solene-ui` only sees the
/// `Engine` trait.
pub fn run(engine: Box<dyn Engine>, config_store: ConfigStore) {
    run_with_options(engine, config_store, RunOptions::default());
}

/// Run the Solene UI with launch overrides such as a theme name.
pub fn run_with_options(engine: Box<dyn Engine>, config_store: ConfigStore, options: RunOptions) {
    let mut state = State::new(engine, config_store);
    if let Some(theme) = options
        .theme
        .as_deref()
        .filter(|theme| !theme.trim().is_empty())
    {
        state.set_theme_override(theme);
    }
    if let Some(url) = options.initial_url.as_deref() {
        state.navigate_active(url);
    }
    let initial_scheme = desired_color_scheme(&state.config);
    let mut spec = AppSpec::without_init("Solene", (1280.0, 800.0), view);
    spec.min_size = Some((720.0, 480.0));
    spec.scenes = SCENES;
    spec.setup = Some(setup_state);
    spec.poll = Some(poll_state);
    spec.on_key = Some(on_app_key);
    spec.with_state(state)
        .titlebar(
            Titlebar::new(TOOLBAR_HEIGHT)
                .controls(false)
                .own_frame(true),
        )
        .color_scheme(initial_scheme)
        .on_close(on_close)
        .run();
}
