//! Local time offsets from TZif files and POSIX `TZ` rules.

use super::calendar::{Date, days_from_civil};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    /// Offset before the first transition.
    first: i32,
    /// Unix seconds and the offset from then on, ascending.
    transitions: Vec<(i64, i32)>,
    /// Applies after the last transition.
    rule: Option<Rule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    standard: i32,
    summer: Option<Summer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Summer {
    offset: i32,
    start: Change,
    end: Change,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Change {
    day: ChangeDay,
    /// Local seconds after midnight, may lie outside the day.
    time: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeDay {
    /// 1 to 365, never counting 29 February.
    Julian(i64),
    /// 0 to 365, counting it.
    Ordinal(i64),
    /// Month, week (5 is the last) and weekday (0 is Sunday).
    Weekday(u8, i64, i64),
}

impl Zone {
    pub const UTC: Self = Self::fixed(0);

    pub const fn fixed(offset: i32) -> Self {
        Self {
            first: offset,
            transitions: Vec::new(),
            rule: None,
        }
    }

    /// Seconds east of UTC at a moment.
    pub fn offset_at(&self, unix: i64) -> i32 {
        let after = self.transitions.partition_point(|(at, _)| *at <= unix);
        if after == self.transitions.len()
            && let Some(rule) = &self.rule
        {
            return rule.offset_at(unix);
        }
        match after {
            0 => self.first,
            _ => self.transitions[after - 1].1,
        }
    }

    /// Reads a compiled zone file, versions 1 to 4.
    pub fn from_tzif(bytes: &[u8]) -> Option<Self> {
        let first = Header::read(bytes)?;
        if first.version == 0 {
            return first.zone(bytes, 4).map(|(zone, _)| zone);
        }
        let second = bytes.get(HEADER_LENGTH + first.body_length(4)?..)?;
        let header = Header::read(second)?;
        let (mut zone, end) = header.zone(second, 8)?;
        let footer = second.get(end..)?.strip_prefix(b"\n")?;
        let line = footer.split(|b| *b == b'\n').next()?;
        zone.rule = std::str::from_utf8(line).ok().and_then(Rule::parse);
        Some(zone)
    }

    /// Reads a rule such as `CET-1CEST,M3.5.0,M10.5.0/3`.
    pub fn from_posix(text: &str) -> Option<Self> {
        let rule = Rule::parse(text)?;
        Some(Self {
            first: rule.standard,
            transitions: Vec::new(),
            rule: Some(rule),
        })
    }

    /// Reads the zone in the registry of Windows: minutes to add to get UTC,
    /// and the two moments the clock changes, each as eight little-endian
    /// numbers: year, month, week, hour, minute, second, millisecond, weekday.
    pub fn from_windows(
        bias: i32,
        summer_bias: i32,
        standard_start: &[u8],
        summer_start: &[u8],
    ) -> Option<Self> {
        let change = |bytes: &[u8]| {
            let (numbers, _) = bytes.as_chunks::<2>();
            let numbers: Vec<u16> = numbers.iter().map(|two| u16::from_le_bytes(*two)).collect();
            let [0, month, week, hour, minute, _, _, weekday] = numbers[..] else {
                return None;
            };
            (month > 0).then(|| format!("M{month}.{week}.{weekday}/{hour}:{minute}"))
        };
        let clock = |minutes: i32| {
            let sign = if minutes < 0 { "-" } else { "" };
            format!("{sign}{}:{:02}", minutes.abs() / 60, minutes.abs() % 60)
        };
        let standard = format!("STD{}", clock(bias));
        Self::from_posix(&match (change(summer_start), change(standard_start)) {
            (Some(summer), Some(back)) => {
                format!("{standard}DST{},{summer},{back}", clock(bias + summer_bias))
            }
            _ => standard,
        })
    }

    /// Loads `Europe/Amsterdam` from the system's zone files.
    pub fn named(name: &str) -> Option<Self> {
        let path = Path::new(name);
        if name.is_empty() || !path.components().all(|c| matches!(c, Component::Normal(_))) {
            return None;
        }
        zoneinfo_dirs()
            .iter()
            .find_map(|dir| Self::from_tzif(&std::fs::read(dir.join(path)).ok()?))
    }

    /// The zone of this computer, UTC when nothing can be read.
    pub fn system() -> Self {
        let tz = std::env::var("TZ").ok();
        if let Some(tz) = tz.as_deref().map(|tz| tz.trim_start_matches(':'))
            && !tz.is_empty()
        {
            return Self::named(tz)
                .or_else(|| Self::from_posix(tz))
                .unwrap_or(Self::UTC);
        }
        #[cfg(windows)]
        let zone = crate::desktop::windows::zone();
        #[cfg(not(windows))]
        let zone = std::fs::read("/etc/localtime")
            .ok()
            .and_then(|bytes| Self::from_tzif(&bytes));
        zone.unwrap_or(Self::UTC)
    }
}

pub(super) fn zoneinfo_dirs() -> Vec<PathBuf> {
    let custom = std::env::var_os("TZDIR").map(PathBuf::from);
    let usual = ["/usr/share/zoneinfo", "/etc/zoneinfo", "/usr/lib/zoneinfo"];
    custom.into_iter().chain(usual.map(PathBuf::from)).collect()
}

const HEADER_LENGTH: usize = 44;

struct Header {
    version: u8,
    utc_flags: usize,
    standard_flags: usize,
    leaps: usize,
    times: usize,
    types: usize,
    names: usize,
}

fn number(bytes: &[u8]) -> i64 {
    let start = if bytes.first().is_some_and(|b| *b >= 0x80) {
        -1
    } else {
        0
    };
    bytes
        .iter()
        .fold(start, |value, byte| (value << 8) | i64::from(*byte))
}

impl Header {
    fn read(bytes: &[u8]) -> Option<Self> {
        let head = bytes.get(..HEADER_LENGTH)?;
        if !head.starts_with(b"TZif") {
            return None;
        }
        let count =
            |index: usize| usize::try_from(number(&head[20 + index * 4..24 + index * 4])).ok();
        Some(Self {
            version: head[4],
            utc_flags: count(0)?,
            standard_flags: count(1)?,
            leaps: count(2)?,
            times: count(3)?,
            types: count(4)?,
            names: count(5)?,
        })
    }

    fn body_length(&self, time_size: usize) -> Option<usize> {
        [
            (self.times, time_size + 1),
            (self.types, 6),
            (self.names, 1),
            (self.leaps, time_size + 4),
            (self.standard_flags, 1),
            (self.utc_flags, 1),
        ]
        .into_iter()
        .try_fold(0usize, |sum, (count, size)| {
            sum.checked_add(count.checked_mul(size)?)
        })
    }

    /// The zone and the offset of the byte behind its data block.
    fn zone(&self, bytes: &[u8], time_size: usize) -> Option<(Zone, usize)> {
        let end = HEADER_LENGTH.checked_add(self.body_length(time_size)?)?;
        let body = bytes.get(HEADER_LENGTH..end)?;
        let (times, body) = body.split_at(self.times * time_size);
        let (indexes, body) = body.split_at(self.times);
        let offset = |index: usize| -> Option<i32> {
            let entry = body
                .get(index * 6..index * 6 + 4)
                .filter(|_| index < self.types)?;
            let seconds = number(entry);
            (seconds.abs() < 26 * 3600).then_some(seconds as i32)
        };
        let transitions = times
            .chunks_exact(time_size)
            .zip(indexes)
            .map(|(time, index)| Some((number(time), offset(usize::from(*index))?)))
            .collect::<Option<Vec<_>>>()?;
        if !transitions.is_sorted_by_key(|(at, _)| *at) {
            return None;
        }
        let zone = Zone {
            first: offset(0)?,
            transitions,
            rule: None,
        };
        Some((zone, end))
    }
}

impl Rule {
    fn parse(text: &str) -> Option<Self> {
        let rest = skip_name(text.trim())?;
        let (west, rest) = take_time(rest)?;
        let standard = -west;
        if rest.is_empty() {
            return Some(Self {
                standard,
                summer: None,
            });
        }
        let rest = skip_name(rest)?;
        let (offset, rest) = if rest.starts_with(',') || rest.is_empty() {
            (standard + 3600, rest)
        } else {
            let (west, rest) = take_time(rest)?;
            (-west, rest)
        };
        let dates = rest.strip_prefix(',').unwrap_or("M3.2.0,M11.1.0");
        let (start, end) = dates.split_once(',')?;
        Some(Self {
            standard,
            summer: Some(Summer {
                offset,
                start: Change::parse(start)?,
                end: Change::parse(end)?,
            }),
        })
    }

    fn offset_at(&self, unix: i64) -> i32 {
        let Some(summer) = &self.summer else {
            return self.standard;
        };
        let year = Date::from_unix(unix, self.standard).year;
        let start = summer.start.seconds(year) - i64::from(self.standard);
        let end = summer.end.seconds(year) - i64::from(summer.offset);
        let is_summer = if start < end {
            (start..end).contains(&unix)
        } else {
            !(end..start).contains(&unix)
        };
        if is_summer {
            summer.offset
        } else {
            self.standard
        }
    }
}

fn skip_name(text: &str) -> Option<&str> {
    if let Some(quoted) = text.strip_prefix('<') {
        return quoted.split_once('>').map(|(_, rest)| rest);
    }
    let end = text
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    (end >= 3).then(|| &text[end..])
}

/// `[+-]hh[:mm[:ss]]` in seconds.
fn take_time(text: &str) -> Option<(i32, &str)> {
    let (sign, digits) = match text.as_bytes().first()? {
        b'-' => (-1, &text[1..]),
        b'+' => (1, &text[1..]),
        _ => (1, text),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit() && c != ':')
        .unwrap_or(digits.len());
    let mut seconds = 0;
    let mut scale = 3600;
    for part in digits[..end].split(':') {
        let value: i32 = part.parse().ok().filter(|value| *value <= 167)?;
        seconds += value * scale;
        scale /= 60;
    }
    Some((sign * seconds, &digits[end..]))
}

impl Change {
    fn parse(text: &str) -> Option<Self> {
        let (day, time) = match text.split_once('/') {
            Some((day, time)) => (day, take_time(time).filter(|(_, rest)| rest.is_empty())?.0),
            None => (text, 7200),
        };
        let day = if let Some(date) = day.strip_prefix('M') {
            let mut parts = date.split('.').map(|part| part.parse::<i64>().ok());
            let (month, week, weekday) = (parts.next()??, parts.next()??, parts.next()??);
            let valid =
                (1..=12).contains(&month) && (1..=5).contains(&week) && (0..=6).contains(&weekday);
            if !valid || parts.next().is_some() {
                return None;
            }
            ChangeDay::Weekday(month as u8, week, weekday)
        } else if let Some(day) = day.strip_prefix('J') {
            ChangeDay::Julian(day.parse().ok().filter(|d| (1..=365).contains(d))?)
        } else {
            ChangeDay::Ordinal(day.parse().ok().filter(|d| (0..=365).contains(d))?)
        };
        Some(Self { day, time })
    }

    /// Local seconds since the epoch in the given year.
    fn seconds(self, year: i64) -> i64 {
        let new_year = days_from_civil(year, 1, 1);
        let day = match self.day {
            ChangeDay::Ordinal(day) => new_year + day,
            ChangeDay::Julian(day) => {
                let leap = days_from_civil(year + 1, 1, 1) - new_year == 366;
                new_year + day - 1 + i64::from(leap && day >= 60)
            }
            ChangeDay::Weekday(month, week, weekday) => {
                let first = days_from_civil(year, month, 1);
                let first_weekday = (first + 4).rem_euclid(7);
                let day = first + (weekday - first_weekday).rem_euclid(7) + (week - 1) * 7;
                let next_month = if month == 12 {
                    days_from_civil(year + 1, 1, 1)
                } else {
                    days_from_civil(year, month + 1, 1)
                };
                if day >= next_month { day - 7 } else { day }
            }
        };
        day * 86_400 + i64::from(self.time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    /// A version 2 file with one transition and a footer.
    fn sample() -> Vec<u8> {
        let mut out = Vec::new();
        let header = |out: &mut Vec<u8>, times: u32, types: u32| {
            out.extend(b"TZif2");
            out.extend([0; 15]);
            for count in [0, 0, 0, times, types, 4] {
                out.extend(count.to_be_bytes());
            }
        };
        header(&mut out, 0, 1);
        out.extend([0, 0, 0, 0, 0, 0]);
        out.extend(b"UTC\0");
        header(&mut out, 1, 2);
        out.extend((-1000i64).to_be_bytes());
        out.push(1);
        out.extend(1180i32.to_be_bytes());
        out.extend([0, 0]);
        out.extend(3600i32.to_be_bytes());
        out.extend([0, 0]);
        out.extend(b"CET\0");
        out.extend(b"\nCET-1CEST,M3.5.0,M10.5.0/3\n");
        out
    }

    #[test]
    fn windows_registry_zone() {
        let start = |numbers: [u16; 8]| numbers.map(u16::to_le_bytes).concat();
        let amsterdam = Zone::from_windows(
            -60,
            -60,
            &start([0, 10, 5, 3, 0, 0, 0, 0]),
            &start([0, 3, 5, 2, 0, 0, 0, 0]),
        );
        assert_eq!(amsterdam, Zone::from_posix("STD-1DST-2,M3.5.0/2,M10.5.0/3"));
        let india = Zone::from_windows(-330, -60, &[0; 16], &[0; 16]).unwrap();
        assert_eq!(india.offset_at(0), 19_800);
    }

    #[test]
    fn posix_rules_change_at_the_right_second() {
        let zone = Zone::from_posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        // 29 March 2026 and 25 October 2026, 01:00 UTC.
        assert_eq!(zone.offset_at(1_774_746_000 - 1), 3600);
        assert_eq!(zone.offset_at(1_774_746_000), 7200);
        assert_eq!(zone.offset_at(1_792_890_000 - 1), 7200);
        assert_eq!(zone.offset_at(1_792_890_000), 3600);
        // Southern summer spans new year.
        let sydney = Zone::from_posix("AEST-10AEDT,M10.1.0,M4.1.0/3").unwrap();
        assert_eq!(sydney.offset_at(1_798_500_000), 11 * 3600);
        assert_eq!(sydney.offset_at(1_782_000_000), 10 * 3600);
        assert_eq!(
            Zone::from_posix("<+0545>-5:45").unwrap().offset_at(0),
            20_700
        );
        for bad in [
            "",
            "CE-1",
            "CET",
            "CET-1CEST,M13.1.0,M1.1.0",
            "<x",
            "CET-999",
        ] {
            assert_eq!(Zone::from_posix(bad), None, "{bad}");
        }
    }

    #[test]
    fn reads_zone_files() {
        let zone = Zone::from_tzif(&sample()).unwrap();
        assert_eq!(zone.offset_at(-2000), 1180);
        assert_eq!(zone.offset_at(-1000), 3600);
        assert_eq!(zone.offset_at(1_782_000_000), 7200);
        assert_eq!(Zone::named("../../etc/passwd"), None);
        assert_eq!(Zone::named("/etc/localtime"), None);
    }

    #[test]
    fn damaged_files_are_refused_quietly() {
        let good = sample();
        let mut g = Gen::new(9);
        for _ in 0..20_000 {
            let mut bytes = good.clone();
            for _ in 0..=g.below(3) {
                let at = g.below(bytes.len());
                bytes[at] = g.next() as u8;
            }
            bytes.truncate(g.below(good.len() + 1));
            if let Some(zone) = Zone::from_tzif(&bytes) {
                zone.offset_at(i64::from(g.next() as i32));
            }
            Zone::from_posix(&g.text(&["CET", "-1", ",", "M3.5.0", "J60", "/", "<", ">", "9"], 9));
        }
    }
}
