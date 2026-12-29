//! The square themes with a grid draw the sky their own way: the sun of the
//! mark in hard stripes above a floor of lines. No soft light, no reflection.

use std::f32::consts::PI;

use rune::shape::{LineCap, Shape};
use rune::{Color, El, canvas, el};

use super::light::{Light, Place, hex};
use crate::theme::{ThemeTokens, blend};

const LINES: f32 = 0.34;
const STRIPES: usize = 6;

/// The sun by day; the same disc, dimmed, by night.
fn disc(place: &Place, night: bool) -> [f32; 3] {
    let [x, y, d] = if night { place.moon } else { place.sun };
    let d = if night { d } else { d * 1.25 };
    [x.round(), y.round(), (d / 2.0).round() * 2.0]
}

pub(super) fn at(place: &Place, t: &ThemeTokens, x: f32, y: f32) -> Color {
    let ground = t.page_card_bg;
    if y >= place.horizon {
        return blend(t.accent.alpha(LINES), ground);
    }
    // Both discs count: text must not depend on which one is out.
    for night in [false, true] {
        let [cx, cy, d] = disc(place, night);
        if (x - cx).hypot(y - cy) < d / 2.0 + 12.0 {
            return hex(0xff9a4d);
        }
    }
    ground
}

pub(super) fn view(t: &ThemeTokens, light: &Light, place: &Place, bare: bool) -> El {
    let (w, h, line) = (place.w, place.h, place.horizon);
    let night = light.moon_shown > light.sun_shown;
    let sky = el()
        .absolute(0.0, 0.0)
        .size(w, line)
        .clip_rounded(0.0)
        .children((!bare).then(|| sun(disc(place, night), night)));
    el().key("start-sky")
        .absolute(0.0, 0.0)
        .size(w, h)
        .child(sky)
        .child(floor(t, w, h - line).absolute(0.0, line))
        .a11y_hidden()
}

/// Whole on top; below the middle a step to the right and cut into stripes
/// that get thinner, as in the mark.
fn sun([cx, cy, d]: [f32; 3], night: bool) -> El {
    let r = d / 2.0;
    let (top, low) = if night {
        (
            [hex(0xcbb9ea), hex(0x9a7fce)],
            [hex(0x8a62b8), hex(0x6a3f8f)],
        )
    } else {
        (
            [hex(0xffd75e), hex(0xff8a3d)],
            [hex(0xff5d73), hex(0xf0369a)],
        )
    };
    let shift = (d * 0.12).round();
    let mut all = el().absolute(cx - r, cy - r).size(d + shift, d).child(
        el().absolute(0.0, 0.0).size(d, r).clip_rounded(0.0).child(
            el().absolute(0.0, 0.0)
                .size(d, d)
                .radius(r)
                .linear_gradient(PI, [(0.0, top[0]), (0.5, top[1]), (1.0, top[1])]),
        ),
    );
    let step = r / STRIPES as f32;
    for i in 0..STRIPES {
        let from = (r + step * i as f32 + step * (0.16 + 0.09 * i as f32)).round();
        let to = (r + step * (i + 1) as f32).round();
        if to <= from {
            continue;
        }
        all = all.child(
            el().absolute(shift, from)
                .size(d, to - from)
                .clip_rounded(0.0)
                .child(
                    el().absolute(0.0, -from)
                        .size(d, d)
                        .radius(r)
                        .linear_gradient(PI, [(0.0, low[0]), (0.5, low[0]), (1.0, low[1])]),
                ),
        );
    }
    all
}

/// Lines that run to one point on the horizon, and cross lines that close up
/// towards it.
fn floor(t: &ThemeTokens, w: f32, h: f32) -> El {
    let color = t.accent.alpha(LINES);
    let mut shape = Shape::new().rounded_rect([0.0, 0.0, w, 2.0], 0.0, t.accent);
    let mut y = 5.0_f32;
    let mut step = 5.0_f32;
    while y < h {
        shape = shape.rounded_rect([0.0, y.round(), w, 1.0], 0.0, color);
        step *= 1.42;
        y += step;
    }
    let spread = (w / 14.0).clamp(36.0, 120.0);
    let count = (w / spread / 2.0).ceil() as i32 + 1;
    for i in -count..=count {
        let from = w / 2.0 + i as f32 * spread * 0.55;
        let to = w / 2.0 + i as f32 * spread * 3.2;
        shape = shape.line([from, 2.0], [to, h], 1.0, LineCap::Butt, color);
    }
    el().size(w, h)
        .clip_rounded(0.0)
        .child(canvas(shape).absolute(0.0, 0.0).size(w, h))
}
