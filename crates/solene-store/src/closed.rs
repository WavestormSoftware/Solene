//! Recently closed tabs and windows.

use crate::Area;
use crate::db::{Db, lock};
use crate::session::{CLOSED, SessionTab, SessionWindow, read_geometry, read_splits, write_splits};
use crate::time::{new_id, now};
use rusqlite::{Connection, Result, params};
use std::sync::Mutex;

const KEEP: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub enum ClosedItem {
    /// A tab with the window and place it had.
    Tab {
        tab: SessionTab,
        window: u64,
        index: usize,
    },
    Window(SessionWindow),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClosedEntry {
    pub id: i64,
    pub time: i64,
    pub item: ClosedItem,
}

pub struct Closed {
    db: Db,
    /// Oldest first.
    list: Mutex<Vec<ClosedEntry>>,
}

impl Closed {
    pub(crate) fn load(db: Db, conn: &Connection) -> Result<Self> {
        let list = conn
            .prepare(
                "SELECT id, time, kind, window, active, x, y, width, height, maximized,
                        splits
                 FROM closed ORDER BY id",
            )?
            .query_map([], |row| {
                let id = row.get(0)?;
                let mut tabs = CLOSED.read(conn, id)?;
                let window = row.get::<_, i64>(3)?.cast_unsigned();
                let index = row.get::<_, i64>(4)?.max(0) as usize;
                let item = if row.get::<_, i64>(2)? == 0 && !tabs.is_empty() {
                    ClosedItem::Tab {
                        tab: tabs.swap_remove(0),
                        window,
                        index,
                    }
                } else {
                    ClosedItem::Window(SessionWindow {
                        id: window,
                        geometry: read_geometry(row, 5)?,
                        active: index,
                        tabs,
                        splits: read_splits(&row.get::<_, String>(10)?),
                    })
                };
                let time = row.get(1)?;
                Ok(ClosedEntry { id, time, item })
            })?
            .collect::<Result<_>>()?;
        Ok(Self {
            db,
            list: Mutex::new(list),
        })
    }

    /// Newest first.
    pub fn list(&self) -> Vec<ClosedEntry> {
        lock(&self.list).iter().rev().cloned().collect()
    }

    /// Remember a closed tab or window; the oldest entry beyond 50 goes.
    pub fn push(&self, mut item: ClosedItem) -> i64 {
        match &mut item {
            ClosedItem::Tab { tab, .. } => tab.drop_large_history(),
            ClosedItem::Window(window) => window
                .tabs
                .iter_mut()
                .for_each(SessionTab::drop_large_history),
        }
        let entry = ClosedEntry {
            id: new_id(),
            time: now(),
            item,
        };
        let id = entry.id;
        let mut list = lock(&self.list);
        list.push(entry.clone());
        let extra = list.len().saturating_sub(KEEP);
        let old: Vec<i64> = list.drain(..extra).map(|entry| entry.id).collect();
        self.db.write(Area::Closed, move |conn| {
            insert(conn, &entry)?;
            old.iter().try_for_each(|id| delete(conn, *id))
        });
        id
    }

    /// Remove an entry in order to open it again; `None` takes the newest.
    pub fn take(&self, id: Option<i64>) -> Option<ClosedEntry> {
        let mut list = lock(&self.list);
        let at = match id {
            Some(id) => list.iter().position(|entry| entry.id == id)?,
            None => list.len().checked_sub(1)?,
        };
        let entry = list.remove(at);
        let id = entry.id;
        self.db.write(Area::Closed, move |conn| delete(conn, id));
        Some(entry)
    }

    pub(crate) fn count_since(&self, from: i64) -> usize {
        let list = lock(&self.list);
        list.iter().filter(|entry| entry.time >= from).count()
    }

    pub(crate) fn clear_since(&self, from: i64) {
        let mut list = lock(&self.list);
        let gone: Vec<i64> = list
            .extract_if(.., |entry| entry.time >= from)
            .map(|entry| entry.id)
            .collect();
        self.db.write(Area::Closed, move |conn| {
            gone.iter().try_for_each(|id| delete(conn, *id))
        });
    }
}

fn insert(conn: &Connection, entry: &ClosedEntry) -> Result<()> {
    let (kind, window, active, geometry, tabs, splits) = match &entry.item {
        ClosedItem::Tab { tab, window, index } => {
            (0, *window, *index, None, std::slice::from_ref(tab), &[][..])
        }
        ClosedItem::Window(window) => (
            1,
            window.id,
            window.active,
            window.geometry,
            &*window.tabs,
            &*window.splits,
        ),
    };
    conn.execute(
        "INSERT INTO closed (id, time, kind, window, active, x, y, width, height, maximized,
                             splits)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            entry.id,
            entry.time,
            kind,
            window.cast_signed(),
            active as i64,
            geometry.map(|g| g.x),
            geometry.map(|g| g.y),
            geometry.map(|g| g.width),
            geometry.map(|g| g.height),
            geometry.map(|g| g.maximized),
            write_splits(splits)
        ],
    )?;
    for (position, tab) in tabs.iter().enumerate() {
        CLOSED.write_row(conn, entry.id, position, tab)?;
        CLOSED.write_state(conn, entry.id, tab)?;
    }
    Ok(())
}

fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM closed WHERE id = ?1", [id])?;
    CLOSED.delete_owner(conn, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::test_dir::TestDir;

    fn tab(id: u64) -> SessionTab {
        SessionTab {
            id,
            url: format!("https://a.org/{id}"),
            history: Some(vec![id as u8; 100].into()),
            ..Default::default()
        }
    }

    fn closed_tab(id: u64) -> ClosedItem {
        ClosedItem::Tab {
            tab: tab(id),
            window: 7,
            index: 3,
        }
    }

    #[test]
    fn the_last_fifty_survive_a_restart() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        for id in 0..KEEP as u64 + 5 {
            store.closed().push(closed_tab(id));
        }
        let window = SessionWindow {
            id: 1,
            active: 1,
            tabs: vec![tab(1), tab(2)],
            splits: vec![crate::SessionSplit {
                tabs: [2, 1],
                share: 0.375,
            }],
            ..Default::default()
        };
        store.closed().push(ClosedItem::Window(window.clone()));
        drop(store);

        let store = Store::open(&dir);
        let list = store.closed().list();
        assert_eq!(list.len(), KEEP);
        assert_eq!(list[KEEP - 1].item, closed_tab(6));
        let newest = store.closed().take(None).unwrap();
        assert_eq!(newest.item, ClosedItem::Window(window));
        assert_eq!(
            store.closed().take(Some(list[3].id)).as_ref(),
            Some(&list[3])
        );
        assert_eq!(store.closed().take(Some(list[3].id)), None);
        drop(store);
        assert_eq!(Store::open(&dir).closed().list().len(), KEEP - 2);
    }
}
