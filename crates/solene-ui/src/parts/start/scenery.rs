//! What stands between the sky and the water: clouds, other every day, and an
//! island on the horizon.

use rune::shape::Shape;
use rune::{Color, El, Pixels, canvas, el};

use super::light::{Light, Place, mix, smooth};

pub(super) const WIDE: usize = 512;
pub(super) const TALL: usize = 192;

/// Repeatable noise from 0 to 1, smooth between whole numbers.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (left, top) = (x.floor(), y.floor());
    let at = |dx: i32, dy: i32| {
        let (x, y) = (left as i32 + dx, top as i32 + dy);
        let mut v = (x as u32).wrapping_mul(0x9e37_79b9)
            ^ (y as u32).wrapping_mul(0x85eb_ca6b)
            ^ seed.wrapping_mul(0xc2b2_ae35);
        v = (v ^ (v >> 15)).wrapping_mul(0x2c1b_3c6d);
        v = (v ^ (v >> 12)).wrapping_mul(0x297a_2d39);
        ((v ^ (v >> 15)) & 0xffff) as f32 / 65_535.0
    };
    let ease = |k: f32| k * k * (3.0 - 2.0 * k);
    let (kx, ky) = (ease(x - left), ease(y - top));
    let upper = at(0, 0) + (at(1, 0) - at(0, 0)) * kx;
    let lower = at(0, 1) + (at(1, 1) - at(0, 1)) * kx;
    upper + (lower - upper) * ky
}

/// Several sizes of noise on top of each other.
fn layers(x: f32, y: f32, count: u32, seed: u32) -> f32 {
    let (mut sum, mut all, mut size) = (0.0, 0.0, 1.0);
    for i in 0..count {
        let scale = (1 << i) as f32;
        sum += size * noise(x * scale, y * scale, seed + i);
        all += size;
        size *= 0.52;
    }
    sum / all
}

/// How thick the clouds are, row by row, for a sky from edge to horizon.
struct Clouds {
    day: u32,
    thick: Vec<f32>,
}

impl Clouds {
    fn new(day: u32) -> Self {
        let seed = day.wrapping_mul(31);
        // Some days are clear and some are not.
        let cover = 0.44 + 0.13 * noise(day as f32 * 0.37, 0.5, 99);
        let mut thick = Vec::with_capacity(WIDE * TALL);
        for row in 0..TALL {
            let v = row as f32 / TALL as f32;
            // They close up toward the horizon, as a flat layer does from below.
            let depth = 1.0 / (1.12 - v);
            let band = smooth(0.10, 0.62, v) * (1.0 - 0.55 * smooth(0.86, 1.0, v));
            for column in 0..WIDE {
                let u = column as f32 / WIDE as f32 - 0.5;
                // Thinner behind the clock, the field and the favorites.
                let calm = (1.0 - smooth(0.16, 0.36, u.abs())) * (1.0 - smooth(0.70, 0.88, v));
                let (x, y) = (u * 5.0 * depth.powf(0.35), depth * 3.1);
                let bend = noise(x * 0.9, y * 1.1, seed + 50) * 1.5;
                let value = layers(x + bend, y * 1.5 + bend * 0.4, 5, seed);
                thick.push(smooth(cover, cover + 0.34, value) * band * (1.0 - 0.72 * calm));
            }
        }
        Self { day, thick }
    }
}

fn with_clouds<R>(day: u32, run: impl FnOnce(&Clouds) -> R) -> R {
    thread_local! {
        static TODAY: std::cell::RefCell<Option<Clouds>> = const { std::cell::RefCell::new(None) };
    }
    TODAY.with_borrow_mut(|today| {
        if today.as_ref().is_none_or(|clouds| clouds.day != day) {
            *today = Some(Clouds::new(day));
        }
        run(today.as_ref().expect("made above"))
    })
}

/// The cloud at a part of the sky: near the sun it burns, elsewhere it keeps
/// the color of the air.
fn cloud(light: &Light, place: &Place, thick: f32, u: f32, v: f32) -> Color {
    let [cx, cy, d] = place.sun;
    let (dx, dy) = (u * place.w - cx, v * place.horizon - cy);
    let far = (dx * 0.55).hypot(dy) / (d * 3.4);
    let near = (-far * far).exp() * light.sun_shown;
    let color = mix(light.cloud, light.glow, near * 0.85);
    color.alpha(thick * (light.clouds + (0.85 - light.clouds).max(0.0) * near * 0.7))
}

/// The same for text that has to be read on it.
pub(super) fn cloud_at(light: &Light, place: &Place, x: f32, y: f32) -> Color {
    let (u, v) = (x / place.w, y / place.horizon);
    let column = ((u * WIDE as f32) as usize).min(WIDE - 1);
    let row = ((v * TALL as f32) as usize).min(TALL - 1);
    let thick = with_clouds(place.day, |clouds| clouds.thick[row * WIDE + column]);
    cloud(light, place, thick, u, v)
}

/// Painted again only when the light changes: hovering a button doesn't.
pub(super) fn clouds(light: &Light, place: &Place) -> El {
    type Painted = Option<(Light, Place, Pixels)>;
    thread_local! {
        static LAST: std::cell::RefCell<Painted> = const { std::cell::RefCell::new(None) };
    }
    let pixels = LAST.with_borrow_mut(|last| {
        if let Some((for_light, for_place, pixels)) = last
            && (*for_light, *for_place) == (*light, *place)
        {
            return pixels.clone();
        }
        let mut rgba = Vec::with_capacity(WIDE * TALL * 4);
        with_clouds(place.day, |clouds| {
            for (i, thick) in clouds.thick.iter().enumerate() {
                if *thick < 0.004 {
                    rgba.extend([0; 4]);
                    continue;
                }
                let u = (i % WIDE) as f32 / WIDE as f32;
                let v = (i / WIDE) as f32 / TALL as f32;
                let color = cloud(light, place, *thick, u, v);
                let part = |value: f32| (rune::color::srgb_encode(value) * 255.0).round() as u8;
                let alpha = (color.a * 255.0).round() as u8;
                rgba.extend([part(color.r), part(color.g), part(color.b), alpha]);
            }
        });
        let pixels = Pixels::from_rgba(WIDE as u32, TALL as u32, rgba);
        *last = Some((*light, *place, pixels.clone()));
        pixels
    });
    el().absolute(0.0, 0.0)
        .size(place.w, place.horizon)
        .pixels(&pixels)
}

