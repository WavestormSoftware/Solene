//! Favicon cache: PNG bytes per host, and per page where a page differs.

use crate::Area;
use crate::address::{host_of, site_key};
use crate::db::{Db, lock};
use crate::time::now;
use rusqlite::{Connection, Result, params};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const MAX_TOTAL: usize = 20 * 1024 * 1024;
const MAX_ICON: usize = 512 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The time of last use is only written when it moved by more than this.
const USE_STEP_MS: i64 = 86_400_000;

struct Icon {
    size: usize,
    used: i64,
    /// `None` until first needed; the file has the bytes.
    png: Option<Arc<[u8]>>,
}

#[derive(Default)]
struct Cache {
    /// Keyed by host for the site's icon, by URL for a page's own icon.
    icons: HashMap<String, Icon>,
    total: usize,
    reader: Option<Connection>,
}

pub struct Icons {
    db: Db,
    cache: Mutex<Cache>,
}

impl Icons {
    pub(crate) fn load(db: Db, conn: &Connection) -> Result<Self> {
        let mut cache = Cache::default();
        let mut query = conn.prepare("SELECT key, length(png), used FROM icons")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let icon = Icon {
                size: row.get::<_, i64>(1)? as usize,
                used: row.get(2)?,
                png: None,
            };
            cache.total += icon.size;
            cache.icons.insert(row.get(0)?, icon);
        }
        Ok(Self {
            db,
            cache: Mutex::new(cache),
        })
    }

    /// Store the icon a page declared. The first icon of a host, and any icon
    /// of its front page, becomes the host's icon.
    pub fn put(&self, page_url: &str, png: impl Into<Arc<[u8]>>) {
        let png = png.into();
        let Some(host) = host_of(page_url).map(site_key) else {
            return;
        };
        if png.len() > MAX_ICON || !png.starts_with(PNG_SIGNATURE) {
            return;
        }
        let mut cache = lock(&self.cache);
        let front = crate::address::path_of(page_url)
            .trim_matches('/')
            .is_empty();
        let same = match self.bytes(&mut cache, &host) {
            Some(old) => old == png,
            None => false,
        };
        let used = now();
        if same {
            // The page follows its host again.
            self.drop_icon(&mut cache, page_url);
            return;
        }
        let key = if front || !cache.icons.contains_key(&host) {
            host
        } else {
            page_url.to_owned()
        };
        if self.bytes(&mut cache, &key).is_some_and(|old| old == png) {
            return;
        }
        let icon = Icon {
            size: png.len(),
            used,
            png: Some(png.clone()),
        };
        cache.total += icon.size;
        if let Some(old) = cache.icons.insert(key.clone(), icon) {
            cache.total -= old.size;
        }
        self.db.write(Area::Icons, move |conn| {
            conn.prepare_cached(
                "INSERT OR REPLACE INTO icons (key, used, png) VALUES (?1, ?2, ?3)",
            )?
            .execute(params![key, used, &*png])
            .map(drop)
        });
        if cache.total > MAX_TOTAL {
            self.evict(&mut cache);
        }
    }

    /// The icon of a host, with or without `www.`.
    pub fn get(&self, host: &str) -> Option<Arc<[u8]>> {
        self.bytes(&mut lock(&self.cache), &site_key(host))
    }

    /// The icon of a page: its own, or else the one of its host.
    pub fn get_for_page(&self, url: &str) -> Option<Arc<[u8]>> {
        let mut cache = lock(&self.cache);
        self.bytes(&mut cache, url)
            .or_else(|| self.bytes(&mut cache, &site_key(host_of(url)?)))
    }

    fn bytes(&self, cache: &mut Cache, key: &str) -> Option<Arc<[u8]>> {
        let icon = cache.icons.get_mut(key)?;
        if icon.png.is_none() {
            if cache.reader.is_none() {
                cache.reader = self.db.reader();
            }
            let mut query = cache
                .reader
                .as_ref()?
                .prepare_cached("SELECT png FROM icons WHERE key = ?1")
                .ok()?;
            icon.png = query.query_row([key], |row| row.get(0)).ok();
        }
        let now = now();
        if now - icon.used > USE_STEP_MS {
            icon.used = now;
            let key = key.to_owned();
            self.db.queue(move |conn| {
                conn.execute(
                    "UPDATE icons SET used = ?2 WHERE key = ?1",
                    params![key, now],
                )
                .map(drop)
            });
        }
        icon.png.clone()
    }

    fn drop_icon(&self, cache: &mut Cache, key: &str) {
        if let Some(icon) = cache.icons.remove(key) {
            cache.total -= icon.size;
            let key = key.to_owned();
            self.db.write(Area::Icons, move |conn| {
                conn.prepare_cached("DELETE FROM icons WHERE key = ?1")?
                    .execute([key])
                    .map(drop)
            });
        }
    }

    /// Drop the icons unused for longest, with some room to spare so that the
    /// next icon does not evict again.
    fn evict(&self, cache: &mut Cache) {
        let mut by_use: Vec<(i64, String)> = cache
            .icons
            .iter()
            .map(|(key, icon)| (icon.used, key.clone()))
            .collect();
        by_use.sort_unstable();
        for (_, key) in by_use {
            if cache.total <= MAX_TOTAL / 10 * 9 {
                break;
            }
            self.drop_icon(cache, &key);
        }
    }

    pub(crate) fn count_since(&self, from: i64) -> usize {
        let cache = lock(&self.cache);
        cache
            .icons
            .values()
            .filter(|icon| icon.used >= from)
            .count()
    }

    pub(crate) fn clear_since(&self, from: i64) {
        let mut cache = lock(&self.cache);
        cache.icons.retain(|_, icon| icon.used < from);
        cache.total = cache.icons.values().map(|icon| icon.size).sum();
        self.db.write(Area::Icons, move |conn| {
            conn.execute("DELETE FROM icons WHERE used >= ?1", [from])
                .map(drop)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::test_dir::TestDir;

    fn png(fill: u8, size: usize) -> Vec<u8> {
        [PNG_SIGNATURE, &vec![fill; size]].concat()
    }

    #[test]
    fn hosts_and_differing_pages_have_their_icons() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        let icons = store.icons();
        icons.put("https://www.a.org/x", png(1, 10));
        icons.put("https://a.org/y", png(2, 10));
        icons.put("https://a.org/z", png(3, 10));
        icons.put("https://a.org/z", png(1, 10));
        icons.put("https://b.org/", b"<svg>".as_slice());
        icons.put("https://b.org/", png(1, MAX_ICON));
        drop(store);

        let store = Store::open(&dir);
        let icons = store.icons();
        assert_eq!(icons.get("a.org").unwrap()[8], 1);
        assert_eq!(icons.get_for_page("https://a.org/y").unwrap()[8], 2);
        assert_eq!(icons.get_for_page("https://a.org/z").unwrap()[8], 1);
        assert_eq!(icons.get("b.org"), None);
        icons.put("https://a.org/", png(9, 10));
        assert_eq!(icons.get("www.a.org").unwrap()[8], 9);
    }

    #[test]
    fn the_cache_stays_under_its_limit() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        for i in 0..60 {
            store
                .icons()
                .put(&format!("https://h{i}.org/"), png(1, 400_000));
        }
        store.flush();
        let total = |icons: &Icons| lock(&icons.cache).total;
        let size = total(store.icons());
        assert!((MAX_TOTAL / 2..=MAX_TOTAL).contains(&size), "{size}");
        assert!(store.icons().get("h59.org").is_some());
        assert!(store.icons().get("h0.org").is_none());
        drop(store);
        assert_eq!(total(Store::open(&dir).icons()), size);
    }
}
