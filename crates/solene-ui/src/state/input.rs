//! Page, keyboard, pointer, IME, focus and visibility input routing.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct PageImeState {
    pub(crate) enabled: bool,
    pub(crate) caret_rect: Option<(f32, f32, f32, f32)>,
}

#[derive(Debug, Clone)]
pub(crate) struct HeldPageKey {
    pub(crate) view_id: ViewId,
    pub(crate) key: Key,
    pub(crate) physical: Option<PhysicalKeyCode>,
    pub(crate) input: KeyInput,
}

pub(crate) fn window_focus_hook(state: &mut State, focused: bool, _tx: &mut Tx) {
    state.on_window_focus(focused);
}

pub(crate) fn window_visibility_hook(state: &mut State, visible: bool, _tx: &mut Tx) {
    state.on_window_visibility(visible);
}

pub(crate) fn app_ime_hook(state: &mut State, ime: &Ime, tx: &mut Tx) -> bool {
    state.on_app_ime(ime, tx)
}

pub(crate) fn is_popup_activation_button(button: MouseButton) -> bool {
    matches!(button, MouseButton::Primary | MouseButton::Middle)
}

pub(crate) fn is_popup_activation_key(ev: &KeyEvent, repeat: bool, ime_enabled: bool) -> bool {
    if repeat || ev.mods.ctrl || ev.mods.alt || ev.mods.cmd || ev.mods.logo {
        return false;
    }
    match &ev.key {
        Key::Enter => true,
        Key::Text(text) if text == " " && !ime_enabled => true,
        _ => false,
    }
}

impl State {
    #[cfg(test)]
    pub(crate) fn page_focused(&self) -> bool {
        self.page_focused
    }

    pub(crate) fn page_ime_cursor(&self) -> Option<[f32; 4]> {
        if !self.page_focused || !self.window_visible || !self.window_focused {
            return None;
        }
        let view_id = self.active_page_view()?;
        let ime = self.view_ime.get(&view_id)?;
        if !ime.enabled {
            return None;
        }
        Some(
            ime.caret_rect
                .map(|(x, y, w, h)| [x, y, w.max(1.0), h.max(1.0)])
                .unwrap_or([0.0, 0.0, 1.0, 18.0]),
        )
    }

    pub(crate) fn active_page_view(&self) -> Option<ViewId> {
        self.page_view(self.browser.active_tab_id()?)
    }

    /// The view of a tab, when it can take input.
    fn page_view(&self, tab: TabId) -> Option<ViewId> {
        self.web_view(tab).filter(|_| self.window_visible)
    }

    /// The web page that a tab shows. Not one that waits behind an error or one
    /// of Solene's own pages.
    fn web_view(&self, tab: TabId) -> Option<ViewId> {
        let tab = self.browser.tab(tab)?;
        let shows = matches!(
            tab.navigation.load,
            LoadState::Loading { .. } | LoadState::Loaded
        );
        tab.shown_view().filter(|_| shows)
    }

    pub(crate) fn is_window_visible(&self) -> bool {
        self.window_visible
    }

    pub(crate) fn page_can_receive_clipboard_action(&self, view_id: ViewId) -> bool {
        self.window_visible
            && self.window_focused
            && self.page_focused
            && self.active_page_view() == Some(view_id)
    }

    pub(crate) fn set_page_focused(&mut self, focused: bool) -> bool {
        if self.page_focused == focused {
            return false;
        }
        self.page_focused = focused;
        if !focused {
            self.user_action_at.clear();
            self.release_page_input();
        }
        self.sync_view_state();
        true
    }

