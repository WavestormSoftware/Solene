//! One-time import of the files that older versions wrote. The files stay.

use crate::bookmarks::{Bookmarks, ImportedBookmark, ROOT};
use crate::db::Db;
use crate::session::{Session, SessionTab, SessionWindow};
use rusqlite::{Connection, OptionalExtension, Result};
use solene_core::{BookmarkStore, SessionStore};
use std::path::Path;

const BOOKMARKS: &str = "bookmarks.toml";
const SESSION: &str = "session.toml";

/// Files that were not imported yet.
pub(crate) struct Pending {
    bookmarks: bool,
    session: bool,
}

pub(crate) fn pending(conn: &Connection) -> Result<Pending> {
    let missing = |file: &str| {
        conn.query_row("SELECT 1 FROM meta WHERE key = ?1", [file], |_| Ok(()))
            .optional()
            .map(|done| done.is_none())
    };
    Ok(Pending {
        bookmarks: missing(BOOKMARKS)?,
        session: missing(SESSION)?,
    })
}

impl Pending {
    /// A file that cannot be read is tried again at the next start.
    pub fn import(self, dir: &Path, db: &Db, bookmarks: &Bookmarks, session: &mut Session) {
        if self.bookmarks {
            let old = BookmarkStore::new(dir.join(BOOKMARKS));
            let entries: Vec<_> = old
                .bookmarks()
                .iter()
                .map(|bookmark| ImportedBookmark {
                    title: bookmark.title.clone(),
                    url: Some(bookmark.url.clone()),
                    ..Default::default()
                })
                .collect();
            bookmarks.import(ROOT, &entries);
            finish(db, BOOKMARKS, old.last_error());
        }
        if self.session {
            let old = SessionStore::new(dir.join(SESSION));
            let mut ids = 1..;
            let mut next_id = || ids.next().unwrap_or_default();
            let windows: Vec<_> = old
                .windows()
                .iter()
                .map(|window| SessionWindow {
                    id: next_id(),
                    geometry: None,
                    active: window.active,
                    splits: Vec::new(),
                    tabs: window
                        .tabs
                        .iter()
                        .map(|tab| SessionTab {
                            id: next_id(),
                            url: tab.url.clone(),
                            title: tab.title.clone(),
                            pinned: tab.pinned,
                            ..Default::default()
                        })
                        .collect(),
                })
                .collect();
            if !windows.is_empty() {
                session.adopt(windows);
            }
            finish(db, SESSION, old.last_error());
        }
    }
}

fn finish(db: &Db, file: &'static str, error: Option<&str>) {
    if let Some(error) = error {
        db.report(format!("{file}: {error}"));
        return;
    }
    db.queue(move |conn| {
        conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, 'imported')",
            [file],
        )
        .map(drop)
    });
}
