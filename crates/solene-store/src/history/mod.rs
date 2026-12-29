//! Visited pages. Everything is answered from memory; the database is read
//! once, in the background, right after the store opens.

mod index;

use crate::Area;
use crate::address::{clip, storable};
use crate::db::{Db, lock};
use crate::time::{Calendar, now};
use index::{Index, NewVisit};
use rusqlite::{Connection, Result, params};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

const MAX_TITLE: usize = 512;
/// Pages per step of a large import. Other threads can search in between.
const IMPORT_STEP: usize = 500;

/// How the user got to a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Link = 0,
    /// Typed or picked in the address bar. Counts most for ranking.
    Typed = 1,
    /// Redirects, reloads, form submissions.
    Other = 2,
}

impl Transition {
    fn weight(self) -> f64 {
        match self {
            Self::Typed => 4.0,
            Self::Link => 1.0,
            Self::Other => 0.5,
        }
    }

    fn from_db(value: i64) -> Self {
        match value {
            0 => Self::Link,
            1 => Self::Typed,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryPage {
    pub url: Arc<str>,
    pub title: Arc<str>,
    pub visits: u32,
    pub typed: u32,
    pub last_visit: i64,
    /// About one per recent visit by link; halves every 30 days.
    pub frecency: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryVisit {
    pub time: i64,
    pub url: Arc<str>,
    pub title: Arc<str>,
    pub transition: Transition,
}

/// Visits of one local day, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryDay {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub visits: Vec<HistoryVisit>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryDays {
    pub days: Vec<HistoryDay>,
    /// Pass as `before` for the next page; `None` at the end. That page may
    /// start with more visits of the last day of this one.
    pub next: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopSite {
    /// Host without `www.`.
    pub host: String,
    /// The most used page of the site.
    pub url: Arc<str>,
    pub title: Arc<str>,
    pub visits: u32,
    pub frecency: f64,
}

/// A visit from another browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedVisit {
    pub url: String,
    pub title: String,
    pub time: i64,
    pub transition: Transition,
}

type Change = Box<dyn FnOnce(&mut Index) + Send>;

#[derive(Default)]
struct State {
    index: Index,
    /// Changes made while the database is still being read.
    waiting: Option<Vec<Change>>,
}

struct Shared {
    state: Mutex<State>,
    loaded: Condvar,
}

/// Searching and recording never wait. Until the database is read, which
/// takes a moment after opening, `search`, `top_sites`, `page` and
/// `visited_count` see an empty history; `Area::History` changes when it is
/// there. Listing and deleting wait for it.
pub struct History {
    db: Db,
    calendar: Arc<Calendar>,
    shared: Arc<Shared>,
}

impl History {
    /// Also returns the loader, to run on the writer thread before any write.
    pub(crate) fn new(
        db: Db,
        calendar: Arc<Calendar>,
    ) -> (Self, impl FnOnce(&Connection) + Send + 'static) {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                index: Index::default(),
                waiting: Some(Vec::new()),
            }),
            loaded: Condvar::new(),
        });
        let history = Self {
            db: db.clone(),
            calendar,
            shared: shared.clone(),
        };
        let load = move |conn: &Connection| {
            let mut index = Index::default();
            match read_visits(conn) {
                Ok(visits) => {
                    index.add_visits(&visits);
                }
                Err(error) => db.report_sql(&error),
            }
            let mut state = lock(&shared.state);
            for change in state.waiting.take().unwrap_or_default() {
                change(&mut index);
            }
            state.index = index;
            shared.loaded.notify_all();
            db.changed(Area::History);
        };
        (history, load)
    }

    fn ready(&self) -> MutexGuard<'_, State> {
        let state = lock(&self.shared.state);
        let loading = |state: &mut State| state.waiting.is_some();
        let result = self.shared.loaded.wait_while(state, loading);
        result.unwrap_or_else(PoisonError::into_inner)
    }

    /// Record a page the user opened. Internal, inline and empty pages are
    /// ignored and a login in the URL is dropped.
    pub fn record_visit(&self, url: &str, title: &str, transition: Transition) {
        self.record_at(url, title, transition, now());
    }

    fn record_at(&self, url: &str, title: &str, transition: Transition, time: i64) {
        let Some(url) = storable(url) else {
            return;
        };
        let visit = NewVisit {
            url: url.into(),
            title: clean_title(title),
            time,
            kind: transition,
        };
        let row = visit.clone();
        self.change(
            move |index| {
                let visit = [visit];
                index.add_visits(&visit);
                if !visit[0].title.is_empty() {
                    index.set_title(&visit[0].url, &visit[0].title);
                }
            },
            move |conn| insert_visit(conn, &row, true),
        );
    }

    /// Set the title of a page that is already in the history.
    pub fn set_title(&self, url: &str, title: &str) {
        let title = clean_title(title);
        let Some(url) = storable(url).filter(|_| !title.is_empty()) else {
            return;
        };
        let known = self.page(&url).is_some_and(|page| page.title == title);
        if known {
            return;
        }
        let row = (url.clone(), title.clone());
        self.change(
            move |index| {
                index.set_title(&url, &title);
            },
            move |conn| {
                let mut update =
                    conn.prepare_cached("UPDATE urls SET title = ?2 WHERE url = ?1")?;
                update.execute(params![row.0, &*row.1]).map(drop)
            },
        );
    }

    fn change(
        &self,
        memory: impl FnOnce(&mut Index) + Send + 'static,
        disk: impl FnOnce(&Connection) -> Result<()> + Send + 'static,
    ) {
        let mut state = lock(&self.shared.state);
        match &mut state.waiting {
            Some(waiting) => waiting.push(Box::new(memory)),
            None => memory(&mut state.index),
        }
        self.db.write(Area::History, disk);
    }

    /// Pages for the address bar. Every word of `query` must start a word of
    /// the title, host or path. Pages whose address starts with the query come
    /// first; the rest is ordered by frecency. An empty query lists the most
    /// used pages.
    pub fn search(&self, query: &str, limit: usize) -> Vec<HistoryPage> {
        let state = lock(&self.shared.state);
        let index = &state.index;
        let now = now();
        let slots = index.search(query, limit).into_iter();
        slots
            .filter_map(|slot| Some(public_page(index.page(slot)?, index.frecency(slot, now))))
            .collect()
    }

    pub fn page(&self, url: &str) -> Option<HistoryPage> {
        let state = lock(&self.shared.state);
        let slot = state.index.slot_of(url)?;
        let page = state.index.page(slot)?;
        Some(public_page(page, state.index.frecency(slot, now())))
    }

    /// The most used sites, one entry per host.
    pub fn top_sites(&self, limit: usize) -> Vec<TopSite> {
        let state = lock(&self.shared.state);
        let index = &state.index;
        let now = now();
        let mut sites: Vec<(f64, &str, &[u32])> = index
            .hosts()
            .map(|(host, slots)| {
                let score = slots.iter().map(|slot| index.frecency(*slot, now)).sum();
                (score, host, slots)
            })
            .collect();
        sites.sort_by(|a, b| b.0.total_cmp(&a.0));
        let best = |slots: &[u32]| {
            let score = |slot: &u32| index.frecency(*slot, now);
            let best = slots.iter().max_by(|a, b| score(a).total_cmp(&score(b)))?;
            index.page(*best)
        };
        sites
            .into_iter()
            .take(limit)
            .filter_map(|(frecency, host, slots)| {
                let page = best(slots)?;
                Some(TopSite {
                    host: host.to_owned(),
                    url: page.url.clone(),
                    title: page.title.clone(),
                    visits: visit_sum(index, slots),
                    frecency,
                })
            })
            .collect()
    }

    /// Number of visits to a host, with and without `www.` taken together.
    pub fn visited_count(&self, host: &str) -> u32 {
        let state = lock(&self.shared.state);
        visit_sum(&state.index, state.index.host_slots(host))
    }

    /// One page of the history list: about `limit` visits older than `before`
    /// (`None` for the newest), optionally only those matching `query`.
    pub fn days(&self, query: &str, before: Option<i64>, limit: usize) -> HistoryDays {
        let state = self.ready();
        let index = &state.index;
        let mut result = HistoryDays::default();
        let mut count = 0;
        let mut last = i64::MAX;
        let mut day_start = i64::MAX;
        for visit in index.visits_before(query, before.unwrap_or(i64::MAX)) {
            // Visits with the same time stay on one page: the cursor is a time.
            if count >= limit && visit.time != last {
                result.next = Some(last);
                break;
            }
            let Some(page) = index.page(visit.slot) else {
                continue;
            };
            if visit.time < day_start {
                let day = self.calendar.day(visit.time);
                day_start = day.start;
                result.days.push(HistoryDay {
                    date: day.date,
                    visits: Vec::new(),
                });
            }
            if let Some(day) = result.days.last_mut() {
                day.visits.push(HistoryVisit {
                    time: visit.time,
                    url: page.url.clone(),
                    title: page.title.clone(),
                    transition: visit.kind,
                });
            }
            last = visit.time;
            count += 1;
        }
        result
    }

    /// Number of different pages.
    pub fn len(&self) -> usize {
        self.ready().index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Delete one visit from the history list.
    pub fn delete_visit(&self, url: &str, time: i64) -> usize {
        let mut state = self.ready();
        let Some(slot) = state.index.slot_of(url) else {
            return 0;
        };
        let removed = state
            .index
            .remove_visits(|visit| visit.time == time && visit.slot == slot);
        let url = url.to_owned();
        self.delete(removed, move |conn| {
            conn.execute(
                "DELETE FROM visits WHERE time = ?2
                 AND url_id = (SELECT id FROM urls WHERE url = ?1)",
                params![url, time],
            )?;
            delete_unvisited(conn)
        })
    }

    /// Delete a page with all its visits.
    pub fn delete_url(&self, url: &str) -> usize {
        let mut state = self.ready();
        let slots: Vec<u32> = state.index.slot_of(url).into_iter().collect();
        self.delete_pages(&mut state.index, &slots)
    }

    /// Delete every page of a host, with and without `www.`.
    pub fn delete_host(&self, host: &str) -> usize {
        let mut state = self.ready();
        let slots = state.index.host_slots(host).to_vec();
        self.delete_pages(&mut state.index, &slots)
    }

    fn delete_pages(&self, index: &mut Index, slots: &[u32]) -> usize {
        let pages = slots.iter().filter_map(|slot| index.page(*slot));
        let urls: Vec<Arc<str>> = pages.map(|page| page.url.clone()).collect();
        let removed = index.remove_visits(|visit| slots.binary_search(&visit.slot).is_ok());
        self.delete(removed, move |conn| {
            for url in &urls {
                conn.prepare_cached(
                    "DELETE FROM visits WHERE url_id = (SELECT id FROM urls WHERE url = ?1)",
                )?
                .execute([&**url])?;
                conn.prepare_cached("DELETE FROM urls WHERE url = ?1")?
                    .execute([&**url])?;
            }
            Ok(())
        })
    }

    /// Delete the visits with `from <= time < to`.
    pub fn delete_range(&self, from: i64, to: i64) -> usize {
        let mut state = self.ready();
        let removed = state
            .index
            .remove_visits(|visit| (from..to).contains(&visit.time));
        self.delete(removed, move |conn| {
            conn.execute(
                "DELETE FROM visits WHERE time >= ?1 AND time < ?2",
                params![from, to],
            )?;
            delete_unvisited(conn)
        })
    }

    pub fn delete_all(&self) -> usize {
        let mut state = self.ready();
        let removed = state.index.visits().len();
        state.index = Index::default();
        self.delete(removed, |conn| {
            conn.execute_batch("DELETE FROM visits; DELETE FROM urls;")
        })
    }

    fn delete(
        &self,
        removed: usize,
        op: impl FnOnce(&Connection) -> Result<()> + Send + 'static,
    ) -> usize {
        if removed > 0 {
            self.db.write(Area::History, op);
            self.db.scrub();
        }
        removed
    }

    pub(crate) fn count_since(&self, from: i64) -> usize {
        let state = self.ready();
        let visits = state.index.visits();
        visits.len() - visits.partition_point(|visit| visit.time < from)
    }

    /// Add visits from another browser. Visits that are already known are
    /// skipped, so a second import adds nothing. Returns the number added.
    /// Call this on a worker thread.
    pub fn import(&self, visits: Vec<ImportedVisit>) -> usize {
        let mut added = 0;
        for step in visits.chunks(IMPORT_STEP) {
            let rows: Vec<NewVisit> = step
                .iter()
                .filter_map(|visit| {
                    Some(NewVisit {
                        url: storable(&visit.url)?.into(),
                        title: clean_title(&visit.title),
                        time: visit.time,
                        kind: visit.transition,
                    })
                })
                .collect();
            let mut state = self.ready();
            let new = state.index.add_visits(&rows);
            if new > 0 {
                added += new;
                self.db.write(Area::History, move |conn| {
                    rows.iter()
                        .try_for_each(|visit| insert_visit(conn, visit, false))
                });
            }
        }
        added
    }
}

