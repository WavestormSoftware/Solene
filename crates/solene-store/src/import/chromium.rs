//! `Bookmarks` (JSON) and `History` (SQLite). Names as in
//! `components/bookmarks/browser/bookmark_codec.cc` and
//! `components/history/core/browser/visit_database.cc`, transition numbers as
//! in `ui/base/page_transition_types.h`.

use super::{Copy, ImportError};
use crate::{ImportedBookmark, ImportedVisit, Transition};
use serde_json::Value;
use std::io;
use std::path::Path;

/// Milliseconds from 1601, where Chromium starts counting, to 1970.
const EPOCH_OFFSET_MS: i64 = 11_644_473_600_000;

const ROOTS: [(&str, &str); 3] = [
    ("bookmark_bar", "Bookmarks Bar"),
    ("other", "Other Bookmarks"),
    ("synced", "Mobile Bookmarks"),
];

pub(super) fn history(profile: &Path) -> Result<Vec<ImportedVisit>, ImportError> {
    let conn = Copy::of(&profile.join("History"))?;
    // The low byte is the kind of visit; 3 and 4 are frames. Only the end of a
    // redirect chain (0x20000000) is a page the user saw.
    let mut query = conn.prepare(
        "SELECT u.url, coalesce(u.title, ''), v.visit_time / 1000, v.transition & 255
         FROM visits v JOIN urls u ON u.id = v.url
         WHERE v.transition & 255 NOT IN (3, 4) AND v.transition & 0x20000000 <> 0",
    )?;
    let visits = query.query_map([], |row| {
        Ok(ImportedVisit {
            url: row.get(0)?,
            title: row.get(1)?,
            time: row.get::<_, i64>(2)? - EPOCH_OFFSET_MS,
            transition: match row.get(3)? {
                1 => Transition::Typed,
                0 | 2 => Transition::Link,
                _ => Transition::Other,
            },
        })
    })?;
    Ok(visits.collect::<Result<_, _>>()?)
}

pub(super) fn bookmarks(profile: &Path) -> Result<Vec<ImportedBookmark>, ImportError> {
    let text = match std::fs::read(profile.join("Bookmarks")) {
        Ok(text) => text,
        // The file only exists once there is a bookmark.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let file: Value =
        serde_json::from_slice(&text).map_err(|error| ImportError::Format(error.to_string()))?;
    let roots = &file["roots"];
    if !roots.is_object() {
        return Err(ImportError::Format("Bookmarks has no roots".into()));
    }
    let folder = |(key, title): (&str, &str)| {
        let children = children(&roots[key]);
        (!children.is_empty()).then(|| ImportedBookmark {
            title: title.to_owned(),
            children,
            ..Default::default()
        })
    };
    Ok(ROOTS.into_iter().filter_map(folder).collect())
}

fn children(folder: &Value) -> Vec<ImportedBookmark> {
    let entries = folder["children"].as_array().into_iter().flatten();
    entries
        .filter_map(|entry| {
            let url = entry["url"].as_str().map(str::to_owned);
            if url.is_none() && entry["type"] != "folder" {
                return None;
            }
            let added = entry["date_added"].as_str().unwrap_or("0").parse::<i64>();
            Some(ImportedBookmark {
                title: entry["name"].as_str().unwrap_or("").to_owned(),
                url,
                added: added.map_or(0, |time| (time / 1000 - EPOCH_OFFSET_MS).max(0)),
                children: children(entry),
            })
        })
        .collect()
}
