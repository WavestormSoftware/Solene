//! The extensions Solene comes with: where Mozilla offers them, and what is
//! remembered about them. Solene ships no copy of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use solene_core::write_atomic;

/// For the answer about one extension, which names it in many languages.
pub const MAX_LISTING_BYTES: u32 = 4 << 20;
/// For the extension itself.
pub const MAX_PACKAGE_BYTES: u32 = 96 << 20;

const DOWNLOADS: &str = "https://addons.mozilla.org/firefox/downloads/";
const STATE_FILE: &str = "state.json";

#[derive(Debug, PartialEq, Eq)]
pub struct Addon {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    slug: &'static str,
}

pub const UBLOCK_ORIGIN: &str = "uBlock0@raymondhill.net";
pub const BITWARDEN: &str = "{446900e4-71c2-419f-a6a7-df9c091e268b}";

pub const DEFAULTS: &[Addon] = &[
    Addon {
        id: UBLOCK_ORIGIN,
        name: "uBlock Origin",
        about: "Blocks ads and trackers.",
        slug: "ublock-origin",
    },
    Addon {
        id: BITWARDEN,
        name: "Bitwarden",
        about: "Keeps your passwords and fills them in.",
        slug: "bitwarden-password-manager",
    },
];

impl Addon {
    pub fn listing_url(&self) -> String {
        let slug = self.slug;
        format!("https://addons.mozilla.org/api/v5/addons/addon/{slug}/?app=firefox&lang=en-US")
    }
}

/// The newest version on addons.mozilla.org.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub version: String,
    pub url: String,
    sha256: String,
}

impl Listing {
    pub fn read(addon: &Addon, json: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Answer {
            guid: String,
            current_version: Version,
        }
        #[derive(Deserialize)]
        struct Version {
            version: String,
            file: File,
        }
        #[derive(Deserialize)]
        struct File {
            url: String,
            hash: String,
            size: u64,
        }
        let answer: Answer = serde_json::from_slice(json)
            .map_err(|_| "Mozilla's answer can't be read".to_string())?;
        let Version { version, file } = answer.current_version;
        if answer.guid != addon.id {
            return Err("Mozilla's answer is about another extension".into());
        }
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+');
        let named = !version.is_empty() && version.len() <= 64 && version.chars().all(plain);
        let Some(sha256) = file.hash.strip_prefix("sha256:") else {
            return Err("Mozilla's answer has no checksum".into());
        };
        if !named || !file.url.starts_with(DOWNLOADS) || file.size > MAX_PACKAGE_BYTES.into() {
            return Err("Mozilla's answer isn't as expected".into());
        }
        Ok(Self {
            version,
            url: file.url,
            sha256: sha256.to_ascii_lowercase(),
        })
    }

    fn matches(&self, package: &[u8]) -> bool {
        let digest = Sha256::digest(package);
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        hex == self.sha256
    }
}

/// What stays between two starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// Extensions that were installed once. One that is gone since then was
    /// removed by the user, and stays away.
    pub given: BTreeSet<String>,
    /// When Mozilla was last asked for a newer version, in Unix seconds.
    pub checked: BTreeMap<String, i64>,
    /// The extension that looks after the passwords instead of Solene.
    pub password_manager: Option<String>,
    /// Newer versions that are here and start with the browser.
    pub waiting: BTreeMap<String, String>,
}

impl Saved {
    /// A file that can't be read counts as none.
    pub fn load(dir: &Path) -> Self {
        std::fs::read(dir.join(STATE_FILE))
            .ok()
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        write_atomic(&dir.join(STATE_FILE), &serde_json::to_vec_pretty(self)?)
    }
}

pub fn default_addon_dir() -> PathBuf {
    solene_core::default_data_dir().join("addons")
}

