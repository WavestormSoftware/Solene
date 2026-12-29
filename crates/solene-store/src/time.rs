//! Clock, ids and local calendar days. All times are Unix milliseconds.

use crate::db::lock;
use rusqlite::{Connection, Result};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static LAST_ID: AtomicI64 = AtomicI64::new(0);

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// A new row id: increasing within the process and, being based on the clock,
/// not reused after a restart.
pub(crate) fn new_id() -> i64 {
    let floor = now() * 1000;
    let next = |last: i64| Some(floor.max(last + 1));
    match LAST_ID.try_update(Ordering::Relaxed, Ordering::Relaxed, next) {
        Ok(last) | Err(last) => floor.max(last + 1),
    }
}

/// One day in local time. `end` is the start of the next day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDay {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub start: i64,
    pub end: i64,
}

/// Local days, taken from the C library through SQLite's date functions.
pub(crate) struct Calendar(Mutex<(Connection, Option<LocalDay>)>);

impl Calendar {
    pub fn new() -> Result<Self> {
        Ok(Self(Mutex::new((Connection::open_in_memory()?, None))))
    }

    pub fn day(&self, time: i64) -> LocalDay {
        let mut guard = lock(&self.0);
        let (conn, last) = &mut *guard;
        if let Some(day) = last
            && (day.start..day.end).contains(&time)
        {
            return day.clone();
        }
        let day = local_day(conn, time).unwrap_or_else(|_| {
            let start = time - time.rem_euclid(86_400_000);
            LocalDay {
                date: String::new(),
                start,
                end: start + 86_400_000,
            }
        });
        *last = Some(day.clone());
        day
    }
}

/// The limits are found by looking for the seconds at which the date changes.
/// Midnight itself does not work: with some clock changes it does not exist.
fn local_day(conn: &Connection, time: i64) -> Result<LocalDay> {
    let mut query = conn.prepare_cached("SELECT date(?1, 'unixepoch', 'localtime')")?;
    let mut date_at = |second: i64| query.query_row([second], |row| row.get::<_, String>(0));
    let second = time.div_euclid(1000);
    let date = date_at(second)?;
    // The first second in `low..=high` for which `reached` holds.
    let mut first = |mut low: i64, mut high: i64, reached: &dyn Fn(&str) -> bool| {
        while low < high {
            let middle = low + (high - low) / 2;
            if reached(&date_at(middle)?) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        Ok::<_, rusqlite::Error>(low * 1000)
    };
    const LONGEST_DAY: i64 = 30 * 3600;
    let start = first(second - LONGEST_DAY, second, &|day| day >= &*date)?;
    let end = first(second + 1, second + LONGEST_DAY, &|day| day > &*date)?;
    Ok(LocalDay { date, start, end })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_adjacent_and_contain_their_times() {
        let calendar = Calendar::new().unwrap();
        let mut day = calendar.day(1_767_000_000_000);
        for _ in 0..400 {
            let next = calendar.day(day.end);
            assert_eq!(next.start, day.end);
            assert!(next.date > day.date, "{next:?} after {day:?}");
            let hours = (next.end - next.start) / 3_600_000;
            assert!((22..=26).contains(&hours), "{next:?}");
            assert_eq!(calendar.day(next.end - 1), next);
            day = next;
        }
    }

    #[test]
    fn ids_never_repeat() {
        let ids: Vec<i64> = (0..5000).map(|_| new_id()).collect();
        assert!(ids.is_sorted_by(|a, b| a < b));
    }
}
