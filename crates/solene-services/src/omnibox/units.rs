//! Unit conversion: `10 km in miles`, `72 °F to °C`, `5 ft 11 in in cm`.

use super::calc::{format_number, parse_number};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dimension {
    Length,
    Mass,
    Temperature,
    Volume,
    Speed,
    Data,
    Time,
}

struct Unit {
    /// The first name is shown in results. Case matters only when two units
    /// differ by case alone (`Mb` and `MB`).
    names: &'static [&'static str],
    dimension: Dimension,
    /// Size in the base unit of the dimension.
    factor: f64,
    /// Zero point in the base unit.
    offset: f64,
}

const fn unit(dimension: Dimension, factor: f64, names: &'static [&'static str]) -> Unit {
    Unit {
        names,
        dimension,
        factor,
        offset: 0.0,
    }
}

use Dimension::{Data, Length, Mass, Speed, Temperature, Time, Volume};

const UNITS: &[Unit] = &[
    unit(Length, 1.0, &["m", "meter", "meters", "metre", "metres"]),
    unit(
        Length,
        1e3,
        &["km", "kilometer", "kilometers", "kilometre", "kilometres"],
    ),
    unit(
        Length,
        1e-1,
        &["dm", "decimeter", "decimeters", "decimetre", "decimetres"],
    ),
    unit(
        Length,
        1e-2,
        &[
            "cm",
            "centimeter",
            "centimeters",
            "centimetre",
            "centimetres",
        ],
    ),
    unit(
        Length,
        1e-3,
        &[
            "mm",
            "millimeter",
            "millimeters",
            "millimetre",
            "millimetres",
        ],
    ),
    unit(
        Length,
        1e-6,
        &[
            "µm",
            "μm",
            "um",
            "micron",
            "microns",
            "micrometer",
            "micrometers",
        ],
    ),
    unit(
        Length,
        1e-9,
        &["nm", "nanometer", "nanometers", "nanometre", "nanometres"],
    ),
    unit(Length, 0.0254, &["in", "inch", "inches", "\"", "″"]),
    unit(Length, 0.3048, &["ft", "foot", "feet", "'", "′"]),
    unit(Length, 0.9144, &["yd", "yard", "yards"]),
    unit(Length, 1609.344, &["mi", "mile", "miles"]),
    unit(Length, 1852.0, &["nmi", "nautical mile", "nautical miles"]),
    unit(
        Length,
        9.460_730_472_580_8e15,
        &["ly", "light year", "light years"],
    ),
    unit(Mass, 1.0, &["kg", "kilogram", "kilograms", "kilo", "kilos"]),
    unit(Mass, 1e-3, &["g", "gram", "grams"]),
    unit(Mass, 1e-6, &["mg", "milligram", "milligrams"]),
    unit(Mass, 1e-9, &["µg", "μg", "ug", "microgram", "micrograms"]),
    unit(
        Mass,
        1e3,
        &["t", "tonne", "tonnes", "metric ton", "metric tons"],
    ),
    unit(
        Mass,
        907.184_74,
        &["ton", "tons", "short ton", "short tons"],
    ),
    unit(Mass, 0.453_592_37, &["lb", "lbs", "pound", "pounds"]),
    unit(Mass, 0.028_349_523_125, &["oz", "ounce", "ounces"]),
    unit(Mass, 6.350_293_18, &["st", "stone", "stones"]),
    Unit {
        names: &["K", "kelvin"],
        dimension: Temperature,
        factor: 1.0,
        offset: 0.0,
    },
    Unit {
        names: &["°C", "C", "celsius", "degrees celsius"],
        dimension: Temperature,
        factor: 1.0,
        offset: 273.15,
    },
    Unit {
        names: &["°F", "F", "fahrenheit", "degrees fahrenheit"],
        dimension: Temperature,
        factor: 5.0 / 9.0,
        offset: 459.67 * 5.0 / 9.0,
    },
    unit(Volume, 1.0, &["l", "liter", "liters", "litre", "litres"]),
    unit(
        Volume,
        1e-1,
        &["dl", "deciliter", "deciliters", "decilitre", "decilitres"],
    ),
    unit(
        Volume,
        1e-2,
        &[
            "cl",
            "centiliter",
            "centiliters",
            "centilitre",
            "centilitres",
        ],
    ),
    unit(
        Volume,
        1e-3,
        &[
            "ml",
            "milliliter",
            "milliliters",
            "millilitre",
            "millilitres",
            "cc",
            "cm³",
            "cm3",
        ],
    ),
    unit(
        Volume,
        1e3,
        &[
            "m³",
            "m3",
            "cubic meter",
            "cubic meters",
            "cubic metre",
            "cubic metres",
        ],
    ),
    unit(
        Volume,
        28.316_846_592,
        &["ft³", "ft3", "cubic foot", "cubic feet"],
    ),
    unit(
        Volume,
        3.785_411_784,
        &["gal", "gallon", "gallons", "us gallon", "us gallons"],
    ),
    unit(
        Volume,
        4.546_09,
        &[
            "uk gal",
            "uk gallon",
            "uk gallons",
            "imperial gallon",
            "imperial gallons",
        ],
    ),
    unit(Volume, 0.946_352_946, &["qt", "quart", "quarts"]),
    unit(
        Volume,
        0.473_176_473,
        &["pt", "pint", "pints", "us pint", "us pints"],
    ),
    unit(
        Volume,
        0.568_261_25,
        &[
            "uk pt",
            "uk pint",
            "uk pints",
            "imperial pint",
            "imperial pints",
        ],
    ),
    unit(Volume, 0.236_588_236_5, &["cup", "cups"]),
    unit(
        Volume,
        0.029_573_529_562_5,
        &["fl oz", "floz", "fluid ounce", "fluid ounces"],
    ),
    unit(
        Volume,
        0.014_786_764_781_25,
        &["tbsp", "tablespoon", "tablespoons"],
    ),
    unit(
        Volume,
        0.004_928_921_593_75,
        &["tsp", "teaspoon", "teaspoons"],
    ),
    unit(
        Speed,
        1.0,
        &["m/s", "mps", "meters per second", "metres per second"],
    ),
    unit(
        Speed,
        1.0 / 3.6,
        &[
            "km/h",
            "kmh",
            "kph",
            "km/u",
            "kilometers per hour",
            "kilometres per hour",
        ],
    ),
    unit(Speed, 0.447_04, &["mph", "miles per hour"]),
    unit(Speed, 0.3048, &["ft/s", "fps", "feet per second"]),
    unit(Speed, 1852.0 / 3600.0, &["kn", "knot", "knots", "kt"]),
    unit(Data, 1.0, &["B", "byte", "bytes"]),
    unit(Data, 1e3, &["kB", "kilobyte", "kilobytes"]),
    unit(Data, 1e6, &["MB", "megabyte", "megabytes"]),
    unit(Data, 1e9, &["GB", "gigabyte", "gigabytes"]),
    unit(Data, 1e12, &["TB", "terabyte", "terabytes"]),
    unit(Data, 1e15, &["PB", "petabyte", "petabytes"]),
    unit(Data, 1024.0, &["KiB", "kibibyte", "kibibytes"]),
    unit(Data, 1_048_576.0, &["MiB", "mebibyte", "mebibytes"]),
    unit(Data, 1_073_741_824.0, &["GiB", "gibibyte", "gibibytes"]),
    unit(Data, 1_099_511_627_776.0, &["TiB", "tebibyte", "tebibytes"]),
    unit(Data, 0.125, &["bit", "bits"]),
    unit(Data, 125.0, &["kbit", "kilobit", "kilobits"]),
    unit(Data, 125e3, &["Mbit", "Mb", "megabit", "megabits"]),
    unit(Data, 125e6, &["Gbit", "Gb", "gigabit", "gigabits"]),
    unit(Time, 1.0, &["s", "sec", "secs", "second", "seconds"]),
    unit(Time, 1e-3, &["ms", "millisecond", "milliseconds"]),
    unit(Time, 60.0, &["min", "mins", "minute", "minutes"]),
    unit(Time, 3600.0, &["h", "hr", "hrs", "hour", "hours"]),
    unit(Time, 86_400.0, &["days", "d", "day"]),
    unit(Time, 604_800.0, &["weeks", "wk", "week"]),
    unit(Time, 2_629_746.0, &["months", "month"]),
    unit(Time, 31_556_952.0, &["years", "yr", "yrs", "year"]),
];

