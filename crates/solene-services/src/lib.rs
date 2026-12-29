//! Browser logic that needs neither the UI, the engine nor the network.
//!
//! Modules that depend on something remote describe the request and accept the
//! bytes, so the engine does the fetching and the user's proxy applies.

pub mod omnibox;
mod url;

#[cfg(test)]
mod testgen;
