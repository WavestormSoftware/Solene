//! Bookmarks and history from other browsers. Their files are only read.

mod chromium;
mod detect;
mod firefox;

use crate::time::new_id;
use crate::{ImportedBookmark, ImportedVisit, ROOT_FOLDER, Store};
use rusqlite::Connection;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

pub use detect::detect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Firefox,
    Chromium,
}

/// A profile of another browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserProfile {
    pub kind: BrowserKind,
    /// Such as `Firefox` or `Brave`.
    pub browser: String,
    /// The name the user gave the profile.
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// New bookmarks, without those that were there already.
    pub bookmarks: usize,
    /// New visits.
    pub visits: usize,
}

#[derive(Debug)]
pub enum ImportError {
    Io(io::Error),
    Database(rusqlite::Error),
    /// The file is there but not in the known format.
    Format(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Database(error) => error.fmt(f),
            Self::Format(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ImportError {}

impl From<io::Error> for ImportError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rusqlite::Error> for ImportError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

impl BrowserProfile {
    pub fn read_bookmarks(&self) -> Result<Vec<ImportedBookmark>, ImportError> {
        match self.kind {
            BrowserKind::Firefox => firefox::bookmarks(&self.path),
            BrowserKind::Chromium => chromium::bookmarks(&self.path),
        }
    }

    pub fn read_history(&self) -> Result<Vec<ImportedVisit>, ImportError> {
        match self.kind {
            BrowserKind::Firefox => firefox::history(&self.path),
            BrowserKind::Chromium => chromium::history(&self.path),
        }
    }
}

/// A new profile has no such file, and that is no failure.
fn nothing_yet<T>(error: ImportError) -> Result<Vec<T>, ImportError> {
    match error {
        ImportError::Io(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        error => Err(error),
    }
}

impl Store {
    /// Import a profile. Bookmarks go into a folder named after the browser.
    /// Importing again adds only what is new. This reads files: call it on a
    /// worker thread.
    pub fn import_profile(
        &self,
        profile: &BrowserProfile,
        bookmarks: bool,
        history: bool,
    ) -> Result<ImportReport, ImportError> {
        let mut report = ImportReport::default();
        if bookmarks {
            let children = profile.read_bookmarks().or_else(nothing_yet)?;
            if !children.is_empty() {
                let folder = ImportedBookmark {
                    title: profile.browser.clone(),
                    children,
                    ..Default::default()
                };
                report.bookmarks = self.bookmarks().import(ROOT_FOLDER, &[folder]);
            }
        }
        if history {
            report.visits = self
                .history()
                .import(profile.read_history().or_else(nothing_yet)?);
        }
        Ok(report)
    }
}

/// A private copy of a database that the other browser may have locked.
struct Copy {
    conn: Option<Connection>,
    dir: PathBuf,
}

impl Copy {
    fn of(source: &Path) -> Result<Self, ImportError> {
        let name = format!("solene-import-{}-{}", std::process::id(), new_id());
        let dir = std::env::temp_dir().join(name);
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&dir)?;
        let mut copy = Self { conn: None, dir };
        let target = copy.dir.join("copy.sqlite");
        std::fs::copy(source, &target)?;
        // Recent changes may still be in the write-ahead log.
        let mut log = source.as_os_str().to_owned();
        log.push("-wal");
        match std::fs::copy(log, copy.dir.join("copy.sqlite-wal")) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        copy.conn = Some(Connection::open(target)?);
        Ok(copy)
    }
}

impl std::ops::Deref for Copy {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn.as_ref().expect("set by Copy::of")
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        self.conn = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
mod tests;