    pub(crate) fn release_page_input(&mut self) {
        let held = std::mem::take(&mut self.held_page_keys);
        for key in held {
            let request_id = self.next_request();
            self.send_untracked(EngineCommand::KeyInput {
                request_id,
                view_id: key.view_id,
                event: KeyInput {
                    event_type: KeyEventType::Up,
                    repeat: false,
                    should_insert_text: false,
                    ..key.input
                },
            });
        }
        if self.page_buttons.bits() != 0 {
            self.page_pointer_canceled = true;
            if let Some(view_id) = self.page_pointer_view.or_else(|| self.active_page_view()) {
                let request_id = self.next_request();
                let (x, y) = self.page_pointer;
                self.send_untracked(EngineCommand::MouseInput {
                    request_id,
                    view_id,
                    event: MouseInput {
                        event_type: MouseEventType::Cancel,
                        x,
                        y,
                        button: MouseButton::None,
                        buttons: MouseButtons::default(),
                        modifiers: Default::default(),
                        click_count: 0,
                        wheel_delta_x: 0.0,
                        wheel_delta_y: 0.0,
                        wheel_precision: solene_engine::WheelPrecision::Discrete,
                        scroll_phase: ScrollGesturePhase::None,
                        pointer_type: solene_engine::PointerType::Mouse,
                    },
                });
            }
            self.page_buttons = MouseButtons::default();
        }
        self.page_pointer_view = None;
        self.wheel_gesture_active = false;
        self.hold_page_size(false);
        self.stop_autoscroll();
    }

    pub(crate) fn on_window_focus(&mut self, focused: bool) {
        if self.window_focused == focused {
            return;
        }
        self.window_focused = focused;
        if focused && let Some(hub) = &self.hub {
            hub.came_to_front(self.window_id);
        }
        if !focused {
            self.user_action_at.clear();
            self.release_page_input();
            self.page_buttons = MouseButtons::default();
            self.held_page_keys.clear();
        }
        self.sync_view_state();
    }

    pub(crate) fn on_window_visibility(&mut self, visible: bool) {
        if self.window_visible == visible {
            return;
        }
        if !visible {
            self.user_action_at.clear();
            self.release_page_input();
            self.page_buttons = MouseButtons::default();
            self.held_page_keys.clear();
            self.wheel_gesture_active = false;
        }
        self.window_visible = visible;
        self.sync_view_state();
    }

    pub(crate) fn on_page_focus_change(&mut self, focused: bool) -> bool {
        self.set_page_focused(focused)
    }

    pub(crate) fn on_pointer_move(&mut self, event: PointerEvent, tx: &mut Tx) {
        self.frameless_pointer(event, tx);
    }

    /// The page under the pointer, which in a split needn't be the active one.
    pub(crate) fn point_at_page(&mut self, tab: TabId) {
        self.parts.page.pointed = Some(tab);
    }

    pub(crate) fn pointed_view(&self) -> Option<ViewId> {
        self.page_view(self.pointed_tab()?)
    }

    fn pointed_tab(&self) -> Option<TabId> {
        let pointed = self.parts.page.pointed;
        pointed
            .filter(|tab| self.split_half(*tab).is_some())
            .or_else(|| self.browser.active_tab_id())
    }

    /// A button is down on a page, as while selecting text.
    pub(crate) fn page_pressed(&self) -> bool {
        self.page_buttons.bits() != 0
    }

    pub(crate) fn page_pointer(&self) -> (f32, f32) {
        self.page_pointer
    }

    pub(crate) fn window_has_focus(&self) -> bool {
        self.window_focused && self.window_visible
    }

    /// Give one page of a split the keyboard.
    pub(crate) fn focus_page(&mut self, tab: TabId) {
        self.point_at_page(tab);
        if self.browser.active_tab_id() != Some(tab) {
            self.select_tab(tab);
        }
    }

    pub(crate) fn send_mouse_to_page(&mut self, event: MouseInput) {
        let Some(view_id) = self.pointed_view() else {
            return;
        };
        self.send_mouse_to_view(view_id, event);
    }

    pub(crate) fn send_mouse_to_view(&mut self, view_id: ViewId, event: MouseInput) {
        if matches!(event.event_type, MouseEventType::Up | MouseEventType::Wheel) {
            self.parts.page.touched(view_id);
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::MouseInput {
            request_id,
            view_id,
            event,
        });
    }

    pub(crate) fn update_page_button(&mut self, button: MouseButton, down: bool) {
        if down && self.focus_waits.take().is_some() {
            // The user works in the page that is still there.
            self.sync_view_state();
        }
        match button {
            MouseButton::Primary => self.page_buttons.primary = down,
            MouseButton::Middle => self.page_buttons.middle = down,
            MouseButton::Secondary => self.page_buttons.secondary = down,
            MouseButton::Backward => self.page_buttons.backward = down,
            MouseButton::Forward => self.page_buttons.forward = down,
            MouseButton::None => {}
        }
        if self.page_buttons.bits() == 0 {
            self.page_pointer_view = None;
        }
    }

