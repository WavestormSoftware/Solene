//! Browser logic that needs neither the UI, the engine nor the network.
//!
//! Modules that depend on something remote describe the request and accept the
//! bytes, so the engine does the fetching and the user's proxy applies.
#![forbid(unsafe_code)]

pub mod adblock;
pub mod addons;
pub mod desktop;
pub mod extension_url;
pub mod filenames;
pub mod omnibox;
pub mod password;
pub mod pdf;
pub mod readability;
pub mod sun;
pub mod tabs;
mod url;

#[cfg(test)]
mod testgen;
