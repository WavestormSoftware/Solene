//! The colors of the sky for a moment, and where the sun and moon stand.
//!
//! Everything follows the real height of the sun, so nothing jumps: not at
//! sunrise, not when the seasons change the length of the day.

use rune::Color;
use solene_services::sun::{Position, Sky};

use crate::theme::{blend, contrast};

pub(crate) fn hex(value: u32) -> Color {
    Color::srgb(value)
}

/// Halfway between blue and orange lies gray in RGB. OKLab keeps it clean.
pub(crate) fn mix(a: Color, b: Color, k: f32) -> Color {
    let (a, b) = (a.to_oklab(), b.to_oklab());
    Color::from_oklab_mapped(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k))
}

pub(crate) fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let k = ((x - from) / (to - from)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Height of the sun in degrees, then top, middle and horizon.
type Key = (f32, [u32; 3]);

/// The band at the horizon may burn: no text stands there. Above it the sky
/// stays deep enough for white text.
const MORNING: [Key; 10] = [
    (-18.0, [0x080c1f, 0x141b3f, 0x2b3468]),
    (-12.0, [0x0b1233, 0x1c2554, 0x464a86]),
    (-6.0, [0x14205a, 0x3c3c7c, 0xa9749f]),
    (-3.0, [0x1b2e6b, 0x54508c, 0xe695a0]),
    (0.0, [0x234080, 0x62639a, 0xffbe9a]),
    (4.0, [0x255394, 0x4a6c9e, 0xffd9b0]),
    (10.0, [0x2360a3, 0x3670a6, 0xf3e3cb]),
    (20.0, [0x2064a9, 0x2e74b0, 0xd6e9f0]),
    (45.0, [0x1d62ab, 0x2b72b0, 0xc8e5f4]),
    (90.0, [0x1b60aa, 0x2a71b0, 0xc4e3f4]),
];

const EVENING: [Key; 10] = [
    (-18.0, [0x080c1f, 0x141b3f, 0x2b3468]),
    (-12.0, [0x0d1133, 0x251f54, 0x5b437f]),
    (-6.0, [0x171b52, 0x4c2f74, 0xc45f8c]),
    (-3.0, [0x1d2562, 0x683a7c, 0xf57a7c]),
    (0.0, [0x24326f, 0x7a4882, 0xff9d62]),
    (4.0, [0x27477f, 0x74608f, 0xffbd7c]),
    (10.0, [0x255a9a, 0x4d6da0, 0xffdba6]),
    (20.0, [0x2064a9, 0x2e74b0, 0xd6e9f0]),
    (45.0, [0x1d62ab, 0x2b72b0, 0xc8e5f4]),
    (90.0, [0x1b60aa, 0x2a71b0, 0xc4e3f4]),
];

fn ramp(keys: &[Key; 10], elevation: f32) -> [Color; 3] {
    let at = keys
        .iter()
        .rposition(|key| key.0 <= elevation)
        .unwrap_or(0)
        .min(keys.len() - 2);
    let (a, b) = (keys[at], keys[at + 1]);
    let k = ((elevation - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    std::array::from_fn(|i| mix(hex(a.1[i]), hex(b.1[i]), k))
}

fn dim(color: Color, amount: f32) -> Color {
    let [l, a, b, alpha] = color.to_oklab();
    Color::from_oklab_mapped([l * (1.0 - amount), a, b, alpha])
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Light {
    pub top: Color,
    pub middle: Color,
    pub low: Color,
    pub sea_top: Color,
    pub sea_low: Color,
    /// Upper half of the mark, from light to deep.
    pub sun: [Color; 2],
    /// Lower half: what the water makes of it.
    pub mirror: [Color; 2],
    pub glow: Color,
    /// How strong the glow is: less for a sun that stands high.
    pub bloom: f32,
    pub cloud: Color,
    /// How much the clouds cover, far from the sun.
    pub clouds: f32,
    /// The island, from far to near.
    pub ridges: [Color; 3],
    /// How much the water sparkles.
    pub glitter: f32,
    pub sparkle: Color,
    /// How much of the sun is up: 1 whole, 0 gone.
    pub sun_shown: f32,
    pub moon_shown: f32,
    pub stars: f32,
    /// How clearly the water shows the disc.
    pub mirrored: f32,
}

impl Light {
    pub(crate) fn new(sky: &Sky, dark: bool) -> Self {
        let up = sky.elevation;
        // From morning to evening and back, over the day and over the night.
        let evening = match (sky.sun, sky.moon) {
            (Some(sun), _) => smooth(0.0, 1.0, sun.across),
            (None, Some(moon)) => 1.0 - smooth(0.0, 1.0, moon.across),
            _ => 0.5,
        };
        let (am, pm) = (ramp(&MORNING, up), ramp(&EVENING, up));
        // The dark theme keeps the hour and turns the day down.
        let day = smooth(-4.0, 12.0, up);
        let [top, middle, low] = std::array::from_fn(|i| {
            let color = mix(am[i], pm[i], evening);
            let amount = [0.20, 0.20, 0.17][i];
            if dark {
                dim(color, amount * day)
            } else {
                color
            }
        });
        let deep = 1.0 - smooth(1.0, 13.0, up);
        let dimmed = if dark { 0.06 * day } else { 0.0 };
        let turned_down = |color| dim(color, dimmed);
        let night = 1.0 - smooth(-9.0, -3.0, up);
        let altitude = sky.sun.or(sky.moon).map_or(0.0, |at| at.altitude);
        // Close to the line the disc is the mark; higher up it is light.
        let low_sun = (1.0 - smooth(3.0, 16.0, up)) * (1.0 - night);
        let sea_low = mix(top, hex(0x060914), 0.55);
        let shade = |k: f32| mix(mix(middle, low, 0.35), mix(top, hex(0x060914), 0.35), k);
        Self {
            top,
            middle,
            low,
            sea_top: mix(mix(low, middle, 0.55), top, 0.30),
            sea_low,
            sun: [
                turned_down(mix(hex(0xfffdf4), hex(0xffd25e), deep)),
                turned_down(mix(hex(0xfff3d0), hex(0xff7a3d), deep)),
            ],
            mirror: [
                turned_down(mix(hex(0xff5c5c), hex(0xc3cae0), night)),
                turned_down(mix(hex(0xff2e93), hex(0x8f99b8), night)),
            ],
            glow: turned_down(mix(hex(0xfff0c8), hex(0xff9a55), deep)),
            bloom: 1.0 - 0.5 * smooth(6.0, 24.0, up),
            cloud: mix(
                mix(low, middle, 0.25),
                hex(0xffffff),
                0.30 * smooth(2.0, 16.0, up),
            ),
            clouds: 0.16 + 0.44 * smooth(-9.0, 0.0, up),
            ridges: [shade(0.30), shade(0.62), shade(0.92)],
            glitter: 0.55 * low_sun + 0.30 * smooth(3.0, 20.0, up) + 0.28 * night * altitude,
            sparkle: mix(
                mix(hex(0xfff0c8), hex(0xffa860), deep),
                hex(0xcdd6f2),
                night,
            ),
            sun_shown: smooth(-7.0, -2.0, up),
            moon_shown: night * smooth(0.0, 0.12, altitude),
            stars: 1.0 - smooth(-16.0, -8.0, up),
            mirrored: if night > 0.5 {
                0.5 * (1.0 - altitude).powf(1.6) * smooth(0.5, 1.0, night)
            } else {
                0.94 * (1.0 - smooth(2.0, 13.0, up)) * (1.0 - smooth(0.0, 0.5, night))
            },
        }
    }
}

/// Where everything stands on a page of this size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Place {
    pub w: f32,
    pub h: f32,
    pub horizon: f32,
    /// Center and diameter.
    pub sun: [f32; 3],
    pub moon: [f32; 3],
    /// Which clouds there are.
    pub day: u32,
}

impl Place {
    pub(crate) fn new(w: f32, h: f32, sky: &Sky) -> Self {
        let horizon = (h * 0.74).round();
        let d = (w.min(h * 1.5) * 0.115).clamp(52.0, 210.0).round();
        let across = |at: Position| {
            let turn = (at.across * std::f32::consts::PI).cos();
            w * (0.5 - 0.385 * turn)
        };
        let sun = sky.sun.unwrap_or(Position {
            across: match sky.moon {
                Some(moon) if moon.across > 0.5 => 0.0,
                _ => 1.0,
            },
            altitude: 0.0,
        });
        // It leaves at the top in the morning and comes back in the afternoon,
        // so that it never stands behind the clock or the field.
        let rise = (sun.altitude / 0.66).powf(0.8) * (horizon + d * 0.6);
        // Largest at the line, where it is the mark.
        let d_sun = (d * (1.0 - 0.42 * smooth(0.10, 0.60, sun.altitude))).round();
        let mut sun = [across(sun), horizon - rise, d_sun];
        if sky.sun.is_none() {
            // It rises and sets at the line; what follows happens below it.
            sun[1] += d * 0.62 * smooth(-0.83, -4.5, sky.elevation);
        }
        Self {
            w,
            h,
            horizon,
            sun,
            moon: {
                let at = sky.moon.unwrap_or(Position {
                    across: 0.0,
                    altitude: 0.0,
                });
                // Small enough to pass above the clock.
                let d = (d * 0.46).round();
                let room = (horizon - d * 0.5 - h * 0.035).max(0.0);
                [across(at), horizon - at.altitude.powf(0.5) * room, d]
            },
            day: 0,
        }
    }

    /// The disc in the water: a step to the right, as in the mark.
    pub(crate) fn mirror(&self, light: &Light) -> [f32; 3] {
        let [x, y, d] = if light.moon_shown > light.sun_shown {
            self.moon
        } else {
            self.sun
        };
        let rise = (self.horizon - y).max(-d * 0.5);
        [x + d * 0.3, self.horizon + rise * 0.4, d]
    }

    /// Half the split in the mark, on either side of the horizon.
    pub(crate) fn gap(&self) -> f32 {
        (self.sun[2] * 0.034).round().max(1.0)
    }
}

/// The stops of the sky. The light gathers in its lowest fifth.
pub(crate) const MIDDLE: f32 = 0.68;
pub(crate) const NEAR: f32 = 0.86;
pub(crate) const NEAR_PART: f32 = 0.30;
pub(crate) const GLOW: f32 = 4.2;
/// Opacity of the glow at its center, at a third and at the edge.
pub(crate) const GLOW_STOPS: [(f32, f32); 5] = [
    (0.0, 0.85),
    (0.13, 0.46),
    (0.30, 0.20),
    (0.60, 0.05),
    (1.0, 0.0),
];

/// Where the water reaches its darkest, from the horizon to the lower edge.
pub(crate) const DEEP: f32 = 0.72;

/// The sky behind a point, without stars. The text on it is chosen with this.
pub(crate) fn sky_at(light: &Light, place: &Place, x: f32, y: f32) -> Color {
    let between = |a: Color, b: Color, k: f32| blend(b.alpha(k.clamp(0.0, 1.0)), a);
    if y >= place.horizon {
        let k = (y - place.horizon) / (place.h - place.horizon).max(1.0);
        let sea = between(light.sea_top, light.sea_low, k / DEEP);
        let [cx, cy, d] = place.mirror(light);
        return if (x - cx).hypot(y - cy) <= d / 2.0 {
            blend(
                mix(light.mirror[0], light.mirror[1], 0.5).alpha(light.mirrored),
                sea,
            )
        } else {
            sea
        };
    }
    let part = y / place.horizon.max(1.0);
    let near = mix(light.middle, light.low, NEAR_PART);
    let mut color = if part < MIDDLE {
        between(light.top, light.middle, part / MIDDLE)
    } else if part < NEAR {
        between(light.middle, near, (part - MIDDLE) / (NEAR - MIDDLE))
    } else {
        between(near, light.low, (part - NEAR) / (1.0 - NEAR))
    };
    let [cx, cy, d] = place.sun;
    let far = (x - cx).hypot(y - cy);
    let reach = (far / (d * GLOW)).min(1.0);
    let at = GLOW_STOPS
        .iter()
        .rposition(|stop| stop.0 <= reach)
        .unwrap_or(0)
        .min(GLOW_STOPS.len() - 2);
    let (a, b) = (GLOW_STOPS[at], GLOW_STOPS[at + 1]);
    let strength = a.1 + (b.1 - a.1) * (reach - a.0) / (b.0 - a.0);
    color = blend(
        light.glow.alpha(strength * light.sun_shown * light.bloom),
        color,
    );
    if far <= d / 2.0 && light.sun_shown > 0.0 {
        color = blend(mix(light.sun[0], light.sun[1], 0.5), color);
    }
    let [mx, my, md] = place.moon;
    if (x - mx).hypot(y - my) <= md / 2.0 {
        color = blend(hex(0xe9ecf4).alpha(light.moon_shown), color);
    }
    blend(
        super::scenery::cloud_at(light, place, x.clamp(0.0, place.w), y.max(0.0)),
        color,
    )
}

/// Text on the sky: which color, and how much of a plate it needs behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ink {
    pub color: Color,
    pub plate: Color,
}

impl Ink {
    /// The ink that holds 4.5:1 over all of `grounds` with the lightest plate.
    /// Light text stays when it is `preferred`, unless that costs too much.
    pub(crate) fn over(grounds: &[Color], preferred: bool) -> Self {
        // A little more than the norm, for rounding and for the grain.
        const ENOUGH: f32 = 4.7;
        let try_one = |ink: Color, plate: Color| {
            (0..=20)
                .map(|step| step as f32 * 0.05)
                .find(|alpha| {
                    grounds
                        .iter()
                        .all(|ground| contrast(ink, blend(plate.alpha(*alpha), *ground)) >= ENOUGH)
                })
                .unwrap_or(1.0)
        };
        let light = (Color::WHITE, hex(0x0a0d16));
        let dark = (hex(0x0c121b), Color::WHITE);
        let (on_light, on_dark) = (try_one(dark.0, dark.1), try_one(light.0, light.1));
        let ((color, plate), alpha) = if on_dark <= on_light + if preferred { 0.3 } else { 0.0 } {
            (light, on_dark)
        } else {
            (dark, on_light)
        };
        Self {
            color,
            plate: plate.alpha(alpha),
        }
    }

    pub(crate) fn is_light(&self) -> bool {
        self.color == Color::WHITE
    }
}