    pub(crate) fn page_mouse_event(
        event_type: MouseEventType,
        x: f32,
        y: f32,
        button: MouseButton,
        buttons: MouseButtons,
        modifiers: solene_engine::KeyModifiers,
        pointer_type: solene_engine::PointerType,
    ) -> MouseInput {
        MouseInput {
            event_type,
            x,
            y,
            button,
            buttons,
            modifiers,
            click_count: 0,
            wheel_delta_x: 0.0,
            wheel_delta_y: 0.0,
            wheel_precision: solene_engine::WheelPrecision::Discrete,
            scroll_phase: ScrollGesturePhase::None,
            pointer_type,
        }
    }

    pub(crate) fn on_page_pointer_move(&mut self, ev: PointerEvent, tx: &mut Tx) {
        self.page_pointer = (ev.x, ev.y);
        if self.autoscroll_moved((ev.x, ev.y)) {
            return;
        }
        if self.page_buttons.bits() != 0 {
            // A held button sends Move through on_drag; avoid duplicate moves.
            return;
        }
        let event = Self::page_mouse_event(
            MouseEventType::Move,
            ev.x,
            ev.y,
            MouseButton::None,
            self.page_buttons,
            input_map::key_modifiers(tx.mods()),
            input_map::pointer_type(ev.pointer_kind()),
        );
        self.send_mouse_to_page(event);
    }

    pub(crate) fn on_page_hover_change(&mut self, inside: bool, tx: &mut Tx) {
        if inside {
            return;
        }
        if self.pointed_view().is_none() {
            return;
        }
        let (x, y) = self.page_pointer;
        let event = Self::page_mouse_event(
            MouseEventType::Leave,
            x,
            y,
            MouseButton::None,
            self.page_buttons,
            input_map::key_modifiers(tx.mods()),
            solene_engine::PointerType::Mouse,
        );
        self.send_mouse_to_page(event);
    }

    pub(crate) fn on_page_pointer_drag(&mut self, drag: &mut Drag, tx: &mut Tx) {
        let button = input_map::mouse_button(tx.button());
        if button == MouseButton::None {
            return;
        }
        let pointer_type = input_map::pointer_type(drag.pointer_kind());
        let (x, y) = (drag.x, drag.y);
        self.page_pointer = (x, y);
        match drag.phase {
            Phase::Down => {
                if self.stop_autoscroll() {
                    // The click that ends it does nothing else.
                    self.page_pointer_canceled = true;
                    return;
                }
                match button {
                    MouseButton::Backward | MouseButton::Forward => {
                        // Up belongs to a press the page never saw.
                        self.page_pointer_canceled = true;
                        if button == MouseButton::Backward {
                            self.go_back();
                        } else {
                            self.go_forward();
                        }
                        return;
                    }
                    _ => {}
                }
                let view_id = self.active_page_view();
                if button == MouseButton::Middle
                    && view_id.is_some_and(|view| self.start_autoscroll(view, (x, y)))
                {
                    self.page_pointer_canceled = true;
                    return;
                }
                if view_id.is_some() && is_popup_activation_button(button) {
                    self.mark_user_action();
                }
                self.page_pointer_canceled = false;
                self.page_pointer_view = view_id;
                self.update_page_button(button, true);
                let modifiers = input_map::key_modifiers(drag.press_mods());
                let mut event = Self::page_mouse_event(
                    MouseEventType::Down,
                    x,
                    y,
                    button,
                    self.page_buttons,
                    modifiers,
                    pointer_type,
                );
                event.click_count = drag.clicks as i32;
                if let Some(view_id) = view_id {
                    self.send_mouse_to_view(view_id, event);
                }
            }
            Phase::Move => {
                if self.autoscroll_moved((x, y)) || self.page_pointer_canceled {
                    return;
                }
                let event = Self::page_mouse_event(
                    MouseEventType::Move,
                    x,
                    y,
                    MouseButton::None,
                    self.page_buttons,
                    input_map::key_modifiers(tx.mods()),
                    pointer_type,
                );
                if let Some(view_id) = self.page_pointer_view {
                    self.send_mouse_to_view(view_id, event);
                } else {
                    self.send_mouse_to_page(event);
                }
            }
            Phase::Up => {
                self.autoscroll_released();
                if self.page_pointer_canceled {
                    // The gesture was already canceled when the tab, window
                    // focus or visibility changed; do not deliver a stray Up
                    // or Move to whichever tab is active now.
                    self.page_pointer_canceled = false;
                    self.page_buttons = MouseButtons::default();
                    self.page_pointer_view = None;
                    return;
                }
                let modifiers = input_map::key_modifiers(tx.mods());
                let press_view = self.page_pointer_view;
                if drag.cancelled() || drag.escaped() {
                    self.page_buttons = MouseButtons::default();
                    self.page_pointer_view = None;
                    let event = Self::page_mouse_event(
                        MouseEventType::Cancel,
                        x,
                        y,
                        MouseButton::None,
                        MouseButtons::default(),
                        modifiers,
                        pointer_type,
                    );
                    if let Some(view_id) = press_view {
                        self.send_mouse_to_view(view_id, event);
                    } else {
                        self.send_mouse_to_page(event);
                    }
                } else {
                    self.update_page_button(button, false);
                    let mut event = Self::page_mouse_event(
                        MouseEventType::Up,
                        x,
                        y,
                        button,
                        self.page_buttons,
                        modifiers,
                        pointer_type,
                    );
                    event.click_count = drag.clicks as i32;
                    if let Some(view_id) = press_view {
                        self.send_mouse_to_view(view_id, event);
                    } else {
                        self.send_mouse_to_page(event);
                    }
                }
            }
        }
    }

