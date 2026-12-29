//! The tiles on the start page, in manual order.

use crate::Area;
use crate::db::{Db, lock, write_order};
use crate::time::new_id;
use rusqlite::{Connection, Result, params};
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Favourite {
    pub id: i64,
    pub title: String,
    pub url: String,
    /// Written and read back as given; the UI decides what it means.
    pub colour: Option<String>,
}

pub struct Favourites {
    db: Db,
    list: Mutex<Vec<Favourite>>,
}

impl Favourites {
    pub(crate) fn load(db: Db, conn: &Connection) -> Result<Self> {
        let list = conn
            .prepare("SELECT id, title, url, colour FROM favourites ORDER BY position, id")?
            .query_map([], |row| {
                Ok(Favourite {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    url: row.get(2)?,
                    colour: row.get(3)?,
                })
            })?
            .collect::<Result<_>>()?;
        Ok(Self {
            db,
            list: Mutex::new(list),
        })
    }

    pub fn list(&self) -> Vec<Favourite> {
        lock(&self.list).clone()
    }

    /// Add at the end.
    pub fn add(&self, title: &str, url: &str, colour: Option<&str>) -> i64 {
        let favourite = Favourite {
            id: new_id(),
            title: title.trim().to_owned(),
            url: url.trim().to_owned(),
            colour: colour.map(str::to_owned),
        };
        let id = favourite.id;
        let mut list = lock(&self.list);
        let position = list.len() as i64;
        list.push(favourite.clone());
        self.db.write(Area::Favourites, move |conn| {
            conn.execute(
                "INSERT INTO favourites (id, position, title, url, colour)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    favourite.id,
                    position,
                    favourite.title,
                    favourite.url,
                    favourite.colour
                ],
            )
            .map(drop)
        });
        id
    }

    /// Replace the favourite with the same id.
    pub fn edit(&self, favourite: Favourite) -> bool {
        let mut list = lock(&self.list);
        let Some(entry) = list.iter_mut().find(|entry| entry.id == favourite.id) else {
            return false;
        };
        entry.clone_from(&favourite);
        self.db.write(Area::Favourites, move |conn| {
            conn.execute(
                "UPDATE favourites SET title = ?2, url = ?3, colour = ?4 WHERE id = ?1",
                params![
                    favourite.id,
                    favourite.title,
                    favourite.url,
                    favourite.colour
                ],
            )
            .map(drop)
        });
        true
    }

    /// Move to `index`, counted without the entry itself.
    pub fn move_to(&self, id: i64, index: usize) -> bool {
        let mut list = lock(&self.list);
        let Some(from) = list.iter().position(|entry| entry.id == id) else {
            return false;
        };
        let entry = list.remove(from);
        let index = index.min(list.len());
        list.insert(index, entry);
        self.write_order(&list);
        true
    }

    pub fn remove(&self, id: i64) -> bool {
        let mut list = lock(&self.list);
        let Some(at) = list.iter().position(|entry| entry.id == id) else {
            return false;
        };
        list.remove(at);
        self.db.queue(move |conn| {
            conn.execute("DELETE FROM favourites WHERE id = ?1", [id])
                .map(drop)
        });
        self.write_order(&list);
        true
    }

    fn write_order(&self, list: &[Favourite]) {
        let order: Vec<i64> = list.iter().map(|entry| entry.id).collect();
        self.db.write(Area::Favourites, move |conn| {
            write_order(conn, "favourites", &order)
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::Store;
    use crate::test_dir::TestDir;

    #[test]
    fn order_and_edits_survive_a_restart() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        let favourites = store.favourites();
        let ids = ["a", "b", "c", "d"].map(|name| favourites.add(name, name, Some("red")));
        assert!(favourites.move_to(ids[3], 1));
        assert!(favourites.remove(ids[1]));
        let mut c = favourites.list()[2].clone();
        (c.title, c.colour) = ("C".into(), None);
        assert!(favourites.edit(c));
        favourites.add("e", "e", None);
        let list = favourites.list();
        drop(store);
        let store = Store::open(&dir);
        assert_eq!(store.favourites().list(), list);
        let titles: String = list.iter().map(|entry| &*entry.title).collect();
        assert_eq!(titles, "adCe");
        assert!(!store.favourites().remove(ids[1]));
    }
}
