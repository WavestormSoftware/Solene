//! The database file: opening, recovery and the background writer.

use crate::{Area, schema, time};
use rusqlite::{Connection, ErrorCode, OpenFlags, Result, params};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

const MAX_BATCH: usize = 512;

type Op = Box<dyn FnOnce(&Connection) -> Result<()> + Send>;

enum Message {
    Op(Op),
    Flush(SyncSender<()>),
    Exit,
}

struct Shared {
    revisions: [AtomicU64; Area::COUNT],
    error: Mutex<Option<String>>,
    path: Option<PathBuf>,
}

/// Handle every module uses to queue writes and to announce changes.
#[derive(Clone)]
pub(crate) struct Db {
    sender: Sender<Message>,
    shared: Arc<Shared>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Db {
    /// `path` is `None` for an in-memory database.
    pub fn new(path: Option<PathBuf>) -> (Self, Inbox) {
        let (sender, receiver) = channel();
        let shared = Arc::new(Shared {
            revisions: [const { AtomicU64::new(0) }; Area::COUNT],
            error: Mutex::new(None),
            path,
        });
        let db = Self { sender, shared };
        (db, Inbox(receiver))
    }

    /// Queue a write. Call it while holding the lock of the state it mirrors,
    /// so that the database sees changes in the same order as memory.
    pub fn write(&self, area: Area, op: impl FnOnce(&Connection) -> Result<()> + Send + 'static) {
        self.queue(op);
        self.changed(area);
    }

    /// Queue a write that no window needs to redraw for.
    pub fn queue(&self, op: impl FnOnce(&Connection) -> Result<()> + Send + 'static) {
        let _ = self.sender.send(Message::Op(Box::new(op)));
    }

    pub fn changed(&self, area: Area) {
        self.shared.revisions[area as usize].fetch_add(1, Ordering::Release);
    }

    pub fn revision(&self, area: Area) -> u64 {
        self.shared.revisions[area as usize].load(Ordering::Acquire)
    }

    /// Wait until every write queued so far is on disk.
    pub fn flush(&self) {
        let (ack, done) = sync_channel(1);
        if self.sender.send(Message::Flush(ack)).is_ok() {
            let _ = done.recv();
        }
    }

    /// Empty the write-ahead log soon, so that deleted data leaves the disk.
    pub fn scrub(&self) {
        let _ = self.sender.send(Message::Flush(sync_channel(1).0));
    }

    pub fn exit(&self) {
        let _ = self.sender.send(Message::Exit);
    }

    pub fn error(&self) -> Option<String> {
        lock(&self.shared.error).clone()
    }

    pub fn report(&self, error: impl std::fmt::Display) {
        *lock(&self.shared.error) = Some(error.to_string());
    }

    /// Report a database error. Damage found while running is repaired at the
    /// next start, which the marker file requests.
    pub fn report_sql(&self, error: &rusqlite::Error) {
        self.report(error);
        if is_corrupt(error)
            && let Some(path) = &self.shared.path
        {
            let _ = std::fs::write(marker(path), "");
        }
    }

    /// A second connection for reads that must not wait for the writer.
    pub fn reader(&self) -> Option<Connection> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        Connection::open_with_flags(self.shared.path.as_ref()?, flags).ok()
    }
}

pub(crate) struct Inbox(Receiver<Message>);

impl Inbox {
    /// Start the writer. `first` runs on it before any queued write.
    pub fn spawn(
        self,
        conn: Connection,
        db: Db,
        first: impl FnOnce(&Connection) + Send + 'static,
    ) -> std::io::Result<JoinHandle<()>> {
        // The thread keeps only the shared part: a sender here is harmless
        // because `Exit` ends the loop, not a closed channel.
        std::thread::Builder::new()
            .name("solene-store".into())
            .spawn(move || {
                first(&conn);
                while self.run_batch(&conn, &db) {}
                let _ = conn.execute_batch("PRAGMA optimize");
            })
    }

