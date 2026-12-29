use crate::db::{self, Db};
use crate::legacy;
use crate::time::Calendar;
use crate::{
    Bookmarks, Closed, Downloads, Favourites, Groups, History, Icons, Session, Sites, Stats,
};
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
    icons: Icons,
    downloads: Downloads,
    closed: Closed,
    session: Session,
    groups: Groups,
    stats: Stats,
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
        let (db, inbox) = Db::new(path.clone());
        let (history, load) = History::new(db.clone(), calendar.clone());
        let bookmarks = Bookmarks::load(db.clone(), &conn)?;
        let favourites = Favourites::load(db.clone(), &conn)?;
        let sites = Sites::load(db.clone(), &conn)?;
        let icons = Icons::load(db.clone(), &conn)?;
        let downloads = Downloads::load(db.clone(), &conn)?;
        let closed = Closed::load(db.clone(), &conn)?;
        let mut session = Session::load(db.clone(), &conn)?;
        let groups = Groups::load(db.clone(), &conn)?;
        let stats = Stats::load(db.clone(), calendar, &conn)?;
        if let Some(dir) = path.as_deref().and_then(Path::parent) {
            legacy::pending(&conn)?.import(dir, &db, &bookmarks, &mut session);
        }
        let writer = inbox
            .spawn(conn, db.clone(), load)
            .map_err(|error| db::other(error.to_string()))?;
        Ok(Self(Arc::new(Inner {
            db,
            history,
            bookmarks,
            favourites,
            sites,
            icons,
            downloads,
            closed,
            session,
            groups,
            stats,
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

    pub fn icons(&self) -> &Icons {
        &self.0.icons
    }

    pub fn downloads(&self) -> &Downloads {
        &self.0.downloads
    }

    pub fn closed(&self) -> &Closed {
        &self.0.closed
    }

    pub fn session(&self) -> &Session {
        &self.0.session
    }

    pub fn groups(&self) -> &Groups {
        &self.0.groups
    }

    pub fn stats(&self) -> &Stats {
        &self.0.stats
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

    pub(crate) fn scrub(&self) {
        self.0.db.scrub();
    }

    /// The last problem with the database, for a notice in the UI.
    pub fn error(&self) -> Option<String> {
        self.0.db.error()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use crate::{ROOT_FOLDER as ROOT, Transition, now};

    fn names(dir: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(dir).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }

    #[test]
    fn handles_can_cross_threads() {
        fn check<T: Send + Sync + Clone + 'static>() {}
        check::<Store>();
    }

    #[test]
    fn a_file_that_is_no_database_is_moved_aside() {
        let dir = TestDir::new();
        for round in 1..=2 {
            std::fs::write(dir.join("solene.db"), "not a database".repeat(1000)).unwrap();
            let store = Store::open(&dir);
            store.bookmarks().add(ROOT, None, "a", "https://a/");
            store.flush();
            assert_eq!(store.error(), None);
            drop(store);
            let broken = names(&dir)
                .iter()
                .filter(|name| name.starts_with("solene.db.broken-20"))
                .count();
            assert_eq!(broken, round);
            assert_eq!(Store::open(&dir).bookmarks().children(ROOT).len(), 1);
        }
    }

    #[test]
    fn damage_in_one_table_keeps_the_others() {
        let dir = TestDir::new();
        let path = dir.join("solene.db");
        let store = Store::open(&dir);
        store.bookmarks().add(ROOT, None, "a", "https://a/");
        let visits = (0..5000).map(|i| crate::ImportedVisit {
            url: format!("https://a.org/{i}"),
            title: "x".repeat(50),
            time: now() - i,
            transition: Transition::Link,
        });
        store.history().import(visits.collect());
        drop(store);
        let page: u64 = {
            let conn = Connection::open(&path).unwrap();
            let sql = "SELECT rootpage FROM sqlite_schema WHERE name = 'urls'";
            conn.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap() as u64
        };
        let mut bytes = std::fs::read(&path).unwrap();
        let start = (page as usize - 1) * 4096;
        bytes[start..start + 4096].fill(0xff);
        std::fs::write(&path, bytes).unwrap();

        let store = Store::open(&dir);
        assert!(store.history().is_empty());
        assert!(store.error().is_some());
        drop(store);
        let store = Store::open(&dir);
        assert_eq!(store.error(), None);
        assert!(store.bookmarks().is_bookmarked("https://a/"));
        store
            .history()
            .record_visit("https://b.org/", "", Transition::Link);
        store.flush();
        assert_eq!((store.history().len(), store.error()), (1, None));
    }

    #[test]
    fn an_unusable_place_or_newer_file_falls_back_to_memory() {
        let dir = TestDir::new();
        let file = dir.join("file");
        std::fs::write(&file, "").unwrap();
        let store = Store::open(&file);
        assert!(store.error().is_some());
        store.bookmarks().add(ROOT, None, "a", "https://a/");
        store.flush();

        drop(Store::open(&dir));
        let conn = Connection::open(dir.join("solene.db")).unwrap();
        conn.pragma_update(None, "user_version", 999).unwrap();
        drop(conn);
        assert!(Store::open(&dir).error().unwrap().contains("newer"));
        assert!(!names(&dir).iter().any(|name| name.contains("broken")));
    }

    #[test]
    fn old_files_are_imported_once_and_left_alone() {
        let dir = TestDir::new();
        let bookmarks = "[[bookmark]]\nurl = \"https://a/\"\ntitle = \"A\"\n";
        let session = "[[window]]\nactive = 1\n\
                       [[window.tabs]]\nurl = \"https://a/\"\npinned = true\n\
                       [[window.tabs]]\nurl = \"https://b/\"\ntitle = \"B\"\n";
        std::fs::write(dir.join("bookmarks.toml"), bookmarks).unwrap();
        std::fs::write(dir.join("session.toml"), "damaged [").unwrap();
        let store = Store::open(&dir);
        assert!(store.error().unwrap().contains("session.toml"));
        assert_eq!(store.bookmarks().remove_url("https://a/"), 1);
        drop(store);

        std::fs::write(dir.join("session.toml"), session).unwrap();
        for _ in 0..2 {
            let store = Store::open(&dir);
            assert_eq!(store.error(), None);
            assert!(store.bookmarks().tree().is_empty(), "imported again");
            let [window] = store.session().previous() else {
                panic!("one window expected");
            };
            assert_eq!((window.active, window.tabs.len()), (1, 2));
            assert!(window.tabs[0].pinned && window.tabs[1].title == "B");
        }
        let text = std::fs::read_to_string(dir.join("bookmarks.toml")).unwrap();
        assert_eq!(text, bookmarks);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new();
        let store = Store::open(&dir);
        store
            .history()
            .record_visit("https://a.org/", "", Transition::Link);
        for name in names(&dir) {
            let mode = std::fs::metadata(dir.join(&name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "{name}");
        }
    }
}
