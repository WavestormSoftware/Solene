//! Dates as forms write them: `2026-12-29`, `2026-W53`, `2026-12`, `11:04`,
//! `2026-12-29T11:04`. Only the Gregorian calendar, years 1 to 9999.

use solene_engine::DateInputKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Date {
    pub(super) year: i32,
    pub(super) month: u32,
    pub(super) day: u32,
}

pub(super) const MONTHS: [&str; 12] = [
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
/// From Monday.
pub(super) const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

pub(super) fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    pub(super) fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        let fits = (1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=days_in(year, month)).contains(&day);
        fits.then_some(Self { year, month, day })
    }

    /// Days since 1970-01-01.
    pub(super) fn number(self) -> i64 {
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let month = (i64::from(self.month) + 9) % 12;
        let in_year = (153 * month + 2) / 5 + i64::from(self.day) - 1;
        let era = year.div_euclid(400);
        let of_era = year.rem_euclid(400);
        era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + in_year - 719_468
    }

    pub(super) fn from_number(number: i64) -> Self {
        let z = number + 719_468;
        let era = z.div_euclid(146_097);
        let day = z.rem_euclid(146_097);
        let of_era = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
        let in_year = day - (365 * of_era + of_era / 4 - of_era / 100);
        let month = (5 * in_year + 2) / 153;
        let date = Self {
            year: (of_era + era * 400 + i64::from(month >= 10)) as i32,
            month: ((month + 2) % 12 + 1) as u32,
            day: (in_year - (153 * month + 2) / 5 + 1) as u32,
        };
        if date.year < 1 {
            Self {
                year: 1,
                month: 1,
                day: 1,
            }
        } else if date.year > 9999 {
            Self {
                year: 9999,
                month: 12,
                day: 31,
            }
        } else {
            date
        }
    }

    pub(super) fn plus_days(self, days: i64) -> Self {
        Self::from_number(self.number() + days)
    }

    /// The same day in another month, or the last one there is.
    pub(super) fn plus_months(self, months: i32) -> Self {
        let all = (self.year * 12 + self.month as i32 - 1 + months).clamp(12, 9999 * 12 + 11);
        let (year, month) = (all / 12, (all % 12) as u32 + 1);
        Self {
            year,
            month,
            day: self.day.min(days_in(year, month)),
        }
    }

    /// 0 is Monday.
    pub(super) fn weekday(self) -> u32 {
        (self.number() + 3).rem_euclid(7) as u32
    }

    /// The ISO week and the year it belongs to.
    pub(super) fn week(self) -> (i32, u32) {
        let thursday = self.plus_days(3 - i64::from(self.weekday()));
        let first = Self {
            year: thursday.year,
            month: 1,
            day: 1,
        };
        let week = (thursday.number() - first.number()) / 7 + 1;
        (thursday.year, week as u32)
    }

    /// The Monday of an ISO week.
    fn of_week(year: i32, week: u32) -> Option<Self> {
        let fourth = Self::new(year, 1, 4)?;
        let monday = fourth.plus_days(i64::from(week) * 7 - 7 - i64::from(fourth.weekday()));
        (monday.week() == (year, week)).then_some(monday)
    }

    pub(super) fn text(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// The first day that a month page shows.
    pub(super) fn page_start(self, week_start: u32) -> Self {
        let first = Self { day: 1, ..self };
        first.plus_days(-i64::from((first.weekday() + 7 - week_start) % 7))
    }
}

/// Minutes since midnight.
pub(super) type Minutes = u32;

pub(super) fn time_text(minutes: Minutes) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())?
}

fn parse_date(text: &str) -> Option<Date> {
    let mut parts = text.splitn(3, '-');
    Date::new(
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    )
}

