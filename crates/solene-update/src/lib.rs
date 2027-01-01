//! New versions of Solene: reading what was released, checking it, and putting
//! it in place. Nothing here uses the network; the page engine fetches.
//!
//! A release has an `update.json`, signed with a key that is not on GitHub. It
//! holds the size and SHA-256 of every file, so nothing else has to be trusted.

mod finish;
mod place;
mod release;
#[cfg(unix)]
mod versions;

pub use finish::{after_quit, finish};
pub use place::{Installed, Room, Way};
pub use release::{Download, Release, Version, check_file, read};

/// Where the releases are. `SOLENE_UPDATE_URL` replaces it for a test.
pub fn releases_url() -> String {
    std::env::var("SOLENE_UPDATE_URL")
        .unwrap_or_else(|_| "https://github.com/WavestormSoftware/Solene/releases".into())
}

/// The version of this build.
pub fn this_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}
