//! Find installed browsers: distribution packages, Flatpak and Snap.

use super::{BrowserKind, BrowserProfile};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Folders that hold a `profiles.ini`.
const FIREFOX: &[(&str, &[&str])] = &[
    (
        "Firefox",
        &[
            ".mozilla/firefox",
            ".config/mozilla/firefox",
            ".var/app/org.mozilla.firefox/.mozilla/firefox",
            ".var/app/org.mozilla.firefox/config/mozilla/firefox",
            "snap/firefox/common/.mozilla/firefox",
        ],
    ),
    (
        "LibreWolf",
        &[
            ".librewolf",
            ".var/app/io.gitlab.librewolf-community/.librewolf",
        ],
    ),
    ("Zen", &[".zen", ".var/app/app.zen_browser.zen/.zen"]),
    ("Floorp", &[".floorp", ".var/app/one.ablaze.floorp/.floorp"]),
    (
        "Waterfox",
        &[".waterfox", ".var/app/net.waterfox.waterfox/.waterfox"],
    ),
];

/// Folders that hold the profile folders and `Local State`.
const CHROMIUM: &[(&str, &[&str])] = &[
    (
        "Chrome",
        &[
            ".config/google-chrome",
            ".var/app/com.google.Chrome/config/google-chrome",
        ],
    ),
    (
        "Chromium",
        &[
            ".config/chromium",
            ".var/app/org.chromium.Chromium/config/chromium",
            "snap/chromium/common/chromium",
        ],
    ),
    (
        "Brave",
        &[
            ".config/BraveSoftware/Brave-Browser",
            ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser",
            "snap/brave/current/.config/BraveSoftware/Brave-Browser",
        ],
    ),
    (
        "Edge",
        &[
            ".config/microsoft-edge",
            ".var/app/com.microsoft.Edge/config/microsoft-edge",
        ],
    ),
    (
        "Vivaldi",
        &[
            ".config/vivaldi",
            ".var/app/com.vivaldi.Vivaldi/config/vivaldi",
        ],
    ),
    (
        "Opera",
        &[
            ".config/opera",
            ".var/app/com.opera.Opera/config/opera",
            "snap/opera/current/.config/opera",
        ],
    ),
];

/// Profiles under a home folder that have something to import.
pub fn detect(home: &Path) -> Vec<BrowserProfile> {
    let mut found = Vec::new();
    for (browser, folders) in FIREFOX {
        for folder in *folders {
            for (name, path) in firefox_profiles(&home.join(folder)) {
                found.push(BrowserProfile {
                    kind: BrowserKind::Firefox,
                    browser: (*browser).to_owned(),
                    name,
                    path,
                });
            }
        }
    }
    for (browser, folders) in CHROMIUM {
        for folder in *folders {
            for (name, path) in chromium_profiles(&home.join(folder)) {
                found.push(BrowserProfile {
                    kind: BrowserKind::Chromium,
                    browser: (*browser).to_owned(),
                    name,
                    path,
                });
            }
        }
    }
    // One folder can be reachable by two of the paths through a link.
    let mut seen = HashSet::new();
    found.retain(|profile| {
        let path = profile.path.canonicalize();
        seen.insert(path.unwrap_or_else(|_| profile.path.clone()))
    });
    found
}

fn firefox_profiles(folder: &Path) -> Vec<(String, PathBuf)> {
    let ini = std::fs::read_to_string(folder.join("profiles.ini")).unwrap_or_default();
    let mut profiles = Vec::new();
    for section in ini.split("\n[").filter(|section| {
        let title = section.trim_start_matches(['[', '\u{feff}']);
        title.starts_with("Profile")
    }) {
        let value = |key: &str| {
            let mut pairs = section.lines().filter_map(|line| line.split_once('='));
            pairs
                .find(|(name, _)| name.trim() == key)
                .map(|(_, value)| value.trim())
        };
        // Joining an absolute path gives that path, so `IsRelative` is implied.
        let Some(path) = value("Path").map(|path| folder.join(path)) else {
            continue;
        };
        if path.join("places.sqlite").is_file() {
            profiles.push((value("Name").unwrap_or("default").to_owned(), path));
        }
    }
    profiles
}

fn chromium_profiles(folder: &Path) -> Vec<(String, PathBuf)> {
    let state = std::fs::read(folder.join("Local State")).unwrap_or_default();
    let state: Value = serde_json::from_slice(&state).unwrap_or_default();
    let names = &state["profile"]["info_cache"];
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    // Some versions of Opera keep the only profile in the folder itself.
    let mut paths: Vec<PathBuf> = std::iter::once(folder.to_owned())
        .chain(entries.map(|entry| entry.path()))
        .filter(|path| path.join("History").is_file() || path.join("Bookmarks").is_file())
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let dir = path.file_name()?.to_str()?;
            if matches!(dir, "System Profile" | "Guest Profile") {
                return None;
            }
            let name = names[dir]["name"].as_str().unwrap_or(dir).to_owned();
            Some((name, path))
        })
        .collect()
}
