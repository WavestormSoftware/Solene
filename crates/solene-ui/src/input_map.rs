//! Translation of Rune input events into Solene engine input structures.
//!
//! The engine speaks Ladybird's `Web::UIEvents::KeyCode` numeric values and
//! logical-pixel mouse coordinates. Keeping the tables here makes the mapping
//! testable without a Rune runtime or a real engine.

use rune::{Cursor, GesturePhase, Key, KeyEvent, Mods, PointerButton, PointerKind, WheelEvent};
use solene_engine::{
    CursorShape, KeyEventType, KeyInput, KeyModifiers, MouseButton, MouseButtons, MouseEventType,
    MouseInput, PointerType, ScrollGesturePhase, WheelPrecision,
};

/// Map Rune modifiers to the engine's modifier flags.
pub(crate) fn key_modifiers(mods: Mods) -> KeyModifiers {
    KeyModifiers {
        alt: mods.alt,
        ctrl: mods.ctrl || mods.cmd,
        shift: mods.shift,
        super_key: mods.logo,
        keypad: false,
    }
}

/// Ladybird `Web::UIEvents::KeyCode` numeric value for a character printed by a
/// key. Matches `UIEvents::code_point_to_key_code` plus the shifted symbols.
pub(crate) fn key_code_for_char(c: char) -> u32 {
    match c {
        'a'..='z' => 0x41 + (c as u32 - 'a' as u32),
        'A'..='Z' => c as u32,
        '0'..='9' => c as u32,
        ' ' => 0x20,
        '\t' => 0x09,
        '\n' | '\r' => 0x0D,
        '\u{8}' => 0x08,
        '\u{1b}' => 0x1B,
        ')' => 0x60,
        '!' => 0x61,
        '@' => 0x62,
        '#' => 0x63,
        '$' => 0x64,
        '%' => 0x65,
        '^' => 0x66,
        '&' => 0x67,
        '*' => 0x68,
        '(' => 0x69,
        '+' => 0x6A,
        '-' => 0x6B,
        '/' => 0x6C,
        ',' => 0x6D,
        '.' => 0x6E,
        ':' => 0x6F,
        '"' => 0x7C,
        '\'' => 0x7D,
        ';' => 0x7F,
        '<' => 0x80,
        '=' => 0x81,
        '>' => 0x82,
        '?' => 0x83,
        '[' => 0x84,
        ']' => 0x85,
        '\\' => 0x86,
        '_' => 0x87,
        '{' => 0x88,
        '}' => 0x89,
        '|' => 0x8A,
        '~' => 0x8B,
        '`' => 0x8C,
        _ => 0,
    }
}

fn function_key_code(n: u8) -> u32 {
    match n {
        1..=12 => 0x70 + u32::from(n - 1),
        13 => 0xB6,
        14 => 0xB7,
        15 => 0xB8,
        16 => 0xB9,
        17 => 0xBA,
        18 => 0xBB,
        19 => 0xBC,
        _ => 0,
    }
}