    /// Run queued messages in one transaction. Returns false after `Exit`.
    fn run_batch(&self, conn: &Connection, db: &Db) -> bool {
        let Ok(first) = self.0.recv() else {
            return false;
        };
        let check = |result: Result<()>| {
            if let Err(error) = result {
                db.report_sql(&error);
            }
        };
        let mut waiting = Vec::new();
        let mut running = true;
        check(conn.execute_batch("BEGIN IMMEDIATE"));
        let rest = std::iter::from_fn(|| self.0.try_recv().ok()).take(MAX_BATCH);
        for message in std::iter::once(first).chain(rest) {
            match message {
                Message::Op(op) => check(run_op(conn, op)),
                Message::Flush(ack) => waiting.push(ack),
                Message::Exit => {
                    running = false;
                    break;
                }
            }
        }
        if !conn.is_autocommit() {
            check(conn.execute_batch("COMMIT"));
        }
        if !conn.is_autocommit() {
            check(conn.execute_batch("ROLLBACK"));
        }
        if !waiting.is_empty() {
            let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        }
        for ack in waiting {
            let _ = ack.send(());
        }
        running
    }
}

fn run_op(conn: &Connection, op: Op) -> Result<()> {
    conn.execute_batch("SAVEPOINT op")?;
    let result = op(conn);
    if result.is_err() {
        conn.execute_batch("ROLLBACK TO op")?;
    }
    conn.execute_batch("RELEASE op")?;
    result
}

/// An error of our own in the shape SQLite's errors have.
pub(crate) fn other(message: String) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(message.into())
}

pub(crate) fn is_corrupt(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn marker(path: &Path) -> PathBuf {
    with_suffix(path, ".damaged")
}

pub(crate) fn needs_recovery(path: &Path) -> bool {
    marker(path).exists()
}

pub(crate) fn connect(path: &Path) -> Result<Connection> {
    create_owner_only(path);
    let conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_secs(1))?;
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.query_row("PRAGMA secure_delete = ON", [], |_| Ok(()))?;
    conn.set_prepared_statement_cache_capacity(64);
    schema::migrate(&conn)?;
    Ok(conn)
}

pub(crate) fn connect_in_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    schema::migrate(&conn)?;
    Ok(conn)
}

/// History is private: nobody else on the machine may read the file. SQLite
/// gives the log files the same mode.
fn create_owner_only(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut options = std::fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let _ = options.open(path);
}

/// Move a damaged database aside, start a new one and copy over every table
/// that can still be read in full.
pub(crate) fn recover(path: &Path) -> Result<Connection> {
    let date = time::Calendar::new()?.day(time::now()).date;
    let aside = (1..)
        .map(|attempt| match attempt {
            1 => with_suffix(path, &format!(".broken-{date}")),
            _ => with_suffix(path, &format!(".broken-{date}-{attempt}")),
        })
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| with_suffix(path, ".broken"));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::rename(with_suffix(path, suffix), with_suffix(&aside, suffix));
    }
    let _ = std::fs::remove_file(marker(path));

    let conn = connect(path)?;
    let attached = conn.execute("ATTACH ?1 AS old", params![aside.to_string_lossy()]);
    if attached.is_ok() {
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM main.sqlite_schema WHERE type = 'table'")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_>>()?;
        for table in tables {
            let copy = format!("INSERT OR IGNORE INTO main.{table} SELECT * FROM old.{table}");
            let _ = conn.execute(&copy, []);
        }
        let _ = conn.execute_batch("DETACH old");
    }
    Ok(conn)
}

/// Store the order of a list; rows already at their place are not touched.
pub(crate) fn write_order(conn: &Connection, table: &str, ids: &[i64]) -> Result<()> {
    let sql = format!("UPDATE {table} SET position = ?2 WHERE id = ?1 AND position <> ?2");
    let mut update = conn.prepare_cached(&sql)?;
    for (position, id) in ids.iter().enumerate() {
        update.execute(params![id, position as i64])?;
    }
    Ok(())
}
