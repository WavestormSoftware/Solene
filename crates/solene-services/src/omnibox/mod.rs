//! The address bar: what typed text means, what to suggest, how to show a URL.

mod bangs;
mod calc;
mod classify;
mod clean;
mod display;
mod punycode;
mod rank;
mod tld;
mod units;

pub use bangs::{BANGS, Bang, SEARCH_ENGINES, SearchEngine, search_engine};
pub use classify::{Intent, NEW_TAB_URL, classify};
pub use clean::{clean_link, upgrade_https};
pub use display::{DisplayUrl, UrlWarning, display_url};
pub use rank::{
    Command, Completion, Edit, OpenTab, Page, Sources, Suggestion, SuggestionKind, Target,
    inline_completion, rank,
};
pub use tld::registrable_domain;