/// Map a Rune key event to the engine's key input.
///
/// `key_base` is `Tx::key_base()` (the unmodified character on the current
/// layout), used for `unmodified_key`/`physical_key` when available.
/// `alt_graph` is `Tx::key_modifier_state().alt_graph()`.
pub(crate) fn key_input(
    ev: &KeyEvent,
    key_down: bool,
    repeat: bool,
    key_base: Option<char>,
    alt_graph: bool,
) -> Option<KeyInput> {
    let modifiers = key_modifiers(ev.mods);
    let (key_code, code_point, should_insert) = match &ev.key {
        Key::Text(text) => {
            let c = text.chars().next()?;
            let cp = c as u32;
            let primary = ev.mods.ctrl || ev.mods.cmd;
            // Ctrl+Alt is AltGr on Linux/Windows: text typed with both inserts.
            let command_chord = if ev.mods.logo {
                true
            } else if cfg!(target_os = "macos") {
                primary
            } else if alt_graph {
                false
            } else {
                primary ^ ev.mods.alt
            };
            let printable = !c.is_control() && !(0x7f..=0x9f).contains(&cp);
            let insert = key_down && printable && !command_chord;
            (key_code_for_char(c), cp, insert)
        }
        Key::Command(c) => (key_code_for_char(*c), 0, false),
        Key::Enter => (0x0D, u32::from(b'\n'), false),
        Key::Backspace => (0x08, 0, false),
        Key::Tab => (0x09, u32::from(b'\t'), false),
        Key::Escape => (0x1B, 0, false),
        Key::Delete => (0x2E, 0, false),
        Key::Left => (0x25, 0, false),
        Key::Up => (0x26, 0, false),
        Key::Right => (0x27, 0, false),
        Key::Down => (0x28, 0, false),
        Key::Home => (0x24, 0, false),
        Key::End => (0x23, 0, false),
        Key::PageUp => (0x21, 0, false),
        Key::PageDown => (0x22, 0, false),
        Key::Insert => (0x7E, 0, false),
        Key::PrintScreen => (0x2A, 0, false),
        Key::CapsLock => (0x14, 0, false),
        Key::NumLock => (0x90, 0, false),
        Key::ScrollLock => (0x91, 0, false),
        Key::Pause => (0x13, 0, false),
        Key::ContextMenu => (0xAB, 0, false),
        Key::Function(n) => (function_key_code(*n), 0, false),
        Key::BrowserBack => (0x97, 0, false),
        Key::BrowserForward => (0x98, 0, false),
        // Dead keys are delivered to the input method (App::on_ime), not as
        // page key events; other keys Rune only sends when an app opts in.
        _ => return None,
    };

    let unmodified_key = key_base.map(key_code_for_char).unwrap_or(0);
    let physical_key = if unmodified_key != 0 {
        unmodified_key
    } else {
        key_code
    };

    Some(KeyInput {
        event_type: if key_down {
            KeyEventType::Down
        } else {
            KeyEventType::Up
        },
        modifiers,
        key_code,
        physical_key,
        unmodified_key,
        code_point,
        repeat: key_down && repeat,
        should_insert_text: key_down && should_insert,
    })
}

/// The clipboard shortcut (Ctrl/Cmd + C, X or V) a key event asks for, if any.
pub(crate) fn clipboard_command(ev: &KeyEvent) -> Option<char> {
    let primary = ev.mods.ctrl || ev.mods.cmd;
    if !primary || ev.mods.alt || ev.mods.shift {
        return None;
    }
    let c = match &ev.key {
        Key::Command(c) => c.to_ascii_lowercase(),
        Key::Text(text) => {
            let mut chars = text.chars();
            let c = chars.next()?.to_ascii_lowercase();
            if chars.next().is_some() {
                return None;
            }
            c
        }
        _ => return None,
    };
    matches!(c, 'c' | 'x' | 'v').then_some(c)
}

/// Map a Rune pointer button to an engine mouse button.
pub(crate) fn mouse_button(button: PointerButton) -> MouseButton {
    match button {
        PointerButton::Primary => MouseButton::Primary,
        PointerButton::Middle => MouseButton::Middle,
        PointerButton::Secondary => MouseButton::Secondary,
        PointerButton::Back => MouseButton::Backward,
        PointerButton::Forward => MouseButton::Forward,
        _ => MouseButton::None,
    }
}

/// Map a Rune pointer kind to an engine pointer type.
pub(crate) fn pointer_type(kind: PointerKind) -> PointerType {
    match kind {
        PointerKind::Touch => PointerType::Touch,
        PointerKind::Pen => PointerType::Pen,
        _ => PointerType::Mouse,
    }
}

