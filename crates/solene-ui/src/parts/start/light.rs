//! The colours of the sky for a moment, and where the sun and moon stand.
//!
//! Everything follows the real height of the sun, so nothing jumps: not at
//! sunrise, not when the seasons change the length of the day.

use rune::Color;
use solene_services::sun::{Position, Sky};

use crate::theme::{blend, contrast};

pub(crate) fn hex(value: u32) -> Color {
    Color::srgb(value)
}

/// Halfway between blue and orange lies grey in RGB. OKLab keeps it clean.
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

const MORNING: [Key; 10] = [
    (-18.0, [0x070a14, 0x0d1324, 0x1b2742]),
    (-12.0, [0x0a1122, 0x141d38, 0x283050]),
    (-6.0, [0x16203f, 0x363a61, 0x705a80]),
    (-3.0, [0x27355f, 0x635f8a, 0xbd8a98]),
    (0.0, [0x3e5688, 0x9a8fb0, 0xf0b39c]),
    (4.0, [0x5579ab, 0xaeb4cc, 0xf5cfb0]),
    (10.0, [0x6190c2, 0xb0c8dc, 0xf1dfca]),
    (20.0, [0x5d94ca, 0xa3c5e1, 0xdfe9ee]),
    (45.0, [0x4c89c6, 0x92bde2, 0xd3e6f2]),
    (90.0, [0x4584c4, 0x8cb9e1, 0xcfe4f2]),
];

