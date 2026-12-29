//! Filter lists: which exist, when to update them, where they are kept, and the
//! user's own rules and exceptions. The engine downloads, this module decides.

mod catalogue;
mod download;
mod rules;
mod store;

pub use catalogue::{
    CATALOGUE, Category, FilterList, default_selection, find_list, system_locales,
};
pub use download::{ListHeader, Refusal, Request, Response, parse_header, validate};
pub use rules::{RuleError, check_rules};
pub use store::{CustomList, Entry, Store, Update, default_filter_dir, normalize_site};
