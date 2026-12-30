//! Extensions from the two big stores: which page shows one, where its newest
//! version is, and what is remembered about those that Solene keeps up to
//! date. uBlock Origin and Bitwarden come with Solene, but as a download:
//! Solene ships no copy of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use solene_core::write_atomic;

use crate::url;

/// For the answer about one extension, which names it in many languages.
pub const MAX_LISTING_BYTES: u32 = 4 << 20;
/// For the extension itself.
pub const MAX_PACKAGE_BYTES: u32 = 96 << 20;

const STATE_FILE: &str = "state.json";
/// What the engine puts behind the letters of the Chrome Web Store.
const CHROME_SUFFIX: &str = "@chromewebstore";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Store {
    /// addons.mozilla.org
    Mozilla,
    /// chromewebstore.google.com
    Chrome,
}

impl Store {
    /// Where the packages of the store are.
    fn downloads(self) -> &'static str {
        match self {
            Self::Mozilla => "https://addons.mozilla.org/firefox/downloads/",
            Self::Chrome => "https://clients2.googleusercontent.com/crx/",
        }
    }

    fn listing_url(self, key: &str) -> String {
        match self {
            Self::Mozilla => format!(
                "https://addons.mozilla.org/api/v5/addons/addon/{key}/?app=firefox&lang=en-US"
            ),
            Self::Chrome => format!(
                "https://clients2.google.com/service/update2/crx?response=updatecheck\
                 &prodversion=146.0.0.0&acceptformat=crx3&x=id%3D{key}%26uc"
            ),
        }
    }
}

/// The page of one extension in a store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorePage {
    pub store: Store,
    /// How the store's address names it.
    key: String,
}

impl StorePage {
    pub fn of(link: &str) -> Option<Self> {
        let parts = url::split(link)?;
        if !parts.scheme.eq_ignore_ascii_case("https")
            || parts.userinfo.is_some()
            || parts.port.is_some()
        {
            return None;
        }
        let path = parts.rest.split(['?', '#']).next().unwrap_or_default();
        let path: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        let (store, key) = match (parts.host.to_ascii_lowercase().as_str(), path.as_slice()) {
            ("addons.mozilla.org", [_, "firefox" | "android", "addon", slug, ..]) => {
                (Store::Mozilla, *slug)
            }
            ("chromewebstore.google.com", ["detail", rest @ ..])
            | ("chrome.google.com", ["webstore", "detail", rest @ ..]) => {
                let id = rest.iter().take(2).find(|part| is_chrome_id(part))?;
                (Store::Chrome, *id)
            }
            _ => return None,
        };
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.~%@+".contains(c);
        let fits = key.len() <= 512 && !key.starts_with('.') && key.chars().all(plain);
        fits.then(|| Self {
            store,
            key: key.to_string(),
        })
    }

    pub fn listing_url(&self) -> String {
        self.store.listing_url(&self.key)
    }
}

fn is_chrome_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Whether a link leads to an extension of addons.mozilla.org itself.
pub fn is_package(link: &str) -> bool {
    link.starts_with(Store::Mozilla.downloads())
        && link
            .split(['?', '#'])
            .next()
            .is_some_and(|path| path.ends_with(".xpi") && !path.contains(".."))
}

/// An extension that Solene keeps up to date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Addon {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    store: Store,
    /// How the store's address names it.
    key: String,
}

pub const UBLOCK_ORIGIN: &str = "uBlock0@raymondhill.net";
pub const BITWARDEN: &str = "{446900e4-71c2-419f-a6a7-df9c091e268b}";

pub static DEFAULTS: LazyLock<[Arc<Addon>; 2]> = LazyLock::new(|| {
    let addon = |id: &str, name: &str, about: &str, key: &str| {
        Arc::new(Addon {
            id: id.into(),
            name: name.into(),
            about: about.into(),
            store: Store::Mozilla,
            key: key.into(),
        })
    };
    [
        addon(
            UBLOCK_ORIGIN,
            "uBlock Origin",
            "Blocks ads and trackers.",
            "ublock-origin",
        ),
        addon(
            BITWARDEN,
            "Bitwarden",
            "Keeps your passwords and fills them in.",
            "bitwarden-password-manager",
        ),
    ]
});

