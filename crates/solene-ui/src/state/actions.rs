//! Named actions, key chords and keyboard dispatch.

use super::*;

pub(crate) fn chord_of(ev: &KeyEvent) -> Option<String> {
    let mut ctrl = ev.mods.cmd || ev.mods.ctrl;
    let key = match &ev.key {
        Key::Command(c) => {
            ctrl = true;
            c.to_ascii_lowercase().to_string()
        }
        Key::Text(text) => {
            let lower = text.to_ascii_lowercase();
            if lower.chars().count() == 1 {
                lower
            } else {
                return None;
            }
        }
        Key::Enter => "enter".to_string(),
        Key::Escape => "escape".to_string(),
        Key::Tab => "tab".to_string(),
        Key::Backspace => "backspace".to_string(),
        Key::Delete => "delete".to_string(),
        Key::Left => "left".to_string(),
        Key::Right => "right".to_string(),
        Key::Up => "up".to_string(),
        Key::Down => "down".to_string(),
        Key::Home => "home".to_string(),
        Key::End => "end".to_string(),
        Key::PageUp => "pageup".to_string(),
        Key::PageDown => "pagedown".to_string(),
        Key::Function(n) => format!("f{n}"),
        _ => return None,
    };
    let mut parts = Vec::new();
    if ctrl {
        parts.push("ctrl");
    }
    if ev.mods.alt {
        parts.push("alt");
    }
    if ev.mods.shift {
        parts.push("shift");
    }
    parts.push(&key);
    Some(parts.join("+"))
}

pub(crate) fn action_for_key(state: &State, ev: &KeyEvent) -> Option<String> {
    let chord = chord_of(ev)?;
    if chord == "escape"
        && (state.menu.is_some()
            || state.suggestions_open
            || state.extensions.popup_is_open()
            || state.extensions.install_prompt.is_some()
            || state.extensions.permission_prompt.is_some())
    {
        return Some("ui.dismiss".to_string());
    }
    solene_core::keys::action_for(&state.config, &chord)
}

/// Run an action by its stable name. Returns true when the action was known
/// and handled.
pub(crate) fn run_action(
    state: &mut State,
    action: &str,
    ev: Option<&KeyEvent>,
    tx: &mut Tx,
) -> bool {
    // The popup of an extension keeps the keyboard, and every action but this
    // one is about the window behind it.
    if !matches!(action, "ui.dismiss" | "dismiss") {
        state.close_extension_popup();
    }
    if crate::parts::action(state, action, tx) {
        return true;
    }
    match action {
        "page.reload" => {
            state.reload_or_stop();
            true
        }
        "page.hard_reload" => {
            state.reload(true);
            true
        }
        "page.stop" => {
            if state.active_is_loading() {
                state.reload_or_stop();
            }
            true
        }
        "page.back" => {
            state.go_back();
            true
        }
        "page.forward" => {
            state.go_forward();
            true
        }
        "menu.main" | "menu.open" => {
            state.toggle_menu(MenuKind::Main, Some(tx));
            true
        }
        "menu.profile" => {
            state.toggle_menu(MenuKind::Profile, Some(tx));
            true
        }
        "menu.extensions" => {
            state.toggle_menu(MenuKind::Extensions, Some(tx));
            true
        }
        "ui.dismiss" | "dismiss" => {
            if state.extensions.install_prompt.is_some()
                || state.extensions.permission_prompt.is_some()
            {
                state.dismiss_extension_overlay();
            } else if crate::parts::tools::dismiss(state, tx) {
            } else if state.current_prompt().is_some() {
                state.dismiss_current_prompt(tx);
            } else if state.dialogs.current_dialog().is_some() {
                state.dismiss_current_dialog(tx);
            } else if state.extensions.popup_is_open() {
                state.close_extension_popup();
            } else if state.menu.is_some() {
                state.close_menu(Some(tx));
            } else if state.suggestions_open {
                state.close_suggestions();
            }
            true
        }
        "window.fullscreen" => {
            let _ = ev;
            tx.toggle_full_screen();
            true
        }
        "window.quit" => {
            state.send_closing_extension_window_report();
            tx.quit();
            true
        }
        "window.private" => {
            state.open_private_window();
            true
        }
        "settings.open" => {
            state.open_settings_page();
            true
        }
        _ => {
            let _ = ev;
            false
        }
    }
}

pub(crate) fn on_app_key(state: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if state.is_video_window() {
        return crate::parts::page::video::key(state, ev, tx);
    }
    if state.is_popup_window() {
        match action_for_key(state, ev).as_deref() {
            // The page is all there is to close.
            Some("tab.close") => {
                tx.close_window();
                return true;
            }
            Some(action) if !crate::parts::page::popup::knows(action) => return false,
            _ => {}
        }
    }
    if crate::parts::tabs::switch_key(state, ev, tx) {
        return true;
    }
    if state.current_prompt().is_some()
        || state.dialogs.current_dialog().is_some()
        || state.extensions.install_prompt.is_some()
        || state.extensions.permission_prompt.is_some()
    {
        // A modal prompt/dialog owns keyboard focus; do not run global
        // tab/window shortcuts that could prune it behind its own handlers.
        return false;
    }
    if crate::parts::tools::has_keyboard(state) {
        return matches!(ev.key, Key::Escape) && crate::parts::tools::dismiss(state, tx);
    }
    // The palette takes every key itself, and the page behind it none.
    if crate::parts::extras::palette_is_open(state) {
        return false;
    }
    if state.stop_autoscroll() {
        return true;
    }
    if let Key::Escape = ev.key {
        if state.menu.is_some() {
            state.close_menu(Some(tx));
            return true;
        }
        if state.suggestions_open {
            state.close_suggestions();
            return true;
        }
        if state.fullscreen_key(ev, tx) {
            return true;
        }
    }
    if let Some(action) = action_for_key(state, ev) {
        // An open panel keeps the keyboard to itself, so a shortcut closes it
        // first. The shortcut of the panel itself does no more than that.
        let panel = state.popover.clone();
        if panel.is_some() {
            state.close_popover(tx);
        }
        let done = run_action(state, &action, Some(ev), tx);
        if panel.is_some() && state.popover == panel {
            state.close_popover(tx);
        }
        return done;
    }
    state.dispatch_extension_shortcut(ev, tx)
}
