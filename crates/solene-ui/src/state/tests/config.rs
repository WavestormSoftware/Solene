#![allow(unused_imports)]
use super::*;

#[test]
fn config_failures_keep_last_good_settings_and_recover() {
    let file = TempConfig::new("[layout]\nsidebar_width = 250\n");
    let (engine, _commands, _events) = FakeEngine::new();
    let store = ConfigStore::new(&file.path);
    let mut state = State::new(Box::new(engine), store);
    assert_eq!(state.config.layout.sidebar_width, 250);
    assert!(state.config_error.is_none());
    state.sidebar_width_override = Some(320.0);

    file.write("[layout]\nsidebar_width = 10\n");
    let result = state.config_store.reload();
    match &result {
        ReloadResult::Failed(error) => assert_eq!(error.line, Some(2)),
        other => panic!("expected parse failure, got {other:?}"),
    }
    assert!(state.apply_config_reload(result));
    assert_eq!(state.config.layout.sidebar_width, 250);
    let error = state.config_error.clone().expect("config error");
    assert_eq!(error.line, Some(2));
    assert!(!state.apply_config_reload(ReloadResult::Failed(error)));
    assert!(!state.apply_config_reload(ReloadResult::Unchanged));
    assert_eq!(state.config.layout.sidebar_width, 250);

    file.write(
        "[layout]\nsidebar_width = 300\ncollapsed = true\nframeless = true\n[appearance]\ntheme = \"wavestorm\"\n",
    );
    let result = state.config_store.reload();
    assert_eq!(result, ReloadResult::Reloaded);
    assert!(state.apply_config_reload(result));
    assert_eq!(state.config.layout.sidebar_width, 300);
    assert!(state.config.layout.collapsed);
    assert!(state.config.layout.frameless);
    assert_eq!(state.config.appearance.theme, "wavestorm");
    assert!(state.config_error.is_none());
    assert_eq!(state.sidebar_width_override, None);
    assert_eq!(state.effective_sidebar_width(), SIDEBAR_COLLAPSED);
    assert!(!state.frameless_revealed);
    assert_eq!(desired_color_scheme(&state.config), ColorScheme::Dark);

    let bad_initial = TempConfig::new("[layout]\nsidebar_width = 5\n");
    let (engine, _, _) = FakeEngine::new();
    let store = ConfigStore::new(&bad_initial.path);
    let state = State::new(Box::new(engine), store);
    assert_eq!(
        state.config.layout.sidebar_width,
        Config::default().layout.sidebar_width
    );
    assert_eq!(
        state.config_error.as_ref().and_then(|error| error.line),
        Some(2)
    );
}

#[test]
fn color_scheme_tracks_theme_and_mode() {
    let mut config = Config::default();
    assert_eq!(desired_color_scheme(&config), ColorScheme::System);
    config.appearance.mode = AppearanceMode::Light;
    assert_eq!(desired_color_scheme(&config), ColorScheme::Light);
    config.appearance.mode = AppearanceMode::Dark;
    assert_eq!(desired_color_scheme(&config), ColorScheme::Dark);
    config.appearance.mode = AppearanceMode::System;
    config.appearance.theme = "wavestorm".to_string();
    assert_eq!(desired_color_scheme(&config), ColorScheme::Dark);
    assert_eq!(
        color_scheme_for(AppearanceMode::System),
        ColorScheme::System
    );
}
