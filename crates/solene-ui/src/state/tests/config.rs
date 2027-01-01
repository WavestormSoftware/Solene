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
        "[layout]\nsidebar_width = 300\ncollapsed = true\nframeless = true\n[appearance]\ntheme = \"midnight\"\n",
    );
    let result = state.config_store.reload();
    assert_eq!(result, ReloadResult::Reloaded);
    assert!(state.apply_config_reload(result));
    assert_eq!(state.config.layout.sidebar_width, 300);
    assert!(state.config.layout.collapsed);
    assert!(state.config.layout.frameless);
    assert_eq!(state.config.appearance.theme, "midnight");
    assert!(state.config_error.is_none());
    assert_eq!(state.sidebar_width_override, None);
    assert_eq!(state.effective_sidebar_width(), SIDEBAR_COLLAPSED);
    assert!(!state.frameless_revealed);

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
    let (mut state, _, _) = fake_state();
    let path = state.config_store.path().to_path_buf();
    let dir = path.with_extension("themes-test");
    std::fs::create_dir_all(dir.join("themes")).unwrap();
    state.config_store = ConfigStore::new(dir.join("solene.toml"));
    assert_eq!(state.desired_color_scheme(), ColorScheme::System);
    state.config.appearance.mode = AppearanceMode::Light;
    assert_eq!(state.desired_color_scheme(), ColorScheme::Light);
    state.config.appearance.mode = AppearanceMode::Dark;
    assert_eq!(state.desired_color_scheme(), ColorScheme::Dark);
    // A theme that knows only one of them decides.
    for (text, scheme) in [
        ("dark = false\n", ColorScheme::Light),
        ("base = \"dark\"\n", ColorScheme::Dark),
        ("square = true\n", ColorScheme::System),
    ] {
        state.config.appearance.mode = AppearanceMode::System;
        std::fs::write(dir.join("themes/midnight.toml"), text).unwrap();
        state.config.appearance.theme = "midnight".to_string();
        state.refresh_themes_from_disk();
        assert_eq!(state.desired_color_scheme(), scheme, "{text}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_theme_that_is_gone_is_no_mistake() {
    let (mut state, _, _) = fake_state();
    state.config.appearance.theme = "wavestorm".to_string();
    state.refresh_theme();
    assert!(state.theme_error.is_none());
    assert!(!state.tokens(false).dark && state.tokens(true).dark);
    state.config.appearance.theme = "missing".to_string();
    state.refresh_theme();
    assert!(state.theme_error.is_some());
}
