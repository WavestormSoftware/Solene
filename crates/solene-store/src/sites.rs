//! Settings that apply to one site only.
//!
//! Values are stored as text under a named key, so a new setting is one new
//! [`SiteKey`] constant and needs no migration.

use crate::Area;
use crate::address::origin_of;
use crate::db::{Db, lock};
use crate::time::now;
use rusqlite::{Connection, Result, params};
use std::collections::BTreeMap;
use std::fmt::Display;
use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::Mutex;

/// Name and type of a setting.
pub struct SiteKey<T> {
    name: &'static str,
    value: PhantomData<fn() -> T>,
}

impl<T> SiteKey<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            value: PhantomData,
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }
}

/// Zoom factor, 1.0 is normal size.
pub const ZOOM: SiteKey<f64> = SiteKey::new("zoom");
pub const POPUPS: SiteKey<bool> = SiteKey::new("popups");
pub const AUTOPLAY: SiteKey<bool> = SiteKey::new("autoplay");
pub const MUTED: SiteKey<bool> = SiteKey::new("muted");
pub const AD_BLOCKING_OFF: SiteKey<bool> = SiteKey::new("ad_blocking_off");
pub const JAVASCRIPT: SiteKey<bool> = SiteKey::new("javascript");
pub const DARK_MODE: SiteKey<bool> = SiteKey::new("dark_mode");
/// `false` when Solene keeps its own colors on this site.
pub const SITE_COLORS: SiteKey<bool> = SiteKey::new("site_colors");
pub const NOTIFICATIONS: SiteKey<bool> = SiteKey::new("notifications");

struct Value {
    text: String,
    updated: i64,
}

type Origins = BTreeMap<String, BTreeMap<String, Value>>;

pub struct Sites {
    db: Db,
    origins: Mutex<Origins>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteSettings {
    pub origin: String,
    /// Names and values of the settings that differ from the default.
    pub values: Vec<(String, String)>,
}

/// Every method takes any URL of the site.
impl Sites {
    pub(crate) fn load(db: Db, conn: &Connection) -> Result<Self> {
        let mut origins = Origins::new();
        let mut query = conn.prepare("SELECT origin, key, value, updated FROM sites")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let value = Value {
                text: row.get(2)?,
                updated: row.get(3)?,
            };
            let values = origins.entry(row.get(0)?).or_default();
            values.insert(row.get(1)?, value);
        }
        Ok(Self {
            db,
            origins: Mutex::new(origins),
        })
    }

    /// The site's own value, `None` when it follows the general setting.
    pub fn get<T: FromStr>(&self, url: &str, key: &SiteKey<T>) -> Option<T> {
        let origins = lock(&self.origins);
        let value = origins.get(&origin_of(url)?)?.get(key.name)?;
        value.text.parse().ok()
    }

    /// Set a value, or go back to the general setting with `None`.
    pub fn set<T: Display>(&self, url: &str, key: &SiteKey<T>, value: Option<T>) {
        let Some(origin) = origin_of(url) else {
            return;
        };
        let key = key.name;
        let mut origins = lock(&self.origins);
        let Some(value) = value.map(|value| value.to_string()) else {
            let Some(values) = origins.get_mut(&origin) else {
                return;
            };
            if values.remove(key).is_some() {
                if values.is_empty() {
                    origins.remove(&origin);
                }
                self.db.write(Area::Sites, move |conn| {
                    conn.execute(
                        "DELETE FROM sites WHERE origin = ?1 AND key = ?2",
                        params![origin, key],
                    )
                    .map(drop)
                });
            }
            return;
        };
        let values = origins.entry(origin.clone()).or_default();
        if values.get(key).is_some_and(|old| old.text == value) {
            return;
        }
        let updated = now();
        let text = value.clone();
        values.insert(key.to_owned(), Value { text, updated });
        self.db.write(Area::Sites, move |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO sites (origin, key, value, updated)
                 VALUES (?1, ?2, ?3, ?4)",
                params![origin, key, value, updated],
            )
            .map(drop)
        });
    }

    /// Every site with settings of its own.
    pub fn list(&self) -> Vec<SiteSettings> {
        lock(&self.origins)
            .iter()
            .map(|(origin, values)| SiteSettings {
                origin: origin.clone(),
                values: values
                    .iter()
                    .map(|(key, value)| (key.clone(), value.text.clone()))
                    .collect(),
            })
            .collect()
    }

    /// Forget all settings of a site.
    pub fn reset(&self, url: &str) -> bool {
        let Some(origin) = origin_of(url) else {
            return false;
        };
        let mut origins = lock(&self.origins);
        let known = origins.remove(&origin).is_some();
        if known {
            self.db.write(Area::Sites, move |conn| {
                conn.execute("DELETE FROM sites WHERE origin = ?1", [origin])
                    .map(drop)
            });
        }
        known
    }

    pub(crate) fn count_since(&self, from: i64) -> usize {
        let origins = lock(&self.origins);
        let values = origins.values().flat_map(BTreeMap::values);
        values.filter(|value| value.updated >= from).count()
    }

    pub(crate) fn clear_since(&self, from: i64) {
        let mut origins = lock(&self.origins);
        origins.retain(|_, values| {
            values.retain(|_, value| value.updated < from);
            !values.is_empty()
        });
        self.db.write(Area::Sites, move |conn| {
            conn.execute("DELETE FROM sites WHERE updated >= ?1", [from])
                .map(drop)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::test_dir::TestDir;

    #[test]
    fn values_are_typed_per_origin_and_persistent() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        let sites = store.sites();
        sites.set("https://A.org/page?x", &ZOOM, Some(1.25));
        sites.set("https://a.org", &POPUPS, Some(false));
        sites.set("http://a.org", &MUTED, Some(true));
        sites.set("about:blank", &MUTED, Some(true));
        let revision = store.changed(Area::Sites);
        sites.set("https://a.org", &ZOOM, Some(1.25));
        assert_eq!(store.changed(Area::Sites), revision, "nothing changed");
        drop(store);

        let store = Store::open(&dir);
        let sites = store.sites();
        assert_eq!(sites.get("https://a.org/other", &ZOOM), Some(1.25));
        assert_eq!(sites.get("https://a.org/", &POPUPS), Some(false));
        assert_eq!(sites.get("https://a.org/", &MUTED), None);
        assert_eq!(sites.list().len(), 2);
        sites.set("http://a.org", &MUTED, None);
        assert!(sites.reset("https://a.org/x"));
        assert!(!sites.reset("https://a.org/x"));
        drop(store);
        assert!(Store::open(&dir).sites().list().is_empty());
    }
}