fn find_unit(name: &str) -> Option<&'static Unit> {
    let name = name.trim();
    let exact = UNITS.iter().find(|unit| unit.names.contains(&name));
    exact.or_else(|| {
        let lower = name.to_lowercase();
        // Lowercase `mb` means megabytes far more often than megabits, so the
        // byte units, listed first, win.
        UNITS
            .iter()
            .find(|unit| unit.names.iter().any(|n| n.to_lowercase() == lower))
    })
}

fn parse_quantity(text: &str) -> Option<f64> {
    if let Some((top, bottom)) = text.split_once('/') {
        return Some(parse_number(top.trim())? / parse_number(bottom.trim())?);
    }
    match text.strip_prefix(['-', '−']) {
        Some(positive) => Some(-parse_number(positive.trim())?),
        None => parse_number(text),
    }
}

/// `5 ft 11 in` as pairs of number and unit.
fn parse_amount(text: &str) -> Option<(f64, Dimension)> {
    let is_number = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '/' | '-' | '−');
    let mut rest = text.trim();
    let mut total = 0.0;
    let mut dimension = None;
    let mut pairs = 0;
    while !rest.is_empty() {
        let unit_start = rest.find(|c: char| !is_number(c) && c != ' ')?;
        let quantity = parse_quantity(rest[..unit_start].trim())?;
        let tail = &rest[unit_start..];
        // A slash belongs to units such as km/h, a digit starts the next pair
        // unless it ends a unit such as m3.
        let unit_end = tail
            .char_indices()
            .find(|(at, c)| c.is_ascii_digit() && tail[..*at].ends_with(' '))
            .map_or(tail.len(), |(at, _)| at);
        let unit = find_unit(&tail[..unit_end])?;
        if *dimension.get_or_insert(unit.dimension) != unit.dimension {
            return None;
        }
        pairs += 1;
        if pairs > 1 && (unit.dimension == Temperature || quantity < 0.0) {
            return None;
        }
        total += quantity * unit.factor + unit.offset;
        rest = tail[unit_end..].trim();
    }
    Some((total, dimension?))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Conversion {
    pub value: f64,
    pub unit: &'static str,
}