fn clean_title(title: &str) -> Arc<str> {
    clip(title.trim(), MAX_TITLE).into()
}

fn visit_sum(index: &Index, slots: &[u32]) -> u32 {
    let pages = slots.iter().filter_map(|slot| index.page(*slot));
    pages.map(|page| page.visits).sum()
}

fn public_page(page: &index::Page, frecency: f64) -> HistoryPage {
    HistoryPage {
        url: page.url.clone(),
        title: page.title.clone(),
        visits: page.visits,
        typed: page.typed,
        last_visit: page.last_visit,
        frecency,
    }
}

fn read_visits(conn: &Connection) -> Result<Vec<NewVisit>> {
    let mut urls = std::collections::HashMap::<i64, (Arc<str>, Arc<str>)>::new();
    let mut query = conn.prepare("SELECT id, url, title FROM urls")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        urls.insert(row.get(0)?, (row.get(1)?, row.get(2)?));
    }
    let mut visits = Vec::new();
    let mut query = conn.prepare("SELECT time, url_id, kind FROM visits ORDER BY time")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        if let Some((url, title)) = urls.get(&row.get(1)?) {
            visits.push(NewVisit {
                url: url.clone(),
                title: title.clone(),
                time: row.get(0)?,
                kind: Transition::from_db(row.get(2)?),
            });
        }
    }
    Ok(visits)
}

fn insert_visit(conn: &Connection, visit: &NewVisit, replace_title: bool) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO urls (url, title) VALUES (?1, ?2) ON CONFLICT (url) DO UPDATE
         SET title = excluded.title WHERE ?3 AND excluded.title <> ''",
    )?
    .execute(params![&*visit.url, &*visit.title, replace_title])?;
    conn.prepare_cached(
        "INSERT OR IGNORE INTO visits (time, url_id, kind)
         SELECT ?2, id, ?3 FROM urls WHERE url = ?1",
    )?
    .execute(params![&*visit.url, visit.time, visit.kind as i64])
    .map(drop)
}

fn delete_unvisited(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM urls WHERE NOT EXISTS (SELECT 1 FROM visits WHERE url_id = urls.id)",
        [],
    )
    .map(drop)
}

#[cfg(test)]
mod tests;
