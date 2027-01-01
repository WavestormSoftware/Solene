//! Choosing a colour: a square for saturation and brightness, a strip for hue.

use std::f32::consts::{FRAC_PI_2, PI};

use rune::{Color, Drag, El, Key, KeyEvent, Tx, el};

use super::*;
use crate::shell::{on_drag, on_key};
use crate::state::State;

pub(crate) const SPECTRUM: f32 = 232.0;
const H: f32 = 148.0;
const HUE_H: f32 = 14.0;
const KNOB: f32 = 16.0;

/// Hue 0..360, saturation and value 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hsv(pub f32, pub f32, pub f32);

impl Hsv {
    pub(crate) fn from_rgb(rgb: u32) -> Self {
        let [_, r, g, b] = rgb.to_be_bytes().map(|part| f32::from(part) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let span = max - min;
        let hue = if span == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / span).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / span + 2.0)
        } else {
            60.0 * ((r - g) / span + 4.0)
        };
        Self(hue, if max == 0.0 { 0.0 } else { span / max }, max)
    }

    pub(crate) fn rgb(self) -> u32 {
        let Self(h, s, v) = self;
        let part = |n: f32| {
            let k = (n + h / 60.0).rem_euclid(6.0);
            let value = v - v * s * k.min(4.0 - k).clamp(0.0, 1.0);
            (value * 255.0).round() as u32
        };
        part(5.0) << 16 | part(3.0) << 8 | part(1.0)
    }
}

pub(crate) fn rgb_color(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color::srgb_u8(r, g, b)
}

