//! The profile's data: history, bookmarks, sessions and everything else
//! Solene remembers, in one SQLite file.
//!
//! Reads come from memory. Writes change memory at once and reach the file
//! through a background thread, so every call is safe on the UI thread unless
//! its documentation says otherwise.

pub mod address;
mod bookmarks;
mod db;
mod favourites;
mod history;
mod schema;
pub mod sites;
mod store;
mod time;

pub use bookmarks::{Bookmark, BookmarkNode, Bookmarks, ImportedBookmark, ROOT};
pub use favourites::{Favourite, Favourites};
pub use history::{
    History, HistoryDay, HistoryDays, HistoryPage, HistoryVisit, ImportedVisit, TopSite, Transition,
};
pub use sites::{SiteKey, SiteSettings, Sites};
pub use store::{Area, Store};
pub use time::now;

#[cfg(test)]
mod test_dir;
