//! Table definitions. Each entry moves the database up one `user_version`;
//! never edit a released entry, append a new one.

use crate::db;
use rusqlite::{Connection, Result};

const MIGRATIONS: &[&str] = &["
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL);
CREATE TABLE visits (
    time INTEGER NOT NULL, url_id INTEGER NOT NULL, kind INTEGER NOT NULL,
    PRIMARY KEY (time, url_id)
) WITHOUT ROWID;
CREATE INDEX visits_url ON visits (url_id);

CREATE TABLE bookmarks (
    id INTEGER PRIMARY KEY, parent INTEGER NOT NULL, position INTEGER NOT NULL,
    title TEXT NOT NULL, url TEXT, added INTEGER NOT NULL
);
CREATE TABLE favourites (
    id INTEGER PRIMARY KEY, position INTEGER NOT NULL,
    title TEXT NOT NULL, url TEXT NOT NULL, colour TEXT
);
CREATE TABLE sites (
    origin TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, updated INTEGER NOT NULL,
    PRIMARY KEY (origin, key)
) WITHOUT ROWID;
CREATE TABLE icons (key TEXT PRIMARY KEY, used INTEGER NOT NULL, png BLOB NOT NULL);
CREATE TABLE downloads (
    id INTEGER PRIMARY KEY, path TEXT NOT NULL, url TEXT NOT NULL,
    size INTEGER NOT NULL, state INTEGER NOT NULL, time INTEGER NOT NULL
);
CREATE TABLE tab_groups (
    id INTEGER PRIMARY KEY, name TEXT NOT NULL, colour TEXT NOT NULL, collapsed INTEGER NOT NULL
);
CREATE TABLE blocked (
    day TEXT NOT NULL, host TEXT NOT NULL, count INTEGER NOT NULL,
    PRIMARY KEY (day, host)
) WITHOUT ROWID;

CREATE TABLE session_windows (
    id INTEGER PRIMARY KEY, position INTEGER NOT NULL, active INTEGER NOT NULL,
    x INTEGER, y INTEGER, width INTEGER, height INTEGER, maximized INTEGER
);
CREATE TABLE session_tabs (
    owner INTEGER NOT NULL, id INTEGER NOT NULL, position INTEGER NOT NULL,
    url TEXT NOT NULL, title TEXT NOT NULL, pinned INTEGER NOT NULL, group_id INTEGER,
    last_active INTEGER NOT NULL, muted INTEGER NOT NULL, scroll_x REAL NOT NULL, scroll_y REAL NOT NULL,
    PRIMARY KEY (owner, id)
) WITHOUT ROWID;
CREATE TABLE session_state (
    owner INTEGER NOT NULL, id INTEGER NOT NULL, bytes BLOB NOT NULL, PRIMARY KEY (owner, id)
);
CREATE TABLE closed (
    id INTEGER PRIMARY KEY, time INTEGER NOT NULL, kind INTEGER NOT NULL, window INTEGER NOT NULL,
    active INTEGER NOT NULL, x INTEGER, y INTEGER, width INTEGER, height INTEGER, maximized INTEGER
);
CREATE TABLE closed_tabs (
    owner INTEGER NOT NULL, id INTEGER NOT NULL, position INTEGER NOT NULL,
    url TEXT NOT NULL, title TEXT NOT NULL, pinned INTEGER NOT NULL, group_id INTEGER,
    last_active INTEGER NOT NULL, muted INTEGER NOT NULL, scroll_x REAL NOT NULL, scroll_y REAL NOT NULL,
    PRIMARY KEY (owner, id)
) WITHOUT ROWID;
CREATE TABLE closed_state (
    owner INTEGER NOT NULL, id INTEGER NOT NULL, bytes BLOB NOT NULL, PRIMARY KEY (owner, id)
);
", "
ALTER TABLE session_windows ADD COLUMN splits TEXT NOT NULL DEFAULT '';
ALTER TABLE closed ADD COLUMN splits TEXT NOT NULL DEFAULT '';
"];

pub(crate) fn migrate(conn: &Connection) -> Result<()> {
    apply(conn, MIGRATIONS)
}

fn apply(conn: &Connection, migrations: &[&str]) -> Result<()> {
    let version: usize = conn.query_row("PRAGMA user_version", [], |row| {
        row.get::<_, u32>(0).map(|version| version as usize)
    })?;
    if version > migrations.len() {
        return Err(db::other(format!(
            "database version {version} is newer than this Solene supports ({})",
            migrations.len()
        )));
    }
    for (index, sql) in migrations.iter().enumerate().skip(version) {
        let transaction = conn.unchecked_transaction()?;
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", index as u32 + 1)?;
        transaction.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_run_once_and_a_failed_one_changes_nothing() {
        let conn = Connection::open_in_memory().unwrap();
        let first = "CREATE TABLE a (x); INSERT INTO a VALUES (1);";
        apply(&conn, &[first]).unwrap();
        apply(&conn, &[first, "ALTER TABLE a ADD COLUMN y DEFAULT 7;"]).unwrap();
        let row = conn.query_row("SELECT count(*), max(y) FROM a", [], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        });
        assert_eq!(row.unwrap(), (1, 7));

        let broken = "CREATE TABLE b (x); CREATE TABLE b (x);";
        assert!(apply(&conn, &["", "", broken]).is_err());
        assert!(conn.prepare("SELECT * FROM b").is_err());
        assert!(apply(&conn, &[first]).is_err(), "newer file is refused");
    }
}