const EVENING: [Key; 10] = [
    (-18.0, [0x070a14, 0x0d1324, 0x1b2742]),
    (-12.0, [0x0b1022, 0x171b38, 0x302f50]),
    (-6.0, [0x191f42, 0x443a65, 0x8c5272]),
    (-3.0, [0x262d5c, 0x745079, 0xd57776]),
    (0.0, [0x374575, 0xab7089, 0xf7a56c]),
    (4.0, [0x4c6699, 0xbc9ba6, 0xf9c088]),
    (10.0, [0x5c87b8, 0xb3c0ce, 0xf4dab6]),
    (20.0, [0x5d94ca, 0xa3c5e1, 0xdfe9ee]),
    (45.0, [0x4c89c6, 0x92bde2, 0xd3e6f2]),
    (90.0, [0x4584c4, 0x8cb9e1, 0xcfe4f2]),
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

/// The dark theme keeps the hour and turns the light down. Darkening the
/// pale colours above would give olive and brown, so it has its own day.
const DARK_MORNING: [Key; 10] = [
    MORNING[0],
    MORNING[1],
    (-6.0, [0x141d3b, 0x32365c, 0x66527a]),
    (-3.0, [0x1e2c54, 0x4f4d79, 0x986c89]),
    (0.0, [0x243660, 0x5a567f, 0xa8747f]),
    (4.0, [0x26446f, 0x52648a, 0x8d7a86]),
    (10.0, [0x264f7d, 0x406489, 0x647b92]),
    (20.0, [0x245583, 0x386891, 0x527b98]),
    (45.0, [0x20548a, 0x346896, 0x4c7a9b]),
    (90.0, [0x1f5389, 0x326896, 0x4a799b]),
];

const DARK_EVENING: [Key; 10] = [
    EVENING[0],
    EVENING[1],
    (-6.0, [0x171d3e, 0x3f365f, 0x804a6a]),
    (-3.0, [0x1e264d, 0x614468, 0xb9636c]),
    (0.0, [0x222e58, 0x6e4c6e, 0xbb6d5e]),
    (4.0, [0x25416a, 0x66607d, 0xa3756b]),
    (10.0, [0x264e7b, 0x4a698c, 0x767a89]),
    (20.0, [0x245583, 0x386891, 0x527b98]),
    (45.0, [0x20548a, 0x346896, 0x4c7a9b]),
    (90.0, [0x1f5389, 0x326896, 0x4a799b]),
];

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
        let (am, pm) = if dark {
            (ramp(&DARK_MORNING, up), ramp(&DARK_EVENING, up))
        } else {
            (ramp(&MORNING, up), ramp(&EVENING, up))
        };
        let [top, middle, low] = std::array::from_fn(|i| mix(am[i], pm[i], evening));
        let deep = 1.0 - smooth(0.0, 24.0, up);
        let dimmed = if dark {
            0.10 * smooth(-4.0, 6.0, up)
        } else {
            0.0
        };
        let turned_down = |color| dim(color, dimmed);
        let night = 1.0 - smooth(-9.0, -3.0, up);
        let altitude = sky.sun.or(sky.moon).map_or(0.0, |at| at.altitude);
        Self {
            top,
            middle,
            low,
            sea_top: mix(mix(low, middle, 0.62), top, 0.34),
            sea_low: mix(top, hex(0x05070d), 0.5),
            sun: [
                turned_down(mix(hex(0xfff8e6), hex(0xffd25e), deep)),
                turned_down(mix(hex(0xffeab4), hex(0xff7a3d), deep)),
            ],
            mirror: [
                turned_down(mix(hex(0xff5c5c), hex(0xc3cae0), night)),
                turned_down(mix(hex(0xff2e93), hex(0x8f99b8), night)),
            ],
            glow: turned_down(mix(hex(0xfff0c8), hex(0xff9a55), deep)),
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
    /// Centre and diameter.
    pub sun: [f32; 3],
    pub moon: [f32; 3],
}

impl Place {
    pub(crate) fn new(w: f32, h: f32, sky: &Sky) -> Self {
        let horizon = (h * 0.70).round();
        let d = (w.min(h * 1.5) * 0.115).clamp(56.0, 220.0).round();
        let disc = |at: Position, d: f32| {
            // Quick away from the horizon and slow at the top, on a flat arc,
            // so that the disc stays clear of the search field.
            let turn = (at.across * std::f32::consts::PI).cos();
            let room = (horizon - d * 0.5 - h * 0.05).max(0.0);
            [
                w * (0.5 - 0.385 * turn),
                horizon - at.altitude.powf(0.55) * room,
                d,
            ]
        };
        let sun = sky.sun.unwrap_or_else(|| Position {
            across: match sky.moon {
                Some(moon) if moon.across > 0.5 => 0.0,
                _ => 1.0,
            },
            altitude: 0.0,
        });
        let mut sun = disc(sun, d);
        if sky.sun.is_none() {
            // It rises and sets at the line; what follows happens below it.
            sun[1] += d * 0.62 * smooth(-0.83, -4.5, sky.elevation);
        }
        Self {
            w,
            h,
            horizon,
            sun,
            moon: disc(
                sky.moon.unwrap_or(Position {
                    across: 0.0,
                    altitude: 0.0,
                }),
                (d * 0.58).round(),
            ),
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

pub(crate) const MIDDLE: f32 = 0.56;
pub(crate) const GLOW: f32 = 3.2;
/// Opacity of the glow at its centre, at a third and at the edge.
pub(crate) const GLOW_STOPS: [(f32, f32); 5] = [
    (0.0, 0.52),
    (0.16, 0.34),
    (0.38, 0.14),
    (0.68, 0.035),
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
    let mut color = if part < MIDDLE {
        between(light.top, light.middle, part / MIDDLE)
    } else {
        between(light.middle, light.low, (part - MIDDLE) / (1.0 - MIDDLE))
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
    color = blend(light.glow.alpha(strength * light.sun_shown), color);
    if far <= d / 2.0 && light.sun_shown > 0.0 {
        color = blend(mix(light.sun[0], light.sun[1], 0.5), color);
    }
    let [mx, my, md] = place.moon;
    if (x - mx).hypot(y - my) <= md / 2.0 {
        color = blend(hex(0xe9ecf4).alpha(light.moon_shown), color);
    }
    color
}

/// Text on the sky: which colour, and how much of a plate it needs behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ink {
    pub color: Color,
    pub plate: Color,
}

impl Ink {
    /// The ink that holds 4.5:1 over all of `grounds` with the lightest plate.
    /// A dark interface keeps light text, unless that costs too much.
    pub(crate) fn over(grounds: &[Color], dark_theme: bool) -> Self {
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
        let ((color, plate), alpha) = if on_dark <= on_light + if dark_theme { 0.3 } else { 0.0 } {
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