impl Conversion {
    pub fn text(&self) -> String {
        format!("{} {}", format_number(self.value, 6), self.unit)
    }
}

pub fn convert(input: &str) -> Option<Conversion> {
    if input.len() > 128 {
        return None;
    }
    let input = input.trim().trim_end_matches(['=', '?']).trim();
    let input = match input.get(..8) {
        Some(verb) if verb.eq_ignore_ascii_case("convert ") => &input[8..],
        _ => input,
    };
    // Try the last separator first: `in` is also a unit.
    let lower = input.to_ascii_lowercase();
    const SEPARATORS: [&str; 6] = [" to ", " in ", " as ", "→", "->", "="];
    let mut splits = (0..lower.len()).rev().filter_map(|at| {
        let tail = lower.get(at..)?;
        let separator = SEPARATORS.iter().find(|sep| tail.starts_with(**sep))?;
        Some((at, separator.len()))
    });
    splits.find_map(|(at, length)| {
        let target = find_unit(&input[at + length..])?;
        let (base, dimension) = parse_amount(&input[..at])?;
        let value = (base - target.offset) / target.factor;
        (dimension == target.dimension && value.is_finite()).then_some(Conversion {
            value,
            unit: target.names[0],
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    #[test]
    fn converts() {
        for (input, expected) in [
            ("10 km in miles", "6.21371 mi"),
            ("10km to mi", "6.21371 mi"),
            ("convert 1 mile to km", "1.60934 km"),
            ("72 °F to °C", "22.2222 °C"),
            ("72f in c", "22.2222 °C"),
            ("-40 C to F", "-40 °F"),
            ("0 K in celsius", "-273.15 °C"),
            ("5 ft 11 in in cm", "180.34 cm"),
            ("6 in in cm", "15.24 cm"),
            ("1/2 cup to ml", "118.294 ml"),
            ("1,5 l in cl", "150 cl"),
            ("100 km/h to mph", "62.1371 mph"),
            ("1 GiB to MB", "1073.74 MB"),
            ("8 Mb to MB", "1 MB"),
            ("8 mb to kb", "8000 kB"),
            ("2 weeks in hours", "336 h"),
            ("1 uk pint to ml", "568.261 ml"),
            ("2 m3 in liters", "2000 l"),
            ("70 kg → lbs", "154.324 lb"),
            ("3 hours 30 min in minutes", "210 min"),
        ] {
            assert_eq!(
                convert(input).map(|c| c.text()).as_deref(),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn ordinary_phrases_are_left_alone() {
        for input in [
            "how to cook rice",
            "10 km",
            "km to miles",
            "10 km to kg",
            "made in china",
            "10 euro to dollar",
            "5 things to do in paris",
            "",
        ] {
            assert_eq!(convert(input), None, "{input}");
        }
    }

    #[test]
    fn unit_names_are_unique_and_junk_is_safe() {
        let mut names: Vec<_> = UNITS.iter().flat_map(|u| u.names).collect();
        names.sort();
        assert!(names.windows(2).all(|pair| pair[0] != pair[1]));
        let mut g = Gen::new(4);
        for _ in 0..10_000 {
            convert(&g.text(
                &[
                    "1", ".", "km", " to ", " in ", "/", "-", "in", "°", " ", "m3",
                ],
                10,
            ));
        }
    }
}
