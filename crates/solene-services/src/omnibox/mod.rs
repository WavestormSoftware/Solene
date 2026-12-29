//! The address bar: what typed text means, what to suggest, how to show a URL.

mod bangs;
mod calc;
mod classify;
mod clean;
mod punycode;
mod tld;
mod units;

pub use bangs::{BANGS, Bang, SEARCH_ENGINES, SearchEngine, search_engine};
pub use classify::{Intent, NEW_TAB_URL, classify};
pub use clean::{clean_link, upgrade_https};
pub use tld::registrable_domain;