pub(crate) fn hex(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

pub(crate) fn parse_hex(text: &str) -> Option<u32> {
    let text = text.trim().trim_start_matches('#');
    if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match text.len() {
        6 => u32::from_str_radix(text, 16).ok(),
        3 => {
            let twice: String = text.chars().flat_map(|ch| [ch, ch]).collect();
            u32::from_str_radix(&twice, 16).ok()
        }
        _ => None,
    }
}

/// The square and the strip, with the keys they get. `edit` changes the colour
/// that is open now; `enter` is the Enter key on the square.
pub(crate) fn spectrum(
    t: &ThemeTokens,
    [square_key, hue_key]: [&str; 2],
    now: Hsv,
    edit: impl Fn(&mut State, &dyn Fn(Hsv) -> Hsv, &mut Tx) + Clone + 'static,
    enter: impl Fn(&mut State, &mut Tx) + 'static,
) -> [El; 2] {
    let Hsv(hue, sat, val) = now;
    let rgb = now.rgb();
    let (by_square, by_key, by_step) = (edit.clone(), edit.clone(), edit.clone());
    let knob = |x: f32, y: f32, fill: Color| {
        el().absolute(x - KNOB / 2.0, y - KNOB / 2.0)
            .size(KNOB, KNOB)
            .radius(KNOB / 2.0)
            .fill(fill)
            .border(2.0, Color::WHITE)
            .box_shadow(shadow(0.0, 0.0, 1.0, 0.35))
    };
    let layer = || el().absolute(0.0, 0.0).w_full().h_full();
    let corner = item_radius(t);
    let square = el()
        .key(square_key.to_string())
        .role("slider")
        .label("Saturation and brightness")
        .a11y_value(format!(
            "{:.0}% saturation, {:.0}% brightness",
            sat * 100.0,
            val * 100.0
        ))
        .size(SPECTRUM, H)
        .cursor(rune::Cursor::Crosshair)
        .focusable(true)
        .on_key(on_key(move |s, event, tx| {
            square_keys(s, event, tx, &by_key, &enter)
        }))
        .on_drag(on_drag(
            move |s: &mut State, drag: &mut Drag, tx: &mut Tx| {
                if !drag.cancelled {
                    let at = (part(drag.x, drag.w), 1.0 - part(drag.y, drag.h));
                    by_square(s, &|now| Hsv(now.0, at.0, at.1), tx);
                }
            },
        ))
        .child(rounded(
            t,
            layer().fill(rgb_color(Hsv(hue, 1.0, 1.0).rgb())),
            corner,
        ))
        .child(rounded(
            t,
            layer().linear_gradient(
                FRAC_PI_2,
                [(0.0, Color::WHITE), (1.0, Color::WHITE.alpha(0.0))],
            ),
            corner,
        ))
        .child(rounded(
            t,
            layer().linear_gradient(PI, [(0.0, Color::BLACK.alpha(0.0)), (1.0, Color::BLACK)]),
            corner,
        ))
        .child(knob(sat * SPECTRUM, (1.0 - val) * H, rgb_color(rgb)));
    let stops: Vec<_> = (0..=6)
        .map(|n| {
            let at = n as f32 / 6.0;
            (at, rgb_color(Hsv(at * 360.0, 1.0, 1.0).rgb()))
        })
        .collect();
    let hues = el()
        .key(hue_key.to_string())
        .role("slider")
        .label("Hue")
        .range_value(f64::from(hue.round()), 0.0, 359.0)
        .size(SPECTRUM, HUE_H)
        .radius(radius(t, HUE_H / 2.0))
        .linear_gradient(FRAC_PI_2, stops)
        .focusable(true)
        .on_step(crate::shell::on1(
            move |s: &mut State, by: i32, tx: &mut Tx| {
                let by = by as f32;
                let to = |now: Hsv| Hsv((now.0 + by).rem_euclid(360.0), now.1, now.2);
                by_step(s, &to, tx);
            },
        ))
        .on_drag(on_drag(
            move |s: &mut State, drag: &mut Drag, tx: &mut Tx| {
                if !drag.cancelled {
                    let hue = part(drag.x, drag.w) * 359.9;
                    edit(s, &|now| Hsv(hue, now.1, now.2), tx);
                }
            },
        ))
        .child(knob(
            hue / 360.0 * SPECTRUM,
            HUE_H / 2.0,
            rgb_color(Hsv(hue, 1.0, 1.0).rgb()),
        ));
    [square, hues]
}

fn part(at: f32, of: f32) -> f32 {
    (at / of.max(1.0)).clamp(0.0, 1.0)
}

/// Changes the colour that is open now.
type Edit<'a> = &'a dyn Fn(&mut State, &dyn Fn(Hsv) -> Hsv, &mut Tx);

fn square_keys(
    s: &mut State,
    event: &KeyEvent,
    tx: &mut Tx,
    edit: Edit,
    enter: &dyn Fn(&mut State, &mut Tx),
) -> bool {
    let by = if event.mods.shift { 0.1 } else { 0.01 };
    let (x, y) = match event.key {
        Key::Left => (-by, 0.0),
        Key::Right => (by, 0.0),
        Key::Up => (0.0, by),
        Key::Down => (0.0, -by),
        Key::Enter => {
            enter(s, tx);
            return true;
        }
        _ => return false,
    };
    let to = |Hsv(h, s, v): Hsv| Hsv(h, (s + x).clamp(0.0, 1.0), (v + y).clamp(0.0, 1.0));
    edit(s, &to, tx);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_way_through_hue() {
        for rgb in (0..=0xff_ffff)
            .step_by(4_099)
            .chain([0, 0xff_ffff, 0xff_0000])
        {
            assert_eq!(Hsv::from_rgb(rgb).rgb(), rgb, "{rgb:06x}");
        }
    }

    #[test]
    fn hex_reads_short_and_long_and_nothing_else() {
        assert_eq!(parse_hex(" #ff8000 "), Some(0xff_8000));
        assert_eq!(parse_hex("f80"), Some(0xff_8800));
        for wrong in ["", "#ff80", "#ggg", "+12345", "#ff80001"] {
            assert_eq!(parse_hex(wrong), None, "{wrong}");
        }
    }
}
