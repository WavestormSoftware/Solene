//! Blocked requests per local day and site.

use crate::Area;
use crate::address::site_key;
use crate::db::{Db, lock};
use crate::time::{Calendar, now};
use rusqlite::{Connection, Result, params};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

/// Blocked requests per (day, host).
type Counts = HashMap<(String, String), u64>;

#[derive(Default)]
struct Totals {
    days: BTreeMap<String, HashMap<String, u64>>,
    all: u64,
}

pub struct Stats {
    db: Db,
    calendar: Arc<Calendar>,
    totals: Mutex<Totals>,
    /// Counts for the next write. Requests come in bursts, so all that arrive
    /// before the writer gets to it share one write.
    unwritten: Arc<Mutex<Counts>>,
}

impl Stats {
    pub(crate) fn load(db: Db, calendar: Arc<Calendar>, conn: &Connection) -> Result<Self> {
        let mut totals = Totals::default();
        let mut query = conn.prepare("SELECT day, host, count FROM blocked")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let count = row.get::<_, i64>(2)?.max(0) as u64;
            totals.all += count;
            let day = totals.days.entry(row.get(0)?).or_default();
            day.insert(row.get(1)?, count);
        }
        Ok(Self {
            db,
            calendar,
            totals: Mutex::new(totals),
            unwritten: Arc::default(),
        })
    }

    /// Count requests blocked on a page of `host`.
    pub fn add_blocked(&self, host: &str, count: u64) {
        if count == 0 {
            return;
        }
        let day = self.calendar.day(now()).date;
        let host = site_key(host);
        let mut totals = lock(&self.totals);
        totals.all += count;
        let hosts = totals.days.entry(day.clone()).or_default();
        *hosts.entry(host.clone()).or_default() += count;

        let mut unwritten = lock(&self.unwritten);
        let first = unwritten.is_empty();
        *unwritten.entry((day, host)).or_default() += count;
        drop(unwritten);
        if first {
            let unwritten = self.unwritten.clone();
            self.db.queue(move |conn| {
                let counts = std::mem::take(&mut *lock(&unwritten));
                let mut add = conn.prepare_cached(
                    "INSERT INTO blocked (day, host, count) VALUES (?1, ?2, ?3)
                     ON CONFLICT DO UPDATE SET count = count + excluded.count",
                )?;
                for ((day, host), count) in counts {
                    add.execute(params![day, host, count.cast_signed()])?;
                }
                Ok(())
            });
        }
        self.db.changed(Area::Stats);
    }

    pub fn total(&self) -> u64 {
        lock(&self.totals).all
    }

    pub fn today(&self) -> u64 {
        let day = self.calendar.day(now()).date;
        let totals = lock(&self.totals);
        totals
            .days
            .get(&day)
            .map_or(0, |hosts| hosts.values().sum())
    }

    /// The last `limit` days with blocked requests, newest first, as
    /// `YYYY-MM-DD` and count.
    pub fn days(&self, limit: usize) -> Vec<(String, u64)> {
        let totals = lock(&self.totals);
        let days = totals.days.iter().rev().take(limit);
        days.map(|(day, hosts)| (day.clone(), hosts.values().sum()))
            .collect()
    }

    /// All requests blocked on a site, for its panel.
    pub fn for_host(&self, host: &str) -> u64 {
        let host = site_key(host);
        let totals = lock(&self.totals);
        let days = totals.days.values();
        days.filter_map(|hosts| hosts.get(&host)).sum()
    }

    /// Days are the smallest unit: the day that contains `from` counts whole.
    fn first_day(&self, from: i64) -> String {
        if from <= 0 {
            String::new()
        } else {
            self.calendar.day(from).date
        }
    }

    pub(crate) fn count_since(&self, from: i64) -> usize {
        let first = self.first_day(from);
        let totals = lock(&self.totals);
        let days = totals.days.range(first..);
        days.map(|(_, hosts)| hosts.values().sum::<u64>() as usize)
            .sum()
    }

    pub(crate) fn clear_since(&self, from: i64) {
        let first = self.first_day(from);
        let mut totals = lock(&self.totals);
        let gone = totals.days.split_off(&first);
        totals.all -= gone.values().flat_map(HashMap::values).sum::<u64>();
        self.db.write(Area::Stats, move |conn| {
            conn.execute("DELETE FROM blocked WHERE day >= ?1", [first])
                .map(drop)
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::Store;
    use crate::test_dir::TestDir;

    #[test]
    fn counts_add_up_across_restarts() {
        let dir = TestDir::new();
        for round in 1..=2 {
            let store = Store::open(&dir);
            for _ in 0..500 {
                store.stats().add_blocked("www.a.org", 1);
                store.stats().add_blocked("b.org", 2);
            }
            assert_eq!(store.stats().total(), round * 1500);
        }
        let store = Store::open(&dir);
        assert_eq!(store.stats().for_host("a.org"), 1000);
        assert_eq!(
            store.stats().days(5).iter().map(|day| day.1).sum::<u64>(),
            3000
        );
        store.stats().clear_since(0);
        assert_eq!(store.stats().total(), 0);
        drop(store);
        assert_eq!(Store::open(&dir).stats().total(), 0);
    }
}
