//! Downloads that are no longer running.

use crate::Area;
use crate::db::{Db, lock};
use crate::time::{new_id, now};
use rusqlite::{Connection, Result, params};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Finished = 0,
    Interrupted = 1,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub id: i64,
    pub path: PathBuf,
    pub url: String,
    pub size: u64,
    pub state: DownloadState,
    pub time: i64,
}

pub struct Downloads {
    db: Db,
    /// Oldest first.
    list: Mutex<Vec<Download>>,
}

impl Downloads {
    pub(crate) fn load(db: Db, conn: &Connection) -> Result<Self> {
        let list = conn
            .prepare("SELECT id, path, url, size, state, time FROM downloads ORDER BY time, id")?
            .query_map([], |row| {
                Ok(Download {
                    id: row.get(0)?,
                    path: row.get::<_, String>(1)?.into(),
                    url: row.get(2)?,
                    size: row.get::<_, i64>(3)?.max(0) as u64,
                    state: match row.get(4)? {
                        0 => DownloadState::Finished,
                        _ => DownloadState::Interrupted,
                    },
                    time: row.get(5)?,
                })
            })?
            .collect::<Result<_>>()?;
        Ok(Self {
            db,
            list: Mutex::new(list),
        })
    }

    /// Newest first.
    pub fn list(&self) -> Vec<Download> {
        lock(&self.list).iter().rev().cloned().collect()
    }

    /// Add a download that ended. One to the same path replaces the old entry,
    /// as when an interrupted download is started again.
    pub fn add(&self, path: &Path, url: &str, size: u64, state: DownloadState) -> i64 {
        let download = Download {
            id: new_id(),
            path: path.to_owned(),
            url: url.to_owned(),
            size,
            state,
            time: now(),
        };
        let id = download.id;
        let mut list = lock(&self.list);
        list.retain(|old| old.path != path);
        list.push(download.clone());
        self.db.write(Area::Downloads, move |conn| {
            let path = download.path.to_string_lossy();
            conn.execute("DELETE FROM downloads WHERE path = ?1", [&path])?;
            conn.execute(
                "INSERT INTO downloads (id, path, url, size, state, time)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    download.id,
                    path,
                    download.url,
                    i64::try_from(download.size).unwrap_or(i64::MAX),
                    download.state as i64,
                    download.time
                ],
            )
            .map(drop)
        });
        id
    }

    /// Remove an entry from the list; the file stays.
    pub fn remove(&self, id: i64) -> bool {
        let mut list = lock(&self.list);
        let Some(at) = list.iter().position(|download| download.id == id) else {
            return false;
        };
        list.remove(at);
        self.db.write(Area::Downloads, move |conn| {
            conn.execute("DELETE FROM downloads WHERE id = ?1", [id])
                .map(drop)
        });
        true
    }

    pub(crate) fn count_since(&self, from: i64) -> usize {
        let list = lock(&self.list);
        list.iter().filter(|download| download.time >= from).count()
    }

    pub(crate) fn clear_since(&self, from: i64) {
        lock(&self.list).retain(|download| download.time < from);
        self.db.write(Area::Downloads, move |conn| {
            conn.execute("DELETE FROM downloads WHERE time >= ?1", [from])
                .map(drop)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::test_dir::TestDir;

    #[test]
    fn a_retry_replaces_the_interrupted_entry() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        let downloads = store.downloads();
        let (a, b) = (Path::new("/tmp/a b.zip"), Path::new("/tmp/b"));
        downloads.add(a, "https://a/", 5, DownloadState::Interrupted);
        let id = downloads.add(b, "https://b/", 7, DownloadState::Finished);
        downloads.add(a, "https://a/", 9, DownloadState::Finished);
        let list = downloads.list();
        assert_eq!((list.len(), list[0].size, &*list[1].path), (2, 9, b));
        drop(store);
        let store = Store::open(&dir);
        assert_eq!(store.downloads().list(), list);
        assert!(store.downloads().remove(id));
        assert!(!store.downloads().remove(id));
    }
}