fn parse_time(text: &str) -> Option<Minutes> {
    let mut parts = text.split(':');
    let (hour, minute): (u32, u32) = (number(parts.next()?)?, number(parts.next()?)?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

/// A value of a field. The parts that its kind doesn't have stay empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Moment {
    pub(super) date: Option<Date>,
    pub(super) time: Option<Minutes>,
}

pub(super) fn parse(kind: DateInputKind, text: &str) -> Moment {
    let text = text.trim();
    let date = |date| Moment { date, time: None };
    match kind {
        DateInputKind::Date => date(parse_date(text)),
        DateInputKind::Month => date(parse_date(&format!("{text}-01"))),
        DateInputKind::Week => date(
            text.split_once("-W")
                .and_then(|(year, week)| Date::of_week(number(year)?, number(week)?)),
        ),
        DateInputKind::Time => Moment {
            date: None,
            time: parse_time(text),
        },
        DateInputKind::DateTime => match text.split_once(['T', ' ']) {
            Some((day, time)) => Moment {
                date: parse_date(day),
                time: parse_time(time),
            },
            None => Moment::default(),
        },
    }
}

pub(super) fn format(kind: DateInputKind, date: Date, time: Minutes) -> String {
    match kind {
        DateInputKind::Date => date.text(),
        DateInputKind::Month => format!("{:04}-{:02}", date.year, date.month),
        DateInputKind::Week => {
            let (year, week) = date.week();
            format!("{year:04}-W{week:02}")
        }
        DateInputKind::Time => time_text(time),
        DateInputKind::DateTime => format!("{}T{}", date.text(), time_text(time)),
    }
}

/// Whether the field takes this value. `min` and `max` as the page wrote them;
/// a limit that can't be read is no limit.
pub(super) fn allowed(
    kind: DateInputKind,
    date: Date,
    time: Minutes,
    min: &str,
    max: &str,
) -> bool {
    let key = |moment: Moment| match kind {
        DateInputKind::Time => moment.time.map(i64::from),
        DateInputKind::DateTime => Some(moment.date?.number() * 1440 + i64::from(moment.time?)),
        DateInputKind::Month => moment
            .date
            .map(|d| i64::from(d.year) * 12 + i64::from(d.month)),
        DateInputKind::Week => moment.date.map(|d| d.number() - i64::from(d.weekday())),
        DateInputKind::Date => moment.date.map(Date::number),
    };
    let Some(value) = key(Moment {
        date: Some(date),
        time: Some(time),
    }) else {
        return false;
    };
    let (min, max) = (key(parse(kind, min)), key(parse(kind, max)));
    match (min, max) {
        // Times may run past midnight, as from 22:00 to 06:00.
        (Some(min), Some(max)) if kind == DateInputKind::Time && min > max => {
            value >= min || value <= max
        }
        _ => min.is_none_or(|min| value >= min) && max.is_none_or(|max| value <= max),
    }
}

/// `NL` of `nl_NL.UTF-8`.
pub(super) fn region(locale: &str) -> &str {
    let tag = locale.split(['.', '@']).next().unwrap_or("");
    tag.split(['_', '-']).nth(1).unwrap_or("")
}

/// The first day of the week where this locale comes from, 0 is Monday.
pub(super) fn week_start(locale: &str) -> u32 {
    let region = region(locale);
    const SUNDAY: &str = "AG AS AU BD BR BS BT BW BZ CA CN CO DM DO ET GT GU HK HN ID IL IN JM JP \
                          KE KH KR LA MH MM MO MT MX MZ NI NP PA PE PH PK PR PT PY SA SG SV TH TT \
                          TW UM US VE VI WS YE ZA ZW";
    const SATURDAY: &str = "AE AF BH DJ DZ EG IQ IR JO KW LY OM QA SD SY";
    let among = |list: &str| list.split_whitespace().any(|r| r == region);
    if among(SUNDAY) {
        6
    } else if among(SATURDAY) {
        5
    } else {
        0
    }
}

pub(super) fn system_locale() -> String {
    ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

/// The day and the minute it is now, here.
pub(super) fn now() -> (Date, Minutes) {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64);
    let local = rune::LocalTime::at(ms);
    let date = Date::new(local.year, local.month, local.day).unwrap_or_default();
    (date, local.hour * 60 + local.minute)
}

#[cfg(test)]
mod tests {
    use super::*;
    use DateInputKind as K;

    fn day(text: &str) -> Date {
        parse_date(text).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn days_count_there_and_back() {
        assert_eq!(day("1970-01-01").number(), 0);
        assert_eq!(day("2000-03-01").number(), 11_017);
        assert_eq!(day("2026-12-29").weekday(), 1);
        for number in (-700_000..2_900_000).step_by(997) {
            assert_eq!(Date::from_number(number).number(), number);
        }
        assert_eq!(day("9999-12-31").plus_days(5), day("9999-12-31"));
        assert_eq!(day("0001-01-01").plus_months(-1), day("0001-01-01"));
        assert_eq!(day("2024-01-31").plus_months(1), day("2024-02-29"));
        assert_eq!(day("2026-01-31").plus_months(-2), day("2025-11-30"));
    }

    #[test]
    fn iso_weeks_cross_the_year() {
        assert_eq!(day("2026-12-29").week(), (2026, 53));
        assert_eq!(day("2027-01-03").week(), (2026, 53));
        assert_eq!(day("2027-01-04").week(), (2027, 1));
        assert_eq!(day("2024-12-30").week(), (2025, 1));
        assert_eq!(parse(K::Week, "2026-W53").date, Some(day("2026-12-28")));
        assert_eq!(parse(K::Week, "2025-W53").date, None);
    }

    #[test]
    fn values_read_as_they_are_written() {
        for (kind, text) in [
            (K::Date, "2026-12-29"),
            (K::Month, "2026-12"),
            (K::Week, "2026-W01"),
            (K::Time, "09:05"),
            (K::DateTime, "2026-12-29T23:59"),
        ] {
            let read = parse(kind, text);
            let date = read.date.unwrap_or_default();
            assert_eq!(format(kind, date, read.time.unwrap_or(0)), text);
        }
        assert_eq!(parse(K::Time, "09:05:30.5").time, Some(545));
        for (kind, text) in [
            (K::Date, "2026-02-30"),
            (K::Date, "+2026-01-01"),
            (K::Date, ""),
            (K::Time, "24:00"),
            (K::DateTime, "2026-12-29"),
            (K::Week, "W12"),
        ] {
            assert_eq!(parse(kind, text), Moment::default(), "{text}");
        }
    }

    #[test]
    fn limits_hold_for_every_kind() {
        let ok = |kind, date: &str, time, min, max| allowed(kind, day(date), time, min, max);
        assert!(ok(K::Date, "2026-05-01", 0, "2026-05-01", "2026-05-02"));
        assert!(!ok(K::Date, "2026-05-03", 0, "2026-05-01", "2026-05-02"));
        assert!(ok(K::Date, "1999-01-01", 0, "nonsense", ""));
        assert!(ok(K::Month, "2026-05-31", 0, "2026-05", "2026-05"));
        assert!(ok(K::Week, "2026-12-31", 0, "2026-W53", "2026-W53"));
        assert!(!ok(K::Time, "2026-01-01", 700, "09:00", "11:00"));
        assert!(ok(K::Time, "2026-01-01", 10, "22:00", "06:00"));
        assert!(!ok(K::Time, "2026-01-01", 720, "22:00", "06:00"));
        let to = "2026-05-01T10:00";
        assert!(ok(K::DateTime, "2026-05-01", 600, "", to));
        assert!(!ok(K::DateTime, "2026-05-01", 601, "", to));
    }

    #[test]
    fn a_month_page_starts_where_the_week_does() {
        assert_eq!(week_start("nl_NL.UTF-8"), 0);
        assert_eq!(week_start("en_US.UTF-8"), 6);
        assert_eq!(week_start("ar-EG"), 5);
        assert_eq!(week_start("C"), 0);
        assert_eq!(day("2026-12-29").page_start(0), day("2026-11-30"));
        assert_eq!(day("2026-12-29").page_start(6), day("2026-11-29"));
    }
}
