//! Dates and times as text.

use super::Zone;

const DAY: i64 = 86_400;
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// A day in the Gregorian calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i64,
    /// 1 to 12.
    pub month: u8,
    /// 1 to 31.
    pub day: u8,
}

/// Days since 1 January 1970, counted in years that start in March.
pub(super) fn days_from_civil(year: i64, month: u8, day: u8) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_from_march = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

impl Date {
    pub fn from_unix(unix: i64, offset: i32) -> Self {
        Self::from_days(unix.saturating_add(i64::from(offset)).div_euclid(DAY))
    }

    pub fn from_days(days: i64) -> Self {
        let days = days + 719_468;
        let era = days.div_euclid(146_097);
        let day_of_era = days.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_from_march = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * month_from_march + 2) / 5 + 1) as u8;
        let month = ((month_from_march + 2) % 12 + 1) as u8;
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Self { year, month, day }
    }

    /// Days since 1 January 1970.
    pub fn days(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    pub fn weekday(self) -> &'static str {
        WEEKDAYS[(self.days() + 3).rem_euclid(7) as usize]
    }

    pub fn month_name(self) -> &'static str {
        MONTHS[usize::from(self.month - 1)]
    }
}

/// `Tuesday 29 December`, with the year when it is not the current one.
pub fn date_text(unix: i64, now: i64, zone: &Zone) -> String {
    let date = Date::from_unix(unix, zone.offset_at(unix));
    let text = format!("{} {} {}", date.weekday(), date.day, date.month_name());
    if date.year == Date::from_unix(now, zone.offset_at(now)).year {
        text
    } else {
        format!("{text} {}", date.year)
    }
}

/// Heading for a list grouped by day: `Today`, `Yesterday`, then the date.
pub fn day_label(unix: i64, now: i64, zone: &Zone) -> String {
    let day = |at: i64| Date::from_unix(at, zone.offset_at(at)).days();
    match day(now) - day(unix) {
        0 => "Today".to_string(),
        1 => "Yesterday".to_string(),
        -1 => "Tomorrow".to_string(),
        _ => date_text(unix, now, zone),
    }
}

/// `just now`, `5 minutes ago`, `in 2 hours`.
pub fn relative_time(unix: i64, now: i64) -> String {
    let distance = now.abs_diff(unix);
    if distance < 45 {
        return "just now".to_string();
    }
    const STEPS: [(u64, u64, &str); 6] = [
        (45 * 60, 60, "minute"),
        (22 * 3600, 3600, "hour"),
        (6 * 86_400 + 43_200, 86_400, "day"),
        (26 * 86_400, 604_800, "week"),
        (320 * 86_400, 2_629_746, "month"),
        (u64::MAX, 31_556_952, "year"),
    ];
    let (_, size, name) = STEPS
        .into_iter()
        .find(|step| distance < step.0)
        .unwrap_or(STEPS[5]);
    let count = (distance.saturating_add(size / 2) / size).max(1);
    let plural = if count == 1 { "" } else { "s" };
    if unix < now {
        format!("{count} {name}{plural} ago")
    } else {
        format!("in {count} {name}{plural}")
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Clock {
    #[default]
    H24,
    H12,
}

impl Clock {
    /// From a locale name such as `en_US.UTF-8`.
    pub fn from_locale(locale: &str) -> Self {
        const TWELVE: &[&str] = &[
            "AU", "BD", "CA", "CO", "EG", "IN", "JO", "KR", "MX", "MY", "NZ", "PH", "PK", "SA",
            "US",
        ];
        let name = locale.split(['.', '@']).next().unwrap_or_default();
        let (language, country) = name.split_once(['_', '-']).unwrap_or((name, ""));
        if TWELVE.contains(&country.to_ascii_uppercase().as_str()) && language != "fr" {
            Self::H12
        } else {
            Self::H24
        }
    }

    /// From `LC_ALL`, `LC_TIME` and `LANG`.
    pub fn system() -> Self {
        ["LC_ALL", "LC_TIME", "LANG"]
            .iter()
            .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
            .map_or(Self::H24, |locale| Self::from_locale(&locale))
    }

    /// `08:47` or `8:47 AM`.
    pub fn time_text(self, unix: i64, zone: &Zone) -> String {
        let local = unix.saturating_add(i64::from(zone.offset_at(unix)));
        let minutes = local.rem_euclid(DAY) / 60;
        let (hour, minute) = (minutes / 60, minutes % 60);
        match self {
            Self::H24 => format!("{hour:02}:{minute:02}"),
            Self::H12 => {
                let half = if hour < 12 { "AM" } else { "PM" };
                format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    // Tuesday 29 December 2026, 12:00 UTC.
    const NOW: i64 = 1_798_545_600;

    #[test]
    fn dates_round_trip() {
        let mut g = Gen::new(10);
        for _ in 0..20_000 {
            let days = (g.next() % 2_000_000) as i64 - 1_000_000;
            assert_eq!(Date::from_days(days).days(), days);
        }
        assert_eq!(
            Date::from_days(0),
            Date {
                year: 1970,
                month: 1,
                day: 1
            }
        );
        assert_eq!(
            days_from_civil(2024, 3, 1) - days_from_civil(2024, 2, 28),
            2
        );
    }

    #[test]
    fn labels() {
        let zone = Zone::fixed(3600);
        assert_eq!(day_label(NOW, NOW, &zone), "Today");
        assert_eq!(date_text(NOW, NOW, &zone), "Tuesday 29 December");
        assert_eq!(day_label(NOW - DAY, NOW, &zone), "Yesterday");
        assert_eq!(day_label(NOW + DAY, NOW, &zone), "Tomorrow");
        assert_eq!(
            day_label(NOW - 363 * DAY, NOW, &zone),
            "Wednesday 31 December 2025"
        );
        // 23:30 UTC on Monday is already Tuesday one hour east.
        assert_eq!(day_label(NOW - 45_000, NOW, &zone), "Today");
        assert_eq!(day_label(NOW - 45_000, NOW, &Zone::UTC), "Yesterday");
    }

    #[test]
    fn relative() {
        for (ago, text) in [
            (0, "just now"),
            (50, "1 minute ago"),
            (300, "5 minutes ago"),
            (3000, "1 hour ago"),
            (86_400, "1 day ago"),
            (14 * 86_400, "2 weeks ago"),
            (90 * 86_400, "3 months ago"),
            (800 * 86_400, "2 years ago"),
            (-7200, "in 2 hours"),
        ] {
            assert_eq!(relative_time(NOW - ago, NOW), text);
        }
        relative_time(i64::MIN, i64::MAX);
    }

    #[test]
    fn clocks() {
        assert_eq!(Clock::from_locale("en_US.UTF-8"), Clock::H12);
        for locale in ["nl_NL.UTF-8", "en_GB", "C", "", "fr_CA.UTF-8", "de_DE@euro"] {
            assert_eq!(Clock::from_locale(locale), Clock::H24, "{locale}");
        }
        assert_eq!(Clock::H24.time_text(NOW, &Zone::fixed(3600)), "13:00");
        assert_eq!(Clock::H12.time_text(NOW, &Zone::UTC), "12:00 PM");
        assert_eq!(Clock::H12.time_text(NOW - 43_200, &Zone::UTC), "12:00 AM");
    }
}
