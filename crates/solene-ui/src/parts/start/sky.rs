//! Paints the sky. The horizon is the split in the Solene mark: the disc
//! crosses above it, the water below answers in stripes, and at sunrise and
//! sunset the two halves meet the line and draw the logo.

use std::f32::consts::PI;

use rune::shape::Shape;
use rune::{Color, El, Pixels, Transition, canvas, el};

use super::light::{DEEP, GLOW, GLOW_STOPS, Light, MIDDLE, NEAR, NEAR_PART, Place, hex, mix};
use super::scenery;
use crate::theme::{Motion, ThemeTokens};

pub(super) fn view(
    t: &ThemeTokens,
    light: &Light,
    place: &Place,
    moon_cycle: f32,
    scale: f32,
) -> El {
    let (w, h, line) = (place.w, place.h, place.horizon);
    let near = mix(light.middle, light.low, NEAR_PART);
    let (island, double) = scenery::island(light, place);
    let above = el()
        .absolute(0.0, 0.0)
        .size(w, line)
        .clip_rounded(0.0)
        .linear_gradient(
            PI,
            [
                (0.0, light.top),
                (MIDDLE, light.middle),
                (NEAR, near),
                (1.0, light.low),
            ],
        )
        .children((light.stars > 0.01).then(|| stars(place, light.stars)))
        .children((light.sun_shown > 0.0).then(|| sun(t, light, place)))
        .children((light.moon_shown > 0.0).then(|| moon(light, place, moon_cycle)))
        .child(scenery::clouds(light, place))
        .child(island)
        .child(scenery::mist(light, place));
    let water = el()
        .absolute(0.0, line)
        .size(w, h - line)
        .clip_rounded(0.0)
        .linear_gradient(
            PI,
            [
                (0.0, light.sea_top),
                (DEEP, light.sea_low),
                (1.0, light.sea_low),
            ],
        )
        .child(double)
        .child(scenery::glitter(light, place))
        .children(reflection(light, place));
    el().key("start-sky")
        .absolute(0.0, 0.0)
        .size(w, h)
        .child(above)
        .child(water)
        .child(grain(place, scale))
        .a11y_hidden()
}

fn sun(t: &ThemeTokens, light: &Light, place: &Place) -> El {
    let [cx, cy, d] = place.sun;
    let reach = d * GLOW;
    let shown = light.sun_shown;
    let disc = el()
        .absolute(0.0, 0.0)
        .size(place.w, place.horizon)
        .child(
            el().absolute(cx - reach, cy - reach)
                .size(reach * 2.0, reach * 2.0)
                .radial_gradient(
                    [0.5, 0.5],
                    reach,
                    GLOW_STOPS
                        .map(|(at, alpha)| (at, light.glow.alpha(alpha * shown * light.bloom))),
                ),
        )
        .child(
            // The split of the mark is above the line and below it.
            el().absolute(0.0, 0.0)
                .size(place.w, place.horizon - place.gap())
                .clip_rounded(0.0)
                .child(
                    el().absolute(cx - d / 2.0, cy - d / 2.0)
                        .size(d, d)
                        .radius(d / 2.0)
                        .linear_gradient(PI * 0.67, [(0.0, light.sun[0]), (1.0, light.sun[1])]),
                ),
        );
    // The one movement of the page: the sun comes up a little and stays.
    let disc = disc.key("start-sun");
    if t.motion == Motion::Full {
        disc.transition(Transition::offset(0.0, d * 0.22).combined(Transition::opacity()))
            .transition_motion(t.motion.gentle(), t.motion.quick())
    } else {
        disc.transition(Transition::opacity())
    }
}

/// The disc in the water, a step to the right as in the mark. Whole at the
/// horizon and cut into thinner stripes the higher the light stands.
fn reflection(light: &Light, place: &Place) -> Vec<El> {
    let [cx, cy, d] = place.mirror(light);
    let shown = light.mirrored * light.moon_shown.max(light.sun_shown);
    if shown < 0.01 {
        return Vec::new();
    }
    let center = cy - place.horizon;
    let left = cx - d / 2.0;
    let apart = (center / 0.4 / d).clamp(0.0, 1.4);
    const STRIPES: usize = 7;
    let step = d / STRIPES as f32;
    (0..STRIPES)
        .filter_map(|i| {
            // The slits lie above their stripe, so the lowest one stays round.
            let slit = (step * apart * (0.05 + 0.08 * i as f32)).min(step * 0.7);
            let start = center - d / 2.0 + step * i as f32;
            let top = (start + slit).max(place.gap());
            let tall = start + step - top;
            if tall < 0.5 {
                return None;
            }
            // Without slits the pieces must meet without a seam.
            let tall = if slit < 0.6 { tall + 0.5 } else { tall };
            let fade = 1.0 - 0.6 * (i as f32 / STRIPES as f32) * (0.4 + 0.6 * apart.min(1.0));
            Some(
                el().absolute(left, top)
                    .size(d, tall)
                    .clip_rounded(0.0)
                    .child(
                        el().absolute(0.0, center - d / 2.0 - top)
                            .size(d, d)
                            .radius(d / 2.0)
                            .opacity(fade)
                            .linear_gradient(
                                PI * 0.67,
                                light
                                    .mirror
                                    .map(|color| color.alpha(shown))
                                    .into_iter()
                                    .enumerate()
                                    .map(|(at, color)| (at as f32, color))
                                    .collect::<Vec<_>>(),
                            ),
                    ),
            )
        })
        .collect()
}