impl Addon {
    pub fn listing_url(&self) -> String {
        self.store.listing_url(&self.key)
    }

    /// Whether saved data still says what this version would write.
    fn is_sound(&self) -> bool {
        let page = match self.store {
            Store::Chrome => format!("https://chromewebstore.google.com/detail/{}", self.key),
            Store::Mozilla => format!("https://addons.mozilla.org/en/firefox/addon/{}", self.key),
        };
        !self.id.is_empty() && StorePage::of(&page).is_some_and(|page| page.key == self.key)
    }
}

/// The newest version in the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub version: String,
    pub url: String,
    sha256: String,
}

fn unreadable<T>(_: T) -> String {
    "the store's answer can't be read".into()
}

/// What the store says about the extension of a page. `Ok(None)` is something
/// that is no extension, such as a theme.
pub fn read_page(page: &StorePage, answer: &[u8]) -> Result<Option<(Addon, Listing)>, String> {
    read(page.store, &page.key, answer)
}

fn read(store: Store, key: &str, answer: &[u8]) -> Result<Option<(Addon, Listing)>, String> {
    let found = match store {
        Store::Mozilla => read_mozilla(answer)?,
        Store::Chrome => read_chrome(key, answer)?,
    };
    let Some((addon, listing, size)) = found else {
        return Ok(None);
    };
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+');
    let version = &listing.version;
    let named = !version.is_empty() && version.len() <= 64 && version.chars().all(plain);
    if !named || !listing.url.starts_with(store.downloads()) || size > MAX_PACKAGE_BYTES.into() {
        return Err("the store's answer isn't as expected".into());
    }
    Ok(Some((addon, listing)))
}

type Found = Option<(Addon, Listing, u64)>;

fn read_mozilla(json: &[u8]) -> Result<Found, String> {
    #[derive(Deserialize)]
    struct Answer {
        guid: String,
        #[serde(default)]
        name: BTreeMap<String, Option<String>>,
        #[serde(rename = "type")]
        kind: Option<String>,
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
    let answer: Answer = serde_json::from_slice(json).map_err(unreadable)?;
    if answer.kind.is_some_and(|kind| kind != "extension") {
        return Ok(None);
    }
    let Version { version, file } = answer.current_version;
    let sha256 = file.hash.strip_prefix("sha256:").map(str::to_string);
    let mut names = answer.name;
    // This one names a language.
    names.remove("_default");
    let name = names.into_values().flatten().next();
    let addon = Addon {
        name: tidy(&name.unwrap_or_default()),
        about: String::new(),
        store: Store::Mozilla,
        // Its author can rename the page, but not this.
        key: escape(&answer.guid),
        id: answer.guid,
    };
    let listing = Listing {
        version,
        url: file.url,
        sha256: sha256
            .ok_or("the store gave no checksum")?
            .to_ascii_lowercase(),
    };
    Ok(Some((addon, listing, file.size)))
}

/// A short list of attributes in XML. Its values are plain enough to be taken
/// as they are, and are checked before use.
fn read_chrome(key: &str, xml: &[u8]) -> Result<Found, String> {
    let xml = std::str::from_utf8(xml).map_err(unreadable)?;
    let element = |name: &str| {
        let (_, rest) = xml.split_once(&format!("<{name}"))?;
        let (inside, _) = rest.split_once('>')?;
        inside.starts_with(char::is_whitespace).then_some(inside)
    };
    fn value<'a>(element: &'a str, name: &str) -> Option<&'a str> {
        let mut parts = element.split('"');
        while let (Some(before), Some(value)) = (parts.next(), parts.next()) {
            if before.trim().strip_suffix('=') == Some(name) {
                return Some(value);
            }
        }
        None
    }
    let app = element("app").ok_or_else(|| unreadable(()))?;
    if value(app, "appid") != Some(key) {
        return Err("the store's answer is about another extension".into());
    }
    let Some(check) = element("updatecheck").filter(|check| value(check, "status") == Some("ok"))
    else {
        return Err("the store doesn't offer this one".into());
    };
    let get = |name| value(check, name).ok_or_else(|| unreadable(()));
    let addon = Addon {
        id: format!("{key}{CHROME_SUFFIX}"),
        // The answer doesn't say. The page does, and later the engine.
        name: String::new(),
        about: String::new(),
        store: Store::Chrome,
        key: key.to_string(),
    };
    let listing = Listing {
        version: get("version")?.to_string(),
        url: get("codebase")?.to_string(),
        sha256: get("hash_sha256")?.to_ascii_lowercase(),
    };
    let size = get("size")?.parse().map_err(unreadable)?;
    Ok(Some((addon, listing, size)))
}

