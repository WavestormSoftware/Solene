//! The four levels: window, page card, popover, dialog.

use rune::{Color, El, Key, Shadow, Transition, Tx, col, el, row};

use super::*;
use crate::shell::{on, on_key};
use crate::state::{State, action_for_key};

/// The key of the layer that popovers and dialogs mount in.
pub(crate) const ROOT: &str = "overlays";
pub(crate) const POPOVER_PAD: f32 = 6.0;

/// One hairline just outside a surface. It can't double with a border.
pub(crate) fn ring(t: &ThemeTokens, element: El) -> El {
    element.box_shadow(Shadow {
        x: 0.0,
        y: 0.0,
        blur: 0.0,
        spread: 0.5,
        color: if t.dark {
            Color::WHITE.alpha(0.16)
        } else {
            Color::BLACK.alpha(0.13)
        },
        inset: false,
    })
}

pub(crate) fn popover_radius(t: &ThemeTokens) -> f32 {
    radius(t, t.radius_card + 4.0)
}

/// Corner of an item inside a popover: concentric with it.
pub(crate) fn item_radius(t: &ThemeTokens) -> f32 {
    radius(t, (popover_radius(t) - POPOVER_PAD).max(4.0))
}

/// Level three. Grows out of what opened it.
pub(crate) fn popover(t: &ThemeTokens, key: impl Into<String>, content: El) -> El {
    let surface = rounded(t, content.key(key.into()).fill(t.raised), popover_radius(t));
    ring(t, surface)
        .box_shadow(shadow(2.0, 6.0, 0.0, 0.08))
        .box_shadow(shadow(16.0, 40.0, -8.0, if t.dark { 0.55 } else { 0.22 }))
        .cursor(rune::Cursor::Default)
        .transition(Transition::asymmetric(
            Transition::scale(0.96).combined(Transition::opacity()),
            Transition::opacity(),
        ))
        .transition_motion(t.motion.standard(), t.motion.quick())
}

pub(crate) fn rule(t: &ThemeTokens) -> El {
    rune::rule(1.0, t.divider).w_full()
}

/// A title above a group.
pub(crate) fn section_title(t: &ThemeTokens, title: impl Into<String>) -> El {
    let title = title.into();
    words(t, title, size::BODY, STRONG, t.text_secondary).role("heading")
}

pub(crate) fn group_fill(t: &ThemeTokens) -> Color {
    if t.dark {
        Color::WHITE.alpha(0.045)
    } else {
        Color::BLACK.alpha(0.032)
    }
}

/// Rows that belong together, on one quiet surface with lines between them.
pub(crate) fn group(t: &ThemeTokens, rows: impl IntoIterator<Item = El>) -> El {
    let fill = group_fill(t);
    let mut card = col().w_full().fill(fill);
    for (index, item) in rows.into_iter().enumerate() {
        if index > 0 {
            card = card.child(row().w_full().px(sp(t, 16.0)).child(rule(t)));
        }
        card = card.child(item);
    }
    rounded(t, card, t.radius_card + 4.0)
}

/// Level four: a question or a form over a dimmed window.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dialog(
    t: &ThemeTokens,
    key: &str,
    title: impl Into<String>,
    width: f32,
    body: El,
    actions: impl IntoIterator<Item = El>,
    dismiss: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let title = title.into();
    let label = title.clone();
    let sheet = sheet(t, key, title, width, body, actions)
        .role("dialog")
        .label(label)
        // Not `modal_trap` too: that replaces this one and Escape does nothing.
        .modal_tx(true, on(dismiss));
    // Shortcuts would act on the window behind it.
    over_window(t, key, sheet).on_key(on_key(|s, ev, _| {
        !matches!(ev.key, Key::Escape) && action_for_key(s, ev).is_some()
    }))
}

/// Something a site or the engine waits for. A click beside it is no answer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn question(
    t: &ThemeTokens,
    key: &str,
    title: impl Into<String>,
    label: impl Into<String>,
    body: El,
    actions: impl IntoIterator<Item = El>,
    dismiss: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let sheet = sheet(t, key, title.into(), 420.0, body, actions)
        .role("alertdialog")
        .label(label.into())
        .modal_tx(false, on(dismiss));
    over_window(t, key, sheet)
}

fn sheet(
    t: &ThemeTokens,
    key: &str,
    title: String,
    width: f32,
    body: El,
    actions: impl IntoIterator<Item = El>,
) -> El {
    let sheet = col()
        .w(width)
        .padding(sp(t, 24.0))
        .gap(sp(t, 12.0))
        .a11y_modal()
        .child(
            words(t, title, size::TITLE, STRONG, t.text)
                .wrap()
                .role("heading"),
        )
        .child(body)
        .child(
            row()
                .w_full()
                .pt(sp(t, 8.0))
                .gap(sp(t, 8.0))
                .child(grow())
                .children(actions),
        );
    let sheet = rounded(t, sheet.fill(t.raised), t.radius_window);
    ring(t, sheet)
        .key(key.to_string())
        .box_shadow(shadow(24.0, 64.0, -12.0, if t.dark { 0.7 } else { 0.34 }))
        .cursor(rune::Cursor::Default)
        .transition(Transition::scale(0.96).combined(Transition::opacity()))
        .transition_motion(t.motion.standard(), t.motion.quick())
}

fn over_window(t: &ThemeTokens, key: &str, sheet: El) -> El {
    el().key(format!("{key}-scrim"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .padding(sp(t, 24.0))
        .fill(t.scrim)
        .transition(Transition::opacity())
        .transition_motion(t.motion.standard(), t.motion.quick())
        .child(sheet)
}

/// Text in a dialog.
pub(crate) fn dialog_text(t: &ThemeTokens, value: impl Into<String>) -> El {
    plain(t, value, size::BODY, REGULAR, t.text_secondary)
        .wrap()
        .w_full()
}
