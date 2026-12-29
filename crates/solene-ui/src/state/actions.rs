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
    if crate::parts::action(state, action, tx) {
        return true;
    }
    match action {
        "tab.new" => {
            state.new_tab();
            true
        }
        "tab.close" => {
            state.close_active_tab();
            true
        }
        "tab.next" => {
            state.cycle_tab(1);
            true
        }
        "tab.prev" => {
            state.cycle_tab(-1);
            true
        }
        "tab.pin" => {
            state.toggle_pin_active();
            true
        }
        "address.focus" => {
            state.focus_address(tx);
            true
        }
        "sidebar.toggle" => {
            state.toggle_sidebar();
            true
        }
        "page.reload" => {
            state.reload_or_stop();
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
        "bookmark.toggle" => {
            state.toggle_bookmark_active();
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
        "menu.site" => {
            state.toggle_menu(MenuKind::SiteControls, Some(tx));
            true
        }
        "ui.dismiss" | "dismiss" => {
            if state.extensions.install_prompt.is_some()
                || state.extensions.permission_prompt.is_some()
            {
                state.dismiss_extension_overlay();
            } else if state.find_zoom.context_menu.is_some() {
                state.close_context_menu();
            } else if state.current_prompt().is_some() {
                state.dismiss_current_prompt(tx);
            } else if state.dialogs.current_dialog().is_some() {
                state.dismiss_current_dialog(tx);
            } else if state.extensions.popup_is_open() {
                state.close_extension_popup();
            } else if state.menu.is_some() {
                state.close_menu(Some(tx));
            } else if state.suggestions_open {
                state.suggestions_open = false;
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
        "tab.reopen" => {
            state.reopen_closed_tab();
            true
        }
        "history.open" => {
            state.open_history_page();
            true
        }
        "bookmarks.open" => {
            state.open_bookmarks_page();
            true
        }
        "bookmarks.import" => {
            state.import_bookmarks_dialog();
            true
        }
        "downloads.open" => {
            state.open_downloads_page();
            true
        }
        "find.open" => {
            state.open_find_bar();
            true
        }
        "find.next" => {
            state.find_next();
            true
        }
        "find.prev" => {
            state.find_previous();
            true
        }
        "zoom.in" => {
            state.zoom_in();
            true
        }
        "zoom.out" => {
            state.zoom_out();
            true
        }
        "zoom.reset" => {
            state.zoom_reset();
            true
        }
        "page.open_in_other_browser" => {
            state.open_in_other_browser();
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
        "extensions.manage" => {
            state.open_extensions_page();
            true
        }
        "extensions.install" => {
            state.open_extensions_install();
            true
        }
        "palette.open" => {
            let _ = ev;
            state.palette_open();
            state.apply_pending_focus(tx);
            true
        }
        "window.new" => {
            let _ = ev;
            false
        }
        _ => {
            let _ = ev;
            false
        }
    }
}

pub(crate) fn on_app_key(state: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if state.current_prompt().is_some()
        || state.dialogs.current_dialog().is_some()
        || state.extensions.install_prompt.is_some()
        || state.extensions.permission_prompt.is_some()
    {
        // A modal prompt/dialog owns keyboard focus; do not run global
        // tab/window shortcuts that could prune it behind its own handlers.
        return false;
    }
    if state.find_zoom.context_menu.is_some() {
        // The context menu is modal for global shortcuts; its items handle
        // Enter/Space themselves, while arrows/Tab stay inside the menu.
        match ev.key {
            Key::Escape => {
                state.close_context_menu();
                return true;
            }
            Key::Down => return state.move_context_menu_focus(1),
            Key::Up => return state.move_context_menu_focus(-1),
            Key::Tab => {
                return state.move_context_menu_focus(if ev.mods.shift { -1 } else { 1 });
            }
            _ => return false,
        }
    }
    if state.palette.open {
        if state.focused_key.as_deref() == Some("palette-input") {
            // The palette text input handles typing, arrows, Enter and Escape.
            return false;
        }
        match ev.key {
            Key::Escape => {
                state.palette_close();
                state.apply_pending_focus(tx);
                return true;
            }
            Key::Down => return state.palette_move(1),
            Key::Up => return state.palette_move(-1),
            _ => {}
        }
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
            state.suggestions_open = false;
            return true;
        }
        if state.fullscreen_key(ev, tx) {
            return true;
        }
    }
    if let Some(action) = action_for_key(state, ev) {
        return run_action(state, &action, Some(ev), tx);
    }
    state.dispatch_extension_shortcut(ev, tx)
}
