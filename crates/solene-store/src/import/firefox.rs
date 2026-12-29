//! `places.sqlite`. Tables as in `toolkit/components/places/nsPlacesTables.h`,
//! numbers as in `nsINavHistoryService.idl` and `nsINavBookmarksService.idl`.

use super::{Copy, ImportError};
use crate::{ImportedBookmark, ImportedVisit, Transition};
use std::collections::HashMap;
use std::path::Path;

const FILE: &str = "places.sqlite";
const MAX_DEPTH: usize = 100;

const ROOTS: [(&str, &str); 4] = [
    ("toolbar_____", "Bookmarks Toolbar"),
    ("menu________", "Bookmarks Menu"),
    ("unfiled_____", "Other Bookmarks"),
    ("mobile______", "Mobile Bookmarks"),
];

pub(super) fn history(profile: &Path) -> Result<Vec<ImportedVisit>, ImportError> {
    let conn = Copy::of(&profile.join(FILE))?;
    // Left out: embedded content (4), downloads (7) and frames (8).
    let mut query = conn.prepare(
        "SELECT p.url, coalesce(p.title, ''), v.visit_date / 1000, v.visit_type
         FROM moz_historyvisits v JOIN moz_places p ON p.id = v.place_id
         WHERE v.visit_type NOT IN (4, 7, 8) AND p.url IS NOT NULL AND v.visit_date > 0",
    )?;
    let visits = query.query_map([], |row| {
        Ok(ImportedVisit {
            url: row.get(0)?,
            title: row.get(1)?,
            time: row.get(2)?,
            transition: match row.get(3)? {
                2 => Transition::Typed,
                1 | 3 => Transition::Link,
                _ => Transition::Other,
            },
        })
    })?;
    Ok(visits.collect::<Result<_, _>>()?)
}

pub(super) fn bookmarks(profile: &Path) -> Result<Vec<ImportedBookmark>, ImportError> {
    let conn = Copy::of(&profile.join(FILE))?;
    // Separators (type 3) have no counterpart. `place:` entries are saved
    // searches that only Firefox understands.
    let mut query = conn.prepare(
        "SELECT b.id, b.parent, coalesce(b.title, ''), p.url, coalesce(b.dateAdded, 0) / 1000, b.guid
         FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id = b.fk
         WHERE b.type = 2 OR (b.type = 1 AND p.url NOT LIKE 'place:%')
         ORDER BY b.position, b.id",
    )?;
    let mut rows = query.query([])?;
    let mut children = HashMap::<i64, Vec<(i64, ImportedBookmark)>>::new();
    let mut roots = HashMap::new();
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        if let Some(guid) = row.get::<_, Option<String>>(5)? {
            roots.insert(guid, id);
        }
        let entry = ImportedBookmark {
            title: row.get(2)?,
            url: row.get(3)?,
            added: row.get(4)?,
            children: Vec::new(),
        };
        let parent = row.get::<_, Option<i64>>(1)?.unwrap_or(0);
        children.entry(parent).or_default().push((id, entry));
    }
    let folder = |(guid, title): (&str, &str)| {
        let children = build(*roots.get(guid)?, &mut children, 0);
        (!children.is_empty()).then(|| ImportedBookmark {
            title: title.to_owned(),
            children,
            ..Default::default()
        })
    };
    Ok(ROOTS.into_iter().filter_map(folder).collect())
}

/// Takes each list out of the map, so damaged data cannot loop.
fn build(
    folder: i64,
    lists: &mut HashMap<i64, Vec<(i64, ImportedBookmark)>>,
    depth: usize,
) -> Vec<ImportedBookmark> {
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    let entries = lists.remove(&folder).unwrap_or_default().into_iter();
    entries
        .map(|(id, mut entry)| {
            if entry.url.is_none() {
                entry.children = build(id, lists, depth + 1);
            }
            entry
        })
        .collect()
}
