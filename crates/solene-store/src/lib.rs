//! The profile's data: history, bookmarks, sessions and everything else
//! Solene remembers, in one SQLite file.
//!
//! Reads come from memory. Writes change memory at once and reach the file
//! through a background thread, so every call is safe on the UI thread unless
//! its documentation says otherwise.

pub mod address;
mod bookmarks;
mod clear;
mod closed;
mod db;
mod downloads;
mod favourites;
mod groups;
mod history;
mod icons;
pub mod import;
mod legacy;
mod schema;
mod session;
pub mod sites;
mod stats;
mod store;
mod time;

pub use bookmarks::{Bookmark, BookmarkNode, Bookmarks, ImportedBookmark, ROOT as ROOT_FOLDER};
pub use clear::{ClearCategory, ClearRange};
pub use closed::{Closed, ClosedEntry, ClosedItem};
pub use downloads::{Download, DownloadState, Downloads};
pub use favourites::{Favourite, Favourites};
pub use groups::{Groups, TabGroup};
pub use history::{
    History, HistoryDay, HistoryDays, HistoryPage, HistoryVisit, ImportedVisit, TopSite, Transition,
};
pub use icons::Icons;
pub use session::{Geometry, MAX_HISTORY_STATE, Session, SessionSplit, SessionTab, SessionWindow};
pub use sites::{SiteKey, SiteSettings, Sites};
pub use stats::Stats;
pub use store::{Area, Store};
pub use time::now;

#[cfg(test)]
mod test_dir;
