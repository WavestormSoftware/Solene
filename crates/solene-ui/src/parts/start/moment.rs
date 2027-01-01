//! What time it is here, and what the page says about it.

use std::cell::OnceCell;

use solene_services::sun::{Clock, Place, Sky, SunEvent, Zone, date_text, sky};

/// Read once. Someone on a trip gets the new zone with the next start.
struct Here {
    place: Place,
    zone: Zone,
    clock: Clock,
}

#[derive(Default)]
pub(crate) struct Watch {
    here: OnceCell<Here>,
    /// Snapshots and tests stop the time.
    stopped: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Moment {
    pub now: i64,
    /// Counts the days. A new one starts at four in the morning, when few look.
    pub day: u32,
    pub sky: Sky,
    pub time: String,
    pub date: String,
    pub daylight: Option<String>,
    pub greeting: &'static str,
}

impl Watch {
    #[cfg(test)]
    pub(crate) fn stop(&mut self, now: i64, place: Place, zone: Zone) {
        self.stop_with(now, place, zone, Clock::H24);
    }

    pub(crate) fn stop_with(&mut self, now: i64, place: Place, zone: Zone, clock: Clock) {
        self.here = OnceCell::from(Here { place, zone, clock });
        self.stopped = Some(now);
    }

    /// Unix time in seconds; the store counts in milliseconds.
    pub(crate) fn now(&self) -> i64 {
        self.stopped.unwrap_or_else(|| solene_store::now() / 1000)
    }

    pub(crate) fn moment(&self) -> Moment {
        let here = self.here.get_or_init(|| Here {
            place: Place::system(),
            zone: Zone::system(),
            clock: Clock::system(),
        });
        let now = self.now();
        let sky = sky(now, &here.place);
        let local = now + i64::from(here.zone.offset_at(now));
        Moment {
            now,
            day: ((local - 4 * 3600) / 86_400).max(0) as u32,
            sky,
            time: here.clock.time_text(now, &here.zone),
            date: date_text(now, now, &here.zone),
            daylight: daylight(now, &sky, here),
            greeting: match local.rem_euclid(86_400) / 3600 {
                5..=11 => "Good morning",
                12..=17 => "Good afternoon",
                18..=22 => "Good evening",
                _ => "Good night",
            },
        }
    }
}

/// `Sunset in 1 h 20 min` while it is close, else when it comes.
fn daylight(now: i64, sky: &Sky, here: &Here) -> Option<String> {
    let (event, at) = sky.next_event?;
    let name = match event {
        SunEvent::Sunrise => "Sunrise",
        SunEvent::Sunset => "Sunset",
    };
    let minutes = (at - now + 59) / 60;
    Some(match minutes {
        ..=1 => format!("{name} now"),
        2..60 => format!("{name} in {minutes} min"),
        60..240 if minutes % 60 == 0 => format!("{name} in {} h", minutes / 60),
        60..240 => format!("{name} in {} h {} min", minutes / 60, minutes % 60),
        240..1440 => format!("{name} at {}", here.clock.time_text(at, &here.zone)),
        _ => format!("{name} on {}", date_text(at, now, &here.zone)),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_running_clock_counts_in_seconds() {
        let real = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let shown = super::Watch::default().moment().now;
        assert!(shown.abs_diff(real.cast_signed()) <= 2, "{shown} {real}");
    }
}
