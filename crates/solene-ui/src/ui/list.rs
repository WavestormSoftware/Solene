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
    /// First letter on a color that belongs to the host.
    Letter { title: &'a str, host: &'a str },
}

/// Whether a see-through icon is all white (`true`) or all black (`false`).
fn one_tone(rgba: &[u8]) -> Option<bool> {
    let (mut all, mut drawn, mut light, mut dark) = (0, 0, 0, 0);
    for [r, g, b, alpha] in rgba.as_chunks::<4>().0.iter().step_by(3) {
        all += 1;
        if *alpha > 128 {
            drawn += 1;
            light += usize::from(*r.min(g).min(b) > 205);
            dark += usize::from(*r.max(g).max(b) < 64);
        }
    }
    // Without gaps it has a ground of its own.
    let nearly = |part: usize, whole: usize| part * 20 >= whole * 19;
    if drawn == 0 || nearly(drawn, all) {
        None
    } else if nearly(light, drawn) {
        Some(true)
    } else {
        nearly(dark, drawn).then_some(false)
    }
}

/// The icon in front of a tab, a favorite or a list entry.
pub(crate) fn favicon(t: &ThemeTokens, mark: Mark, size: f32) -> El {
    let corner = radius(t, size * 0.22);
    match mark {
        Mark::Picture(handle) => {
            // A white icon on a light window needs something behind it, and so
            // does a black one on a dark window.
            let lost = one_tone(&handle.rgba()) == Some(!t.dark);
            let side = if lost { (size * 0.76).round() } else { size };
            let picture = el().pixels(handle).size(side, side).a11y_hidden();
            if !lost {
                return picture.radius(corner);
            }
            let tile = if t.dark { 0xe6e6e6 } else { 0x2b2d31 };
            el().size(size, size)
                .center()
                .radius(corner)
                .fill(Color::srgb(tile))
                .child(picture)
                .a11y_hidden()
        }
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

#[cfg(test)]
mod tests {
    use super::one_tone;

    #[test]
    fn only_icons_that_can_vanish_get_a_tile() {
        let icon = |color: [u8; 4], gap: usize| {
            let mut all = color.repeat(300);
            all.extend([0, 0, 0, 0].repeat(gap));
            all
        };
        assert_eq!(one_tone(&icon([255, 255, 255, 255], 90)), Some(true));
        assert_eq!(one_tone(&icon([20, 20, 24, 255], 90)), Some(false));
        assert_eq!(one_tone(&icon([220, 40, 40, 255], 90)), None);
        assert_eq!(one_tone(&icon([255, 255, 255, 255], 0)), None);
        assert_eq!(one_tone(&[]), None);
    }
}
