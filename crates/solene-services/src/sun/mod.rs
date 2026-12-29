//! Sun, moon and local time for the start page, computed offline.

mod astro;
mod calendar;
mod place;
mod zone;

pub use calendar::{Clock, Date, date_text, day_label, relative_time};
pub use place::{Place, system_zone_name, zone_name};
pub use zone::Zone;

use astro::{CIVIL, Crossing, DAY, HORIZON, crossing, elevation, moon_cycle, solar_noon};

/// One day at one place. Times are unix seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SunTimes {
    pub noon: i64,
    /// `None` when the sun stays up or stays down all day.
    pub sunrise: Option<i64>,
    pub sunset: Option<i64>,
    /// Start and end of civil twilight, `None` when it lasts all night or never
    /// comes.
    pub dawn: Option<i64>,
    pub dusk: Option<i64>,
    pub polar: Option<Polar>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polar {
    Day,
    Night,
}

pub fn sun_times(date: Date, place: &Place) -> SunTimes {
    // Local solar noon of the date, whatever the clock says.
    let guess = date.days() * DAY + DAY / 2 - (place.longitude * 240.0) as i64;
    times_around(solar_noon(guess, place), place)
}

fn times_around(noon: i64, place: &Place) -> SunTimes {
    let pair = |crossing| match crossing {
        Crossing::At { up, down } => (Some(up), Some(down)),
        _ => (None, None),
    };
    let horizon = crossing(noon, HORIZON, place);
    let (sunrise, sunset) = pair(horizon);
    let (dawn, dusk) = pair(crossing(noon, CIVIL, place));
    SunTimes {
        noon,
        sunrise,
        sunset,
        dawn,
        dusk,
        polar: match horizon {
            Crossing::AlwaysAbove => Some(Polar::Day),
            Crossing::AlwaysBelow => Some(Polar::Night),
            Crossing::At { .. } => None,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Night,
    Dawn,
    Day,
    Dusk,
}

/// Where to draw a disc: `across` runs from the left edge of the arc to the
/// right, `altitude` from the horizon to the highest point of the day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub across: f32,
    pub altitude: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SunEvent {
    Sunrise,
    Sunset,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    pub phase: Phase,
    /// Set while the sun is up.
    pub sun: Option<Position>,
    /// Set while the sun is down. The disc follows the night, not the real
    /// moon, so that a night sky always has its light.
    pub moon: Option<Position>,
    /// Real age of the moon: 0 new, 0.25 first quarter, 0.5 full.
    pub moon_cycle: f32,
    /// Real height of the sun in degrees, for colours that should not jump.
    pub elevation: f32,
    /// `None` only where the sun does not rise or set for a year.
    pub next_event: Option<(SunEvent, i64)>,
}

pub fn sky(now: i64, place: &Place) -> Sky {
    let noon = solar_noon(now, place);
    let day = |offset: i64| times_around(solar_noon(noon + offset * DAY, place), place);
    let today = day(0);
    let height = elevation(now, place);
    let before_noon = now < noon;
    let up = height >= HORIZON;

    let arc = |start: i64, end: i64| {
        let across = ((now - start) as f64 / (end - start).max(1) as f64).clamp(0.0, 1.0);
        Position {
            across: across as f32,
            altitude: (across * std::f64::consts::PI).sin().max(0.0) as f32,
        }
    };
    let (sun, moon) = if up {
        let start = today.sunrise.unwrap_or(noon - DAY / 2);
        let end = today.sunset.unwrap_or(noon + DAY / 2);
        let peak = elevation(noon, place) - HORIZON;
        let altitude = ((height - HORIZON) / peak.max(0.1)).clamp(0.0, 1.0);
        (
            Some(Position {
                altitude: altitude as f32,
                ..arc(start, end)
            }),
            None,
        )
    } else {
        // From the last sunset to the next sunrise, or midnight in the middle
        // of a polar night.
        let (evening, morning) = if before_noon {
            (day(-1), today)
        } else {
            (today, day(1))
        };
        let start = evening.sunset.unwrap_or(evening.noon);
        let end = morning.sunrise.unwrap_or(morning.noon);
        (None, Some(arc(start, end)))
    };
    let phase = match (up, height >= CIVIL, before_noon) {
        (true, ..) => Phase::Day,
        (false, true, true) => Phase::Dawn,
        (false, true, false) => Phase::Dusk,
        (false, false, _) => Phase::Night,
    };
    Sky {
        phase,
        sun,
        moon,
        moon_cycle: moon_cycle(now) as f32,
        elevation: height as f32,
        next_event: next_event(now, noon, place),
    }
}

fn next_event(now: i64, noon: i64, place: &Place) -> Option<(SunEvent, i64)> {
    let up = elevation(now, place) >= HORIZON;
    let mut near = noon;
    for _ in 0..=366 {
        let times = times_around(near, place);
        // A day without both crossings reports its missing one at midnight,
        // which is not an event unless the sun really passes the horizon.
        let real = |at: &i64| *at > now && (at - times.noon).abs() < DAY / 2;
        let event = if up {
            times.sunset.filter(real).map(|at| (SunEvent::Sunset, at))
        } else {
            times.sunrise.filter(real).map(|at| (SunEvent::Sunrise, at))
        };
        if event.is_some() {
            return event;
        }
        near = solar_noon(near + DAY, place);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    const AMSTERDAM: Place = Place {
        latitude: 52.37,
        longitude: 4.9,
    };
    const TROMSO: Place = Place {
        latitude: 69.65,
        longitude: 18.96,
    };

    fn date(year: i64, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    fn assert_time(actual: Option<i64>, day: Date, hour: i64, minute: i64) {
        let expected = day.days() * DAY + hour * 3600 + minute * 60;
        let actual = actual.expect("an event");
        assert!(
            (actual - expected).abs() <= 150,
            "off by {} s",
            actual - expected
        );
    }

    #[test]
    fn matches_published_times() {
        // UTC, from public almanacs.
        let june = date(2024, 6, 21);
        let times = sun_times(june, &AMSTERDAM);
        assert_time(times.sunrise, june, 3, 18);
        assert_time(times.sunset, june, 20, 6);
        let december = date(2024, 12, 21);
        let times = sun_times(december, &AMSTERDAM);
        assert_time(times.sunrise, december, 7, 48);
        assert_time(times.sunset, december, 15, 29);
        let equinox = date(2024, 3, 20);
        let sydney = Place {
            latitude: -33.87,
            longitude: 151.21,
        };
        let times = sun_times(equinox, &sydney);
        assert_time(times.sunrise, date(2024, 3, 19), 19, 59);
        assert_time(times.sunset, equinox, 8, 7);
        assert!(times.dawn < times.sunrise && times.sunset < times.dusk);
    }

    #[test]
    fn polar_day_and_night() {
        let summer = sun_times(date(2024, 6, 21), &TROMSO);
        assert_eq!((summer.polar, summer.sunrise), (Some(Polar::Day), None));
        let winter = sun_times(date(2024, 12, 21), &TROMSO);
        assert_eq!((winter.polar, winter.sunset), (Some(Polar::Night), None));
        assert!(winter.dawn.is_some(), "civil twilight still comes");

        let midnight_sun = sky(date(2024, 6, 21).days() * DAY + 82_000, &TROMSO);
        assert_eq!(midnight_sun.phase, Phase::Day);
        let (event, at) = midnight_sun.next_event.unwrap();
        assert_eq!(event, SunEvent::Sunset);
        assert_eq!(Date::from_unix(at, 7200).month, 7);
        let dark = sky(date(2024, 12, 21).days() * DAY, &TROMSO);
        assert!(dark.sun.is_none() && dark.moon.is_some());
        let (event, at) = dark.next_event.unwrap();
        assert_eq!(
            (event, Date::from_unix(at, 3600).month),
            (SunEvent::Sunrise, 1)
        );
    }

    #[test]
    fn a_day_in_order() {
        let start = date(2026, 12, 29).days() * DAY;
        let mut phases = Vec::new();
        for minute in 0..1440 {
            let sky = sky(start + minute * 60, &AMSTERDAM);
            if phases.last() != Some(&sky.phase) {
                phases.push(sky.phase);
            }
            assert_eq!(sky.sun.is_some(), sky.phase == Phase::Day);
        }
        assert_eq!(
            phases,
            [
                Phase::Night,
                Phase::Dawn,
                Phase::Day,
                Phase::Dusk,
                Phase::Night
            ]
        );
        let noon = sky(sun_times(date(2026, 12, 29), &AMSTERDAM).noon, &AMSTERDAM);
        let sun = noon.sun.unwrap();
        assert!((sun.across - 0.5).abs() < 0.01 && sun.altitude > 0.99);
    }

    #[test]
    fn moon_age() {
        // Full moon on 24 December 2026, new moon on 9 December 2026.
        let full = moon_cycle(date(2026, 12, 24).days() * DAY);
        let new = moon_cycle(date(2026, 12, 9).days() * DAY);
        assert!((full - 0.5).abs() < 0.04, "{full}");
        assert!(!(0.04..=0.96).contains(&new), "{new}");
    }

    #[test]
    fn every_place_and_time_has_a_sky() {
        let mut g = Gen::new(12);
        for _ in 0..1500 {
            let place = Place {
                latitude: g.below(181) as f64 - 90.0,
                longitude: g.below(361) as f64 - 180.0,
            };
            let now = g.below(4_000_000_000) as i64;
            let sky = sky(now, &place);
            let disc = sky.sun.or(sky.moon).unwrap();
            assert!((0.0..=1.0).contains(&disc.across) && (0.0..=1.0).contains(&disc.altitude));
            assert!(sky.next_event.is_none_or(|(_, at)| at > now));
            if place.latitude.abs() < 60.0 {
                let (_, at) = sky.next_event.unwrap();
                assert!(at - now < DAY, "{place:?} {now}");
            }
        }
    }
}