    pub(crate) fn on_page_wheel(&mut self, ev: WheelEvent, _tx: &mut Tx) -> bool {
        self.stop_autoscroll();
        self.page_pointer = (ev.x, ev.y);
        if let Some(tab_id) = self.browser.active_tab_id() {
            self.user_action_at.remove(&tab_id);
        }
        let shown = self.pointed_tab().and_then(|tab| self.web_view(tab));
        if shown.is_none() {
            // Solene's own pages scroll by themselves.
            return false;
        }
        if self.pointed_view().is_some() {
            let event =
                input_map::wheel_input(&ev, self.page_buttons, &mut self.wheel_gesture_active);
            self.send_mouse_to_page(event);
        }
        true
    }

    pub(crate) fn on_page_key_down(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if crate::parts::tabs::switch_key(self, ev, tx)
            || self.stop_autoscroll()
            || crate::parts::passwords::key(self, ev, tx)
            || self.fullscreen_key(ev, tx)
        {
            return true;
        }
        if let Some(action) = action_for_key(self, ev) {
            let _ = run_action(self, &action, Some(ev), tx);
            return true;
        }
        if self.dispatch_extension_shortcut(ev, tx) {
            return true;
        }
        let Some(view_id) = self.active_page_view() else {
            // On New Tab, error, crash or closed-view pages the page shell has
            // no engine view. Let Rune's focus navigation and default button
            // handling see keys such as Tab.
            return false;
        };
        if let Some(command) = input_map::clipboard_command(ev) {
            match command {
                'c' => self.request_page_copy(),
                'x' => self.request_page_cut(),
                'v' => self.request_page_paste(tx),
                _ => {}
            }
            return true;
        }
        if matches!(ev.key, Key::Dead(_)) {
            // Dead-key composition arrives through App::on_ime.
            return true;
        }
        let repeat = tx.key_repeat();
        let ime_enabled = self.view_ime.get(&view_id).is_some_and(|ime| ime.enabled);
        if is_popup_activation_key(ev, repeat, ime_enabled) {
            self.mark_user_action();
        }
        let alt_graph = tx.key_modifier_state().alt_graph();
        let Some(input) = input_map::key_input(ev, true, repeat, tx.key_base(), alt_graph) else {
            return true;
        };
        if !repeat {
            self.held_page_keys.push(HeldPageKey {
                view_id,
                key: ev.key.clone(),
                physical: tx.physical_key(),
                input: input.clone(),
            });
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::KeyInput {
            request_id,
            view_id,
            event: input,
        });
        true
    }

