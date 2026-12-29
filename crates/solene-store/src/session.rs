//! The open windows and tabs, for restoring them at the next start.

use crate::Area;
use crate::db::{Db, lock};
use rusqlite::{Connection, OptionalExtension, Result, Row, params};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Larger history states are not stored; the tab then restores its page only.
pub const MAX_HISTORY_STATE: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionTab {
    /// Chosen by the caller; must stay the same while the tab is open and be
    /// unique within the window.
    pub id: u64,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    /// Id in [`crate::Groups`].
    pub group: Option<i64>,
    pub last_active: i64,
    pub muted: bool,
    pub scroll: (f64, f64),
    /// Back and forward history as the engine exported it.
    pub history: Option<Arc<[u8]>>,
}

/// Two tabs of a window that show side by side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SessionSplit {
    /// Ids of [`SessionTab`]s, left and right.
    pub tabs: [u64; 2],
    /// The left side's part of the width, 0 to 1.
    pub share: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionWindow {
    /// Chosen by the caller; must stay the same while the window is open.
    pub id: u64,
    pub geometry: Option<Geometry>,
    /// Index of the active tab.
    pub active: usize,
    pub tabs: Vec<SessionTab>,
    pub splits: Vec<SessionSplit>,
}

/// `left right share`, with `;` between splits.
pub(crate) fn write_splits(splits: &[SessionSplit]) -> String {
    let parts: Vec<_> = splits
        .iter()
        .map(|split| format!("{} {} {}", split.tabs[0], split.tabs[1], split.share))
        .collect();
    parts.join(";")
}

/// Leaves out what it can't read.
pub(crate) fn read_splits(text: &str) -> Vec<SessionSplit> {
    let split = |part: &str| {
        let mut words = part.split(' ');
        let tabs = [words.next()?.parse().ok()?, words.next()?.parse().ok()?];
        let share: f32 = words.next()?.parse().ok()?;
        (0.0..=1.0)
            .contains(&share)
            .then_some(SessionSplit { tabs, share })
    };
    text.split(';').filter_map(split).collect()
}

impl SessionTab {
    /// Everything except the history state is the same.
    fn same_row(&self, other: &Self) -> bool {
        self.url == other.url
            && self.title == other.title
            && self.pinned == other.pinned
            && self.group == other.group
            && self.last_active == other.last_active
            && self.muted == other.muted
            && self.scroll == other.scroll
    }

    pub(crate) fn drop_large_history(&mut self) {
        self.history
            .take_if(|bytes| bytes.len() > MAX_HISTORY_STATE);
    }
}

fn same_bytes(a: Option<&Arc<[u8]>>, b: Option<&Arc<[u8]>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        (None, None) => true,
        _ => false,
    }
}

/// The tab tables of the open session and of closed tabs have one shape.
pub(crate) struct TabTables {
    tabs: &'static str,
    state: &'static str,
}

pub(crate) const SESSION: TabTables = TabTables {
    tabs: "session_tabs",
    state: "session_state",
};
pub(crate) const CLOSED: TabTables = TabTables {
    tabs: "closed_tabs",
    state: "closed_state",
};

impl TabTables {
    pub fn write_row(
        &self,
        conn: &Connection,
        owner: i64,
        position: usize,
        tab: &SessionTab,
    ) -> Result<()> {
        conn.prepare_cached(&format!(
            "INSERT OR REPLACE INTO {} (owner, id, position, url, title, pinned, group_id,
             last_active, muted, scroll_x, scroll_y)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            self.tabs
        ))?
        .execute(params![
            owner,
            tab.id.cast_signed(),
            position as i64,
            tab.url,
            tab.title,
            tab.pinned,
            tab.group,
            tab.last_active,
            tab.muted,
            tab.scroll.0,
            tab.scroll.1
        ])
        .map(drop)
    }

    pub fn write_state(&self, conn: &Connection, owner: i64, tab: &SessionTab) -> Result<()> {
        let id = tab.id.cast_signed();
        let Some(bytes) = &tab.history else {
            return self.delete(conn, self.state, owner, id);
        };
        conn.prepare_cached(&format!(
            "INSERT OR REPLACE INTO {} (owner, id, bytes) VALUES (?1, ?2, ?3)",
            self.state
        ))?
        .execute(params![owner, id, &**bytes])
        .map(drop)
    }

    fn delete(&self, conn: &Connection, table: &str, owner: i64, id: i64) -> Result<()> {
        conn.prepare_cached(&format!("DELETE FROM {table} WHERE owner = ?1 AND id = ?2"))?
            .execute([owner, id])
            .map(drop)
    }

    pub fn delete_tab(&self, conn: &Connection, owner: i64, id: u64) -> Result<()> {
        self.delete(conn, self.tabs, owner, id.cast_signed())?;
        self.delete(conn, self.state, owner, id.cast_signed())
    }

    pub fn delete_owner(&self, conn: &Connection, owner: i64) -> Result<()> {
        for table in [self.tabs, self.state] {
            conn.prepare_cached(&format!("DELETE FROM {table} WHERE owner = ?1"))?
                .execute([owner])?;
        }
        Ok(())
    }

    pub fn read(&self, conn: &Connection, owner: i64) -> Result<Vec<SessionTab>> {
        let mut state = conn.prepare_cached(&format!(
            "SELECT bytes FROM {} WHERE owner = ?1 AND id = ?2",
            self.state
        ))?;
        conn.prepare_cached(&format!(
            "SELECT id, url, title, pinned, group_id, last_active, muted, scroll_x, scroll_y
             FROM {} WHERE owner = ?1 ORDER BY position",
            self.tabs
        ))?
        .query_map([owner], |row| {
            let id: i64 = row.get(0)?;
            Ok(SessionTab {
                id: id.cast_unsigned(),
                url: row.get(1)?,
                title: row.get(2)?,
                pinned: row.get(3)?,
                group: row.get(4)?,
                last_active: row.get(5)?,
                muted: row.get(6)?,
                scroll: (row.get(7)?, row.get(8)?),
                history: state.query_row([owner, id], |row| row.get(0)).optional()?,
            })
        })?
        .collect()
    }
}

