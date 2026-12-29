use crate::db::{self, Db};
use crate::time::Calendar;
use crate::{Bookmarks, Favourites, History, Sites};
use rusqlite::{Connection, Result};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// One kind of data, for [`Store::changed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    History,
    Bookmarks,
    Favourites,
    Sites,
    Icons,
    Downloads,
    Closed,
    Session,
    Groups,
    Stats,
}

impl Area {
    pub(crate) const COUNT: usize = Self::Stats as usize + 1;
}

/// The profile's data. Clones share the same data; dropping the last one
/// writes everything that is still waiting.
#[derive(Clone)]
pub struct Store(Arc<Inner>);

struct Inner {
    db: Db,
    history: History,
    bookmarks: Bookmarks,
    favourites: Favourites,
    sites: Sites,
    writer: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.db.exit();
        if let Some(writer) = db::lock(&self.writer).take() {
            let _ = writer.join();
        }
    }
}

impl Store {
    /// Open `<data_dir>/solene.db`. A damaged file is moved aside. When the
    /// file cannot be used at all the store works in memory and [`Self::error`]
    /// says why.
    pub fn open(data_dir: &Path) -> Self {
        let path = data_dir.join("solene.db");
        let first = if db::needs_recovery(&path) {
            db::recover(&path)
        } else {
            db::connect(&path)
        };
        let opened = first.and_then(|conn| Self::start(conn, Some(path.clone())));
        let opened = match opened {
            Err(error) if db::is_corrupt(&error) => {
                db::recover(&path).and_then(|conn| Self::start(conn, Some(path)))
            }
            other => other,
        };
        opened.unwrap_or_else(|error| {
            let store = Self::in_memory();
            store.0.db.report(error);
            store
        })
    }

    /// A store that leaves nothing on disk, for private windows.
    pub fn in_memory() -> Self {
        db::connect_in_memory()
            .and_then(|conn| Self::start(conn, None))
            .expect("SQLite works in memory")
    }

    fn start(conn: Connection, path: Option<PathBuf>) -> Result<Self> {
        let calendar = Arc::new(Calendar::new()?);
        let (db, inbox) = Db::new(path);
        let (history, load) = History::new(db.clone(), calendar);
        let bookmarks = Bookmarks::load(db.clone(), &conn)?;
        let favourites = Favourites::load(db.clone(), &conn)?;
        let sites = Sites::load(db.clone(), &conn)?;
        let writer = inbox
            .spawn(conn, db.clone(), load)
            .map_err(|error| db::other(error.to_string()))?;
        Ok(Self(Arc::new(Inner {
            db,
            history,
            bookmarks,
            favourites,
            sites,
            writer: Mutex::new(Some(writer)),
        })))
    }

    pub fn history(&self) -> &History {
        &self.0.history
    }

    pub fn bookmarks(&self) -> &Bookmarks {
        &self.0.bookmarks
    }

    pub fn favourites(&self) -> &Favourites {
        &self.0.favourites
    }

    pub fn sites(&self) -> &Sites {
        &self.0.sites
    }

    /// Counts up whenever the area changes, so that a window can compare it
    /// with the value it last drew.
    pub fn changed(&self, area: Area) -> u64 {
        self.0.db.revision(area)
    }

    /// Wait until every change so far is on disk.
    pub fn flush(&self) {
        self.0.db.flush();
    }

    /// The last problem with the database, for a notice in the UI.
    pub fn error(&self) -> Option<String> {
        self.0.db.error()
    }
}