/// Compares versions as Firefox does: by number between the dots, and `1.0b1`
/// comes before `1.0`.
pub fn is_newer(version: &str, than: &str) -> bool {
    fn parts(version: &str) -> Vec<(u64, bool, &str)> {
        let part = |part: &'_ str| {
            part.find(|c: char| !c.is_ascii_digit())
                .unwrap_or(part.len())
        };
        let mut parts: Vec<_> = version
            .split('.')
            .map(|text| {
                let (number, rest) = text.split_at(part(text));
                (number.parse().unwrap_or(0), rest.is_empty(), rest)
            })
            .collect();
        while parts.last() == Some(&(0, true, "")) {
            parts.pop();
        }
        parts
    }
    let (mut new, mut old) = (parts(version), parts(than));
    let length = new.len().max(old.len());
    new.resize(length, (0, true, ""));
    old.resize(length, (0, true, ""));
    new > old
}

pub fn package_path(dir: &Path, addon: &Addon) -> PathBuf {
    dir.join(format!("{}.xpi", addon.slug))
}

/// Checks a download and writes it down, ready to install.
pub fn keep_package(
    dir: &Path,
    addon: &Addon,
    listing: &Listing,
    package: &[u8],
) -> Result<PathBuf, String> {
    if !listing.matches(package) {
        return Err("the download is damaged".into());
    }
    let path = package_path(dir, addon);
    std::fs::create_dir_all(dir)
        .and_then(|()| write_atomic(&path, package))
        .map_err(|error| error.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(guid: &str, url: &str, hash: &str) -> Vec<u8> {
        format!(
            r#"{{"guid":"{guid}","name":{{"en-US":"x"}},"current_version":{{"version":"1.78.2",
            "file":{{"url":"{url}","hash":"{hash}","size":3}}}}}}"#
        )
        .into_bytes()
    }

    #[test]
    fn a_listing_is_only_taken_when_everything_fits() {
        let addon = &DEFAULTS[0];
        let url = "https://addons.mozilla.org/firefox/downloads/file/1/x.xpi";
        let read = |json: Vec<u8>| Listing::read(addon, &json);
        let good = read(answer(addon.id, url, "sha256:AB")).unwrap();
        assert_eq!((good.version.as_str(), good.url.as_str()), ("1.78.2", url));
        assert_eq!(good.sha256, "ab");
        assert!(read(answer("other@example", url, "sha256:ab")).is_err());
        assert!(read(answer(addon.id, "https://example.org/x.xpi", "sha256:ab")).is_err());
        assert!(read(answer(addon.id, url, "md5:ab")).is_err());
        assert!(read(b"<html>".to_vec()).is_err());
    }

    #[test]
    fn versions_compare_by_number() {
        for (new, old) in [
            ("1.10", "1.9"),
            ("2", "1.99.9"),
            ("1.78.3", "1.78.2"),
            ("1.0", "1.0b1"),
            ("1.0.1", "1.0"),
        ] {
            assert!(is_newer(new, old), "{new} {old}");
            assert!(!is_newer(old, new), "{old} {new}");
        }
        assert!(!is_newer("1.0", "1.0.0") && !is_newer("1", "1.0"));
    }

    #[test]
    fn a_damaged_download_is_refused_and_the_state_comes_back() {
        let dir = std::env::temp_dir().join(format!("solene-addons-{}", std::process::id()));
        let addon = &DEFAULTS[1];
        let listing = Listing {
            version: "1".into(),
            url: String::new(),
            // Of "abc".
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert!(keep_package(&dir, addon, &listing, b"abd").is_err());
        assert!(!package_path(&dir, addon).exists());
        let path = keep_package(&dir, addon, &listing, b"abc").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"abc");
        assert_eq!(Saved::load(&dir), Saved::default());
        let mut saved = Saved::default();
        saved.given.insert(addon.id.into());
        saved.waiting.insert(addon.id.into(), "2".into());
        saved.save(&dir).unwrap();
        assert_eq!(Saved::load(&dir), saved);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
