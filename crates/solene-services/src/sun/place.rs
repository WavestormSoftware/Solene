//! A rough location from the time zone. Nothing is looked up online.

use super::Zone;
use super::zone::zoneinfo_dirs;
use std::path::Path;

/// Main city of every zone, from the public domain tz database.
const ZONES: &str = include_str!("zones.txt");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Degrees north.
    pub latitude: f64,
    /// Degrees east.
    pub longitude: f64,
}

/// The zone name from the three places Linux keeps it, best first.
pub fn zone_name(
    tz: Option<&str>,
    localtime_link: Option<&Path>,
    etc_timezone: Option<&str>,
) -> Option<String> {
    let known = |name: &str| {
        let name = name.trim().trim_start_matches(':');
        let name = name.rsplit_once("zoneinfo/").map_or(name, |(_, name)| name);
        let name = name
            .strip_prefix("posix/")
            .or_else(|| name.strip_prefix("right/"))
            .unwrap_or(name);
        let valid = !name.is_empty()
            && !name.starts_with('/')
            && !name.contains("..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_-+".contains(&b));
        valid.then(|| name.to_string())
    };
    tz.and_then(known)
        .or_else(|| {
            localtime_link
                .and_then(Path::to_str)
                .filter(|p| p.contains("zoneinfo/"))
                .and_then(known)
        })
        .or_else(|| etc_timezone.and_then(known))
}

pub fn system_zone_name() -> Option<String> {
    let tz = std::env::var("TZ").ok().filter(|tz| !tz.is_empty());
    let link = std::fs::canonicalize("/etc/localtime").ok();
    let direct = std::fs::read_link("/etc/localtime").ok();
    let file = std::fs::read_to_string("/etc/timezone").ok();
    // The direct link keeps `Europe/Amsterdam` where the resolved path may
    // already be another city of the same zone.
    zone_name(
        tz.as_deref(),
        direct.as_deref().or(link.as_deref()),
        file.as_deref(),
    )
}

impl Place {
    /// Looks a zone up in the text of a `zone1970.tab` or `zone.tab`.
    pub fn from_zone_tab(table: &str, zone: &str) -> Option<Self> {
        table
            .lines()
            .filter(|line| !line.starts_with('#'))
            .find_map(|line| {
                let mut columns = line.split('\t').skip(1);
                let coordinates = columns.next()?;
                (columns.next()?.trim() == zone).then(|| parse_iso6709(coordinates))?
            })
    }

    /// Looks a zone up in the table that ships with Solene.
    pub fn from_zone_name(zone: &str) -> Option<Self> {
        ZONES.lines().find_map(|line| {
            let mut columns = line.split(' ');
            if columns.next()? != zone {
                return None;
            }
            Some(Self {
                latitude: columns.next()?.parse().ok()?,
                longitude: columns.next()?.parse().ok()?,
            })
        })
    }

    /// When only the clock is known: the middle of the zone, at 45° north.
    pub fn from_offset(standard_offset: i32) -> Self {
        Self {
            latitude: 45.0,
            longitude: f64::from(standard_offset.clamp(-43_200, 50_400)) / 240.0,
        }
    }

    pub fn system() -> Self {
        let name = system_zone_name();
        let from_files = |name: &str| {
            zoneinfo_dirs().iter().find_map(|dir| {
                ["zone1970.tab", "zone.tab"].iter().find_map(|file| {
                    let table = std::fs::read_to_string(dir.join(file)).ok()?;
                    Self::from_zone_tab(&table, name)
                })
            })
        };
        name.as_deref()
            .and_then(|name| from_files(name).or_else(|| Self::from_zone_name(name)))
            // 1 January is standard time in the north.
            .unwrap_or_else(|| Self::from_offset(Zone::system().offset_at(1_767_225_600)))
    }
}

/// `±DDMM±DDDMM` or `±DDMMSS±DDDMMSS`.
fn parse_iso6709(text: &str) -> Option<Place> {
    let split = 1 + text.get(1..)?.find(['+', '-'])?;
    let angle = |part: &str, degree_digits: usize, limit: f64| -> Option<f64> {
        let (sign, digits) = part.split_at_checked(1)?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let number = |from: usize, to: usize| digits.get(from..to)?.parse::<f64>().ok();
        let mut value =
            number(0, degree_digits)? + number(degree_digits, degree_digits + 2)? / 60.0;
        if digits.len() == degree_digits + 4 {
            value += number(degree_digits + 2, degree_digits + 4)? / 3600.0;
        } else if digits.len() != degree_digits + 2 {
            return None;
        }
        let value = if sign == "-" { -value } else { value };
        (value.abs() <= limit).then_some(value)
    };
    Some(Place {
        latitude: angle(&text[..split], 2, 90.0)?,
        longitude: angle(&text[split..], 3, 180.0)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    #[test]
    fn finds_the_zone_name() {
        let link = Path::new("/usr/share/zoneinfo/Europe/Amsterdam");
        let name = |tz, link, file| zone_name(tz, link, file);
        assert_eq!(
            name(None, Some(link), None).as_deref(),
            Some("Europe/Amsterdam")
        );
        assert_eq!(
            name(Some(":Asia/Tokyo"), Some(link), None).as_deref(),
            Some("Asia/Tokyo")
        );
        assert_eq!(
            name(None, Some(Path::new("/etc/x")), Some("UTC\n")).as_deref(),
            Some("UTC")
        );
        assert_eq!(
            name(Some("CET-1CEST,M3.5.0,M10.5.0/3"), Some(link), None).as_deref(),
            Some("Europe/Amsterdam")
        );
        assert_eq!(name(None, None, Some("../../x")), None);
    }

    #[test]
    fn coordinates() {
        let table = "# comment\nNL,BE\t+5250+00420\tEurope/Brussels\nAQ\t-690022+0393524\tAntarctica/Syowa\tnote\n";
        let syowa = Place::from_zone_tab(table, "Antarctica/Syowa").unwrap();
        assert!((syowa.latitude + 69.0061).abs() < 1e-3 && (syowa.longitude - 39.59).abs() < 1e-3);
        assert_eq!(Place::from_zone_tab(table, "Europe/Amsterdam"), None);
        let amsterdam = Place::from_zone_name("Europe/Amsterdam").unwrap();
        assert!((amsterdam.latitude - 52.37).abs() < 0.1);
        assert_eq!(Place::from_offset(3600).longitude, 15.0);
    }

    #[test]
    fn embedded_table_is_complete_and_valid() {
        assert!(ZONES.lines().count() > 400);
        for line in ZONES.lines() {
            let name = line.split(' ').next().unwrap();
            let place = Place::from_zone_name(name).unwrap();
            assert!(
                place.latitude.abs() <= 90.0 && place.longitude.abs() <= 180.0,
                "{line}"
            );
        }
    }

    #[test]
    fn junk_is_safe() {
        let mut g = Gen::new(11);
        for _ in 0..5000 {
            parse_iso6709(&g.text(&["+", "-", "52", "004", "é", "1"], 8));
        }
    }
}