/// Read the columns `x, y, width, height, maximized` starting at `first`.
pub(crate) fn read_geometry(row: &Row<'_>, first: usize) -> Result<Option<Geometry>> {
    let Some(x) = row.get(first)? else {
        return Ok(None);
    };
    Ok(Some(Geometry {
        x,
        y: row.get(first + 1)?,
        width: row.get(first + 2)?,
        height: row.get(first + 3)?,
        maximized: row.get(first + 4)?,
    }))
}

pub struct Session {
    db: Db,
    previous: Vec<SessionWindow>,
    saved: Mutex<Vec<SessionWindow>>,
}

impl Session {
    pub(crate) fn load(db: Db, conn: &Connection) -> Result<Self> {
        let previous = conn
            .prepare(
                "SELECT id, active, x, y, width, height, maximized, splits
                 FROM session_windows ORDER BY position",
            )?
            .query_map([], |row| {
                let id: i64 = row.get(0)?;
                Ok(SessionWindow {
                    id: id.cast_unsigned(),
                    active: row.get::<_, i64>(1)?.max(0) as usize,
                    geometry: read_geometry(row, 2)?,
                    tabs: SESSION.read(conn, id)?,
                    splits: read_splits(&row.get::<_, String>(7)?),
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            db,
            saved: Mutex::new(previous.clone()),
            previous,
        })
    }

    /// Take over the session of an older version.
    pub(crate) fn adopt(&mut self, windows: Vec<SessionWindow>) {
        self.save(windows.clone());
        self.previous = windows;
    }

    /// The windows as they were when the store opened.
    pub fn previous(&self) -> &[SessionWindow] {
        &self.previous
    }

    /// Save all open windows, in order. Only what changed since the last call
    /// is written, in one step, so calling this often is cheap and a crash
    /// leaves either the old or the new session. Private windows must not be
    /// passed.
    pub fn save(&self, mut windows: Vec<SessionWindow>) {
        for tab in windows.iter_mut().flat_map(|window| &mut window.tabs) {
            tab.drop_large_history();
        }
        let mut saved = lock(&self.saved);
        let changes = changes(&saved, &windows);
        if changes.is_empty() {
            return;
        }
        *saved = windows;
        self.db.write(Area::Session, move |conn| {
            changes.iter().try_for_each(|change| change.apply(conn))
        });
    }

    /// Forget the open windows, so that nothing is restored.
    pub fn clear(&self) {
        self.save(Vec::new());
    }
}

enum Change {
    Window(i64, usize, usize, Option<Geometry>, String),
    DropWindow(i64),
    Row(i64, usize, SessionTab),
    State(i64, SessionTab),
    DropTab(i64, u64),
}

impl Change {
    fn apply(&self, conn: &Connection) -> Result<()> {
        match self {
            Self::Window(id, position, active, geometry, splits) => conn
                .prepare_cached(
                    "INSERT OR REPLACE INTO session_windows
                     (id, position, active, x, y, width, height, maximized, splits)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )?
                .execute(params![
                    id,
                    *position as i64,
                    *active as i64,
                    geometry.map(|g| g.x),
                    geometry.map(|g| g.y),
                    geometry.map(|g| g.width),
                    geometry.map(|g| g.height),
                    geometry.map(|g| g.maximized),
                    splits
                ])
                .map(drop),
            Self::DropWindow(id) => {
                conn.execute("DELETE FROM session_windows WHERE id = ?1", [id])?;
                SESSION.delete_owner(conn, *id)
            }
            Self::Row(owner, position, tab) => SESSION.write_row(conn, *owner, *position, tab),
            Self::State(owner, tab) => SESSION.write_state(conn, *owner, tab),
            Self::DropTab(owner, id) => SESSION.delete_tab(conn, *owner, *id),
        }
    }
}

fn changes(old: &[SessionWindow], new: &[SessionWindow]) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut gone: HashMap<u64, (usize, &SessionWindow)> = old
        .iter()
        .enumerate()
        .map(|(position, window)| (window.id, (position, window)))
        .collect();
    let mut kept = Vec::new();
    for (position, window) in new.iter().enumerate() {
        let id = window.id.cast_signed();
        let before = gone.remove(&window.id);
        let same = before.is_some_and(|(old_position, old)| {
            old_position == position
                && old.active == window.active
                && old.geometry == window.geometry
                && old.splits == window.splits
        });
        if !same {
            changes.push(Change::Window(
                id,
                position,
                window.active,
                window.geometry,
                write_splits(&window.splits),
            ));
        }
        kept.push((
            id,
            before.map_or(&[][..], |(_, old)| &old.tabs),
            &window.tabs,
        ));
    }
    // Deletions come first: a tab may have moved to another window.
    changes.extend(
        gone.into_keys()
            .map(|id| Change::DropWindow(id.cast_signed())),
    );
    for (owner, old, new) in kept {
        tab_changes(owner, old, new, &mut changes);
    }
    changes
}

fn tab_changes(owner: i64, old: &[SessionTab], new: &[SessionTab], changes: &mut Vec<Change>) {
    let mut gone: HashMap<u64, (usize, &SessionTab)> = old
        .iter()
        .enumerate()
        .map(|(position, tab)| (tab.id, (position, tab)))
        .collect();
    for (position, tab) in new.iter().enumerate() {
        let before = gone.remove(&tab.id);
        if !before.is_some_and(|(at, old)| at == position && old.same_row(tab)) {
            let row = SessionTab {
                history: None,
                ..tab.clone()
            };
            changes.push(Change::Row(owner, position, row));
        }
        let old_state = before.and_then(|(_, old)| old.history.as_ref());
        if !same_bytes(old_state, tab.history.as_ref()) {
            changes.push(Change::State(owner, tab.clone()));
        }
    }
    changes.extend(gone.into_keys().map(|id| Change::DropTab(owner, id)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::test_dir::TestDir;

    fn tab(id: u64, history: &[u8]) -> SessionTab {
        SessionTab {
            id,
            url: format!("https://a.org/{id}"),
            title: format!("Tab {id}"),
            pinned: id == 1,
            group: (id == 2).then_some(9),
            last_active: 1234,
            muted: id == 3,
            scroll: (0.5, 900.25),
            history: Some(history.into()),
        }
    }

    fn window(id: u64, tabs: Vec<SessionTab>) -> SessionWindow {
        SessionWindow {
            id,
            geometry: Some(Geometry {
                x: -5,
                y: 10,
                width: 1280,
                height: 800,
                maximized: true,
            }),
            active: 1,
            tabs,
            splits: Vec::new(),
        }
    }

    #[test]
    fn every_kind_of_change_is_restored() {
        let dir = TestDir::new();
        let first = vec![
            window(u64::MAX, vec![tab(1, b"a"), tab(2, b"b"), tab(3, b"c")]),
            window(2, vec![tab(4, b"d")]),
            window(3, vec![tab(5, b"e")]),
        ];
        let mut moved = first.clone();
        moved.remove(1);
        let tab_two = moved[0].tabs.remove(1);
        moved[1].tabs.insert(0, tab_two);
        moved[0].tabs[1].history = Some(b"longer"[..].into());
        moved[0].tabs[0].history = None;
        moved[1].geometry = None;
        let mut renamed = moved.clone();
        renamed.reverse();
        renamed[0].tabs[0].title = "New".into();
        renamed[0].splits.push(SessionSplit {
            tabs: [2, u64::MAX],
            share: 0.625,
        });
        for session in [first, moved, renamed, Vec::new()] {
            let store = Store::open(&dir);
            store.session().save(session.clone());
            drop(store);
            assert_eq!(Store::open(&dir).session().previous(), session);
        }
    }

    #[test]
    fn a_damaged_split_is_left_out() {
        let good = SessionSplit {
            tabs: [4, 2],
            share: 0.5,
        };
        assert_eq!(read_splits("4 2 0.5;4 x 0.5;1 2;1 2 NaN;1 2 7;"), [good]);
        assert_eq!(read_splits(""), []);
    }

    #[test]
    fn only_what_changed_is_written() {
        let old = vec![window(1, vec![tab(1, b"a"), tab(2, b"b")])];
        let mut new = old.clone();
        assert!(changes(&old, &new).is_empty());
        new[0].tabs[1].scroll.1 += 1.0;
        assert!(matches!(changes(&old, &new)[..], [Change::Row(1, 1, _)]));
        let mut new = old.clone();
        new[0].tabs[0].history = Some(b"z"[..].into());
        assert!(matches!(changes(&old, &new)[..], [Change::State(1, _)]));
    }

    #[test]
    fn an_oversized_history_state_is_left_out() {
        let store = Store::in_memory();
        let large = vec![0; MAX_HISTORY_STATE + 1];
        store.session().save(vec![window(1, vec![tab(1, &large)])]);
        assert_eq!(lock(&store.session().saved)[0].tabs[0].history, None);
    }
}