/// The real phase of the moon, never thinner than a clear crescent.
fn moon(light: &Light, place: &Place, cycle: f32) -> El {
    let [cx, cy, d] = place.moon;
    let r = d / 2.0;
    let reach = d * 3.0;
    let waxing = cycle < 0.5;
    let lit = ((1.0 - (cycle * 2.0 * PI).cos()) / 2.0).clamp(0.12, 1.0);
    // A sliver of shadow only makes the disc look dented.
    let lit = if lit > 0.93 { 1.0 } else { lit };
    // From the lit rim along the edge and back over the terminator.
    const STEPS: usize = 48;
    let side = if waxing { 1.0 } else { -1.0 };
    let bulge = 1.0 - 2.0 * lit;
    let point = |i: usize, across: f32| {
        let angle = PI * i as f32 / STEPS as f32;
        let (x, y) = (side * across * angle.sin(), -angle.cos());
        // It leans a little, as it does away from the equator.
        let (sin, cos) = 0.42_f32.sin_cos();
        [r + r * (x * cos - y * sin), r + r * (x * sin + y * cos)]
    };
    let outline: Vec<[f32; 2]> = (0..=STEPS)
        .map(|i| point(i, 1.0))
        .chain((0..=STEPS).rev().map(|i| point(i, bulge)))
        .collect();
    let glow = |alpha: f32| hex(0xaebbe0).alpha(alpha);
    el().absolute(cx - reach, cy - reach)
        .size(reach * 2.0, reach * 2.0)
        .opacity(light.moon_shown)
        .radial_gradient(
            [0.5, 0.5],
            reach,
            [
                (0.0, glow(0.20)),
                (0.2, glow(0.10)),
                (0.5, glow(0.03)),
                (1.0, glow(0.0)),
            ],
        )
        .child(
            el().absolute(reach - r, reach - r)
                .size(d, d)
                .radius(r)
                .fill(hex(0xc6cfe6).alpha(0.12)),
        )
        .child(
            canvas(Shape::new().fill(outline, hex(0xe8ebf3)))
                .absolute(reach - r, reach - r)
                .size(d, d),
        )
}

const GRAIN: u32 = 256;

/// Eight bits are too few for a long dark gradient. A still grain of about one
/// step, one grain to a device pixel, hides the bands and can't be seen itself.
fn grain(place: &Place, scale: f32) -> El {
    thread_local! {
        static TILE: Pixels = {
            let mut rgba = Vec::with_capacity((GRAIN * GRAIN * 4) as usize);
            let mut v = 0x2545_f491_u32;
            for _ in 0..GRAIN * GRAIN {
                v ^= v << 13;
                v ^= v >> 17;
                v ^= v << 5;
                let tone = if v & 0x100 == 0 { 255 } else { 0 };
                rgba.extend([tone, tone, tone, ((v >> 16) % 4) as u8]);
            }
            Pixels::from_rgba(GRAIN, GRAIN, rgba)
        };
    }
    let side = GRAIN as f32 / scale.max(0.5);
    TILE.with(|tile| {
        el().absolute(0.0, 0.0)
            .size(place.w, place.h)
            .pixels_tile(tile, [side, side])
    })
}

/// Few, small and still. They thin out toward the horizon.
fn stars(place: &Place, strength: f32) -> El {
    let random = |seed: u32| {
        let mut v = seed.wrapping_mul(0x9e37_79b9);
        v = (v ^ (v >> 15)).wrapping_mul(0x85eb_ca6b);
        v = (v ^ (v >> 13)).wrapping_mul(0xc2b2_ae35);
        ((v ^ (v >> 16)) % 65_536) as f32 / 65_536.0
    };
    let count = ((place.w * place.horizon) / 5_500.0).clamp(40.0, 420.0) as u32;
    let mut shape = Shape::new();
    for i in 0..count {
        let r = |n: u32| random(i * 7 + n + 1);
        let y = r(2) * 0.9;
        let size = 0.9 + 1.5 * r(3).powi(5);
        let alpha = (0.14 + 0.8 * r(4).powi(3)) * (1.0 - y * 0.75) * strength;
        shape = shape.rounded_rect(
            [r(1) * place.w, y * place.horizon, size, size],
            size / 2.0,
            Color::WHITE.alpha(alpha),
        );
    }
    canvas(shape)
        .absolute(0.0, 0.0)
        .size(place.w, place.horizon)
}
