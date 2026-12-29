//! Tab groups. Tabs refer to them by id, see [`crate::SessionTab::group`].

use crate::Area;
use crate::db::{Db, lock};
use crate::time::new_id;
use rusqlite::{Connection, Result, params};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabGroup {
    pub id: i64,
    pub name: String,
    pub colour: String,
    pub collapsed: bool,
}

pub struct Groups {
    db: Db,
    groups: Mutex<BTreeMap<i64, TabGroup>>,
}

impl Groups {
    pub(crate) fn load(db: Db, conn: &Connection) -> Result<Self> {
        let groups = conn
            .prepare("SELECT id, name, colour, collapsed FROM tab_groups")?
            .query_map([], |row| {
                let group = TabGroup {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    colour: row.get(2)?,
                    collapsed: row.get(3)?,
                };
                Ok((group.id, group))
            })?
            .collect::<Result<_>>()?;
        Ok(Self {
            db,
            groups: Mutex::new(groups),
        })
    }

    /// Oldest first.
    pub fn list(&self) -> Vec<TabGroup> {
        lock(&self.groups).values().cloned().collect()
    }

    pub fn get(&self, id: i64) -> Option<TabGroup> {
        lock(&self.groups).get(&id).cloned()
    }

    pub fn add(&self, name: &str, colour: &str) -> i64 {
        let id = new_id();
        self.put(TabGroup {
            id,
            name: name.to_owned(),
            colour: colour.to_owned(),
            collapsed: false,
        });
        id
    }

    /// Store a group under its id, also one that was removed: reopening a
    /// closed window brings its groups back.
    pub fn put(&self, group: TabGroup) {
        let mut groups = lock(&self.groups);
        if groups.get(&group.id) == Some(&group) {
            return;
        }
        groups.insert(group.id, group.clone());
        self.db.write(Area::Groups, move |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO tab_groups (id, name, colour, collapsed)
                 VALUES (?1, ?2, ?3, ?4)",
                params![group.id, group.name, group.colour, group.collapsed],
            )
            .map(drop)
        });
    }

    pub fn remove(&self, id: i64) -> bool {
        let mut groups = lock(&self.groups);
        let known = groups.remove(&id).is_some();
        if known {
            self.db.write(Area::Groups, move |conn| {
                conn.execute("DELETE FROM tab_groups WHERE id = ?1", [id])
                    .map(drop)
            });
        }
        known
    }
}

#[cfg(test)]
mod tests {
    use crate::Store;
    use crate::test_dir::TestDir;

    #[test]
    fn groups_survive_a_restart() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        let id = store.groups().add("Work", "blue");
        let gone = store.groups().add("Gone", "red");
        let mut group = store.groups().get(id).unwrap();
        group.collapsed = true;
        store.groups().put(group.clone());
        assert!(store.groups().remove(gone));
        drop(store);
        assert_eq!(Store::open(&dir).groups().list(), [group]);
    }
}