/// Build the wheel `MouseInput` event, updating whether a phased gesture is active.
///
/// Rune's positive `dx`/`dy` move content right/down (wheel up/left); Ladybird's
/// `wheel_delta_*` is the DOM scroll delta (positive scrolls down/right), so the
/// sign is flipped.
pub(crate) fn wheel_input(
    ev: &WheelEvent,
    buttons: MouseButtons,
    gesture_active: &mut bool,
) -> MouseInput {
    let phase = if ev.phase == GesturePhase::Ended {
        *gesture_active = false;
        ScrollGesturePhase::Ended
    } else if ev.phase == GesturePhase::Began {
        *gesture_active = true;
        if ev.momentum {
            ScrollGesturePhase::Momentum
        } else {
            ScrollGesturePhase::Ongoing
        }
    } else if ev.momentum {
        ScrollGesturePhase::Momentum
    } else if *gesture_active {
        ScrollGesturePhase::Ongoing
    } else {
        ScrollGesturePhase::None
    };
    let precision = if ev.precise && !ev.notch {
        WheelPrecision::Precise
    } else {
        WheelPrecision::Discrete
    };
    MouseInput {
        event_type: MouseEventType::Wheel,
        x: ev.x,
        y: ev.y,
        button: MouseButton::None,
        buttons,
        modifiers: key_modifiers(ev.mods),
        click_count: 0,
        wheel_delta_x: -ev.dx,
        wheel_delta_y: -ev.dy,
        wheel_precision: precision,
        scroll_phase: phase,
        pointer_type: if ev.touch {
            PointerType::Touch
        } else {
            PointerType::Mouse
        },
    }
}

