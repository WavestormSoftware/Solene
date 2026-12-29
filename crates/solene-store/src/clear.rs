//! "Clear browsing data": delete by kind of data and age.

use crate::{Store, now};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClearCategory {
    History,
    Downloads,
    /// Recently closed tabs and windows.
    Closed,
    /// Favicons. They show which sites were visited.
    Icons,
    /// Settings per site.
    Sites,
    /// Blocked requests per day and site. Clears whole days.
    Stats,
}

impl ClearCategory {
    pub const ALL: [Self; 6] = [
        Self::History,
        Self::Downloads,
        Self::Closed,
        Self::Icons,
        Self::Sites,
        Self::Stats,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearRange {
    LastHour,
    LastDay,
    LastWeek,
    /// 30 days.
    LastMonth,
    All,
}

impl ClearRange {
    fn start(self) -> i64 {
        let hours = match self {
            Self::LastHour => 1,
            Self::LastDay => 24,
            Self::LastWeek => 7 * 24,
            Self::LastMonth => 30 * 24,
            Self::All => return i64::MIN,
        };
        now() - hours * 3_600_000
    }
}

impl Store {
    /// What [`Self::clear_data`] would delete.
    pub fn count_data(&self, category: ClearCategory, range: ClearRange) -> usize {
        let from = range.start();
        match category {
            ClearCategory::History => self.history().count_since(from),
            ClearCategory::Downloads => self.downloads().count_since(from),
            ClearCategory::Closed => self.closed().count_since(from),
            ClearCategory::Icons => self.icons().count_since(from),
            ClearCategory::Sites => self.sites().count_since(from),
            ClearCategory::Stats => self.stats().count_since(from),
        }
    }

    pub fn clear_data(&self, categories: &[ClearCategory], range: ClearRange) {
        let from = range.start();
        for category in categories {
            match category {
                ClearCategory::History => {
                    self.history().delete_range(from, i64::MAX);
                }
                ClearCategory::Downloads => self.downloads().clear_since(from),
                ClearCategory::Closed => self.closed().clear_since(from),
                ClearCategory::Icons => self.icons().clear_since(from),
                ClearCategory::Sites => self.sites().clear_since(from),
                ClearCategory::Stats => self.stats().clear_since(from),
            }
        }
        self.scrub();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use crate::{
        ClosedItem, DownloadState, ImportedVisit, ROOT_FOLDER as ROOT, SessionTab, Transition,
        sites,
    };
    use std::path::Path;

    #[test]
    fn the_preview_matches_what_goes_and_nothing_stays_on_disk() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        let visit = |hours: i64| ImportedVisit {
            url: format!("https://findme.org/{hours}"),
            title: "findme".into(),
            time: now() - hours * 3_600_000 - 1000,
            transition: Transition::Link,
        };
        let visits = [0, 2, 30, 24 * 10, 24 * 40].map(visit);
        store.history().import(visits.to_vec());
        store
            .icons()
            .put("https://findme.org/", &b"\x89PNG\r\n\x1a\nfindme"[..]);
        store
            .sites()
            .set("https://findme.org/", &sites::ZOOM, Some(2.0));
        store.stats().add_blocked("findme.org", 5);
        let path = Path::new("/tmp/findme");
        store
            .downloads()
            .add(path, "https://findme.org/f", 1, DownloadState::Finished);
        store.closed().push(ClosedItem::Tab {
            tab: SessionTab {
                url: "https://findme.org/".into(),
                ..Default::default()
            },
            window: 1,
            index: 0,
        });
        store
            .bookmarks()
            .add(ROOT, None, "kept", "https://kept.org/");
        let count = |range| store.count_data(ClearCategory::History, range);
        assert_eq!(
            [
                ClearRange::LastHour,
                ClearRange::LastDay,
                ClearRange::LastWeek,
                ClearRange::LastMonth,
                ClearRange::All
            ]
            .map(count),
            [1, 2, 3, 4, 5]
        );
        store.clear_data(&[ClearCategory::History], ClearRange::LastDay);
        assert_eq!(count(ClearRange::All), 3);
        for category in ClearCategory::ALL {
            assert!(
                store.count_data(category, ClearRange::All) > 0,
                "{category:?}"
            );
        }
        store.clear_data(&ClearCategory::ALL, ClearRange::All);
        store.flush();
        for category in ClearCategory::ALL {
            assert_eq!(
                store.count_data(category, ClearRange::All),
                0,
                "{category:?}"
            );
        }
        for file in std::fs::read_dir(&*dir).unwrap() {
            let file = file.unwrap().path();
            let bytes = std::fs::read(&file).unwrap();
            let found = bytes.windows(6).any(|part| part == b"findme");
            assert!(!found, "still in {}", file.display());
        }
        drop(store);
        let store = Store::open(&dir);
        for category in ClearCategory::ALL {
            assert_eq!(
                store.count_data(category, ClearRange::All),
                0,
                "{category:?}"
            );
        }
        assert!(store.bookmarks().is_bookmarked("https://kept.org/"));
    }
}