/// One line that fits beside a button.
fn tidy(name: &str) -> String {
    let name = name.replace(char::is_control, " ");
    name.trim().chars().take(80).collect()
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~@".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

impl Listing {
    pub fn read(addon: &Addon, answer: &[u8]) -> Result<Self, String> {
        match read(addon.store, &addon.key, answer)? {
            Some((found, listing)) if found.id == addon.id => Ok(listing),
            _ => Err("the store's answer is about another extension".into()),
        }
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
    /// Those the user added from a store, to keep them up to date.
    pub from_stores: BTreeMap<String, Addon>,
    /// The user chose an older version of these. They stay as they are.
    pub held: BTreeSet<String>,
    /// When the store was last asked for a newer version, in Unix seconds.
    pub checked: BTreeMap<String, i64>,
    /// The extension that looks after the passwords instead of Solene.
    pub password_manager: Option<String>,
    /// Newer versions that are here and start with the browser.
    pub waiting: BTreeMap<String, String>,
}

impl Saved {
    /// A file that can't be read counts as none.
    pub fn load(dir: &Path) -> Self {
        let mut saved: Self = std::fs::read(dir.join(STATE_FILE))
            .ok()
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default();
        saved
            .from_stores
            .retain(|id, addon| *id == addon.id && addon.is_sound());
        saved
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
    let kind = match addon.store {
        Store::Mozilla => "xpi",
        Store::Chrome => "crx",
    };
    dir.join(format!("{}.{kind}", addon.key))
}

/// A version the user chose by hand. The engine checks its signature.
pub fn keep_chosen(dir: &Path, package: &[u8]) -> Result<PathBuf, String> {
    let path = dir.join("chosen.xpi");
    std::fs::create_dir_all(dir)
        .and_then(|()| write_atomic(&path, package))
        .map_err(|error| error.to_string())?;
    Ok(path)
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

    const DARK_READER: &str = "eimadpbcbfnmbkopoojfekhnkhdbieeh";

    #[test]
    fn a_store_page_is_known_by_its_address() {
        let of = |link: &str| StorePage::of(link).map(|page| (page.store, page.key));
        let mozilla = |key: &str| Some((Store::Mozilla, key.to_string()));
        let chrome = Some((Store::Chrome, DARK_READER.to_string()));
        for (link, page) in [
            (
                "https://addons.mozilla.org/en-US/firefox/addon/darkreader/",
                mozilla("darkreader"),
            ),
            (
                "https://addons.mozilla.org/nl/android/addon/a%C3%A9/versions/?page=2",
                mozilla("a%C3%A9"),
            ),
            (
                &format!(
                    "https://chromewebstore.google.com/detail/dark-reader/{DARK_READER}?hl=nl"
                ),
                chrome.clone(),
            ),
            (
                &format!("https://chromewebstore.google.com/detail/{DARK_READER}"),
                chrome.clone(),
            ),
            (
                &format!("https://chrome.google.com/webstore/detail/x/{DARK_READER}#a"),
                chrome,
            ),
            ("https://addons.mozilla.org/en-US/firefox/addon/../", None),
            ("https://addons.mozilla.org/en-US/firefox/search/?q=a", None),
            ("https://chromewebstore.google.com/detail/dark-reader", None),
            ("http://addons.mozilla.org/en-US/firefox/addon/a/", None),
            (
                "https://addons.mozilla.org.example/en-US/firefox/addon/a/",
                None,
            ),
            ("https://a@addons.mozilla.org/en-US/firefox/addon/a/", None),
        ] {
            assert_eq!(of(link), page, "{link}");
        }
        let at = "https://addons.mozilla.org/firefox/downloads/file/1/a-1.0.xpi";
        assert!(is_package(at) && is_package(&format!("{at}?src=x")));
        assert!(!is_package(
            "https://example.org/firefox/downloads/file/1/a.xpi"
        ));
        assert!(!is_package(
            "https://addons.mozilla.org/firefox/downloads/a.txt"
        ));
    }

    #[test]
    fn both_stores_say_what_they_offer() {
        let page = StorePage::of("https://addons.mozilla.org/en-US/firefox/addon/x/").unwrap();
        let url = "https://addons.mozilla.org/firefox/downloads/file/1/x.xpi";
        let (addon, listing) = read_page(&page, &answer("{a}", url, "sha256:ab"))
            .unwrap()
            .unwrap();
        assert_eq!((addon.id.as_str(), addon.name.as_str()), ("{a}", "x"));
        assert!(addon.listing_url().contains("/addon/%7Ba%7D/"));
        assert_eq!(listing.version, "1.78.2");
        let theme = String::from_utf8(answer("{a}", url, "sha256:ab")).unwrap();
        let theme = theme.replacen('{', r#"{"type":"statictheme","#, 1);
        assert_eq!(read_page(&page, theme.as_bytes()), Ok(None));

        let link = format!("https://chromewebstore.google.com/detail/{DARK_READER}");
        let page = StorePage::of(&link).unwrap();
        let xml = |id: &str, host: &str| {
            format!(
                r#"<?xml version="1.0"?><gupdate><app appid="{id}" status="ok"><updatecheck
                _esbAllowlist="true" codebase="https://{host}/crx/a.crx" fp="1.ab"
                hash_sha256="AB" size="7" status="ok" version="4.9"/></app></gupdate>"#
            )
        };
        let google = "clients2.googleusercontent.com";
        let read = |xml: String| read_page(&page, xml.as_bytes());
        let (addon, listing) = read(xml(DARK_READER, google)).unwrap().unwrap();
        assert_eq!(addon.id, format!("{DARK_READER}@chromewebstore"));
        assert_eq!(listing.url, format!("https://{google}/crx/a.crx"));
        assert_eq!(
            (listing.version.as_str(), listing.sha256.as_str()),
            ("4.9", "ab")
        );
        assert!(read(xml(DARK_READER, "example.org")).is_err());
        assert!(read(xml(&"a".repeat(32), google)).is_err());
        assert!(read("<gupdate>".into()).is_err());
        assert!(addon.is_sound());
        let kept = package_path(Path::new("/d"), &addon);
        assert_eq!(kept, Path::new("/d").join(format!("{DARK_READER}.crx")));
        let escaped = Addon {
            key: "../x".into(),
            ..addon
        };
        assert!(!escaped.is_sound());
    }

    #[test]
    fn a_listing_is_only_taken_when_everything_fits() {
        let addon = &DEFAULTS[0];
        let url = "https://addons.mozilla.org/firefox/downloads/file/1/x.xpi";
        let read = |json: Vec<u8>| Listing::read(addon, &json);
        let good = read(answer(&addon.id, url, "sha256:AB")).unwrap();
        assert_eq!((good.version.as_str(), good.url.as_str()), ("1.78.2", url));
        assert_eq!(good.sha256, "ab");
        assert!(read(answer("other@example", url, "sha256:ab")).is_err());
        assert!(read(answer(&addon.id, "https://example.org/x.xpi", "sha256:ab")).is_err());
        assert!(read(answer(&addon.id, url, "md5:ab")).is_err());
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
        saved.given.insert(addon.id.clone());
        saved.waiting.insert(addon.id.clone(), "2".into());
        saved.save(&dir).unwrap();
        assert_eq!(Saved::load(&dir), saved);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