/// Map an engine cursor shape to a Rune cursor.
pub(crate) fn cursor_from_engine(shape: CursorShape) -> Cursor {
    match shape {
        CursorShape::Hidden => Cursor::Hidden,
        CursorShape::Arrow | CursorShape::None => Cursor::Default,
        CursorShape::Crosshair => Cursor::Crosshair,
        CursorShape::IBeam => Cursor::Text,
        CursorShape::ResizeHorizontal => Cursor::ResizeEw,
        CursorShape::ResizeVertical => Cursor::ResizeNs,
        CursorShape::ResizeDiagonalTlbr => Cursor::ResizeNwse,
        CursorShape::ResizeDiagonalBltr => Cursor::ResizeNesw,
        CursorShape::ResizeColumn => Cursor::ResizeColumn,
        CursorShape::ResizeRow => Cursor::ResizeRow,
        CursorShape::Hand => Cursor::Pointer,
        CursorShape::Help => Cursor::Help,
        CursorShape::OpenHand => Cursor::Grab,
        CursorShape::Drag => Cursor::Grabbing,
        CursorShape::DragCopy => Cursor::Copy,
        CursorShape::DragLink => Cursor::Alias,
        CursorShape::Move => Cursor::Move,
        CursorShape::Wait => Cursor::Wait,
        CursorShape::Progress => Cursor::Progress,
        CursorShape::Disallowed => Cursor::NotAllowed,
        CursorShape::Eyedropper => Cursor::Crosshair,
        CursorShape::ZoomIn => Cursor::ZoomIn,
        CursorShape::ZoomOut => Cursor::ZoomOut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn printable_text_maps_key_code_and_code_point() {
        let input = key_input(
            &event(Key::Text("a".into()), Mods::NONE),
            true,
            false,
            Some('a'),
            false,
        )
        .expect("text key");
        assert_eq!(input.event_type, KeyEventType::Down);
        assert_eq!(input.key_code, 0x41);
        assert_eq!(input.code_point, u32::from('a'));
        assert!(input.should_insert_text);
        assert!(!input.repeat);
        assert_eq!(input.unmodified_key, 0x41);
        assert_eq!(input.physical_key, 0x41);

        let shifted = key_input(
            &event(Key::Text("!".into()), Mods::SHIFT),
            true,
            true,
            Some('1'),
            false,
        )
        .expect("shifted key");
        assert_eq!(shifted.key_code, 0x61);
        assert_eq!(shifted.code_point, u32::from('!'));
        assert!(shifted.should_insert_text);
        assert!(shifted.repeat);
        assert_eq!(shifted.unmodified_key, 0x31);
        assert_eq!(shifted.physical_key, 0x31);
        assert!(shifted.modifiers.shift);

        let non_ascii = key_input(
            &event(Key::Text("é".into()), Mods::NONE),
            true,
            false,
            None,
            false,
        )
        .expect("non-ascii key");
        assert_eq!(non_ascii.key_code, 0);
        assert_eq!(non_ascii.code_point, u32::from('é'));
        assert!(non_ascii.should_insert_text);

        let space = key_input(
            &event(Key::Text(" ".into()), Mods::NONE),
            true,
            false,
            None,
            false,
        )
        .expect("space");
        assert_eq!(space.key_code, 0x20);
        assert_eq!(space.code_point, u32::from(' '));
        assert!(space.should_insert_text);
    }

    #[test]
    fn command_and_special_keys_map_to_ladybird_codes() {
        let ctrl = Mods {
            cmd: true,
            ctrl: true,
            ..Mods::NONE
        };
        let copy = key_input(
            &event(Key::Command('c'), ctrl),
            true,
            false,
            Some('c'),
            false,
        )
        .expect("command");
        assert_eq!(copy.key_code, 0x43);
        assert_eq!(copy.code_point, 0);
        assert!(!copy.should_insert_text);
        assert!(copy.modifiers.ctrl);
        assert!(!copy.modifiers.super_key);

        let up = key_input(
            &event(Key::Text("a".into()), Mods::NONE),
            false,
            false,
            Some('a'),
            false,
        )
        .expect("key up");
        assert_eq!(up.event_type, KeyEventType::Up);
        assert!(!up.should_insert_text);
        assert!(!up.repeat);

        let expected = [
            (Key::Enter, 0x0D),
            (Key::Backspace, 0x08),
            (Key::Tab, 0x09),
            (Key::Escape, 0x1B),
            (Key::Delete, 0x2E),
            (Key::Left, 0x25),
            (Key::Up, 0x26),
            (Key::Right, 0x27),
            (Key::Down, 0x28),
            (Key::Home, 0x24),
            (Key::End, 0x23),
            (Key::PageUp, 0x21),
            (Key::PageDown, 0x22),
            (Key::Insert, 0x7E),
            (Key::Function(1), 0x70),
            (Key::Function(5), 0x74),
            (Key::Function(12), 0x7B),
            (Key::Function(13), 0xB6),
            (Key::Function(19), 0xBC),
            (Key::ContextMenu, 0xAB),
            (Key::BrowserBack, 0x97),
            (Key::BrowserForward, 0x98),
        ];
        for (key, code) in expected {
            let input = key_input(&event(key.clone(), Mods::NONE), true, false, None, false)
                .unwrap_or_else(|| panic!("missing mapping for {key:?}"));
            assert_eq!(input.key_code, code, "key {key:?}");
            assert!(!input.should_insert_text, "key {key:?}");
            assert_eq!(
                input.code_point,
                match key {
                    Key::Tab => u32::from(b'\t'),
                    Key::Enter => u32::from(b'\n'),
                    _ => 0,
                }
            );
        }

        assert!(key_input(&event(Key::Dead('´'), Mods::NONE), true, false, None, false).is_none());
    }

    #[test]
    fn modifiers_map_to_engine_flags() {
        let mods = key_modifiers(Mods {
            alt: true,
            cmd: true,
            ctrl: true,
            shift: true,
            logo: true,
        });
        assert!(mods.alt && mods.ctrl && mods.shift && mods.super_key);
        assert!(!mods.keypad);
        let plain = key_modifiers(Mods::NONE);
        assert_eq!(plain, KeyModifiers::default());
    }

    #[test]
    fn clipboard_shortcuts_match_only_primary_c_x_v() {
        let ctrl = Mods {
            cmd: true,
            ctrl: true,
            ..Mods::NONE
        };
        assert_eq!(
            clipboard_command(&event(Key::Command('c'), ctrl)),
            Some('c')
        );
        assert_eq!(
            clipboard_command(&event(Key::Command('x'), ctrl)),
            Some('x')
        );
        assert_eq!(
            clipboard_command(&event(Key::Command('v'), ctrl)),
            Some('v')
        );
        assert_eq!(
            clipboard_command(&event(Key::Text("v".into()), ctrl)),
            Some('v')
        );
        assert_eq!(clipboard_command(&event(Key::Command('a'), ctrl)), None);
        assert_eq!(
            clipboard_command(&event(
                Key::Command('c'),
                Mods {
                    cmd: true,
                    ctrl: true,
                    shift: true,
                    ..Mods::NONE
                }
            )),
            None
        );
        assert_eq!(
            clipboard_command(&event(Key::Text("c".into()), Mods::NONE)),
            None
        );
    }

    #[test]
    fn wheel_sign_precision_and_phases() {
        let mut active = false;
        let discrete = WheelEvent::new(0.0, 120.0);
        let input = wheel_input(&discrete, MouseButtons::default(), &mut active);
        assert_eq!(input.event_type, MouseEventType::Wheel);
        assert_eq!(input.wheel_delta_y, -120.0);
        assert_eq!(input.wheel_precision, WheelPrecision::Discrete);
        assert_eq!(input.scroll_phase, ScrollGesturePhase::None);
        assert!(!active);

        let began = WheelEvent::new(10.0, 4.0)
            .phase(GesturePhase::Began)
            .precise(true);
        let input = wheel_input(&began, MouseButtons::default(), &mut active);
        assert_eq!(input.wheel_delta_x, -10.0);
        assert_eq!(input.wheel_delta_y, -4.0);
        assert_eq!(input.wheel_precision, WheelPrecision::Precise);
        assert_eq!(input.scroll_phase, ScrollGesturePhase::Ongoing);
        assert!(active);

        let moved = WheelEvent::new(0.0, 2.0)
            .phase(GesturePhase::Moved)
            .precise(true);
        let input = wheel_input(&moved, MouseButtons::default(), &mut active);
        assert_eq!(input.scroll_phase, ScrollGesturePhase::Ongoing);

        let momentum = WheelEvent::new(0.0, 1.0)
            .phase(GesturePhase::Moved)
            .momentum(true);
        let input = wheel_input(&momentum, MouseButtons::default(), &mut active);
        assert_eq!(input.scroll_phase, ScrollGesturePhase::Momentum);

        let ended = WheelEvent::new(0.0, 0.0)
            .phase(GesturePhase::Ended)
            .precise(true);
        let input = wheel_input(&ended, MouseButtons::default(), &mut active);
        assert_eq!(input.scroll_phase, ScrollGesturePhase::Ended);
        assert!(!active);

        let notch = WheelEvent::new(0.0, 120.0).precise(true).notch(true);
        let input = wheel_input(&notch, MouseButtons::default(), &mut active);
        assert_eq!(input.wheel_precision, WheelPrecision::Discrete);
    }

    #[test]
    fn pointer_mapping_helpers() {
        assert_eq!(mouse_button(PointerButton::Primary), MouseButton::Primary);
        assert_eq!(
            mouse_button(PointerButton::Secondary),
            MouseButton::Secondary
        );
        assert_eq!(mouse_button(PointerButton::Middle), MouseButton::Middle);
        assert_eq!(mouse_button(PointerButton::Back), MouseButton::Backward);
        assert_eq!(mouse_button(PointerButton::Forward), MouseButton::Forward);
        assert_eq!(pointer_type(PointerKind::Mouse), PointerType::Mouse);
        assert_eq!(pointer_type(PointerKind::Touch), PointerType::Touch);
        assert_eq!(pointer_type(PointerKind::Pen), PointerType::Pen);
        assert_eq!(cursor_from_engine(CursorShape::IBeam), Cursor::Text);
        assert_eq!(cursor_from_engine(CursorShape::Hand), Cursor::Pointer);
        assert_eq!(cursor_from_engine(CursorShape::Arrow), Cursor::Default);
    }
}
