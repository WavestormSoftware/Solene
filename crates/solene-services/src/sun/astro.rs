//! Positions of the sun and moon, good to about a minute of time.
//!
//! The sun follows the low-precision formulas of the Astronomical Almanac.

use super::Place;
use std::f64::consts::PI;

pub(super) const DAY: i64 = 86_400;

/// Sun center at rise and set: refraction plus half the disc.
pub(super) const HORIZON: f64 = -0.833;
pub(super) const CIVIL: f64 = -6.0;

struct Sun {
    declination: f64,
    /// Radians, positive in the afternoon at Greenwich.
    greenwich_hour_angle: f64,
}

fn sun_at(unix: f64) -> Sun {
    let days = unix / 86_400.0 - 10_957.5;
    let mean_longitude = (280.460 + 0.985_647_4 * days).to_radians();
    let anomaly = (357.528 + 0.985_600_3 * days).to_radians();
    let longitude =
        mean_longitude + (1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin()).to_radians();
    let tilt = (23.439 - 0.000_000_4 * days).to_radians();
    let right_ascension = (tilt.cos() * longitude.sin()).atan2(longitude.cos());
    let sidereal = (280.460_618_37 + 360.985_647_366_29 * days).to_radians();
    Sun {
        declination: (tilt.sin() * longitude.sin()).asin(),
        greenwich_hour_angle: sidereal - right_ascension,
    }
}

fn wrap(angle: f64) -> f64 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

/// Height of the sun's center in degrees, without refraction.
pub(super) fn elevation(unix: i64, place: &Place) -> f64 {
    let sun = sun_at(unix as f64);
    let latitude = place.latitude.to_radians();
    let hour_angle = sun.greenwich_hour_angle + place.longitude.to_radians();
    (latitude.sin() * sun.declination.sin()
        + latitude.cos() * sun.declination.cos() * hour_angle.cos())
    .asin()
    .to_degrees()
}

/// Solar noon closest to `near`.
pub(super) fn solar_noon(near: i64, place: &Place) -> i64 {
    let mut time = near as f64;
    for _ in 0..3 {
        let sun = sun_at(time);
        let angle = wrap(sun.greenwich_hour_angle + place.longitude.to_radians());
        time -= angle / (2.0 * PI) * 86_400.0;
    }
    time.round() as i64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Crossing {
    At { up: i64, down: i64 },
    AlwaysAbove,
    AlwaysBelow,
}

/// When the sun passes `height` degrees before and after the given solar noon.
pub(super) fn crossing(noon: i64, height: f64, place: &Place) -> Crossing {
    if elevation(noon, place) < height {
        return Crossing::AlwaysBelow;
    }
    let half = DAY / 2;
    let find = |direction: i64| {
        let (mut above, mut below) = (noon, noon + direction * half);
        if elevation(below, place) >= height {
            return None;
        }
        while (above - below).abs() > 1 {
            let middle = i64::midpoint(above, below);
            if elevation(middle, place) >= height {
                above = middle;
            } else {
                below = middle;
            }
        }
        Some(above)
    };
    // Around the first and last polar day only one side may cross. The sun
    // then touches the horizon at midnight.
    match (find(-1), find(1)) {
        (None, None) => Crossing::AlwaysAbove,
        (up, down) => Crossing::At {
            up: up.unwrap_or(noon - half),
            down: down.unwrap_or(noon + half),
        },
    }
}

/// Age of the moon as a fraction of its cycle: 0 new, 0.5 full.
pub(super) fn moon_cycle(unix: i64) -> f64 {
    const SYNODIC: f64 = 29.530_588_853;
    // New moon of 6 January 2000, 18:14 UTC.
    const NEW_MOON: f64 = 947_182_440.0;
    ((unix as f64 - NEW_MOON) / 86_400.0 / SYNODIC).rem_euclid(1.0)
}
