//! The profile's data: history, bookmarks, sessions and everything else
//! Solene remembers, in one SQLite file.
//!
//! Reads come from memory. Writes change memory at once and reach the file
//! through a background thread, so every call is safe on the UI thread unless
//! its documentation says otherwise.

pub mod address;
mod db;
mod history;
mod schema;
mod store;
mod time;

pub use history::{
    History, HistoryDay, HistoryDays, HistoryPage, HistoryVisit, ImportedVisit, TopSite, Transition,
};
pub use store::{Area, Store};
pub use time::now;

#[cfg(test)]
mod test_dir;
