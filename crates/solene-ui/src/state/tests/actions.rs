#![allow(unused_imports)]
use super::*;

#[test]
fn key_chords_and_actions_follow_config_with_fallbacks() {
    let mut state = simple_state();
    assert_eq!(
        chord_of(&ctrl_key(Key::Command('t'))).as_deref(),
        Some("ctrl+t")
    );
    assert_eq!(
        chord_of(&ctrl_key(Key::Text("l".to_string()))).as_deref(),
        Some("ctrl+l")
    );
    assert_eq!(
        chord_of(&key_event(Key::Function(11), Mods::NONE)).as_deref(),
        Some("f11")
    );
    assert_eq!(
        chord_of(&key_event(Key::Text("ab".to_string()), Mods::NONE)),
        None
    );

    assert_eq!(
        action_for_key(&state, &ctrl_key(Key::Command('t'))).as_deref(),
        Some("tab.new")
    );
    assert_eq!(
        action_for_key(&state, &ctrl_key(Key::Text("l".to_string()))).as_deref(),
        Some("address.focus")
    );
    assert_eq!(
        action_for_key(&state, &ctrl_key(Key::Text("s".to_string()))).as_deref(),
        Some("sidebar.toggle")
    );
    assert_eq!(
        action_for_key(&state, &ctrl_key(Key::Text("w".to_string()))).as_deref(),
        Some("tab.close")
    );
    assert_eq!(
        action_for_key(&state, &ctrl_key(Key::Text("r".to_string()))).as_deref(),
        Some("page.reload")
    );
    assert_eq!(
        action_for_key(&state, &key_event(Key::Function(5), Mods::NONE)).as_deref(),
        Some("page.reload")
    );
    assert_eq!(
        action_for_key(&state, &ctrl_key(Key::Tab)).as_deref(),
        Some("tab.next")
    );
    assert_eq!(
        action_for_key(
            &state,
            &key_event(
                Key::Tab,
                Mods {
                    cmd: true,
                    ctrl: true,
                    shift: true,
                    ..Mods::NONE
                }
            )
        )
        .as_deref(),
        Some("tab.prev")
    );
    assert_eq!(
        action_for_key(&state, &key_event(Key::Left, Mods::ALT)).as_deref(),
        Some("page.back")
    );
    assert_eq!(
        action_for_key(&state, &key_event(Key::Right, Mods::ALT)).as_deref(),
        Some("page.forward")
    );
    assert_eq!(
        action_for_key(&state, &key_event(Key::Function(11), Mods::NONE)).as_deref(),
        Some("window.fullscreen")
    );
    assert_eq!(
        action_for_key(&state, &key_event(Key::Escape, Mods::NONE)),
        None
    );
    state.menu = Some(MenuKind::Main);
    assert_eq!(
        action_for_key(&state, &key_event(Key::Escape, Mods::NONE)).as_deref(),
        Some("ui.dismiss")
    );
    state.menu = None;
    state.suggestions_open = true;
    assert_eq!(
        action_for_key(&state, &key_event(Key::Escape, Mods::NONE)).as_deref(),
        Some("ui.dismiss")
    );

    state.config.keys.remove("ctrl+t");
    state
        .config
        .keys
        .insert("alt+t".to_string(), "tab.new".to_string());
    assert_eq!(
        action_for_key(&state, &key_event(Key::Text("t".to_string()), Mods::ALT)).as_deref(),
        Some("tab.new")
    );
    assert_eq!(action_for_key(&state, &ctrl_key(Key::Command('t'))), None);

    assert_eq!(format_chord("ctrl+shift+tab"), "Ctrl+Shift+Tab");
    assert_eq!(format_chord("alt+left"), "Alt+Left");
    assert_eq!(format_chord("ctrl+l"), "Ctrl+L");
    assert_eq!(
        state.shortcut_label("sidebar.toggle").as_deref(),
        Some("Ctrl+S")
    );
}