    pub(crate) fn on_page_key_up(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let alt_graph = tx.key_modifier_state().alt_graph();
        let physical = tx.physical_key();
        let Some(up) = input_map::key_input(ev, false, false, tx.key_base(), alt_graph) else {
            return false;
        };
        let Some(pos) = self.held_page_keys.iter().rposition(|held| {
            held.key == ev.key
                || (physical.is_some() && held.physical == physical)
                || (held.input.key_code != 0
                    && held.input.key_code == up.key_code
                    && (held.input.code_point == up.code_point
                        || held.input.code_point == 0
                        || up.code_point == 0))
        }) else {
            return false;
        };
        let held = self.held_page_keys.remove(pos);
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::KeyInput {
            request_id,
            view_id: held.view_id,
            event: KeyInput {
                event_type: KeyEventType::Up,
                modifiers: up.modifiers,
                repeat: false,
                should_insert_text: false,
                ..held.input
            },
        });
        true
    }

    pub(crate) fn aux_view_accepts_input(&self, view_id: ViewId) -> bool {
        self.window_visible && self.extensions.aux_view_render_visible(view_id)
    }

    pub(crate) fn aux_cursor(&self, view_id: ViewId) -> Cursor {
        self.view_cursors.get(&view_id).cloned().unwrap_or_default()
    }

    pub(crate) fn aux_ime_cursor_for(&self, view_id: ViewId) -> Option<[f32; 4]> {
        if !self.window_visible || !self.window_focused {
            return None;
        }
        let focused = self
            .focused_key
            .as_deref()
            .and_then(|key| self.extensions.aux_surface_view_for_key(key))
            == Some(view_id)
            || self.extensions.focused_aux_view == Some(view_id);
        if !focused {
            return None;
        }
        let ime = self.view_ime.get(&view_id)?;
        if !ime.enabled {
            return None;
        }
        Some(
            ime.caret_rect
                .map(|(x, y, w, h)| [x, y, w.max(1.0), h.max(1.0)])
                .unwrap_or([0.0, 0.0, 1.0, 18.0]),
        )
    }

    pub(crate) fn on_aux_focus_change(&mut self, view_id: ViewId, focused: bool) {
        let key = self.extensions.aux_surface_key_for_view(view_id);
        if focused {
            if let Some(key) = key {
                self.focused_key = Some(key.to_string());
                if self.pending_focus.as_deref() == Some(key) {
                    self.pending_focus = None;
                }
            }
            self.set_page_focused(false);
            self.sync_extension_aux_focus();
        } else if let Some(key) = key
            && self.focused_key.as_deref() == Some(key)
        {
            self.focused_key = None;
            self.sync_extension_aux_focus();
        }
    }

    fn aux_buttons_mut(&mut self, view_id: ViewId) -> &mut ExtensionAuxInput {
        self.extensions.aux_input.entry(view_id).or_default()
    }

    pub(crate) fn on_aux_pointer_move(&mut self, view_id: ViewId, ev: PointerEvent, tx: &mut Tx) {
        if !self.aux_view_accepts_input(view_id) {
            return;
        }
        let buttons = self.aux_buttons_mut(view_id).buttons;
        let input = self.aux_buttons_mut(view_id);
        input.pointer = (ev.x, ev.y);
        if input.buttons.bits() != 0 {
            return;
        }
        let event = Self::page_mouse_event(
            MouseEventType::Move,
            ev.x,
            ev.y,
            MouseButton::None,
            buttons,
            input_map::key_modifiers(tx.mods()),
            input_map::pointer_type(ev.pointer_kind()),
        );
        self.send_mouse_to_view(view_id, event);
    }

    pub(crate) fn on_aux_hover_change(&mut self, view_id: ViewId, inside: bool, tx: &mut Tx) {
        if inside || !self.aux_view_accepts_input(view_id) {
            return;
        }
        let (pointer, buttons) = {
            let input = self.aux_buttons_mut(view_id);
            (input.pointer, input.buttons)
        };
        let event = Self::page_mouse_event(
            MouseEventType::Leave,
            pointer.0,
            pointer.1,
            MouseButton::None,
            buttons,
            input_map::key_modifiers(tx.mods()),
            solene_engine::PointerType::Mouse,
        );
        self.send_mouse_to_view(view_id, event);
    }

    pub(crate) fn on_aux_pointer_drag(&mut self, view_id: ViewId, drag: &mut Drag, tx: &mut Tx) {
        if !self.aux_view_accepts_input(view_id) {
            return;
        }
        let button = input_map::mouse_button(tx.button());
        if button == MouseButton::None {
            return;
        }
        let pointer_type = input_map::pointer_type(drag.pointer_kind());
        let (x, y) = (drag.x, drag.y);
        match drag.phase {
            Phase::Down => {
                self.on_aux_focus_change(view_id, true);
                self.extensions
                    .aux_input
                    .entry(view_id)
                    .or_default()
                    .pointer_canceled = false;
                let input = self.extensions.aux_input.entry(view_id).or_default();
                input.pointer = (x, y);
                input.press_view = Some(view_id);
                match button {
                    MouseButton::Primary => input.buttons.primary = true,
                    MouseButton::Middle => input.buttons.middle = true,
                    MouseButton::Secondary => input.buttons.secondary = true,
                    MouseButton::Backward => input.buttons.backward = true,
                    MouseButton::Forward => input.buttons.forward = true,
                    MouseButton::None => {}
                }
                let buttons = input.buttons;
                let modifiers = input_map::key_modifiers(drag.press_mods());
                let mut event = Self::page_mouse_event(
                    MouseEventType::Down,
                    x,
                    y,
                    button,
                    buttons,
                    modifiers,
                    pointer_type,
                );
                event.click_count = drag.clicks as i32;
                self.send_mouse_to_view(view_id, event);
            }
            Phase::Move => {
                let (canceled, buttons, press_view) = {
                    let input = self.aux_buttons_mut(view_id);
                    input.pointer = (x, y);
                    (input.pointer_canceled, input.buttons, input.press_view)
                };
                if canceled {
                    return;
                }
                let event = Self::page_mouse_event(
                    MouseEventType::Move,
                    x,
                    y,
                    MouseButton::None,
                    buttons,
                    input_map::key_modifiers(tx.mods()),
                    pointer_type,
                );
                self.send_mouse_to_view(press_view.unwrap_or(view_id), event);
            }
            Phase::Up => {
                let (canceled, mut buttons, press_view) = {
                    let input = self.aux_buttons_mut(view_id);
                    input.pointer = (x, y);
                    (input.pointer_canceled, input.buttons, input.press_view)
                };
                let target = press_view.unwrap_or(view_id);
                if canceled || drag.cancelled() || drag.escaped() {
                    let input = self.aux_buttons_mut(view_id);
                    input.pointer_canceled = false;
                    input.buttons = MouseButtons::default();
                    input.press_view = None;
                    let event = Self::page_mouse_event(
                        MouseEventType::Cancel,
                        x,
                        y,
                        MouseButton::None,
                        MouseButtons::default(),
                        input_map::key_modifiers(tx.mods()),
                        pointer_type,
                    );
                    self.send_mouse_to_view(target, event);
                } else {
                    match button {
                        MouseButton::Primary => buttons.primary = false,
                        MouseButton::Middle => buttons.middle = false,
                        MouseButton::Secondary => buttons.secondary = false,
                        MouseButton::Backward => buttons.backward = false,
                        MouseButton::Forward => buttons.forward = false,
                        MouseButton::None => {}
                    }
                    let input = self.aux_buttons_mut(view_id);
                    input.buttons = buttons;
                    if buttons.bits() == 0 {
                        input.press_view = None;
                    }
                    let mut event = Self::page_mouse_event(
                        MouseEventType::Up,
                        x,
                        y,
                        button,
                        buttons,
                        input_map::key_modifiers(tx.mods()),
                        pointer_type,
                    );
                    event.click_count = drag.clicks as i32;
                    self.send_mouse_to_view(target, event);
                }
            }
        }
    }

    pub(crate) fn on_aux_wheel(&mut self, view_id: ViewId, ev: WheelEvent, _tx: &mut Tx) -> bool {
        if !self.aux_view_accepts_input(view_id) {
            return true;
        }
        let (buttons, event) = {
            let input = self.extensions.aux_input.entry(view_id).or_default();
            input.pointer = (ev.x, ev.y);
            let event = input_map::wheel_input(&ev, input.buttons, &mut input.wheel_gesture_active);
            (input.buttons, event)
        };
        let _ = buttons;
        self.send_mouse_to_view(view_id, event);
        true
    }

    pub(crate) fn on_aux_key_down(&mut self, view_id: ViewId, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if !self.aux_view_accepts_input(view_id) {
            return false;
        }
        if let Some(action) = action_for_key(self, ev) {
            let _ = run_action(self, &action, Some(ev), tx);
            return true;
        }
        if self.dispatch_extension_shortcut(ev, tx) {
            return true;
        }
        if let Some(command) = input_map::clipboard_command(ev) {
            match command {
                'c' => self.request_view_copy(view_id),
                'x' => self.request_view_cut(view_id),
                'v' => self.request_view_paste(view_id, tx),
                _ => {}
            }
            return true;
        }
        if matches!(ev.key, Key::Dead(_)) {
            return true;
        }
        let repeat = tx.key_repeat();
        let alt_graph = tx.key_modifier_state().alt_graph();
        let Some(input) = input_map::key_input(ev, true, repeat, tx.key_base(), alt_graph) else {
            return true;
        };
        if !repeat {
            self.held_page_keys.push(HeldPageKey {
                view_id,
                key: ev.key.clone(),
                physical: tx.physical_key(),
                input: input.clone(),
            });
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::KeyInput {
            request_id,
            view_id,
            event: input,
        });
        true
    }

    pub(crate) fn on_aux_key_up(&mut self, view_id: ViewId, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let alt_graph = tx.key_modifier_state().alt_graph();
        let physical = tx.physical_key();
        let Some(up) = input_map::key_input(ev, false, false, tx.key_base(), alt_graph) else {
            return false;
        };
        let Some(pos) = self.held_page_keys.iter().rposition(|held| {
            held.view_id == view_id
                && (held.key == ev.key
                    || (physical.is_some() && held.physical == physical)
                    || (held.input.key_code != 0
                        && held.input.key_code == up.key_code
                        && (held.input.code_point == up.code_point
                            || held.input.code_point == 0
                            || up.code_point == 0)))
        }) else {
            return false;
        };
        let held = self.held_page_keys.remove(pos);
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::KeyInput {
            request_id,
            view_id,
            event: KeyInput {
                event_type: KeyEventType::Up,
                modifiers: up.modifiers,
                repeat: false,
                should_insert_text: false,
                ..held.input
            },
        });
        true
    }

    pub(crate) fn request_view_copy(&mut self, view_id: ViewId) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::CopySelection {
            request_id,
            view_id,
        });
    }

    pub(crate) fn request_view_cut(&mut self, view_id: ViewId) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::CutSelection {
            request_id,
            view_id,
        });
    }

    pub(crate) fn request_view_paste(&mut self, view_id: ViewId, tx: &mut Tx) {
        tx.read_clipboard(crate::shell::on_clipboard(
            move |s: &mut State, content: &rune::ClipboardContent, _tx: &mut Tx| {
                if !s.aux_view_accepts_input(view_id) {
                    return;
                }
                let text = content.text().to_string();
                let set_request = s.next_request();
                s.send_untracked(EngineCommand::SetClipboardText {
                    request_id: set_request,
                    text,
                });
                let paste_request = s.next_request();
                s.send_untracked(EngineCommand::PasteFromClipboard {
                    request_id: paste_request,
                    view_id,
                });
            },
        ));
    }

    pub(crate) fn on_app_ime(&mut self, ime: &Ime, _tx: &mut Tx) -> bool {
        let target = if self.page_focused {
            self.active_page_view()
        } else {
            self.focused_key
                .as_deref()
                .and_then(|key| self.extensions.aux_surface_view_for_key(key))
                .filter(|view_id| self.aux_view_accepts_input(*view_id))
        };
        let Some(view_id) = target else {
            return false;
        };
        let event = match ime {
            // Ladybird treats an empty marked string as the end of the
            // composition (clearing the preedit), matching Rune's empty
            // Preedit. Commit replaces the marked text and ends composition.
            Ime::Preedit(text, _, _) => TextInputEvent::SetMarked(text.clone()),
            Ime::Commit(text) => TextInputEvent::Commit {
                text: text.clone(),
                replacement_start: 0,
                replacement_length: 0,
            },
            Ime::Select(_) | Ime::Enabled | Ime::Disabled => return true,
        };
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::TextInput {
            request_id,
            view_id,
            event,
        });
        true
    }
}
