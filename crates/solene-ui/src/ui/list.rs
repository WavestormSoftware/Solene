//! Rows, icons for sites, progress and empty states.

use std::f32::consts::PI;

use rune::shape::{LineCap, Shape};
use rune::{Color, El, Icon, canvas, col, el, row, text};

use super::*;

/// One setting: a name, an optional note and a control on the right.
pub(crate) fn setting_row(t: &ThemeTokens, name: &str, note: &str, control: El) -> El {
    let mut copy =
        col()
            .gap(3.0)
            .min_w(0.0)
            .grow(1.0)
            .child(words(t, name, size::BODY, MEDIUM, t.text));
    if !note.is_empty() {
        copy = copy.child(words(t, note, size::SMALL, REGULAR, t.text_muted).wrap());
    }
    row()
        .w_full()
        .min_h(52.0)
        .px(sp(t, 16.0))
        .py(sp(t, 10.0))
        .gap(sp(t, 24.0))
        .center_y()
        .child(copy)
        .child(control)
}

/// A row in a list you can press: an entry in History, a download, a file.
pub(crate) fn list_row(t: &ThemeTokens, key: impl Into<String>, height: f32) -> El {
    let base = row()
        .key(key.into())
        .w_full()
        .h(height)
        .px(sp(t, 10.0))
        .gap(sp(t, 12.0))
        .center_y()
        .hover(t.control_hover);
    rounded(t, base, t.radius_button)
}

/// The letter for a site without an icon.
pub(crate) fn initial(title: &str) -> String {
    title
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().collect())
        .unwrap_or_else(|| "•".to_string())
}

pub(crate) enum Mark<'a> {
    /// The site's own icon, decoded.
    Picture(&'a rune::Pixels),
    Glyph(&'static Icon),
    /// First letter on a colour that belongs to the host.
    Letter {
        title: &'a str,
        host: &'a str,
    },
}

/// The icon in front of a tab, a favourite or a list entry.
pub(crate) fn favicon(t: &ThemeTokens, mark: Mark, size: f32) -> El {
    let corner = radius(t, size * 0.22);
    match mark {
        Mark::Picture(handle) => el()
            .pixels(handle)
            .size(size, size)
            .radius(corner)
            .a11y_hidden(),
        Mark::Glyph(which) => glyph(which, size, t.tab_text_muted),
        Mark::Letter { title, host } => {
            let hue = host.bytes().fold(7u32, |sum, byte| {
                sum.wrapping_mul(31).wrapping_add(byte.into())
            }) % 360;
            let (l, c) = if t.dark { (0.42, 0.07) } else { (0.88, 0.05) };
            let fill = if t.square {
                t.control_pressed
            } else {
                rune::oklch(l, c, hue as f32)
            };
            let ink = if t.dark {
                Color::WHITE
            } else {
                rune::oklch(0.36, 0.09, hue as f32)
            };
            el().size(size, size)
                .center()
                .radius(corner)
                .fill(fill)
                .child(
                    text(initial(title))
                        .font(font(t, (size * 0.6).round(), STRONG))
                        .color(ink),
                )
                .a11y_hidden()
        }
    }
}

pub(crate) fn badge(t: &ThemeTokens, value: impl Into<String>, fill: Color, ink: Color) -> El {
    row()
        .h(16.0)
        .min_w(16.0)
        .px(4.0)
        .center()
        .radius(radius(t, 8.0))
        .fill(fill)
        .child(number(t, value, 10.0, STRONG, ink))
}

/// A ring that fills clockwise. `None` means nobody knows how long it takes.
pub(crate) fn progress_ring(t: &ThemeTokens, size: f32, done: Option<f32>) -> El {
    let width = 2.0;
    let r = size / 2.0 - width / 2.0;
    let c = size / 2.0;
    let arc = |from: f32, to: f32| -> Vec<[f32; 2]> {
        let steps = (((to - from) * 48.0).ceil() as usize).max(2);
        (0..=steps)
            .map(|i| from + (to - from) * i as f32 / steps as f32)
            .map(|part| {
                let angle = part * PI * 2.0 - PI / 2.0;
                [c + r * angle.cos(), c + r * angle.sin()]
            })
            .collect()
    };
    let end = done.unwrap_or(0.28).clamp(0.02, 1.0);
    let shape = Shape::new()
        .stroke(arc(0.0, 1.0), width, t.text.alpha(0.16))
        .stroke_with(arc(0.0, end), false, width, LineCap::Round, t.accent);
    canvas(shape).size(size, size).a11y_hidden()
}

/// Nothing here yet, and what to do about it.
pub(crate) fn empty_state(
    t: &ThemeTokens,
    icon: &'static Icon,
    title: &str,
    note: &str,
    action: Option<El>,
) -> El {
    let disc = el()
        .size(56.0, 56.0)
        .center()
        .fill(t.address_bg)
        .child(glyph(icon, 24.0, t.text_muted));
    let mut state = col()
        .w_full()
        .py(sp(t, 64.0))
        .gap(sp(t, 8.0))
        .items_center()
        .child(rounded(t, disc, 18.0))
        .child(el().h(sp(t, 8.0)))
        .child(words(t, title, size::LARGE, STRONG, t.text));
    if !note.is_empty() {
        state = state.child(
            words(t, note, size::BODY, REGULAR, t.text_muted)
                .max_w(360.0)
                .wrap()
                .align(rune::Align::Center),
        );
    }
    if let Some(action) = action {
        state = state.child(el().h(sp(t, 8.0))).child(action);
    }
    state
}