/// Far, middle and near. Each is where it starts, where it ends, how high it
/// gets, and how rough it is.
const RIDGES: [(f32, f32, f32, f32); 3] = [
    (0.19, 0.64, 0.066, 3.4),
    (0.36, 0.80, 0.092, 4.1),
    (0.27, 0.56, 0.030, 6.3),
];

/// The outline of a ridge from left to right: place and height above the sea.
fn ridge(place: &Place, which: usize) -> Vec<[f32; 2]> {
    let (from, to, tall, rough) = RIDGES[which];
    let (from, to) = (from * place.w, to * place.w);
    let steps = ((to - from) / 3.0).clamp(40.0, 420.0) as usize;
    let seed = 17 + which as u32 * 5;
    (0..=steps)
        .map(|i| {
            let k = i as f32 / steps as f32;
            let slope = smooth(0.0, 0.46, k) * (1.0 - smooth(0.46, 1.0, k));
            let bumps = layers(k * rough + 3.1, 0.5, 6, seed);
            [
                from + (to - from) * k,
                slope * (0.25 + 1.1 * bumps) * tall * place.h,
            ]
        })
        .collect()
}

/// The island above the line, and its dark double in the water.
pub(super) fn island(light: &Light, place: &Place) -> (El, El) {
    let mut above = Shape::new();
    let mut below = Shape::new();
    let line = place.horizon;
    for (which, color) in light.ridges.into_iter().enumerate() {
        let outline = ridge(place, which);
        let up = outline.iter().map(|[x, tall]| [*x, line - tall]);
        above = above.fill(up.collect::<Vec<_>>(), color);
        if which < 2 {
            let down = outline.iter().map(|[x, tall]| [*x, tall * 0.62]);
            let wet = mix(color, light.sea_low, 0.45).alpha(0.34);
            below = below.fill(down.collect::<Vec<_>>(), wet);
        }
    }
    (
        canvas(above).absolute(0.0, 0.0).size(place.w, line),
        canvas(below)
            .absolute(0.0, 0.0)
            .size(place.w, place.h - line),
    )
}

/// Light on the water: short strokes below the disc, wider and rarer toward
/// the eye, and a few pale ones everywhere.
pub(super) fn glitter(light: &Light, place: &Place) -> El {
    let [x, mirror, d] = place.mirror(light);
    let tall = place.h - place.horizon;
    let strength = light.glitter;
    let mut shape = Shape::new();
    let rows = (tall / 7.0).clamp(12.0, 60.0) as u32;
    for row in 0..rows {
        let k = (row as f32 + 0.5) / rows as f32;
        // Rows stand closer together far away.
        let y = tall * k.powf(1.5);
        let thick = 1.0 + 1.6 * k;
        let spread = d * (0.42 + 1.5 * k);
        // The mark in the water stays clean.
        let strength = if y + place.horizon < mirror + d * 0.5 {
            strength * (1.0 - light.mirrored).powi(2)
        } else {
            strength
        };
        for i in 0..7 {
            let r = |n: u32| noise((row * 13 + i * 5 + n) as f32 + 0.5, row as f32 + 0.5, 7 + n);
            let off = (r(0) + r(1) - 1.0) * spread;
            let near = 1.0 - (off / spread).abs();
            let long = d * (0.06 + 0.30 * r(2)) * (0.5 + k);
            let alpha = strength * near * (0.15 + 0.75 * r(3)) * (1.0 - 0.65 * k);
            if alpha > 0.02 {
                shape = shape.rounded_rect(
                    [x + off - long / 2.0, y, long, thick],
                    thick / 2.0,
                    light.sparkle.alpha(alpha),
                );
            }
        }
        for i in 0..(place.w / 240.0) as u32 + 2 {
            let r = |n: u32| noise((row * 29 + i * 7 + n) as f32 + 0.5, i as f32 + 0.5, 23 + n);
            let long = (24.0 + 120.0 * r(1)) * (0.3 + k);
            let alpha = 0.10 * r(2) * (1.0 - 0.5 * k);
            shape = shape.rounded_rect(
                [
                    r(0) * place.w * 1.1 - long,
                    y + 2.0 * r(3),
                    long,
                    thick * 0.8,
                ],
                thick * 0.4,
                light.low.alpha(alpha),
            );
        }
    }
    canvas(shape).absolute(0.0, 0.0).size(place.w, tall)
}

/// Air between the island and the eye.
pub(super) fn mist(light: &Light, place: &Place) -> El {
    let tall = place.h * 0.13;
    let clear = light.low.alpha(0.0);
    // Not over the sun, which has to keep its edge.
    let (from, wide) = (place.w * 0.17, place.w * 0.66);
    el().absolute(from, place.horizon - tall)
        .size(wide, tall)
        .mask_fade_x(wide * 0.16, wide * 0.16)
        .linear_gradient(
            std::f32::consts::PI,
            [
                (0.0, clear),
                (0.55, light.low.alpha(0.10)),
                (1.0, light.low.alpha(0.55)),
            ],
        )
}
